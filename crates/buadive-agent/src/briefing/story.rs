//! Un sujet du point : d'où il vient, ce qu'on en sait, et ce qui a été vérifié ici.
use crate::board::clean::{self, Evidence};
use buadive_core::french::fold;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source { pub nom: String, pub titre: String, pub url: String, pub date: String, pub officielle: bool, /// Page vraiment ouverte, par l'IA ou par notre lecteur.
    pub ouverte: bool, pub langue: String, /// Ce qu'on y trouve, en une phrase.
    pub resume: String, /// L'article entier a été lu ici, sans compte ni abonnement.
    pub libre: bool }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quote { pub nom: String, pub role: String, pub texte: String, pub original: String, pub langue: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Figure { pub nombre: String, pub unite: String, pub texte: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step { pub date: String, pub titre: String, pub texte: String }

/// Tout ce qu'il faut à quelqu'un qui découvre l'histoire.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dossier {
    pub quoi: String, pub avant: String, pub maintenant: String, pub ailleurs: String, pub importance: String, pub inconnu: String, pub suite: String,
    /// Une personne est nommée, ou les faits bougent encore : à revérifier avant de montrer.
    pub sensible: bool,
    pub citations: Vec<Quote>, pub chiffres: Vec<Figure>, pub dates: Vec<Step>, pub mots: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Story {
    pub id: usize, pub titre: String, pub pourquoi: String, pub theme: String, pub mot: String, pub date: String, pub poids: u8,
    /// Citée par l'utilisateur : vérifiée aussi, mais elle ne passe pas devant pour autant.
    pub citee: bool,
    /// Arrivée avec une mise à jour.
    pub neuf: bool,
    /// Un des dessins de la page.
    pub dessin: String,
    /// Relue : elle peut se montrer.
    pub verifiee: bool,
    pub sources: Vec<Source>, pub dossier: Option<Dossier>,
}
/// Les dessins que la page connaît.
const DRAWINGS: &[&str] = &["serveurs", "etat", "enclos", "puce", "cadenas", "podium", "robot", "bureaux", "page"];

fn words(s: &str) -> BTreeSet<String> {
    const SMALL: &[&str] = &["avec", "dans", "pour", "plus", "leur", "leurs", "entre", "apres", "avant", "cette", "contre", "vers", "sont", "with", "from", "that", "this", "after"];
    fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 4 && !SMALL.contains(w)).map(|w| w.trim_end_matches('s').to_string()).collect()
}
pub fn alike(a: &str, b: &str) -> f32 {
    let (a, b) = (words(a), words(b));
    let small = a.len().min(b.len());
    if small == 0 { return 0. }
    a.intersection(&b).count() as f32 / small as f32
}
/// Le site sans ses sous-domaines : deux pages du même groupe ne se confirment pas.
pub fn owner(url: &str) -> String {
    let site = clean::link(url).map(|l| l.1).unwrap_or_default();
    let p: Vec<&str> = site.split('.').collect();
    let n = p.len();
    if n <= 2 { return site; }
    let two = matches!(p[n - 2], "co" | "com" | "gouv" | "org" | "ac" | "gov") && p[n - 1].len() == 2;
    p[n - if two { 3 } else { 2 }..].join(".")
}

fn sources(v: &Value, proof: &Evidence, today: chrono::NaiveDate) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    for s in v.as_array().into_iter().flatten().take(8) {
        let Some((url, site)) = clean::link(s["url"].as_str().or(s.as_str()).unwrap_or("")) else { continue };
        // Une adresse jamais vue dans les résultats est inventée ; sans résultats lisibles, notre lecteur tranchera.
        if !(proof.has_link(&url) || proof.blind()) || out.iter().any(|o| o.url == url) { continue; }
        out.push(Source { nom: Some(clean::text(s["nom"].as_str().unwrap_or(""), 40)).filter(|n| !n.is_empty()).unwrap_or(site), titre: clean::text(s["titre"].as_str().unwrap_or(""), 140), url, date: clean::date(s["date"].as_str().unwrap_or(""), today), officielle: s["officielle"] == true, langue: clean::text(s["langue"].as_str().unwrap_or(""), 2).to_lowercase(), resume: clean::text(s["resume"].as_str().unwrap_or(""), 110), ..Default::default() });
    }
    out
}

impl Story {
    pub fn read(v: &Value, proof: &Evidence, today: chrono::NaiveDate) -> Option<Self> {
        let get = |k: &str, n| clean::text(v[k].as_str().unwrap_or(""), n);
        let s = Self { titre: get("titre", 140), pourquoi: get("pourquoi", 320), theme: get("theme", 18), mot: get("mot", 12), date: clean::date(v["date"].as_str().unwrap_or(""), today),
            poids: v["poids"].as_u64().unwrap_or(2).clamp(1, 5) as u8, citee: v["citee"] == true, sources: sources(&v["sources"], proof, today), ..Default::default() };
        (!s.titre.is_empty() && !s.sources.is_empty()).then_some(s)
    }
    pub fn same(&self, o: &Self) -> bool { alike(&self.titre, &o.titre) >= 0.6 || self.sources.iter().any(|a| o.sources.iter().any(|b| a.url == b.url)) && alike(&self.titre, &o.titre) >= 0.3 }
    pub fn owners(&self) -> usize { self.sources.iter().map(|s| owner(&s.url)).collect::<BTreeSet<_>>().len() }
    /// Importance d'abord, puis combien de médias différents en parlent, puis la fraîcheur.
    pub fn score(&self, today: chrono::NaiveDate) -> i64 {
        let fresh = chrono::NaiveDate::parse_from_str(&self.date, "%Y-%m-%d").map_or(0, |d| (10 - (today - d).num_days().clamp(0, 30) / 3).max(0));
        i64::from(self.poids) * 12 + self.owners().min(4) as i64 * 5 + fresh
    }
    pub fn absorb(&mut self, o: Self) {
        self.poids = self.poids.max(o.poids);
        self.citee |= o.citee;
        if self.pourquoi.len() < o.pourquoi.len() { self.pourquoi = o.pourquoi; }
        for s in o.sources {
            let Some(k) = self.sources.iter_mut().find(|k| k.url == s.url) else { self.sources.push(s); continue };
            k.officielle |= s.officielle;
            if k.langue.is_empty() { k.langue = s.langue; }
            if k.resume.is_empty() { k.resume = s.resume; }
        }
    }
    /// Il ne reste que les articles ouverts. `false` : plus rien ne prouve cette histoire.
    pub fn keep_opened(&mut self) -> bool { self.sources.retain(|s| s.ouverte); !self.sources.is_empty() }
}

impl Dossier {
    fn parts(&mut self) -> [&mut String; 7] { [&mut self.quoi, &mut self.avant, &mut self.maintenant, &mut self.ailleurs, &mut self.importance, &mut self.inconnu, &mut self.suite] }
}
/// « D'après tel journal : » devant une phrase, si elle ne le nomme pas déjà.
pub fn credit(sentence: &str, outlet: &str) -> String {
    if outlet.is_empty() || fold(sentence).contains(&fold(outlet)) { sentence.into() } else { format!("{} {outlet} : {sentence}", buadive_core::persona::say("D'après", "According to")) }
}
impl Story {
    pub fn draw(&mut self, name: &str) { let n = fold(name); if let Some(d) = DRAWINGS.iter().find(|d| **d == n) { self.dessin = (*d).into(); } }
    /// Applique la vérification : une phrase dépassée est remplacée ou retirée, un fait à source unique nomme sa source.
    /// Une correction dont un chiffre n'a été lu nulle part retire la phrase au lieu de la remplacer.
    pub fn correct(&mut self, v: &Value, proof: &Evidence) {
        let Some(d) = self.dossier.as_mut() else { return };
        for c in v["corrections"].as_array().into_iter().flatten().take(12) {
            let old = clean::text(c["avant"].as_str().unwrap_or(""), 700);
            if old.chars().count() < 12 { continue; }
            let new = prune(&clean::text(c["apres"].as_str().unwrap_or(""), 700), proof);
            for p in d.parts() { if p.contains(&old) { *p = p.replacen(&old, &new, 1).split_whitespace().collect::<Vec<_>>().join(" "); } }
        }
        for c in v["seules"].as_array().into_iter().flatten().take(8) {
            let (s, outlet) = (clean::text(c["phrase"].as_str().unwrap_or(""), 700), clean::text(c["source"].as_str().unwrap_or(""), 40));
            // Seulement une source vraiment ouverte.
            if s.chars().count() < 12 || !self.sources.iter().any(|x| fold(&x.nom) == fold(&outlet)) { continue; }
            for p in d.parts() { if p.contains(&s) { *p = p.replacen(&s, &credit(&s, &outlet), 1); } }
        }
        // Une citation retirée par la vérification disparaît aussi.
        for c in v["citations_a_retirer"].as_array().into_iter().flatten().filter_map(Value::as_str) { let c = fold(c); d.citations.retain(|q| !fold(&q.texte).contains(&c) || c.len() < 8); }
    }
    /// Un seul média pour toute l'histoire : il est nommé dans la première phrase, pas seulement en dessous.
    pub fn name_the_only_source(&mut self) {
        if self.owners() != 1 { return; }
        let Some(outlet) = self.sources.first().map(|s| s.nom.clone()) else { return };
        match self.dossier.as_mut() { Some(d) => d.quoi = credit(&d.quoi, &outlet), None => self.pourquoi = credit(&self.pourquoi, &outlet) }
    }
}

/// Les sujets de plusieurs balayages, sans doublon, du plus important au moins important.
pub fn rank(found: Vec<Story>, today: chrono::NaiveDate) -> Vec<Story> {
    let mut out: Vec<Story> = Vec::new();
    for s in found { match out.iter_mut().find(|o| o.same(&s)) { Some(o) => o.absorb(s), None => out.push(s) } }
    out.sort_by_key(|s| std::cmp::Reverse(s.score(today)));
    for (i, s) in out.iter_mut().enumerate() { s.id = i + 1; }
    out
}

/// Retire les phrases dont un chiffre n'apparaît dans aucune page lue. Les années passent.
pub fn prune(text: &str, proof: &Evidence) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut from = 0;
    let bytes: Vec<(usize, char)> = text.char_indices().collect();
    for (k, (i, c)) in bytes.iter().enumerate() {
        let end = matches!(c, '.' | '!' | '?') && bytes.get(k + 1).is_none_or(|n| n.1.is_whitespace());
        if end { kept.push(&text[from..i + c.len_utf8()]); from = i + c.len_utf8(); }
    }
    kept.push(&text[from..]);
    kept.into_iter().map(str::trim).filter(|s| !s.is_empty() && numbers(s).iter().all(|n| proof.has_number(n))).collect::<Vec<_>>().join(" ")
}
/// « 12 500 » et « 12,5 » restent entiers. Un seul chiffre ne prouve rien et n'est pas jugé, une année non plus.
pub fn numbers(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().map(|c| if matches!(c, '\u{a0}' | '\u{202f}') { ' ' } else { c }).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() { i += 1; continue; }
        let mut n = String::new();
        while i < c.len() {
            if c[i].is_ascii_digit() { n.push(c[i]); i += 1; }
            else if c[i] == ' ' && c.get(i + 1..i + 4).is_some_and(|d| d.iter().all(char::is_ascii_digit)) && c.get(i + 4).is_none_or(|d| !d.is_ascii_digit()) { i += 1; }
            else if matches!(c[i], ',' | '.') && c.get(i + 1).is_some_and(char::is_ascii_digit) { n.push('.'); i += 1; }
            else { break; }
        }
        let year = n.len() == 4 && (n.starts_with("19") || n.starts_with("20"));
        if n.chars().filter(char::is_ascii_digit).count() >= 2 && !year { out.push(n); }
    }
    out
}

impl Dossier {
    pub fn read(v: &Value, proof: &Evidence) -> Option<Self> {
        let part = |k: &str| prune(&clean::text(v[k].as_str().unwrap_or(""), 900), proof);
        let get = |v: &Value, k: &str, n| clean::text(v[k].as_str().unwrap_or(""), n);
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        let d = Self {
            quoi: part("quoi"), avant: part("avant"), maintenant: part("maintenant"), ailleurs: part("ailleurs"), importance: part("importance"), inconnu: part("inconnu"), suite: part("suite"),
            sensible: v["sensible"] != false || v["personnes"].as_array().is_some_and(|p| !p.is_empty()) || !list("citations").is_empty(),
            // Une citation : les mots exacts, retrouvés dans une page lue. Sinon elle disparaît.
            citations: list("citations").iter().take(3).map(|q| Quote { nom: get(q, "nom", 60), role: get(q, "role", 80), texte: get(q, "texte", 220), original: get(q, "original", 220), langue: get(q, "langue", 5) })
                .filter(|q| !q.nom.is_empty() && proof.has_words(if q.original.is_empty() { &q.texte } else { &q.original })).collect(),
            chiffres: list("chiffres").iter().take(4).map(|f| Figure { nombre: get(f, "nombre", 14), unite: get(f, "unite", 14), texte: get(f, "texte", 140) }).filter(|f| !f.nombre.is_empty() && numbers(&f.nombre).iter().all(|n| proof.has_number(n))).collect(),
            dates: list("dates").iter().take(6).map(|s| Step { date: get(s, "date", 24), titre: get(s, "titre", 80), texte: prune(&get(s, "texte", 200), proof) }).filter(|s| !s.date.is_empty() && !s.titre.is_empty()).collect(),
            mots: list("mots").iter().take(4).map(|m| (get(m, "terme", 30), get(m, "definition", 150))).filter(|m| !m.0.is_empty() && !m.1.is_empty()).collect(),
        };
        // Sans dire ce qui s'est passé, ce n'est pas un dossier.
        (!d.quoi.is_empty()).then_some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn proof(text: &str) -> Evidence { let mut e = Evidence::default(); e.searches = 1; e.add(&json!(text)); e }
    fn day() -> chrono::NaiveDate { chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap() }

    #[test]
    fn the_important_story_wins_over_the_one_he_mentioned() {
        let p = proof("https://a.fr/1 https://b.fr/2 https://c.fr/3 https://d.fr/4");
        let s = |t: &str, w: u8, cited: bool, urls: &[&str]| Story::read(&json!({"titre": t, "poids": w, "citee": cited, "date": "2026-12-28", "sources": urls.iter().map(|u| json!({"url": u})).collect::<Vec<_>>()}), &p, day()).unwrap();
        let r = rank(vec![s("Des robots en cuisine font la vaisselle", 2, true, &["https://a.fr/1"]), s("Nouvelle loi européenne adoptée", 5, false, &["https://b.fr/2"]), s("La loi européenne vient d'être adoptée", 4, false, &["https://c.fr/3"])], day());
        assert_eq!(r.len(), 2, "le doublon est fusionné");
        assert!(r[0].titre.contains("loi") && r[0].owners() == 2 && r[1].citee);
    }

    #[test]
    fn invented_links_numbers_and_quotes_disappear() {
        let p = proof("https://a.fr/1 L'usine compte 12 500 robots, dit la patronne : nous voulons aller plus vite que tout le monde.");
        assert!(Story::read(&json!({"titre": "x", "sources": [{"url": "https://invente.fr/"}]}), &p, day()).is_none());
        let d = Dossier::read(&json!({"quoi": "L'usine a 12 500 robots. Elle en vise 90 000. Tout a commencé en 2024.",
            "citations": [{"nom": "La patronne", "texte": "nous voulons aller plus vite que tout le monde"}, {"nom": "Un autre", "texte": "jamais dit cela de ma vie entière"}],
            "chiffres": [{"nombre": "12 500", "texte": "robots"}, {"nombre": "77 %", "texte": "faux"}]}), &p).unwrap();
        assert_eq!(d.quoi, "L'usine a 12 500 robots. Tout a commencé en 2024.");
        assert_eq!((d.citations.len(), d.chiffres.len()), (1, 1));
    }

    #[test]
    fn two_pages_of_the_same_group_are_one_source() {
        assert_eq!((owner("https://www.bbc.co.uk/news"), owner("https://blog.exemple.com/x"), owner("https://eco.exemple.com/")), ("bbc.co.uk".into(), "exemple.com".into(), "exemple.com".into()));
        assert_eq!(numbers("12 500 robots, 3,5 fois, 7 pays, en 2026"), ["12500", "3.5"]);
    }

    #[test]
    fn a_denial_is_replaced_and_a_lonely_fact_names_its_source() {
        let p = proof("https://a.fr/1 Le tribunal a ouvert une enquête sur 12 500 dossiers.");
        let mut s = Story { sources: vec![Source { nom: "Le Journal".into(), url: "https://a.fr/1".into(), ouverte: true, ..Default::default() }], dossier: Some(Dossier { quoi: "La société dément toute enquête. Elle a 30 usines en Asie. Tout va vite.".into(), maintenant: "Le patron serait parti hier soir.".into(), ..Default::default() }), ..Default::default() };
        s.correct(&json!({"corrections": [{"avant": "La société dément toute enquête.", "apres": "La société dément, mais le tribunal a ouvert une enquête sur 12 500 dossiers."}, {"avant": "Elle a 30 usines en Asie.", "apres": "Elle a 47 usines en Asie."}],
            "seules": [{"phrase": "Le patron serait parti hier soir.", "source": "Le Journal"}, {"phrase": "Tout va vite.", "source": "Inconnu"}]}), &p);
        let d = s.dossier.as_ref().unwrap();
        assert_eq!(d.quoi, "La société dément, mais le tribunal a ouvert une enquête sur 12 500 dossiers. Tout va vite.");
        assert_eq!(d.maintenant, "D'après Le Journal : Le patron serait parti hier soir.");
        s.name_the_only_source();
        assert!(s.dossier.as_ref().unwrap().quoi.starts_with("D'après Le Journal : La société"));
        s.name_the_only_source();
        assert_eq!(s.dossier.as_ref().unwrap().quoi.matches("D'après").count(), 1);
    }
}
