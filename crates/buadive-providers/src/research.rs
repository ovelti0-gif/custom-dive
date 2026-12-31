//! Une question à part, sans toucher à la conversation en cours : avec la recherche du fournisseur (`research`),
//! ou sans aucun outil (`think`). Programme officiel et compte de l'utilisateur, ou sa propre clé.
use buadive_core::sayf;
use buadive_core::persona::say;
use crate::discovery::{account_env, command_for_provider, resolve_executable, spawn_cli_command};
use crate::types::TurnRequest;
use anyhow::{Context, Result, anyhow, bail, ensure};
use buadive_core::{ByokConfig, ProviderKind, ReasoningEffort, family::Family, usage};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Avec qui travailler. Une copie par tâche, rien de partagé.
#[derive(Debug, Clone)]
pub struct Desk {
    pub kind: ProviderKind,
    pub byok: ByokConfig,
    pub account: Option<uuid::Uuid>,
    pub isolated: bool,
    pub fast: String,
    pub strong: String,
    /// Programme à la place du vrai, pour les essais.
    pub exe: Option<PathBuf>,
}

impl Desk {
    pub fn of(cfg: &buadive_core::AppConfig) -> Self {
        let (fast, strong) = cfg.models();
        Self { kind: cfg.provider.clone(), byok: cfg.api().clone(), account: cfg.account_id(&cfg.provider).filter(|_| !cfg.provider.is_byok()), isolated: cfg.cli_isolation_enabled(), fast, strong, exe: None }
    }
    pub fn abilities(&self) -> buadive_core::abilities::Abilities { buadive_core::abilities::of(&self.kind, &self.byok) }
    pub fn name(&self) -> &'static str { self.kind.short_name() }
    fn program(&self) -> Result<PathBuf> {
        self.exe.clone().or_else(|| resolve_executable(command_for_provider(&self.kind))).ok_or_else(|| anyhow!("{}", sayf!("{} est introuvable sur ce PC", "{} was not found on this PC", self.name())))
    }
}

/// Ce que raconte une recherche pendant qu'elle avance.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Searching(String),
    Opening(String),
    /// Résultat brut d'un outil : la preuve qu'un lien ou une phrase a été vu.
    Proof(Value),
    Text(String),
}
type Tell<'a> = &'a mut (dyn FnMut(Said) + Send);

pub struct Ask<'a> { pub role: &'a str, pub prompt: &'a str, pub model: &'a str, /// Peut ouvrir les pages lui-même, en plus de chercher.
    pub open: bool, pub searches: u32 }

/// Une page web piégée ne doit pas faire visiter les appareils de la maison.
const RULES: &str = r#"{"permissions":{"deny":["WebFetch(domain:localhost)","WebFetch(domain:127.0.0.1)","WebFetch(domain:0.0.0.0)","WebFetch(domain:[::1])","WebFetch(domain:*.local)","WebFetch(domain:*.lan)","WebFetch(domain:*.home)","WebFetch(domain:192.168.0.1)","WebFetch(domain:192.168.1.1)","WebFetch(domain:192.168.1.254)","WebFetch(domain:10.0.0.1)"]}}"#;

struct Scratch(PathBuf);
impl Scratch { fn new() -> Result<Self> { let d = std::env::temp_dir().join(format!("assistant-{}", uuid::Uuid::new_v4())); std::fs::create_dir_all(&d)?; Ok(Self(d)) } }
impl Drop for Scratch { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

/// Compte les jetons même quand la recherche est coupée avant son bilan.
#[derive(Default)]
struct Spent { input: u64, write: u64, read: u64, output: u64, told: bool }
impl Drop for Spent {
    fn drop(&mut self) {
        if !self.told && self.input + self.write + self.read + self.output > 0 {
            usage::record(&json!({ "input_tokens": self.input, "cache_creation_input_tokens": self.write, "cache_read_input_tokens": self.read, "output_tokens": self.output }));
        }
    }
}

/// Avec la recherche du fournisseur. Une erreur dit clairement ce qui manque.
pub async fn research(desk: &Desk, ask: &Ask<'_>, tell: Tell<'_>) -> Result<()> {
    match desk.kind {
        ProviderKind::Claude => claude(desk, ask, true, tell).await,
        ProviderKind::Codex => codex(desk, ask, true, tell).await,
        ProviderKind::AnthropicByok => anthropic(desk, ask, tell).await,
        ProviderKind::OpenAiByok => openai(desk, ask, tell).await,
        ProviderKind::GeminiByok => gemini(desk, ask, tell).await,
        _ => bail!("{}", sayf!("{} n'a pas de recherche web utilisable ici", "{} has no web search usable here", desk.name())),
    }
}

/// Une réponse, sans outil et sans mémoire.
pub async fn think(desk: &Desk, ask: &Ask<'_>) -> Result<String> {
    let mut out = String::new();
    match desk.kind {
        ProviderKind::Claude => { let mut t = |s: Said| if let Said::Text(t) = s { out.push_str(&t); }; claude(desk, ask, false, &mut t).await?; }
        ProviderKind::Codex => { let mut t = |s: Said| if let Said::Text(t) = s { out.push_str(&t); }; codex(desk, ask, false, &mut t).await?; }
        _ => {
            // Un moteur neuf : la conversation principale garde le sien.
            let engine = crate::ProviderEngine::new().for_account(desk.account).with_cli_isolation(desk.isolated);
            let req = TurnRequest { system_prompt: ask.role.into(), prompt: ask.prompt.into(), images: vec![], model: ask.model.into(), effort: ReasoningEffort::Low, codex_fast: false, new_session: true };
            let sent = engine.send_turn(&desk.kind, &desk.byok, &req, None).await;
            engine.shutdown_all().await;
            out = sent?.raw_text;
        }
    }
    ensure!(!out.trim().is_empty(), "{}", sayf!("{} n'a rien répondu", "{} gave no answer", desk.name()));
    Ok(out)
}

/// Le programme lancé, sa demande déjà écrite, prêt à être lu ligne par ligne.
async fn launch(desk: &Desk, dir: &Scratch, args: &[&str], prompt: &str) -> Result<(tokio::process::Child, Option<Family>, tokio::io::Lines<BufReader<tokio::process::ChildStdout>>)> {
    let mut cmd = spawn_cli_command(&desk.program()?, args);
    cmd.current_dir(&dir.0).env_clear().envs(account_env(&desk.kind, desk.account)?).kill_on_drop(true).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd.spawn().with_context(|| sayf!("{} ne se lance pas", "{} doesn't start", desk.name()))?;
    // Fermé en sortant d'ici, avec tous ses enfants.
    let family = Family::of(&child);
    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("{}", sayf!("{} ne se lance pas", "{} doesn't start", desk.name())))?;
    let lines = BufReader::new(child.stdout.take().ok_or_else(|| anyhow!("{}", sayf!("{} ne se lance pas", "{} doesn't start", desk.name())))?).lines();
    stdin.write_all(prompt.as_bytes()).await.with_context(|| sayf!("{} s'est fermé tout de suite", "{} closed right away", desk.name()))?;
    drop(stdin);
    Ok((child, family, lines))
}

async fn claude(desk: &Desk, ask: &Ask<'_>, web: bool, tell: Tell<'_>) -> Result<()> {
    let dir = Scratch::new()?;
    std::fs::write(dir.0.join("rules.json"), RULES)?;
    let tools: &[&str] = match (web, ask.open) { (false, _) => &[""], (true, true) => &["WebSearch", "WebFetch"], (true, false) => &["WebSearch"] };
    let mut args = vec!["--safe-mode", "--settings", "rules.json", "-p", "--tools"];
    args.extend(tools);
    if web { args.push("--allowedTools"); args.extend(tools); }
    args.extend(["--permission-mode", "dontAsk", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--effort", "low", "--model", ask.model, "--system-prompt", ask.role]);
    let (_child, _family, mut lines) = launch(desk, &dir, &args, ask.prompt).await?;
    let mut spent = Spent::default();
    let mut streamed = false;
    while let Some(line) = lines.next_line().await? {
        let Ok(e) = serde_json::from_str::<Value>(line.trim()) else { continue };
        match e["type"].as_str().unwrap_or("") {
            "stream_event" => {
                let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
                match e["event"]["type"].as_str().unwrap_or("") {
                    "message_start" => { let u = &e["event"]["message"]["usage"]; spent.input += n(u, "input_tokens"); spent.write += n(u, "cache_creation_input_tokens"); spent.read += n(u, "cache_read_input_tokens"); }
                    "message_delta" => spent.output += n(&e["event"]["usage"], "output_tokens"),
                    _ => if let Some(t) = e["event"]["delta"]["text"].as_str() { streamed = true; tell(Said::Text(t.into())); }
                }
            }
            "assistant" => for b in e["message"]["content"].as_array().into_iter().flatten() {
                match b["type"].as_str().unwrap_or("") {
                    "tool_use" => tell(match b["name"].as_str().unwrap_or("") { "WebSearch" => Said::Searching(b["input"]["query"].as_str().unwrap_or("").into()), _ => Said::Opening(b["input"]["url"].as_str().unwrap_or("").into()) }),
                    "text" if !streamed => tell(Said::Text(b["text"].as_str().unwrap_or("").into())),
                    _ => {}
                }
            },
            "user" => for r in e["message"]["content"].as_array().into_iter().flatten().filter(|r| r["type"] == "tool_result" && r["is_error"] != true) { tell(Said::Proof(json!([r["content"], e["tool_use_result"]]))); },
            "result" => {
                usage::record(&e["usage"]);
                spent.told = true;
                if e["is_error"] == true { bail!(trouble(desk.name(), e["result"].as_str().unwrap_or(""))); }
                return Ok(());
            }
            _ => {}
        }
    }
    bail!("{}", sayf!("{} s'est arrêté avant la fin", "{} stopped before the end", desk.name()))
}

async fn codex(desk: &Desk, ask: &Ask<'_>, web: bool, tell: Tell<'_>) -> Result<()> {
    let dir = Scratch::new()?;
    let search = format!("web_search=\"{}\"", if web { "live" } else { "disabled" });
    let mut args = vec!["exec", "--json", "--skip-git-repo-check", "--sandbox", "read-only", "--ephemeral"];
    if desk.isolated { args.push("--ignore-user-config"); }
    args.extend(["-c", &search, "-c", "model_reasoning_effort=\"low\"", "--model", ask.model, "-"]);
    let (_child, _family, mut lines) = launch(desk, &dir, &args, &format!("{}\n\n{}", ask.role, ask.prompt)).await?;
    let mut spoke = false;
    while let Some(line) = lines.next_line().await? {
        let Ok(e) = serde_json::from_str::<Value>(line.trim()) else { continue };
        let item = &e["item"];
        match (e["type"].as_str().unwrap_or(""), item["type"].as_str().unwrap_or("")) {
            ("item.started", "web_search") => tell(Said::Searching(item["query"].as_str().unwrap_or("").into())),
            // Les adresses trouvées ne sont pas toujours données : les liens cités seront ouverts par notre lecteur.
            ("item.completed", "web_search") => tell(Said::Proof(item.clone())),
            ("item.completed", "agent_message") => { spoke = true; tell(Said::Text(format!("{}\n", item["text"].as_str().unwrap_or("")))); }
            ("turn.completed", _) => {
                let u = &e["usage"];
                let (all, kept) = (u["input_tokens"].as_u64().unwrap_or(0), u["cached_input_tokens"].as_u64().unwrap_or(0));
                usage::record(&json!({ "input_tokens": all.saturating_sub(kept), "cache_read_input_tokens": kept, "output_tokens": u["output_tokens"] }));
                return Ok(());
            }
            ("turn.failed" | "error", _) => bail!(trouble(desk.name(), e["error"]["message"].as_str().or(e["message"].as_str()).unwrap_or(""))),
            _ => {}
        }
    }
    ensure!(spoke, "{}", sayf!("{} s'est arrêté avant la fin", "{} stopped before the end", desk.name()));
    Ok(())
}

fn web() -> Result<reqwest::Client> { Ok(reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(150)).build()?) }
/// Réponse JSON, ou une phrase claire. Jamais la clé dans le message.
async fn json_of(desk: &Desk, r: reqwest::RequestBuilder) -> Result<Value> {
    let r = r.send().await.map_err(|e| anyhow!("{}", sayf!("{} ne répond pas ({})", "{} is not answering ({})", desk.name(), if e.is_timeout() { "trop long" } else { "connexion" })))?;
    let ok = r.status().is_success();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    if !ok { bail!(trouble(desk.name(), v["error"]["message"].as_str().or(v[0]["error"]["message"].as_str()).unwrap_or(""))); }
    Ok(v)
}
fn key(k: &str, desk: &Desk) -> Result<String> { let k = k.trim(); ensure!(!k.is_empty(), "{}", sayf!("La clé de {} manque : ajoute-la dans Réglages, Comptes IA", "The key for {} is missing: add it in Settings, Providers", desk.name())); Ok(k.into()) }

async fn anthropic(desk: &Desk, ask: &Ask<'_>, tell: Tell<'_>) -> Result<()> {
    let base = desk.byok.anthropic_base_url.trim().trim_end_matches('/');
    let url = format!("{}/v1/messages", if base.is_empty() { "https://api.anthropic.com" } else { base }.trim_end_matches("/v1"));
    let mut messages = vec![json!({ "role": "user", "content": ask.prompt })];
    // Une longue recherche peut s'interrompre : on la reprend telle quelle.
    for _ in 0..4 {
        let body = json!({ "model": ask.model, "max_tokens": 8_000, "system": ask.role, "messages": messages, "tools": [{ "type": "web_search_20250305", "name": "web_search", "max_uses": ask.searches }] });
        let v = json_of(desk, web()?.post(&url).header("x-api-key", key(&desk.byok.anthropic_api_key, desk)?).header("anthropic-version", "2023-06-01").json(&body)).await?;
        usage::record(&v["usage"]);
        for b in v["content"].as_array().into_iter().flatten() {
            match b["type"].as_str().unwrap_or("") {
                "server_tool_use" => tell(Said::Searching(b["input"]["query"].as_str().unwrap_or("").into())),
                "web_search_tool_result" => tell(Said::Proof(b["content"].clone())),
                "text" => tell(Said::Text(b["text"].as_str().unwrap_or("").into())),
                _ => {}
            }
        }
        if v["stop_reason"] != "pause_turn" { return Ok(()); }
        messages.push(json!({ "role": "assistant", "content": v["content"] }));
    }
    Ok(())
}

async fn openai(desk: &Desk, ask: &Ask<'_>, tell: Tell<'_>) -> Result<()> {
    ensure!(!buadive_core::abilities::custom_server(&desk.byok), "{}", say("Ce serveur n'a pas de recherche web", "This server has no web search"));
    openai_at(desk, ask, tell, "https://api.openai.com/v1").await
}
async fn openai_at(desk: &Desk, ask: &Ask<'_>, tell: Tell<'_>, base: &str) -> Result<()> {
    let body = json!({ "model": ask.model, "instructions": ask.role, "input": ask.prompt, "reasoning": { "effort": "low" }, "tools": [{ "type": "web_search" }], "include": ["web_search_call.action.sources"] });
    let v = json_of(desk, web()?.post(format!("{base}/responses")).bearer_auth(key(&desk.byok.openai_api_key, desk)?).json(&body)).await?;
    let u = &v["usage"];
    let kept = u["input_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0);
    usage::record(&json!({ "input_tokens": u["input_tokens"].as_u64().unwrap_or(0).saturating_sub(kept), "cache_read_input_tokens": kept, "output_tokens": u["output_tokens"] }));
    // Les preuves d'abord : le texte est jugé avec elles.
    let items: Vec<&Value> = v["output"].as_array().into_iter().flatten().collect();
    for i in items.iter().filter(|i| i["type"] == "web_search_call") {
        tell(Said::Searching(i["action"]["queries"][0].as_str().or(i["action"]["query"].as_str()).unwrap_or("").into()));
        tell(Said::Proof(i["action"].clone()));
    }
    for part in items.iter().filter(|i| i["type"] == "message").flat_map(|i| i["content"].as_array().into_iter().flatten()) { tell(Said::Proof(part["annotations"].clone())); tell(Said::Text(part["text"].as_str().unwrap_or("").into())); }
    Ok(())
}

async fn gemini(desk: &Desk, ask: &Ask<'_>, tell: Tell<'_>) -> Result<()> {
    let base = desk.byok.gemini_base_url.trim().trim_end_matches('/');
    let base = if base.is_empty() { "https://generativelanguage.googleapis.com" } else { base };
    let body = json!({ "model": ask.model, "input": format!("{}\n\n{}", ask.role, ask.prompt), "tools": [{ "type": "google_search" }] });
    let v = json_of(desk, web()?.post(format!("{base}/v1beta/interactions")).header("x-goog-api-key", key(&desk.byok.gemini_api_key, desk)?).json(&body)).await?;
    let u = &v["usage"];
    usage::record(&json!({ "input_tokens": u["total_input_tokens"].as_u64().or(u["input_tokens"].as_u64()), "output_tokens": u["total_output_tokens"].as_u64().or(u["output_tokens"].as_u64()) }));
    let steps: Vec<&Value> = v["steps"].as_array().into_iter().flatten().collect();
    for s in steps.iter().filter(|s| s["type"] == "google_search_call") { tell(Said::Searching(s["arguments"]["queries"][0].as_str().unwrap_or("").into())); tell(Said::Proof(json!("search"))); }
    for part in steps.iter().filter(|s| s["type"] == "model_output").flat_map(|s| s["content"].as_array().into_iter().flatten()) { tell(Said::Proof(part["annotations"].clone())); tell(Said::Text(part["text"].as_str().unwrap_or("").into())); }
    Ok(())
}

/// La vraie cause, avec le nom de l'IA utilisée et ce que l'utilisateur peut faire.
pub fn trouble(name: &str, raw: &str) -> String {
    let low = raw.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| low.contains(w));
    if has(&["rate limit", "usage limit", "quota", "limit reached", "too many requests"]) { sayf!("Limite de {name} atteinte pour l'instant.", "{name} has reached its limit for now.") }
    else if has(&["login", "log in", "authentic", "unauthorized", "api key", "x-api-key"]) { sayf!("{name} n'est plus connecté : vérifie-le dans Réglages, Comptes IA.", "{name} is no longer connected: check it in Settings, Providers.") }
    else if has(&["overloaded", "529", "503", "unavailable"]) { sayf!("{name} est surchargé, réessaie dans un instant.", "{name} is overloaded, try again in a moment.") }
    else if has(&["web search", "web_search", "google_search"]) { sayf!("La recherche web de {name} n'est pas disponible avec ce compte.", "{name} web search is not available with this account.") }
    else if raw.trim().is_empty() { sayf!("{name} a renvoyé une erreur.", "{name} returned an error.") }
    else { sayf!("{name} a renvoyé une erreur : {}", "{name} returned an error: {}", raw.chars().take(160).collect::<String>()) }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tokio::io::AsyncReadExt;

    fn desk(kind: ProviderKind) -> Desk { Desk { kind, byok: ByokConfig::default(), account: None, isolated: true, fast: "f".into(), strong: "s".into(), exe: None } }
    /// Faux programme : note ses arguments, avale la demande, répond.
    fn fake(lines: &[Value]) -> (tempdir::Dir, PathBuf) {
        let d = tempdir::Dir::new();
        let exe = d.0.join("outil");
        let out: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(d.0.join("out"), out).unwrap();
        std::fs::write(&exe, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {0}/args\ncat > {0}/in\ncat {0}/out\n", d.0.display())).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        (d, exe)
    }
    mod tempdir { pub struct Dir(pub std::path::PathBuf); impl Dir { pub fn new() -> Self { let d = std::env::temp_dir().join(format!("essai-{}", uuid::Uuid::new_v4())); std::fs::create_dir_all(&d).unwrap(); Self(d) } } impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } } }
    async fn server(answer: Value, status: &'static str) -> (String, std::sync::Arc<parking_lot::Mutex<String>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (url, seen) = (format!("http://{}", l.local_addr().unwrap()), std::sync::Arc::new(parking_lot::Mutex::new(String::new())));
        let log = seen.clone();
        tokio::spawn(async move { while let Ok((mut s, _)) = l.accept().await {
            let (mut all, mut b) = (Vec::new(), [0; 8192]);
            loop { let n = s.read(&mut b).await.unwrap_or(0); all.extend_from_slice(&b[..n]); let t = String::from_utf8_lossy(&all).into_owned();
                let want = t.to_lowercase().split("content-length: ").nth(1).and_then(|v| v.split("\r\n").next()?.parse::<usize>().ok()).unwrap_or(0);
                if n == 0 || t.split_once("\r\n\r\n").is_some_and(|(_, body)| body.len() >= want) { *log.lock() = t; break; } }
            let body = answer.to_string();
            let _ = s.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
        } });
        (url, seen)
    }
    async fn run(d: &Desk, open: bool) -> (Result<()>, Vec<Said>) {
        let mut got = Vec::new();
        let r = research(d, &Ask { role: "R", prompt: "Q", model: "m", open, searches: 3 }, &mut |s| got.push(s)).await;
        (r, got)
    }
    fn text(got: &[Said]) -> String { got.iter().filter_map(|s| match s { Said::Text(t) => Some(t.as_str()), _ => None }).collect() }

    #[tokio::test]
    async fn claude_and_codex_search_through_their_own_program() {
        let (d, exe) = fake(&[json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"WebSearch","input":{"query":"robots"}}]}}), json!({"type":"user","message":{"content":[{"type":"tool_result","content":"https://a.fr/x"}]}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"{\"a\":1}"}}}), json!({"type":"result","is_error":false,"usage":{"output_tokens":5}})]);
        let (r, got) = run(&Desk { exe: Some(exe), ..desk(ProviderKind::Claude) }, true).await;
        r.unwrap();
        assert_eq!((got[0].clone(), text(&got).as_str()), (Said::Searching("robots".into()), "{\"a\":1}"));
        let args = std::fs::read_to_string(d.0.join("args")).unwrap();
        assert!(args.contains("WebSearch\nWebFetch") && args.contains("--safe-mode"), "{args}");

        let (d, exe) = fake(&[json!({"type":"item.started","item":{"type":"web_search","query":"robots"}}), json!({"type":"item.completed","item":{"type":"web_search","query":"robots"}}), json!({"type":"item.completed","item":{"type":"agent_message","text":"{\"b\":2}"}}), json!({"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":4,"output_tokens":3}})]);
        let (r, got) = run(&Desk { exe: Some(exe), ..desk(ProviderKind::Codex) }, false).await;
        r.unwrap();
        assert_eq!(text(&got).trim(), "{\"b\":2}");
        let args = std::fs::read_to_string(d.0.join("args")).unwrap();
        assert!(args.contains("web_search=\"live\"") && args.contains("--ignore-user-config") && args.contains("read-only"), "{args}");
    }

    #[tokio::test]
    async fn key_providers_use_their_documented_search_tool() {
        let (url, seen) = server(json!({"stop_reason":"end_turn","usage":{"input_tokens":9,"output_tokens":2},"content":[{"type":"server_tool_use","input":{"query":"q"}},{"type":"web_search_tool_result","content":[{"url":"https://a.fr/1"}]},{"type":"text","text":"ok"}]}), "200 OK").await;
        let mut d = desk(ProviderKind::AnthropicByok);
        (d.byok.anthropic_api_key, d.byok.anthropic_base_url) = ("cle".into(), url);
        let (r, got) = run(&d, false).await;
        r.unwrap();
        assert!(text(&got) == "ok" && got.iter().any(|s| matches!(s, Said::Proof(v) if v.to_string().contains("https://a.fr/1"))));
        assert!(seen.lock().contains("web_search_20250305") && seen.lock().contains("x-api-key: cle"));

        let (url, seen) = server(json!({"output":[{"type":"web_search_call","action":{"queries":["q"],"sources":[{"url":"https://b.fr/2"}]}},{"type":"message","content":[{"type":"output_text","text":"oui","annotations":[]}]}]}), "200 OK").await;
        let mut d = desk(ProviderKind::OpenAiByok);
        d.byok.openai_api_key = "cle".into();
        let mut got = Vec::new();
        openai_at(&d, &Ask { role: "R", prompt: "Q", model: "m", open: false, searches: 3 }, &mut |s| got.push(s), &url).await.unwrap();
        assert!(text(&got) == "oui" && seen.lock().contains("web_search_call.action.sources"));

        let (url, seen) = server(json!({"steps":[{"type":"google_search_call","arguments":{"queries":["q"]}},{"type":"model_output","content":[{"type":"text","text":"ja","annotations":[{"type":"url_citation","url":"https://c.fr/3"}]}]}]}), "200 OK").await;
        let mut d = desk(ProviderKind::GeminiByok);
        (d.byok.gemini_api_key, d.byok.gemini_base_url) = ("cle".into(), url);
        let (r, got) = run(&d, false).await;
        r.unwrap();
        assert!(text(&got) == "ja" && seen.lock().contains("google_search"));
    }

    #[tokio::test]
    async fn failures_name_the_right_provider_and_never_the_key() {
        let (url, _) = server(json!({"error":{"message":"invalid x-api-key secret-cle"}}), "401 Unauthorized").await;
        let mut d = desk(ProviderKind::AnthropicByok);
        (d.byok.anthropic_api_key, d.byok.anthropic_base_url) = ("secret-cle".into(), url);
        let e = run(&d, false).await.0.unwrap_err().to_string();
        assert!(e.contains("n'est plus connecté") && !e.contains("secret-cle"), "{e}");
        let (_d, exe) = fake(&[json!({"type":"turn.failed","error":{"message":"usage limit reached"}})]);
        let e = run(&Desk { exe: Some(exe), ..desk(ProviderKind::Codex) }, false).await.0.unwrap_err().to_string();
        assert!(e.contains("Codex") && e.contains("Limite") && !e.contains("Claude"), "{e}");
        let e = run(&desk(ProviderKind::Kiro), false).await.0.unwrap_err().to_string();
        assert!(e.contains("Kiro") && !e.contains("Claude"), "{e}");
        assert!(run(&desk(ProviderKind::GeminiByok), false).await.0.unwrap_err().to_string().contains("clé"));
    }
}
