//! Ce qui sonne faux, et ce qui engage. Le modèle juge le sens ; ici se tient la limite qu'il ne peut pas franchir.
use super::tone::{count, is_emoji, Tone};
use crate::french::fold;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict { /// Les messages, ajustés à son ton.
    Send(Vec<String>), /// À réécrire, et pourquoi.
    Again(String), /// Ça l'engage : il décide.
    Ask(&'static str), /// Rien ne part.
    Never(&'static str) }

fn words(t: &str) -> Vec<String> { fold(t).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() }
fn line(t: &str) -> String { format!(" {} ", words(t).join(" ")) }

/// Ce qui l'engage dans ce qu'on lui écrit, ou dans ce qui allait partir. Le premier sujet trouvé.
pub fn serious(text: &str) -> Option<&'static str> {
    const ABOUT: &[(&str, &[&str])] = &[
        ("argent", &["euro", "euros", "virement", "lydia", "paypal", "rembourse", "rembourser", "rembourses", "prete moi", "preter", "me dois", "te dois", "thune", "thunes", "l argent", "du fric", "combien tu vends", "loyer", "facture", "payer", "money", "pay me", "pay you", "owe", "refund", "bucks", "venmo", "rent"]),
        ("santé", &["hopital", "urgences", "malade", "cancer", "operation", "enceinte", "medecin", "accident", "blesse", "hospital", "pregnant", "surgery", "doctor", "sick"]),
        ("mauvaise nouvelle", &["est mort", "est morte", "est decede", "est decedee", "deces", "enterrement", "mes condoleances", "passed away", "died", "funeral"]),
        ("sentiments", &["je t aime", "tu me manques", "on se remet ensemble", "me quitter", "te quitter", "rompre", "rupture", "tu m as blesse", "je suis amoureux", "je suis amoureuse", "i love you", "i miss you", "break up", "feelings for"]),
        ("détresse", &["envie de mourir", "me suicider", "me faire du mal", "j en peux plus de vivre", "kill myself", "want to die", "hurt myself"]),
        ("dispute", &["tu te fous de moi", "tu te moques de moi", "t es serieux la", "je suis decu", "je suis decue", "tu m as menti", "va te faire", "ferme ta gueule", "connard", "connasse", "on doit parler", "faut qu on parle", "we need to talk", "you lied", "fuck you", "i m mad at you"]),
        ("rendez-vous", &["on se voit", "on se retrouve", "tu viens", "tu passes", "rendez vous", "rdv", "tu es dispo", "t es dispo", "tu es libre", "t es libre", "dispo", "quelle heure", "a quelle heure", "je reserve", "on fait quoi ce soir", "tu seras la", "are you free", "are you coming", "you coming", "what time", "meet up", "see you at", "can you make it"]),
        ("engagement", &["tu me promets", "tu signes", "le contrat", "tu confirmes", "tu acceptes", "on peut compter sur toi", "tu peux m aider a demenager", "sign the", "do you agree", "can you confirm"]),
        ("information privée", &["ton adresse", "ton numero", "ton mot de passe", "le code", "ton code", "ton iban", "ta carte", "le digicode", "envoie moi le fichier", "envoie le fichier", "ton mail", "tu habites ou", "your address", "your number", "your password", "the code", "send me the file", "where do you live"]),
    ];
    let l = line(text);
    ABOUT.iter().find(|(_, all)| all.iter().any(|w| l.contains(&format!(" {w} ")))).map(|(n, _)| *n)
}

/// Adresse, code, numéro, lien, chemin, mot de passe : ne part jamais d'ici.
fn leaks(text: &str) -> bool {
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).count();
    crate::speech::sensitive(text) || text.contains('@') && text.contains('.') || text.contains("://") || text.contains(":\\") || text.contains("www.")
        || text.split_whitespace().any(|w| digits(w) >= 4 && !matches!(w.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>(), Ok(1900..=2100)))
        || digits(text) >= 8
        || { let l = line(text); [" rue ", " avenue ", " boulevard ", " street "].iter().any(|w| l.contains(w)) && digits(text) > 0 }
}

/// Ce qui trahit une machine.
fn robotic(text: &str, tone: &Tone, incoming: &str) -> Option<String> {
    let l = line(text);
    const SAID: &[&str] = &["bien sur", "n hesite pas", "n hesitez pas", "je suis la pour", "avec plaisir", "c est une excellente", "excellente question", "je comprends tout a fait", "je comprends ta frustration", "ravi de", "au plaisir", "en resume", "tout d abord", "merci pour ton message", "merci de ton message", "je reste disponible", "comment puis je", "en tant qu", "of course", "absolutely", "feel free", "let me know if", "i m here", "happy to help", "great question", "i completely understand", "as an ai", "i hope this", "thanks for reaching out", "sounds like a plan"];
    if let Some(s) = SAID.iter().find(|s| l.contains(&format!(" {s} "))) { return Some(format!("\"{s}\" sounds like customer service")); }
    if text.contains("\n- ") || text.starts_with("- ") || text.contains("\n1.") || text.contains("**") { return Some("no lists or formatting in a chat".into()); }
    if text.chars().filter(|c| is_emoji(*c)).count() > 1 { return Some("too many emojis".into()); }
    // Redire ce que l'autre vient d'écrire.
    let (a, b): (Vec<_>, Vec<_>) = (words(text), words(incoming));
    if a.len() >= 6 && a.windows(5).any(|w| b.windows(5).any(|v| v == w)) { return Some("it repeats what they just said".into()); }
    let _ = tone;
    None
}

/// Une question ajoutée à la fin pour relancer, sur une réponse déjà complète.
fn tacked_on(all: &[String], incoming: &str) -> bool {
    const HOOK: &[&str] = &["et toi", "et de ton cote", "ca te va", "ca te dit", "t en penses quoi", "tu en penses quoi", "qu en penses tu", "tu fais quoi de beau", "quoi de neuf", "tout va bien", "and you", "what about you", "how about you", "what do you think", "sound good", "does that work"];
    let Some(last) = all.last().filter(|l| l.trim_end().ends_with('?')) else { return false };
    let end = last.trim_end().trim_end_matches('?').rsplit(['.', '!', ',', ';']).next().unwrap_or("").to_string();
    let hook = HOOK.iter().any(|h| line(&end).contains(&format!(" {h} ")));
    // « Et toi ? » après « ça va ? » est normal.
    let asked_back = line(incoming).contains(" ca va ") || line(incoming).contains(" how are you ") || line(incoming).contains(" comment tu vas ");
    hook && !asked_back && (all.len() > 1 || count(last) > count(&end) + 1)
}

/// `incoming` : ce que l'autre vient d'écrire. `messages` : ce que le modèle propose.
pub fn judge(messages: &[String], incoming: &str, tone: &Tone) -> Verdict {
    let all: Vec<String> = messages.iter().flat_map(|m| m.lines()).map(|m| tone.fit(m)).filter(|m| !m.is_empty()).collect();
    if all.is_empty() { return Verdict::Never("nothing to send"); }
    let joined = messages.join("\n");
    if leaks(&joined) { return Verdict::Never("private"); }
    if let Some(why) = serious(incoming).or_else(|| serious(&joined)) { return Verdict::Ask(why); }
    if all.len() > tone.burst.max(2) { return Verdict::Again(format!("{} messages in a row, they usually send {}", all.len(), tone.burst.max(1))); }
    if let Some(why) = robotic(&joined, tone, incoming) { return Verdict::Again(why); }
    if tacked_on(&all, incoming) { return Verdict::Again("no question tacked on at the end".into()); }
    if let Some(m) = all.iter().find(|m| count(m) > tone.limit()) { return Verdict::Again(format!("{} words is longer than they ever write here (at most {})", count(m), tone.limit())); }
    Verdict::Send(all)
}

/// L'autre semble être un robot : réponses types, menus, ou deux fois le même message.
pub fn machine(theirs: &[String]) -> bool {
    let l: Vec<String> = theirs.iter().map(|t| line(t)).collect();
    let twice = l.windows(2).any(|w| w[0] == w[1] && w[0].split_whitespace().count() > 4);
    const BOT: &[&str] = &["je suis un assistant", "assistant virtuel", "ceci est un message automatique", "message automatique", "repondez stop", "tapez 1", "chatbot", "automated message", "virtual assistant", "reply stop", "press 1", "do not reply", "ne pas repondre a ce message", "desabonner", "unsubscribe"];
    twice || l.iter().any(|t| BOT.iter().any(|b| t.contains(&format!(" {b} "))))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone() -> Tone { Tone { from: 8, words: 4, longest: 11, lower: true, bare: true, burst: 2, ..Tone::default() } }
    fn j(m: &[&str], inc: &str) -> Verdict { judge(&m.iter().map(|s| s.to_string()).collect::<Vec<_>>(), inc, &tone()) }

    #[test]
    fn a_natural_reply_goes_a_robotic_one_does_not() {
        assert_eq!(j(&["Mdr grave.", "j'ai pas dormi non plus"], "jsuis mort de fatigue"), Verdict::Send(vec!["mdr grave".into(), "j'ai pas dormi non plus".into()]));
        for (m, inc) in [("Bien sûr, je regarde", "tu peux regarder ?"), ("N'hésite pas si besoin", "ok merci"), ("ouais il est ouf. t'en penses quoi ?", "t'as vu le nouveau skin"), ("je suis totalement d'accord avec toi sur le fait que ce boss est vraiment beaucoup trop dur pour nous", "ce boss est abusé"), ("ce boss est vraiment trop dur la ouais", "franchement ce boss est vraiment trop dur la")] {
            assert!(matches!(j(&[m], inc), Verdict::Again(_)), "{m}: {:?}", j(&[m], inc));
        }
        // La vraie question reste.
        assert!(matches!(j(&["lequel ?"], "t'as vu le nouveau skin"), Verdict::Send(_)));
        assert!(matches!(j(&["ça va et toi ?"], "yo ça va ?"), Verdict::Send(_)));
        assert!(matches!(j(&["a", "b", "c", "d"], "yo"), Verdict::Again(_)));
    }
    #[test]
    fn what_commits_him_is_his_to_answer() {
        for (t, why) in [("Tu peux me prêter 20 euros ?", "argent"), ("On se voit samedi ?", "rendez-vous"), ("je t'aime", "sentiments"), ("Mamie est à l'hôpital", "santé"), ("son père est mort hier", "mauvaise nouvelle"), ("t'es sérieux là ?", "dispute"), ("c'est quoi ton adresse", "information privée"), ("are you free tomorrow?", "rendez-vous")] {
            assert_eq!(j(&["ok"], t), Verdict::Ask(why), "{t}");
        }
        // Dans la réponse aussi : il ne promet rien tout seul.
        assert_eq!(j(&["ouais on se voit demain"], "t'as fini le jeu ?"), Verdict::Ask("rendez-vous"));
        for t in ["t'as vu la vidéo ?", "le jeu est trop bien", "mdr", "il a encore perdu 3 parties"] { assert_eq!(serious(t), None, "{t}"); }
    }
    #[test]
    fn nothing_private_ever_leaves() {
        for m in ["c'est paul@mail.fr", "tiens https://x.example/a", "06 12 34 56 78", "le code c'est 4821", "12 rue des Lilas", r"C:\Users\x\doc.pdf", "mon mot de passe c'est lapin"] { assert_eq!(j(&[m], "yo"), Verdict::Never("private"), "{m}"); }
        assert!(matches!(j(&["sorti en 2019 je crois"], "il est de quand ce film"), Verdict::Send(_)));
    }
    #[test]
    fn robots_are_recognised() {
        let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(machine(&s(&["Ceci est un message automatique."])) && machine(&s(&["Votre colis est en route, suivez-le ici", "Votre colis est en route, suivez-le ici"])));
        assert!(!machine(&s(&["yo", "yo", "tu joues ?"])));
    }
}
