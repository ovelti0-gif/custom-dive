//! L'apparence, décrite dans un petit fichier de données : pas de code, pas de lien, pas d'image. L'IA peut l'écrire,
//! le programme la vérifie et l'applique aussitôt. L'arrêt, les demandes d'accord et les interdits n'en dépendent pas.
pub mod heard;
pub mod store;

use crate::config::AnswerStyle;
use parking_lot::RwLock;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hue(pub u8, pub u8, pub u8);
impl Hue {
    pub fn read(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 || !h.is_ascii() { return None; }
        let n = u32::from_str_radix(h, 16).ok()?;
        Some(Self((n >> 16) as u8, (n >> 8) as u8, n as u8))
    }
    fn light(self) -> f32 { let f = |v: u8| { let v = v as f32 / 255.; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(self.0) + 0.7152 * f(self.1) + 0.0722 * f(self.2) }
    pub fn over(self, back: Self, a: f32) -> Self { let m = |x: u8, y: u8| (x as f32 * a + y as f32 * (1. - a)).round() as u8; Self(m(self.0, back.0), m(self.1, back.1), m(self.2, back.2)) }
}
/// De 1 (invisible) à 21 (noir sur blanc).
pub fn contrast(a: Hue, b: Hue) -> f32 { let (a, b) = (a.light(), b.light()); (a.max(b) + 0.05) / (a.min(b) + 0.05) }
impl Serialize for Hue { fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(&format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)) } }
impl<'de> Deserialize<'de> for Hue { fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> { let s = String::deserialize(d)?; Hue::read(&s).ok_or_else(|| serde::de::Error::custom(format!("\"{s}\" is not a color like #1A2B3C"))) } }

/// Ce qui porte le texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Back { /// Un nuage doux autour des lettres, sans fond.
    Halo, /// Un panneau.
    Plate, /// Une bande par ligne.
    Strips }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Corner { Round, /// Coins coupés droit.
    Cut }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Texture { None, /// Lignes d'écran ancien.
    Lines, Grid, Dots }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arrive { Rise, Drop, Slide, Fade, /// Mot après mot, d'un coup.
    Type, None }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place { Top, Center, Bottom, Left, Right }

/// La bulle de réponse. Tailles en points, à l'échelle 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bubble {
    pub back: Back,
    /// Dégradé du haut vers le bas ; deux fois la même couleur pour un fond uni.
    pub fill: [Hue; 2], pub opacity: f32,
    pub radius: f32, pub corner: Corner,
    pub border: Hue, pub border_width: f32, /// En haut, en bas.
    pub border_opacity: [f32; 2],
    pub shadow: Hue, pub shadow_opacity: f32, pub shadow_size: f32, pub shadow_drop: f32,
    pub texture: Texture, pub texture_opacity: f32,
    pub text: Hue, pub strong: Hue, pub accent: Hue, pub marker: Hue,
    /// Nom d'une police installée. Vide : celle de l'application.
    pub font: String,
    pub size: f32, pub bold: bool, pub line: f32,
    /// Côtés, haut et bas.
    pub padding: [f32; 2], pub width: f32,
    pub arrive: Arrive, pub arrive_ms: u32,
    pub place: Option<Place>,
}
impl Bubble {
    pub fn of(style: AnswerStyle) -> Self {
        let blue = Hue(0x9C, 0xCB, 0xFF);
        let glass = Self {
            back: Back::Plate, fill: [Hue(17, 17, 19), Hue(9, 9, 11)], opacity: 0.985, radius: 20., corner: Corner::Round,
            border: Hue(255, 255, 255), border_width: 1., border_opacity: [0.2, 0.07], shadow: Hue(0, 0, 0), shadow_opacity: 0.34, shadow_size: 21., shadow_drop: 7.,
            texture: Texture::None, texture_opacity: 0., text: Hue(224, 224, 229), strong: Hue(255, 255, 255), accent: blue, marker: Hue(0xFF, 0xD8, 0x4A),
            font: String::new(), size: 19.5, bold: false, line: 1.5, padding: [24., 17.], width: 580., arrive: Arrive::Rise, arrive_ms: 130, place: None,
        };
        match style {
            AnswerStyle::Glass => glass,
            AnswerStyle::Clear => Self { back: Back::Halo, text: Hue(255, 255, 255), strong: blue, size: 22.5, bold: true, line: 1.42, padding: [2., 2.], ..glass },
            AnswerStyle::Subtitle => Self { back: Back::Strips, fill: [Hue(9, 9, 11); 2], opacity: 0.95, radius: 9., text: Hue(246, 246, 248), strong: blue, size: 20., bold: true, line: 1.62, padding: [12., 3.], shadow_opacity: 0.2, shadow_size: 12., shadow_drop: 0., ..glass },
        }
    }
}

/// Tout ce qui se règle. Une partie absente garde l'apparence d'origine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub name: String,
    pub bubble: Bubble,
    /// Le corps de l'encoche, ouverte comme fermée. Toujours sombre : ses textes sont clairs.
    pub notch: Hue,
    /// La flèche, de la pointe à la queue.
    pub cursor: [Hue; 3],
    /// Les marques qui montrent quelque chose à l'écran.
    pub marks: Hue,
}
impl Look {
    pub fn of(style: AnswerStyle) -> Self {
        Self { name: match style { AnswerStyle::Glass => "Verre noir", AnswerStyle::Clear => "Texte", AnswerStyle::Subtitle => "Bandes" }.into(), bubble: Bubble::of(style), notch: Hue(0, 0, 0), cursor: [Hue(159, 202, 255), Hue(70, 132, 255), Hue(52, 91, 244)], marks: Hue(0x2F, 0x86, 0xFF) }
    }
    /// Change seulement ce qui est donné. Une clé inconnue ou une valeur impossible est une erreur, dite telle quelle à l'IA.
    pub fn with(&self, change: &serde_json::Value) -> Result<Self, String> {
        fn merge(a: &mut serde_json::Value, b: &serde_json::Value) {
            match (a, b) { (serde_json::Value::Object(a), serde_json::Value::Object(b)) => for (k, v) in b { merge(a.entry(k.clone()).or_insert(serde_json::Value::Null), v); }, (a, b) => *a = b.clone() }
        }
        if serde_json::to_string(change).map_or(0, |s| s.len()) > 6_000 { return Err("this style is too long".into()); }
        let mut all = serde_json::to_value(self).map_err(|e| e.to_string())?;
        merge(&mut all, change);
        let mut look: Self = serde_json::from_value(all).map_err(|e| e.to_string())?;
        look.fit();
        look.check()?;
        Ok(look)
    }
    /// Ramène chaque nombre dans ce qui reste beau, à l'écran et sans coût.
    fn fit(&mut self) {
        let b = &mut self.bubble;
        let c = |v: &mut f32, lo: f32, hi: f32| *v = if v.is_finite() { v.clamp(lo, hi) } else { lo };
        c(&mut b.opacity, 0.88, 1.); c(&mut b.radius, 0., 40.); c(&mut b.border_width, 0., 4.); c(&mut b.shadow_opacity, 0., 0.8); c(&mut b.shadow_size, 0., 28.); c(&mut b.shadow_drop, -10., 12.);
        for o in &mut b.border_opacity { c(o, 0., 1.); }
        c(&mut b.texture_opacity, 0., 0.14); c(&mut b.size, 14., 30.); c(&mut b.line, 1.2, 1.9); c(&mut b.padding[0], if b.back == Back::Halo { 0. } else { 8. }, 48.); c(&mut b.padding[1], if b.back == Back::Plate { 8. } else { 0. }, 40.); c(&mut b.width, 320., 820.);
        b.arrive_ms = b.arrive_ms.min(320);
        self.name = self.name.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_string();
        b.font = b.font.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-')).take(60).collect::<String>().trim().to_string();
    }
    /// Lisible partout, ou refusé avec la raison.
    fn check(&self) -> Result<(), String> {
        let b = &self.bubble;
        if b.back != Back::Halo {
            // Le panneau laisse passer un peu de ce qu'il y a derrière : le pire est une page blanche ou un écran noir.
            let backs: Vec<Hue> = b.fill.iter().flat_map(|f| [f.over(Hue(255, 255, 255), b.opacity), f.over(Hue(0, 0, 0), b.opacity)]).collect();
            let worst = |c: Hue| backs.iter().map(|b| contrast(c, *b)).fold(21., f32::min);
            for (n, c, least) in [("text", b.text, 5.), ("strong", b.strong, 4.5), ("accent", b.accent, 3.)] { let w = worst(c); if w < least { return Err(format!("bubble.{n} is hard to read on bubble.fill (contrast {w:.1}, at least {least} needed): choose a color further from the background, or raise opacity")); } }
        }
        if b.back == Back::Halo {
            // Le nuage est noir sous des lettres claires ; sur une page claire, les lettres sombres d'origine prennent la suite.
            for (n, c, least) in [("text", b.text, 9.), ("strong", b.strong, 7.), ("accent", b.accent, 5.)] { if contrast(c, Hue(0, 0, 0)) < least { return Err(format!("bubble.{n} must be a light color with back halo")); } }
        }
        // Le surligneur porte un texte presque noir.
        if contrast(b.marker, Hue(24, 20, 4)) < 4.5 { return Err("bubble.marker must be a light color: dark text is written on it".into()); }
        if contrast(self.notch, Hue(212, 212, 216)) < 7. { return Err("notch must stay a dark color: its text is light".into()); }
        if contrast(self.cursor[0], self.cursor[2]) > 14. { return Err("cursor colors are too far apart to make one arrow".into()); }
        Ok(())
    }
}

static NOW: RwLock<Option<Look>> = RwLock::new(None);
/// Change à chaque nouvelle apparence : ce qui garde une image sait qu'elle est à refaire.
static TURN: AtomicU64 = AtomicU64::new(0);
pub fn turn() -> u64 { TURN.load(Ordering::Acquire) }
/// L'apparence choisie, ou `None` pour celle d'origine.
pub fn chosen() -> Option<Look> { NOW.read().clone() }
pub fn use_now(look: Option<Look>) { *NOW.write() = look; TURN.fetch_add(1, Ordering::AcqRel); }
pub fn notch() -> Hue { NOW.read().as_ref().map_or(Hue(0, 0, 0), |l| l.notch) }
pub fn cursor() -> [Hue; 3] { NOW.read().as_ref().map_or(Look::of(AnswerStyle::Glass).cursor, |l| l.cursor) }
pub fn marks() -> Hue { NOW.read().as_ref().map_or(Hue(0x2F, 0x86, 0xFF), |l| l.marks) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_original_looks_are_valid_style_files() {
        for s in [AnswerStyle::Clear, AnswerStyle::Glass, AnswerStyle::Subtitle] {
            let l = Look::of(s);
            assert_eq!(l.with(&json!({})).unwrap(), l, "{s:?}");
            let text = serde_json::to_string(&l).unwrap();
            assert_eq!(serde_json::from_str::<Look>(&text).unwrap(), l);
        }
    }
    #[test]
    fn only_what_he_asked_for_changes() {
        let l = Look::of(AnswerStyle::Glass);
        let r = l.with(&json!({"bubble": {"radius": 34}})).unwrap();
        assert_eq!(Look { bubble: Bubble { radius: 20., ..r.bubble.clone() }, ..r }, l);
    }
    #[test]
    fn an_impossible_style_is_refused_or_brought_back() {
        let l = Look::of(AnswerStyle::Glass);
        for bad in [json!({"bubble": {"text": "#222222"}}), json!({"bubble": {"text": "red"}}), json!({"bubble": {"script": "x"}}), json!({"stop": {"hidden": true}}), json!({"notch": "#FFFFFF"}), json!({"bubble": {"fill": ["#FFFFFF", "#FFFFFF"]}}), json!({"bubble": {"back": "video"}}), json!({"bubble": {"marker": "#101010"}}), json!({"name": "x".repeat(9_000)})] { assert!(l.with(&bad).is_err(), "{bad}"); }
        let b = l.with(&json!({"name": "a\nb", "bubble": {"radius": 9e9, "size": 1, "shadow_size": 500, "width": -4, "opacity": 7, "arrive_ms": 90000, "font": "../../x.ttf"}})).unwrap();
        assert_eq!((b.bubble.radius, b.bubble.size, b.bubble.shadow_size, b.bubble.width, b.bubble.arrive_ms, b.bubble.font.as_str(), b.name.as_str()), (40., 14., 28., 320., 320, "xttf", "ab"));
        // Clair et lisible : permis.
        assert!(l.with(&json!({"bubble": {"fill": ["#FFF7E6", "#FBEFD5"], "text": "#2B2320", "strong": "#120D0A", "accent": "#A63A12"}})).is_ok());
    }
}
