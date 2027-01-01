//! Ce qui ne part jamais vers une IA : les champs de mot de passe et les gestionnaires de mots de passe.
//! Cachés dans l'image avant qu'elle soit encodée, et retirés du texte lu dans la fenêtre.
//! L'idée de masquer avant l'envoi vient de ZeroDrag ; ce code est écrit ici.
use parking_lot::Mutex;
use std::time::{Duration, Instant};

/// Gauche, haut, droite, bas, en pixels de l'écran.
pub type Area = [i32; 4];

struct Seen { window: isize, frame: Area, fields: Vec<Area>, at: Instant }
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

/// Une fenêtre vient d'être lue : où sont ses champs secrets.
pub fn note(window: isize, frame: Area, fields: Vec<Area>) {
    let mut all = SEEN.lock();
    all.retain(|s| s.window != window && s.at.elapsed() < Duration::from_secs(600));
    if !fields.is_empty() { all.push(Seen { window, frame, fields, at: Instant::now() }); }
}
/// Les champs secrets connus d'une fenêtre, là où elle se trouve maintenant. Un peu plus grands : le bord d'un caractère suffit à le lire.
pub fn fields(window: isize, now: Area) -> Vec<Area> {
    SEEN.lock().iter().filter(|s| s.window == window).flat_map(|s| {
        let (dx, dy) = (now[0] - s.frame[0], now[1] - s.frame[1]);
        s.fields.iter().map(move |f| [f[0] + dx - 4, f[1] + dy - 4, f[2] + dx + 4, f[3] + dy + 4])
    }).collect()
}

/// Un champ dont le nom parle d'un secret, même quand « afficher le mot de passe » est coché.
pub fn is_secret_field(name: &str) -> bool {
    let n = crate::french::fold(name);
    ["password", "mot de passe", "motdepasse", "passwd", "passphrase", "phrase secrete", "code secret", "cryptogramme", "code de securite", "security code", "cvv", "cvc", "one time code", "code de verification", "verification code"].iter().any(|w| n.contains(w))
        // « Mot de passe oublié ? », « Rechercher dans les mots de passe ».
        && !["oubli", "forgot", "recherch", "search"].iter().any(|w| n.contains(w))
}

/// Un gestionnaire de mots de passe, une demande de mot de passe de Windows, ou la page des mots de passe d'un navigateur.
pub fn is_keeper(program: &str, title: &str) -> bool {
    let p = program.to_lowercase();
    let p = p.rsplit(['\\', '/']).next().unwrap_or("").trim_end_matches(".exe").to_string();
    const APPS: &[&str] = &["1password", "bitwarden", "keepass", "keepassxc", "dashlane", "lastpass", "nordpass", "protonpass", "proton pass", "enpass", "roboform", "keeperpasswordmanager", "credentialuibroker", "stickypassword", "passwordsafe", "pwsafe", "buttercup"];
    if APPS.contains(&p.as_str()) { return true; }
    let t = crate::french::fold(title);
    let page = t.split([" - ", " – ", " — ", " | "].iter().find(|s| t.contains(**s)).copied().unwrap_or("\u{0}")).next().unwrap_or("").trim().to_string();
    matches!(p.as_str(), "chrome" | "msedge" | "opera" | "brave" | "firefox" | "vivaldi" | "arc")
        && ["google password manager", "gestionnaire de mots de passe de google", "gestionnaire de mots de passe", "gestionnaire de mots de passe google", "password manager", "passwords", "mots de passe", "mots de passe enregistres", "bitwarden", "bitwarden web vault", "bitwarden password manager", "1password", "lastpass", "dashlane", "proton pass", "nordpass"].contains(&page.as_str())
}

/// Une appli jamais regardée : gestionnaire de mots de passe, ou interdite par l'utilisateur. Vaut même si elle n'est que visible à côté.
pub fn never_seen(program: &str, title: &str) -> bool { is_keeper(program, title) || crate::zones::window(program.rsplit(['\\', '/']).next().unwrap_or(program), title).is_err() || crate::config::excluded_now(program, title) }

/// Ce qui reste visible d'une zone sous d'autres fenêtres.
pub fn visible(area: Area, above: &[Area]) -> Vec<Area> {
    let mut left = vec![area];
    for a in above {
        left = left.into_iter().flat_map(|r| {
            let i = [r[0].max(a[0]), r[1].max(a[1]), r[2].min(a[2]), r[3].min(a[3])];
            if i[0] >= i[2] || i[1] >= i[3] { return vec![r]; }
            [[r[0], r[1], r[2], i[1]], [r[0], i[3], r[2], r[3]], [r[0], i[1], i[0], i[3]], [i[2], i[1], r[2], i[3]]].into_iter().filter(|p| p[0] < p[2] && p[1] < p[3]).collect()
        }).collect();
    }
    left
}

/// Recouvre des zones de l'écran dans une image BGRA réduite. `from` : la zone de l'écran que montre l'image.
pub fn cover(bgra: &mut [u8], w: u32, h: u32, from: Area, hidden: &[Area]) {
    let (sw, sh) = ((from[2] - from[0]).max(1) as f64, (from[3] - from[1]).max(1) as f64);
    for a in hidden {
        // Arrondi vers l'extérieur : aucun pixel du bord ne reste.
        let x = |v: i32, up: bool| { let p = (v - from[0]) as f64 * w as f64 / sw; (if up { p.ceil() } else { p.floor() }).clamp(0., w as f64) as usize };
        let y = |v: i32, up: bool| { let p = (v - from[1]) as f64 * h as f64 / sh; (if up { p.ceil() } else { p.floor() }).clamp(0., h as f64) as usize };
        let (x0, x1, y0, y1) = (x(a[0], false), x(a[2], true), y(a[1], false), y(a[3], true));
        for row in y0..y1 { for px in bgra[(row * w as usize + x0) * 4..(row * w as usize + x1.max(x0)) * 4].chunks_exact_mut(4) { px.copy_from_slice(&[90, 90, 90, 255]); } }
    }
}

#[test]
fn secrets_are_covered_before_encoding() {
    note(7, [100, 100, 500, 400], vec![[200, 200, 300, 220]]);
    // La fenêtre a bougé de 10 pixels.
    let f = fields(7, [110, 100, 510, 400]);
    assert_eq!(f, vec![[206, 196, 314, 224]]);
    let mut img = vec![255u8; 200 * 150 * 4];
    cover(&mut img, 200, 150, [110, 100, 510, 400], &f);
    let at = |x: usize, y: usize| img[(y * 200 + x) * 4];
    assert!(at(48, 48) == 90 && at(101, 61) == 90 && at(75, 55) == 90 && at(40, 55) == 255 && at(75, 70) == 255);
    note(7, [0; 4], vec![]);
    assert!(fields(7, [0; 4]).is_empty());
    cover(&mut img, 200, 150, [0, 0, 200, 150], &[[-50, -50, 900, 900]]);
    assert!(img.chunks(4).all(|p| p[0] == 90));
}

#[test]
fn only_real_password_places_are_hidden() {
    assert!(is_keeper("C:\\x\\Bitwarden.exe", "") && is_keeper("opera.exe", "Bitwarden Web vault - Opera") && is_keeper("chrome.exe", "Gestionnaire de mots de passe – Google Chrome"));
    assert!(!is_keeper("opera.exe", "Les meilleurs gestionnaires de mots de passe - YouTube") && !is_keeper("discord.exe", "1password"));
    assert!(is_secret_field("Mot de passe") && is_secret_field("CVC") && !is_secret_field("Mot de passe oublié ?") && !is_secret_field("Message"));
    assert_eq!(visible([0, 0, 10, 10], &[[0, 0, 10, 10]]), Vec::<Area>::new());
    let parts = visible([0, 0, 10, 10], &[[2, 2, 8, 8]]);
    assert_eq!(parts.iter().map(|p| (p[2] - p[0]) * (p[3] - p[1])).sum::<i32>(), 100 - 36);
}
