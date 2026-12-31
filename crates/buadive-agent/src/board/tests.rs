use super::clean::*;
use super::*;

fn panels() -> Vec<Panel> {
    [("Les modèles comparés", Kind::Table), ("Ce qu'en dit X", Kind::Posts), ("Actus", Kind::News), ("Futurs possibles", Kind::Futures)].map(|(t, kind)| Panel {
        title: t.into(), kind, instruction: String::new(), state: State::Done, activity: String::new(), columns: vec![], items: vec![], note: String::new(), gone: false, turn: 0, before: 0,
    }).into()
}
fn today() -> chrono::NaiveDate { chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap() }
fn proof(s: &str) -> Evidence { let mut e = Evidence::default(); e.searches = 1; e.add(&json!([{ "type": "text", "text": s }])); e }

#[test]
fn spoken_orders_reach_the_right_panel() {
    let p = panels();
    for (said, want) in [
        ("Agrandis le tableau.", Order::Enlarge(0)), ("Sky, agrandis les tweets", Order::Enlarge(1)), ("Mets les actus en grand", Order::Enlarge(2)),
        ("agrandis la case 3", Order::Enlarge(2)), ("Agrandis en haut à droite", Order::Enlarge(1)), ("agrandis le vert", Order::Enlarge(2)),
        ("Creuse les tweets", Order::Dig(1)), ("creuse les futurs", Order::Dig(3)), ("Tu peux agrandir le tableau ?", Order::Enlarge(0)),
        ("Vue en 4", Order::Grid), ("Ferme le tableau", Order::Close), ("Creuse la case 2", Order::Dig(1)),
    ] { assert_eq!(voice::parse(said, &p, false), Some(want), "{said}"); }
    for (said, want) in [
        ("Ferme les tweets", Order::Shut(1)), ("Ferme la case 3", Order::Shut(2)), ("Mets le tableau à gauche", Order::Move(0, "gauche")),
        ("Mets les actus en haut à droite", Order::Move(2, "haut droite")), ("Remets-toi en vue en 4", Order::Grid),
    ] { assert_eq!(voice::parse(said, &p, false), Some(want), "{said}"); }
    assert_eq!(voice::parse("Vue en 3", &p[..3], false), Some(Order::Grid));
    assert_eq!(voice::parse("Vue en 3", &p, false), None);
    assert_eq!(voice::parse("Ferme", &p, true), Some(Order::Close));
    // Le tableau n'est pas devant, ou la phrase parle d'autre chose.
    for said in ["Ferme", "Ferme Discord", "Ferme la vidéo", "Mets Discord à gauche", "Mets les actus sur YouTube", "Agrandis Discord", "Agrandis la fenêtre", "Ferme l'onglet", "Ne ferme pas le tableau", "Creuse les tweets sur Mistral en Europe", "Mets la musique", "Ouvre YouTube", "Agrandis"] {
        assert_eq!(voice::parse(said, &p, false), None, "{said}");
    }
}

#[test]
fn only_public_web_links_pass() {
    assert_eq!(link("https://www.lemonde.fr/pixels/article/1.html?x=1#a").unwrap().1, "lemonde.fr");
    for bad in ["javascript:alert(1)", "JAVASCRIPT://x.fr/%0aalert(1)", "data:text/html,x", "file:///C:/a", "https://google.com@pirate.com/", "http://127.0.0.1/", "http://192.168.1.1/x", "http://2130706433/", "http://localhost/",
        "http://box.local/", "https://a.fr:8080/", "https://a.fr/\" onclick=\"x", "https://a.fr/ b", "//a.fr", "", "https://", "ms-settings:x", "http://0x7f.0x1/", "http://[::1]/"] {
        assert!(link(bad).is_none(), "{bad}");
    }
}

#[test]
fn invented_links_and_dates_are_dropped() {
    let e = proof(r#"Links: [{"title":"a","url":"https://www.site.fr/actu/ia-2026"}] voir https://site.fr/autre. "Le prix baisse encore cette semaine""#);
    let get = |v| item(&v, Kind::News, &e, today());
    let ok = get(json!({"title":"T","date":"2026-12-30","url":"https://www.site.fr/actu/ia-2026/"})).unwrap();
    assert!(ok.sure && ok.date == "2026-12-30" && ok.site == "site.fr");
    for url in ["https://site.fr", "https://site.fr/actu", "https://site.fr/actu/ia-2026-faux", "https://faux-site.fr/actu/ia-2026", "https://jamais.vu/x", "javascript:alert(1)"] {
        assert!(get(json!({"title":"T","url":url})).is_none(), "{url}");
    }
    assert_eq!(get(json!({"title":"T","date":"2027-05-01","url":"https://www.site.fr/actu/ia-2026"})).unwrap().date, "");
    // Rien cherché : tout viendrait de la mémoire du modèle.
    assert!(item(&json!({"title":"T","url":"https://a.fr/b"}), Kind::News, &Evidence::default(), today()).is_none());
    // Citation : seulement les mots réellement vus.
    let post = |t: &str| item(&json!({"author":"A","text":t,"url":"https://www.site.fr/actu/ia-2026"}), Kind::Posts, &e, today()).unwrap().quote;
    assert!(post("Le prix baisse encore cette semaine") && !post("Le prix monte encore cette semaine"));
    // Un scénario peut être sans source, mais alors sans lien ni date.
    let s = item(&json!({"title":"S","text":"t","date":"2026-01-01","url":"https://jamais.vu/x"}), Kind::Futures, &e, today()).unwrap();
    assert!(s.url.is_empty() && s.date.is_empty());
}

#[test]
fn a_single_unknown_site_is_marked() {
    let e = proof("https://cloudquell.com/a https://www.anthropic.com/news/x https://www.lemonde.fr/b https://autre.io/c");
    let lone = |v: Value| item(&v, Kind::Table, &e, today()).unwrap().lone;
    assert!(lone(json!({"cells":["a","b"],"url":"https://cloudquell.com/a"})));
    assert!(!lone(json!({"cells":["a","b"],"url":"https://cloudquell.com/a","url2":"https://autre.io/c"})), "deux sites");
    assert!(lone(json!({"cells":["a","b"],"url":"https://cloudquell.com/a","url2":"https://jamais.vu/c"})), "deuxième lien inventé");
    assert!(lone(json!({"cells":["a","b"],"url":"https://cloudquell.com/a","url2":"https://cloudquell.com/a"})), "deux fois le même");
    assert!(!lone(json!({"cells":["a","b"],"url":"https://www.lemonde.fr/b"})));
    assert!(!lone(json!({"cells":["a","b"],"url":"https://www.anthropic.com/news/x","source":"officielle"})));
}

#[test]
fn a_square_can_hold_a_real_app_or_page() {
    let ask = json!({"topic":"IA","panels":[{"title":"Actus","kind":"news","instruction":"x"},{"app":"Discord"},{"url":"https://www.youtube.com/","title":"YouTube"}]});
    let (_, research) = read_request(&ask).unwrap();
    assert_eq!(research.len(), 1);
    assert!(matches!(&read_squares(&ask)[..], [Square::Research, Square::App(a), Square::Page { title, .. }] if a == "Discord" && title == "YouTube"));
}

#[test]
fn text_from_the_web_is_flat_and_short() {
    assert_eq!(text("a\u{202e}b\n<cite index=\"1\">c</cite>\u{0}d", 50), "ab c d");
    assert_eq!(text("un deux trois quatre", 12), "un deux…");
    assert_eq!(text("<script>x</script>", 50), "<script>x</script>", "shown as text, never as HTML");
}

#[test]
fn objects_survive_any_cut_and_a_broken_line() {
    let raw = "```json\n[{\"a\":\"x } \\\" {\"},\n{\"b\":{\"c\":1}}]\n{\"cassé\":\"oubli\n{\"d\":2}\n";
    for size in [1, 3, 7, 200] {
        let mut o = Objects::default();
        let got: Vec<Value> = raw.chars().collect::<Vec<_>>().chunks(size).flat_map(|c| o.push(&c.iter().collect::<String>())).collect();
        assert_eq!(got, vec![json!({"a":"x } \" {"}), json!({"b":{"c":1}}), json!({"d":2})], "{size}");
    }
}

#[test]
fn incomplete_requests_are_repaired_instead_of_refused() {
    let ask = |v: Value| read_request(&v).map(|(t, p)| (t, p.into_iter().map(|a| a.kind).collect::<Vec<_>>()));
    let p = json!({"title":"A","kind":"news","instruction":"x"});
    assert_eq!(ask(json!({"topic":"IA","panels":[p, p, p]})).unwrap().1.len(), 3, "vue en 3");
    assert_eq!(ask(json!({"topic":"IA","panels":vec![p.clone(); 6]})).unwrap().1.len(), 4);
    assert_eq!(ask(json!({"topic":"IA"})).unwrap().1, [Kind::News, Kind::Table, Kind::Posts, Kind::Futures]);
    assert_eq!(ask(json!({"topic":"IA","count":3})).unwrap().1.len(), 3);
    assert_eq!(ask(json!({"topic":"IA","panels":[p]})).unwrap().1, [Kind::News, Kind::Table]);
    assert_eq!(ask(json!({"topic":"IA","panels":["Tableau comparatif", "Tweets", "Actus"]})).unwrap().1, [Kind::Table, Kind::Posts, Kind::News]);
    assert_eq!(ask(json!({"topic":"IA","panels":"[{\"kind\":\"table\"},{\"kind\":\"posts\"}]"})).unwrap().1, [Kind::Table, Kind::Posts]);
    let (t, asks) = read_request(&json!({"panels":[{"kind":"news","instruction":"les actus sur Mistral"},{"kind":"table"}]})).unwrap();
    assert_eq!(t, "les actus sur Mistral");
    assert!(asks.iter().all(|a| !a.title.is_empty() && !a.instruction.is_empty()));
    assert!(read_request(&json!({})).is_err());
    assert!(read_request(&json!({"panels":[{"app":"Discord"},{"app":"Opera"}]})).unwrap().1.is_empty());
}

#[cfg(target_os = "linux")]
mod live {
    use super::*;
    use std::path::PathBuf;
    use std::os::unix::fs::PermissionsExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn fake(body: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("sky-fake-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("claude");
        std::fs::write(&exe, format!("#!/bin/sh\necho $$ >> {}/pids\n{body}\n", dir.display())).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        (exe, dir)
    }
    fn alive(dir: &std::path::Path) -> usize {
        // Un zombie n'est plus un programme : il ne reste que son nom.
        std::fs::read_to_string(dir.join("pids")).unwrap_or_default().lines()
            .filter(|p| std::fs::read_to_string(format!("/proc/{p}/stat")).is_ok_and(|s| !s.contains(") Z "))).count()
    }
    async fn until(what: &str, f: impl Fn() -> bool) {
        for _ in 0..200 { if f() { return; } tokio::time::sleep(Duration::from_millis(25)).await; }
        panic!("{what}");
    }
    fn desk(exe: &std::path::Path) -> buadive_providers::research::Desk { let mut d = buadive_providers::research::Desk::of(&buadive_core::AppConfig { provider: buadive_core::ProviderKind::Claude, ..Default::default() }); d.exe = Some(exe.into()); d }
    async fn board(exe: &std::path::Path, limit: u64, hub: Option<SteeringHub>) -> (Arc<Board>, Launch) {
        let launch = Launch { desk: desk(exe), limit: Duration::from_millis(limit) };
        let b = Board::serve().await.unwrap();
        let asks = vec![Ask { title: "Actus".into(), kind: Kind::News, instruction: "x".into() }; 4];
        b.start("IA".into(), asks, launch.clone(), hub);
        (b, launch)
    }
    async fn http(b: &Board, raw: String) -> String {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", b.port)).await.unwrap();
        s.write_all(raw.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        while let Ok(Ok(n)) = tokio::time::timeout(Duration::from_millis(500), s.read_buf(&mut out)).await { if n == 0 { break; } }
        String::from_utf8(out).unwrap()
    }

    #[tokio::test]
    async fn stop_kills_every_researcher() {
        let (exe, dir) = fake("exec sleep 60");
        let hub = SteeringHub::new();
        let (b, _) = board(&exe, 60_000, Some(hub.clone())).await;
        until("four start", || alive(&dir) == 4).await;
        hub.request_cancel();
        until("all stopped", || alive(&dir) == 0).await;
        assert!(!b.working() && b.inner.lock().panels.iter().all(|p| p.state == State::Stopped));
    }

    #[tokio::test]
    async fn slow_and_broken_researchers_end_alone_and_leave_nothing() {
        let (exe, dir) = fake("exec sleep 60");
        let (b, launch) = board(&exe, 400, None).await;
        until("time limit", || !b.working() && alive(&dir) == 0).await;
        assert!(b.inner.lock().panels.iter().all(|p| p.state == State::Failed && p.note.contains("Trop long")));
        b.dig(1, "", &Launch { desk: desk(std::path::Path::new("/nulle/part")), ..launch }, None);
        until("missing program", || !b.working()).await;
        assert_eq!(b.inner.lock().panels[1].state, State::Failed);
    }

    #[tokio::test]
    async fn a_finished_researcher_leaves_at_once_even_if_its_program_lingers() {
        let search = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"https://a.fr/b"}]}}"#;
        let item = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"{\"title\":\"T\",\"date\":\"2026-01-02\",\"url\":\"https://a.fr/b\"}"}]}}"#;
        let (exe, dir) = fake(&format!("cat >/dev/null\ncat <<'X'\n{search}\n{item}\n{}\nX\nexec sleep 60", r#"{"type":"result","is_error":false,"usage":{}}"#));
        let (b, _) = board(&exe, 20_000, None).await;
        until("done and gone", || !b.working() && alive(&dir) == 0).await;
        let s = b.inner.lock();
        assert!(s.panels.iter().all(|p| p.state == State::Done && p.items.len() == 1));
    }

    #[tokio::test]
    async fn the_server_answers_only_its_own_page() {
        let (exe, _) = fake("exec sleep 5");
        let (b, _) = board(&exe, 1_000, None).await;
        let host = format!("127.0.0.1:{}", b.port);
        let get = |path: String, host: &str| format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n");
        let page = http(&b, get(format!("/{}/", b.token), &host)).await;
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("default-src 'none'") && !page.contains("NONCE"));
        assert!(http(&b, get("/".into(), &host)).await.starts_with("HTTP/1.1 404"));
        assert!(http(&b, get(format!("/{}/", "0".repeat(32)), &host)).await.starts_with("HTTP/1.1 404"));
        assert!(http(&b, get(format!("/{}/", b.token), "pirate.com")).await.starts_with("HTTP/1.1 404"), "DNS rebinding");
        assert!(http(&b, get(format!("/{}/?p=2", b.token), &host)).await.starts_with("HTTP/1.1 200"));
        let post = |origin: &str| format!("POST /{}/do HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nContent-Length: 13\r\n\r\n{{\"do\":\"stop\"}}", b.token);
        assert!(http(&b, post("https://pirate.com")).await.starts_with("HTTP/1.1 404"));
        assert!(b.working());
        assert!(http(&b, post(&format!("http://{host}"))).await.starts_with("HTTP/1.1 204"));
        assert!(!b.working());
        let live = http(&b, get(format!("/{}/live", b.token), &host)).await;
        assert!(live.contains("data: {") && live.contains("\"t\":\"all\""));
    }
}

#[test]
fn the_board_leads_to_the_next_step() {
    let mut p = panels();
    let one = |t: &str, u: &str| Item { title: t.into(), url: u.into(), site: "site.fr".into(), date: "2026-12-30".into(), ..Default::default() };
    p[1].items = vec![one("a", "https://site.fr/a")];
    p[2].items = vec![one("b", "https://site.fr/b"), one("c", ""), one("d", "https://site.fr/d")];
    for (said, want) in [
        ("Ouvre la 2e source.", Order::Source(2, 1)), ("Ouvre la deuxième source des actus", Order::Source(2, 1)), ("Ouvre le premier tweet", Order::Source(1, 0)), ("Montre-moi la source", Order::Source(1, 0)), ("Ouvre la dernière source des actus", Order::Source(2, 1)),
        ("Mets ça dans ma note.", Order::Note(None)), ("Note les actus dans le bloc-notes", Order::Note(Some(2))), ("Mets tout ça dans le bloc-notes", Order::Note(None)),
        ("Fais-en un résumé.", Order::Brief), ("Résume-moi ça", Order::Brief),
    ] { assert_eq!(voice::parse(said, &p, false), Some(want), "{said}"); }
    for said in ["Ouvre un article sur les chats", "Écris bonjour dans le bloc-notes", "Résume la page", "Mets la date de demain dans ma note"] { assert_eq!(voice::parse(said, &p, false), None, "{said}"); }
    p[2].kind = Kind::Table;
    p[2].columns = vec!["Nom".into(), "Prix".into()];
    p[2].items[0].cells = vec!["Un".into(), "10 €".into()];
    let text = Board::section(&p[2]);
    assert!(text.starts_with("ACTUS\n- Un, Prix 10 € (site.fr, 2026-12-30)\n  https://site.fr/b\n"), "{text}");
}
