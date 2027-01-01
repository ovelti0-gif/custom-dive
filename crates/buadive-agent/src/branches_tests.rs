use super::*;
use parking_lot::Mutex as Lock;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Quatre fenêtres simulées, avec les durées relevées dans une vraie trace (lecture 40 à 120 ms, mise au premier plan 200 ms).
#[derive(Clone)]
struct Sim { state: Arc<State> }
struct State {
    windows: Lock<Vec<(WindowInfo, Vec<(&'static str, String)>)>>,
    front: Lock<isize>,
    /// Gestes réels en cours : jamais plus d'un.
    hands: AtomicUsize,
    clash: AtomicBool,
    log: Lock<Vec<(isize, String)>>,
    playing: Lock<Vec<String>>,
    garble: AtomicBool,
}
fn window(hwnd: isize, title: &str, process: &str) -> WindowInfo { WindowInfo { hwnd, title: title.into(), process_name: process.into(), ..Default::default() } }

impl Sim {
    fn new() -> Self {
        let nodes = |l: &[(&'static str, &str)]| l.iter().map(|(r, n)| (*r, n.to_string())).collect::<Vec<_>>();
        Self { state: Arc::new(State {
            windows: Lock::new(vec![
                (window(1, "Friends - Discord", "Discord.exe"), nodes(&[("btn", "Paul (direct message)"), ("btn", "Léa (direct message)"), ("edit", "Find or start a conversation")])),
                (window(2, "Une chanson - Un groupe", "Spotify.exe"), nodes(&[("btn", "Play repeat"), ("btn", "Next")])),
                (window(3, "Une vidéo - YouTube – Opera", "opera.exe"), nodes(&[("btn", "Lecture (k)"), ("edit", "Champ d'adresse")])),
                (window(4, "Accueil – Opera", "opera.exe"), nodes(&[("edit", "Champ d'adresse")])),
            ]),
            front: Lock::new(4), hands: AtomicUsize::new(0), clash: AtomicBool::new(false), log: Lock::new(vec![]), playing: Lock::new(vec![]), garble: AtomicBool::new(false),
        }) }
    }
    async fn wait(ms: u64) { tokio::time::sleep(Duration::from_millis(ms)).await; }
    async fn hand(&self, w: &WindowInfo, what: String, ms: u64) -> Result<()> {
        if self.state.hands.fetch_add(1, Ordering::SeqCst) != 0 { self.state.clash.store(true, Ordering::SeqCst); }
        let right = *self.state.front.lock() == w.hwnd;
        Self::wait(ms).await;
        self.state.hands.fetch_sub(1, Ordering::SeqCst);
        if !right || *self.state.front.lock() != w.hwnd { self.state.clash.store(true, Ordering::SeqCst); }
        self.state.log.lock().push((w.hwnd, what));
        Ok(())
    }
    fn press(&self, hwnd: isize, name: &str) {
        self.state.log.lock().push((hwnd, format!("press {name}")));
        let mut all = self.state.windows.lock();
        let w = all.iter_mut().find(|w| w.0.hwnd == hwnd).unwrap();
        if let Some(who) = name.strip_suffix(" (direct message)") { w.0.title = format!("@{who} - Discord"); w.1.retain(|n| !n.1.starts_with("Message @")); w.1.push(("edit", format!("Message @{who}"))); }
    }
    fn said(&self, hwnd: isize) -> Vec<String> { self.state.log.lock().iter().filter(|l| l.0 == hwnd).map(|l| l.1.clone()).collect() }
}

impl World for Sim {
    async fn fork(&self) -> Result<Self> { Self::wait(12).await; Ok(self.clone()) }
    async fn find(&self, name: &str) -> Option<WindowInfo> {
        let q = fold(name);
        let all = self.state.windows.lock();
        all.iter().map(|w| &w.0).find(|w| fold(&w.process_name).trim_end_matches(".exe") == q).or_else(|| all.iter().map(|w| &w.0).find(|w| fold(&w.title).contains(&q))).cloned()
    }
    async fn open(&self, name: &str) -> Result<()> { bail!("'{name}' is neither open nor installed") }
    async fn see(&self, w: &WindowInfo, n: usize) -> Result<UiSnapshot> {
        Self::wait(if n <= 1 { 8 } else { 45 }).await;
        let all = self.state.windows.lock();
        let (info, nodes) = all.iter().find(|x| x.0.hwnd == w.hwnd).ok_or_else(|| anyhow!("gone"))?;
        Ok(UiSnapshot { window: info.clone(), nodes: nodes.iter().enumerate().map(|(i, (role, name))| UiNode { id: format!("e{i}"), role: role.to_string(), name: name.clone(), is_enabled: true, rect: buadive_uia::Rect { left: 10, top: 10 + i as i32 * 30, right: 90, bottom: 34 + i as i32 * 30 }, ..Default::default() }).collect(), ..Default::default() })
    }
    async fn act(&self, node: &UiNode, _: &str) -> Result<bool> {
        Self::wait(15).await;
        let hwnd = self.state.windows.lock().iter().find(|w| w.1.iter().any(|n| n.1 == node.name)).map(|w| w.0.hwnd).unwrap();
        self.press(hwnd, &node.name);
        Ok(true)
    }
    async fn media(&self, what: Move, app: &str) -> Option<bool> { Self::wait(150).await; self.state.playing.lock().push(format!("{what:?} {app}")); Some(true) }
    async fn browse(&self, _: &str) -> Result<()> { Ok(()) }
    async fn front(&self, w: &WindowInfo) -> Result<()> { Self::wait(200).await; *self.state.front.lock() = w.hwnd; Ok(()) }
    async fn click(&self, w: &WindowInfo, node: &UiNode) -> Result<()> { self.hand(w, format!("click {}", node.name), 45).await }
    async fn write(&self, w: &WindowInfo, text: &str) -> Result<Sure> { self.hand(w, format!("write {text}"), 60).await?; Ok(if self.state.garble.load(Ordering::SeqCst) { Sure::No } else { Sure::Yes }) }
    async fn keys(&self, w: &WindowInfo, keys: &str) -> Result<()> {
        self.hand(w, format!("keys {keys}"), 30).await?;
        if keys == "enter" && w.hwnd == 4 { self.state.windows.lock().iter_mut().find(|x| x.0.hwnd == 4).unwrap().0.title = "Un site – Opera".into(); }
        Ok(())
    }
    async fn wheel(&self, w: &WindowInfo, _: &str, _: i32) -> Result<()> { self.hand(w, "wheel".into(), 20).await }
}

fn four() -> Value {
    json!({"branches": [
        {"name": "Discord", "window": "Discord", "steps": [{"tool": "click", "args": {"name": "Paul"}}, {"tool": "type_text", "args": {"name": "Message @Paul", "text": "salut", "press_enter": true}}]},
        {"name": "Spotify", "window": "Spotify", "steps": [{"tool": "media", "args": {"action": "play"}}]},
        {"name": "YouTube", "window": "YouTube", "steps": [{"tool": "media", "args": {"action": "play", "app": "YouTube"}}]},
        {"name": "Opera", "window": "Accueil", "steps": [{"tool": "open_url", "args": {"url": "https://humanbenchmark.com/"}}]}]})
}
const GOAL: &str = "Sur Discord envoie salut à Paul, lance la musique sur Spotify, mets la vidéo YouTube et ouvre Human Benchmark dans Opera";

#[tokio::test(flavor = "multi_thread")]
async fn four_windows_move_together_without_mixing_keys() {
    // Une par une d'abord, comme la version 14.
    let alone = Sim::new();
    let t = Instant::now();
    for b in read(&four()).unwrap() { let done = run(vec![b], alone.clone(), GOAL, None).await; assert!(done[0].ok, "{done:?}"); }
    let one_by_one = t.elapsed().as_millis();
    let sim = Sim::new();
    let t = Instant::now();
    let done = run(read(&four()).unwrap(), sim.clone(), GOAL, None).await;
    let together = t.elapsed().as_millis();
    println!("{}\nune par une : {one_by_one} ms, ensemble : {together} ms (simulé)", report(&done));
    assert!(done.iter().all(|d| d.ok), "{done:?}");
    assert!(!sim.state.clash.load(Ordering::SeqCst), "deux gestes réels en même temps, ou dans la mauvaise fenêtre");
    assert_eq!(sim.said(1), ["press Paul (direct message)", "click Message @Paul", "write salut", "keys enter"]);
    assert_eq!(sim.said(4), [if cfg!(target_os = "macos") { "keys cmd+t" } else { "keys ctrl+t" }, "write https://humanbenchmark.com/", "keys enter"]);
    assert_eq!(sim.state.playing.lock().len(), 2);
    assert!(together * 10 < one_by_one * 8, "{together} contre {one_by_one}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_branch_leaves_the_others_and_blocks_only_what_depends_on_it() {
    let plan = json!({"branches": [
        {"name": "Discord", "steps": [{"tool": "click", "args": {"name": "Quelqu'un d'absent"}}]},
        {"name": "Spotify", "steps": [{"tool": "media", "args": {}}]},
        {"name": "Suite", "window": "Accueil", "after": "Discord", "steps": [{"tool": "hotkey", "args": {"keys": "f5"}}]},
        {"name": "Opera", "window": "YouTube", "after": "Spotify", "steps": [{"tool": "hotkey", "args": {"keys": "k"}}]}]});
    let sim = Sim::new();
    let done = run(read(&plan).unwrap(), sim.clone(), "peu importe", None).await;
    assert_eq!(done.iter().map(|d| d.ok).collect::<Vec<_>>(), [false, true, false, true], "{done:?}");
    assert!(done[0].note.contains("Paul (direct message)") && done[2].note.contains("because"), "{done:?}");
    assert!(sim.said(4).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_only_goes_to_the_person_he_named() {
    let sim = Sim::new();
    let done = run(read(&four()).unwrap()[..1].to_vec(), sim.clone(), "Envoie salut à Léa sur Discord", None).await;
    assert!(!done[0].ok && done[0].note.contains("did not name"), "{done:?}");
    assert!(!sim.said(1).iter().any(|s| s.contains("write") || s.contains("enter")));
    // Un texte sorti abîmé ne part pas.
    let sim = Sim::new();
    sim.state.garble.store(true, Ordering::SeqCst);
    let done = run(read(&four()).unwrap()[..1].to_vec(), sim.clone(), GOAL, None).await;
    assert!(!done[0].ok && !sim.said(1).iter().any(|s| s == "keys enter"), "{done:?}");
    assert!(right_person("envoie salut a Lucas", "@Lucas - Discord", "Message @Lucas"));
    assert!(right_person("écris à Mathis", "@Matis - Discord", "Message @Matis"), "mal orthographié par la voix");
    assert!(!right_person("envoie un message sur discord", "@Paul - Discord", "Message @Paul"));
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_ends_every_branch() {
    let plan = json!({"branches": [{"name": "Discord", "steps": [{"tool": "wait", "args": {"ms": 9000}}]}, {"name": "Spotify", "steps": [{"tool": "wait", "args": {"ms": 9000}}, {"tool": "media", "args": {}}]}]});
    let (sim, hub) = (Sim::new(), SteeringHub::new());
    let stop = hub.clone();
    buadive_core::halt::spawn(async move { Sim::wait(120).await; stop.stop_everything(buadive_core::halt::Why::Voice); });
    let t = Instant::now();
    let done = run(read(&plan).unwrap(), sim.clone(), "", Some(hub)).await;
    assert!(t.elapsed() < Duration::from_millis(600) && done.iter().all(|d| !d.ok && d.note == "stopped"), "{done:?}");
    assert!(sim.state.playing.lock().is_empty());
}

#[test]
fn bad_plans_are_refused_before_any_gesture() {
    for (plan, why) in [
        (json!({}), "branches"), (json!({"branches": [{"name": "A", "steps": []}]}), "no steps"),
        (json!({"branches": [{"name": "A", "steps": [{"tool": "draw_svg", "args": {}}]}]}), "cannot run"),
        (json!({"branches": [{"name": "A", "after": "B", "steps": [{"tool": "wait", "args": {}}]}]}), "waits for"),
    ] { let e = read(&plan).unwrap_err().to_string(); assert!(e.contains(why), "{e}"); }
}

#[test]
fn the_guide_is_only_for_several_windows() {
    let open = [window(1, "@Paul - Discord", "Discord.exe"), window(2, "Une chanson", "Spotify.exe"), window(3, "Une vidéo - YouTube – Opera", "opera.exe"), window(4, "Accueil – Opera", "opera.exe")];
    assert!(asked(GOAL, &open));
    assert!(asked("Mets la musique sur Spotify et la vidéo YouTube en pause", &open));
    for no in ["Ouvre Spotify.", "Envoie salut à Paul sur Discord", "Quelle heure il est ?", "Mets la musique et monte le son"] { assert!(!asked(no, &open), "{no}"); }
    assert_eq!(mentioned(GOAL, &open).iter().map(|w| w.hwnd).collect::<Vec<_>>(), [1, 2, 3, 4]);
}
