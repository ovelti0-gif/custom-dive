//! L'arrêt de bout en bout : la vraie boucle de l'agent, une fausse IA sur 127.0.0.1, des gestes notés au lieu d'être faits.
#![cfg(target_os = "linux")]
use buadive_agent::{aside, daily, halting, panel, AgentHarness, ToolExecutor};
use buadive_core::halt::{self, rehearsal, Why};
use buadive_core::{mission, AppConfig, ProviderKind, SteerEvent, SteeringHub, TraceStore};
use buadive_cursor::AppCatalog;
use buadive_providers::ProviderEngine;
use buadive_uia::UiaEngine;
use parking_lot::{Mutex, RwLock};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Ce que l'IA a reçu, et ce qu'elle répond : une règle par mot trouvé dans la demande, avec un délai.
type Rules = Arc<Mutex<Vec<(&'static str, u64, String)>>>;
async fn model(rules: Rules, asked: Arc<Mutex<Vec<String>>>) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let (rules, asked) = (rules.clone(), asked.clone());
            tokio::spawn(async move {
                let (mut all, mut buf) = (Vec::new(), [0u8; 65_536]);
                let text = loop {
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    all.extend_from_slice(&buf[..n]);
                    let t = String::from_utf8_lossy(&all).to_string();
                    let want = t.to_lowercase().split("content-length: ").nth(1).and_then(|r| r.lines().next()?.trim().parse::<usize>().ok());
                    if n == 0 || t.split_once("\r\n\r\n").is_some_and(|(_, b)| want.is_some_and(|w| b.len() >= w)) { break t; }
                };
                let body = text.split_once("\r\n\r\n").map_or("", |b| b.1);
                let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                let last = v["messages"].as_array().and_then(|m| m.last()).map(|m| m["content"].to_string()).unwrap_or_default();
                asked.lock().push(last.clone());
                let (wait, said) = rules.lock().iter().find(|(k, ..)| last.contains(k)).map_or((0, r#"{"done":"C'est fait."}"#.to_string()), |r| (r.1, r.2.clone()));
                tokio::time::sleep(Duration::from_millis(wait)).await;
                let body = serde_json::json!({"choices": [{"message": {"content": said}}]}).to_string();
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            });
        }
    });
    url
}
fn keys(n: usize) -> String { serde_json::json!({"steps": (0..n).map(|i| serde_json::json!({"tool": "hold_key", "args": {"keys": (format!("f{}", 13 + i % 5)), "ms": 120, "duration_ms": 120}})).collect::<Vec<_>>()}).to_string() }
/// Un outil bref occupe parfois un fil de tokio : l'essai, lui, compte sur l'horloge du système.
fn rest(ms: u64) { tokio::task::block_in_place(|| std::thread::sleep(Duration::from_millis(ms))) }
async fn until(what: &str, mut ok: impl FnMut() -> bool) { let t = Instant::now(); while !ok() { assert!(t.elapsed() < Duration::from_secs(12), "jamais arrivé : {what}"); tokio::task::block_in_place(|| std::thread::sleep(Duration::from_millis(4))); } }
fn presses() -> Vec<Instant> { rehearsal::seen().into_iter().map(|s| s.1).collect() }

#[test]
fn from_the_voice_to_the_last_gesture() {
    let dir = std::env::temp_dir().join(format!("arret-agent-{}", uuid::Uuid::new_v4()));
    // SAFETY: seul essai de ce fichier, avant tout autre fil. Les vrais réglages ne sont jamais touchés.
    unsafe { std::env::set_var("XDG_CONFIG_HOME", dir.join("config")); std::env::set_var("HOME", &dir); }
    tokio::runtime::Builder::new_multi_thread().worker_threads(6).enable_all().build().unwrap().block_on(all());
    let _ = std::fs::remove_dir_all(dir);
}

async fn all() {
    let (rules, asked): (Rules, _) = (Default::default(), Arc::new(Mutex::new(Vec::<String>::new())));
    let hub = SteeringHub::new().commanding();
    let mut cfg = AppConfig { provider: ProviderKind::OpenAiByok, model: "essai".into(), confirm_dialog_enabled: false, ..Default::default() };
    cfg.byok.openai_base_url = model(rules.clone(), asked.clone()).await;
    let me = AgentHarness::new(ProviderEngine::new(), ToolExecutor::new(UiaEngine::start().unwrap(), None, AppCatalog::new_indexed()), TraceStore::new(), hub.clone());
    daily::spawn(&tokio::runtime::Handle::current(), me.clone(), Arc::new(RwLock::new(cfg.clone())), |_| {});
    // La même boucle que l'application.
    let (runner, settings) = (me.clone(), cfg.clone());
    let mut events = hub.subscribe();
    tokio::spawn(async move {
        while let Ok(ev) = events.recv().await {
            if runner.hub.is_stale(&ev) || !ev.is_user_intent() || !ev.text_changed || runner.status().running { continue; }
            let _ = runner.run_with_events(ev, settings.clone(), None, None, &mut events).await;
        }
    });
    let say = |t: &str| hub.send(SteerEvent::text_final(t, t.split_whitespace().count()));
    let heard = |t: &str| if !hub.send_daily(t) { say(t) };
    let idle = || { let me = me.clone(); async move { until("fin de la tâche", || !me.status().running).await } };
    rehearsal::start();

    // 1. Au milieu d'une suite d'actions, et il redemande autre chose dans la même seconde.
    rules.lock().push(("chantier alpha", 0, keys(6)));
    say("fais le chantier alpha avec soin");
    until("deux gestes, le suivant en cours", || presses().len() >= 2 && mission::current().is_some_and(|m| m.doing.is_some())).await;
    let asked_at = Instant::now();
    hub.cancel(Why::Voice);
    let closed = Instant::now();
    assert!(panel::lines().last().unwrap().starts_with("Arrêt compris. J"), "{:?}", panel::lines());
    println!("arrêt : porte fermée, tout relâché et message prêt en {:?}", closed - asked_at);
    assert_eq!(buadive_cursor::held_inputs_count(), (0, 0));
    rest(700);
    assert!(presses().iter().all(|t| *t <= closed), "un geste est parti après l'arrêt");
    idle().await;
    assert!(mission::stopped());

    // 2. Les questions pendant l'arrêt : du journal, sans IA, sans rien rouvrir.
    let (calls, n) = (asked.lock().len(), presses().len());
    for (q, part) in [("Tu faisais quoi là ?", "fais le chantier alpha avec soin"), ("T'allais faire quoi ?", "je comptais"), ("Qu'est-ce que t'as touché ?", "raccourci")] {
        heard(q);
        until(q, || panel::lines().last().is_some_and(|l| l.contains(part)) || me.status().output_text.contains(part)).await;
    }
    assert_eq!((asked.lock().len(), presses().len(), halt::frozen()), (calls, n, true));

    // 3. « Vas-y » : le but, ce qui est fait, l'étape coupée et l'interdit partent à l'IA. Rien n'est refait par raccourci.
    heard("Ok vas-y reprends mais ne va pas dans le dossier Travail");
    until("reprise", || asked.lock().len() > calls).await;
    let prompt = asked.lock().last().unwrap().clone();
    for part in ["RESUMING", "never redo", "dossier Travail", "chantier alpha"] { assert!(prompt.contains(part), "{part} absent de la reprise"); }
    until("elle agit de nouveau", || presses().len() > n).await;
    hub.cancel(Why::Keyboard);
    idle().await;
    heard("Laisse tomber");
    until("abandon", || !mission::stopped()).await;

    // 4. L'IA répond après l'arrêt, et une nouvelle demande a déjà rouvert la porte : la vieille réponse est jetée.
    rules.lock().push(("chantier beta", 500, keys(4)));
    let before = asked.lock().len();
    say("lance le chantier beta tranquillement");
    until("question posée", || asked.lock().len() > before).await;
    rehearsal::start();
    hub.cancel(Why::Voice);
    idle().await;
    say("raconte une blague courte");
    rest(900);
    idle().await;
    assert!(presses().is_empty(), "la réponse en route a agi");

    // 5. Une phrase encore dans la file au moment de l'arrêt ne démarre pas.
    let before = asked.lock().len();
    let late = { let mut e = SteerEvent::text_final("fais le chantier alpha encore", 5); e.stops = Some(halt::stops()); e };
    hub.cancel(Why::Button);
    hub.send(late);
    rest(250);
    assert!(!me.status().running && asked.lock().len() == before);

    // 6. Le second modèle répond « c'est un ordre » après l'arrêt : sa phrase est périmée elle aussi.
    rules.lock().insert(0, ("agrandis le machin", 400, ">".into()));
    let order = halt::open(halt::stops()).unwrap();
    let (side, c) = (me.clone(), cfg.clone());
    let talk = tokio::spawn(halt::under(order, async move { aside::hear(&side, c, "dis, pourquoi agrandis le machin ?").await }));
    rest(150);
    hub.cancel(Why::Voice);
    talk.await.unwrap();
    rest(250);
    assert!(!me.status().running);

    // 7. Une phrase inquiète jamais prévue : figé d'abord, compris ensuite. « ! » l'arrête, « - » le laisse continuer.
    for (sign, stops) in [("!", true), ("-", false)] {
        rules.lock().retain(|r| r.0 != "photos de vacances");
        rules.lock().insert(0, ("photos de vacances", 150, sign.into()));
        rehearsal::start();
        say("fais le chantier alpha avec soin");
        until("un geste", || !presses().is_empty()).await;
        assert!(!hub.obey(halt::ear::Verdict::Ask, "houlà mes photos de vacances"));
        rest(30);
        let n = presses().len();
        rest(90);
        assert_eq!(presses().len(), n, "figé pendant qu'il cherche le sens");
        until("tranché", || !halt::doubting()).await;
        if stops { assert!(halt::frozen()); idle().await; assert!(panel::lines().iter().any(|l| l.contains("Je t'écoute") || l.contains("compris"))); }
        else { until("il continue", || presses().len() > n).await; hub.cancel(Why::Voice); idle().await; }
        mission::drop_it();
    }

    // 8. L'IA ne sait pas répondre : il reste arrêté.
    rules.lock().insert(0, ("mon vieux carnet", 9_000, "-".into()));
    say("fais le chantier alpha avec soin");
    until("en route", || me.status().running).await;
    let t = Instant::now();
    hub.obey(halt::ear::Verdict::Ask, "aïe mon vieux carnet");
    until("arrêt sans réponse", halt::frozen).await;
    println!("sens introuvable : arrêté après {:?}", t.elapsed());
    idle().await;
    halting::answer(&me, mission::heard::Ask::Drop);
}
