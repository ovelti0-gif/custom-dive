use super::*;
static ONE: Mutex<()> = Mutex::new(());

#[test]
fn some_things_always_need_a_yes() {
    for l in ["Payer 12 €", "Passer la commande", "Supprimer définitivement", "J'accepte", "Accept and continue", "Signer", "Buy now", "Mot de passe", "Vider la corbeille", "shift+delete", "I agree", "Commencer l'essai gratuit"] {
        assert_eq!(act(l, false), Act::Final, "{l}");
        for level in [Level::Ask, Level::Smart, Level::Full] { assert_eq!(decide(level, act(l, true), "Discord"), Verdict::Ask, "{l} {level:?}"); }
    }
    for l in ["Signaler", "Se connecter", "Accueil", "Accepter l'appel"] { assert_ne!(act(l, false), Act::Final, "{l}"); }
}
#[test]
fn the_first_send_is_asked_then_remembered() {
    let _g = ONE.lock();
    revoke_all();
    let s = act("Envoyer un message à @léa", false);
    assert_eq!(s, Act::Send);
    assert_eq!(decide(Level::Smart, s, "Discord"), Verdict::AskApp);
    grant("Discord");
    grant(" discord ");
    assert_eq!(grants().len(), 1);
    assert_eq!((decide(Level::Smart, s, "discord"), decide(Level::Smart, s, "WhatsApp"), decide(Level::Ask, s, "Discord")), (Verdict::Go, Verdict::AskApp, Verdict::Ask));
    assert_eq!(decide(Level::Smart, Act::Risky, "Discord"), Verdict::Ask, "l'accord vaut pour envoyer, pas pour supprimer");
    assert_eq!(decide(Level::Smart, s, ""), Verdict::Ask);
    assert!(revoke("DISCORD") && !revoke("Discord"));
    assert_eq!(decide(Level::Full, s, "Discord"), Verdict::Go);
}
#[test]
fn a_mission_level_is_only_for_the_mission() {
    let _g = ONE.lock();
    for_mission(in_request("range mes photos par année, fais-le tout seul"));
    assert_eq!(level(Level::Ask), Level::Full);
    for_mission(in_request("ouvre Discord"));
    assert_eq!(level(Level::Ask), Level::Ask);
    for (t, l) in [("Réponds à mes mails et demande-moi avant d'envoyer", Some(Level::Ask)), ("Finish the slides, don't ask me anything".trim_end_matches(" anything"), Some(Level::Full)), ("Envoie ça à Paul : fais-le tout seul", None), ("Écris : tu as carte blanche", None), ("Dis-lui « débrouille-toi »", None)] {
        assert_eq!(in_request(t), l, "{t}");
    }
}
#[test]
fn he_changes_the_level_with_a_sentence() {
    for (t, level, always) in [("Autonomie totale", Level::Full, false), ("Sky, sois autonome maintenant", Level::Full, false), ("Arrête de me demander", Level::Full, false), ("À partir de maintenant, demande-moi toujours avant", Level::Ask, true), ("Demande-moi avant chaque envoi", Level::Ask, false), ("Mode intelligent", Level::Smart, false), ("From now on, ask me first", Level::Ask, true), ("Fais-le tout seul", Level::Full, false)] {
        assert_eq!(hear(t), Some(Said::Level { level, always }), "{t}");
    }
    assert_eq!(hear("Enlève l'autorisation pour Discord"), Some(Said::Revoke("discord".into())));
    assert_eq!(hear("Montre-moi tes autorisations"), Some(Said::Show));
    for t in ["Range mes photos par année et débrouille-toi tout seul", "Demande à Léa si elle vient", "Ouvre Discord", "C'est quoi un mode autonome dans une Tesla ?"] { assert_eq!(hear(t), None, "{t}"); }
}
