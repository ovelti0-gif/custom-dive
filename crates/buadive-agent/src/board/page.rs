//! La page du tableau, dans la langue de l'utilisateur.
const HTML: &str = include_str!("page.html");
const ENGLISH: &[(&str, &str)] = &[
    (r#"<html lang="fr">"#, r#"<html lang="en">"#),
    (r#"Vue en 4"#, r#"All 4"#),
    (r#"Arrêter (Échap)"#, r#"Stop (Esc)"#),
    (r#">Fermer</button>"#, r#">Close</button>"#),
    (r#"<strong>Tableau fermé</strong>Tu peux fermer cet onglet."#, r#"<strong>Board closed</strong>You can close this tab."#),
    (r#""une seule source""#, r#""single source""#),
    (r#""lien non vérifié""#, r#""link not checked""#),
    (r#""imaginé par Sky, sans source directe""#, r#""imagined by Sky, no direct source""#),
    (r#""Auteur non précisé""#, r#""Author not given""#),
    (r#""a écrit" : "en résumé""#, r#""wrote" : "in short""#),
    (r#""« " + it.text + " »""#, r#""“" + it.text + "”""#),
    (r#"done: "Terminé", partial: "Incomplet", empty: "Rien trouvé", failed: "Pas abouti", stopped: "Arrêté""#, r#"done: "Done", partial: "Incomplete", empty: "Nothing found", failed: "Didn’t work out", stopped: "Stopped""#),
    (r#""Pour réessayer : « Sky, creuse la case " + (p.i + 1) + " »""#, r#""To try again: “Sky, dig into square " + (p.i + 1) + "”""#),
    (r#""Agrandir ou réduire""#, r#""Enlarge or shrink""#),
    (r#""Fermer cette case""#, r#""Close this square""#),
    (r#""Scénarios imaginés à partir des sources, pas des faits.""#, r#""Scenarios imagined from the sources, not facts.""#),
    (r#""Dis par exemple :""#, r#""Say for example:""#),
    (r#""agrandis " + (only("table") ? "le tableau" : "la case 1")"#, r#""enlarge " + (only("table") ? "the table" : "square 1")"#),
    (r#""creuse " + (only("posts") ? "les tweets" : "la case 2"), "vue en 4", "ferme le tableau""#, r#""dig into " + (only("posts") ? "the tweets" : "square 2"), "show all 4", "close the board""#),
    (r#""« Sky, " + t + " »""#, r#""“Sky, " + t + "”""#),
    (r#"(bad ? "Terminé, " + bad + (bad > 1 ? " cases incomplètes" : " case incomplète") : "Prêt") + " en ""#, r#"(bad ? "Done, " + bad + (bad > 1 ? " squares incomplete" : " square incomplete") : "Ready") + " in ""#),
    (r#""Lien avec Sky perdu, je réessaie…""#, r#""Lost the link with Sky, trying again…""#),
];

pub fn html() -> String {
    let page = HTML.replacen("TITRE", &format!("{}…", super::TITLE), 1).replacen("NOM", buadive_core::brand::NAME, 1).replacen("FERME", super::CLOSED, 1);
    if !buadive_core::persona::english() { return page; }
    ENGLISH.iter().fold(page, |p, (fr, en)| p.replace(fr, en))
}

#[test]
fn every_sentence_of_the_page_has_its_english() {
    for (fr, _) in ENGLISH { assert!(HTML.contains(fr), "{fr}"); }
    let english = ENGLISH.iter().fold(HTML.to_string(), |p, (fr, en)| p.replace(fr, en));
    for line in english.lines().filter(|l| !l.trim_start().starts_with("//") && !l.trim_start().starts_with("/*")) {
        assert!(!line.contains(['é', 'è', 'à', 'ê', 'ç', '«', 'É']), "{line}");
    }
}
