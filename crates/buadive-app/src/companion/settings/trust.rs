//! Ce qu'il a le droit de faire : niveau d'autonomie, autorisations retenues, interdits, et le journal de ce qu'il a fait.
use super::super::*;
use buadive_core::{mission, replies, trust, zones};

fn label(s: &str) -> El { text(tr(s)).font(inter_style(13.0, 500.0).lh(16.0)).color(text_primary()) }
fn hint(s: &str) -> El { text(tr(s)).font(inter_style(11.5, 400.0).lh(15.0)).color(text_dim()).wrap() }
fn words(a: &str, b: &str) -> El { col().grow(1.).shrink().min_w(0.).gap(2.).child(label(a)).child(hint(b)) }
/// Un nom choisi par l'utilisateur : jamais traduit.
fn named(s: &str) -> El { rune::text(s.to_string()).font(inter_style(12.5, 400.0).lh(16.0)).color(text_primary()) }

/// Une ligne de liste avec son bouton « Retirer ».
fn entry(k: &Kit, name: &str, id: String, remove: impl Fn(&mut CompanionState) + 'static) -> El {
    row().w_full().items_center().justify_between().gap(12.).child(col().grow(1.).shrink().min_w(0.).child(named(name)))
        .child(Button::new(tr("Remove")).variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(remove).build(k).key(id))
}

pub(super) fn trust_settings(s: &CompanionState, k: &Kit) -> El {
    const LEVELS: [trust::Level; 3] = [trust::Level::Ask, trust::Level::Smart, trust::Level::Full];
    let level = s.cfg_snapshot.autonomy();
    let about = match level {
        trust::Level::Ask => "Asks before every message, form or deletion.",
        trust::Level::Smart => "Acts on its own. Asks the first time it sends something in an app, and remembers your answer.",
        trust::Level::Full => "Goes to the end of the mission, messages included, and tells you afterwards.",
    };
    // Les images et les essais ne lisent pas les vrais réglages de ce PC.
    let live = s.deps.is_some();
    let (grants, off) = if live { (trust::grants(), zones::all()) } else { (vec![], zones::Zones::default()) };
    let mut allowed = col().w_full().gap(8.).child(words("Allowed to send in", if grants.is_empty() { "No app yet. Choose \"Always\" when it asks." } else { "It no longer asks in these apps." }));
    for g in grants { let app = g.app.clone(); allowed = allowed.child(entry(k, &g.app, format!("grant-{}", g.app), move |_| { trust::revoke(&app); })); }
    let (rights, styles) = if live { (replies::rights(), replies::tones()) } else { (vec![], vec![]) };
    let mut stead = col().w_full().gap(8.).child(words("Replies in your place", "Off until you say \"always reply to Paul in my place on Discord\". Asks you about money, meetings, arguments and anything private."));
    for r in rights { let gone = r.clone(); stead = stead.child(entry(k, &r.said(), format!("reply-{}-{}", r.person, r.app), move |s| if let Err(e) = replies::forbid(Some(&gone)) { s.toast = Some(format!("Setting not saved: {e}")); })); }
    if !styles.is_empty() { stead = stead.child(hint("How you write to each person. Numbers and habits only, never your messages.")); }
    for (who, t) in styles { let gone = who.clone(); stead = stead.child(entry(k, &format!("{who} : {}", t.shown()), format!("style-{who}"), move |s| if let Err(e) = replies::forget_tone(Some(&gone)) { s.toast = Some(format!("Setting not saved: {e}")); })); }
    let mut limits = col().w_full().gap(8.).child(words("Off limits", "Folders and apps it can never open, read or click in. You can also say \"never go in my Work folder\"."));
    for (i, (name, folder)) in off.dossiers.iter().map(|d| (d.clone(), true)).chain(off.applis.iter().map(|a| (a.clone(), false))).enumerate() {
        let gone = name.clone();
        limits = limits.child(entry(k, &name, format!("limit-{i}"), move |s| {
            if let Err(e) = zones::change(|z| if folder { z.dossiers.retain(|d| *d != gone) } else { z.applis.retain(|a| *a != gone) }) { s.toast = Some(format!("Setting not saved: {e}")); }
        }));
    }
    let add = |folder: bool| move |s: &mut CompanionState| {
        let what = std::mem::replace(&mut s.limit_edit, TextEdit::new("")).text.trim().to_string();
        if what.is_empty() { return; }
        if let Err(e) = zones::change(|z| if folder { z.dossiers.push(what) } else { z.applis.push(what) }) { s.toast = Some(format!("Setting not saved: {e}")); }
    };
    limits = limits.child(row().w_full().items_center().gap(8.)
        .child(col().grow(1.).shrink().min_w(0.).child(TextInput::new(&s.limit_edit).width(None).on_edit(|s: &mut CompanionState| &mut s.limit_edit).label(tr("Folder or app name")).build(k).key("limit-name")))
        .child(Button::new(tr("Add folder")).variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(add(true)).build(k).key("limit-folder"))
        .child(Button::new(tr("Add app")).variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(add(false)).build(k).key("limit-app")));
    let mut book = col().w_full().gap(8.).child(row().w_full().items_center().justify_between().gap(12.)
        .child(words("Action journal", "What it did, where, and which files. Stays on this PC. Never the content of your messages."))
        .child(Button::new(tr("Erase")).variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(|s: &mut CompanionState| { s.toast = Some(if mission::erase_journal() { "Journal erased" } else { "The journal could not be erased" }.into()); }).build(k).key("btn-erase-journal")));
    for m in (if live { mission::journal_seen() } else { vec![] }).iter().rev().take(8) {
        let when = chrono::DateTime::from_timestamp(m.began, 0).map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default();
        book = book.child(col().w_full().gap(1.).child(named(&format!("{when} · {}", m.goal))).child(rune::text(mission::say_touched(m, None)).font(inter_style(11.5, 400.0).lh(15.0)).color(text_dim()).wrap()));
    }
    section_card("Autonomy and limits", col().w_full().gap(16.)
        .child(col().w_full().gap(8.).child(words("Autonomy", about))
            .child(SegmentedControl::new(&choices(&["Ask first", "Smart", "Full"]), LEVELS.iter().position(|l| *l == level)).key("seg-autonomy").fit()
                .on_pick(|s: &mut CompanionState, i: usize, _| { s.cfg_snapshot.set_autonomy(LEVELS[i]); s.commit_config(true); }).build(k))
            .child(hint("Paying, deleting for good, passwords and contracts always need your yes.")))
        .child(allowed).child(stead)
        .children(cfg!(windows).then(|| col().w_full().gap(8.).child(words("Background watching", "Tells you when ChatGPT, Claude or Gemini has replied, or an install has ended, while you do something else. Never reads mail, messages, banks or private windows."))
            .child(SegmentedControl::new(&choices(&["Turned on", "Turned off"]), Some(usize::from(!(live && buadive_agent::background::on())))).key("seg-background").fit()
                .on_pick(|s: &mut CompanionState, i: usize, _| { if !buadive_agent::background::turn(i == 0) { s.toast = Some(format!("Setting not saved: {}", "surveillance.json")); } }).build(k))))
        .child(limits).child(book))
}
