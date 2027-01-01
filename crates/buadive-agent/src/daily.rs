//! Exécute les demandes du quotidien comprises sans Claude : routines, vraies fenêtres côte à côte...
//! Une routine ouvre ou ferme des applis et des pages. Elle ne peut rien faire d'autre.
use buadive_core::halt;
use buadive_core::sayf;
use crate::harness::AgentHarness;
use crate::tiles::{self, Target};
use crate::{alerts, gaming, perf, sound};
use buadive_core::daily::routines::{self, describe, Item, Routine, Routines};
use buadive_core::daily::learned::Learned;
use buadive_core::daily::top::{self, Top};
use buadive_core::daily::watching::Watching;
use buadive_core::daily::extras::Extra;
use buadive_core::daily::work::{self, Work};
use buadive_core::persona::say;
use buadive_core::sites::Sites;
use buadive_core::daily::{self, Daily, Said, Waiting};
use buadive_core::{AppConfig, SteerEvent, SteeringHub};
use crate::executor::ToolExecutor;
use parking_lot::RwLock;
use anyhow::{anyhow, ensure, Result};
use serde_json::Value;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Ce qui suit une demande : une phrase à afficher, rien à dire, ou la passer à Claude.
/// `Private` : à lire à l'écran, sans que Claude l'apprenne ensuite (noms de fichiers, phrases du journal).
pub enum Answer { Say(String), Private(String), Quiet, Claude(String) }
use Answer::*;

#[derive(Clone)]
pub struct Helper {
    harness: AgentHarness,
    config: Arc<RwLock<AppConfig>>,
}
/// Prévient la reconnaissance vocale : les noms à mieux reconnaître ont changé.
static WORDS: OnceLock<Box<dyn Fn(Vec<String>) + Send + Sync>> = OnceLock::new();

/// À appeler une fois au démarrage. Ne garde aucun fil occupé : tout attend une demande.
pub fn spawn(rt: &tokio::runtime::Handle, harness: AgentHarness, config: Arc<RwLock<AppConfig>>, words: impl Fn(Vec<String>) + Send + Sync + 'static) {
    let _ = WORDS.set(Box::new(words));
    let me = Helper { harness, config };
    me.take_older_rules();
    work::on_stop(crate::jobs::stop_all);
    crate::halting::install();
    refresh(&Routines::load());
    let choices = daily::Choices::load();
    daily::set_journal(choices.journal);
    me.alerts(choices.alertes);
    let (hub, cfg, excluded) = (me.harness.hub.clone(), me.config.clone(), me.config.clone());
    crate::background::start(crate::background::Ways {
        // Jamais par-dessus sa phrase, une réponse ou une action en cours, ni pendant un jeu.
        quiet: Box::new({ let hub = hub.clone(); move || !hub.task_active() && !hub.speaking() && !halt::frozen() && !buadive_cursor::game_running() }),
        show: Box::new(move |text| { work::shown(text); if cfg.read().shows_answers_on_screen() { buadive_cursor::show_caption(text, buadive_cursor::reading_time(text).max(Duration::from_secs(6))); } }),
        message: Box::new({ let hub = me.harness.hub.clone(); move |app: &str| {
            let ask = crate::as_him::request(&buadive_core::replies::Right { person: String::new(), app: app.into() });
            hub.send(SteerEvent::text_final(&ask, ask.split_whitespace().count()));
        } }),
        excluded: Box::new(move |program, title| excluded.read().is_app_excluded(program, title)),
    });
    let (side, handle) = (me.config.clone(), rt.clone());
    daily::talk::on_voice(move || { let cfg = side.read().clone(); handle.spawn(crate::aside::warm(cfg)); });
    let mut orders = me.harness.hub.subscribe_daily();
    rt.spawn(async move {
        loop {
            let said = match orders.recv().await {
                Ok(t) => t,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            let text = said.text;
            // Tout est figé en attendant : comprendre d'abord.
            if said.unsure {
                let me = me.clone();
                buadive_core::halt::spawn(async move { let cfg = me.config.read().clone(); buadive_core::persona::note_language(&text); crate::halting::meaning(&me.harness, cfg, &text).await });
                continue;
            }
            // Dit avant un arrêt : trop tard.
            if said.stops != halt::stops() { continue; }
            let Some(order) = daily::understand(&text) else {
                // Dit pendant une action, sans la changer : une petite réponse à côté.
                let me = me.clone();
                buadive_core::halt::spawn(async move { let cfg = me.config.read().clone(); buadive_core::persona::note_language(&text); crate::aside::hear(&me.harness, cfg, &text).await });
                continue;
            };
            // Dans l'ordre : « enlève le deuxième » suit « ouvre Discord ».
            if let Daily::Top(step) = &order { me.top(step).await; continue; }
            // Une phrase dictée après l'autre, même quand elles arrivent vite.
            if let Daily::Extra(Extra::Dictated(_) | Extra::Unsay | Extra::Dictate(_)) = &order {
                let Ok(right) = halt::open(said.stops) else { continue };
                if let Say(t) | Private(t) = halt::under(right, me.act(&text, order)).await { me.say(&t); }
                continue;
            }
            // Une question ne rouvre rien : elle se traite sans avoir le droit d'agir. Un ordre reçoit un numéro neuf.
            let talks = matches!(&order, Daily::Style(_) | Daily::Mission(_) | Daily::Zone(_) | Daily::Trust(_) | Daily::Fact(_)) || matches!(&order, Daily::Watching(w) if *w != Watching::Show) || matches!(&order, Daily::Work(w) if quick(w));
            let right = if talks { halt::order() } else { match halt::open(said.stops) { Ok(o) => o, Err(_) => continue } };
            let me = me.clone();
            // Une réponse lente ne bloque pas la demande suivante.
            tokio::spawn(halt::under(right, async move { me.answer(&text, order).await }));
        }
    });
}

fn told(r: Result<String>) -> Answer { Say(match r { Ok(t) => t, Err(e) => { let mut t = format!("{e:#}."); if let Some(c) = t.get(..1) { t = c.to_uppercase() + &t[1..]; } t } }) }

/// Ne touche à aucune fenêtre : jamais mis en attente.
fn quick(order: &Work) -> bool { matches!(order, Work::Again | Work::Hold | Work::Status | Work::Left | Work::StopJob(_) | Work::PauseJob(_) | Work::ResumeJob(_) | Work::Always { .. } | Work::ForgetSite(_) | Work::Point(_) | Work::Refresh | Work::Dig(_)) }

fn refresh(all: &Routines) {
    daily::set_names(all.names());
    // Les noms de routines se reconnaissent déjà au son : seuls les noms appris corrigent la phrase.
    let words = daily::Choices::load().mots;
    if let Some(tell) = WORDS.get() { tell(words); }
}

/// Un petit réglage changé à la voix.
fn choose(f: impl FnOnce(&mut daily::Choices)) -> Result<(), String> {
    let mut c = daily::Choices::load();
    f(&mut c);
    c.save().map_err(|e| { tracing::warn!("Choices not saved: {e}"); buadive_core::persona::say("Je n'ai pas réussi à enregistrer ce réglage.", "I couldn't save that setting.").into() })
}

/// Lit, change, enregistre. `None` : rien à changer.
fn change(f: impl FnOnce(&mut Routines) -> Option<String>) -> Option<Answer> {
    let mut all = Routines::load();
    let said = f(&mut all)?;
    if let Err(e) = all.save() {
        tracing::warn!("Routines not saved: {e}");
        return Some(Say(buadive_core::persona::say("Je n'ai pas réussi à enregistrer le mode.", "I couldn't save the mode.").into()));
    }
    refresh(&all);
    Some(Say(said))
}

impl Helper {
    async fn answer(&self, text: &str, order: Daily) {
        buadive_core::persona::note_language(text);
        // L'état, le dernier message, un arrêt : tout de suite, sans attendre la tâche en cours.
        if let Daily::Trust(said) = order { return self.say(&crate::permit::said(said, &self.config)); }
        if let Daily::Zone(ask) = order { return self.say(&crate::halting::zone(ask)); }
        if let Daily::Mission(ask) = order { if let Some(t) = crate::halting::answer(&self.harness, ask) { self.say(&t); } return; }
        if let Daily::Work(order) = &order && quick(order) { return match self.work(text, order.clone()).await { Say(t) | Private(t) => self.say(&t), Claude(t) => self.harness.hub.send(SteerEvent::text_final(&t, t.split_whitespace().count())), Quiet => {} }; }
        // Le début de la phrase avait pu réveiller Claude : il s'arrête d'abord.
        for _ in 0..40 {
            if !self.harness.hub.is_cancelled() || !self.harness.status().running { break; }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // La liste « à mon top » ne touche à rien et n'interrompt rien.
        if let Daily::Top(step) = &order { return self.top(step).await; }
        if let Daily::Style(s) = order { let t = crate::look::said(s); return self.say(&t); }
        if let Daily::Replies(s) = order {
            let (text, ask) = crate::as_him::said(s);
            if !text.is_empty() { self.say(&text); }
            if let Some(ask) = ask { self.harness.hub.send(SteerEvent::text_final(&ask, ask.split_whitespace().count())); }
            return;
        }
        if let Daily::Watching(order) = order {
            if order != Watching::Show { let t = halt::blocking(move || crate::background::answer(order)).await.unwrap_or_default(); return self.say(&t); }
            let done = match crate::background::shown() {
                Some(crate::background::notice::Open::Window(h)) => self.harness.executor.focus_hwnd(h).is_ok(),
                Some(crate::background::notice::Open::File(f)) => buadive_cursor::AppCatalog::reveal(&f).is_ok(),
                _ => false,
            };
            if !done { self.say(buadive_core::persona::say("Je n'arrive plus à l'ouvrir : la fenêtre ou le fichier n'est plus là.", "I can't open it any more: the window or file is gone.")); }
            return;
        }
        if let Daily::Fact(f) = &order { return self.say(&f.answer(crate::alerts::place)); }
        // Le son et la lecture ne touchent ni à la fenêtre ni à la tâche en cours : tout de suite.
        if matches!(order, Daily::Volume(_) | Daily::Media(_)) { return match self.act(text, order).await { Say(t) | Private(t) => self.say(&t), Claude(t) => self.harness.hub.send(SteerEvent::text_final(&t, t.split_whitespace().count())), Quiet => {} }; }
        let moves_windows = matches!(order, Daily::Launch { .. } | Daily::Tile { .. } | Daily::Untile | Daily::Close { .. });
        if moves_windows && self.harness.status().running {
            buadive_cursor::show_caption(buadive_core::persona::say("Je finis ça d'abord.", "Let me finish this first."), Duration::from_secs(4));
            for _ in 0..3_000 {
                if !self.harness.status().running { break; }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
        let epoch = self.harness.hub.cancel_epoch();
        match self.act(text, order).await {
            Say(reply) => {
                daily::remember(text, &reply);
                self.say(&reply);
            }
            Private(reply) => self.say(&reply),
            Quiet => {}
            Claude(text) => if epoch == self.harness.hub.cancel_epoch() {
                let words = text.split_whitespace().count();
                self.harness.hub.send(SteerEvent::text_final(text, words));
            },
        }
    }

    /// « À mon top » : note, corrige, montre la liste ; n'exécute qu'au signal.
    async fn top(&self, step: &Top) {
        let list = top::apply(step);
        match step {
            Top::Cancel => self.say("OK, j'oublie la liste."),
            Top::Go(_) if !list.is_empty() => {
                if self.config.read().shows_answers_on_screen() { buadive_cursor::show_caption(buadive_core::persona::say("C'est parti.", "Here we go."), Duration::from_millis(1_600)); }
                let text = top::request(&list);
                let words = text.split_whitespace().count();
                self.harness.hub.send(SteerEvent::text_final(text, words));
            }
            Top::Go(_) => self.say("La liste est vide. Dis-moi quoi faire, puis « top »."),
            _ => self.say(&top::show(&list)),
        }
    }

    /// Ce que Sky a appris : montrer, oublier, corriger, s'entraîner.
    async fn learned(&self, order: Learned) -> Answer {
        let cards = self.harness.executor.memory.cards();
        let known = |said: &str| cards.named(said).into_iter().next();
        match order {
            Learned::Show(None) => Private(cards.show(None)),
            Learned::Show(Some(a)) => Private(cards.show(Some(&known(&a).unwrap_or(a)))),
            Learned::Scores => Private(crate::train::table(&crate::train::scores())),
            Learned::Forget(a) => match known(&a) {
                Some(app) => Say(if cards.forget(&app) { sayf!("J'ai tout oublié sur {app}.", "I forgot everything about {app}.") } else { sayf!("Je n'ai pas réussi à effacer la fiche de {app}.", "I couldn't erase what I know about {app}.") }),
                None => Say(sayf!("Je n'avais rien appris sur {a}.", "I hadn't learned anything about {a}.")),
            },
            Learned::ForgetAll => match cards.forget_all() { 0 => Say(buadive_core::persona::say("Je n'avais encore rien appris.", "I hadn't learned anything yet.").into()), 1 => Say(buadive_core::persona::say("Une fiche effacée.", "One app's notes erased.").into()), n => Say(sayf!("{n} fiches effacées.", "Notes erased for {n} apps.")) },
            Learned::ForgetLast => match buadive_core::cards::last() {
                Some((app, ask, _)) if cards.forget_gesture(&app, &ask) => { buadive_core::cards::forget_last(); Say(buadive_core::persona::say("OK, je ne retiens pas ça.", "OK, I won't remember that.").into()) }
                _ => Say(buadive_core::persona::say("OK, rien n'est retenu.", "OK, nothing was kept.").into()),
            },
            Learned::Wrong(how) => {
                let Some((app, ask, _)) = buadive_core::cards::last() else { return Say(buadive_core::persona::say("Dis-moi comment tu veux que je fasse.", "Tell me how you want it done.").into()) };
                cards.wrong(&app, &ask);
                buadive_core::cards::forget_last();
                match how {
                    // La correction repart comme une vraie demande, avec ce qu'il ne faut plus refaire.
                    Some(how) => Claude(sayf!("{how} (correction : pour « {ask} » dans {app}, pas comme tu viens de faire)", "{how} (correction: for \"{ask}\" in {app}, not the way you just did it)")),
                    None => Say(buadive_core::persona::say("OK, je ne le referai plus comme ça. Tu veux que je fasse comment ?", "OK, I won't do it that way again. How do you want it done?").into()),
                }
            }
            Learned::Train { minutes, on } => {
                if self.harness.status().running { return Say(buadive_core::persona::say("Je finis d'abord ce que je fais, redemande-moi après.", "Let me finish what I'm doing first, then ask me again.").into()); }
                let cfg = self.config.read().clone();
                Private(crate::train::start(self.harness.clone(), cfg, minutes, on).await)
            }
        }
    }

    pub fn say(&self, text: &str) {
        if self.harness.status().running {
            work::shown(text);
            if self.config.read().shows_answers_on_screen() { buadive_cursor::show_caption(text, buadive_cursor::reading_time(text)); }
        } else {
            self.harness.live_status.write().publish_reply(text);
        }
    }

    /// Une seule fois : ce que l'utilisateur avait déjà demandé pour un site, dans ses anciennes notes.
    fn take_older_rules(&self) {
        if Sites::exists() { return; }
        let memory = &self.harness.executor.memory;
        let mut notes: Vec<String> = memory.cards().all().into_iter().flat_map(|c| c.lecons).map(|l| format!("{} {}", l.titre, l.texte)).collect();
        for file in ["lessons.md", "lessons-avant-v15.md"] { notes.extend(std::fs::read_to_string(memory.root().join(file)).unwrap_or_default().lines().map(str::to_string)); }
        let found = Sites::from_notes(notes.iter().map(String::as_str));
        if let Err(e) = found.save() { tracing::warn!("Site rules not saved: {e}"); }
    }

    fn tools(&self) -> crate::briefing::Tools { crate::briefing::Tools::new(&self.config.read().clone(), self.harness.executor.clone()) }

    /// Travaux en fond, dernier message, sites préférés.
    async fn work(&self, text: &str, order: Work) -> Answer {
        let nothing = || Say(buadive_core::persona::say("Rien ne tourne en fond.", "Nothing is running in the background.").into());
        match order {
            Work::Again => match work::last_shown() { Some((t, _)) => Private(t), None => Say(buadive_core::persona::say("Je n'ai encore rien écrit.", "I haven't written anything yet.").into()) },
            // Le message d'avant reste lisible pendant qu'on réfléchit.
            Work::Hold => match work::last_shown() { Some((t, age)) if age < Duration::from_secs(120) => Private(t), _ => Say(buadive_core::persona::say("Je t'attends.", "Take your time.").into()) },
            Work::Status => Private(crate::jobs::status(&self.harness.status(), None)),
            Work::Left => Private(crate::jobs::time_left().unwrap_or_else(|| crate::jobs::status(&self.harness.status(), None))),
            Work::StopJob(what) => crate::jobs::stop(what.as_deref()).map_or_else(nothing, Say),
            Work::PauseJob(what) => crate::jobs::pause(what.as_deref(), true).map_or_else(nothing, Say),
            Work::ResumeJob(what) => crate::jobs::pause(what.as_deref(), false).map_or_else(nothing, Say),
            Work::Always { site, browser, profile } => {
                let mut all = Sites::load();
                let s = all.set(&site, browser.as_deref(), profile.as_deref()).clone();
                if let Err(e) = all.save() { tracing::warn!("Site rules not saved: {e}"); return Say(say(buadive_core::persona::say("Je n'ai pas réussi à enregistrer ce réglage.", "I couldn't save that setting."), "I couldn't save this setting.").into()); }
                let name = match s.navigateur.as_str() { "chrome" => "Chrome", "msedge" => "Edge", "opera" => "Opera", "firefox" => "Firefox", "brave" => "Brave", o => o };
                let profile = if s.profil.is_empty() { String::new() } else { format!(", {} {}", buadive_core::persona::say("profil", "profile"), s.profil) };
                Say(format!("{} {} {name}{profile}, {}.", buadive_core::persona::say("OK :", "OK:"), s.site, buadive_core::persona::say("toujours", "always")))
            }
            Work::ForgetSite(site) => {
                let mut all = Sites::load();
                let had = all.forget(&site);
                let _ = all.save();
                Say(if had { format!("{} {site}.", buadive_core::persona::say("OK, plus de règle pour", "OK, no more rule for")) } else { format!("{} {site}.", buadive_core::persona::say("Je n'avais pas de règle pour", "There was no rule for")) })
            }
            Work::Point(subject) => { let level = crate::briefing::Level::asked(text); told(crate::briefing::start(&subject, "", level, self.tools()).await) }
            Work::Reopen(which) => match crate::briefing::reopen(&which).await { Ok(_) => Quiet, Err(_) => Claude(text.into()) },
            Work::Refresh => told(crate::briefing::refresh(self.tools()).await),
            Work::Dig(words) => told(crate::briefing::dig(&words, self.tools()).await),
            Work::SendPoint(ai) => Claude(format!("{text} ({} {})", buadive_core::persona::say("le point ouvert, vers", "the open briefing, to"), match ai { work::Ai::Claude => "Claude", work::Ai::ChatGpt => "ChatGPT" })),
        }
    }

    async fn act(&self, text: &str, order: Daily) -> Answer {
        let waiting = daily::take_waiting();
        match order {
            Daily::Answer(items) => match waiting {
                Some(Waiting::Items { name }) => self.edit(text, &name, |_| Some((items, vec![], true)), false),
                _ => Claude(text.into()),
            },
            Daily::Top(_) | Daily::Mission(_) | Daily::Zone(_) | Daily::Trust(_) => Quiet,
            Daily::Learned(order) => self.learned(order).await,
            Daily::Work(order) => self.work(text, order).await,
            Daily::Fact(f) => Say(f.answer(crate::alerts::place)),
            Daily::Extra(e) => { let cfg = self.config.read().clone(); Box::pin(crate::extras::act(e, text, &self.harness.executor, &cfg, self.harness.hub.clone())).await }
            Daily::Watching(_) | Daily::Replies(_) | Daily::Style(_) => Quiet,
            Daily::Refuse => Say(buadive_core::persona::say("OK, je laisse.", "OK, leaving it.").into()),
            Daily::Define { name, items, more, today } => {
                if items.is_empty() { return self.ask_items(&name); }
                self.edit(text, &name, |_| Some((items, vec![], !more)), today)
            }
            Daily::Edit { name, add, remove, today } => self.edit(text, &name, |exists| exists.then_some((add, remove, false)), today),
            Daily::Launch { name, without, plus, today } => self.launch(text, &name, without, plus, today).await,
            Daily::SaveOpen { name } => self.save_open(&name).await,
            Daily::List => {
                let all = Routines::load();
                Say(if all.routines.is_empty() { buadive_core::persona::say("Tu n'en as pas encore. Dis par exemple : « pour le mode travail, ouvre ChatGPT et Opera ».", "You don't have any yet. For example, say: \"create a work mode that opens ChatGPT and Opera\".").into() }
                    else { all.routines.iter().map(|r| sayf!("Mode {} : {}.", "{} mode: {}.", r.nom, describe(r.items(&routines::today())))).collect::<Vec<_>>().join("\n") })
            }
            Daily::Show { name } => {
                let all = Routines::load();
                Say(match all.find(&name) { Some(i) => read_back(&all.routines[i], false), None => sayf!("Tu n'as pas de mode {name}.", "You have no {name} mode.") })
            }
            Daily::Delete { name } => change(|all| {
                let i = all.find(&name)?;
                let gone = all.routines.remove(i);
                let said = sayf!("Mode {} supprimé. Pour le retrouver : « rétablis le mode {} ».", "{} mode deleted. To get it back: \"restore mode {}\".", gone.nom, gone.nom);
                all.supprimee = Some(gone);
                Some(said)
            }).unwrap_or_else(|| Say(sayf!("Tu n'as pas de mode {name}.", "You have no {name} mode."))),
            Daily::Restore { name } => change(|all| {
                if let Some(i) = all.find(&name) {
                    let r = &mut all.routines[i];
                    let old = r.avant.take()?;
                    r.avant = Some(std::mem::replace(&mut r.contenu, old));
                    r.aujourdhui = None;
                    return Some(read_back(r, false));
                }
                let r = all.supprimee.take_if(|r| daily::sound_key(&r.nom) == daily::sound_key(&name))?;
                let said = read_back(&r, false);
                all.routines.push(r);
                Some(said)
            }).unwrap_or_else(|| Say(sayf!("Je n'ai pas d'ancienne version du mode {name}.", "I have no earlier version of the {name} mode."))),
            Daily::Rename { name, to } => change(|all| {
                let i = all.find(&name)?;
                if all.find(&to).is_some_and(|k| k != i) { return Some(sayf!("Tu as déjà un mode {to}.", "You already have a {to} mode.")); }
                all.routines[i].nom = to.clone();
                Some(sayf!("Le mode {name} s'appelle maintenant {to}.", "The {name} mode is now called {to}."))
            }).unwrap_or_else(|| Say(sayf!("Tu n'as pas de mode {name}.", "You have no {name} mode."))),

            Daily::Tile { count, items } => {
                if items.is_empty() {
                    // Un tableau ouvert : « vue en 4 » le concerne.
                    if crate::board::current().is_some() { return Claude(text.into()); }
                    daily::wait_for(Some(Waiting::Tile { count }));
                    return Say(buadive_core::persona::say("Je mets quoi dedans ? Un sujet à creuser, ou des applis ?", "What goes in it? A subject to dig into, or apps?").into());
                }
                let mut wanted = Vec::new();
                for s in &items {
                    // Un seul nom inconnu, et c'est sans doute un sujet : Claude décide.
                    let Some(t) = tiles::resolve(&s.name, &self.harness.executor.apps) else { return Claude(text.into()) };
                    wanted.push((t, s.place.map(str::to_string)));
                }
                let missing = tiles::side_by_side(&self.harness.executor, wanted, Some(self.harness.hub.clone())).await;
                if missing.is_empty() { Quiet } else { Say(sayf!("{} ne s'est pas ouvert.", "{} didn't open.", routines::list(&missing))) }
            }
            Daily::Topic(subject) => {
                let n = match waiting { Some(Waiting::Tile { count: Some(n) }) => n, _ => 4 };
                Claude(sayf!("Fais un tableau en direct en {n} sur : {subject}", "Make a live board with {n} squares about: {subject}"))
            }
            Daily::Untile => if tiles::restore() > 0 { Quiet } else { Claude(text.into()) },

            Daily::Sound => match sound::now().await { Some((loud, tracks)) => Say(sound::who(&loud, &tracks)), None => Claude(text.into()) },
            Daily::Title => match sound::now().await { Some((loud, tracks)) => Say(sound::title(&tracks, &loud)), None => Claude(text.into()) },
            // Une appli qui ne parle pas à Windows : la touche du clavier, comme avant.
            Daily::Media(what) => match sound::media(what).await { Some(_) => Quiet, None => Claude(text.into()) },
            Daily::Volume(v) => match sound::volume(v.level, v.app.clone()).await {
                Some((_, true)) => { crate::panel::heard(buadive_core::persona::say("Son coupé.", "Muted.")); Quiet }
                Some((n, _)) => { crate::panel::heard(&format!("{} {n} %.", buadive_core::persona::say("Volume :", "Volume:"))); Quiet }
                None => match v.app { Some(a) => Say(format!("{a} {}", buadive_core::persona::say("ne fait aucun son en ce moment.", "isn't playing any sound right now."))), None => Claude(text.into()) },
            },
            Daily::MediaOf(what, app) => match sound::media_of(what, &app).await {
                Some(_) => Quiet,
                // L'appli n'a encore rien joué : son propre bouton, sans déranger la fenêtre devant.
                None => self.together(text, vec![media_branch(what, &app)]).await,
            },
            Daily::Open(_) => Claude(text.into()),
            Daily::Several(list) => {
                let mut plan = Vec::new();
                for d in &list {
                    match d {
                        Daily::MediaOf(what, app) => plan.push(media_branch(*what, app)),
                        Daily::Media(what) => plan.push(media_branch(*what, "")),
                        Daily::Open(items) => for s in items {
                            if tiles::resolve(&s.name, &self.harness.executor.apps).is_none() { return Claude(text.into()); }
                            plan.push(branch(&s.name, "open_app", serde_json::json!({ "app": s.name })));
                        },
                        _ => return Claude(text.into()),
                    }
                }
                self.together(text, plan).await
            }
            Daily::Slow => match perf::snapshot().await { Some(s) => Say(perf::verdict(&s, buadive_core::brand::EXE.trim_end_matches(".exe"))), None => Claude(text.into()) },
            Daily::Usage => match perf::snapshot().await { Some(s) => Say(perf::usage(&s)), None => Claude(text.into()) },

            Daily::GameMode => self.game_mode(text).await,
            Daily::Close { except, also } => match waiting { Some(Waiting::Game) => self.close_for_game(except, also).await, _ => Claude(text.into()) },

            Daily::Alerts(on) => match choose(|c| c.alertes = on) {
                Err(e) => Say(e),
                Ok(()) => {
                    self.alerts(on);
                    Say(if !on { buadive_core::persona::say("OK, plus d'alertes.", "OK, no more alerts.") } else if alerts::folder().is_some() { buadive_core::persona::say("OK, je te préviens quand un téléchargement est fini, dans ton dossier Téléchargements. Pas pendant un jeu.", "OK, I'll tell you when a download finishes in your Downloads folder. Not during a game.") } else { buadive_core::persona::say("Je ne trouve pas ton dossier Téléchargements.", "I can't find your Downloads folder.") }.into())
                }
            },
            Daily::Discord => Say(buadive_core::persona::say("Je ne lis pas les notifications des autres applis. Garde celles de Discord allumées. Moi, je te préviens quand une IA t'a répondu ou qu'un téléchargement est fini.", "I don't read other apps' notifications. Keep Discord's own turned on. I do tell you when an AI has replied or a download is finished.").into()),
            Daily::Downloads => match alerts::folder() { Some(d) => Private(alerts::status(&d)), None => Claude(text.into()) },

            Daily::Journal(on) => match choose(|c| c.journal = on) {
                Err(e) => Say(e),
                Ok(()) => {
                    daily::set_journal(on);
                    Say(if on { buadive_core::persona::say("OK. Dis « tu as mal compris » et je note la phrase d'avant, sur ton PC seulement. Pour tout effacer : « efface le journal ».", "OK. Say \"you misunderstood\" and I note the sentence before it, on this PC only. To erase everything: \"erase the journal\".") } else { buadive_core::persona::say("OK, je ne note plus rien. « Efface le journal » supprime ce qui reste.", "OK, I no longer note anything. \"Erase the journal\" removes what is left.") }.into())
                }
            },
            Daily::ShowJournal => {
                let lines = daily::journal::lines();
                Private(match lines.len() {
                    0 if daily::journal_on() => buadive_core::persona::say("Le journal est vide.", "The journal is empty.").into(),
                    0 => buadive_core::persona::say("Le journal est éteint et vide. Dis « active le journal » pour l'allumer.", "The journal is off and empty. Say \"turn on the journal\" to start it.").into(),
                    n => sayf!("{n} phrase{} dans le journal. Les dernières :\n{}", "{n} sentence{} in the journal. The latest:\n{}", if n > 1 { "s" } else { "" }, lines[n.saturating_sub(5)..].join("\n")),
                })
            }
            Daily::EraseJournal => Say(if daily::journal::erase() { buadive_core::persona::say("Journal effacé.", "Journal erased.") } else { buadive_core::persona::say("Je n'ai pas réussi à effacer le journal.", "I couldn't erase the journal.") }.into()),
            Daily::Misheard => {
                let before = daily::heard_before();
                // Journal éteint : Claude s'excuse et corrige, comme avant.
                if daily::journal::note(&before) { Private(sayf!("Noté : « {before} ». Redis-le-moi autrement.", "Noted: \"{before}\". Say it another way.")) } else { Claude(text.into()) }
            }
            Daily::Learn(word) => {
                let key = daily::sound_key(&word);
                match choose(|c| { c.mots.retain(|m| daily::sound_key(m) != key); c.mots.push(word.clone()); if c.mots.len() > 200 { c.mots.remove(0); } }) { Err(e) => Say(e), Ok(()) => { refresh(&Routines::load()); Say(sayf!("« {word} », c'est retenu.", "\"{word}\", got it.")) } }
            }
            Daily::Unlearn(word) => {
                let key = daily::sound_key(&word);
                let known = daily::Choices::load().mots.iter().any(|m| daily::sound_key(m) == key);
                if !known { return Say(sayf!("Je ne connaissais pas « {word} ».", "I didn't know \"{word}\".")); }
                match choose(|c| c.mots.retain(|m| daily::sound_key(m) != key)) { Err(e) => Say(e), Ok(()) => { refresh(&Routines::load()); Say(sayf!("« {word} », c'est oublié.", "\"{word}\", forgotten.")) } }
            }
        }
    }

    /// Tout en même temps, sans modèle. Ce qui échoue part chez Claude, sans refaire le reste.
    async fn together(&self, text: &str, plan: Vec<crate::branches::Branch>) -> Answer {
        if plan.is_empty() || plan.len() > crate::branches::MOST { return Claude(text.into()); }
        let cfg = self.config.read().clone();
        let hub = Some(self.harness.hub.clone());
        let pc = crate::branches::Pc::new(&self.harness.executor, plan.len(), cfg.animate_cursor && plan.len() > 1, hub.clone());
        let done = crate::branches::run(plan, pc, text, hub).await;
        if done.iter().all(|d| d.ok) { return Quiet; }
        let good: Vec<&str> = done.iter().filter(|d| d.ok).map(|d| d.name.as_str()).collect();
        if good.is_empty() { return Claude(text.into()); }
        Claude(sayf!("{text} (déjà fait sur place, à ne pas refaire : {})", "{text} (already done, don't redo: {})", good.join(", ")))
    }

    fn alerts(&self, on: bool) {
        alerts::set(on);
    }

    #[cfg(windows)]
    async fn game_mode(&self, text: &str) -> Answer {
        let ram = perf::snapshot().await.map(|s| perf::apps(&s)).unwrap_or_default();
        let downloading = alerts::folder().is_some_and(|d| alerts::status(&d).contains("en cours :"));
        let Ok(asked) = buadive_core::halt::blocking(move || gaming::propose(gaming::open_apps(&ram), |_| false, downloading)).await else { return Claude(text.into()) };
        match asked {
            Ok(question) => { daily::wait_for(Some(Waiting::Game)); Say(question) }
            Err(nothing) => Say(nothing),
        }
    }
    #[cfg(not(windows))]
    async fn game_mode(&self, text: &str) -> Answer { Claude(text.into()) }

    #[cfg(windows)]
    async fn close_for_game(&self, except: Vec<Said>, also: Vec<Said>) -> Answer {
        let done = buadive_core::halt::blocking(move || {
            let (list, refused) = gaming::accepted(&except, &also, gaming::open_apps(&[]), |_| false);
            let (gone, open) = gaming::close(&list);
            gaming::report(&gone, &open, &refused)
        }).await;
        Say(done.unwrap_or_else(|_| buadive_core::persona::say("Je n'ai pas réussi à fermer les applis.", "I couldn't close the apps.").into()))
    }
    #[cfg(not(windows))]
    async fn close_for_game(&self, _: Vec<Said>, _: Vec<Said>) -> Answer { Quiet }

    fn ask_items(&self, name: &str) -> Answer {
        daily::wait_for(Some(Waiting::Items { name: name.into() }));
        Say(sayf!("J'ouvre quoi pour le mode {name} ?", "What should the {name} mode open?"))
    }

    fn item(&self, s: &Said) -> Option<Item> { item(s, &self.harness.executor) }

    /// `plan(existe déjà)` rend (à ajouter, à enlever, remplacer tout).
    fn edit(&self, text: &str, name: &str, plan: impl FnOnce(bool) -> Option<(Vec<Said>, Vec<Said>, bool)>, today: bool) -> Answer {
        let all = Routines::load();
        let at = all.find(name);
        let Some((add, remove, replace)) = plan(at.is_some()) else { return Say(sayf!("Tu n'as pas de mode {name}. Dis : « crée un mode {name} ».", "You have no {name} mode. Say: \"create a {name} mode\".")) };
        let mut new = Vec::new();
        for s in &add {
            match self.item(s) {
                Some(i) => new.push(i),
                // Un nom inconnu en début de liste : la phrase voulait sans doute dire autre chose.
                None if add.len() == 1 && s.name.split_whitespace().count() > 2 => return Claude(text.into()),
                None => return Say(sayf!("Je ne trouve pas « {} » sur ton PC. Le mode {name} n'a pas changé.", "I can't find \"{}\" on this PC. The {name} mode hasn't changed.", s.name)),
            }
        }
        change(|all| {
            let i = at.unwrap_or_else(|| { all.routines.push(Routine { nom: name.into(), ..Default::default() }); all.routines.len() - 1 });
            let r = &mut all.routines[i];
            let day = routines::today();
            let mut items = if replace { vec![] } else { r.items(&day).to_vec() };
            let unknown = routines::remove(&mut items, &remove);
            if !unknown.is_empty() { return Some(sayf!("{} n'est pas dans le mode {}. {}", "{} is not in the {} mode. {}", routines::list(&unknown), r.nom, read_back(r, false))); }
            routines::add(&mut items, new);
            r.change(items, today.then_some(day.as_str()));
            Some(read_back(r, today))
        }).unwrap_or(Quiet)
    }

    async fn launch(&self, text: &str, name: &str, without: Vec<Said>, plus: Vec<Said>, today: bool) -> Answer {
        let all = Routines::load();
        let Some(i) = all.find(name) else { return self.ask_items(name) };
        let r = &all.routines[i];
        let mut items = r.items(&routines::today()).to_vec();
        let unknown = routines::remove(&mut items, &without);
        if !unknown.is_empty() { return Say(sayf!("{} n'est pas dans le mode {}.", "{} is not in the {} mode.", routines::list(&unknown), r.nom)); }
        let mut extra = Vec::new();
        for s in &plus { match self.item(s) { Some(i) => extra.push(i), None => return Claude(text.into()) } }
        routines::add(&mut items, extra);
        if items.is_empty() { return self.ask_items(&r.nom.clone()); }
        if today {
            let (key, new) = (r.nom.clone(), items.clone());
            change(|all| { let i = all.find(&key)?; all.routines[i].change(new, Some(&routines::today())); Some(String::new()) });
        }
        Self::run(&r.nom, items, &self.harness.executor, Some(self.harness.hub.clone())).await
    }

    async fn run(name: &str, items: Vec<Item>, exec: &ToolExecutor, hub: Option<SteeringHub>) -> Answer {
        let (close, open): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| i.fermer);
        for i in &close { close_app(&i.nom, exec); }
        let mut missing = Vec::new();
        let (placed, plain): (Vec<_>, Vec<_>) = open.into_iter().map(|i| (to_target(&i, exec), i.place)).partition(|(_, p)| p.is_some());
        missing.extend(open_missing(plain.into_iter().map(|p| p.0).collect(), exec).await);
        if !placed.is_empty() { missing.extend(tiles::side_by_side(exec, placed, hub).await); }
        if missing.is_empty() { Say(sayf!("Mode {name} lancé.", "{name} mode started.")) } else { Say(sayf!("Mode {name} lancé, sauf {}.", "{name} mode started, except {}.", routines::list(&missing))) }
    }

    async fn save_open(&self, name: &str) -> Answer {
        let cfg = self.config.read().clone();
        let (items, skipped) = seen_open(&self.harness.executor, &cfg).await;
        if items.is_empty() { return Say(buadive_core::persona::say("Je ne vois rien d'ouvert à enregistrer.", "I see nothing open to save.").into()); }
        change(|all| {
            let i = all.find(name).unwrap_or_else(|| { all.routines.push(Routine { nom: name.into(), ..Default::default() }); all.routines.len() - 1 });
            all.routines[i].change(items, None);
            let mut said = read_back(&all.routines[i], false);
            if skipped > 0 { said += if skipped == 1 { buadive_core::persona::say(" Un onglet n'a pas d'adresse lisible, je ne l'ai pas mis.", " One tab has no readable address, I left it out.") } else { buadive_core::persona::say(" Les onglets cachés n'ont pas d'adresse lisible, je ne les ai pas mis.", " Hidden tabs have no readable address, I left them out.") }; }
            Some(said)
        }).unwrap_or(Quiet)
    }
}

fn branch(name: &str, tool: &str, args: Value) -> crate::branches::Branch {
    crate::branches::Branch { name: name.into(), window: name.into(), after: None, steps: vec![crate::branches::Step { tool: tool.into(), args }] }
}
fn media_branch(what: daily::Move, app: &str) -> crate::branches::Branch {
    let action = match what { daily::Move::Pause => "pause", daily::Move::Play => "play", daily::Move::Next => "next", daily::Move::Previous => "previous" };
    branch(if app.is_empty() { "Lecture" } else { app }, "media", serde_json::json!({ "action": action, "app": app }))
}

fn item(s: &Said, exec: &ToolExecutor) -> Option<Item> {
    let target = tiles::resolve(&s.name, &exec.apps)?;
    // Une page ne se ferme pas toute seule sans risquer de fermer les autres onglets.
    if s.close && matches!(target, Target::Page { .. }) { return None; }
    Some(to_item(target, s.place, s.close))
}

const PLACES: &[&str] = &["gauche", "droite", "haut gauche", "haut droite", "bas gauche", "bas droite", "haut", "bas"];

/// Outil `routine`, pour les tournures libres comprises par Claude. Seulement ouvrir et fermer.
pub async fn tool(args: &Value, exec: &ToolExecutor, hub: Option<SteeringHub>) -> Result<String> {
    let name = args["name"].as_str().unwrap_or("").trim().trim_start_matches("mode ").to_lowercase();
    let action = args["action"].as_str().unwrap_or("");
    let today = args["today"].as_bool().unwrap_or(false);
    let say = |a: Option<Answer>| match a { Some(Say(t)) => Ok(t), _ => Err(anyhow!("Nothing changed")) };
    if action == "list" { return Ok(Routines::load().routines.iter().map(|r| read_back(r, false)).collect::<Vec<_>>().join(" ")); }
    ensure!(!name.is_empty() && name.chars().count() <= 40, "routine needs a short name");
    if action == "launch" {
        let all = Routines::load();
        let r = &all.routines[all.find(&name).ok_or_else(|| anyhow!("No routine '{name}'. Existing: {}", all.names().join(", ")))?];
        return say(Some(Helper::run(&r.nom, r.items(&routines::today()).to_vec(), exec, hub).await));
    }
    if action == "delete" { return say(change(|all| { let i = all.find(&name)?; let r = all.routines.remove(i); all.supprimee = Some(r); Some(sayf!("Mode {name} supprimé.", "{name} mode deleted.")) })); }
    ensure!(matches!(action, "set" | "add" | "remove"), "unknown routine action '{action}': use set, add, remove, launch, delete or list");
    let mut items = Vec::new();
    let mut names = Vec::new();
    for i in args["items"].as_array().into_iter().flatten() {
        let text = |k: &str| i[k].as_str().unwrap_or("").trim().to_string();
        let said = Said { name: [text("app"), text("name"), i.as_str().unwrap_or("").to_string()].into_iter().find(|t| !t.is_empty()).unwrap_or_default(),
            close: i["close"].as_bool().unwrap_or(false), place: PLACES.iter().copied().find(|p| *p == text("place")) };
        let url = text("url");
        if action == "remove" { names.push(said); } else if !url.is_empty() {
            ensure!(safe_page(&url), "Only plain http(s) pages can be in a routine");
            items.push(Item { nom: if said.name.is_empty() { url.split('/').nth(2).unwrap_or("page").to_string() } else { said.name }, page: Some(url), place: said.place.map(str::to_string), ..Default::default() });
        } else { items.push(item(&said, exec).ok_or_else(|| anyhow!("'{}' is not an app installed on this PC. Ask the user, or give its web address in url.", said.name))?); }
    }
    ensure!(!items.is_empty() || !names.is_empty(), "routine needs items: [{{app}} | {{url,name}}]");
    say(change(|all| {
        let i = match all.find(&name) { Some(i) => i, None if action != "remove" => { all.routines.push(Routine { nom: name.clone(), ..Default::default() }); all.routines.len() - 1 } None => return None };
        let day = routines::today();
        let r = &mut all.routines[i];
        let mut list = if action == "set" { vec![] } else { r.items(&day).to_vec() };
        routines::remove(&mut list, &names);
        routines::add(&mut list, items);
        r.change(list, today.then_some(day.as_str()));
        Some(read_back(r, today))
    }))
}

fn read_back(r: &Routine, today: bool) -> String {
    let day = routines::today();
    if today || r.aujourdhui.as_ref().is_some_and(|d| d.date == day) { return sayf!("Mode {}, aujourd'hui seulement : {}.", "{} mode, today only: {}.", r.nom, describe(r.items(&day))); }
    sayf!("Mode {} : {}.", "{} mode: {}.", r.nom, describe(&r.contenu))
}

fn to_item(t: Target, place: Option<&str>, fermer: bool) -> Item {
    let place = place.map(str::to_string);
    match t {
        Target::App { name, launch, .. } => Item { appli: (launch != name).then_some(launch), nom: name, page: None, fermer, place },
        Target::Page { name, url } => Item { nom: name, page: Some(url), appli: None, fermer, place },
    }
}

fn to_target(i: &Item, exec: &ToolExecutor) -> Target {
    if let Some(url) = &i.page { return Target::Page { name: i.nom.clone(), url: url.clone() }; }
    let launch = i.appli.clone().unwrap_or_else(|| i.nom.clone());
    // Un chemin complet : le nom du programme reconnaît sa fenêtre.
    let keys = if launch.contains(['\\', '/']) { vec![launch.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase().trim_end_matches(".exe").to_string()] } else { crate::executor::app_window_keys(&launch, &exec.apps) };
    Target::App { name: i.nom.clone(), launch, keys }
}

#[cfg(windows)]
fn close_app(name: &str, exec: &ToolExecutor) {
    let keys = crate::executor::app_window_keys(name, &exec.apps);
    for t in tiles::windows_of(&keys) { buadive_cursor::desk::ask_to_close(t); }
}
#[cfg(not(windows))]
fn close_app(_: &str, _: &ToolExecutor) {}

/// Ouvre tout de suite ce qui n'est pas déjà ouvert. Rend ce qui a échoué.
async fn open_missing(list: Vec<Target>, exec: &ToolExecutor) -> Vec<String> {
    let mut failed = Vec::new();
    let mut pages = Vec::new();
    for t in list {
        match &t {
            Target::App { name, launch, keys } => {
                #[cfg(windows)]
                if let Some(h) = tiles::windows_of(keys).first() { buadive_cursor::desk::show(*h); continue; }
                let _ = keys;
                if exec.apps.launch_app(launch, None).is_err() { failed.push(name.clone()); }
            }
            Target::Page { .. } => pages.push(t),
        }
    }
    // Chercher un onglet déjà ouvert demande de lire le navigateur : jamais avant les applis.
    for t in pages {
        let Target::Page { name, url } = &t else { continue };
        if tokio::time::timeout(Duration::from_millis(1_500), exec.reuse_page(name, url)).await.unwrap_or(false) { continue; }
        if buadive_cursor::AppCatalog::open_url(url).is_err() { failed.push(name.clone()); }
        // Le navigateur range les onglets dans l'ordre reçu.
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    failed
}

/// Les applis ouvertes, et la page visible de chaque navigateur quand son adresse se lit. Rend aussi le nombre d'onglets laissés.
async fn seen_open(exec: &ToolExecutor, cfg: &AppConfig) -> (Vec<Item>, usize) {
    let mut out: Vec<Item> = Vec::new();
    let mut skipped = 0;
    for w in exec.uia.list_windows().await.unwrap_or_default() {
        if buadive_uia::is_self_window(&w) || w.title.trim().is_empty() || cfg.is_app_excluded(&w.process_name, &w.title) { continue; }
        let title = w.title.to_lowercase();
        // Une fenêtre privée ne laisse pas de trace.
        if ["inprivate", "incognito", "navigation privée", "private browsing", "fenêtre privée"].iter().any(|p| title.contains(p)) { continue; }
        if buadive_uia::is_browser_process(&w.process_name) {
            let tabs = exec.uia.list_browser_tabs(w.hwnd).await.map(|t| t.len()).unwrap_or(0);
            let snap = tokio::time::timeout(Duration::from_secs(3), exec.uia.snapshot_window(w.hwnd, 40)).await.ok().and_then(Result::ok);
            let url = snap.as_ref().and_then(|s| s.nodes.iter().find(|n| n.role == "doc")).and_then(|n| n.value.clone()).filter(|u| safe_page(u));
            match url {
                Some(url) => {
                    let host = url.split_once("://").map_or("", |u| u.1).split('/').next().unwrap_or("").trim_start_matches("www.").to_string();
                    let label = snap.as_ref().map(|s| s.window.title.clone()).unwrap_or_default();
                    let nom = tiles::resolve(host.split('.').next().unwrap_or(""), &exec.apps).map(|t| t.name().to_string()).filter(|_| url.trim_end_matches('/').matches('/').count() <= 2)
                        .unwrap_or_else(|| { let t: String = label.split(" - ").next().unwrap_or("").trim().chars().take(40).collect(); if t.is_empty() { host.clone() } else { t } });
                    skipped += tabs.saturating_sub(1);
                    routines::add(&mut out, vec![Item { nom, page: Some(url), ..Default::default() }]);
                }
                None => {
                    skipped += tabs;
                    routines::add(&mut out, app_item(&w.process_name, w.hwnd, exec).into_iter().collect());
                }
            }
        } else {
            routines::add(&mut out, app_item(&w.process_name, w.hwnd, exec).into_iter().collect());
        }
    }
    (out, skipped)
}

/// Une adresse normale, sans jeton ni identifiant dedans.
fn safe_page(url: &str) -> bool {
    let low = url.to_lowercase();
    (low.starts_with("https://") || low.starts_with("http://")) && url.len() < 600 && !low.starts_with("http://127.0.0.1") && !low.starts_with("http://localhost")
        && !low.split('/').nth(2).unwrap_or("").contains('@')
        && !["token=", "session", "password", "auth", "code=", "key=", "signature", "login", "signin"].iter().any(|k| low.contains(k))
}

fn app_item(process: &str, hwnd: isize, exec: &ToolExecutor) -> Option<Item> {
    let stem = process.trim_end_matches(".exe").trim_end_matches(".EXE");
    if matches!(stem.to_lowercase().as_str(), "explorer" | "applicationframehost" | "textinputhost" | "shellexperiencehost" | "searchhost" | "startmenuexperiencehost" | "lockapp") { return None; }
    if let Some(Target::App { name, launch, .. }) = tiles::resolve(stem, &exec.apps) { return Some(to_item(Target::App { name, launch, keys: vec![] }, None, false)); }
    #[cfg(windows)]
    let path = buadive_cursor::desk::windows().into_iter().find(|t| t.hwnd == hwnd).map(|t| t.exe).filter(|e| !e.is_empty() && !e.contains(r"\WindowsApps\"))?;
    #[cfg(not(windows))]
    let path = { let _ = hwnd; stem.to_string() };
    let mut c = stem.chars();
    let nom = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str())?;
    Some(Item { nom, appli: Some(path), ..Default::default() })
}

#[test]
fn only_plain_addresses_are_saved() {
    for ok in ["https://chatgpt.com/", "https://www.youtube.com/watch?v=abc"] { assert!(safe_page(ok), "{ok}"); }
    for no in ["file:///C:/a", "https://a.fr/reset?token=1", "http://127.0.0.1:8000/x/", "https://moi:mdp@a.fr/", "about:blank", "https://a.fr/login"] { assert!(!safe_page(no), "{no}"); }
}
