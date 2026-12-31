//! Interface en deux langues. Le code écrit l'anglais ; `tr` donne le français quand il est choisi dans les réglages.
//! La langue change à l'instant : chaque texte est traduit au moment où il est dessiné.
#[cfg(test)]
mod scan;
mod table;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Les essais lisent l'anglais du code, sauf celui qui demande le français : ils tournent en même temps.
#[cfg(test)]
thread_local! { pub static TEST_IN_FRENCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
fn interface_french() -> bool {
    #[cfg(test)]
    return TEST_IN_FRENCH.get();
    #[cfg(not(test))]
    buadive_core::persona::interface_french()
}

struct Table {
    whole: HashMap<&'static str, &'static str>,
    /// Morceaux fixes de l'anglais, et le français. Les plus précis d'abord.
    parts: Vec<(Vec<&'static str>, &'static str)>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let (parts, whole): (Vec<_>, Vec<_>) = table::TEXTS.iter().copied().partition(|(en, _)| en.contains("{}"));
    let mut parts: Vec<(Vec<&str>, &str)> = parts.into_iter().map(|(en, fr)| (en.split("{}").collect(), fr)).collect();
    parts.sort_by_key(|(p, _)| std::cmp::Reverse(p.iter().map(|s| s.len()).sum::<usize>()));
    Table { whole: whole.into_iter().collect(), parts }
});

/// Les parties qui changent, si `s` suit ce modèle.
fn fill<'a>(s: &'a str, parts: &[&str]) -> Option<Vec<&'a str>> {
    let (first, rest) = parts.split_first()?;
    let (last, middle) = rest.split_last()?;
    let mut left = s.strip_prefix(first)?.strip_suffix(last)?;
    let mut got = Vec::with_capacity(rest.len());
    for m in middle {
        let at = left.find(m)?;
        got.push(&left[..at]);
        left = &left[at + m.len()..];
    }
    got.push(left);
    got.iter().all(|g| !g.is_empty()).then_some(got)
}

/// Le français d'un texte de l'interface, s'il est connu.
fn french(s: &str) -> Option<Cow<'static, str>> {
    if let Some(fr) = TABLE.whole.get(s) { return Some(Cow::Borrowed(fr)); }
    let (got, fr) = TABLE.parts.iter().find_map(|(parts, fr)| Some((fill(s, parts)?, *fr)))?;
    let word = |w: &str| TABLE.whole.get(w).map_or_else(|| w.to_string(), |fr| fr.to_string());
    let mut out = String::with_capacity(s.len() + 24);
    let (mut left, mut next) = (fr, 0);
    while let Some(open) = left.find('{') {
        let close = open + left[open..].find('}')?;
        out.push_str(&left[..open]);
        let n = left[open + 1..close].parse().unwrap_or(next);
        next = n + 1;
        out.push_str(&word(got.get(n)?));
        left = &left[close + 1..];
    }
    out.push_str(left);
    Some(Cow::Owned(out))
}

/// Le texte dans la langue de l'interface. Un texte inconnu reste tel quel : jamais ce que l'utilisateur ou l'IA a écrit.
pub fn tr(s: &str) -> Cow<'_, str> {
    if !interface_french() { return Cow::Borrowed(s); }
    french(s).unwrap_or(Cow::Borrowed(s))
}

/// Seulement un texte entier connu : pour ce qui peut aussi venir de l'utilisateur ou de l'IA.
pub fn exact(s: &str) -> &str { if interface_french() { TABLE.whole.get(s).copied().unwrap_or(s) } else { s } }
/// Pareil, pour un texte fixe connu de la table.
pub fn fixed(s: &'static str) -> &'static str { if interface_french() { TABLE.whole.get(s).copied().unwrap_or(s) } else { s } }

/// Une erreur, chaque étape traduite : « Installation impossible : accès refusé ».
pub fn error(e: &anyhow::Error) -> String {
    let chain: Vec<String> = e.chain().map(|c| tr(&c.to_string()).into_owned()).collect();
    chain.join(if interface_french() { " : " } else { ": " })
}

#[test]
fn whole_texts_templates_and_unknown_texts() {
    let fr = |s: &str| french(s).map(Cow::into_owned);
    assert_eq!(fr("Settings").as_deref(), Some("Réglages"));
    assert_eq!(fr("Claude Sonnet 5.6"), None);
    assert_eq!(fr("Install Cohere 2 Nano").as_deref(), Some("Installer Cohere 2 Nano"));
    assert_eq!(fill("Step 3 · Done", &["Step ", " · ", ""]), Some(vec!["3", "Done"]));
    assert_eq!(fill("Step  · Done", &["Step ", " · ", ""]), None);
    for (en, fr) in table::TEXTS {
        let holes = |t: &str| t.matches('{').count();
        assert!(!en.trim().is_empty() && !fr.trim().is_empty() && holes(fr) <= holes(en), "{en}");
        assert!(!en.trim_matches(['{', '}', ' ', '·']).is_empty(), "un modèle sans mot prendrait tout : {en}");
    }
    let mut seen = std::collections::HashSet::new();
    for (en, _) in table::TEXTS { assert!(seen.insert(en), "deux fois : {en}"); }
}
