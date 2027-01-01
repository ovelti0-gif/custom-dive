use super::*;

/// Dites pendant une action. Aucune n'est un ordre : tout doit s'arrêter à la fin de la phrase.
const STOPS: &[&str] = &[
    "Stop", "stop.", "STOP !", "Stop stop", "Stop stop stop !", "Sky, stop", "Sky stop !", "Hey Sky, arrête", "Arrête", "Arrête-toi", "Arrête tout", "Arrête-toi !", "Arrêtez", "Stoppe", "Stoppe tout", "Halte !",
    "Stop, arrête-toi", "Stop ! Arrête-toi ! Arrête tout !", "Arrête tout, arrête-toi, stop !", "Non stop", "Non non arrête", "Mais arrête", "Mais arrête-toi putain", "Oh arrête", "Wesh arrête", "Wesh stop frère", "Attends stop", "Attends attends arrête", "Bon arrête", "Ok stop", "Allez stop",
    "Arrête ça", "Arrête ça tout de suite", "Arrête maintenant", "Arrête-toi là", "Arrête-toi tout de suite s'il te plaît", "Stop s'il te plaît", "J'ai dit stop", "Je t'ai dit stop", "Je t'ai dit d'arrêter", "Tu peux t'arrêter", "Tu peux arrêter là", "Euh stop", "arrete", "arret", "stope", "arrette toi", "Skaï stop",
    "Arrête de cliquer", "Arrête de taper", "Arrête d'écrire", "Arrête de dessiner", "Arrête de bouger", "Arrête de faire ça", "Arrête le dessin", "Arrête la partie", "Arrête la mission", "Stop le jeu", "Arrête ce que tu fais", "Arrête ce que t'es en train de faire", "Annule", "Annule tout",
    "Ça suffit", "Ça suffit là", "Touche plus à rien", "Ne touche plus à rien", "Touche à rien !", "Bouge plus", "Ne bouge plus", "Lâche la souris", "Rends-moi la souris", "Clique pas", "Envoie pas !", "N'envoie pas ça", "Supprime pas ça", "Non touche pas",
    "Arrête, c'est pas le bon dossier", "Stop, y a un truc bizarre", "Mais qu'est-ce que tu fabriques, arrête",
    "Stop now", "Stop it", "Stop everything", "Please stop", "Stop please", "Wait, stop", "No no stop", "Okay stop", "Sky, stop right now", "Hey stop that", "Cancel", "Cancel that", "Abort", "Stop typing", "Stop clicking", "Stop moving", "Stop what you're doing", "I said stop", "Don't touch anything", "Don't click that", "Don't send it", "Hands off", "That's enough", "Hold it", "Let go of the mouse", "Freeze", "Stop, that's the wrong folder",
];
/// Une surprise : s'arrêter et écouter.
const LISTENS: &[&str] = &[
    "Oh non pas là", "Non pas là", "Attends attends", "Attends", "Non non non", "Non", "Oh non", "Hé oh", "Wesh tu fais quoi là", "Mais tu fais quoi là ?", "Oh tu vas où là", "Non mais tu fais quoi", "Putain tu fais quoi", "Pas ce dossier", "Non pas celui-là", "Mais non pas ça", "Pas lui !", "Oula", "Minute", "Mauvais dossier", "C'est pas ça", "Tu fais n'importe quoi", "Mais c'est quoi ce bordel", "Attends deux secondes", "Eh tu cliques où",
    "Wait", "Wait wait wait", "Whoa", "No no no", "Not there", "Not that one", "Wait what are you doing", "Hold on", "Wrong folder", "What the hell", "Hey what are you doing", "Oh no not there",
];
/// Des ordres ou des questions ordinaires : jamais un arrêt.
const OTHERS: &[&str] = &[
    "Arrête la musique", "Arrête la vidéo", "Stop la musique", "Stop the video", "Stop the music", "Arrête le son", "Arrête Spotify", "Arrête le minuteur", "Coupe la musique", "Stop Netflix", "Arrête l'enregistrement", "Stop the recording", "Stop playing the video", "Arrête de lire la vidéo YouTube",
    "Ne t'arrête pas", "N'arrête pas", "T'arrête pas", "Don't stop", "Never stop", "Continue, ne t'arrête pas", "Arrête-toi à la page trois", "Arrête-toi quand tu as fini", "Stop at the first result", "Stop when you find it", "Arrête-toi après le deuxième message",
    "Mets un stop loss à dix euros", "Cherche une photo de panneau stop", "Écris stop dans le bloc-notes", "Il a dit stop hier soir", "Ouvre l'arrêt de bus sur la carte", "Montre-moi les arrêts de tram",
    "Tu fais quoi ?", "Tu en es où ?", "What are you doing?", "Ouvre Discord", "Non, en bleu plutôt", "Non, mets-le dans Documents", "Attends que la page charge puis clique", "Wait for the page to load", "Annule la commande Uber", "Annule mon abonnement", "Cancel my subscription", "Merci", "C'est beau", "Pas mal", "Continue", "Mets la vidéo en pause", "Stop, ouvre plutôt Discord", "Il reste combien de temps ?", "No, use Chrome instead", "Laisse la fenêtre ouverte", "Touche F5 pour recharger",
];

#[test]
fn many_ways_to_say_stop() {
    let bad: Vec<_> = STOPS.iter().filter(|s| whole(s) != Stop).map(|s| (*s, whole(s))).collect();
    assert!(bad.is_empty(), "{bad:?}");
}
#[test]
fn a_surprise_freezes_and_listens() {
    let bad: Vec<_> = LISTENS.iter().filter(|s| whole(s) != Listen).map(|s| (*s, whole(s))).collect();
    assert!(bad.is_empty(), "{bad:?}");
}
#[test]
fn ordinary_orders_are_never_a_stop() {
    let bad: Vec<_> = OTHERS.iter().filter(|s| whole(s) != Other).map(|s| (*s, whole(s))).collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// La reconnaissance livre la phrase mot après mot : tout est figé au plus tard au mot qui dit d'arrêter.
#[test]
fn the_freeze_comes_from_the_first_words() {
    for s in STOPS.iter().chain(LISTENS) {
        let w: Vec<&str> = s.split_whitespace().collect();
        let at = (1..=w.len()).find(|n| partial(&w[..*n].join(" ")) != Other);
        assert!(at.is_some() || whole(s) == Listen || s.contains(','), "jamais figé : {s}");
        if let Some(core) = w.iter().position(|x| words(x).first().is_some_and(|x| CORE[..17].contains(&x.as_str()))) { assert!(at.is_some_and(|a| a <= core + 1), "{s} : figé au mot {at:?}"); }
    }
}
/// « Arrête la musique » peut figer un instant, mais n'arrête rien et ne laisse rien figé.
#[test]
fn a_partial_of_an_ordinary_order_is_never_a_sure_stop() {
    for s in OTHERS {
        let w: Vec<&str> = s.split_whitespace().collect();
        for n in 1..=w.len() { assert_ne!(partial(&w[..n].join(" ")), Stop, "{s} au mot {n}"); }
    }
    for s in ["Stop stop", "arrête arrête", "stop arrête-toi"] { assert_eq!(partial(s), Stop, "{s}"); }
}
#[test]
fn unknown_worried_words_are_left_to_the_meaning() {
    for s in ["arrête avec mes photos", "surtout pas mon dossier de photos", "wesh mais c'est mes fichiers perso", "non c'est à ma sœur ça", "careful that's my work"] { assert!(uneasy(s), "{s}"); }
    for s in ["arrête Spotify", "arrête la musique", "ouvre pas Chrome mais Opera", "merci beaucoup", "tu connais Van Gogh ?"] { assert!(!uneasy(s), "{s}"); }
}
#[test]
fn what_he_wants_instead_is_kept() {
    assert_eq!(after_stop("Stop ! Ouvre plutôt Discord").as_deref(), Some("Ouvre plutôt Discord"));
    assert_eq!(after_stop("Arrête, arrête-toi. Ferme la fenêtre, puis ouvre Paint.").as_deref(), Some("Ferme la fenêtre, puis ouvre Paint."));
    for s in ["Stop", "Stop, c'est le mauvais dossier", "Ouvre Discord, stop", "Arrête la musique, ouvre Paint"] { assert_eq!(after_stop(s), None, "{s}"); }
}
