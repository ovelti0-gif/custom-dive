use super::*;
use buadive_uia::{UiNode, WindowInfo};

/// Une salle simulée : chaque demande au modèle prend 6 s et 12 000 jetons, puis devient un réflexe après trois réussites.
struct Fake { ms: u64, tokens: u64, runs: usize, stop_after: usize, lines: Vec<String>, broken: bool }
impl Gym for Fake {
    async fn go(&mut self, ex: &Exercise, _: Limits) -> Result<Result1> {
        self.runs += 1;
        ensure!(!self.broken, "raté");
        let learned = matches!(ex.kind, Kind::Ask { .. }) && self.lines.iter().filter(|l| l.starts_with(&ex.name) && l.contains('%')).count() >= 3;
        let ms = match ex.kind { Kind::Ask { .. } if !learned => { self.tokens += 12_000; 6_000 } _ => 700 };
        self.ms += ms;
        Ok(Result1 { ms, note: 100, ok: true, local: learned })
    }
    fn tokens(&self) -> u64 { self.tokens }
    fn elapsed(&self) -> Duration { Duration::from_millis(self.ms) }
    fn stopped(&self) -> bool { self.runs >= self.stop_after }
    fn show(&mut self, line: &str) { self.lines.push(line.into()); }
}
fn fake() -> Fake { Fake { ms: 0, tokens: 0, runs: 0, stop_after: usize::MAX, lines: vec![], broken: false } }

#[tokio::test]
async fn a_session_keeps_its_time_and_token_promises() {
    let plan = plan(None).unwrap();
    let limits = Limits::new(None);
    assert_eq!((limits.time.as_secs(), limits.tokens), (300, 150_000));
    println!("{}", limits.announce(&plan));
    let mut g = fake();
    let r = session(&mut g, &plan, limits).await;
    println!("{}\n{}", g.lines.join("\n"), r.summary());
    assert!(r.tokens <= limits.tokens && r.why == "programme terminé");
    assert!(r.scores.iter().any(|s| s.sans_modele && s.exercice.starts_with("calculatrice")));
    // Budget serré : aucun essai avec le modèle ne le dépasse.
    let r = session(&mut fake(), &plan, Limits { tokens: 30_000, ..limits }).await;
    assert!(r.tokens <= 30_000 && r.why == "budget atteint", "{} {}", r.tokens, r.why);
    let r = session(&mut fake(), &plan, Limits { time: Duration::from_secs(20), ..limits }).await;
    assert_eq!(r.why, "temps écoulé");
    // Échap, puis un exercice qui rate toujours.
    let mut g = Fake { stop_after: 2, ..fake() };
    assert_eq!(session(&mut g, &plan, limits).await.why, "arrêté");
    let mut g = Fake { broken: true, ..fake() };
    session(&mut g, &plan, limits).await;
    assert!(g.runs <= plan.len() * 2);
}

#[test]
fn never_trains_where_people_money_or_files_are() {
    for app in ["Discord", "WhatsApp", "Gmail", "Steam", "Valorant", "PayPal", "l'explorateur", "Chess.com"] { assert!(plan(Some(app)).is_err(), "{app}"); }
    assert!(plan(Some("Blender")).is_ok());
    let snap = |process: &str, label: &str| UiSnapshot { window: WindowInfo { title: "x".into(), process_name: process.into(), ..Default::default() }, nodes: vec![UiNode { id: "e1".into(), name: label.into(), role: "btn".into(), is_enabled: true, ..Default::default() }], ..Default::default() };
    let click = json!({ "id": "e1" });
    assert!(super::check("type_text", &json!({}), None).is_ok(), "no fence outside training");
    let check = |tool: &str, args: &Value, snap: Option<&UiSnapshot>| inside("blender", tool, args, snap);
    assert!(check("click", &click, Some(&snap("blender.exe", "Window"))).is_ok());
    assert!(check("click", &click, Some(&snap("blender.exe", "Delete"))).is_err());
    assert!(check("click", &click, Some(&snap("discord.exe", "Menu"))).is_err());
    for tool in ["type_text", "open_url", "parallel", "clipboard_write", "draw_svg", "fast_game"] { assert!(check(tool, &json!({}), Some(&snap("blender.exe", "x"))).is_err(), "{tool}"); }
    assert!(check("hotkey", &json!({ "keys": "escape" }), None).is_ok() && check("hotkey", &json!({ "keys": "ctrl+w" }), None).is_err());
}

#[test]
fn the_score_comes_from_the_page() {
    let page = |title: &str, texts: &[&str]| UiSnapshot { window: WindowInfo { title: title.into(), ..Default::default() }, nodes: texts.iter().map(|t| UiNode { name: (*t).into(), ..Default::default() }).collect(), ..Default::default() };
    assert_eq!(page_score(&page("Human Benchmark - Reaction Time Test", &["Reaction Time", "23 ms", "Save score"])), Some(23));
    assert_eq!(page_score(&page("Human Benchmark", &["Wait for green", "10 to 60 ms is normal"])), None);
    assert_eq!(page_score(&page("Autre page", &["23 ms"])), None);
}
