//! Du point vérifié à la page : le format de `modele.html`. L'IA n'écrit jamais de HTML, et rien d'elle n'y passe sans être échappé.
use super::{Level, Point};
use super::story::{Source, Story};
use buadive_core::persona::{english, say};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MODEL: &str = include_str!("modele.html");

fn day(iso: &str) -> String {
    let Ok(d) = chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d") else { return iso.into() };
    use chrono::Datelike;
    const FR: [&str; 12] = ["janv.", "févr.", "mars", "avril", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let m = if english() { EN } else { FR }[d.month0() as usize];
    if d.year() == chrono::Local::now().year() { format!("{} {m}", d.day()) } else { format!("{} {m} {}", d.day(), d.year()) }
}
fn refs(list: &[Source]) -> Value { json!(list.iter().map(|s| json!({ "nom": s.nom, "url": s.url, "date": day(&s.date), "officielle": s.officielle })).collect::<Vec<_>>()) }
/// Le menu a besoin de noms courts et tous différents : les liens de l'essentiel s'en servent.
fn themes(stories: &[&Story]) -> Vec<String> {
    let mut used = BTreeSet::new();
    stories.iter().map(|s| {
        let base = if s.theme.is_empty() { s.titre.split_whitespace().take(2).collect::<Vec<_>>().join(" ") } else { s.theme.clone() };
        let mut name = base.clone();
        let mut n = 2;
        while !used.insert(name.to_lowercase()) { name = format!("{base} {n}"); n += 1; }
        name
    }).collect()
}

/// Les histoires racontées, dans l'ordre. Tant que les vérifications ne sont pas finies, seulement celles d'un point déjà vérifié :
/// un point neuf ne montre que son premier écran, marqué en cours.
pub fn told(p: &Point) -> Vec<&Story> {
    p.stories.iter().take(p.principales).filter(|s| s.dossier.is_some() && (p.fini || s.verifiee)).collect()
}

fn dossier(p: &Point, s: &Story) -> Vec<Value> {
    let d = s.dossier.as_ref().expect("dossier présent");
    let part = |t: &str, text: &str, boxed: bool| (!text.trim().is_empty()).then(|| json!({ "titre": t, "texte": text, "encadre": boxed }));
    let mut parts: Vec<Value> = [
        part(say("Ce qui s'est passé", "What happened"), &d.quoi, false), part(say("Avant", "Before that"), &d.avant, false), part(say("Où on en est", "Where it stands"), &d.maintenant, false),
        part(say("Et ailleurs ?", "Who else does it"), &d.ailleurs, false), part(say("Pourquoi ça compte", "Why it matters"), &d.importance, false),
        part(say("Ce qu'on ne sait pas", "What is not known"), &d.inconnu, true), part(say("Et après ?", "What comes next"), &d.suite, false),
    ].into_iter().flatten().collect();
    if p.niveau == Level::Rapide { parts.truncate(3); }
    if let Some(first) = parts.first_mut() { first["sources"] = refs(&s.sources); }
    let mut blocs = Vec::new();
    if !d.chiffres.is_empty() { blocs.push(json!({ "type": "chiffres", "titre": say("En chiffres", "In figures"), "items": d.chiffres.iter().map(|f| json!({ "nombre": f.nombre, "unite": f.unite, "texte": f.texte })).collect::<Vec<_>>() })); }
    if !d.citations.is_empty() { blocs.push(json!({ "type": "avis", "titre": say("Ils l'ont dit", "In their words"), "items": d.citations.iter().map(|q| json!({ "nom": q.nom, "role": q.role, "citation": q.texte, "original": q.original, "langue": q.langue })).collect::<Vec<_>>() })); }
    let lire: Vec<Value> = s.sources.iter().filter(|x| x.ouverte).map(|x| json!({ "media": x.nom, "date": day(&x.date), "titre": if x.titre.is_empty() { &s.titre } else { &x.titre }, "url": x.url, "langue": x.langue, "resume": x.resume, "acces": if x.libre { say("lecture libre", "free to read") } else { "" } })).take(5).collect();
    let mut out = vec![json!({ "type": "dossier", "illustration": if s.dessin.is_empty() { "page" } else { &s.dessin }, "chapo": s.pourquoi, "parties": parts, "titreReperes": say("Les dates clés", "Key dates"),
        "reperes": d.dates.iter().map(|x| json!({ "date": day(&x.date), "texte": if x.texte.is_empty() { x.titre.clone() } else { format!("{} : {}", x.titre, x.texte) } })).collect::<Vec<_>>(), "blocs": blocs, "lire": lire })];
    if s.neuf { out[0]["chapo"] = format!("**{}** {}", say("Nouveau.", "New."), s.pourquoi).into(); }
    out
}

pub fn data(p: &Point) -> Value {
    let told = told(p);
    let names = themes(&told);
    let theme_of = |id: usize| told.iter().position(|s| s.id == id).map(|i| names[i].clone()).unwrap_or_default();
    let subject = if p.sujet.trim().is_empty() { say("l'actualité", "the news").to_string() } else { p.sujet.clone() };
    let mut sections: Vec<Value> = told.iter().zip(&names).map(|(s, n)| json!({ "theme": n, "point": s.titre, "blocs": dossier(p, s) })).collect();
    // Le reste, avec ses articles ouverts : une ou deux phrases chacun.
    let brief: Vec<Value> = p.stories.iter().enumerate().filter(|(i, s)| s.dossier.is_none() && (*i >= p.principales || p.ratees.contains(&s.id)) && s.sources.iter().any(|x| x.ouverte))
        .map(|(_, s)| json!({ "date": day(&s.date), "titre": s.titre, "texte": s.pourquoi, "sources": refs(&s.sources) })).collect();
    if p.fini && !brief.is_empty() { sections.push(json!({ "theme": say("En bref", "In brief"), "point": say("Ce qui s'est passé aussi", "Also happening"), "blocs": [{ "type": "en-bref", "items": brief }] })); }
    if p.fini && !p.contradictions.is_empty() { sections.push(json!({ "theme": say("À vérifier", "To check"), "point": say("Ce qui ne colle pas entre les sources", "Where sources disagree"), "blocs": [{ "type": "liste", "items": p.contradictions.iter().map(|c| json!({ "titre": say("Contradiction", "Contradiction"), "texte": c })).collect::<Vec<_>>() }] })); }
    let mut words: Vec<(String, String)> = Vec::new();
    for (t, d) in told.iter().flat_map(|s| s.dossier.iter()).flat_map(|d| d.mots.iter()) { if !words.iter().any(|w| w.0.eq_ignore_ascii_case(t)) { words.push((t.clone(), d.clone())); } }
    words.truncate(10);
    let when = [day(&p.jour), p.maj.clone().map(|m| format!("{} {m}", say("mis à jour à", "updated at"))).unwrap_or_default()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
    let mut notes = Vec::new();
    if p.fini { notes.push(tally(p)); notes.push(say("Page écrite par une IA, chaque lien a été ouvert. L'entreprise qui fabrique cette IA est traitée comme les autres.", "Written by an AI, every link was opened. The company behind that AI is treated like any other.").into()); }
    json!({
        "nom": format!("{} {}", say("Le point :", "Briefing:"), subject.chars().take(40).collect::<String>()), "titre": if p.titre.is_empty() { subject.clone() } else { p.titre.clone() }, "sousTitre": p.sous_titre,
        "date": when,
        "illustration": if buadive_core::french::fold(&subject).contains("robot") { "robots" } else { "generique" },
        "essentiel": p.essentiel.iter().map(|e| json!({ "mot": e.mot, "titre": e.titre, "texte": e.texte, "vers": theme_of(e.id) })).collect::<Vec<_>>(),
        "sections": sections, "glossaire": if p.fini { json!(words.iter().map(|(t, d)| json!({ "terme": t, "definition": d })).collect::<Vec<_>>()) } else { json!([]) }, "notes": notes,
    })
}

/// Les comptes, faits ici et jamais par l'IA.
pub fn tally(p: &Point) -> String {
    let told = p.stories.iter().filter(|s| s.dossier.is_some());
    let (n, alone) = (told.clone().count(), told.clone().filter(|s| s.owners() == 1 && !s.sources.iter().any(|x| x.officielle)).count());
    let read: BTreeSet<&str> = p.stories.iter().flat_map(|s| &s.sources).filter(|x| x.ouverte).map(|x| x.url.as_str()).collect();
    let mut t = format!("{n} {}, {} {}.", say(if n > 1 { "histoires racontées" } else { "histoire racontée" }, "stories told"), read.len(), say("articles ouverts", "articles opened"));
    if alone > 0 { t += &format!(" {alone} {}", say("ne repose que sur un seul média : à confirmer.", "rest on a single outlet: to be confirmed.")); }
    if p.ecartes > 0 { t += &format!(" {} {}", p.ecartes, say("sujet(s) écarté(s), faute d'article lisible.", "topic(s) left out, no readable article.")); }
    t
}

fn page(p: &Point) -> String {
    // `<` écrit en code : aucun texte ne peut fermer la balise.
    let json = data(p).to_string().replace('<', "\\u003c");
    let title: String = data(p)["nom"].as_str().unwrap_or("").chars().filter(|c| !matches!(c, '<' | '>' | '&' | '"')).collect();
    let mut html = String::with_capacity(MODEL.len() + json.len());
    for line in MODEL.lines() {
        // La page ne va rien chercher sur Internet : la police de l'ordinateur suffit.
        if line.contains("fonts.googleapis.com") { continue; }
        html.push_str(line);
        html.push('\n');
    }
    let mut html = html.replacen("<title>Le Point</title>", &format!("<title>{title}</title>"), 1);
    if english() {
        for (fr, en) in [("<html lang=\"fr\"", "<html lang=\"en\""), ("L’essentiel en 30\\u00a0secondes", "The essentials in 30\\u00a0seconds"), ("À lire pour aller plus loin", "Read more"), ("une seule source", "single source"), ("'Mots utiles','Les mots à connaître'", "'Glossary','Words to know'"), ("min de lecture", "min read"), (r#"vrai:['Vrai'"#, r#"vrai:['True'"#), (r#"['À nuancer'"#, r#"['Needs nuance'"#), (r#"['Exagéré'"#, r#"['Exaggerated'"#), (r#"['Faux'"#, r#"['False'"#), (r#"['Pas prouvé'"#, r#"['Not proven'"#), (r#"'Aucune donnée à afficher'"#, r#"'Nothing to show'"#), (r#"'Le contenu de cette page n\'a pas été rempli, ou son format est incorrect.'"#, r#"'This page has no content, or its format is wrong.'"#), (r#"'Les dates clés'"#, r#"'Key dates'"#), (r#"'Bloc ignoré'"#, r#"'Block skipped'"#), (r#"'Bloc inconnu'"#, r#"'Unknown block'"#), (r#"'Données illisibles'"#, r#"'Unreadable data'"#), (r#"`Échelle de ${num(mi)} à ${num(ma)}, pas de 0 : les écarts sont grossis.`"#, r#"`Scale from ${num(mi)} to ${num(ma)}, no 0: gaps look bigger.`"#), ("`Lire (${", "`Read (${")] { html = html.replace(fr, en); }
    }
    html.replacen("/*DONNEES*/", &json, 1)
}

/// La page gardée dans Documents : complète, sans aucun accès au réseau.
pub fn saved(p: &Point) -> String {
    page(p).replacen("<meta charset=\"utf-8\">", "<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">", 1)
}
/// La page de la fenêtre : la même, plus la barre d'avancement.
pub fn live(p: &Point, version: u64, nonce: &str) -> String {
    let bar = BAR.replace("__V__", &version.to_string()).replace("__STOP__", say("Arrêter", "Stop")).replace("__CLOSE__", say("Fermer", "Close")).replace("__MOVE__", say("Déplacer", "Move"));
    page(p).replacen("</body>", &format!("{bar}</body>"), 1).replace("<script>", &format!("<script nonce=\"{nonce}\">"))
}

const BAR: &str = r#"<style>
#haut{position:fixed;top:10px;right:14px;z-index:60;display:flex;gap:8px}#haut button,#bas button{border:0;border-radius:10px;background:#14151a;color:#fff;font:600 15px/1 Figtree,"Segoe UI",sans-serif;padding:11px 14px;cursor:pointer}#haut .dep{cursor:move}
#bas{position:fixed;left:50%;bottom:18px;transform:translateX(-50%);z-index:60;display:flex;gap:14px;align-items:center;background:#fff;border-radius:14px;box-shadow:0 0 0 1.5px #e3e5ec,0 8px 30px #14151a2e;padding:10px 12px 10px 18px;max-width:min(92vw,760px);font:600 16px/1.35 Figtree,"Segoe UI",sans-serif}
#bas[hidden]{display:none}#bas i{flex:none;width:110px;height:8px;border-radius:4px;background:#e3e5ec;overflow:hidden}#bas i b{display:block;height:100%;background:#1f3dff;width:0;transition:width .6s}
</style><div id="haut"><button class="dep" type="button" title="__MOVE__">⠿</button><button id="fer" type="button">__CLOSE__</button></div><div id="bas" role="status" hidden><i><b></b></i><span></span><button id="arr" type="button">__STOP__</button></div>
<script>{
const V=__V__,B=document.getElementById('bas'),dire=q=>fetch('do',{method:'POST',body:JSON.stringify({do:q})}).catch(()=>{});
document.getElementById('fer').onclick=()=>dire('fermer');document.getElementById('arr').onclick=()=>dire('arreter');
document.querySelector('#haut .dep').onpointerdown=()=>window.chrome?.webview?.postMessage('drag');
const lu=()=>{const s=[...document.querySelectorAll('#corps section')].find(x=>x.getBoundingClientRect().bottom>140);return scrollY>innerHeight*.6&&s?{id:s.id,d:s.getBoundingClientRect().top}:{y:scrollY}};
try{const a=JSON.parse(sessionStorage.getItem('lu')||'null');sessionStorage.removeItem('lu');if(a){document.documentElement.style.scrollBehavior='auto';const e=a.id&&document.getElementById(a.id);scrollTo(0,e?scrollY+e.getBoundingClientRect().top-a.d:a.y||0);document.documentElement.style.scrollBehavior=''}}catch{}
const tour=async()=>{let w=1200;try{const e=await(await fetch('etat')).json();if(e.v!==V){sessionStorage.setItem('lu',JSON.stringify(lu()));location.reload();return}
B.hidden=e.fini;B.querySelector('span').textContent=e.texte;B.querySelector('b').style.width=Math.round(e.part*100)+'%';if(e.fini)w=3000}catch{w=4000}setTimeout(tour,w)};tour()}</script>"#;
