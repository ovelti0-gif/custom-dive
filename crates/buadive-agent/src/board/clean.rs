//! Tout ce qui vient du web passe ici : texte nu, liens http(s) publics, dates plausibles.
use super::Kind;
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Item {
    pub title: String,
    pub text: String,
    pub author: String,
    pub date: String,
    pub horizon: String,
    pub cells: Vec<String>,
    pub url: String,
    /// Domaine réel du lien, calculé ici et jamais repris du modèle.
    pub site: String,
    /// Vrai seulement si le texte a été retrouvé mot pour mot dans les résultats.
    pub quote: bool,
    /// Le lien figure dans les résultats de recherche.
    pub sure: bool,
    /// Deuxième source, d'un autre site.
    pub url2: String,
    pub site2: String,
    /// Repose sur un seul site, ni officiel ni grand média.
    pub lone: bool,
}

/// Médias connus et sites publics : une seule de ces sources suffit pour ne pas alerter.
fn known(site: &str) -> bool {
    const PRESS: &[&str] = &[
        "lemonde.fr", "lefigaro.fr", "liberation.fr", "lesechos.fr", "francetvinfo.fr", "franceinfo.fr", "bfmtv.com", "20minutes.fr", "ouest-france.fr", "leparisien.fr", "lequipe.fr",
        "france24.com", "rfi.fr", "radiofrance.fr", "euronews.com", "afp.com", "reuters.com", "apnews.com", "bbc.com", "bbc.co.uk", "nytimes.com", "theguardian.com", "wsj.com", "ft.com",
        "bloomberg.com", "cnbc.com", "cnn.com", "washingtonpost.com", "economist.com", "theverge.com", "wired.com", "techcrunch.com", "arstechnica.com", "axios.com", "politico.com", "politico.eu",
        "numerama.com", "01net.com", "clubic.com", "frandroid.com", "usine-digitale.fr", "zdnet.com", "zdnet.fr", "engadget.com", "venturebeat.com", "nature.com", "science.org", "wikipedia.org",
        "ign.com", "jeuxvideo.com", "gamekult.com", "eurogamer.net", "latribune.fr", "courrierinternational.com", "huffingtonpost.fr", "la-croix.com", "capital.fr", "forbes.com", "fortune.com",
    ];
    PRESS.iter().any(|p| site == *p || site.strip_suffix(p).is_some_and(|s| s.ends_with('.')))
        || [".gouv.fr", ".gov", ".europa.eu", ".edu"].iter().any(|e| site.ends_with(e)) || site == "europa.eu"
}

/// Une ligne de texte simple : ni caractères de contrôle, ni inversion du sens de lecture, ni balises de citation.
pub fn text(raw: &str, max: usize) -> String {
    let mut s = raw.replace("</cite>", "");
    while let Some(a) = s.find("<cite") {
        let Some(b) = s[a..].find('>') else { s.truncate(a); break };
        s.replace_range(a..=a + b, "");
    }
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
    let flat: String = s.chars().filter(|c| !hidden(*c)).map(|c| if c.is_control() { ' ' } else { c }).collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max { return flat; }
    let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    // Coupe entre deux mots.
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a).trim_end_matches([',', ' ', ';', ':']))
}

/// Adresse web publique, avec son domaine. Tout le reste (javascript:, data:, réseau local...) est refusé.
pub fn link(raw: &str) -> Option<(String, String)> {
    let raw = raw.trim();
    if raw.len() > 1_500 || !raw.is_ascii() && raw.chars().any(|c| c.is_whitespace() || c.is_control()) { return None; }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\' | '`' | '^' | '{' | '}' | '|')) { return None; }
    let (scheme, rest) = raw.split_once("://")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") { return None; }
    let authority = rest.split(['/', '?', '#']).next()?;
    // « https://banque.fr@pirate.com » montre un autre site que le vrai.
    if authority.contains('@') { return None; }
    let (host, port) = authority.split_once(':').unwrap_or((authority, "443"));
    if !matches!(port, "80" | "443") { return None; }
    let host = host.trim_end_matches('.').to_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let last = *labels.last()?;
    let fine = labels.len() >= 2 && labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-'))
        // Un nom, pas une adresse IP ni une machine du réseau local.
        && last.chars().any(|c| c.is_alphabetic()) && !last.starts_with("0x")
        && !matches!(last, "local" | "localhost" | "internal" | "lan" | "home" | "arpa" | "test" | "invalid" | "onion");
    fine.then(|| (raw.to_string(), host.strip_prefix("www.").unwrap_or(&host).to_string()))
}

/// Date gardée si elle est lisible. Une info datée de demain n'existe pas.
pub fn date(raw: &str, today: chrono::NaiveDate) -> String {
    let s = text(raw, 32);
    let iso: String = s.chars().take(10).collect();
    if let Ok(d) = chrono::NaiveDate::parse_from_str(&iso, "%Y-%m-%d") {
        return if d > today { String::new() } else { iso };
    }
    if !s.chars().any(|c| c.is_ascii_digit()) || s.chars().any(|c| !c.is_alphanumeric() && !" -/.,:'".contains(c)) { return String::new(); }
    s
}

/// Résultats de recherche réellement reçus par un chercheur.
#[derive(Default)]
pub struct Evidence { raw: String, words: String, pub searches: usize }

fn folded(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() { out.push(c); } else if !out.ends_with(' ') { out.push(' '); }
    }
    out
}

impl Evidence {
    pub fn add(&mut self, v: &Value) {
        match v {
            Value::String(s) if self.raw.len() + s.len() < 4_000_000 => {
                self.raw.push_str(&s.replace("&amp;", "&").replace("\\/", "/"));
                self.raw.push('\n');
                self.words.push_str(&folded(s));
                self.words.push(' ');
            }
            Value::Array(a) => a.iter().for_each(|v| self.add(v)),
            Value::Object(o) => o.values().for_each(|v| self.add(v)),
            _ => {}
        }
    }
    /// Aucun lien lisible dans les résultats : impossible de vérifier (format inconnu).
    pub fn blind(&self) -> bool { !self.raw.contains("://") }

    /// L'adresse exacte figure-t-elle dans les résultats ? Un simple nom de domaine ne suffit pas.
    pub fn has_link(&self, url: &str) -> bool {
        let core = url.split_once("://").map_or(url, |(_, r)| r);
        let core = core.split('#').next().unwrap_or(core).trim_end_matches('/');
        let core = core.strip_prefix("www.").unwrap_or(core);
        if core.is_empty() { return false; }
        self.raw.match_indices(core).any(|(at, _)| {
            let before = self.raw[..at].ends_with("://") || self.raw[..at].ends_with("://www.");
            let mut after = self.raw[at + core.len()..].chars();
            let mut next = after.next();
            if next == Some('/') { next = after.next(); }
            before && next.is_none_or(|c| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '}' | '>' | '<' | ',' | '#' | '\\' | '`' | '*' | ';' | '|'))
        })
    }
    /// Ce nombre est-il écrit quelque part ? « 12500 » reconnaît « 12 500 » et « 12,500 ».
    pub fn has_number(&self, n: &str) -> bool {
        let digits: Vec<char> = n.chars().filter(|c| c.is_ascii_digit()).collect();
        let Some(first) = digits.first() else { return true };
        self.raw.match_indices(*first).any(|(at, _)| {
            if self.raw[..at].chars().next_back().is_some_and(|c| c.is_ascii_digit()) { return false; }
            let mut want = digits.iter();
            let mut gap = 0;
            let mut rest = self.raw[at..].chars();
            loop {
                let Some(w) = want.next() else { return rest.next().is_none_or(|c| !c.is_ascii_digit()) };
                loop {
                    match rest.next() {
                        Some(c) if c == *w => { gap = 0; break }
                        Some(' ' | '\u{a0}' | '\u{202f}' | ',' | '.' | '\'') if gap == 0 => gap = 1,
                        _ => return false,
                    }
                }
            }
        })
    }
    pub fn has_words(&self, text: &str) -> bool {
        let t = folded(text);
        t.trim().split(' ').count() >= 4 && self.words.contains(t.trim())
    }
}

/// Une réponse du chercheur devient un élément affichable, ou rien.
pub fn item(v: &Value, kind: Kind, proof: &Evidence, today: chrono::NaiveDate) -> Option<Item> {
    let get = |k: &str, max| text(v[k].as_str().unwrap_or(""), max);
    let mut it = Item {
        title: get("title", 160), text: get("text", 420), author: get("author", 60), horizon: get("horizon", 40),
        date: date(v["date"].as_str().unwrap_or(""), today),
        cells: v["cells"].as_array().into_iter().flatten().take(6)
            .map(|c| text(&c.as_str().map_or_else(|| if c.is_null() { String::new() } else { c.to_string() }, str::to_string), 120)).collect(),
        ..Default::default()
    };
    if let Some((url, site)) = link(v["url"].as_str().unwrap_or("")) {
        it.sure = proof.has_link(&url);
        // Lien jamais vu dans les résultats : inventé, ou recopié de travers.
        if proof.searches > 0 && (it.sure || proof.blind()) { (it.url, it.site) = (url, site); }
    }
    let empty = it.title.is_empty() && it.text.is_empty() && it.cells.iter().all(|c| c.is_empty());
    // Seuls les scénarios peuvent se passer de source : ce ne sont pas des faits.
    if empty || it.url.is_empty() && kind != Kind::Futures { return None; }
    if kind == Kind::Futures && it.url.is_empty() { it.date.clear(); it.sure = false; }
    if let Some((url, site)) = link(v["url2"].as_str().unwrap_or("")) && !it.url.is_empty() && site != it.site && proof.has_link(&url) { (it.url2, it.site2) = (url, site); }
    // Le message lui-même est déjà la source, et un scénario n'est pas un fait.
    it.lone = matches!(kind, Kind::News | Kind::Table | Kind::Free) && it.url2.is_empty() && v["source"].as_str() != Some("officielle") && !known(&it.site);
    if kind == Kind::Posts { it.quote = proof.has_words(&it.text); }
    Some(it)
}

/// Découpe un flux de texte en objets JSON complets, où qu'ils soient.
#[derive(Default)]
pub struct Objects { buf: String, depth: usize, quoted: bool, escaped: bool }

impl Objects {
    pub fn push(&mut self, chunk: &str) -> Vec<Value> {
        let mut out = Vec::new();
        for c in chunk.chars() {
            if self.depth == 0 {
                if c == '{' { self.buf.clear(); self.buf.push(c); (self.depth, self.quoted, self.escaped) = (1, false, false); }
                continue;
            }
            self.buf.push(c);
            if self.quoted {
                if self.escaped { self.escaped = false; } else if c == '\\' { self.escaped = true; } else if c == '"' { self.quoted = false; }
                // Guillemet oublié : repart à la ligne suivante au lieu d'avaler toute la suite.
                if c == '\n' { self.depth = 0; }
                continue;
            }
            match c {
                '"' => self.quoted = true,
                '{' => self.depth += 1,
                '}' => {
                    self.depth -= 1;
                    if self.depth == 0 && let Ok(v) = serde_json::from_str(&self.buf) { out.push(v); }
                }
                _ => {}
            }
            if self.buf.len() > 20_000 { self.depth = 0; }
        }
        out
    }
}
