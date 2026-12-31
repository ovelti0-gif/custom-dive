//! Le texte d'une réponse, tel que le modèle l'écrit (Markdown léger), découpé en blocs à dessiner.
//! Aucun signe de mise en forme ne doit rester visible, même quand le texte arrive encore.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style { pub bold: bool, pub code: bool, pub mark: bool, pub link: Option<u16> }

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub style: Style,
    /// Pas d'espace avant : suite du mot précédent (« **gras**, »).
    pub joined: bool,
    /// Une espace, mais jamais de retour à la ligne avant (« 20 % », « quoi ? »).
    pub glued: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Text { words: Vec<Word>, kind: Kind },
    Code(Vec<String>),
    Table { rows: Vec<Vec<Vec<Word>>>, header: bool },
    Rule,
    Gap,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Kind { Body, Heading, Bullet(u8), Number(String, u8), Quote }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc { pub blocks: Vec<Block>, pub links: Vec<String> }

/// Sans police d'emojis, un emoji devient un carré vide et fait charger de grosses polices : on l'enlève.
fn drawable(c: char) -> bool {
    !matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x26FF | 0x2700..=0x27BF | 0xFE00..=0xFE0F | 0x200B..=0x200D | 0x20E3 | 0xE0000..=0xE007F | 0x2B00..=0x2BFF | 0xFEFF)
}

fn clean(raw: &str) -> String {
    let raw = raw.replace("\r\n", "\n").replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n")
        .replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").replace('\t', "    ");
    raw.chars().map(|c| match c { '✅' | '✔' => '✓', '❌' | '✖' => '✗', '➜' | '➡' => '→', c => c }).filter(|&c| matches!(c, '✓' | '✗') || drawable(c)).collect()
}

/// Un texte qui arrive encore : on cache ce qui n'est pas fini (lien, ligne de tableau, titre vide).
fn settled(text: &str) -> &str {
    // « == » ou « ** » en fin de texte : on ne sait pas encore ce qu'ils ouvrent.
    let text = text.trim_end_matches(['=', '*', '_', '`', '~']);
    let line = text.rfind('\n').map_or(0, |i| i + 1);
    let last = &text[line..];
    let start = last.trim_start();
    if start.starts_with('|') { return &text[..line]; }
    if !start.is_empty() && start.chars().all(|c| matches!(c, '#' | '-' | '*' | '=' | '`' | '>' | '.' | ')') || c.is_ascii_digit() || c == ' ') && start.len() < 6 { return &text[..line]; }
    if let Some(open) = last.rfind('[') && !last[open..].contains(')') && last.len() - open < 240 { return text[..line + open].trim_end(); }
    text
}

pub fn parse(raw: &str, complete: bool) -> Doc {
    let text = clean(raw);
    let text = if complete { text.as_str() } else { settled(&text) };
    let mut doc = Doc::default();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let start = line.trim_start();
        let level = ((line.len() - start.len()) / 2).min(2) as u8;
        let start = start.trim_end();
        if start.is_empty() {
            if !matches!(doc.blocks.last(), None | Some(Block::Gap)) { doc.blocks.push(Block::Gap); }
        } else if start.starts_with("```") {
            let mut code = Vec::new();
            for l in lines.by_ref() { if l.trim_start().starts_with("```") { break; } code.push(l.trim_end().to_owned()); }
            if !code.is_empty() { doc.blocks.push(Block::Code(code)); }
        } else if start.starts_with('|') && start.len() > 1 {
            let mut rows = vec![start.to_owned()];
            while let Some(l) = lines.next_if(|l| l.trim_start().starts_with('|')) { rows.push(l.trim().to_owned()); }
            let is_rule = |r: &str| r.contains('-') && r.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
            let header = rows.get(1).is_some_and(|r| is_rule(r));
            let rows: Vec<Vec<Vec<Word>>> = rows.iter().filter(|r| !is_rule(r)).map(|r| cells(r).iter().map(|c| words(c, &mut doc.links)).collect()).collect();
            if !rows.is_empty() { doc.blocks.push(Block::Table { rows, header }); }
        } else if start.len() >= 3 && start.chars().all(|c| matches!(c, '-' | '*' | '_' | ' ')) {
            doc.blocks.push(Block::Rule);
        } else {
            let (kind, rest) = kind(start, level);
            let words = words(rest, &mut doc.links);
            if !words.is_empty() { doc.blocks.push(Block::Text { words, kind }); }
        }
    }
    while matches!(doc.blocks.last(), Some(Block::Gap | Block::Rule)) { doc.blocks.pop(); }
    doc
}

fn cells(row: &str) -> Vec<String> {
    let row = row.trim().trim_start_matches('|');
    let row = row.strip_suffix('|').unwrap_or(row);
    row.split('|').map(|c| c.trim().to_owned()).collect()
}

fn kind(line: &str, level: u8) -> (Kind, &str) {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && (line.len() == hashes || line[hashes..].starts_with(' ')) { return (Kind::Heading, line[hashes..].trim().trim_end_matches('#').trim_end()); }
    for bullet in ["- ", "* ", "+ ", "• ", "– ", "· "] { if let Some(rest) = line.strip_prefix(bullet) { return (Kind::Bullet(level), rest.trim_start()); } }
    if let Some(rest) = line.strip_prefix('>') { return (Kind::Quote, rest.trim_start()); }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=2).contains(&digits) && let Some(rest) = line[digits..].strip_prefix(". ").or_else(|| line[digits..].strip_prefix(") ")) { return (Kind::Number(line[..digits].to_owned(), level), rest.trim_start()); }
    (Kind::Body, line)
}

/// « https://www.exemple.fr/un/long/chemin » devient « exemple.fr/un… » ; le clic garde l'adresse entière.
pub fn short_url(url: &str) -> String {
    let bare = url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_end_matches('/');
    if bare.chars().count() <= 34 { return bare.to_owned(); }
    let host = bare.split('/').next().unwrap_or(bare);
    let room = 33usize.saturating_sub(host.chars().count());
    if room < 6 { return bare.chars().take(33).chain(['…']).collect(); }
    bare.chars().take(host.chars().count() + room).chain(['…']).collect()
}

fn words(line: &str, links: &mut Vec<String>) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut style = Style::default();
    let mut token = String::new();
    // Vrai si aucun espace n'a été lu depuis le dernier mot.
    let mut touching = false;
    fn flush(out: &mut Vec<Word>, token: &mut String, style: &Style, touching: &mut bool) {
        if token.is_empty() { return; }
        let mut text = std::mem::take(token);
        // L'apostrophe des livres : « c’est ».
        if !style.code && style.link.is_none() && text.contains('\'') {
            let all: Vec<char> = text.chars().collect();
            text = all.iter().enumerate().map(|(i, c)| if *c == '\'' && i > 0 && all[i - 1].is_alphabetic() { '’' } else { *c }).collect();
        }
        let first = text.chars().next().unwrap_or(' ');
        let joined = *touching && !out.is_empty();
        let small = text.chars().count() <= 2 && text.chars().all(|c| matches!(c, ':' | ';' | '!' | '?' | '»' | '%' | '€' | '$' | '°' | '…'));
        let after_quote = out.last().is_some_and(|w| w.text == "«");
        let number = first.is_ascii_digit() && text.len() >= 3 && text.as_bytes()[..3].iter().all(u8::is_ascii_digit) && out.last().is_some_and(|w| w.text.len() <= 3 && w.text.bytes().all(|b| b.is_ascii_digit()));
        out.push(Word { text, style: style.clone(), joined, glued: small || after_quote || number });
        *touching = true;
    }
    let chars: Vec<char> = line.chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let mut i = 0;
    while let Some(c) = at(i) {
        let before = i.checked_sub(1).and_then(at);
        if c == '`' {
            let ticks = chars[i..].iter().take_while(|c| **c == '`').count();
            flush(&mut out, &mut token, &style, &mut touching);
            style.code = !style.code;
            i += ticks;
            continue;
        }
        if style.code && c != ' ' { token.push(c); i += 1; continue; }
        let opens = |n: usize| at(i + n).is_some_and(|c| !c.is_whitespace());
        let closes = before.is_some_and(|c| !c.is_whitespace());
        if (c == '*' || c == '_') && at(i + 1) == Some(c) {
            flush(&mut out, &mut token, &style, &mut touching);
            // « ** » isolé ou en fin de texte : jamais montré.
            style.bold = !style.bold && opens(2);
            i += 2;
            continue;
        }
        if c == '=' && at(i + 1) == Some('=') && at(i + 2) != Some('=') && ((style.mark && closes) || (!style.mark && opens(2) && !closes_word(before))) {
            flush(&mut out, &mut token, &style, &mut touching);
            style.mark = !style.mark;
            i += 2;
            continue;
        }
        if c == '~' && at(i + 1) == Some('~') { i += 2; continue; }
        // Italique : la police n'en a pas, on garde les mots. « 5 * 3 » et « mon_fichier » restent.
        if c == '*' && (opens(1) || closes) && !(before.is_some_and(|c| c.is_ascii_digit()) && at(i + 1).is_some_and(|c| c.is_ascii_digit())) { i += 1; continue; }
        if c == '_' && ((!closes && opens(1)) || (closes && !at(i + 1).is_some_and(char::is_alphanumeric))) { i += 1; continue; }
        if c == '\\' && at(i + 1).is_some_and(|c| c.is_ascii_punctuation()) { token.push(chars[i + 1]); i += 2; continue; }
        let image = c == '!' && at(i + 1) == Some('[');
        if (c == '[' || image) && let Some((label, url, end)) = link(&chars, i + image as usize) {
            flush(&mut out, &mut token, &style, &mut touching);
            let id = links.len() as u16;
            links.push(url.clone());
            let label = if label.trim().is_empty() || label.starts_with("http") { short_url(&url) } else { label.replace(['*', '`'], "") };
            for w in label.split_whitespace() {
                token.push_str(w);
                flush(&mut out, &mut token, &Style { link: Some(id), ..style.clone() }, &mut touching);
                touching = false;
            }
            touching = true;
            i = end;
            continue;
        }
        if token.is_empty() && c == 'h' && starts(&chars, i, "http") && (starts(&chars, i, "https://") || starts(&chars, i, "http://")) {
            let mut end = i;
            while at(end).is_some_and(|c| !c.is_whitespace() && !matches!(c, '<' | '>' | '"' | '«' | '»' | '|')) { end += 1; }
            while end > i && matches!(chars[end - 1], '.' | ',' | ';' | ':' | '!' | '?' | '*' | '=') || end > i && chars[end - 1] == ')' && !chars[i..end].contains(&'(') { end -= 1; }
            let url: String = chars[i..end].iter().collect();
            token = short_url(&url);
            links.push(url);
            flush(&mut out, &mut token, &Style { link: Some(links.len() as u16 - 1), ..style.clone() }, &mut touching);
            i = end;
            continue;
        }
        if c.is_whitespace() {
            flush(&mut out, &mut token, &style, &mut touching);
            touching = false;
        } else { token.push(c); }
        i += 1;
    }
    flush(&mut out, &mut token, &style, &mut touching);
    out
}

fn closes_word(before: Option<char>) -> bool { before.is_some_and(char::is_alphanumeric) }
fn starts(chars: &[char], at: usize, with: &str) -> bool { with.chars().enumerate().all(|(n, c)| chars.get(at + n) == Some(&c)) }

fn link(chars: &[char], open: usize) -> Option<(String, String, usize)> {
    let close = open + chars[open..].iter().position(|c| *c == ']')?;
    if chars.get(close + 1) != Some(&'(') { return None; }
    let end = close + 1 + chars[close + 1..].iter().position(|c| *c == ')')?;
    let url: String = chars[close + 2..end].iter().collect::<String>().split_whitespace().next()?.to_owned();
    if !(url.starts_with("http://") || url.starts_with("https://")) { return None; }
    Some((chars[open + 1..close].iter().collect(), url, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(doc: &Doc) -> String {
        let line = |ws: &[Word]| ws.iter().enumerate().map(|(i, w)| if i == 0 || w.joined { w.text.clone() } else { format!(" {}", w.text) }).collect::<String>();
        doc.blocks.iter().map(|b| match b {
            Block::Text { words, .. } => line(words), Block::Code(l) => l.join("\n"), Block::Rule => "—".into(), Block::Gap => String::new(),
            Block::Table { rows, .. } => rows.iter().map(|r| r.iter().map(|c| line(c)).collect::<Vec<_>>().join(" / ")).collect::<Vec<_>>().join("\n"),
        }).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn no_formatting_sign_is_ever_visible() {
        let text = "## Bilan\n**12 480** vues, ==+8 %== : voir [ta chaîne](https://studio.youtube.com/channel/abc) ou https://www.example.com/un/chemin/vraiment/tres/long/encore\n\n- *premier* point\n1. `ouvre` le menu\n> cité\n---\nFin 🎉";
        let doc = parse(text, true);
        let seen = plain(&doc);
        for sign in ["**", "==", "##", "`", "](", "http", "🎉", "*"] { assert!(!seen.contains(sign), "{sign} dans {seen}"); }
        assert_eq!(doc.links.len(), 2);
        assert!(seen.contains("ta chaîne ou example.com/un/"), "{seen}");
        assert!(matches!(&doc.blocks[0], Block::Text { kind: Kind::Heading, .. }));
        // À chaque instant de l'arrivée, rien ne dépasse.
        for end in text.char_indices().map(|(i, _)| i) {
            let seen = plain(&parse(&text[..end], false));
            for sign in ["**", "==", "##", "`", "](", "["] { assert!(!seen.contains(sign), "{sign} pendant l'arrivée : {seen:?}"); }
        }
    }

    #[test]
    fn ordinary_signs_stay() {
        for text in ["5 * 3 = 15", "a == b", "mon_fichier_final.txt", "C# et F#", "tableau[0]", "1 < 2 & 3 > 2", "5*3"] { assert_eq!(plain(&parse(text, true)), text); }
    }

    #[test]
    fn tables_and_french_spacing() {
        let doc = parse("| Vidéo | Vues |\n|---|--:|\n| Pain maison | **5 210** |", true);
        let Block::Table { rows, header } = &doc.blocks[0] else { panic!("{doc:?}") };
        assert!(*header && rows.len() == 2 && rows[1][1][0].style.bold);
        assert!(plain(&parse("| Vidéo | Vu", false)).is_empty(), "une ligne de tableau attend d'être finie");
        let Block::Text { words, .. } = &parse("Tu as 20 % de plus, 1 234 vues : ça va ?", true).blocks[0] else { panic!() };
        let glued: Vec<&str> = words.iter().filter(|w| w.glued).map(|w| w.text.as_str()).collect();
        assert_eq!(glued, ["%", "234", ":", "?"]);
    }
}
