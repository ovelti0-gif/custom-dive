//! Travailler avec une autre IA (ChatGPT, Claude) dans son site ou son appli : ouvrir au bon endroit, écrire la demande,
//! l'envoyer une fois, puis surveiller la fin sur place, sans modèle ni jeton. Seulement quand l'utilisateur a nommé cette IA.
use crate::executor::ToolExecutor;
use crate::background::state::{Event, Follow, Look};
use crate::background::{self, mission, rules};
use crate::jobs::{self, Kind, State};
use anyhow::{Result, anyhow, ensure};
use buadive_core::persona::say;
use buadive_core::{AppConfig, SteerEvent, SteeringHub};
use buadive_uia::{Glance, UiNode, UiSnapshot};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ai { ChatGpt, Claude }
impl Ai {
    fn read(s: &str) -> Option<Self> { let s = s.to_lowercase(); if s.contains("gpt") { Some(Self::ChatGpt) } else if s.contains("claude") { Some(Self::Claude) } else { None } }
    pub fn name(self) -> &'static str { match self { Self::ChatGpt => "ChatGPT", Self::Claude => "Claude" } }
    fn host(self) -> &'static str { match self { Self::ChatGpt => "chatgpt.com", Self::Claude => "claude.ai" } }
    fn fresh(self) -> &'static str { match self { Self::ChatGpt => "https://chatgpt.com/", Self::Claude => "https://claude.ai/new" } }
}
/// L'utilisateur a-t-il nommé cette IA ? Écrire à une autre IA, c'est envoyer un message : jamais de sa propre initiative.
pub fn named(goal: &str, ai: &str) -> bool {
    let g = buadive_core::french::fold(goal);
    match Ai::read(ai) { Some(Ai::ChatGpt) => g.contains("gpt"), Some(Ai::Claude) => ["claude", "cloud", "clode"].iter().any(|w| g.contains(w)), None => false }
}

/// Compte cet envoi dans la demande en cours.
pub fn allow(text: &str, ai: &str) -> Result<(), String> { match Ai::read(ai) { Some(a) => mission::allow(text, a.name()), None => Ok(()) } }

/// La demande complète : ce qu'a écrit le modèle, plus les règles de forme propres à ce qui est voulu.
fn full(want: &str, title: &str, prompt: &str) -> String {
    let mut p = prompt.trim().to_string();
    let low = p.to_lowercase();
    let mut add = |has: &[&str], fr: &'static str, en: &'static str| if !has.iter().any(|h| low.contains(h)) { p += "\n- "; p += say(fr, en); };
    match want {
        "artefact" | "artifact" => {
            add(&["artefact", "artifact", "canevas", "canvas"], "Rends le résultat en artefact : une seule page HTML complète, sans rien à installer.", "Deliver it as an artifact: one complete HTML page, nothing to install.");
            add(&["clair", "aéré", "light", "airy"], "Style : fond clair, aéré, grands titres, textes courts, lisible d'un coup d'œil.", "Style: light background, airy, large headings, short texts, readable at a glance.");
            add(&["source"], "Vérifie les faits et donne la source et la date de chacun. Sépare ce qui est confirmé du reste.", "Check the facts and give the source and date of each. Separate what is confirmed from the rest.");
        }
        "image" => add(&["texte dans l'image", "text in the image", "sans texte", "no text"], "Pas de texte dans l'image, sauf si je l'ai demandé.", "No text in the image unless I asked for it."),
        _ => {}
    }
    if !title.trim().is_empty() && !p.starts_with(title.trim()) { p = format!("{}\n\n{p}", title.trim()); }
    p
}

fn is_address_bar(n: &UiNode) -> bool { let l = n.name.to_lowercase(); ["adresse", "address", "recherche google", "search google"].iter().any(|w| l.contains(w)) }
/// La zone où l'on écrit à l'IA : reconnue à son nom, sinon le champ le plus bas de la page.
fn composer(s: &UiSnapshot) -> Option<&UiNode> {
    const NAMES: &[&str] = &["demander à chatgpt", "ask chatgpt", "message chatgpt", "envoyer un message", "poser une question", "ask anything", "écrivez votre", "write your prompt", "écrire à claude", "message claude", "reply to claude", "répondre à claude", "comment puis-je", "how can i help", "saisissez"];
    let fields = || s.nodes.iter().filter(|n| n.is_enabled && !n.is_protected && !n.rect.is_empty() && matches!(n.role.as_str(), "edit" | "combo" | "group" | "custom") && !is_address_bar(n));
    fields().find(|n| { let l = n.name.to_lowercase(); NAMES.iter().any(|w| l.contains(w)) }).or_else(|| fields().filter(|n| n.role == "edit").max_by_key(|n| n.rect.top))
}
/// Le bouton qui arrête la réponse : tant qu'il est là, l'IA travaille.
fn busy(s: &UiSnapshot) -> bool { look(s).stop }
/// La même lecture que la surveillance en fond, tirée d'un écran déjà lu.
fn look(s: &UiSnapshot) -> Look {
    let known = rules::known();
    let buttons = s.nodes.iter().filter(|n| n.role == "btn").map(|n| n.name.trim().to_lowercase()).filter(|n| known.contains(n)).collect();
    rules::look(&Glance { buttons, writable: composer(s).is_some(), title: s.window.title.clone(), ..Default::default() })
}
fn address(s: &UiSnapshot) -> String {
    let v = s.nodes.iter().find(|n| n.role == "doc" && n.value.as_deref().is_some_and(|v| v.starts_with("http"))).or_else(|| s.nodes.iter().find(|n| n.role == "edit" && is_address_bar(n))).and_then(|n| n.value.clone()).unwrap_or_default();
    v.trim_start_matches("https://").trim_start_matches("www.").split(['?', '#']).next().unwrap_or("").trim_end_matches('/').to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View { Busy, Idle, /// Une autre page, un autre onglet, ou rien de lisible.
    Away }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next { Wait, Peek, /// Vrai : une nouvelle réponse est là. Faux : il ne travaille plus, sans preuve.
    Done(bool), NeedsYou, GiveUp }

/// Suit la réponse d'une lecture à l'autre. Aucune horloge cachée : les essais lui donnent l'heure.
struct Watch { ai: Ai, page: String, follow: Follow, away: Option<Instant>, began: Instant }
const LONGEST: Duration = Duration::from_secs(15 * 60);
const PEEK_AFTER: Duration = Duration::from_secs(45);
impl Watch {
    /// `before` : réponses déjà sur la page avant l'envoi.
    fn new(ai: Ai, page: String, before: usize, now: Instant) -> Self { Self { ai, page, follow: Follow::sent(before), away: None, began: now } }
    fn view(&mut self, seen: Option<(&str, Look)>, app: bool) -> View {
        let Some((at, l)) = seen else { return View::Away };
        if !app {
            let at = at.trim_start_matches("https://").trim_start_matches("www.").trim_end_matches('/').to_string();
            if !at.starts_with(self.ai.host()) { return View::Away; }
            // L'adresse définitive arrive après l'envoi. Ensuite, une autre conversation n'est plus la nôtre.
            let settling = self.page == self.ai.host() || self.page.ends_with("/new") || self.page.contains("local-") || self.began.elapsed() < Duration::from_secs(12) && !self.page.contains("/c/");
            if at != self.page { if settling && at.contains('/') && !at.ends_with("/new") { self.page = at; } else if !settling { return View::Away; } }
        }
        if l.stop { View::Busy } else { View::Idle }
    }
    fn next(&mut self, v: View, l: Option<Look>, now: Instant) -> Next {
        if now.saturating_duration_since(self.began) > LONGEST { return Next::GiveUp; }
        if v == View::Away {
            let _ = self.follow.next(None);
            let since = *self.away.get_or_insert(now);
            return if now.saturating_duration_since(since) >= PEEK_AFTER { self.away = Some(now); Next::Peek } else { Next::Wait };
        }
        self.away = None;
        match self.follow.next(l) { Event::Nothing => Next::Wait, Event::Replied => Next::Done(true), Event::Stopped => Next::Done(false), Event::NeedsYou => Next::NeedsYou }
    }
}

/// Outil `ask_ai`. Rend la phrase à dire ; la suite se passe en fond.
pub async fn ask(args: &Value, exec: &ToolExecutor, cfg: &AppConfig, hub: Option<SteeringHub>) -> Result<String> {
    let done = send(args, exec, cfg, hub).await;
    if done.is_err() { mission::give_back(); }
    done
}
async fn send(args: &Value, exec: &ToolExecutor, cfg: &AppConfig, hub: Option<SteeringHub>) -> Result<String> {
    let get = |k: &str| args[k].as_str().unwrap_or("").trim().to_string();
    let ai = Ai::read(&get("ai")).ok_or_else(|| anyhow!("ask_ai needs ai: chatgpt or claude"))?;
    let (want, title) = (get("want").to_lowercase(), get("title"));
    ensure!(get("prompt").chars().count() >= 20, "ask_ai needs a complete prompt: goal, audience, content, style, sources");
    let mut prompt = full(&want, &title, &get("prompt"));
    // Le point ouvert se joint ici : le modèle n'a pas à le recopier.
    if args["attach"] == "briefing" { let text = crate::briefing::text().ok_or_else(|| anyhow!("no briefing is open"))?; prompt += &format!("\n\n---\n{}", text.chars().take(24_000).collect::<String>()); }
    // Claude a son appli de bureau ; ChatGPT toujours dans le navigateur choisi par l'utilisateur.
    let app = ai == Ai::Claude && args["place"] != "site" && !exec.apps.search(Some("claude"), 3).into_iter().all(|a| !a.name.eq_ignore_ascii_case("claude"));
    let mut place = open(ai, app, exec, cfg).await;
    let mut app = app;
    if app && place.is_err() { app = false; place = open(ai, false, exec, cfg).await; }
    let (snap, field) = place?;
    let before = look(&snap).answers;
    let sent = exec.execute("type_text", &json!({ "id": field, "text": prompt, "press_enter": true }), Some(&snap), cfg).await?;
    ensure!(!sent.output.contains("Aborted"), "stopped by the user");
    // La preuve que c'est parti : l'IA travaille, ou le champ s'est vidé.
    let window = snap.window.hwnd;
    let mut gone = false;
    let mut last = None;
    for _ in 0..14 {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let Ok(now) = exec.uia.snapshot_window(window, 200).await else { continue };
        let empty = composer(&now).is_some_and(|c| c.value.as_deref().unwrap_or("").trim().chars().count() < 12);
        gone = busy(&now) || empty && address(&now) != address(&snap);
        last = Some(now);
        if gone { break; }
    }
    ensure!(gone, "The prompt is written in {} but nothing shows that it was sent. Look at the screen once, click the send button if the text is still there, and do not type it again.", ai.name());
    let label = format!("{} : {}", ai.name(), if title.is_empty() { say("demande", "request").to_string() } else { title.chars().take(50).collect() });
    let ticket = jobs::start(Kind::Ask, &label);
    ticket.doing(&format!("{} {}", ai.name(), say("travaille", "is working")), 0.05);
    let watch = Watch::new(ai, last.as_ref().map(address).unwrap_or_default(), before, Instant::now());
    background::hold(window, true);
    let (exec, title) = (exec.clone(), title.clone());
    buadive_core::halt::spawn(async move { follow(watch, app, window, title, exec, hub, ticket).await; background::hold(window, false); });
    Ok(format!("{} {}", say("C'est envoyé à", "Sent to"), format_args!("{}. {} [Watched in the background: finish now with done and this sentence.]", ai.name(), say("Je te préviens quand c'est prêt.", "I'll tell you when it's ready."))))
}

/// Une conversation neuve, prête à écrire. Rend l'écran et le champ.
async fn open(ai: Ai, app: bool, exec: &ToolExecutor, cfg: &AppConfig) -> Result<(UiSnapshot, String)> {
    if app {
        exec.execute("open_app", &json!({ "app": "Claude" }), None, cfg).await?;
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let Ok(s) = exec.uia.snapshot_foreground(200).await else { continue };
            if !s.window.process_name.to_lowercase().starts_with("claude") { continue; }
            if let Some(n) = s.nodes.iter().find(|n| n.is_enabled && matches!(n.role.as_str(), "btn" | "link") && ["nouvelle conversation", "nouvelle discussion", "nouveau chat", "new chat"].contains(&n.name.trim().to_lowercase().as_str())) {
                let _ = exec.execute("click", &json!({ "id": n.id }), Some(&s), cfg).await;
                break;
            }
            if composer(&s).is_some() { break; }
        }
    } else {
        // Un onglet vide se réutilise. Une conversation ouverte reste comme elle est.
        exec.execute("open_url", &json!({ "url": ai.fresh(), "new_tab": !exec.blank_tab(ai.name(), ai.fresh()).await }), None, cfg).await?;
    }
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let Ok(s) = exec.uia.snapshot_foreground(200).await else { continue };
        let right = if app { s.window.process_name.to_lowercase().starts_with("claude") } else { address(&s).starts_with(ai.host()) };
        if right && !crate::settle::loading(&s) && let Some(c) = composer(&s) { let id = c.id.clone(); return Ok((s, id)); }
    }
    Err(anyhow!("{} is open but its message box cannot be read. It may need the user to sign in: say so in one sentence.", ai.name()))
}

async fn follow(mut watch: Watch, app: bool, window: isize, title: String, exec: ToolExecutor, hub: Option<SteeringHub>, ticket: jobs::Ticket) {
    let name = watch.ai.name();
    let quiet = |h: &Option<SteeringHub>| h.as_ref().is_none_or(|h| !h.task_active() && !h.speaking());
    let came;
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if ticket.stopped() {
            mission::end(); ticket.finish(State::Stopped, say("je ne surveille plus", "no longer watching")); return; }
        let seen = read(&exec, window).await;
        let v = watch.view(seen.as_ref().map(|(a, l)| (a.as_str(), *l)), app);
        match watch.next(v, seen.map(|s| s.1), Instant::now()) {
            Next::Wait => ticket.doing(&format!("{name} {}", match v { View::Away => say("travaille dans un onglet caché", "is working in a hidden tab"), _ => say("travaille", "is working") }), 0.1),
            Next::NeedsYou => { ticket.doing(&format!("{name} {}", say("attend ton accord", "is waiting for your approval")), 0.1); jobs::tell(&format!("{name} {}", say("attend ton accord.", "is waiting for your approval."))); }
            // Un coup d'œil dans l'onglet, seulement si l'utilisateur ne fait rien, puis retour où il était.
            Next::Peek => if !app && quiet(&hub) && idle() > Duration::from_secs(6) && !full_screen() {
                let before = exec.uia.foreground_window_info().await.ok();
                let query = if title.is_empty() { name.to_string() } else { title.clone() };
                if exec.reuse_page(&query, &format!("https://{}", watch.page)).await || exec.reuse_page(name, watch.ai.fresh()).await {
                    tokio::time::sleep(Duration::from_millis(900)).await;
                    let now = exec.uia.snapshot_foreground(200).await.ok().map(|s| (address(&s), look(&s)));
                    let v = watch.view(now.as_ref().map(|(a, l)| (a.as_str(), *l)), app);
                    if v == View::Busy && let Some(b) = before { let _ = exec.focus_hwnd(b.hwnd); }
                    let _ = watch.next(v, now.map(|s| s.1), Instant::now());
                }
            },
            Next::GiveUp => { let t = format!("{name} {}", say("n'a toujours pas fini après 15 minutes. Va voir l'onglet.", "still isn't done after 15 minutes. Have a look at the tab.")); ticket.finish(State::Failed, &t); jobs::tell(&t); return; }
            Next::Done(new) => { came = new; break }
        }
    }
    ticket.finish(State::Done, &format!("{name} {}", if came { say("a répondu", "has replied") } else { say("ne travaille plus, je ne vois pas de nouvelle réponse", "stopped working, I see no new answer") }));
    // Le résultat se regarde une fois, dès que l'utilisateur ne parle plus et que rien d'autre ne tourne.
    let Some(hub) = hub else { return };
    for _ in 0..600 { if !hub.task_active() && !hub.speaking() { break; } tokio::time::sleep(Duration::from_secs(1)).await; }
    // Seulement les mots de l'utilisateur : ni le titre choisi par le modèle, ni rien de la page.
    if let Some(text) = mission::go_on(name, came) { hub.send(SteerEvent::text_final(&text, text.split_whitespace().count())); }
}

/// La fenêtre, même recouverte. Sinon l'ancienne lecture, qui ne voit que ce qui est à l'écran.
async fn read(exec: &ToolExecutor, window: isize) -> Option<(String, Look)> {
    if let Ok(mut g) = exec.uia.glance(window, rules::known()).await {
        g.writable = !g.fields.is_empty();
        return Some((g.address.clone(), rules::look(&g)));
    }
    exec.uia.snapshot_window(window, 200).await.ok().map(|s| (address(&s), look(&s)))
}

#[cfg(windows)]
fn idle() -> Duration { buadive_cursor::desk::idle() }
#[cfg(windows)]
fn full_screen() -> bool { buadive_cursor::desk::full_screen() }
#[cfg(not(windows))]
fn idle() -> Duration { Duration::ZERO }
#[cfg(not(windows))]
fn full_screen() -> bool { false }

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_uia::Rect;

    fn page(url: &str, nodes: &[(&str, &str)]) -> UiSnapshot {
        let r = |y| Rect { left: 0, top: y, right: 400, bottom: y + 30 };
        let mut all = vec![UiNode { id: "e1".into(), role: "edit".into(), name: "Barre d'adresse et de recherche".into(), value: Some(url.into()), is_enabled: true, rect: r(900), ..Default::default() }];
        all.extend(nodes.iter().enumerate().map(|(i, (role, name))| UiNode { id: format!("n{i}"), role: (*role).into(), name: (*name).into(), is_enabled: true, rect: r(100 + i as i32 * 40), ..Default::default() }));
        UiSnapshot { nodes: all, ..Default::default() }
    }

    #[test]
    fn the_message_box_is_never_the_address_bar() {
        assert_eq!(composer(&page("chatgpt.com", &[("btn", "Projets"), ("edit", "Demander à ChatGPT")])).unwrap().name, "Demander à ChatGPT");
        assert_eq!(composer(&page("claude.ai/new", &[("edit", "")])).unwrap().id, "n0");
        assert!(composer(&page("chatgpt.com", &[("btn", "Se connecter")])).is_none());
    }

    fn see(w: &mut Watch, s: &UiSnapshot, now: Instant) -> Next { let l = look(s); let v = w.view(Some((&address(s), l)), false); w.next(v, Some(l), now) }

    #[test]
    fn the_end_is_noticed_without_a_model() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut w = Watch::new(Ai::ChatGpt, "chatgpt.com".into(), 0, t0);
        let field = ("edit", "Demander à ChatGPT");
        let working = page("chatgpt.com/c/local-1", &[("btn", "Arrêter"), field]);
        let saved = page("chatgpt.com/c/42", &[("btn", "Arrêter"), field]);
        let done = page("chatgpt.com/c/42", &[("btn", "Copier"), field]);
        assert_eq!(see(&mut w, &working, at(2)), Next::Wait);
        assert_eq!((see(&mut w, &saved, at(4)), w.page.as_str()), (Next::Wait, "chatgpt.com/c/42"));
        // Un court silence entre deux étapes n'est pas la fin.
        assert_eq!(see(&mut w, &done, at(6)), Next::Wait);
        see(&mut w, &saved, at(8));
        for s in [10, 12] { assert_eq!(see(&mut w, &done, at(s)), Next::Wait); }
        assert_eq!(see(&mut w, &done, at(14)), Next::Done(true));
    }

    /// Le défaut d'avant : six lectures calmes sans jamais l'avoir vu travailler suffisaient à dire « a fini ».
    #[test]
    fn it_is_never_finished_without_proof() {
        let t0 = Instant::now();
        let mut w = Watch::new(Ai::ChatGpt, "chatgpt.com/c/42".into(), 1, t0);
        let same = page("chatgpt.com/c/42", &[("btn", "Copier"), ("edit", "Demander à ChatGPT")]);
        for s in 0..200 { assert_eq!(see(&mut w, &same, t0 + Duration::from_secs(s * 2)), Next::Wait); }
        // La page n'affiche plus rien de lisible : on ne sait pas.
        for s in 200..220 { assert_eq!(see(&mut w, &page("chatgpt.com/c/42", &[]), t0 + Duration::from_secs(s * 2)), Next::Wait); }
        assert_eq!(see(&mut w, &same, t0 + Duration::from_secs(16 * 60)), Next::GiveUp);
        // Arrêté sur une erreur : dit comme tel.
        let mut w = Watch::new(Ai::ChatGpt, "chatgpt.com/c/42".into(), 1, t0);
        see(&mut w, &page("chatgpt.com/c/42", &[("btn", "Copier"), ("btn", "Arrêter"), ("edit", "Demander à ChatGPT")]), t0);
        assert_eq!((0..3).map(|_| see(&mut w, &same, t0)).last(), Some(Next::Done(false)));
    }

    #[test]
    fn a_hidden_tab_is_only_peeked_at_from_time_to_time() {
        let t0 = Instant::now();
        let mut w = Watch::new(Ai::ChatGpt, "chatgpt.com/c/42".into(), 0, t0);
        let other = page("youtube.com/watch", &[]);
        assert_eq!((0..120).filter(|s| see(&mut w, &other, t0 + Duration::from_secs(*s)) == Next::Peek).count(), 2);
        // Une autre conversation ChatGPT n'est pas la nôtre.
        assert_eq!(w.view(Some(("chatgpt.com/c/99", Look::default())), false), View::Away);
        assert_eq!(w.next(View::Away, None, t0 + Duration::from_secs(16 * 60)), Next::GiveUp);
    }

    #[test]
    fn nothing_is_written_to_an_ai_the_user_did_not_name() {
        assert!(named("Demande une image à ChatGPT", "chatgpt") && named("demande a cloud de faire un artefact", "claude"));
        assert!(!named("Fais-moi une belle image", "chatgpt") && !named("Demande à ChatGPT", "claude") && !named("x", "autre"));
        let p = full("artefact", "Bilan", "Fais un bilan des robots pour un débutant.");
        assert!(p.starts_with("Bilan\n") && p.contains("fond clair") && p.contains("source"));
        assert_eq!(full("texte", "", "Écris un poème."), "Écris un poème.");
    }
}
