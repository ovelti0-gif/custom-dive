//! Les phrases que l'utilisateur lit quand une tâche s'arrête : courtes, dans sa langue, sans jargon.
use buadive_core::persona::say;

pub fn paused() -> String { say("OK, j'attends. Dis « continue » quand tu veux.", "OK, I'm waiting. Say \"continue\" when you're ready.").into() }

/// Pourquoi on est bloqué, et ce que l'utilisateur peut faire.
pub fn stuck(last_error: &str) -> String {
    let e = last_error.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| e.contains(w));
    if has(&["no longer in front", "outside the observed window", "off-window", "obscured"]) {
        say("Ça coince : une autre fenêtre passe devant celle que je veux utiliser. Mets la bonne fenêtre devant et redemande-moi.", "I'm stuck: another window keeps covering the one I need. Bring the right window to the front and ask me again.")
    } else if has(&["stale", "not found", "missing from", "is no longer alive"]) {
        say("Ça coince : je ne retrouve pas le bouton que je cherche. Montre-le avec la souris et dis « là ».", "I'm stuck: I can't find the button I need. Point at it with the mouse and say \"there\".")
    } else if has(&["protected", "password"]) {
        say("C'est un mot de passe : tape-le toi-même, puis dis-moi de continuer.", "That is a password: type it yourself, then tell me to continue.")
    } else if has(&["not responding", "did not answer", "stopped responding"]) {
        say("L'appli ne répond plus. Attends un peu ou relance-la, puis redemande-moi.", "The app stopped responding. Wait or restart it, then ask me again.")
    } else if has(&["no open tab"]) {
        say("Je ne trouve pas cet onglet. Dis-moi quelle page ouvrir.", "I can't find that tab. Tell me which page to open.")
    } else {
        say("Ça coince : ce que j'essaie ne change rien à l'écran. Dis-le autrement, ou montre-moi où cliquer.", "I'm stuck: nothing I try changes the screen. Say it another way, or show me where to click.")
    }.into()
}

/// Les pannes de l'IA, quelle qu'elle soit : dites avec son nom à elle, et ce que l'utilisateur peut faire.
fn provider_trouble(s: &str) -> Option<String> {
    if buadive_core::persona::english() { return None; }
    let between = |a: &str, b: &str| s.strip_prefix(a).and_then(|r| r.split_once(b)).map(|x| x.0.to_string());
    let before = |b: &str| s.split_once(b).map(|x| x.0.trim().to_string()).filter(|n| !n.is_empty() && n.chars().count() < 80);
    Some(if let Some(who) = between("Sign in again or update credentials for ", " in Settings") { format!("Reconnecte {who}, ou vérifie ta clé, dans Réglages.") }
        else if let Some(who) = before(" no longer offers ") { format!("{who} ne propose plus ce modèle. Choisis-en un autre dans Réglages.") }
        else if let (Some(who), Some((_, why))) = (before(" unavailable. "), s.split_once(" says: ")) { format!("{who} ne répond pas. Raison donnée : « {why} »") }
        else if let Some(who) = before(" is unavailable. Choose").or_else(|| before(" unavailable. Choose")) { format!("{who} ne répond pas. Redemande-moi, ou choisis un autre modèle dans Réglages.") }
        else if let Some(who) = before(" is overloaded right now") { format!("{who} est surchargé en ce moment. Redemande-moi dans un instant.") }
        else if let Some(who) = before(" timed out (") { format!("{who} met trop de temps à répondre, et ta connexion marche. Redemande-moi, ou change de modèle dans Réglages.") }
        else if let Some(who) = between("Network error reaching ", " (") { format!("Je n'arrive pas à joindre {who}. Vérifie son adresse dans Réglages, ou redemande-moi.") }
        else if s.starts_with("No internet connection") { "Pas d'Internet. Vérifie le Wi-Fi ou le câble, puis redemande-moi.".into() }
        else if s.starts_with("Weak internet connection") || s.starts_with("Network connection weak") { "Ta connexion est trop faible, l'IA n'a pas pu répondre. Vérifie le Wi-Fi, puis redemande-moi.".into() }
        else if s.starts_with("Model took too long") { "L'IA met trop de temps à répondre. Vérifie ta connexion, ou change de modèle dans Réglages.".into() }
        else if let Some(who) = before(" daily limit reached").or_else(|| before(" quota reached")).or_else(|| before(" rate limited")) {
            let back = s.split_once("Resets in ").and_then(|(_, r)| r.split_once(". ")).map(|r| format!(" Elle revient dans {}.", r.0)).unwrap_or_default();
            format!("La limite de {who} est atteinte.{back} Change d'IA dans Réglages, ou réessaie plus tard.")
        } else { return None })
}

/// Un seul passage avant l'écran : aucun texte technique anglais ne va plus loin.
pub fn plain(summary: &str) -> String {
    let s = summary.trim();
    let fr = |fr: &'static str, en: &'static str| say(fr, en).to_string();
    if s.starts_with("Paused and held") { return paused(); }
    if s.starts_with("Stopped after three turns") { return stuck(""); }
    if s.starts_with("Stopped before sending") { return fr("Je n'ai rien envoyé : la conversation à l'écran a changé. Remets la bonne et redemande-moi.", "Nothing was sent: the conversation on screen changed. Go back to the right one and ask again."); }
    if s.starts_with("Reached max steps") { return fr("J'ai atteint la limite d'étapes. Dis « continue » pour que je reprenne.", "I reached the step limit. Say \"continue\" to go on."); }
    if s.starts_with("Stopped game controls") || s.starts_with("Stopped tapping") { return fr("J'arrête de jouer : la fenêtre du jeu a changé.", "I stopped playing: the game window changed."); }
    if s.contains("returned two unreadable plans") { return fr("L'IA a répondu deux fois de travers. Redemande-moi, ou change de modèle.", "The AI answered badly twice. Ask again, or switch models."); }
    if let Some(t) = provider_trouble(s) { return t.replace(" (BYOK)", " (clé API)").replace(" · Low", ""); }
    match s {
        "No model selected. Choose a model in Settings." => fr("Aucun modèle choisi. Va dans Réglages, Modèle.", "No model selected. Choose a model in Settings."),
        "Discarded the current task." => fr("OK, j'abandonne ça.", "OK, I dropped it."),
        "Which of the matching controls should I open?" => fr("Il y en a plusieurs. J'ouvre lequel ?", "There are several. Which one?"),
        "Could not locate the active scroll surface. No wheel input sent." => fr("Je ne trouve pas la partie à faire défiler.", "I can't find the part to scroll."),
        "The active window changed before navigation." => fr("La fenêtre a changé entre-temps, redemande-moi.", "The window changed meanwhile, ask me again."),
        "Could not confirm the requested toggle state. No second click was sent." => fr("J'ai cliqué une fois, mais je ne vois pas si le réglage a changé. Regarde-le.", "I clicked once but can't tell if the setting changed. Please check it."),
        "Ready" | "Stopped" => String::new(),
        "Action cancelled by user" | "Cancelled consequential action" => fr("Annulé, je n'ai rien fait.", "Cancelled, nothing was done."),
        "No response received for the typed request." => fr("Pas de réponse de l'IA. Redemande-moi.", "No answer from the AI. Ask again."),
        "Drawing made. Verification requested another redraw, so I stopped to preserve the canvas." => fr("Le dessin est fait. Dis-moi si tu veux changer quelque chose.", "The drawing is done. Tell me if you want a change."),
        "Repeated taps need confirmation." => fr("Je clique en boucle ? Dis oui pour que je continue.", "Keep tapping? Say yes to continue."),
        "Sandbox lost focus. Stopped before sending input." | "Sandbox window no longer available." => fr("La fenêtre d'essai s'est fermée.", "The test window closed."),
        "The game target changed." => fr("La fenêtre du jeu a changé, j'arrête.", "The game window changed, I stopped."),
        "Paused/cancelled by user override." => fr("Tu as repris la main, j'arrête.", "You took over, I stopped."),
        _ => s.to_string(),
    }
}

#[test]
fn technical_text_never_reaches_the_screen() {
    for s in ["Paused and held pending actions. Active goal: x (no pending drafts).", "Stopped after three turns without progress. Check the active window or give a more specific instruction.", "Reached max steps (4).", "Discarded the current task.", "The active window changed before navigation."] {
        let out = plain(s);
        assert_ne!(out, s);
        assert!(!out.contains("pending") && !out.contains("active"), "{out}");
    }
    for (s, want) in [("Codex · gpt-6-luna is unavailable. Choose a working model in Settings.", "Codex · gpt-6-luna ne répond pas"), ("OpenAI (BYOK) is overloaded right now. Retry in a moment or choose another model in Settings.", "surchargé"), ("Sign in again or update credentials for Gemini in Settings.", "Reconnecte Gemini"),
        ("Gemini daily limit reached. Resets in 3h. Switch providers or retry later.", "Elle revient dans 3h."), ("Mistral unavailable. Mistral says: bad key", "« bad key »"), ("No internet connection. Check Wi-Fi or Ethernet and retry.", "Pas d'Internet")] { assert!(plain(s).contains(want), "{}", plain(s)); }
    assert_eq!(plain("Bloc-notes ouvert."), "Bloc-notes ouvert.");
    assert!(stuck("The target window is no longer in front, nothing was typed").contains("autre fenêtre"));
    assert!(stuck("stale_target: element 'e18' is no longer alive in UIA").contains("bouton"));
}
