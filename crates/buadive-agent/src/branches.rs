//! Plusieurs fenêtres à la fois. La demande est coupée en branches, une par fenêtre, qui avancent en même temps.
//!
//! Ce qui se fait sans la souris (boutons actionnés par l'accessibilité, lecture et pause, ouverture d'une page) part
//! vraiment en parallèle. Ce qui a besoin de la vraie souris ou du vrai clavier passe par une seule file : une branche
//! à la fois, et la bonne fenêtre est vérifiée avant chaque geste. Deux branches ne mélangent donc jamais leurs touches.
//!
//! Le principe (boutons par accessibilité, refus si la fenêtre n'est pas la bonne) vient du mode arrière-plan de
//! Freefall (MIT, voir THIRD_PARTY_LICENSES.md).
use crate::write::Sure;
use anyhow::{anyhow, bail, ensure, Result};
use buadive_core::daily::Move;
use buadive_core::SteeringHub;
use buadive_uia::{UiNode, UiSnapshot, WindowInfo};
use serde_json::Value;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{watch, Mutex};

pub const MOST: usize = 4;
const STEPS: usize = 14;
/// Une branche bloquée ne retient pas les autres plus longtemps.
const BRANCH_LIMIT: Duration = Duration::from_secs(45);

#[derive(Debug, Clone, PartialEq)]
pub struct Step { pub tool: String, pub args: Value }
#[derive(Debug, Clone, PartialEq)]
pub struct Branch { pub name: String, pub window: String, pub after: Option<String>, pub steps: Vec<Step> }

#[derive(Debug, Clone, PartialEq)]
pub struct Done { pub name: String, pub ok: bool, pub note: String, pub ms: u64 }

/// Ce qu'une branche peut faire sur le PC. Une version simulée sert aux essais.
pub trait World: Clone + Send + Sync + 'static {
    /// Une main de plus, qui ne partage pas sa file d'attente avec les autres.
    fn fork(&self) -> impl Future<Output = Result<Self>> + Send;
    fn find(&self, window: &str) -> impl Future<Output = Option<WindowInfo>> + Send;
    fn open(&self, name: &str) -> impl Future<Output = Result<()>> + Send;
    fn see(&self, w: &WindowInfo, nodes: usize) -> impl Future<Output = Result<UiSnapshot>> + Send;
    /// Sans souris ni clavier. `false` : ce bouton ne sait pas faire.
    fn act(&self, node: &UiNode, how: &str) -> impl Future<Output = Result<bool>> + Send;
    fn media(&self, what: Move, app: &str) -> impl Future<Output = Option<bool>> + Send;
    fn browse(&self, url: &str) -> impl Future<Output = Result<()>> + Send;
    // À partir d'ici, il faut tenir la file.
    /// Met la fenêtre devant et vérifie que c'est bien elle.
    fn front(&self, w: &WindowInfo) -> impl Future<Output = Result<()>> + Send;
    fn click(&self, w: &WindowInfo, node: &UiNode) -> impl Future<Output = Result<()>> + Send;
    fn write(&self, w: &WindowInfo, text: &str) -> impl Future<Output = Result<Sure>> + Send;
    fn keys(&self, w: &WindowInfo, keys: &str) -> impl Future<Output = Result<()>> + Send;
    fn wheel(&self, w: &WindowInfo, direction: &str, amount: i32) -> impl Future<Output = Result<()>> + Send;
    /// Montre où la branche agit.
    fn point(&self, _branch: usize, _at: (i32, i32)) {}
}

const TOOLS: &[&str] = &["click", "type_text", "media", "open_url", "open_app", "hotkey", "scroll", "wait", "toggle", "select", "expand", "window_control", "switch_tab"];

/// Lit la demande du modèle. Une branche mal écrite est refusée tout de suite, avec la raison.
pub fn read(args: &Value) -> Result<Vec<Branch>> {
    let list = args["branches"].as_array().filter(|l| !l.is_empty()).ok_or_else(|| anyhow!("parallel needs branches:[{{name,window,steps}}]"))?;
    ensure!(list.len() <= MOST, "parallel takes at most {MOST} branches, put steps for the same window in one branch");
    let mut out: Vec<Branch> = Vec::new();
    for b in list {
        let text = |k: &str| b[k].as_str().unwrap_or("").trim().to_string();
        let window = [text("window"), text("app"), text("name")].into_iter().find(|t| !t.is_empty()).ok_or_else(|| anyhow!("each branch needs a window"))?;
        let name = [text("name"), window.clone()].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
        let steps: Vec<Step> = b["steps"].as_array().into_iter().flatten().map(|s| Step { tool: s["tool"].as_str().unwrap_or("").to_string(), args: s["args"].clone() }).filter(|s| s.tool != "done").collect();
        ensure!(!steps.is_empty(), "branch '{name}' has no steps");
        ensure!(steps.len() <= STEPS, "branch '{name}' has more than {STEPS} steps");
        if let Some(bad) = steps.iter().find(|s| !TOOLS.contains(&s.tool.as_str())) { bail!("'{}' cannot run inside parallel. Allowed: {}", bad.tool, TOOLS.join(", ")); }
        let after = b["after"].as_str().map(str::to_string).filter(|a| !a.trim().is_empty());
        ensure!(out.iter().all(|o| fold(&o.name) != fold(&name)), "two branches are called '{name}'");
        out.push(Branch { name, window, after, steps });
    }
    for (i, b) in out.iter().enumerate() {
        if let Some(a) = &b.after { ensure!(out[..i].iter().any(|o| fold(&o.name) == fold(a)), "branch '{}' waits for '{a}', which must come before it in the list", b.name); }
    }
    Ok(out)
}

fn fold(s: &str) -> String { buadive_core::french::fold(s.trim()) }
fn words(s: &str) -> Vec<String> { fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 3).map(str::to_string).collect() }

/// Envoyer un message : seulement si l'utilisateur a nommé cette personne. Le titre de la conversation fait foi.
pub fn right_person(goal: &str, title: &str, field: &str) -> bool {
    const COMMON: &[&str] = &["message", "messages", "envoyer", "send", "discord", "whatsapp", "opera", "chrome", "google", "gmail", "telegram", "instagram", "messenger", "conversation", "chat", "ecrire", "ecris", "text", "with", "salon", "type", "repondre", "reply", "claude", "chatgpt", "nouveau", "votre", "canal", "serveur", "premium", "gemini", "ask"];
    let goal_words = words(goal);
    let sound = |w: &str| buadive_core::daily::sound_key(&w.replace('h', ""));
    let sounds: Vec<String> = goal_words.iter().map(|w| sound(w)).collect();
    let names: Vec<String> = words(field).into_iter().chain(words(title)).filter(|w| !COMMON.contains(&w.as_str())).collect();
    names.iter().any(|n| goal_words.contains(n) || (n.len() >= 4 && sounds.contains(&sound(n))))
}

/// Un chat avec une IA n'est pas une personne : l'appli nommée suffit.
fn assistant(title: &str) -> bool { let t = fold(title); ["chatgpt", "claude", "gemini", "copilot", "perplexity"].iter().any(|a| t.contains(a)) }

fn is_chat(w: &WindowInfo, node: Option<&UiNode>) -> bool {
    let app = fold(&w.process_name);
    ["discord", "whatsapp", "telegram", "slack", "teams", "messenger", "signal"].iter().any(|a| app.contains(a) || fold(&w.title).contains(a))
        || node.is_some_and(|n| { let l = fold(&n.name); ["message", "repondre", "reply", "commentaire", "comment"].iter().any(|k| l.contains(k)) && !l.contains("recherch") && !l.contains("search") })
}

struct Hand<W: World> { world: W, queue: Arc<Mutex<()>>, index: usize, goal: String, window: Option<WindowInfo>, wanted: String }

impl<W: World> Hand<W> {
    async fn target(&mut self) -> Result<WindowInfo> {
        if let Some(w) = &self.window {
            // Le titre change (nouvelle chanson, autre onglet) ; la fenêtre et le programme, non.
            if self.world.see(w, 1).await.is_ok() { return Ok(w.clone()); }
            self.window = None;
        }
        if let Some(w) = self.world.find(&self.wanted).await { self.window = Some(w.clone()); return Ok(w); }
        self.world.open(&self.wanted).await?;
        for _ in 0..60 {
            tokio::time::sleep(Duration::from_millis(150)).await;
            if let Some(w) = self.world.find(&self.wanted).await { self.window = Some(w.clone()); return Ok(w); }
        }
        bail!("the window '{}' did not open", self.wanted)
    }

    /// Le bouton demandé, en laissant à la fenêtre le temps de l'afficher.
    async fn node(&self, w: &WindowInfo, args: &Value) -> Result<(UiNode, UiSnapshot)> {
        let name = args["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| anyhow!("give the visible name of the control (ids do not work inside parallel)"))?;
        let start = Instant::now();
        let mut last = Vec::new();
        for size in [90, 120, 200, 240, 240, 240, 240, 240] {
            if let Ok(snap) = self.world.see(w, size).await {
                if let Some(n) = snap.find_node(None, Some(name)).filter(|n| n.is_enabled || !n.is_interactive()) { return Ok((n.clone(), snap.clone())); }
                last = snap.nodes.iter().filter(|n| n.is_interactive() && !n.name.trim().is_empty()).map(|n| n.name.trim().chars().take(32).collect::<String>()).take(10).collect();
            }
            if start.elapsed() > Duration::from_millis(2_600) { break; }
            tokio::time::sleep(Duration::from_millis(220)).await;
        }
        bail!("no control named '{name}' in this window. Visible: {}", last.join(" | "))
    }

    /// Prend la file, met la fenêtre devant, vérifie, agit.
    async fn real<T>(&self, w: &WindowInfo, act: impl AsyncFnOnce(&W) -> Result<T>) -> Result<T> {
        let _turn = self.queue.lock().await;
        self.world.front(w).await?;
        act(&self.world).await
    }

    /// Attend que la fenêtre réagisse. `true` si elle a changé.
    async fn settled(&self, w: &WindowInfo, before: &UiSnapshot, limit: u64) -> bool {
        let end = Instant::now() + Duration::from_millis(limit);
        loop {
            tokio::time::sleep(Duration::from_millis(60)).await;
            if let Ok(now) = self.world.see(w, before.nodes.len().max(60)).await && (now.window.title != before.window.title || now.diff_from(before).is_some()) { return true; }
            if Instant::now() >= end { return false; }
        }
    }

    async fn press(&mut self, args: &Value, how: &str) -> Result<String> {
        let w = self.target().await?;
        let (node, before) = self.node(&w, args).await?;
        let label = node.name.trim().to_string();
        if buadive_providers::is_consequential_label(&label) || node.help.as_deref().is_some_and(buadive_providers::is_consequential_label) {
            let sends = { let l = fold(&label); l.contains("envoy") || l.contains("send") };
            ensure!(sends && right_person(&self.goal, &before.window.title, ""), "'{label}' needs the user's approval: do it alone, outside parallel");
        }
        if !node.rect.is_empty() { self.world.point(self.index, node.center()); }
        let silent = how != "click" || !matches!(node.role.as_str(), "edit" | "combo");
        let done = silent && self.world.act(&node, how).await.unwrap_or(false);
        if !done { self.real(&w, async |world| world.click(&w, &node).await).await?; }
        // Un bouton qui répond « d'accord » sans rien changer (certaines pages web) : un vrai clic, une fois.
        if !self.settled(&w, &before, 700).await && done && how == "click" && matches!(node.role.as_str(), "link" | "item" | "tab") {
            self.real(&w, async |world| world.click(&w, &node).await).await?;
            self.settled(&w, &before, 700).await;
        }
        Ok(format!("'{}'", label.chars().take(40).collect::<String>()))
    }

    async fn write(&mut self, args: &Value) -> Result<String> {
        let text = args["text"].as_str().unwrap_or("");
        let enter = args["press_enter"] == true;
        let w = self.target().await?;
        let (node, snap) = match args["name"].as_str() {
            Some(_) => { let (n, s) = self.node(&w, args).await?; (Some(n), s) }
            None => { let s = self.world.see(&w, 120).await?; (s.nodes.iter().find(|n| n.has_focus && matches!(n.role.as_str(), "edit" | "combo" | "doc")).cloned(), s) }
        };
        let node = node.ok_or_else(|| anyhow!("give the name of the text box"))?;
        ensure!(!node.is_protected, "this is a password field");
        // La conversation doit être la bonne au moment d'écrire, pas au début.
        if enter && is_chat(&w, Some(&node)) && !assistant(&snap.window.title) {
            ensure!(right_person(&self.goal, &snap.window.title, &node.name), "not sent: the open conversation is '{}', which the user did not name. Ask him who it is for", snap.window.title);
        }
        if !node.rect.is_empty() { self.world.point(self.index, node.center()); }
        let title = snap.window.title.clone();
        let clear = args["clear"] == true;
        self.real(&w, async |world| {
            world.click(&w, &node).await?;
            if clear { world.keys(&w, &crate::local::key("a")).await?; }
            let sure = world.write(&w, text).await?;
            ensure!(sure != Sure::No, "the text did not come out right, nothing was sent");
            if enter {
                // Une autre conversation a pu s'ouvrir pendant la frappe.
                let now = world.see(&w, 1).await?;
                ensure!(now.window.title == title || !is_chat(&w, Some(&node)), "the conversation changed while typing, nothing was sent");
                world.keys(&w, "enter").await?;
            }
            Ok(())
        }).await?;
        Ok(format!("{} characters{}", text.chars().count(), if enter { " + Enter" } else { "" }))
    }

    async fn step(&mut self, s: &Step) -> Result<String> {
        let a = &s.args;
        crate::fence::check(&s.tool, a, None)?;
        buadive_core::zones::app(&self.wanted)?;
        if let Some(w) = &self.window { crate::fence::window(w)?; }
        let text = |k: &str| a[k].as_str().unwrap_or("").trim();
        match s.tool.as_str() {
            "click" | "toggle" | "select" | "expand" => self.press(a, &s.tool).await,
            "type_text" => self.write(a).await,
            "media" => {
                let what = match text("action") { "pause" | "stop" => Move::Pause, "next" => Move::Next, "previous" | "prev" => Move::Previous, "play" | "resume" | "" => Move::Play, other => bail!("unknown media action '{other}'") };
                let app = [text("app"), &self.wanted].into_iter().find(|t| !t.is_empty()).unwrap_or("").to_string();
                match self.world.media(what, &app).await {
                    Some(true) => Ok(format!("{what:?} checked")),
                    Some(false) => Ok(format!("already {}", if what == Move::Pause { "paused" } else { "playing" })),
                    // Rien n'a encore joué dans cette appli : son bouton Lecture.
                    None => {
                        let names: &[&str] = match what { Move::Pause => &["Pause", "Mettre en pause", "Pause (k)"], Move::Play => &["Play", "Lecture", "Lire", "Lecture (k)", "Play (k)"], Move::Next => &["Next", "Suivant"], Move::Previous => &["Previous", "Précédent"] };
                        let w = self.target().await?;
                        let snap = self.world.see(&w, 200).await?;
                        let name = names.iter().find(|n| snap.nodes.iter().any(|x| x.is_interactive() && x.is_enabled && fold(&x.name) == fold(n)))
                            .map(|n| n.to_string()).or_else(|| snap.nodes.iter().find(|x| x.role == "btn" && x.is_enabled && names.iter().any(|n| fold(&x.name).starts_with(&format!("{} ", fold(n))))).map(|n| n.name.clone()))
                            .ok_or_else(|| anyhow!("nothing to play or pause here"))?;
                        self.press(&serde_json::json!({ "name": name }), "click").await
                    }
                }
            }
            "open_url" => {
                let url = text("url").to_string();
                ensure!(url.starts_with("https://") || url.starts_with("http://"), "open_url needs a web address");
                // La page s'ouvre dans la fenêtre de la branche si c'est un navigateur.
                match self.world.find(&self.wanted).await.filter(|w| buadive_uia::is_browser_process(&w.process_name)) {
                    Some(w) => {
                        let before = self.world.see(&w, 60).await?;
                        self.real(&w, async |world| {
                            world.keys(&w, &crate::local::key(if a["new_tab"] == false { "l" } else { "t" })).await?;
                            tokio::time::sleep(Duration::from_millis(90)).await;
                            ensure!(world.write(&w, &url).await? != Sure::No, "the address did not come out right");
                            world.keys(&w, "enter").await
                        }).await?;
                        self.window = Some(w.clone());
                        self.settled(&w, &before, 3_000).await;
                    }
                    None => self.world.browse(&url).await?,
                }
                Ok(url.split('/').nth(2).unwrap_or("page").trim_start_matches("www.").to_string())
            }
            "open_app" | "switch_tab" => {
                let app = [text("app"), text("target")].into_iter().find(|t| !t.is_empty()).map(str::to_string);
                if let Some(app) = app { if fold(&app) != fold(&self.wanted) { self.window = None; } self.wanted = app; }
                self.target().await.map(|w| w.title.chars().take(40).collect())
            }
            "hotkey" => {
                let keys = crate::executor::extract_hotkey_string(a);
                ensure!(!keys.is_empty(), "hotkey needs keys");
                let w = self.target().await?;
                if fold(&keys) == "enter" && is_chat(&w, None) && !assistant(&w.title) {
                    let now = self.world.see(&w, 1).await?;
                    ensure!(right_person(&self.goal, &now.window.title, ""), "not sent: the open conversation is '{}'", now.window.title);
                }
                ensure!(!matches!(fold(&keys).replace(' ', "").as_str(), "alt+f4" | "shift+delete" | "delete" | "ctrl+enter"), "this shortcut needs to be done alone, outside parallel");
                self.real(&w, async |world| world.keys(&w, &keys).await).await?;
                Ok(keys)
            }
            "scroll" => {
                let direction = if text("direction").is_empty() { "down" } else { text("direction") }.to_string();
                let amount = crate::executor::normalize_scroll_ticks(a["amount"].as_i64().unwrap_or(3) as i32);
                let w = self.target().await?;
                self.real(&w, async |world| world.wheel(&w, &direction, amount).await).await?;
                Ok(direction)
            }
            "wait" => {
                let ms = a["ms"].as_u64().unwrap_or(400).min(12_000);
                let seek = [text("wait_for"), text("wait_for_button")].into_iter().find(|t| !t.is_empty()).map(str::to_string);
                let Some(seek) = seek else { tokio::time::sleep(Duration::from_millis(ms)).await; return Ok(format!("{ms} ms")); };
                let w = self.target().await?;
                let end = Instant::now() + Duration::from_millis(ms.max(2_000));
                loop {
                    if let Ok(s) = self.world.see(&w, 200).await && seek.split('|').any(|n| { let n = fold(n); s.nodes.iter().any(|x| fold(&x.name).contains(&n)) }) { return Ok(format!("'{seek}' is there")); }
                    ensure!(Instant::now() < end, "'{seek}' did not appear");
                    tokio::time::sleep(Duration::from_millis(150)).await;
                }
            }
            "window_control" => {
                let w = self.target().await?;
                let what = match text("action") { "minimize" => buadive_cursor::WindowAction::Minimize, "maximize" => buadive_cursor::WindowAction::Maximize, "restore" => buadive_cursor::WindowAction::Restore, "focus" => buadive_cursor::WindowAction::Focus, _ => bail!("only focus, minimize, maximize or restore inside parallel") };
                let _turn = self.queue.lock().await;
                buadive_cursor::manage_window_hwnd(w.hwnd, what)?;
                Ok(text("action").to_string())
            }
            other => bail!("'{other}' cannot run inside parallel"),
        }
    }
}

/// Lance toutes les branches. Une branche qui échoue n'arrête pas les autres ; « stop » et Échap les arrêtent toutes.
pub async fn run<W: World>(plan: Vec<Branch>, world: W, goal: &str, hub: Option<SteeringHub>) -> Vec<Done> {
    let queue = Arc::new(Mutex::new(()));
    let ends: Vec<(watch::Sender<Option<bool>>, watch::Receiver<Option<bool>>)> = plan.iter().map(|_| watch::channel(None)).collect();
    let mut jobs = tokio::task::JoinSet::new();
    let names: Vec<String> = plan.iter().map(|b| b.name.clone()).collect();
    let mut order = Vec::new();
    for (i, b) in plan.into_iter().enumerate() {
        let before = b.after.as_ref().and_then(|a| names.iter().position(|n| fold(n) == fold(a))).map(|k| (names[k].clone(), ends[k].1.clone()));
        let end = ends[i].0.clone();
        let (world, queue, goal) = (world.clone(), queue.clone(), goal.to_string());
        order.push(b.name.clone());
        jobs.spawn(buadive_core::halt::under(buadive_core::halt::order(), async move {
            let start = Instant::now();
            let mut notes: Vec<String> = Vec::new();
            let result = tokio::time::timeout(BRANCH_LIMIT, async {
                if let Some((name, mut first)) = before {
                    let ok = first.wait_for(Option::is_some).await.ok().and_then(|v| *v).unwrap_or(false);
                    ensure!(ok, "not started, because '{name}' failed");
                }
                let mut hand = Hand { world: world.fork().await?, queue, index: i, goal, window: None, wanted: b.window.clone() };
                for s in &b.steps {
                    match hand.step(s).await { Ok(n) => notes.push(format!("{} {n}", s.tool)), Err(e) => return Err(anyhow!("{} failed: {e:#}", s.tool)) }
                }
                Ok(())
            }).await.unwrap_or_else(|_| Err(anyhow!("took more than {} seconds", BRANCH_LIMIT.as_secs())));
            let ok = result.is_ok();
            let _ = end.send(Some(ok));
            if let Err(e) = result { notes.push(e.to_string()); }
            (i, Done { name: b.name, ok, note: notes.join(", then "), ms: start.elapsed().as_millis() as u64 })
        }));
    }
    let mut out: Vec<Option<Done>> = order.iter().map(|_| None).collect();
    let epoch = hub.as_ref().map(|h| h.cancel_epoch());
    loop {
        tokio::select! {
            biased;
            _ = stopped(hub.as_ref(), epoch) => { jobs.abort_all(); let _ = buadive_cursor::emergency_release_all_inputs(); break; }
            next = jobs.join_next() => match next { Some(Ok((i, d))) => out[i] = Some(d), Some(Err(_)) => {}, None => break },
        }
    }
    out.into_iter().zip(order).map(|(d, name)| d.unwrap_or(Done { name, ok: false, note: "stopped".into(), ms: 0 })).collect()
}

async fn stopped(hub: Option<&SteeringHub>, epoch: Option<u64>) {
    let (Some(hub), Some(epoch)) = (hub, epoch) else { return std::future::pending().await };
    loop {
        if hub.cancel_epoch() != epoch { return; }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

pub fn report(done: &[Done]) -> String {
    let good = done.iter().filter(|d| d.ok).count();
    let lines: Vec<String> = done.iter().map(|d| format!("- {} {} ({} ms): {}", if d.ok { "DONE" } else { "FAILED" }, d.name, d.ms, d.note)).collect();
    format!("{good}/{} branches done, at the same time.\n{}\n{}", done.len(), lines.join("\n"),
        if good == done.len() { "Finish now with one short sentence." } else { "Finish the failed ones one by one if it is safe, or say in one sentence what is missing. Never repeat a branch marked DONE." })
}

/// La demande parle-t-elle de plusieurs choses à la fois ? Le guide et la vue des fenêtres ne sont ajoutés que là.
pub fn asked(goal: &str, open: &[WindowInfo]) -> bool {
    let g = fold(goal);
    if g.starts_with("voici mes ") { return true; }
    let several = mentioned(goal, open).len() >= 2;
    several && (["en meme temps", "en parallele", "a la fois", "tous les", "mes 2 ordres", "mes 3 ordres", "mes 4 ordres", "ordres, fais", "ensuite", "puis ", "pendant que", "pendant ce temps"].iter().any(|k| g.contains(k)) || g.contains(" et ") || g.contains(','))
}

/// Les fenêtres ouvertes que la demande nomme, dans l'ordre où elle les nomme.
pub fn mentioned(goal: &str, open: &[WindowInfo]) -> Vec<WindowInfo> {
    let g = format!(" {} ", fold(goal).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let mut hits: Vec<(usize, WindowInfo)> = Vec::new();
    for w in open {
        if buadive_uia::is_self_window(w) { continue; }
        let app = fold(&w.process_name);
        let app = app.trim_end_matches(".exe");
        let title = fold(&w.title);
        let mut keys: Vec<String> = vec![app.to_string()];
        for (site, says) in [("youtube", &["youtube", "video", "la video"][..]), ("discord", &["discord"]), ("spotify", &["spotify", "la musique", "musique"]), ("notepad", &["bloc notes", "note"]), ("mspaint", &["paint", "dessin"]), ("claude", &["claude"]), ("chatgpt", &["chatgpt"]), ("explorer", &["telechargements", "dossier"])] {
            if app.contains(site) || (title.contains(site) && buadive_uia::is_browser_process(&w.process_name)) { keys.extend(says.iter().map(|s| s.to_string())); }
        }
        // Spotify montre le titre de la chanson : seul son programme le reconnaît.
        if let Some(at) = keys.iter().filter(|k| k.len() >= 3).filter_map(|k| g.find(&format!(" {k} "))).min() { hits.push((at, w.clone())); }
    }
    hits.sort_by_key(|h| h.0);
    let mut out: Vec<WindowInfo> = Vec::new();
    for (_, w) in hits { if out.len() < MOST && out.iter().all(|o| o.hwnd != w.hwnd) { out.push(w); } }
    out
}

/// Ce que le modèle voit des autres fenêtres : leurs boutons par leur nom, en quelques lignes chacune.
pub fn sketch(snap: &UiSnapshot) -> String {
    let mut seen = std::collections::HashSet::new();
    let chrome = ["reduire", "agrandir", "fermer", "minimize", "maximize", "close", "restore", "niveau superieur", "nouvel onglet", "extensions", "vpn", "barre d'adresse", "champ d'adresse", "suivant", "recharger"];
    let mut nodes: Vec<&UiNode> = snap.nodes.iter().filter(|n| n.is_interactive() && n.is_enabled && !n.is_protected && !n.name.trim().is_empty() && !chrome.contains(&fold(&n.name).as_str()) && !fold(&n.name).contains("acces a ce site")).filter(|n| seen.insert(fold(&n.name))).collect();
    // Les zones de texte d'abord : c'est là qu'on écrit.
    nodes.sort_by_key(|n| !matches!(n.role.as_str(), "edit" | "combo"));
    let list: Vec<String> = nodes.iter().take(26).map(|n| format!("{} \"{}\"", n.role, buadive_uia::truncate_str(&n.name, 48))).collect();
    format!("WINDOW \"{}\" ({}): {}\n", buadive_uia::truncate_str(&snap.window.title, 60), snap.window.process_name, if list.is_empty() { "no readable control".into() } else { list.join("; ") })
}

pub const GUIDE: &str = r#"[GUIDE: SEVERAL WINDOWS AT THE SAME TIME]
When the request has independent parts in different windows, answer with ONE batch that does them together: {"steps":[{"tool":"parallel","args":{"branches":[{"name":"Discord","window":"Discord","steps":[{"tool":"click","args":{"name":"<exact visible name>"}},{"tool":"type_text","args":{"name":"<text box name>","text":"...","press_enter":true}}]},{"name":"Spotify","window":"Spotify","steps":[{"tool":"media","args":{"action":"play"}}]},{"name":"Opera","window":"Opera","steps":[{"tool":"open_url","args":{"url":"https://..."}}]}]}}]}
- One branch per window, 2 to 4. window = app name or part of its title. Steps of one branch run in order. "after":"<branch name>" makes a branch wait for another one: use it when the user says "ensuite" and it really depends.
- Tools inside: click|toggle|select|expand {name}, type_text {name,text,press_enter?,clear?}, media {action:"play|pause|next|previous",app?} (Spotify, or "YouTube" for a video in a browser: no click needed), open_url {url,new_tab?}, open_app {app}, hotkey {keys}, scroll, wait {ms|wait_for}. Use names, never ids or coordinates.
- The text box of a chat is usually "Message @Name" (or "Envoyer un message à @Name"): right after clicking the person, use that name.
- The result says what each branch did. Do not take a screenshot to check a branch marked DONE."#;

// ---------------------------------------------------------------- le vrai PC

/// Le PC de l'utilisateur. Chaque branche a son propre lecteur d'écran, pour ne pas attendre les autres.
#[derive(Clone)]
pub struct Pc {
    uia: buadive_uia::UiaEngine,
    apps: buadive_cursor::AppCatalog,
    #[cfg(windows)]
    crew: Option<Arc<buadive_cursor::hands::Crew>>,
    hub: Option<SteeringHub>,
}

impl Pc {
    pub fn new(exec: &crate::executor::ToolExecutor, branches: usize, cursors: bool, hub: Option<SteeringHub>) -> Self {
        let _ = (branches, cursors);
        Self {
            uia: exec.uia.clone(), apps: exec.apps.clone(), hub,
            #[cfg(windows)]
            crew: cursors.then(|| { let (x, y, w, h) = buadive_cursor::desk::work_area(); Arc::new(buadive_cursor::hands::Crew::new(branches, (x + w / 2, y + h / 2))) }),
        }
    }
}

impl World for Pc {
    async fn fork(&self) -> Result<Self> {
        let uia = buadive_core::halt::blocking(buadive_uia::UiaEngine::start).await??;
        Ok(Self { uia, ..self.clone() })
    }
    async fn find(&self, window: &str) -> Option<WindowInfo> {
        let all = self.uia.list_windows().await.ok()?;
        let q = fold(window);
        let open: Vec<&WindowInfo> = all.iter().filter(|w| !buadive_uia::is_self_window(w)).collect();
        // Le programme d'abord : Spotify affiche le titre de la chanson, pas son nom.
        open.iter().find(|w| fold(&w.process_name).trim_end_matches(".exe") == q)
            .or_else(|| open.iter().find(|w| fold(&w.title).contains(&q)))
            .or_else(|| { let keys = crate::executor::app_window_keys(window, &self.apps); open.iter().find(|w| keys.iter().any(|k| fold(&w.process_name).contains(&fold(k)))) })
            .map(|w| (*w).clone())
    }
    async fn open(&self, name: &str) -> Result<()> {
        match crate::tiles::resolve(name, &self.apps) {
            Some(crate::tiles::Target::App { launch, .. }) => self.apps.launch_app(&launch, None).map(|_| ()),
            Some(crate::tiles::Target::Page { url, .. }) => buadive_cursor::AppCatalog::open_url(&url).map(|_| ()),
            None => bail!("'{name}' is neither open nor installed"),
        }
    }
    async fn see(&self, w: &WindowInfo, nodes: usize) -> Result<UiSnapshot> {
        let s = self.uia.snapshot_window(w.hwnd, nodes).await?;
        ensure!(s.window.process_name.eq_ignore_ascii_case(&w.process_name), "the window was replaced by another program");
        Ok(s)
    }
    async fn act(&self, node: &UiNode, how: &str) -> Result<bool> {
        let r = match how { "toggle" => self.uia.toggle(&node.id).await?, "select" => self.uia.select(&node.id).await?, "expand" => self.uia.expand(&node.id, true).await?, _ => self.uia.invoke(&node.id).await? };
        Ok(r.used_pattern)
    }
    async fn media(&self, what: Move, app: &str) -> Option<bool> { crate::sound::media_of(what, app).await }
    async fn browse(&self, url: &str) -> Result<()> { buadive_cursor::AppCatalog::open_url(url).map(|_| ()) }
    async fn front(&self, w: &WindowInfo) -> Result<()> {
        let h = w.hwnd;
        buadive_core::halt::blocking(move || buadive_cursor::focus_window_by_hwnd(h)).await??;
        for _ in 0..20 {
            if buadive_cursor::foreground_window_rect().is_some_and(|f| f.0 == h) { return Ok(()); }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        bail!("'{}' did not come to the front, no key was sent", w.title)
    }
    async fn click(&self, w: &WindowInfo, node: &UiNode) -> Result<()> {
        // Le bouton a pu bouger pendant l'attente de la file.
        let live = self.see(w, 240).await?.find_node(None, Some(&node.name)).cloned().unwrap_or_else(|| node.clone());
        ensure!(!live.rect.is_empty(), "'{}' has no place on screen", node.name);
        let (x, y) = live.center();
        let h = w.hwnd;
        buadive_core::halt::blocking(move || buadive_cursor::mouse_click(h, x, y, false, false)).await??;
        tokio::time::sleep(Duration::from_millis(30)).await;
        Ok(())
    }
    async fn write(&self, w: &WindowInfo, text: &str) -> Result<Sure> { crate::write::write(&self.uia, w.hwnd, &w.process_name, text, self.hub.clone()).await.map(|d| d.sure) }
    async fn keys(&self, w: &WindowInfo, keys: &str) -> Result<()> {
        ensure!(buadive_cursor::foreground_window_rect().is_some_and(|f| f.0 == w.hwnd), "another window came to the front, no key was sent");
        let keys = keys.to_string();
        buadive_core::halt::blocking(move || buadive_cursor::send_hotkey(&keys)).await?
    }
    async fn wheel(&self, w: &WindowInfo, direction: &str, amount: i32) -> Result<()> {
        let r = self.see(w, 1).await?.window.rect;
        let (h, d) = (w.hwnd, direction.to_string());
        buadive_core::halt::blocking(move || buadive_cursor::mouse_scroll(h, r.center(), &d, amount)).await?
    }
    fn point(&self, branch: usize, at: (i32, i32)) {
        #[cfg(windows)]
        if let Some(c) = &self.crew { c.go(branch, at); }
        #[cfg(not(windows))]
        let _ = (branch, at);
    }
}

/// Les fenêtres nommées, lues toutes en même temps. Vide si la demande n'en vise pas plusieurs.
pub async fn view(goal: &str, open: &[WindowInfo], excluded: impl Fn(&WindowInfo) -> bool) -> String {
    let list: Vec<WindowInfo> = mentioned(goal, open).into_iter().filter(|w| !excluded(w)).collect();
    let mut jobs = tokio::task::JoinSet::new();
    for (i, w) in list.into_iter().enumerate() {
        jobs.spawn(buadive_core::halt::under(buadive_core::halt::order(), async move {
            let uia = buadive_core::halt::blocking(buadive_uia::UiaEngine::start).await.ok()?.ok()?;
            tokio::time::timeout(Duration::from_millis(1_200), uia.snapshot_window(w.hwnd, 160)).await.ok()?.ok().map(|s| (i, sketch(&s)))
        }));
    }
    let mut out = Vec::new();
    while let Some(r) = jobs.join_next().await { out.extend(r.ok().flatten()); }
    out.sort();
    out.into_iter().map(|(_, s)| s).collect()
}

#[cfg(test)]
#[path = "branches_tests.rs"]
mod tests;
