//! Les dossiers et les applis où l'utilisateur ne veut pas que l'assistant aille. Vérifié par le programme avant chaque
//! geste et chaque lecture : l'IA n'a pas son mot à dire. S'y ajoutent les interdits donnés pour une seule mission.
pub mod heard;
#[cfg(test)]
mod tests;

use crate::french::fold;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Zones {
    /// Un nom (« Travail ») ou un chemin entier.
    pub dossiers: Vec<String>,
    pub applis: Vec<String>,
}
static NOW: RwLock<Zones> = RwLock::new(Zones { dossiers: Vec::new(), applis: Vec::new() });
/// Rien d'interdit : aucun coût par geste.
static ANY: AtomicBool = AtomicBool::new(false);

/// Refusé parce que l'utilisateur l'a interdit.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("OFF LIMITS: the user forbids \"{0}\". Nothing was done there. Do not look for a way around it; do the rest, or tell the user in one sentence.")]
pub struct OffLimits(pub String);

fn file() -> PathBuf { crate::AppConfig::config_path().with_file_name("interdits.json") }
fn use_now(z: Zones) { ANY.store(!z.dossiers.is_empty() || !z.applis.is_empty(), Ordering::SeqCst); *NOW.write() = z; }
pub fn load() { use_now(std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()); }
/// Essais des autres modules : rien n'est écrit sur le disque.
#[doc(hidden)]
pub fn set_for_tests(dossiers: &[&str], applis: &[&str]) { use_now(Zones { dossiers: dossiers.iter().map(|s| s.to_string()).collect(), applis: applis.iter().map(|s| s.to_string()).collect() }); }
pub fn all() -> Zones { NOW.read().clone() }
/// Change et enregistre. L'interdit vaut tout de suite, même si le disque refuse.
pub fn change(f: impl FnOnce(&mut Zones)) -> std::io::Result<()> {
    let mut z = all();
    f(&mut z);
    for l in [&mut z.dossiers, &mut z.applis] { l.retain(|x| !x.trim().is_empty()); let mut seen = vec![]; l.retain(|x| { let k = fold(x); let new = !seen.contains(&k); seen.push(k); new }); }
    use_now(z.clone());
    crate::daily::routines::write(&file(), &serde_json::to_string_pretty(&z)?)
}
pub fn any() -> bool { ANY.load(Ordering::Relaxed) || !crate::mission::banned().is_empty() }

/// « Le dossier Travail », « mes Documents » : le nom seul.
fn bare(said: &str) -> String {
    let mut s = fold(said.trim()).replace('’', "'");
    loop {
        let cut = ["le dossier ", "les dossiers ", "mon dossier ", "mes dossiers ", "dossier ", "l'appli ", "l'application ", "appli ", "le ", "la ", "les ", "l'", "mon ", "ma ", "mes ", "the ", "my ", "folder ", "app "].iter().find_map(|p| s.strip_prefix(p)).map(|r| r.trim().to_string())
            .or_else(|| [" folder", " app"].iter().find_map(|p| s.strip_suffix(p)).map(|r| r.trim().to_string()));
        match cut { Some(r) if !r.is_empty() => s = r, _ => return s }
    }
}
/// Deux façons de dire le même interdit.
pub fn means(zone: &str, said: &str) -> bool { bare(zone) == bare(said) }
fn is_path(s: &str) -> bool { s.contains('/') || s.contains('\\') || s.chars().nth(1) == Some(':') }
/// Les noms que Windows donne aux dossiers connus, et ceux qu'on dit.
const KNOWN: &[&[&str]] = &[&["documents", "docs", "mes documents"], &["images", "pictures", "photos"], &["telechargements", "downloads"], &["bureau", "desktop"], &["musique", "music"], &["videos", "video"]];
fn same(a: &str, b: &str) -> bool { a == b || KNOWN.iter().any(|k| k.contains(&a) && k.contains(&b)) }

/// Les morceaux d'un chemin, sans « .. » ni raccourci : `Travail\..\Travail` et un lien vers Travail restent Travail.
fn parts(raw: &str) -> Vec<Vec<String>> {
    let clean = raw.trim().trim_matches('"').replace('\\', "/");
    let mut direct: Vec<String> = Vec::new();
    for p in clean.split('/').filter(|p| !p.is_empty() && *p != ".") { if p == ".." { direct.pop(); } else { direct.push(fold(p)); } }
    // Le vrai emplacement, si le chemin existe : liens et noms courts résolus.
    let real = std::fs::canonicalize(Path::new(raw.trim().trim_matches('"'))).ok().map(|p| p.components().filter_map(|c| match c { Component::Normal(n) => Some(fold(&n.to_string_lossy())), _ => None }).collect());
    let mut out = vec![direct];
    out.extend(real);
    out
}
fn covers(zone: &str, path: &[String]) -> bool {
    if is_path(zone) {
        return parts(zone).iter().any(|z| { let z: Vec<&String> = z.iter().filter(|p| !p.ends_with(':')).collect(); let path: Vec<&String> = path.iter().filter(|p| !p.ends_with(':')).collect(); !z.is_empty() && path.len() >= z.len() && path[..z.len()] == z[..] });
    }
    // « Le dossier Travail » s'appelle Travail ; un dossier peut aussi vraiment s'appeler « Dossier Travail ».
    let (whole, name) = (fold(zone.trim()), bare(zone));
    path.iter().any(|p| same(p, &name) || *p == whole)
}
fn folders() -> Vec<String> { let mut v = NOW.read().dossiers.clone(); v.extend(crate::mission::banned()); v }
fn apps() -> Vec<String> { let mut v = NOW.read().applis.clone(); v.extend(crate::mission::banned()); v }

/// Ce chemin est-il dans un dossier interdit ? À appeler avec le chemin tel que demandé et tel que résolu.
pub fn path(raw: &str) -> Result<(), OffLimits> {
    if !any() || raw.trim().is_empty() { return Ok(()); }
    let ways = parts(raw);
    folders().into_iter().find(|z| ways.iter().any(|w| covers(z, w))).map_or(Ok(()), |z| Err(OffLimits(z)))
}
/// Une appli par son nom, une page par son adresse.
pub fn app(name: &str) -> Result<(), OffLimits> {
    if !any() || name.trim().is_empty() { return Ok(()); }
    let said = words(name);
    apps().into_iter().find(|z| { let z = words(&bare(z)); !z.is_empty() && has(&said, &z) }).map_or(Ok(()), |z| Err(OffLimits(z)))
}
fn words(s: &str) -> Vec<String> { fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && *w != "exe").map(str::to_string).collect() }
fn has(long: &[String], short: &[String]) -> bool {
    let glued = short.concat();
    long.windows(short.len()).any(|w| w == short) || long.iter().any(|w| *w == glued || glued.len() >= 6 && w.starts_with(&glued))
}
const FILES: &[&str] = &["explorer", "nautilus", "dolphin", "finder", "totalcmd"];
/// Une fenêtre : son programme, son titre. L'Explorateur montre le dossier ouvert dans son titre.
pub fn window(process: &str, title: &str) -> Result<(), OffLimits> {
    if !any() { return Ok(()); }
    app(process)?;
    let stem = fold(process.trim_end_matches(".exe"));
    // « @léa - Discord », « WhatsApp - Opera » : le nom de l'appli ou du site finit ou commence le titre.
    if !FILES.contains(&stem.as_str()) { return title.replace(" — ", " - ").replace(" | ", " - ").split(" - ").try_for_each(exact); }
    let shown = title.split(" - ").next().unwrap_or(title).trim();
    if is_path(shown) { path(shown) } else { folders().into_iter().find(|z| covers(z, &[fold(shown)]) || is_path(z) && parts(z)[0].last().is_some_and(|l| *l == fold(shown))).map_or(Ok(()), |z| Err(OffLimits(z))) }
}
/// Le morceau de titre est le nom interdit, à un compteur près : « (3) WhatsApp ».
fn exact(part: &str) -> Result<(), OffLimits> {
    let p: Vec<String> = words(part).into_iter().filter(|w| !w.chars().all(|c| c.is_ascii_digit())).collect();
    apps().into_iter().find(|z| { let z = words(&bare(z)); !z.is_empty() && p == z }).map_or(Ok(()), |z| Err(OffLimits(z)))
}
/// Un nom sur lequel on clique dans l'Explorateur, ou un texte tapé dans une fenêtre d'ouverture de fichier.
pub fn entry(name: &str) -> Result<(), OffLimits> { if is_path(name) { path(name) } else if !any() { Ok(()) } else { folders().into_iter().find(|z| covers(z, &[fold(name.trim())])).map_or(Ok(()), |z| Err(OffLimits(z))) } }
pub fn is_files(process: &str) -> bool { FILES.contains(&fold(process.trim_end_matches(".exe")).as_str()) }
