//! Chaque geste, coupé à tous les moments possibles : rien ne part après l'arrêt, même si une nouvelle demande suit
//! aussitôt, et rien ne reste enfoncé. Les gestes sont notés, pas faits.
#![cfg(target_os = "linux")]
use buadive_core::halt::{self, rehearsal, Why};
use buadive_cursor::input::{draw_paced, mouse_drag_drop_tracked, mouse_multi_drag_drop_tracked};
use buadive_cursor::{held_inputs_count, hold_key, mouse_click, mouse_drag_cancellable, mouse_scroll, relative_move, send_hotkey, DragOptions, EaseCurve, MouseButton};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static ONE: Mutex<()> = Mutex::new(());
type Gesture = (&'static str, fn() -> anyhow::Result<()>);
const GESTURES: &[Gesture] = &[
    ("clics", || { for _ in 0..40 { mouse_click(0, 10, 10, false, true)?; std::thread::sleep(Duration::from_millis(2)); } Ok(()) }),
    ("raccourcis", || { for _ in 0..20 { send_hotkey("ctrl+shift+a")?; } Ok(()) }),
    ("molette", || { for _ in 0..6 { mouse_scroll(0, (5, 5), "down", 12)?; } Ok(()) }),
    ("touche tenue", || hold_key(0, "ctrl+w", 600, || false).map(|_| ())),
    ("glisser", || mouse_drag_cancellable(0, 0, 0, 900, 400, &DragOptions { modifiers: Some("shift"), button: Some(MouseButton::Middle), duration_ms: Some(700), ..Default::default() }, None, || false)),
    ("déposer", || mouse_drag_drop_tracked(0, 10, 10, None, 900, 700, None)),
    ("déposer plusieurs", || mouse_multi_drag_drop_tracked(0, &[(10, 10), (10, 30), (10, 50)], None, 900, 700, None)),
    ("dessin", || { let strokes: Vec<Vec<(i32, i32)>> = (0..30).map(|i| vec![(0, i * 9), (300, i * 9), (300, i * 9 + 200)]).collect(); draw_paced(0, &strokes, false, None, true, || false).map(|_| ()) }),
    ("regard 3D", || relative_move(0, 500, 200, 600, EaseCurve::Linear, || false)),
];

#[test]
fn no_gesture_survives_a_stop_whenever_it_falls() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut tried, mut cut, mut worst) = (0, 0, Duration::ZERO);
    for (name, gesture) in GESTURES {
        for at in [0u64, 1, 3, 7, 12, 19, 28, 41, 60, 85, 120, 170, 240] {
            halt::open(halt::stops()).unwrap();
            rehearsal::start();
            let order = halt::order();
            // Une fois sur deux, comme un fil oublié : même sans numéro, un geste long s'arrête. (Une suite de gestes, elle,
            // a besoin du numéro : `no_way_around` vérifie que tout l'agent en porte un.)
            let lost = at % 2 == 1 && !matches!(*name, "clics" | "raccourcis" | "molette");
            let t = std::thread::spawn(move || { let _h = (!lost).then(|| halt::Here::new(order)); gesture() });
            std::thread::sleep(Duration::from_millis(at));
            let asked = Instant::now();
            halt::stop(Why::Voice);
            let closed = Instant::now();
            // Le pire cas : il redemande quelque chose dans la foulée.
            halt::open(halt::stops()).unwrap();
            let r = t.join().unwrap();
            let late: Vec<_> = rehearsal::seen().into_iter().filter(|(_, w)| *w > closed).collect();
            // Un fil sans numéro qui n'avait pas encore commencé commence après la nouvelle demande : il est nouveau.
            if !(lost && at <= 3) { assert!(late.is_empty(), "{name} à {at} ms : {late:?}"); }
            if r.is_err() { cut += 1; }
            tried += 1;
            worst = worst.max(closed - asked);
            std::thread::sleep(Duration::from_millis(1));
            assert_eq!(held_inputs_count(), (0, 0), "{name} à {at} ms : quelque chose est resté enfoncé");
        }
    }
    println!("{tried} arrêts, {cut} gestes coupés en route, arrêt le plus lent {worst:?}");
    assert!(cut > tried / 2 && worst < Duration::from_millis(50));
}

#[test]
fn after_a_doubt_the_gesture_goes_on_whole() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    halt::open(halt::stops()).unwrap();
    let count = |pause: bool| {
        rehearsal::start();
        let t = std::thread::spawn(|| draw_paced(0, &[vec![(0, 0), (300, 0), (300, 300)], vec![(0, 9), (200, 9)]], false, None, true, || false));
        if pause {
            std::thread::sleep(Duration::from_millis(60));
            halt::doubt(Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(20));
            let n = rehearsal::seen().len();
            std::thread::sleep(Duration::from_millis(150));
            assert_eq!(rehearsal::seen().len(), n, "rien ne bouge pendant le doute");
            halt::go_on();
        }
        t.join().unwrap().unwrap();
        rehearsal::seen().iter().map(|s| s.0).collect::<Vec<_>>()
    };
    assert_eq!(count(false), count(true), "aucun trait perdu ni refait");
}
