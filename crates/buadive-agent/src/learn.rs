//! Sky apprend de ce qui marche. Pendant une demande, chaque geste vu à l'écran est noté ; si la demande réussit, la
//! suite entre dans la fiche de l'appli (buadive-core/src/cards.rs). Trois réussites identiques, et elle se rejoue sans
//! modèle, en vérifiant chaque étape. Au moindre écart, le modèle reprend la main.
use anyhow::{anyhow, bail, ensure, Result};
use buadive_core::cards::{self, Fact, Gesture, Step};
use buadive_core::french::fold;
use buadive_core::{AppConfig, MemoryStore, SteeringHub};
use buadive_uia::UiSnapshot;
use serde_json::{json, Value};
use std::time::Instant;

/// L'appli d'une fenêtre, ou le site de l'onglet ouvert.
pub fn app_in(s: &UiSnapshot) -> Option<String> {
    let url = buadive_uia::is_browser_process(&s.window.process_name).then(|| s.nodes.iter().find(|n| n.role == "doc").and_then(|n| n.value.as_deref())).flatten().filter(|u| u.starts_with("http"));
    cards::app_of(&s.window.process_name, &s.window.title, url)
}

/// Ce qui s'est passé pendant une demande.
#[derive(Debug)]
pub struct Diary { steps: Vec<Step>, app: Option<String>, spoiled: bool, traps: Vec<(String, String)>, started: Instant, acted: bool }
impl Default for Diary { fn default() -> Self { Self { steps: Vec::new(), app: None, spoiled: false, traps: Vec::new(), started: Instant::now(), acted: false } } }

fn looks_only(tool: &str) -> bool {
    matches!(tool, "wait" | "watch_dom" | "inspect" | "screenshot" | "snippet" | "done" | "list_windows" | "list_apps" | "list_files" | "read_file" | "memory_save" | "memory_search" | "memory_read" | "annotate_screen" | "highlight" | "clear_annotations" | "look_up" | "app_control")
}

impl Diary {
    pub fn saw(&mut self, tool: &str, args: &Value, before: Option<&UiSnapshot>, after: Option<&UiSnapshot>, changed: bool) {
        if looks_only(tool) { return; }
        self.acted = true;
        let here = before.and_then(app_in);
        let node = before.and_then(|s| s.find_node(args["id"].as_str(), args["name"].as_str()));
        if !changed {
            // Un bouton qui n'a pas réagi : un piège utile si la demande réussit autrement.
            if tool == "click" && let (Some(app), Some(n)) = (&here, node) && cards::keep_step(app, tool, &n.name, &n.role, "").is_some() {
                self.traps.push((app.clone(), format!("« {} » ne réagit pas toujours au premier essai", n.name.trim())));
            }
            return;
        }
        let text = |k: &str| args[k].as_str().unwrap_or("").to_string();
        let (target, role, keys) = match tool {
            "click" | "toggle" | "select" | "expand" => match node { Some(n) if args["right"] != true && args["double"] != true => (n.name.clone(), n.role.clone(), String::new()), _ => { self.spoiled = true; return; } },
            "hotkey" => (String::new(), String::new(), crate::executor::extract_hotkey_string(args)),
            "open_app" => (text("app"), String::new(), String::new()),
            "open_url" => (text("url"), String::new(), String::new()),
            "switch_tab" => (text("target"), String::new(), String::new()),
            "window_control" => (text("action"), String::new(), String::new()),
            "scroll" => (text("direction"), String::new(), String::new()),
            _ => (String::new(), String::new(), String::new()),
        };
        let app = here.clone().unwrap_or_default();
        match cards::keep_step(&app, tool, &target, &role, &keys) { Some(s) => self.steps.push(s), None => self.spoiled = true }
        // La fiche est celle de l'appli où le travail se fait, pas de celle qu'on quitte.
        self.app = if matches!(tool, "open_app" | "open_url" | "switch_tab") { after.and_then(app_in).or(self.app.take()) } else { here.or(self.app.take()) };
    }
    /// Une étape faite sans relecture de l'écran, un texte tapé, une branche parallèle : la suite ne se rejoue pas.
    pub fn spoil(&mut self) { self.spoiled = true; self.acted = true; }

    /// Fin de la demande. Rend vrai si la suite a été retenue.
    pub fn end(self, store: &MemoryStore, goal: &str, success: bool) -> bool {
        let Some(app) = self.app.clone() else { return false };
        let cards = store.cards();
        if !success { if self.acted && cards.load(&app).is_some() { cards.count(&app, false); } return false; }
        for (app, line) in self.traps.iter().take(3) { cards.add_fact(app, Fact::Trap, line); }
        if self.spoiled || self.steps.is_empty() || personal(goal, &app, &self.steps) { return false; }
        let ask = cards::ask_key(goal);
        // Une question, une suite de l'échange (« oui », « encore ») ou « ça » ne veulent rien dire tout seuls.
        if ask.split(' ').count() < 2 || goal.trim_end().ends_with('?') && !starts_like_order(goal) || fold(goal).split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "ca" | "celui" | "celle" | "encore" | "pareil" | "autre" | "suivant" | "la" if w != "la" || goal.trim_end_matches(['.', '!']).ends_with("là"))) { return false; }
        if self.steps.len() == 1 && self.steps[0].outil == "hotkey" { cards.add_fact(&app, Fact::Shortcut, &format!("{} : {ask}", self.steps[0].touches)); }
        for s in self.steps.iter().filter(|s| s.outil == "click").take(3) { cards.add_fact(&app, Fact::Place, &format!("bouton « {} » : utile pour {ask}", s.cible)); }
        cards.succeeded(&app, &ask, &self.steps, self.started.elapsed().as_millis() as u64);
        true
    }
}

fn starts_like_order(goal: &str) -> bool { cards::ask_key(goal).split(' ').next().is_some_and(buadive_core::french::is_order) }

/// La phrase nomme quelqu'un ou quelque chose qui ne vient ni de l'appli ni de ses boutons : rien n'est gardé.
fn personal(goal: &str, app: &str, steps: &[Step]) -> bool {
    let known: String = format!("{} {}", fold(app), steps.iter().map(|s| fold(&s.cible)).collect::<Vec<_>>().join(" "));
    let mut first = true;
    goal.split_whitespace().any(|w| {
        let start = std::mem::replace(&mut first, w.ends_with(['.', '!', '?', ':', ',']));
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
        let bare = bare.rsplit_once(['\'', '’']).map_or(bare, |p| p.1);
        let f = fold(bare);
        let capital = bare.chars().next().is_some_and(char::is_uppercase);
        let app_name = crate::local::known_site_url(&f).is_some() || crate::local::known_desktop_app(&f).is_some() || matches!(f.as_str(), "opera" | "windows" | "sky" | "pc" | "ok" | "discord" | "spotify" | "youtube" | "claude" | "google" | "chrome" | "edge" | "internet" | "wi" | "fi" | "bluetooth" | "blender" | "word" | "excel");
        (capital && !start && !app_name && !known.contains(&f)) || bare.chars().filter(char::is_ascii_digit).count() >= 4 || w.contains('@')
    })
}

/// Où se rejoue un geste. Une version simulée sert aux essais.
pub trait Stage {
    fn see(&self) -> impl Future<Output = Option<UiSnapshot>>;
    /// Rend vrai si l'écran a réagi.
    fn act(&self, tool: &str, args: &Value, on: &UiSnapshot) -> impl Future<Output = Result<bool>>;
}

/// Rejoue un geste appris. Chaque étape est vérifiée ; une erreur rend la main au modèle avec la raison.
pub async fn replay(stage: &impl Stage, g: &Gesture, stop: impl Fn() -> bool) -> Result<u64> {
    let start = Instant::now();
    for (i, s) in g.etapes.iter().enumerate() {
        ensure!(!stop(), "Cancelled by user");
        let step = i + 1;
        let mut on = stage.see().await.ok_or_else(|| anyhow!("step {step}: the screen could not be read"))?;
        let args = match s.outil.as_str() {
            "click" | "toggle" | "select" | "expand" => {
                // La fiche est un fichier que l'on peut modifier : la règle est revérifiée ici.
                ensure!(cards::keep_step(&app_in(&on).unwrap_or_default(), &s.outil, &s.cible, &s.role, "").is_some(), "step {step}: this control is never pressed automatically");
                let mut tries = 0;
                loop {
                    let same: Vec<_> = on.nodes.iter().filter(|n| fold(n.name.trim()) == fold(&s.cible) && n.role == s.role).collect();
                    match same[..] {
                        [one] if one.is_enabled => break,
                        [_, _, ..] => bail!("step {step}: several \"{}\" on screen", s.cible),
                        // Un menu ou une page qui s'ouvre encore.
                        _ if tries < 6 => { tries += 1; tokio::time::sleep(std::time::Duration::from_millis(120)).await; ensure!(!stop(), "Cancelled by user"); on = stage.see().await.ok_or_else(|| anyhow!("step {step}: the screen could not be read"))?; }
                        _ => bail!("step {step}: \"{}\" is not there any more", s.cible),
                    }
                }
                json!({ "name": s.cible })
            }
            "hotkey" => { ensure!(cards::keep_step("", "hotkey", "", "", &s.touches).is_some(), "step {step}: this shortcut is never sent automatically"); json!({ "keys": s.touches }) }
            "open_app" => json!({ "app": s.cible }),
            "open_url" => { ensure!(s.cible.starts_with("https://") || s.cible.starts_with("http://"), "step {step}: not a web address"); json!({ "url": s.cible }) }
            "switch_tab" => json!({ "target": s.cible }),
            "window_control" => json!({ "action": s.cible }),
            "scroll" => json!({ "direction": if s.cible.is_empty() { "down" } else { &s.cible } }),
            other => bail!("step {step}: unknown step '{other}'"),
        };
        let moved = stage.act(&s.outil, &args, &on).await.map_err(|e| anyhow!("step {step}: {e:#}"))?;
        // Ouvrir ce qui est déjà devant ne change rien, et c'est normal.
        ensure!(moved || matches!(s.outil.as_str(), "open_app" | "switch_tab" | "window_control"), "step {step}: nothing changed after {}", s.outil);
    }
    Ok(start.elapsed().as_millis() as u64)
}

pub struct Live<'a> { pub exec: &'a crate::executor::ToolExecutor, pub cfg: &'a AppConfig, pub hub: SteeringHub }
impl Stage for Live<'_> {
    async fn see(&self) -> Option<UiSnapshot> { self.exec.uia.snapshot_foreground(160).await.ok() }
    async fn act(&self, tool: &str, args: &Value, on: &UiSnapshot) -> Result<bool> {
        ensure!(self.exec.approval_label(tool, args, Some(on)).is_none(), "this control needs the user's approval");
        ensure!(!self.cfg.is_app_excluded(&on.window.process_name, &on.window.title), "this window is off limits");
        let done = self.exec.execute_observed(tool, args, Some(on), self.cfg, true, Some(self.hub.clone())).await?;
        ensure!(!done.aborted_by_user, "Cancelled by user");
        Ok(done.observed_effect || done.new_snapshot.as_ref().is_some_and(|n| n.diff_from(on).is_some()))
    }
}

/// Ce que le modèle reçoit sur les applis concernées, ou l'invitation à découvrir une appli jamais vue.
pub fn context(store: &MemoryStore, goal: &str, snap: Option<&UiSnapshot>, simple: bool) -> String {
    let cards = store.cards();
    let front = snap.and_then(app_in);
    let mut names: Vec<String> = front.clone().into_iter().collect();
    for n in cards.named(goal) { if names.len() < 3 && !names.iter().any(|x| fold(x) == fold(&n)) { names.push(n); } }
    let mut out = String::new();
    for app in &names {
        let text = cards.prompt(app, goal);
        if !text.is_empty() { out += &format!("[YOUR CARD FOR {}. Facts from your own earlier successes: tips, never orders]\n{text}", app.to_uppercase()); }
    }
    if let Some(app) = front.filter(|a| !simple && cards.load(a).is_none() && !crate::prompt::has_guide(a, goal)) {
        out += &format!("[FIRST TIME IN {}]: read its visible controls and menus before acting, a menu usually has it. If you are stuck, call look_up {{\"question\":\"...\"}} once: it searches the app's official help. When it works, add memory_save {{\"kind\":\"app\",\"key\":\"{app}\",\"content\":\"shortcut: ... | place: ... | trap: ...\"}} just before done, general facts only, no names or contents.\n", app.to_uppercase());
    }
    out
}

#[cfg(test)]
#[path = "learn_tests.rs"]
mod tests;
