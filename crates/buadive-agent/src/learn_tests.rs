use super::*;
use buadive_uia::{Rect, UiNode, WindowInfo};
use std::cell::RefCell;

/// Une petite appli simulée : un bouton « Réglages » ouvre un panneau, qui montre « Thème sombre ».
struct App { panel: RefCell<bool>, dark: RefCell<bool>, renamed: bool, acts: RefCell<Vec<String>> }
impl App {
    fn new(renamed: bool) -> Self { Self { panel: RefCell::new(false), dark: RefCell::new(false), renamed, acts: RefCell::new(vec![]) } }
    fn screen(&self) -> UiSnapshot {
        let node = |id: &str, role: &str, name: &str, state: Option<&str>| UiNode { id: id.into(), role: role.into(), name: name.into(), is_enabled: true, state: state.map(str::to_string), rect: Rect { left: 0, top: 0, right: 40, bottom: 20 }, ..Default::default() };
        let mut nodes = vec![node("e1", "btn", if self.renamed { "Options" } else { "Réglages" }, None), node("e2", "edit", "Recherche", None)];
        if *self.panel.borrow() { nodes.push(node("e3", "chk", "Thème sombre", Some(if *self.dark.borrow() { "checked" } else { "unchecked" }))); }
        UiSnapshot { window: WindowInfo { title: "Dessinateur".into(), process_name: "dessinateur.exe".into(), hwnd: 7, ..Default::default() }, nodes, ..Default::default() }
    }
}
impl Stage for App {
    async fn see(&self) -> Option<UiSnapshot> { Some(self.screen()) }
    async fn act(&self, tool: &str, args: &Value, on: &UiSnapshot) -> Result<bool> {
        self.acts.borrow_mut().push(format!("{tool} {args}"));
        match on.find_node(None, args["name"].as_str()).map(|n| n.name.as_str()) { Some("Réglages") => *self.panel.borrow_mut() = true, Some("Thème sombre") => { let d = *self.dark.borrow(); *self.dark.borrow_mut() = !d; } _ => return Ok(false) }
        Ok(true)
    }
}
fn store(name: &str) -> MemoryStore { let d = std::env::temp_dir().join(format!("sky-learn-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); MemoryStore::in_dir(d) }

/// Le modèle a fait la demande : on note ce qu'il a fait, comme dans harness.rs.
fn by_model(s: &MemoryStore, goal: &str) -> bool {
    let app = App::new(false);
    let mut d = Diary::default();
    for (tool, args) in [("click", json!({"id": "e1"})), ("wait", json!({"ms": 300})), ("click", json!({"id": "e3"}))] {
        let before = app.screen();
        if tool == "click" { if args["id"] == "e1" { *app.panel.borrow_mut() = true; } else { *app.dark.borrow_mut() = true; } }
        d.saw(tool, &args, Some(&before), Some(&app.screen()), tool == "click");
    }
    d.end(s, goal, true)
}

#[tokio::test]
async fn an_unknown_app_becomes_a_reflex_then_falls_back_when_the_screen_differs() {
    let s = store("inconnue");
    let goal = "Mets le thème sombre.";
    assert!(context(&s, goal, Some(&App::new(false).screen()), false).contains("FIRST TIME IN DESSINATEUR"));
    for _ in 0..3 { assert!(s.cards().reflex(goal, Some("Dessinateur")).is_none()); assert!(by_model(&s, goal)); }
    assert!(!context(&s, goal, Some(&App::new(false).screen()), false).contains("FIRST TIME"));
    let (_, g) = s.cards().reflex("Ok, mets-moi le thème sombre", Some("Dessinateur")).unwrap();
    let app = App::new(false);
    let ms = replay(&app, &g, || false).await.unwrap();
    println!("réflexe simulé : {ms} ms, {} étapes, aucun modèle", g.etapes.len());
    assert!(*app.dark.borrow());
    // L'appli a changé : rien n'est cliqué au hasard, le modèle reprend.
    let other = App::new(true);
    let e = replay(&other, &g, || false).await.unwrap_err().to_string();
    assert!(e.contains("not there any more") && other.acts.borrow().is_empty(), "{e}");
    s.cards().replayed("Dessinateur", &g.demande, false, 0);
    assert!(s.cards().reflex(goal, Some("Dessinateur")).is_none());
    // Échap.
    assert!(replay(&App::new(false), &g, || true).await.is_err());
}

#[tokio::test]
async fn a_card_edited_by_hand_cannot_press_a_dangerous_button() {
    let g = Gesture { demande: "x y".into(), etapes: vec![Step { outil: "click".into(), cible: "Supprimer".into(), role: "btn".into(), ..Default::default() }], reussites: 9, ..Default::default() };
    assert!(replay(&App::new(false), &g, || false).await.unwrap_err().to_string().contains("never pressed"));
    let g = Gesture { etapes: vec![Step { outil: "type_text".into(), cible: "bonjour".into(), ..Default::default() }], ..g };
    assert!(replay(&App::new(false), &g, || false).await.is_err());
}

#[test]
fn personal_requests_and_typed_text_are_not_kept() {
    let s = store("perso");
    for goal in ["Mets le thème sombre pour Paul", "Mets le thème 45678", "Encore"] { assert!(!by_model(&s, goal), "{goal}"); }
    assert!(s.cards().all().iter().all(|c| c.gestes.is_empty()));
    let app = App::new(false);
    let mut d = Diary::default();
    d.saw("click", &json!({"id": "e1"}), Some(&app.screen()), Some(&app.screen()), true);
    d.saw("type_text", &json!({"id": "e2", "text": "un secret"}), Some(&app.screen()), Some(&app.screen()), true);
    assert!(!d.end(&s, "Cherche un pinceau", true));
    // Une demande ratée n'apprend rien.
    let mut d = Diary::default();
    d.saw("click", &json!({"id": "e1"}), Some(&app.screen()), Some(&app.screen()), true);
    assert!(!d.end(&s, "Ouvre les réglages", false));
    let all = std::fs::read_dir(s.cards().dir()).into_iter().flatten().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect::<String>();
    assert!(!all.contains("secret") && !all.contains("Paul"));
}
