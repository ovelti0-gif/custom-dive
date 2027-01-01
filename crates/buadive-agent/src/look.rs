//! Il change sa propre apparence, à la demande : l'IA écrit un style (des données), le programme le vérifie, le montre et l'applique.
use anyhow::{bail, ensure, Context, Result};
use buadive_core::config::AnswerStyle;
use buadive_core::persona::say;
use buadive_core::sayf;
use buadive_core::style::{self, heard::Said, store, Look};
use parking_lot::Mutex;
use serde_json::Value;

static TRIED: Mutex<Vec<Look>> = Mutex::new(Vec::new());

fn now(base: AnswerStyle) -> Look { style::chosen().unwrap_or_else(|| Look::of(base)) }
fn sample() { buadive_cursor::show_caption(say("Voilà à quoi ressembleront mes **réponses**.", "Here is what my **answers** will look like."), std::time::Duration::from_secs(6)); }
fn made(base: &Look, change: &Value, n: usize) -> Result<Look> {
    let look = base.with(change).map_err(|e| anyhow::anyhow!("style {n} refused: {e}"))?;
    ensure!(look.bubble.font.is_empty() || buadive_cursor::typography::named(&look.bubble.font).is_some(), "style {n} refused: the font \"{}\" is not installed on this PC. Use another one, or \"\" for the usual font", look.bubble.font);
    Ok(look)
}
/// Applique, retient l'ancienne, montre un exemple.
fn wear(look: Option<Look>) -> bool {
    if look.as_ref().is_some_and(|l| l.bubble.place.is_some()) { buadive_cursor::forget_place(); }
    let saved = store::put(look);
    style::heard::changed();
    sample();
    saved
}

/// Outil `style`.
pub fn tool(args: &Value, base: AnswerStyle) -> Result<String> {
    let base = now(base);
    match args["action"].as_str().unwrap_or("") {
        "propose" => {
            let all = args["styles"].as_array().context("propose needs styles: 2 or 3 of them")?;
            ensure!((1..=3).contains(&all.len()), "propose 2 or 3 styles, not {}", all.len());
            let looks: Vec<Look> = all.iter().enumerate().map(|(i, c)| made(&base, c, i + 1)).collect::<Result<_>>()?;
            for l in &looks { possible(&base, l)?; }
            ensure!(buadive_cursor::show_tries(looks.clone(), say("Voilà à quoi ressembleront mes **réponses**, avec un mot ==important== et un [lien](https://exemple.fr).", "Here is what my **answers** will look like, with one ==important== word and a [link](https://example.com).").into()), "the styles could not be shown here. Use action apply with the best one instead");
            style::heard::trying(Some(looks.len()));
            let n = looks.len();
            *TRIED.lock() = looks;
            Ok(format!("{n} numbered styles are on screen. Finish now: done with one short question asking which one, or what to change. The user answers by number or in words."))
        }
        "apply" => {
            let look = made(&base, &args["change"], 1)?;
            possible(&base, &look)?;
            ensure!(look != base, "this changes nothing: the look is already like that");
            clear();
            Ok(if wear(Some(look)) { "Applied, an example is on screen. Finish with one short sentence; the user can say \"reviens comme avant\"." } else { "Applied for now, but it could not be saved. Say so in one short sentence." }.into())
        }
        other => bail!("unknown style action '{other}': use propose or apply"),
    }
}
/// Ailleurs que sous Windows, les réponses n'ont pas encore cette bulle : le dire plutôt que faire semblant.
fn possible(from: &Look, to: &Look) -> Result<()> {
    ensure!(cfg!(windows) || from.bubble == to.bubble, "the answer bubble can only be restyled on Windows for now; here only notch, cursor and marks can change. Say so in one short sentence");
    Ok(())
}
fn clear() { buadive_cursor::hide_tries(); style::heard::trying(None); TRIED.lock().clear(); }

pub fn said(s: Said) -> String {
    let done = |ok: bool, t: String| if ok { t } else { t + say(" Mais je n'ai pas pu l'enregistrer.", " But I couldn't save it.") };
    match s {
        Said::Pick(n) => { let l = TRIED.lock().get(n - 1).cloned(); clear(); match l { Some(l) => { let name = l.name.clone(); done(wear(Some(l)), sayf!("OK, je garde « {name} ».", "OK, keeping \"{name}\".")) } None => say("Je n'ai plus ces essais.", "I no longer have those.").into() } }
        Said::NoneOfThem => { clear(); say("OK, je ne change rien.", "OK, I'm not changing anything.").into() }
        Said::Back => match store::back() { Some(_) => { style::heard::changed(); sample(); say("Voilà, comme avant.", "There, like before.").into() } None => say("Je n'ai pas d'apparence précédente.", "I have no previous look.").into() },
        Said::Yesterday => match store::yesterday() { Some(l) => done(wear(l), say("Voilà, celle d'hier.", "There, yesterday's look.").into()), None => say("Je n'ai rien d'hier : l'apparence n'a pas changé.", "I have nothing from yesterday: the look hasn't changed.").into() },
        Said::Original => done(wear(None), say("Apparence d'origine remise.", "Original look restored.").into()),
        Said::Keep(name) => if store::keep(&name) { sayf!("Gardé sous le nom « {name} ». Dis « mets le style {name} ».", "Saved as \"{name}\". Say \"use the style {name}\".") } else { say("Je n'ai pas réussi à le garder.", "I couldn't save it.").into() },
        Said::Use(name) => match store::find(&name) { Some(l) => done(wear(Some(l)), sayf!("Style « {name} » remis.", "Style \"{name}\" is back.")), None => sayf!("Je n'ai pas de style « {name} ».", "I have no style \"{name}\".") },
        Said::List => { let n = store::names(); if n.is_empty() { say("Aucun style gardé.", "No saved style.").into() } else { n.join("\n") } }
    }
}

/// Parle-t-il de l'allure de l'assistant lui-même ?
pub fn wanted(goal: &str) -> bool {
    let g = buadive_core::french::fold(goal).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let g = format!(" {g} ");
    style::heard::trying_now() || ["ta bulle", "tes bulles", "la bulle", "ton apparence", "ton style", "tes styles", "ton look", "ta police", "tes couleurs", "ta couleur", "ton encoche", "l encoche", "ton curseur", "ta fleche", "tes reponses en", "ton design", "tes marques", "ton ecriture", "ecris plus gros", "ecris plus petit", "change de tete", "your bubble", "your look", "your style", "your font", "your colors", "your colours", "your cursor", "your notch", "the notch", "your appearance", "the bubble", "how you look"].iter().any(|w| g.contains(&format!(" {w} ")))
}
/// Consignes et style actuel : seulement quand il en parle.
pub fn guide(base: AnswerStyle) -> String {
    let now = serde_json::to_string(&now(base)).unwrap_or_default();
    format!(r##"[GUIDE: YOUR OWN LOOK] You can restyle yourself with the tool style. A style is data only. Current look:
{now}
- A precise wish ("rounder", "bigger text", "in green"): style {{"action":"apply","change":{{"bubble":{{"radius":30}}}}}}. Put ONLY what they asked for; everything else stays.
- A vague wish ("I don't like your bubble", "something retro", "suggest others"): style {{"action":"propose","styles":[{{"name":"...","bubble":{{...}}}}, ...]}} with 3 really different ideas, each complete and coherent (background, text, border, shadow, corners, font, arrival), named in 1 to 3 words in their language. Not three shades of the same thing.
- They point at a try and want it changed: propose again with that one corrected.
Values: bubble.back halo|plate|strips; fill [top,bottom] "#RRGGBB"; opacity 0.88-1; radius 0-40; corner round|cut; border, border_width 0-4, border_opacity [top,bottom] 0-1; shadow (a bright one is a glow), shadow_opacity 0-0.8, shadow_size 0-28, shadow_drop -10 to 12; texture none|lines|grid|dots, texture_opacity 0-0.14; text, strong, accent; marker (light); font = an installed family or ""; size 14-30; bold; line 1.2-1.9; padding [sides,top]; width 320-820; arrive rise|drop|slide|fade|type|none, arrive_ms 0-320; place null|top|center|bottom|left|right. notch: a dark color. cursor: [tip,middle,tail]. marks: color of what you point at.
Text must stay readable: a refused style says why, fix it and retry. The stop message, permission requests, limits and journal have no style. You cannot restyle the settings window: say so if asked. Never write code for this."##)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn a_style_is_checked_before_it_is_worn() {
        let base = Look::of(AnswerStyle::Glass);
        assert!(made(&base, &json!({"bubble": {"font": "Police Inconnue"}}), 2).unwrap_err().to_string().contains("not installed"));
        assert!(made(&base, &json!({"bubble": {"text": "#111111"}}), 1).unwrap_err().to_string().contains("contrast"));
        assert!(tool(&json!({"action": "run", "code": "x"}), AnswerStyle::Glass).is_err());
        assert!(guide(AnswerStyle::Glass).contains("\"radius\":20.0"));
    }
    #[test]
    fn the_guide_comes_only_when_he_talks_about_its_look() {
        for t in ["J'aime pas ta bulle, change-la", "Mets ton curseur en vert", "Change your look"] { assert!(wanted(t), "{t}"); }
        for t in ["Dessine une bulle", "Ouvre Paint", "Change la police du document"] { assert!(!wanted(t), "{t}"); }
    }
}
