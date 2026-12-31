//! Petites phrases à trous : « pourquoi [est ce que] (ca|mon pc) (rame|lag) ».
//! `[x]` est facultatif, `(a|b)` au choix. La phrase entière doit correspondre : rien n'est deviné.

struct Part { choices: Vec<Vec<&'static str>>, optional: bool }
pub struct Pattern(Vec<Part>);

impl Pattern {
    pub fn new(text: &'static str) -> Self {
        let mut parts = Vec::new();
        let mut rest = text.trim_start();
        while let Some(first) = rest.chars().next() {
            let (body, optional, used) = match first {
                '(' | '[' => {
                    let end = rest.find(if first == '(' { ')' } else { ']' }).expect("groupe fermé");
                    (&rest[1..end], first == '[', end + 1)
                }
                _ => {
                    let end = rest.find(' ').unwrap_or(rest.len());
                    (&rest[..end], false, end)
                }
            };
            parts.push(Part { choices: body.split('|').map(|c| c.split_whitespace().collect()).collect(), optional });
            rest = rest[used..].trim_start();
        }
        Self(parts)
    }

    /// Nombre de mots couverts depuis le début, et si la phrase s'arrête au milieu du modèle.
    pub fn walk(&self, words: &[&str]) -> (Option<usize>, bool) { walk(&self.0, words, 0) }
    pub fn is(&self, words: &[&str]) -> bool { self.walk(words).0 == Some(words.len()) }
}

fn walk(parts: &[Part], words: &[&str], at: usize) -> (Option<usize>, bool) {
    let Some((part, next)) = parts.split_first() else { return (Some(at), false) };
    let (mut end, mut open) = if part.optional { walk(next, words, at) } else { (None, false) };
    for choice in &part.choices {
        let left = &words[at..];
        if left.len() >= choice.len() {
            if left.iter().zip(choice).all(|(w, c)| w == c) {
                let (e, o) = walk(next, words, at + choice.len());
                end = end.max(e);
                open |= o;
            }
        } else if left.iter().zip(choice).enumerate().all(|(i, (w, c))| w == c || (i + 1 == left.len() && c.starts_with(w))) {
            // La parole s'arrête ici : la suite peut encore arriver.
            open = true;
        }
    }
    // Dernier mot à moitié entendu.
    if let [last] = &words[at..] {
        open |= part.choices.iter().any(|c| c[0].len() > last.len() && c[0].starts_with(last));
    }
    (end, open)
}

#[test]
fn patterns_match_whole_sentences_and_know_when_more_may_come() {
    let p = Pattern::new("pourquoi [est ce que] (ca|mon pc) (rame|lag) [autant]");
    let w = |s: &'static str| s.split(' ').collect::<Vec<_>>();
    for yes in ["pourquoi ca rame", "pourquoi est ce que mon pc lag autant"] { assert!(p.is(&w(yes)), "{yes}"); }
    for no in ["pourquoi", "pourquoi ca rame ici", "ca rame"] { assert!(!p.is(&w(no)), "{no}"); }
    for more in ["pourquoi", "pourquoi mon", "pourquoi est", "pourquoi ca ra"] { assert!(p.walk(&w(more)).1, "{more}"); }
    assert!(!p.walk(&w("pourquoi le ciel")).1);
}
