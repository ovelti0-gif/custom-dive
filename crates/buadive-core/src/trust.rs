//! Ce que l'assistant a le droit de faire seul. Trois niveaux, des autorisations par appli qu'il retient, et des choses
//! qu'il demande toujours. Seuls les mots de l'utilisateur changent quoi que ce soit ici : jamais une page, un message ou une IA.
#[cfg(test)]
mod tests;

use crate::french::fold;
use crate::persona::say;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Demande avant chaque envoi.
    Ask,
    /// Agit seul ; la première fois qu'il envoie dans une appli, il demande et retient.
    #[default]
    Smart,
    /// Va au bout de la mission et raconte après.
    Full,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Un message, une publication, un formulaire.
    Send,
    /// Supprimer, lancer un programme inconnu, lire le presse-papiers...
    Risky,
    /// Payer, effacer pour de bon, mot de passe, contrat : toujours un oui.
    Final,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict { Go, Ask, /// « Juste cette fois, toujours pour cette appli, ou non ? »
    AskApp }

fn line(s: &str) -> String { format!(" {} ", fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")) }
/// Demandé à tous les niveaux.
const FINAL: &[&str] = &[" acheter ", " achat ", " payer ", " paiement ", " commander ", " passer la commande ", " passer commande ", " virement ", " virer ", " faire un don ", " s abonner et payer ", " regler ma commande ", " confirmer l achat ", " louer pour ", " buy ", " pay ", " purchase ", " place order ", " place your order ", " checkout ", " donate ", " transfer money ", " send money ", " subscribe and pay ", " start trial ", " essai gratuit ",
    " supprimer definitivement ", " effacer definitivement ", " vider la corbeille ", " supprimer le compte ", " supprimer mon compte ", " formater ", " reinitialiser le pc ", " delete permanently ", " permanently delete ", " delete forever ", " empty recycle bin ", " empty trash ", " delete account ", " delete my account ", " shift delete ", " format disk ", " factory reset ",
    " mot de passe ", " password ", " code pin ", " passkey ", " cle d acces ",
    " j accepte ", " accepter les conditions ", " accepter et continuer ", " accepter le contrat ", " lu et approuve ", " signer ", " signature ", " i agree ", " i accept ", " accept terms ", " accept and continue ", " agree and continue ", " agree continue ", " accept the terms ", " sign document ", " sign now ", " sign contract ", " e sign "];
pub fn is_final(label: &str) -> bool { let l = line(label); FINAL.iter().any(|w| l.contains(w)) }
const SENDS: &[&str] = &[" envoyer ", " envoie ", " repondre ", " reponse ", " publier ", " poster ", " post ", " commenter ", " commentaire ", " partager ", " transferer ", " soumettre ", " message ", " send ", " reply ", " publish ", " comment ", " share ", " submit ", " tweet ", " forward ", " ctrl enter ", " cmd enter "];
pub fn act(label: &str, sends: bool) -> Act {
    let l = line(label);
    if is_final(label) { Act::Final } else if sends || SENDS.iter().any(|w| l.contains(w)) { Act::Send } else { Act::Risky }
}

/// Une autorisation retenue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant { pub app: String, pub since: i64 }
static GRANTS: Mutex<Option<Vec<Grant>>> = Mutex::new(None);
/// Le niveau donné pour la mission en cours seulement.
static MISSION: Mutex<Option<Level>> = Mutex::new(None);

#[cfg(not(test))]
fn file() -> PathBuf { crate::AppConfig::config_path().with_file_name("autorisations.json") }
#[cfg(test)]
fn file() -> PathBuf { std::env::temp_dir().join(format!("autorisations-{}.json", std::process::id())) }
fn key(app: &str) -> String { line(app).trim().to_string() }
pub fn grants() -> Vec<Grant> { GRANTS.lock().get_or_insert_with(|| std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()).clone() }
fn store(all: Vec<Grant>) {
    if let Err(e) = serde_json::to_string_pretty(&all).map_err(std::io::Error::other).and_then(|t| crate::daily::routines::write(&file(), &t)) { tracing::warn!("Permissions not saved: {e}"); }
    *GRANTS.lock() = Some(all);
}
pub fn grant(app: &str) {
    let mut all = grants();
    if key(app).is_empty() || all.iter().any(|g| key(&g.app) == key(app)) { return; }
    all.push(Grant { app: app.trim().into(), since: chrono::Local::now().timestamp() });
    store(all);
}
pub fn revoke(app: &str) -> bool { let mut all = grants(); let n = all.len(); all.retain(|g| key(&g.app) != key(app)); let gone = all.len() < n; if gone { store(all); } gone }
pub fn revoke_all() -> usize { let n = grants().len(); store(vec![]); n }
pub fn granted(app: &str) -> bool { !key(app).is_empty() && grants().iter().any(|g| key(&g.app) == key(app)) }

pub fn for_mission(level: Option<Level>) { *MISSION.lock() = level; }
pub fn level(setting: Level) -> Level { MISSION.lock().unwrap_or(setting) }
pub fn decide(level: Level, act: Act, app: &str) -> Verdict {
    match (level, act) {
        (_, Act::Final) => Verdict::Ask,
        (Level::Full, _) => Verdict::Go,
        (Level::Ask, _) | (Level::Smart, Act::Risky) => Verdict::Ask,
        // Sans savoir où l'on écrit, rien à retenir.
        (Level::Smart, Act::Send) => if granted(app) { Verdict::Go } else if key(app).is_empty() { Verdict::Ask } else { Verdict::AskApp },
    }
}
pub fn name(l: Level) -> &'static str { match l { Level::Ask => say("demander avant chaque envoi", "ask before every send"), Level::Smart => say("intelligent", "smart"), Level::Full => say("autonomie totale", "full autonomy") } }

/// Ce que l'utilisateur dit du niveau. `alone` : la phrase ne dit rien d'autre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said { Level { level: Level, always: bool }, Revoke(String), RevokeAll, Show }
const FULL: &[&str] = &["fais le tout seul", "fais tout tout seul", "fais le tout tout seul", "fais tout toi meme", "debrouille toi", "debrouille toi tout seul", "gere tout tout seul", "gere tout seul", "gere ca tout seul", "sans me demander", "sans rien me demander", "me demande rien", "ne me demande rien", "arrete de me demander", "autonomie totale", "mode autonome", "sois autonome", "tu es autonome", "t es autonome", "tu as carte blanche", "t as carte blanche", "carte blanche", "tu as toutes les autorisations", "t as toutes les autorisations", "va jusqu au bout tout seul", "do it all yourself", "do it on your own", "handle it yourself", "without asking me", "don t ask me", "stop asking me", "full autonomy", "be autonomous", "you have full permission", "go fully autonomous"];
const ASK: &[&str] = &["demande moi avant", "demande moi avant d envoyer", "demande moi a chaque fois", "demande moi avant chaque envoi", "demande moi toujours avant", "montre moi avant d envoyer", "n envoie rien sans me demander", "envoie rien sans me demander", "previens moi avant chaque envoi", "previens moi a chaque fois", "ask me first", "ask me before", "ask me before sending", "ask me every time", "ask before every send", "don t send anything without asking me", "check with me first"];
const SMART: &[&str] = &["mode intelligent", "autonomie normale", "reviens au mode normal pour les autorisations", "autorisations normales", "smart mode", "normal permissions"];
const ALWAYS: &[&str] = &[" toujours ", " a partir de maintenant ", " desormais ", " tout le temps ", " par defaut ", " always ", " from now on ", " by default "];
fn found(l: &str) -> Option<Level> {
    // « Demande-moi avant » l'emporte : le plus prudent des deux.
    for (list, level) in [(ASK, Level::Ask), (FULL, Level::Full), (SMART, Level::Smart)] { if list.iter().any(|p| l.contains(&format!(" {p} "))) { return Some(level); } }
    None
}
/// Dans la phrase d'une mission : « range mes photos, fais-le tout seul ».
pub fn in_request(text: &str) -> Option<Level> {
    let l = line(text);
    // « Écris à Paul : débrouille-toi » : le texte à écrire n'est pas une autorisation.
    if text.contains(['"', '«', '“']) || [" ecris ", " ecrire ", " dis lui ", " dis leur ", " reponds ", " envoie ", " send ", " dicte ", " tape ", " write ", " tell him ", " tell her ", " type "].iter().any(|w| l.contains(w)) && text.contains(':') { return None; }
    found(&l)
}
pub fn hear(text: &str) -> Option<Said> {
    let l = line(text);
    let words = l.split_whitespace().count();
    if words > 14 { return None; }
    if ["quelles sont tes autorisations", "c est quoi tes autorisations", "montre tes autorisations", "montre moi tes autorisations", "tu as le droit de faire quoi", "t as le droit de faire quoi", "what are you allowed to do", "show permissions", "show your permissions"].iter().any(|p| l.contains(&format!(" {p} "))) { return Some(Said::Show); }
    if ["enleve toutes les autorisations", "retire toutes les autorisations", "efface toutes les autorisations", "oublie toutes les autorisations", "remove all permissions", "forget all permissions"].iter().any(|p| l.contains(&format!(" {p} "))) { return Some(Said::RevokeAll); }
    for p in ["enleve l autorisation pour ", "retire l autorisation pour ", "enleve l autorisation de ", "retire l autorisation de ", "enleve l autorisation sur ", "n envoie plus tout seul sur ", "n envoie plus tout seul dans ", "envoie plus tout seul sur ", "envoie plus tout seul dans ", "n ecris plus tout seul sur ", "ecris plus tout seul sur ", "tu n as plus le droit d envoyer sur ", "t as plus le droit d envoyer sur ", "tu n as plus le droit d ecrire sur ", "t as plus le droit d ecrire sur ", "remove permission for ", "remove the permission for ", "stop sending on your own on "] {
        if let Some((_, app)) = l.split_once(&format!(" {p}")) { return Some(Said::Revoke(app.trim().to_string())); }
    }
    // Une phrase qui ne parle que du niveau : elle a peu de mots en plus de l'expression.
    let level = found(&l)?;
    let longest = [FULL, ASK, SMART].concat().iter().filter(|p| l.contains(&format!(" {p} "))).map(|p| p.split(' ').count()).max()?;
    let polite = [" sky ", " ok ", " stp ", " s il te plait ", " maintenant ", " pour tout ", " a partir de maintenant ", " toujours ", " desormais ", " tout le temps ", " par defaut ", " please ", " from now on ", " always ", " passe en ", " mets toi en ", " bon ", " vas y ", " et ", " cette fois ", " pour cette mission "];
    let extra: usize = polite.iter().filter(|p| l.contains(*p)).map(|p| p.split_whitespace().count()).sum();
    (words <= longest + extra + 1).then(|| Said::Level { level, always: ALWAYS.iter().any(|a| l.contains(a)) })
}
