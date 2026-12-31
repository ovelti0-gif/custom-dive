//! Parler pendant qu'une action tourne : la réponse vient d'à côté, l'action n'est ni arrêtée ni relancée. Faux modèle sur 127.0.0.1.
use buadive_agent::{AgentHarness, ToolExecutor, aside, panel};
use buadive_core::{AppConfig, ProviderKind, SteeringHub, TraceStore};
use buadive_cursor::AppCatalog;
use buadive_providers::ProviderEngine;
use buadive_uia::UiaEngine;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn model(calls: Arc<AtomicUsize>) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            calls.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let (mut all, mut buf) = (Vec::new(), [0u8; 65_536]);
                let text = loop {
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    all.extend_from_slice(&buf[..n]);
                    let t = String::from_utf8_lossy(&all).to_string();
                    let want = t.to_lowercase().split("content-length: ").nth(1).and_then(|r| r.lines().next()?.trim().parse::<usize>().ok());
                    if n == 0 || t.split_once("\r\n\r\n").is_some_and(|(_, b)| want.is_some_and(|w| b.len() >= w)) { break t; }
                };
                let said = text.rsplit("[THE USER SAYS]").next().unwrap_or("").to_string();
                let answer = if said.contains("violet") { "Pour aller avec la nuit." } else if said.contains("lune") { ">" } else { "-" };
                let body = serde_json::json!({"choices": [{"message": {"content": answer}}]}).to_string();
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            });
        }
    });
    url
}

#[tokio::test(flavor = "multi_thread")]
async fn questions_are_answered_while_the_action_goes_on() {
    let calls = Arc::new(AtomicUsize::new(0));
    let hub = SteeringHub::new();
    let me = AgentHarness::new(ProviderEngine::new(), ToolExecutor::new(UiaEngine::start().unwrap(), None, AppCatalog::new_indexed()), TraceStore::new(), hub.clone());
    let mut cfg = AppConfig { provider: ProviderKind::OpenAiByok, model: "essai".into(), ..Default::default() };
    cfg.byok.openai_base_url = model(calls.clone()).await;
    let mut task = hub.subscribe();
    // Un long dessin est en cours.
    { let mut l = me.live_status.write(); l.running = true; l.goal = "Dessine un renard".into(); }
    hub.set_task_active(true);
    let drawing = buadive_core::daily::talk::Front::hold();
    let epoch = hub.cancel_epoch();
    let quiet = |rx: &mut tokio::sync::broadcast::Receiver<_>| rx.try_recv().is_err();

    let t = Instant::now();
    aside::hear(&me, cfg.clone(), "Pourquoi tu as mis du violet ?").await;
    println!("réponse à une question : {} ms, faux modèle", t.elapsed().as_millis());
    assert_eq!(panel::lines().last().unwrap(), "Pour aller avec la nuit.");
    aside::hear(&me, cfg.clone(), "C'est magnifique !").await;
    assert!(panel::lines().last().unwrap().contains("je continue") && calls.load(Ordering::SeqCst) == 1, "un compliment ne coûte rien");
    // Il parle à quelqu'un d'autre : rien ne s'affiche.
    let n = panel::lines().len();
    aside::hear(&me, cfg.clone(), "Tiens mon frère vient de rentrer du boulot").await;
    assert_eq!(panel::lines().len(), n);
    assert!(quiet(&mut task) && hub.cancel_epoch() == epoch, "l'action n'a rien reçu");

    // Une vraie retouche rejoint la tâche.
    aside::hear(&me, cfg.clone(), "Est-ce que la lune serait mieux à gauche ?").await;
    assert!(task.try_recv().unwrap().text.contains("lune"));

    // Autre chose, ailleurs : le dessin se met en pause, puis reprend.
    let job = buadive_agent::jobs::start(buadive_agent::jobs::Kind::Draw, "dessin d'un renard");
    let hand = job.hand();
    let seen = tokio::spawn(async move { let mut paused = false; for _ in 0..400 { paused |= hand.paused(); if paused && !hand.paused() { return true; } tokio::time::sleep(Duration::from_millis(10)).await; } false });
    aside::hear(&me, cfg.clone(), "Ouvre exemple.fr").await;
    assert!(seen.await.unwrap(), "en pause, puis repris");
    assert!(quiet(&mut task) && panel::lines().last().unwrap().contains("Je reprends"), "{:?}", panel::lines());
    job.finish(buadive_agent::jobs::State::Done, "fini");

    // « Quand tu auras fini » attend la vraie fin.
    aside::hear(&me, cfg.clone(), "Quand tu auras fini, ouvre la calculatrice").await;
    assert!(panel::lines().last().unwrap().contains("ouvre la calculatrice"));
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(quiet(&mut task) && aside::waiting().len() == 1);
    me.live_status.write().running = false;
    hub.set_task_active(false);
    drop(drawing);
    let next = tokio::time::timeout(Duration::from_secs(3), task.recv()).await.unwrap().unwrap();
    assert_eq!(next.text, "ouvre la calculatrice");

    // « Stop » vide la file, et le dit.
    me.live_status.write().running = true;
    tokio::time::sleep(Duration::from_millis(700)).await;
    aside::hear(&me, cfg, "Après ça, dessine un chat").await;
    hub.request_cancel();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(aside::waiting().is_empty() && panel::lines().last().unwrap().contains("dessine un chat"));
}
