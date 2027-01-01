//! Phrases fixes : son, lenteurs, mode jeu, alertes, journal.
use super::parse::{Daily, Move};
use super::pattern::Pattern;
use std::sync::LazyLock;
use Daily::*;

static ALL: LazyLock<Vec<(Pattern, Daily)>> = LazyLock::new(|| {
    let mut out = Vec::new();
    let mut add = |d: Daily, list: &[&'static str]| for p in list { out.push((Pattern::new(p), d.clone())); };
    add(Sound, &[
        "(quelle appli|quelle application|quel logiciel|quel programme|quel onglet|qui|qu est ce qui|c est quoi qui) (fait|met|emet|joue|produit) [du|le|ce|de la|la] (bruit|son|musique) [en ce moment]",
        "(ca vient d ou|d ou vient|il vient d ou|d ou ca vient) [ce|le|la|cette] (bruit|son|musique)",
        "c est quoi (ce bruit|ce son|le bruit)", "(est ce que|dis moi si) (ca joue|la musique joue|la musique est en route|il y a du son|y a du son) [encore|toujours|bien|vraiment]",
        "(ca joue|la musique joue|il y a du son|y a du son|la musique tourne) [encore|toujours|bien|vraiment|ou pas]",
        "[what s|what is|which app is|which program is|who s|where s|what app is] (making|playing|causing) (noise|sound|music|that noise|that sound|this noise|this sound|the noise|the sound)", "where (is|s) (that|this|the) (noise|sound|music) coming from",
    ]);
    add(Title, &[
        "c est quoi [le nom de|le titre de] (cette|la|ce|le) (musique|chanson|morceau|titre) [qui passe|qui joue|en cours|en ce moment]",
        "c est quoi [cette|la|ce|le] (musique|chanson|morceau) [qui passe|qui joue|en cours|en ce moment]",
        "(quelle est|quel est) (cette|la|ce|le) (musique|chanson|morceau|titre) [qui passe|qui joue|en cours|en ce moment]",
        "(quelle|quel) (musique|chanson|morceau|titre) (passe|joue|c est)",
        "(qu est ce qui|c est quoi qui|il y a quoi qui) (joue|passe) [en ce moment|comme musique|comme son]", "(on ecoute|j ecoute) quoi [en ce moment]",
        "what s [this|the|that|the name of this] (song|playing|music) [called|name|right now]", "(what|which) (song|music|track) is (this|playing|that|it) [right now]", "what is [this|that] (song|playing) [right now]", "what am i listening to",
    ]);
    // Windows connaît la lecture en cours : fait sans changer de fenêtre, et rien si c'est déjà le cas.
    add(Media(Move::Pause), &["(coupe|arrete|stoppe|mets pause sur) (la musique|la chanson|le morceau|la video)", "pause the (music|video|song)", "(pause it|pause|stop the music)", "(mets|met) [moi] (sur pause|pause|en pause) [la musique|la video|tout|le son|le morceau|la chanson]"]);
    add(Media(Move::Play), &["(relance|reprends|remets) (la musique|la video|la lecture|le morceau|la chanson)", "(play|resume) (the music|the video|it)", "(remets|remet) en (lecture|route)", "enleve la pause", "enleve pause"]);
    add(Media(Move::Next), &["[passe|mets|va] [a|au] (la suivante|le suivant|la musique d apres|le morceau d apres|la chanson d apres|la prochaine musique|la prochaine chanson)", "(next|skip|skip it|next song|next track|skip this song)", "(passe|saute|change) [de] (cette musique|cette chanson|ce morceau|musique|chanson|morceau)"]);
    add(Media(Move::Previous), &["[remets|passe|mets|reviens] [a|au] (la precedente|le precedent|la musique d avant|le morceau d avant|la chanson d avant)", "(previous|previous song|previous track)"]);
    add(Slow, &[
        "[mais] pourquoi [est ce que|est ce qu] (ca|mon pc|le pc|mon ordi|l ordi|mon ordinateur|l ordinateur|tout|il|c|mon pc il|le pc il) [est] (rame|lag|lague|laggue|lente|lent|rames|bug|bugue|souffle|chauffe|a la ramasse|tourne au ralenti) [autant|comme ca|en ce moment|a ce point]",
        "(ca|mon pc|le pc|mon ordi|l ordi|mon ordinateur|tout) [est] (rame|lag|lague|laggue|lent|tourne au ralenti) [trop|de fou|grave|a mort|beaucoup|encore|vraiment] [pourquoi]",
        "(qu est ce qui|qui|quelle appli|quelle application|c est quoi qui) [me] (prend|bouffe|mange|consomme|utilise|fait ramer|ralentit|fait lag|fait laguer) [toute|tout|autant de|le plus de|de] [ma|la|le|mon|l] (ram|memoire|processeur|cpu|gpu|carte graphique|pc|ordi|ordinateur|puissance)",
        "why (is|s) (my pc|my computer|my laptop|it|the pc|everything) [so|running so|being so] (slow|lagging|laggy|slowly) [right now|today]", "(what s|what is) (slowing down|slowing) (my pc|my computer|my laptop|everything) [down]", "(my pc|my computer|my laptop) is [so|really|very] (slow|lagging|laggy) [why]", "(what s|what is|which app is|who s) (using|eating|eating up|taking|hogging) [all|so much|up|most of] [my|the|of my] (memory|ram|cpu|processor|gpu)",
    ]);
    add(Usage, &[
        "[c est quoi|donne|montre|dis] [moi] (l etat du pc|l etat de mon pc|l etat de l ordinateur|l etat du systeme)", "mon pc (va bien|tourne bien)",
        "(combien de|j ai combien de|il reste combien de|il me reste combien de|j utilise combien de) (ram|memoire|memoire vive) [est ce que] [j utilise|il me reste|il reste|est utilisee|je consomme|j ai de libre|utilisee]",
        "how much (ram|memory) (am i using|is being used|do i have left|is left|is used|is free)", "(how s|how is) my (pc|computer|laptop) [doing|running]", "(show me|check) (my pc|the pc|my computer) status",
        "(ma|la) (ram|memoire|carte graphique) (est|en est) (a combien|ou)", "(le|mon) (processeur|cpu|gpu) (est|en est) (a combien|ou)",
    ]);
    add(GameMode, &[
        "(prepare|libere) [moi] (le pc|mon pc|l ordi|de la ram|de la memoire) (pour jouer|pour le jeu|pour mon jeu|pour un jeu|pour que je joue)",
        "(turn on|start|activate|enable|switch to|go into) (game mode|gaming mode)", "(get|make) (my pc|my computer|the pc) ready (for gaming|to play|to game|for a game|for my game)", "(free up|clear) [some|my] (ram|memory) [for gaming|for my game|to play]", "close (everything|all the apps|whatever) i (don t need|m not using|am not using|don t use)",
        "je vais jouer (ferme|vire|coupe) (tout|le reste|tout le reste|ce qui sert a rien|ce qui ne sert a rien|les applis inutiles)",
        "ferme (ce qui sert a rien|ce qui ne sert a rien|les applis inutiles|les applications inutiles|tout ce qui sert a rien|tout ce qui ne sert a rien) [pour jouer|pour que je joue]",
    ]);
    add(Untile, &[
        "put (the|my|all the|all my) windows back [where they were|how they were|like before]", "put (everything|it all) back [where it was|how it was|like before|like it was]", "(exit|leave|undo|turn off|stop) [the] split screen",
        "(remets|remettre|remet|range|replace) [moi] [tout|toutes|les fenetres|mes fenetres|l ecran|tes fenetres] comme (avant|c etait) [comme c etait avant|avant] [en plein ecran] [et tout]",
        "(tout remettre|tout remets) (comme avant|comme c etait|a leur place|a sa place) [comme c etait avant|avant] [en plein ecran] [et tout]",
        "(remets|remettre|remet) [moi] (tout|toutes les fenetres|les fenetres|les 4 fenetres) en plein ecran [comme avant|et tout]",
        "(remets|remet|range|replace) [moi] [tout|les fenetres|mes fenetres|l ecran|tes fenetres] (comme avant|a leur place|comme c etait)",
        "(annule|enleve|quitte|arrete) (la vue|l ecran) en (2|3|4|deux|trois|quatre)", "(enleve|arrete|quitte) (le cote a cote|l ecran partage)",
    ]);
    add(Alerts(false), &[
        "(stop|quit) (telling me|notifying me|alerting me|warning me) about [my] downloads", "(turn off|disable|mute) [the] download (alerts|notifications)", "don t (tell|notify|alert) me about downloads [anymore]",
        "(coupe|arrete|desactive|enleve|stoppe|eteins) (les|tes|toutes les) (alertes|alerte) [de telechargement|de telechargements|des telechargements|sur les telechargements]",
        "(ne me previens plus|me previens plus|arrete de me prevenir) [pour les telechargements|des telechargements|quand un telechargement est fini|quand c est telecharge]",
    ]);
    add(Alerts(true), &[
        "(tell me|let me know|notify me|warn me|alert me|ping me) (when|once|as soon as) (my|the|a) download (is|s) (done|finished|complete|over|ready)", "(tell me|let me know|notify me|alert me|ping me) (when|once|as soon as) (my|the|a) download (finishes|completes|ends)", "(turn on|enable) [the] download (alerts|notifications)",
        "(remets|remet|reactive|active|rallume|allume) (les|tes) (alertes|alerte) [de telechargement|de telechargements|des telechargements]",
        "(previens moi|previens|avertis moi|dis le moi|tu me previens|alerte moi) (quand|des que|une fois que) (c est telecharge|c est fini de telecharger|ca a fini de telecharger|le telechargement est fini|le telechargement est termine|mon telechargement est fini|mon telechargement est termine|un telechargement est fini|les telechargements sont finis|mes telechargements sont finis)",
    ]);
    add(Discord, &[
        "(previens moi|previens|avertis moi|tu me previens|alerte moi) (quand|des que|si) (j ai|je recois|on m envoie|il y a|quelqu un m envoie) (un message|des messages|une notification|une notif|un mp) [sur|de] [discord]",
    ]);
    add(Downloads, &[
        "(is|has) (my|the) download (done|finished|complete|over|ready) [yet]", "how (s|is) (my|the) download (going|doing|coming along)", "how are my downloads [doing|going]", "(did|has) (my|the) download (finish|finished) [yet]",
        "(ou en est|ou en sont) (le|mon|mes|les) (telechargement|telechargements)", "(le|mon) telechargement (est fini|est termine|en est ou|il en est ou)",
        "est ce que (le|mon) telechargement est (fini|termine)", "(c est|ca y est c est) (telecharge|fini de telecharger)",
    ]);
    add(Journal(true), &[
        "(note|garde|enregistre|retiens) (les phrases|ce) que tu (comprends mal|comprends pas|entends mal|rates)", "(active|allume|lance|demarre) (le journal|le journal des phrases ratees|le journal de voix|le journal vocal)", "turn on the journal", "turn the journal on",
    ]);
    add(Journal(false), &["turn off the journal", "turn the journal off",
        "(desactive|arrete|coupe|eteins) (le journal|le journal des phrases ratees|le journal de voix|le journal vocal)", "arrete de noter (les phrases|ce) que tu (comprends mal|comprends pas|entends mal|rates)",
    ]);
    add(ShowJournal, &["(show|open) [me] the journal", "(montre|ouvre|affiche|lis) [moi] (le journal|le journal des phrases ratees|le journal de voix|le journal vocal|les phrases ratees)"]);
    add(EraseJournal, &["(erase|clear|delete) the journal", "(efface|supprime|vide|nettoie) (le journal|le journal des phrases ratees|le journal de voix|le journal vocal|les phrases ratees)"]);
    add(Misheard, &["you misunderstood [me]", "you misheard [me]", "that s not what i said", "(tu as|t as) mal (entendu|compris)", "(c est pas|ce n est pas) ce que j ai dit", "j ai pas dit ca", "je n ai pas dit ca", "note que tu as mal (compris|entendu)"]);
    out
});

pub(super) fn exact(words: &[&str]) -> Option<Daily> {
    if words.len() > 16 { return None; }
    if let Some((_, d)) = ALL.iter().find(|(p, _)| p.is(words)) { return Some(d.clone()); }
    // Les commandes de lecture que Sky connaît déjà : pause, lecture, suivant, précédent.
    Some(Media(match crate::french::command(&words.join(" ")).or_else(|| crate::english::command(&words.join(" ")))?.as_str() {
        "pause" => Move::Pause,
        "play" => Move::Play,
        "next track" => Move::Next,
        "previous track" => Move::Previous,
        _ => return None,
    }))
}

pub(super) fn starts(words: &[&str]) -> bool {
    words.len() >= 2 && ALL.iter().any(|(p, _)| { let (end, more) = p.walk(words); more || end == Some(words.len()) })
}
