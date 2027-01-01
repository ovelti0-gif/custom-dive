//! La porte des gestes, dans son propre programme : l'arrêt vaut pour tout le processus.
use buadive_core::halt::{self, rehearsal, Why};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static ONE: Mutex<()> = Mutex::new(());
fn alone() -> std::sync::MutexGuard<'static, ()> {
    let g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    halt::go_on();
    halt::open(halt::stops()).unwrap();
    rehearsal::start();
    g
}
fn press() -> bool { halt::act("clic", || Ok(())).is_ok() }

#[test]
fn a_stop_refuses_everything_prepared_before_even_after_a_new_order() {
    let _g = alone();
    let old = halt::open(halt::stops()).unwrap();
    let heard = halt::stops();
    { let _h = halt::Here::new(old); assert!(press()); }
    halt::stop(Why::Voice);
    { let _h = halt::Here::new(old); assert!(!press()); }
    assert!(!press(), "hors de toute demande, rien ne part pendant l'arrêt");
    assert!(halt::open(heard).is_err(), "une phrase dite avant l'arrêt n'ouvre rien");
    // Un travail lancé pendant l'arrêt (répondre à une question) n'aura jamais le droit d'agir.
    let between = halt::order();
    let new = halt::open(halt::stops()).unwrap();
    { let _h = halt::Here::new(old); assert!(!press(), "l'ancienne demande reste périmée"); }
    { let _h = halt::Here::new(between); assert!(!press(), "né pendant l'arrêt"); }
    { let _h = halt::Here::new(new); assert!(press()); }
}

/// Un geste long hors de toute demande : le nouvel ordre ne le ressuscite pas.
#[test]
fn a_long_gesture_keeps_the_number_it_started_with() {
    let _g = alone();
    let (n, go) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (m, wait) = (n.clone(), go.clone());
    let t = std::thread::spawn(move || {
        let _here = halt::gesture().unwrap();
        assert!(press());
        m.fetch_add(1, Ordering::SeqCst);
        while wait.load(Ordering::SeqCst) == 0 { std::thread::yield_now(); }
        press()
    });
    while n.load(Ordering::SeqCst) == 0 { std::thread::yield_now(); }
    halt::stop(Why::Button);
    halt::open(halt::stops()).unwrap();
    go.store(1, Ordering::SeqCst);
    assert!(!t.join().unwrap());
}

/// Huit fils frappent sans pause. Rien ne part après le retour de `stop`, et l'arrêt est immédiat.
#[test]
fn nothing_slips_through_while_eight_threads_hammer() {
    let _g = alone();
    let mut worst = Duration::ZERO;
    for round in 0..200 {
        rehearsal::start();
        let order = halt::open(halt::stops()).unwrap();
        let threads: Vec<_> = (0..8).map(|_| std::thread::spawn(move || { let _h = halt::Here::new(order); while press() {} })).collect();
        std::thread::sleep(Duration::from_micros(300 + round * 7));
        let asked = Instant::now();
        halt::stop(Why::Voice);
        let closed = Instant::now();
        worst = worst.max(closed - asked);
        for t in threads { t.join().unwrap(); }
        let late = rehearsal::seen().iter().filter(|(_, at)| *at > closed).count();
        assert_eq!(late, 0, "tour {round}");
    }
    println!("fermeture la plus lente : {worst:?}");
    assert!(worst < Duration::from_millis(50), "{worst:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_way_to_launch_work_carries_the_number() {
    let _g = alone();
    let order = halt::open(halt::stops()).unwrap();
    let (tx, _) = tokio::sync::broadcast::channel::<()>(1);
    let works = halt::under(order, async {
        let (mut a, mut b, mut c) = (tx.subscribe(), tx.subscribe(), tx.subscribe());
        let inner = tx.subscribe();
        vec![
            halt::spawn(async move { let _ = a.recv().await; press() }),
            halt::spawn(async move { let _ = b.recv().await; halt::blocking(press).await.unwrap() }),
            halt::spawn(async move { let _ = c.recv().await; halt::thread(press).join().unwrap() }),
            halt::blocking(move || { let mut r = inner; let _ = r.blocking_recv(); press() }),
        ]
    }).await;
    halt::stop(Why::Keyboard);
    halt::open(halt::stops()).unwrap();
    tx.send(()).unwrap();
    for (i, w) in works.into_iter().enumerate() { assert!(!w.await.unwrap(), "travail {i}"); }
}

#[test]
fn a_doubt_holds_gestures_then_lets_them_go_or_stops() {
    let _g = alone();
    // Ce n'était pas un arrêt : rien n'est perdu.
    halt::doubt(Duration::from_secs(5));
    let t = std::thread::spawn(|| (press(), Instant::now()));
    std::thread::sleep(Duration::from_millis(60));
    let freed = Instant::now();
    halt::go_on();
    let (ok, at) = t.join().unwrap();
    assert!(ok && at >= freed);
    // Un arrêt : le geste qui attendait est jeté.
    halt::doubt(Duration::from_secs(5));
    let t = std::thread::spawn(press);
    std::thread::sleep(Duration::from_millis(20));
    halt::stop(Why::Voice);
    assert!(!t.join().unwrap());
    // Personne ne tranche : c'est un arrêt.
    halt::open(halt::stops()).unwrap();
    halt::doubt(Duration::from_millis(30));
    assert!(!press());
    assert!(halt::frozen());
}

/// Le serveur d'outils est un autre programme : un stop dit à l'application le coupe.
#[test]
fn another_program_obeys_the_same_stop() {
    let _g = alone();
    let dir = std::env::temp_dir().join(format!("arret-{}", std::process::id()));
    unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir); std::env::set_var("HOME", &dir); }
    std::fs::create_dir_all(buadive_core::AppConfig::config_path().parent().unwrap()).unwrap();
    halt::obey_other_programs();
    assert!(press());
    std::fs::write(buadive_core::AppConfig::config_path().with_file_name("arret"), "stop").unwrap();
    assert!(!press());
    halt::obey_other_programs();
    assert!(press(), "l'appel suivant repart");
}

#[test]
fn hooks_run_once_per_stop() {
    let _g = alone();
    static N: AtomicUsize = AtomicUsize::new(0);
    for _ in 0..3 { halt::on_stop("essai", |_| { N.fetch_add(1, Ordering::SeqCst); }); }
    halt::stop(Why::Mouse);
    assert_eq!(N.load(Ordering::SeqCst), 1);
}
