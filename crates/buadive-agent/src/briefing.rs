//! « Fais-moi le point » : pour quelqu'un qui ne sait rien de l'actualité. Un balayage large choisit les histoires par
//! importance, chacune est creusée à part, chaque lien montré a été ouvert, et la page se remplit pendant la recherche.
mod build;
mod store;
mod story;
mod view;
mod work;

use crate::jobs::{self, Kind, State, Ticket};
use anyhow::{Result, anyhow, bail, ensure};
use buadive_core::daily::work::Which;
use buadive_core::persona::say;
use buadive_providers::reader::Page;
use buadive_providers::research::Desk;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;
use story::Story;
use view::Live;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level { #[default] Complet, Rapide }
impl Level {
    /// « En deux mots », « vite fait » : seulement si c'est demandé.
    pub fn asked(text: &str) -> Self {
        let t = buadive_core::french::fold(text).replace('\'', " ");
        if ["en deux mots", "en 2 mots", "vite fait", "rapidement", "en bref", "point rapide", "bilan rapide", "in short", "quick", "briefly"].iter().any(|w| t.contains(w)) { Self::Rapide } else { Self::Complet }
    }
    fn stories(self) -> usize { match self { Self::Complet => 8, Self::Rapide => 4 } }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Essential { pub id: usize, pub mot: String, pub titre: String, pub texte: String }

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    pub jour: String, pub sujet: String, pub niveau: Level, pub titre: String, pub sous_titre: String, pub essentiel: Vec<Essential>,
    pub stories: Vec<Story>, /// Les premières ont un dossier, les autres une ligne.
    pub principales: usize, pub ratees: Vec<usize>, pub contradictions: Vec<String>, pub ecartes: usize, pub maj: Option<String>, pub fini: bool,
}

type Later<T> = Pin<Box<dyn Future<Output = Result<T>> + Send>>;
/// Ce dont les recherches ont besoin. Remplacé par des faux dans les essais.
#[derive(Clone)]
pub struct Tools {
    pub desk: Desk,
    pub read: Arc<dyn Fn(String) -> Later<Page> + Send + Sync>,
    /// Pour une IA sans recherche : les liens d'une page de résultats, ouverte dans le navigateur.
    pub find: Arc<dyn Fn(String) -> Later<Vec<(String, String)>> + Send + Sync>,
}
impl Tools {
    pub fn new(cfg: &buadive_core::AppConfig, exec: crate::executor::ToolExecutor) -> Self {
        Self { desk: Desk::of(cfg), read: Arc::new(|u| Box::pin(async move { buadive_providers::reader::read(&u).await })), find: Arc::new(move |q| { let exec = exec.clone(); Box::pin(async move { results(&exec, &q).await }) }) }
    }
}

/// Ouvre une page de résultats dans le navigateur de l'utilisateur et lit les liens affichés.
async fn results(exec: &crate::executor::ToolExecutor, query: &str) -> Result<Vec<(String, String)>> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let q: String = query.split_whitespace().map(|w| w.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()).collect::<Vec<_>>().join("+");
    buadive_cursor::AppCatalog::open_url(&format!("https://www.google.com/search?q={q}"))?;
    for _ in 0..16 {
        tokio::time::sleep(std::time::Duration::from_millis(450)).await;
        let Ok(snap) = exec.uia.snapshot_foreground(500).await else { continue };
        if !buadive_uia::is_browser_process(&snap.window.process_name) { continue; }
        let links = links_in(&snap);
        if links.len() >= 4 { return Ok(links); }
    }
    bail!("{}", say("les résultats de recherche ne sont pas lisibles dans ton navigateur", "the search results can't be read in your browser"))
}
fn links_in(snap: &buadive_uia::UiSnapshot) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for n in snap.nodes.iter().filter(|n| n.role == "link" && n.name.trim().chars().count() >= 12) {
        let Some((url, site)) = n.value.as_deref().and_then(crate::board::clean::link) else { continue };
        let own = ["google.", "bing.", "duckduckgo.", "youtube.com", "gstatic."].iter().any(|g| site.contains(g));
        if !own && !out.iter().any(|o| o.1 == url) { out.push((n.name.trim().into(), url)); }
    }
    out
}

fn today() -> chrono::NaiveDate { chrono::Local::now().date_naive() }

/// Lance un point en fond et montre la fenêtre tout de suite. Rend la phrase à dire.
pub async fn start(subject: &str, cited: &str, level: Level, tools: Tools) -> Result<String> {
    let subject = crate::board::clean::text(subject, 120);
    let p = Point { jour: today().format("%Y-%m-%d").to_string(), sujet: subject.clone(), niveau: level, sous_titre: say("Je cherche les histoires importantes.", "Looking for the stories that matter.").into(), ..Default::default() };
    let live = Live::open(p).await?;
    view::show(&live);
    let ticket = job(&live, &subject);
    let (cited, l) = (cited.to_string(), live.clone());
    buadive_core::halt::spawn(async move { let r = gather(&l, &tools, &cited, false, &ticket).await; end(&l, ticket, r); });
    Ok(say("Je prépare le point. Tu peux continuer à me parler.", "I'm preparing the briefing. You can keep talking to me.").into())
}
fn job(live: &Arc<Live>, subject: &str) -> Ticket {
    let t = jobs::start(Kind::Point, &if subject.is_empty() { say("point sur l'actualité", "news briefing").to_string() } else { format!("{} {subject}", say("point :", "briefing:")) });
    *live.stop.lock() = Some(t.stop_flag());
    t
}
/// Ce qui est fait, ce qui manque, et la preuve.
fn end(live: &Arc<Live>, ticket: Ticket, r: Result<(usize, String)>) {
    let stopped = ticket.stopped();
    // Tout est contrôlé, ou arrêté : la page se montre en entier.
    live.edit(|p| { p.fini = true; for s in p.stories.iter_mut().filter(|s| s.dossier.is_some()) { s.verifiee = true; } });
    match r {
        Ok((0, why)) => { ticket.finish(State::Done, &why); jobs::tell(&why); }
        Ok((_, extra)) => {
            let p = live.point.lock().clone();
            let saved = store::save(&store::folder(), &p, &build::saved(&p));
            let where_ = match &saved { Ok(_) => String::new(), Err(e) => { tracing::warn!("Briefing not saved: {e:#}"); format!(" {}", say("Je n'ai pas réussi à l'enregistrer.", "I couldn't save it.")) } };
            let text = format!("{} {}{extra}{where_}", if stopped { say("Point arrêté, voici ce qui était prêt.", "Briefing stopped, here is what was ready.") } else { say("Le point est prêt.", "The briefing is ready.") }, build::tally(&p));
            ticket.finish(if stopped { State::Stopped } else { State::Done }, &text);
            if !live.closed.load(std::sync::atomic::Ordering::SeqCst) || saved.is_ok() { jobs::tell(&text); }
        }
        Err(e) => {
            let text = if stopped { say("Point arrêté.", "Briefing stopped.").to_string() } else { format!("{} {e:#}.", say("Le point n'a pas abouti :", "The briefing failed:")) };
            live.edit(|p| p.sous_titre = text.clone());
            ticket.finish(if stopped { State::Stopped } else { State::Failed }, &text);
            if !stopped { jobs::tell(&text); }
        }
    }
}

/// Balayer, trier, creuser, relire. Rend le nombre d'histoires ajoutées et une remarque.
async fn gather(live: &Arc<Live>, tools: &Tools, cited: &str, more: bool, ticket: &Ticket) -> Result<(usize, String)> {
    let say_now = |t: &str, part: f32| { ticket.doing(t, part); let left = ticket.left().map(|s| format!(", {} {}", say("encore environ", "about"), if s < 60 { format!("{} s", (s.max(5)).div_ceil(5) * 5) } else { format!("{} min", s.div_ceil(60)) })).unwrap_or_default(); live.say(&format!("{t}{left}"), part); };
    let (subject, level, known) = { let p = live.point.lock(); (p.sujet.clone(), p.niveau, if more { p.stories.iter().map(|s| (s.titre.clone(), s.date.clone())).collect() } else { vec![] }) };
    let gate = Arc::new(tokio::sync::Semaphore::new(tools.desk.abilities().parallel));
    say_now(say("Je balaie l'actualité", "Scanning the news"), 0.03);

    // 1. Deux regards larges. Un seul suffit pour un point rapide.
    let mut sweeps = tokio::task::JoinSet::new();
    for angle in 0..if level == Level::Rapide { 1 } else { 2 } {
        let (tools, subject, cited, known, gate, stop) = (tools.clone(), subject.clone(), cited.to_string(), known.clone(), gate.clone(), ticket.stop_flag());
        sweeps.spawn(async move { let _turn = gate.acquire_owned().await; if stop.load(std::sync::atomic::Ordering::Relaxed) { return Ok(vec![]); } work::sweep(&tools, &subject, angle, &cited, &known, &|_| {}).await });
    }
    let (mut found, mut trouble) = (Vec::new(), None);
    while let Some(r) = until(ticket, sweeps.join_next()).await? { match r.map_err(|e| anyhow!("{e}"))? { Ok(s) => found.extend(s), Err(e) => trouble = Some(e) } say_now(say("Je trie les sujets par importance", "Ranking the topics"), 0.18); }
    let mut fresh = story::rank(found, today());
    if more { let old = live.point.lock().stories.clone(); fresh.retain(|s| !old.iter().any(|o| o.titre == s.titre && o.date >= s.date)); }
    if fresh.is_empty() {
        if let Some(e) = trouble { return Err(e); }
        if more { return Ok((0, say("Rien de neuf depuis la dernière fois.", "Nothing new since last time.").into())); }
        bail!("{}", say("je n'ai trouvé aucune histoire vérifiable", "no story could be verified"));
    }
    fresh.truncate(16);

    // 2. Le premier écran : titre et essentiel, sans attendre les dossiers.
    let most = if more { 4 } else { level.stories() };
    let base = live.point.lock().stories.iter().map(|s| s.id).max().unwrap_or(0);
    for (i, s) in fresh.iter_mut().enumerate() { s.id = base + i + 1; s.neuf = more; }
    let todo: Vec<Story> = fresh.iter().take(most).cloned().collect();
    live.edit(|p| {
        let lead: Vec<Essential> = todo.iter().map(|s| Essential { id: s.id, mot: if s.mot.is_empty() { s.theme.clone() } else { s.mot.clone() }, titre: s.titre.clone(), texte: first_sentence(&s.pourquoi) }).collect();
        p.fini = false;
        if more { p.maj = Some(chrono::Local::now().format("%H:%M").to_string()); let mut rest = std::mem::take(&mut p.stories); let kept = p.principales; let brief = rest.split_off(kept.min(rest.len())); let extra = fresh.split_off(todo.len()); p.stories = fresh; p.stories.append(&mut rest); p.stories.extend(extra); p.stories.extend(brief); p.principales = kept + todo.len(); let old = std::mem::take(&mut p.essentiel); p.essentiel = lead.into_iter().take(2).chain(old).take(5).collect(); }
        else { p.principales = todo.len(); p.stories = fresh; p.essentiel = lead; p.titre = todo[0].titre.clone(); p.sous_titre = say("Premier aperçu, en cours de vérification. Les histoires complètes s'affichent une fois contrôlées.", "First look, still being checked. Full stories appear once verified.").into(); }
    });

    // 3. Un dossier par histoire, plusieurs à la fois.
    let total = todo.len();
    let mut digs = tokio::task::JoinSet::new();
    for s in todo {
        let (tools, subject, gate, stop, l) = (tools.clone(), subject.clone(), gate.clone(), ticket.stop_flag(), live.clone());
        digs.spawn(async move {
            let _turn = gate.acquire_owned().await;
            if stop.load(std::sync::atomic::Ordering::Relaxed) || l.closed.load(std::sync::atomic::Ordering::SeqCst) { return (s, Err(anyhow!("{}", say("arrêté", "stopped")))); }
            while jobs::resting() { tokio::time::sleep(std::time::Duration::from_millis(300)).await; if stop.load(std::sync::atomic::Ordering::Relaxed) { break; } }
            let r = match work::dig(&tools, &subject, s.clone(), level, "", &|_| {}).await {
                // Contrôlée avant de pouvoir se montrer.
                Ok(d) if !stop.load(std::sync::atomic::Ordering::Relaxed) => Ok(work::check(&tools, d, &|_| {}).await),
                r => r,
            };
            (s, r)
        });
    }
    let (mut done, mut good) = (0, 0);
    while let Some(r) = until(ticket, digs.join_next()).await? {
        let Ok((old, r)) = r else { continue };
        done += 1;
        match r {
            Ok(s) if s.dossier.is_none() => { live.edit(|p| { p.ratees.push(s.id); if let Some(x) = p.stories.iter_mut().find(|x| x.id == s.id) { *x = s; } }); }
            Ok(s) => { good += 1; live.edit(|p| if let Some(x) = p.stories.iter_mut().find(|x| x.id == s.id) { *x = s; }); }
            Err(e) => { tracing::info!("Story left short: {e:#}"); trouble = Some(e); live.edit(|p| p.ratees.push(old.id)); }
        }
        say_now(&format!("{} {done}/{total}", say("Je lis les articles et je vérifie, histoire", "Reading and checking, story")), 0.2 + 0.65 * done as f32 / total as f32);
    }
    if good == 0 { return Err(trouble.unwrap_or_else(|| anyhow!("{}", say("aucun article n'a pu être vérifié", "no article could be verified")))); }

    // 4. Les brèves : leurs articles doivent s'ouvrir aussi.
    let shorts: Vec<Story> = live.point.lock().stories.iter().filter(|s| s.dossier.is_none()).cloned().collect();
    let checks = shorts.into_iter().map(|mut s| { let tools = tools.clone(); buadive_core::halt::spawn(async move { work::open_all(&tools, &mut s, &[], None).await; let ok = s.keep_opened(); s.name_the_only_source(); (s, ok) }) }).collect::<Vec<_>>();
    for c in checks { if let Ok((s, ok)) = c.await { let mut p = live.point.lock(); if ok { if let Some(x) = p.stories.iter_mut().find(|x| x.id == s.id) { *x = s; } } else { p.ecartes += 1; } } }

    // 5. Relecture d'ensemble. Ratée, le premier écran reste valable.
    say_now(say("Je relis l'ensemble", "Reviewing everything"), 0.9);
    let told: Vec<Story> = live.point.lock().stories.iter().filter(|s| s.dossier.is_some()).cloned().collect();
    if !ticket.stopped() { match work::review(&tools.desk, &subject, &told).await { Ok(v) => live.edit(|p| settle(p, &v)), Err(e) => tracing::warn!("Briefing review: {e:#}") } }
    Ok((good, String::new()))
}
/// La même attente, coupée par « arrête la recherche ».
async fn until<T>(ticket: &Ticket, wait: impl Future<Output = T>) -> Result<T> {
    tokio::pin!(wait);
    loop { tokio::select! { r = &mut wait => return Ok(r), _ = tokio::time::sleep(std::time::Duration::from_millis(150)) => ensure!(!ticket.stopped(), "{}", say("arrêté", "stopped")) } }
}
fn first_sentence(s: &str) -> String { let end = s.find(". ").map_or(s.len(), |i| i + 1); crate::board::clean::text(&s[..end], 110) }

/// Ce que la relecture a le droit de changer. Un chiffre absent des dossiers fait refuser la phrase.
fn settle(p: &mut Point, v: &Value) {
    let mut facts = crate::board::clean::Evidence::default();
    facts.add(&serde_json::to_value(&p.stories).unwrap_or_default());
    let proven = |t: &str| story::numbers(t).iter().all(|n| facts.has_number(n));
    let get = |v: &Value, k: &str, n| crate::board::clean::text(v[k].as_str().unwrap_or(""), n);
    let lead: Vec<Essential> = v["essentiel"].as_array().into_iter().flatten().filter_map(|e| {
        let e = Essential { id: e["id"].as_u64()? as usize, mot: get(e, "mot", 14), titre: get(e, "titre", 60), texte: get(e, "texte", 110) };
        (p.stories.iter().any(|s| s.id == e.id && s.dossier.is_some()) && !e.titre.is_empty() && proven(&format!("{} {} {}", e.mot, e.titre, e.texte))).then_some(e)
    }).take(8).collect();
    if lead.len() >= 3.min(p.stories.iter().filter(|s| s.dossier.is_some()).count()) { p.essentiel = lead; }
    let (title, sub) = (get(v, "titre", 90), get(v, "sousTitre", 150));
    if !title.is_empty() && proven(&title) { p.titre = title; }
    p.sous_titre = if proven(&sub) { sub } else { String::new() };
    p.contradictions = v["contradictions"].as_array().into_iter().flatten().map(|c| get(c, "texte", 220)).filter(|t| !t.is_empty() && proven(t)).take(3).collect();
    // Deux dossiers sur la même chose : le second rejoint le premier.
    for pair in v["doublons"].as_array().into_iter().flatten() {
        let (Some(a), Some(b)) = (pair[0].as_u64(), pair[1].as_u64()) else { continue };
        let at = |id: u64| p.stories.iter().position(|s| s.id == id as usize && s.dossier.is_some());
        let (Some(i), Some(j)) = (at(a.min(b)), at(a.max(b))) else { continue };
        if i == j || story::alike(&p.stories[i].titre, &p.stories[j].titre) < 0.25 { continue; }
        let gone = p.stories.remove(j);
        if j < p.principales { p.principales -= 1; }
        let i = if j < i { i - 1 } else { i };
        p.essentiel.retain(|e| e.id != gone.id);
        p.stories[i].absorb(gone);
    }
}

/// « Rouvre le point d'hier ».
pub async fn reopen(which: &Which) -> Result<String> {
    if matches!(which, Which::Last) && let Some(l) = view::current() { view::show(&l); return Ok(String::new()); }
    let p = store::find(&store::folder(), which, today()).ok_or_else(|| anyhow!("{}", say("je ne retrouve pas ce point", "I can't find that briefing")))?;
    let live = Live::open(Point { fini: true, ..p }).await?;
    view::show(&live);
    Ok(String::new())
}
fn here() -> Result<Arc<Live>> { let l = view::current().ok_or_else(|| anyhow!("{}", say("aucun point n'est ouvert", "no briefing is open")))?; ensure!(l.point.lock().fini, "{}", say("le point est encore en préparation", "the briefing is still being prepared")); Ok(l) }

/// « Mets-le à jour » : seulement ce qui a changé.
pub async fn refresh(tools: Tools) -> Result<String> {
    let live = here()?;
    let ticket = job(&live, &live.point.lock().sujet.clone());
    live.edit(|p| p.fini = false);
    buadive_core::halt::spawn(async move { let r = gather(&live, &tools, "", true, &ticket).await; end(&live, ticket, r); });
    Ok(say("Je cherche ce qui a changé.", "Looking for what changed.").into())
}
/// « Creuse la partie robots ».
pub async fn dig(words: &str, tools: Tools) -> Result<String> {
    let live = here()?;
    let (subject, hit, next) = { let p = live.point.lock(); let score = |s: &Story| { let all = format!("{} {} {}", s.theme, s.titre, s.pourquoi); (story::alike(words, &all) * 100.) as i32 + if buadive_core::french::fold(&all).contains(buadive_core::french::fold(words).trim_end_matches('s')) { 50 } else { 0 } };
        (p.sujet.clone(), p.stories.iter().filter(|s| score(s) >= 50).max_by_key(|s| score(s)).cloned(), p.stories.iter().map(|s| s.id).max().unwrap_or(0) + 1) };
    let fresh = hit.is_none();
    let s = hit.unwrap_or_else(|| Story { id: next, titre: words.into(), theme: words.chars().take(18).collect(), poids: 3, ..Default::default() });
    let name = s.titre.clone();
    let ticket = job(&live, words);
    let w = words.to_string();
    live.edit(|p| p.fini = false);
    buadive_core::halt::spawn(async move {
        ticket.doing(&format!("{} « {w} »", say("je creuse", "digging into")), 0.2);
        live.say(&format!("{} « {w} »", say("Je creuse", "Digging into")), 0.3);
        let both = async { match work::dig(&tools, &subject, s, Level::Complet, &w, &|_| {}).await { Ok(d) => { let d = work::check(&tools, d, &|_| {}).await; ensure!(d.dossier.is_some(), "{}", say("rien de vérifiable", "nothing could be checked")); Ok(d) } r => r } };
        let r = until(&ticket, both).await.and_then(|r| r).map(|s| { live.edit(|p| match p.stories.iter_mut().find(|x| x.id == s.id) { Some(x) => { let promote = x.dossier.is_none(); *x = s.clone(); if promote { p.stories.retain(|x| x.id != s.id); p.stories.insert(p.principales.min(p.stories.len()), s); p.principales += 1; } } None => { let at = p.principales.min(p.stories.len()); p.stories.insert(at, s); p.principales += 1; } }); (1, String::new()) });
        end(&live, ticket, r);
    });
    Ok(if fresh { format!("{} « {words} ».", say("Je cherche ça à part :", "Looking into it separately:")) } else { format!("{} « {name} ».", say("Je creuse :", "Digging into:")) })
}
pub fn close() -> bool { view::current().map(|l| l.close()).is_some() }

/// Le contenu, pour répondre à une question ou l'envoyer à une autre IA.
pub fn text() -> Option<String> {
    let l = view::current()?;
    let p = l.point.lock();
    let mut out = format!("{} ({})\n{}\n", p.titre, p.jour, p.sous_titre);
    for s in &p.stories {
        out += &format!("\n## {} [{}]\n{}\n", s.titre, s.date, s.pourquoi);
        if let Some(d) = &s.dossier { for (t, v) in [(say("Ce qui s'est passé", "What happened"), &d.quoi), ("Avant", &d.avant), ("Maintenant", &d.maintenant), ("Ailleurs", &d.ailleurs), ("Pourquoi", &d.importance), ("Inconnu", &d.inconnu), ("Suite", &d.suite)] { if !v.is_empty() { out += &format!("{t} : {v}\n"); } } }
        for x in s.sources.iter().filter(|x| x.ouverte) { out += &format!("- {} : {} {}\n", x.nom, x.titre, x.url); }
    }
    Some(out)
}
/// Une ligne ajoutée aux demandes tant qu'un point est ouvert.
pub fn note() -> Option<String> {
    let l = view::current()?;
    let p = l.point.lock();
    Some(format!("[BRIEFING OPEN on screen, subject \"{}\", {} stories: {}]. To answer a question about it: briefing {{\"action\":\"read\"}} first, then answer from it only and say when it is not covered.\n", p.sujet, p.stories.len(), p.stories.iter().take(p.principales).map(|s| s.titre.as_str()).collect::<Vec<_>>().join(" | ").chars().take(500).collect::<String>()))
}

#[cfg(all(test, unix))]
#[path = "briefing/tests.rs"]
mod tests;
