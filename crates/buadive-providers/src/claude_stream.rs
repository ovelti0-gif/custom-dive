use buadive_core::brand::NAME;
use crate::discovery::{account_env, command_for_provider, resolve_executable, spawn_cli_command};
use crate::types::{ChatImage, TurnDelta, TurnRequest, TurnResponse};
use anyhow::{anyhow, Context, Result};
use buadive_core::{ProviderKind, ReasoningEffort, family::Family};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{mpsc, oneshot, Mutex};

/// Shell-safe single-line base system prompt (no quotes/pipes/newlines so Windows `cmd.exe`
/// `.cmd` shims pass it verbatim while replacing Claude Code's heavy coding prompt).
pub(crate) fn compact_base_prompt() -> String {
    format!("You are {NAME}, a fast {} desktop automation planner. Reply only with one raw JSON object. Never call built-in CLI tools.", buadive_core::paths::OS)
}

/// Matches the harness, which starts a new session after this many turns.
const MAX_CLAUDE_HISTORY_TURNS: usize = 10;

/// A request and its reply. The reply is `None` when the turn was cancelled or failed.
type PastTurn = (String, Option<String>);

#[derive(Debug)]
struct ClaudeTurnDone {
    is_error: bool,
    result_text: String,
    fallback_text: String,
}

struct ActiveClaudeTurn {
    delta_tx: mpsc::UnboundedSender<TurnDelta>,
    fallback_text: String,
    done_tx: Option<oneshot::Sender<ClaudeTurnDone>>,
}

struct LiveClaudeProcess {
    model: String,
    effort: ReasoningEffort,
    stdin: Arc<Mutex<ChildStdin>>,
    active_turn: Arc<Mutex<Option<ActiveClaudeTurn>>>,
    /// The process, and the job that takes its own children down with it.
    child: Arc<Mutex<Option<(Child, Option<Family>)>>>,
    turns_sent: usize,
    last_system_prompt: String,
    /// Les consignes sont dans le vrai prompt système, que Claude garde en cache d'un programme à l'autre.
    from_file: bool,
}

/// Écrit les consignes pour `--system-prompt-file`. Le nom dépend du contenu : un fichier par version.
fn system_file(dir: &std::path::Path, system: &str) -> Option<PathBuf> {
    let path = dir.join(format!("consignes-{:016x}.txt", buadive_core::fnv1a_64(system.as_bytes())));
    if std::fs::read_to_string(&path).is_ok_and(|t| t == system) { return Some(path); }
    for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if old.file_name().to_string_lossy().starts_with("consignes-") { let _ = std::fs::remove_file(old.path()); }
    }
    std::fs::write(&path, system).ok().map(|_| path)
}

impl LiveClaudeProcess {
    async fn spawn(
        client: &WarmClaudeClient,
        model: &str,
        effort: ReasoningEffort,
    ) -> Result<Self> {
        let cwd = std::env::temp_dir().join("buadive-claude-cwd");
        let _ = std::fs::create_dir_all(&cwd);

        let exe = &client.exe;
        let mut args = build_claude_stream_args(model, effort);
        let system = client.system.lock().clone();
        let file = (!system.is_empty() && !client.file_refused.load(Ordering::SeqCst))
            .then(|| system_file(&cwd, &format!("{}\n\n{system}", compact_base_prompt()))).flatten();
        if let Some(file) = &file && let Some(at) = args.iter().position(|a| a == "--system-prompt") {
            args[at] = "--system-prompt-file".into();
            args[at + 1] = file.to_string_lossy().into_owned();
        }
        let from_file = file.is_some();
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut cmd = spawn_cli_command(exe, &arg_refs);
        if client.isolated {
            cmd.arg("--safe-mode");
        }
        cmd.current_dir(&cwd)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if client.use_env {
            cmd.env_clear()
                .envs(account_env(&ProviderKind::Claude, client.account)?);
        }
        if effort == ReasoningEffort::None {
            cmd.env("MAX_THINKING_TOKENS", "0");
        }
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

        let mut child = cmd
            .spawn()
            .with_context(|| format!("failed to spawn {} stream-json", exe.display()))?;
        let family = Family::of(&child);
        let stdin = Arc::new(Mutex::new(child.stdin.take().unwrap()));
        let stdout = child.stdout.take().unwrap();
        let active_turn: Arc<Mutex<Option<ActiveClaudeTurn>>> = Arc::new(Mutex::new(None));
        let active_bg = Arc::clone(&active_turn);

        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if !trimmed.starts_with('{') {
                    continue;
                }
                let Ok(evt) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                if evt["type"] == "result" {
                    buadive_core::usage::record(&evt["usage"]);
                }
                match parse_claude_stream_line(&evt) {
                    ClaudeStreamEvent::ThinkingDelta(th) => {
                        let guard = active_bg.lock().await;
                        if let Some(active) = guard.as_ref() {
                            let _ = active.delta_tx.send(TurnDelta::Thought(th));
                        }
                    }
                    ClaudeStreamEvent::TextDelta(tx) => {
                        let guard = active_bg.lock().await;
                        if let Some(active) = guard.as_ref() {
                            let _ = active.delta_tx.send(TurnDelta::Text(tx));
                        }
                    }
                    ClaudeStreamEvent::AssistantFallback(txt) => {
                        let mut guard = active_bg.lock().await;
                        if let Some(active) = guard.as_mut() {
                            if !txt.is_empty() {
                                active.fallback_text = txt;
                            }
                        }
                    }
                    ClaudeStreamEvent::Result { is_error, text } => {
                        let finished = active_bg.lock().await.take();
                        if let Some(mut active) = finished {
                            if let Some(done_tx) = active.done_tx.take() {
                                let _ = done_tx.send(ClaudeTurnDone {
                                    is_error,
                                    result_text: text,
                                    fallback_text: active.fallback_text,
                                });
                            }
                        }
                    }
                    ClaudeStreamEvent::Other => {}
                }
            }

            if let Some(mut active) = active_bg.lock().await.take() {
                if let Some(done_tx) = active.done_tx.take() {
                    let _ = done_tx.send(ClaudeTurnDone {
                        is_error: true,
                        result_text: "Claude stream-json process exited before result".into(),
                        fallback_text: active.fallback_text,
                    });
                }
            }
        });

        Ok(Self {
            model: model.to_string(),
            effort,
            stdin,
            active_turn,
            child: Arc::new(Mutex::new(Some((child, family)))),
            turns_sent: 0,
            last_system_prompt: if from_file { system } else { String::new() },
            from_file,
        })
    }

    async fn is_alive(&self) -> bool {
        let mut guard = self.child.lock().await;
        if let Some((child, _)) = guard.as_mut() {
            matches!(child.try_wait(), Ok(None))
        } else {
            false
        }
    }

    async fn shutdown(&self) {
        if let Some((mut child, family)) = self.child.lock().await.take() {
            drop(family);
            let _ = child.kill().await;
        }
    }
}

/// Persistent warm bidirectional NDJSON client for Claude Code CLI
/// (`claude -p --input-format stream-json --output-format stream-json`).
/// Keeps process + auth + multi-turn KV-cached conversation alive across steps,
/// supports native base64 image blocks (vision!), streams thoughts/text live,
/// and pre-warms a standby process while idle for 0ms Turn-1 boot!
pub struct WarmClaudeClient {
    exe: PathBuf,
    account: Option<uuid::Uuid>,
    use_env: bool,
    pub(crate) isolated: bool,
    active: Arc<Mutex<Option<LiveClaudeProcess>>>,
    standby: Arc<Mutex<Option<LiveClaudeProcess>>>,
    /// The conversation lives in the process, which is killed when a turn is cancelled.
    /// Its replacement gets these turns.
    history: Mutex<Vec<PastTurn>>,
    /// Le modèle à garder prêt au repos : celui des demandes simples.
    home: parking_lot::Mutex<Option<(String, ReasoningEffort)>>,
    /// Consignes complètes, connues dès la préparation. Vide : envoyées avec la première demande, comme avant.
    system: parking_lot::Mutex<String>,
    /// Un vieux Claude Code ne connaît pas `--system-prompt-file`.
    file_refused: std::sync::atomic::AtomicBool,
    /// Demandes en cours, et compteur qui change à chaque activité.
    busy: AtomicUsize,
    activity: AtomicU64,
}

/// À partir de ce tour, une conversation neuve va bientôt la remplacer.
const NEARLY_FULL: usize = 7;
const FULL: usize = 10;
/// Sans demande pendant ce temps, il ne reste qu'un seul Claude en mémoire.
const REST_AFTER: Duration = Duration::from_secs(90);

/// Tient le client éveillé pendant une demande, puis lance le compte à rebours du repos,
/// même si la demande est abandonnée en route.
pub(crate) struct Awake(Arc<WarmClaudeClient>);
impl Awake {
    pub(crate) fn new(client: &Arc<WarmClaudeClient>) -> Self {
        client.busy.fetch_add(1, Ordering::SeqCst);
        client.activity.fetch_add(1, Ordering::SeqCst);
        Self(client.clone())
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        self.0.busy.fetch_sub(1, Ordering::SeqCst);
        let mark = self.0.activity.fetch_add(1, Ordering::SeqCst) + 1;
        // Faible : un client remplacé doit pouvoir disparaître avant la fin du compte à rebours.
        let client = Arc::downgrade(&self.0);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                tokio::time::sleep(REST_AFTER).await;
                if let Some(client) = client.upgrade().filter(|c| c.activity.load(Ordering::SeqCst) == mark) {
                    client.rest().await;
                }
            });
        }
    }
}

impl WarmClaudeClient {
    pub fn new(account: Option<uuid::Uuid>) -> Result<Self> {
        let cmd_name = command_for_provider(&ProviderKind::Claude);
        let exe = resolve_executable(cmd_name)
            .ok_or_else(|| anyhow!("CLI '{}' not found in PATH", cmd_name))?;
        Ok(Self {
            exe,
            account,
            use_env: true,
            isolated: false,
            active: Arc::new(Mutex::new(None)),
            standby: Arc::new(Mutex::new(None)),
            history: Mutex::new(Vec::new()),
            home: parking_lot::Mutex::new(None),
            system: Default::default(),
            file_refused: Default::default(),
            busy: AtomicUsize::new(0),
            activity: AtomicU64::new(0),
        })
    }

    pub(crate) fn with_isolation(mut self, isolated: bool) -> Self {
        self.isolated = isolated;
        self
    }

    #[cfg(test)]
    fn for_test_exe(exe: PathBuf) -> Self {
        Self {
            exe,
            account: None,
            use_env: false,
            isolated: false,
            active: Arc::new(Mutex::new(None)),
            standby: Arc::new(Mutex::new(None)),
            history: Mutex::new(Vec::new()),
            home: parking_lot::Mutex::new(None),
            system: Default::default(),
            file_refused: Default::default(),
            busy: AtomicUsize::new(0),
            activity: AtomicU64::new(0),
        }
    }

    pub(crate) fn set_system(&self, system: &str) { *self.system.lock() = system.to_string(); }

    /// Pre-spawns a warm standby `claude -p --input-format stream-json` process while idle so
    /// the next command starts with 0ms process startup latency!
    pub async fn prewarm_session(&self, model: &str, effort: ReasoningEffort) -> Result<()> {
        let clean_model = model.trim();
        *self.home.lock() = Some((clean_model.to_string(), effort));
        // Verrou gardé jusqu'au bout : deux préparations en même temps ne lancent qu'un programme.
        let mut standby = self.standby.lock().await;
        if let Some(proc) = standby.as_ref()
            && proc.model == clean_model && proc.effort == effort && proc.is_alive().await
        {
            return Ok(());
        }
        let fresh = LiveClaudeProcess::spawn(self, clean_model, effort).await?;
        let old = standby.replace(fresh);
        drop(standby);
        if let Some(old_proc) = old {
            old_proc.shutdown().await;
        }
        Ok(())
    }

    /// Le modèle qui va sans doute servir : rien à lancer s'il est déjà là, en cours ou en réserve.
    pub async fn keep_ready(&self, model: &str, effort: ReasoningEffort) -> Result<()> {
        if let Some(p) = self.active.lock().await.as_ref() && p.model == model.trim() && p.effort == effort && p.is_alive().await {
            *self.home.lock() = Some((model.trim().to_string(), effort));
            // La conversation arrive au bout : la suivante se prépare pendant qu'il parle.
            if p.turns_sent < NEARLY_FULL { return Ok(()); }
        }
        self.prewarm_session(model, effort).await
    }

    /// Démarre d'avance le modèle fort quand la demande lui est destinée. Rien si un tour est en
    /// cours ou s'il est déjà là. Le ménage du repos s'en occupe ensuite.
    pub async fn warm_strong(&self, model: &str, effort: ReasoningEffort) -> Result<()> {
        // 1 : l'appelant lui-même.
        if self.busy.load(Ordering::SeqCst) > 1 { return Ok(()); }
        let mut active = self.active.lock().await;
        if let Some(p) = active.as_ref()
            && p.model == model && p.effort == effort && p.is_alive().await { return Ok(()); }
        if self.standby.lock().await.as_ref().is_some_and(|p| p.model == model && p.effort == effort) { return Ok(()); }
        let old = active.replace(LiveClaudeProcess::spawn(self, model, effort).await?);
        drop(active);
        if let Some(old) = old { old.shutdown().await; }
        Ok(())
    }

    /// Au repos : un seul Claude, prêt pour une demande simple. La conversation n'est pas perdue,
    /// `history` la redonne au programme suivant.
    async fn rest(&self) {
        let Some((model, effort)) = self.home.lock().clone() else { return };
        let mut active = self.active.lock().await;
        let mut standby = self.standby.lock().await;
        if self.busy.load(Ordering::SeqCst) > 0 { return; }
        let fits = |p: &LiveClaudeProcess| p.model == model && p.effort == effort;
        // La conversation en cours d'abord : tout ce qu'elle sait est déjà en cache. Au bout de sa vie, le remplaçant tout neuf.
        let mut extra = Vec::new();
        let ready = match standby.as_ref() { Some(p) => fits(p) && p.is_alive().await, None => false };
        let usable = match active.as_ref() { Some(p) => fits(p) && p.is_alive().await && !(ready && p.turns_sent >= FULL), None => false };
        if usable {
            extra.extend(standby.take());
        } else {
            extra.extend(active.take());
            if !ready {
                extra.extend(standby.take());
                match LiveClaudeProcess::spawn(self, &model, effort).await {
                    Ok(p) => *standby = Some(p),
                    Err(e) => tracing::warn!("Could not keep a Claude ready: {e:#}"),
                }
            }
        }
        drop((active, standby));
        for p in extra { p.shutdown().await; }
    }

    pub async fn send_turn(
        &self,
        req: &TurnRequest,
        delta_tx: Option<mpsc::UnboundedSender<TurnDelta>>,
    ) -> Result<TurnResponse> {
        // Au repos, on garde prêt le modèle qui vient de servir : c'est lui qui servira sans doute ensuite.
        if let Some(home) = self.home.lock().as_mut() { *home = (req.model.trim().to_string(), req.effort); }
        let refused = self.file_refused.load(Ordering::SeqCst);
        let first = self.send_once(req, delta_tx.clone()).await;
        if first.is_ok() || refused || !self.file_refused.load(Ordering::SeqCst) { return first; }
        // Ce Claude Code ne connaît pas l'option : même demande, à l'ancienne façon.
        tracing::warn!("--system-prompt-file refused, using the message instead");
        self.history.lock().await.pop();
        self.send_once(req, delta_tx).await
    }

    async fn send_once(
        &self,
        req: &TurnRequest,
        delta_tx: Option<mpsc::UnboundedSender<TurnDelta>>,
    ) -> Result<TurnResponse> {
        let started = Instant::now();
        let clean_model = req.model.trim();

        // Record the request before anything can cancel it.
        let earlier = {
            let mut history = self.history.lock().await;
            if req.new_session {
                history.clear();
            }
            let earlier = history.clone();
            let request = if req.images.is_empty() {
                req.prompt.clone()
            } else {
                format!("[{} screenshot(s) attached]\n{}", req.images.len(), req.prompt)
            };
            history.push((request, None));
            if history.len() > MAX_CLAUDE_HISTORY_TURNS {
                history.remove(0);
            }
            earlier
        };

        let mut proc = self.take_or_spawn_active(clean_model, req.effort, req.new_session).await?;

        // Include full SYSTEM_PROMPT once on turn 1 (or if system_prompt switched mid-session),
        // then omit on follow-up turns so Claude reuses its persistent KV-cached conversation!
        let include_sys = !req.system_prompt.is_empty() && proc.last_system_prompt != req.system_prompt;
        let mut prompt_text = String::new();
        if include_sys {
            prompt_text.push_str(&req.system_prompt);
            prompt_text.push_str("\n\n");
        }
        if proc.turns_sent == 0 {
            prompt_text.push_str(&earlier_turns_block(&earlier));
        }
        prompt_text.push_str(&req.prompt);
        let payload = build_claude_user_message(&prompt_text, &req.images);

        let (local_tx, mut local_rx) = mpsc::unbounded_channel::<TurnDelta>();
        let (done_tx, done_rx) = oneshot::channel::<ClaudeTurnDone>();
        {
            let mut guard = proc.active_turn.lock().await;
            *guard = Some(ActiveClaudeTurn {
                delta_tx: local_tx,
                fallback_text: String::new(),
                done_tx: Some(done_tx),
            });
        }

        let delta_fwd = delta_tx.clone();
        let collector = tokio::spawn(async move {
            let mut text = String::new();
            let mut thoughts = String::new();
            while let Some(d) = local_rx.recv().await {
                match &d {
                    TurnDelta::Thought(t) => thoughts.push_str(t),
                    TurnDelta::Text(t) => text.push_str(t),
                }
                if let Some(ref ext) = delta_fwd {
                    let _ = ext.send(d);
                }
            }
            (text, thoughts)
        });

        // Write NDJSON message line to warm Claude stdin
        let write_res = {
            let mut stdin = proc.stdin.lock().await;
            let line = format!("{}\n", payload);
            tokio::time::timeout(Duration::from_secs(10), async {
                stdin.write_all(line.as_bytes()).await?;
                stdin.flush().await?;
                Ok::<_, std::io::Error>(())
            })
            .await
        };

        let refused = |proc: &LiveClaudeProcess| if proc.from_file && proc.turns_sent == 0 { self.file_refused.store(true, Ordering::SeqCst); };
        if let Err(err) = write_res.map_err(|_| anyhow!("Claude stdin write timed out")).and_then(|r| r.map_err(anyhow::Error::from)) {
            proc.active_turn.lock().await.take();
            let _ = collector.await;
            refused(&proc);
            proc.shutdown().await;
            return Err(err);
        }

        let wait_res = tokio::time::timeout(Duration::from_secs(45), done_rx).await;
        let done = match wait_res {
            Ok(Ok(d)) => d,
            Ok(Err(_)) => {
                proc.active_turn.lock().await.take();
                let _ = collector.await;
                proc.shutdown().await;
                return Err(anyhow!("Claude stream-json turn channel closed"));
            }
            Err(_) => {
                proc.active_turn.lock().await.take();
                let _ = collector.await;
                proc.shutdown().await;
                return Err(anyhow!("Claude took more than 45 seconds to respond"));
            }
        };

        let (mut text, thoughts) = collector.await.unwrap_or_default();
        if text.trim().is_empty() {
            if !done.result_text.trim().is_empty() {
                text = done.result_text.clone();
            } else if !done.fallback_text.trim().is_empty() {
                text = done.fallback_text.clone();
            }
        }

        if done.is_error {
            if done.result_text.contains("exited before result") && text.trim() == done.result_text.trim() { refused(&proc); }
            proc.shutdown().await;
            let msg = if !done.result_text.trim().is_empty() {
                done.result_text
            } else {
                "Claude returned an error result".into()
            };
            return Err(anyhow!("Claude error: {msg}"));
        }

        if let Some(turn) = self.history.lock().await.last_mut() {
            turn.1 = Some(text.clone());
        }
        proc.turns_sent += 1;
        if include_sys {
            proc.last_system_prompt = req.system_prompt.clone();
        }
        if proc.is_alive().await {
            *self.active.lock().await = Some(proc);
        } else {
            proc.shutdown().await;
        }

        Ok(TurnResponse {
            raw_text: text,
            thoughts,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn take_or_spawn_active(
        &self,
        model: &str,
        effort: ReasoningEffort,
        new_session: bool,
    ) -> Result<LiveClaudeProcess> {
        let existing = self.active.lock().await.take();
        if let Some(proc) = existing {
            // Jamais servi : il convient aussi à une nouvelle conversation.
            if (!new_session || proc.turns_sent == 0)
                && proc.model == model
                && proc.effort == effort
                && proc.is_alive().await
            {
                return Ok(proc);
            }
            proc.shutdown().await;
        }

        let standby = self.standby.lock().await.take();
        if let Some(proc) = standby {
            if proc.model == model && proc.effort == effort && proc.is_alive().await {
                tracing::debug!("Using pre-warmed standby Claude stream-json process (0ms spawn!)");
                return Ok(proc);
            }
            if proc.model != model && proc.is_alive().await {
                // Prêt pour l'autre modèle du mode auto.
                *self.standby.lock().await = Some(proc);
            } else {
                proc.shutdown().await;
            }
        }

        LiveClaudeProcess::spawn(self, model, effort).await
    }

    pub async fn cancel_active_turn(&self) {
        if let Some(proc) = self.active.lock().await.take() {
            tokio::spawn(async move {
                proc.shutdown().await;
            });
        }
    }

    pub async fn shutdown(&self) {
        if let Some(proc) = self.active.lock().await.take() {
            proc.shutdown().await;
        }
        if let Some(proc) = self.standby.lock().await.take() {
            proc.shutdown().await;
        }
    }
}

/// Tells a new process what happened before it started.
fn earlier_turns_block(turns: &[PastTurn]) -> String {
    if turns.is_empty() {
        return String::new();
    }
    let mut block = String::from("[EARLIER IN THIS SESSION: context only, do not repeat these actions]\n");
    for (request, reply) in turns {
        let reply = reply.as_deref().unwrap_or("(no reply recorded)");
        block.push_str(&format!("REQUEST: {request}\nYOUR REPLY: {reply}\n"));
    }
    block.push_str("[CURRENT REQUEST]\n");
    block
}

pub(crate) fn build_claude_stream_args(model: &str, effort: ReasoningEffort) -> Vec<String> {
    let mut args = vec![
        "-p".to_string(),
        "--input-format".into(),
        "stream-json".into(),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
        "--tools".into(),
        "".into(),
        "--strict-mcp-config".into(),
        "--disable-slash-commands".into(),
        "--no-session-persistence".into(),
        "--system-prompt".into(),
        compact_base_prompt(),
        "--effort".into(),
        claude_effort_arg(effort).into(),
    ];
    if !model.is_empty() && model != "default" {
        args.push("--model".into());
        args.push(model.to_string());
    }
    args
}

pub(crate) fn claude_effort_arg(effort: ReasoningEffort) -> &'static str {
    match effort {
        ReasoningEffort::None => "low",
        other => other.as_str(),
    }
}

pub(crate) fn build_claude_user_message(prompt_text: &str, images: &[ChatImage]) -> Value {
    let mut content = Vec::with_capacity(images.len() + 1);
    for img in images {
        content.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": img.mime_type,
                "data": img.base64_data
            }
        }));
    }
    content.push(json!({
        "type": "text",
        "text": prompt_text
    }));
    json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": content
        }
    })
}

enum ClaudeStreamEvent {
    ThinkingDelta(String),
    TextDelta(String),
    AssistantFallback(String),
    Result { is_error: bool, text: String },
    Other,
}

fn parse_claude_stream_line(evt: &Value) -> ClaudeStreamEvent {
    let etype = evt.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match etype {
        "stream_event" => {
            if let Some(delta) = evt.pointer("/event/delta") {
                let dtype = delta.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if dtype == "thinking_delta" {
                    if let Some(th) = delta.get("thinking").and_then(|v| v.as_str()) {
                        if !th.is_empty() {
                            return ClaudeStreamEvent::ThinkingDelta(th.to_string());
                        }
                    }
                } else if dtype == "text_delta" {
                    if let Some(tx) = delta.get("text").and_then(|v| v.as_str()) {
                        if !tx.is_empty() {
                            return ClaudeStreamEvent::TextDelta(tx.to_string());
                        }
                    }
                }
            }
            ClaudeStreamEvent::Other
        }
        "assistant" => {
            let mut out = String::new();
            if let Some(arr) = evt.pointer("/message/content").and_then(|v| v.as_array()) {
                for block in arr {
                    if block.get("type").and_then(|v| v.as_str()) == Some("text") {
                        if let Some(t) = block.get("text").and_then(|v| v.as_str()) {
                            out.push_str(t);
                        }
                    }
                }
            }
            ClaudeStreamEvent::AssistantFallback(out)
        }
        "result" => {
            let is_error = evt
                .get("is_error")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
                || evt.get("subtype").and_then(|v| v.as_str()) == Some("error_during_execution");
            let text = evt
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            ClaudeStreamEvent::Result { is_error, text }
        }
        _ => ClaudeStreamEvent::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Wraps a Python script in something that can be started like the Claude CLI.
    fn python_shim(script: &Path) -> PathBuf {
        #[cfg(windows)]
        {
            let shim = script.with_extension("cmd");
            std::fs::write(&shim, format!("@echo off\r\npython \"{}\" %*\r\n", script.display())).unwrap();
            shim
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let shim = script.with_extension("sh");
            std::fs::write(&shim, format!("#!/bin/sh\nexec python3 \"{}\" \"$@\"\n", script.display())).unwrap();
            std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
            shim
        }
    }

    #[test]
    fn builds_stream_json_args_and_multimodal_user_messages() {
        let args = build_claude_stream_args("claude-sonnet-5-6", ReasoningEffort::XHigh);
        assert!(args.contains(&"--input-format".to_string()));
        assert!(args.contains(&"--strict-mcp-config".to_string()));
        assert!(args.contains(&"--disable-slash-commands".to_string()));
        assert!(args.contains(&"xhigh".to_string()));
        assert!(args.contains(&"claude-sonnet-5-6".to_string()));
        let off_args = build_claude_stream_args("claude-sonnet-5-6", ReasoningEffort::None);
        assert!(off_args.windows(2).any(|w| w == ["--effort", "low"]));

        let msg = build_claude_user_message(
            "Click Send",
            &[ChatImage {
                mime_type: "image/jpeg".into(),
                base64_data: "abc123".into(),
            }],
        );
        assert_eq!(msg["type"], "user");
        assert_eq!(msg["message"]["role"], "user");
        assert_eq!(msg["message"]["content"][0]["type"], "image");
        assert_eq!(msg["message"]["content"][0]["source"]["media_type"], "image/jpeg");
        assert_eq!(msg["message"]["content"][0]["source"]["data"], "abc123");
        assert_eq!(msg["message"]["content"][1]["type"], "text");
        assert_eq!(msg["message"]["content"][1]["text"], "Click Send");
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn linux_isolation_applies_to_standby_and_replacement_processes() {
        let dir = std::env::temp_dir().join(format!("buadive-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        std::fs::write(&script, r#"import json, sys
for line in sys.stdin:
    print(json.dumps({"type":"result", "result":json.dumps(sys.argv[1:])}), flush=True)
"#).unwrap();
        let exe = python_shim(&script);
        for isolated in [false, true] {
            let client = WarmClaudeClient::for_test_exe(exe.clone()).with_isolation(isolated);
            client.prewarm_session("sonnet", ReasoningEffort::Low).await.unwrap();
            for model in ["sonnet", "opus"] {
                let request = TurnRequest {
                    system_prompt: String::new(),
                    prompt: "Check arguments".into(),
                    images: vec![],
                    model: model.into(),
                    effort: ReasoningEffort::Low,
                    codex_fast: false,
                    new_session: true,
                };
                let reply = client.send_turn(&request, None).await.unwrap();
                let args: Vec<String> = serde_json::from_str(&reply.raw_text).unwrap();
                let mut expected = build_claude_stream_args(model, request.effort);
                if isolated {
                    expected.push("--safe-mode".into());
                }
                assert_eq!(args, expected);
            }
            client.shutdown().await;
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Un Claude Code trop vieux refuse l'option et s'arrête : la demande passe quand même.
    #[tokio::test]
    async fn the_instructions_go_in_the_real_system_prompt_with_a_fallback() {
        let dir = std::env::temp_dir().join(format!("buadive-file-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        for old in [false, true] {
            let script = dir.join(format!("mock_{old}.py"));
            std::fs::write(&script, format!(r#"import sys, json
a = sys.argv
if {} and "--system-prompt-file" in a: sys.exit(1)
sys_text = open(a[a.index("--system-prompt-file") + 1], encoding="utf-8").read() if "--system-prompt-file" in a else ""
for line in sys.stdin:
    text = json.loads(line)["message"]["content"][-1]["text"]
    print(json.dumps({{"type":"result","is_error":False,"result":json.dumps(["CONSIGNES é" in sys_text, "CONSIGNES é" in text, text])}}), flush=True)
"#, if old { "True" } else { "False" })).unwrap();
            let client = WarmClaudeClient::for_test_exe(python_shim(&script));
            client.set_system("CONSIGNES é");
            for (i, prompt) in ["un", "deux"].iter().enumerate() {
                let request = TurnRequest { system_prompt: "CONSIGNES é".into(), prompt: prompt.to_string(), images: vec![], model: "sonnet".into(), effort: ReasoningEffort::Low, codex_fast: false, new_session: i == 0 };
                let got: (bool, bool, String) = serde_json::from_str(&client.send_turn(&request, None).await.unwrap().raw_text).unwrap();
                // Dans le fichier, ou dans le premier message seulement. Jamais les deux.
                assert_eq!((got.0, got.1), (!old, old && i == 0), "old={old} {got:?}");
                assert!(got.2.ends_with(prompt), "{got:?}");
            }
            client.shutdown().await;
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Simulation : 12 demandes difficiles de 3 tours, une conversation neuve tous les 10 tours, comme sur une vraie matinée.
    /// Compte les programmes lancés, et ceux que l'utilisateur doit attendre.
    #[tokio::test]
    async fn the_model_that_serves_is_the_one_kept_ready() {
        let dir = std::env::temp_dir().join(format!("buadive-chaud-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        std::fs::write(&script, r#"import sys, json
for line in sys.stdin:
    print(json.dumps({"type":"result","is_error":False,"result":"ok"}), flush=True)
"#).unwrap();
        let low = ReasoningEffort::Low;
        let play = async |by_habit: bool| {
            let client = Arc::new(WarmClaudeClient::for_test_exe(python_shim(&script)));
            // Chaque programme vu est retenu : sans cela, l'adresse d'un programme fermé resservait au suivant et deux n'en faisaient qu'un.
            let held = std::cell::RefCell::new(Vec::new());
            let id = |p: &Option<LiveClaudeProcess>| p.as_ref().map(|p| { let at = Arc::as_ptr(&p.child) as usize; if !held.borrow().iter().any(|c| Arc::as_ptr(c) as usize == at) { held.borrow_mut().push(p.child.clone()); } at });
            let (mut seen, mut cold, mut turns) = (std::collections::HashSet::new(), 0, 0);
            for ask in 0..12 {
                // Il commence à parler.
                if by_habit && ask > 0 { client.keep_ready("fort", low).await.unwrap(); } else { client.prewarm_session("rapide", low).await.unwrap(); client.warm_strong("fort", low).await.unwrap(); }
                for _ in 0..3 {
                    let before = [id(&*client.active.lock().await), id(&*client.standby.lock().await)];
                    seen.extend(before.iter().flatten().copied());
                    let fresh = turns == 10;
                    if fresh { turns = 0; }
                    let req = TurnRequest { system_prompt: String::new(), prompt: "x".into(), images: vec![], model: "fort".into(), effort: low, codex_fast: false, new_session: fresh };
                    client.send_turn(&req, None).await.unwrap();
                    turns += 1;
                    let now = id(&*client.active.lock().await);
                    if !before.contains(&now) { cold += 1; }
                    seen.extend(now);
                    // Au 7e tour, la conversation suivante se prépare.
                    if turns == 7 { client.prewarm_session(if by_habit { "fort" } else { "rapide" }, low).await.unwrap(); }
                }
                client.rest().await;
            }
            client.shutdown().await;
            (seen.len(), cold)
        };
        let (old, new) = (play(false).await, play(true).await);
        println!("programmes lancés / attendus : avant {old:?}, après {new:?}");
        assert!(new.0 < old.0 && new.1 == 0 && old.1 > 0, "avant {old:?}, après {new:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn at_rest_only_the_last_model_stays_and_it_remembers() {
        let dir = std::env::temp_dir().join(format!("buadive-rest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        std::fs::write(&script, r#"import sys, json
for line in sys.stdin:
    text = json.loads(line)["message"]["content"][-1]["text"]
    print(json.dumps({"type":"result","is_error":False,"result":sys.argv[sys.argv.index("--model") + 1] + "<" + text + ">"}), flush=True)
"#).unwrap();
        let client = Arc::new(WarmClaudeClient::for_test_exe(python_shim(&script)));
        let turn = |model: &str, prompt: &str| TurnRequest {
            system_prompt: String::new(), prompt: prompt.into(), images: vec![], model: model.into(),
            effort: ReasoningEffort::Low, codex_fast: false, new_session: false,
        };
        let count = async || {
            let (a, s) = (client.active.lock().await, client.standby.lock().await);
            (a.as_ref().map(|p| p.model.clone()), s.as_ref().map(|p| p.model.clone()))
        };
        // Deux préparations en même temps : un seul programme.
        let (a, b) = tokio::join!(client.prewarm_session("haiku", ReasoningEffort::Low), client.prewarm_session("haiku", ReasoningEffort::Low));
        a.and(b).unwrap();
        assert_eq!(count().await, (None, Some("haiku".into())));
        // Une demande difficile : les deux modèles, le temps du travail.
        client.send_turn(&turn("sonnet", "dessine un lac"), None).await.unwrap();
        assert_eq!(count().await, (Some("sonnet".into()), Some("haiku".into())));
        // Pas de ménage pendant une demande.
        let awake = Awake::new(&client);
        client.rest().await;
        assert_eq!(count().await, (Some("sonnet".into()), Some("haiku".into())));
        drop(awake);
        // Le dernier modèle utilisé reste prêt, un seul.
        client.rest().await;
        assert_eq!(count().await, (Some("sonnet".into()), None));
        let reply = client.send_turn(&turn("haiku", "encore"), None).await.unwrap().raw_text;
        assert!(reply.starts_with("haiku<") && reply.contains("dessine un lac") && reply.contains("encore"), "{reply}");
        // Le même modèle en double : un seul reste, et rien n'est relancé.
        client.prewarm_session("haiku", ReasoningEffort::Low).await.unwrap();
        client.rest().await;
        assert_eq!(count().await, (Some("haiku".into()), None), "la conversation en cache est gardée");
        client.prewarm_session("haiku", ReasoningEffort::Low).await.unwrap();
        // Démarré d'avance : le même programme sert au premier tour, même pour une nouvelle conversation.
        {
            let _awake = Awake::new(&client);
            client.warm_strong("sonnet", ReasoningEffort::Low).await.unwrap();
        }
        let id = |a: &Option<LiveClaudeProcess>| a.as_ref().map(|p| Arc::as_ptr(&p.child) as usize);
        let early = id(&*client.active.lock().await);
        let mut first = turn("sonnet", "dessine");
        first.new_session = true;
        client.send_turn(&first, None).await.unwrap();
        assert!(early.is_some() && early == id(&*client.active.lock().await));
        assert_eq!(count().await, (Some("sonnet".into()), Some("haiku".into())));
        // Tout a été arrêté (« stop ») : un Claude est de nouveau prêt.
        client.shutdown().await;
        client.rest().await;
        assert_eq!(count().await, (None, Some("sonnet".into())));
        client.shutdown().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn persistent_warm_claude_reuses_process_streams_deltas_and_caches_system_prompt() {
        // Spawn a mock Python script speaking Claude Code's exact stream-json NDJSON protocol
        let dir = std::env::temp_dir().join(format!("buadive-mock-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let py_script = dir.join("mock_claude.py");
        std::fs::write(
            &py_script,
            r#"import sys, json, os
turn = 0
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    turn += 1
    blocks = msg["message"]["content"]
    has_img = any(b.get("type") == "image" for b in blocks)
    txt = next((b.get("text", "") for b in blocks if b.get("type") == "text"), "")
    has_sys = "SYS_CONTRACT" in txt
    print(json.dumps({"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":f"t{turn}"}}}), flush=True)
    out = json.dumps({"done": f"pid={os.getpid()} turn={turn} img={has_img} sys={has_sys}"})
    print(json.dumps({"type":"stream_event","event":{"delta":{"type":"text_delta","text":out}}}), flush=True)
    print(json.dumps({"type":"result","is_error":False,"result":out}), flush=True)
"#,
        )
        .unwrap();
        let client = WarmClaudeClient::for_test_exe(python_shim(&py_script));
        let (tx, mut rx) = mpsc::unbounded_channel();

        // Turn 1: sends SYS_CONTRACT + image
        let r1 = client
            .send_turn(
                &TurnRequest {
                    system_prompt: "SYS_CONTRACT".into(),
                    prompt: "Step 1".into(),
                    images: vec![ChatImage {
                        mime_type: "image/jpeg".into(),
                        base64_data: "AAAA".into(),
                    }],
                    model: "claude-sonnet-5-6".into(),
                    effort: ReasoningEffort::Low,
                    codex_fast: false,
                    new_session: true,
                },
                Some(tx.clone()),
            )
            .await
            .unwrap();
        assert!(r1.raw_text.contains("turn=1"), "r1={}", r1.raw_text);
        assert!(r1.raw_text.contains("img=True"), "r1={}", r1.raw_text);
        assert!(r1.raw_text.contains("sys=True"), "r1={}", r1.raw_text);
        assert_eq!(r1.thoughts, "t1");

        // Turn 2: reuses the EXACT SAME warm process (turn=2, same PID!) and skips re-sending SYS_CONTRACT!
        let r2 = client
            .send_turn(
                &TurnRequest {
                    system_prompt: "SYS_CONTRACT".into(),
                    prompt: "Step 2".into(),
                    images: vec![],
                    model: "claude-sonnet-5-6".into(),
                    effort: ReasoningEffort::Low,
                    codex_fast: false,
                    new_session: false,
                },
                Some(tx),
            )
            .await
            .unwrap();
        assert!(r2.raw_text.contains("turn=2"), "r2={}", r2.raw_text);
        assert!(r2.raw_text.contains("img=False"), "r2={}", r2.raw_text);
        assert!(r2.raw_text.contains("sys=False"), "r2={}", r2.raw_text);
        assert_eq!(r2.thoughts, "t2");

        // Verify live deltas streamed through the channel
        let mut got_thought = false;
        while let Ok(d) = rx.try_recv() {
            if matches!(d, TurnDelta::Thought(_)) {
                got_thought = true;
            }
        }
        assert!(got_thought);

        client.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Correcting the user's request mid-turn kills the process that holds the conversation.
    #[tokio::test]
    async fn a_cancelled_turn_does_not_lose_the_earlier_steps() {
        let dir = std::env::temp_dir().join(format!("buadive-mock-claude-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock_claude.py");
        // Replies with everything it was sent, except to a prompt containing HANG.
        std::fs::write(
            &script,
            r#"import sys, json
for line in sys.stdin:
    text = json.loads(line)["message"]["content"][-1]["text"]
    print(json.dumps({"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":"received"}}}), flush=True)
    if "HANG" not in text.split("CURRENT:")[-1]:
        print(json.dumps({"type":"result","is_error":False,"result":"REPLY<" + text + ">"}), flush=True)
"#,
        )
        .unwrap();
        let client = WarmClaudeClient::for_test_exe(python_shim(&script));
        let request = |prompt: &str, new_session| TurnRequest {
            system_prompt: "SYS_CONTRACT".into(),
            prompt: format!("CURRENT:{prompt}"),
            images: vec![],
            model: "claude-sonnet-5-6".into(),
            effort: ReasoningEffort::Low,
            codex_fast: false,
            new_session,
        };

        client.send_turn(&request("open mail", true), None).await.unwrap();

        // The user corrects the request while Claude is still working on it.
        let (tx, mut rx) = mpsc::unbounded_channel();
        let interrupted = request("HANG write to Bob", false);
        tokio::select! {
            _ = client.send_turn(&interrupted, Some(tx)) => panic!("the mock never answers this"),
            received = rx.recv() => assert!(received.is_some()),
        }
        client.cancel_active_turn().await;

        let r = client.send_turn(&request("write to Ann", false), None).await.unwrap().raw_text;
        assert!(r.contains("SYS_CONTRACT"), "{r}");
        assert!(r.contains("open mail") && r.contains("REPLY<"), "{r}");
        assert!(r.contains("write to Bob"), "{r}");
        assert!(r.ends_with("CURRENT:write to Ann>"), "{r}");

        // The new process now knows the earlier steps, so they are sent only once.
        let r = client.send_turn(&request("send it", false), None).await.unwrap().raw_text;
        assert_eq!(r, "REPLY<CURRENT:send it>");

        // A new session starts without them.
        client.cancel_active_turn().await;
        let r = client.send_turn(&request("open maps", true), None).await.unwrap().raw_text;
        assert!(!r.contains("mail") && !r.contains("Ann"), "{r}");

        client.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
