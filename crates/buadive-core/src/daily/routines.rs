//! Les routines de l'utilisateur, dans un fichier lisible : `routines.json`, à côté des réglages.
use crate::sayf;
use crate::persona::say;
use super::parse::{sound_key, Said};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Une appli ou une page à ouvrir, ou une appli à fermer. Rien d'autre n'est possible.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub nom: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// Ce qu'il faut lancer, quand le nom ne suffit pas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appli: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fermer: bool,
    /// Place à l'écran : « gauche », « droite », « haut gauche »...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
}

impl Item {
    fn is(&self, said: &str) -> bool {
        let (a, b) = (sound_key(&self.nom), sound_key(said));
        !b.is_empty() && (a == b || (b.len() >= 4 && a.split(' ').any(|w| w == b)))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day { pub date: String, pub contenu: Vec<Item> }

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub nom: String,
    #[serde(default)]
    pub contenu: Vec<Item>,
    /// Changement valable ce jour-là seulement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aujourdhui: Option<Day>,
    /// La version d'avant, pour « remets-la comme avant ».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avant: Option<Vec<Item>>,
}

impl Routine {
    pub fn items(&self, today: &str) -> &[Item] {
        self.aujourdhui.as_ref().filter(|d| d.date == today).map_or(&self.contenu, |d| &d.contenu)
    }

    pub fn change(&mut self, items: Vec<Item>, only_today: Option<&str>) {
        if let Some(date) = only_today {
            self.aujourdhui = Some(Day { date: date.into(), contenu: items });
        } else if items != self.contenu {
            self.avant = Some(std::mem::replace(&mut self.contenu, items));
            self.aujourdhui = None;
        }
    }
}

pub fn today() -> String { chrono::Local::now().format("%Y-%m-%d").to_string() }

/// Ajoute sans doublon : ouvrir et fermer la même appli n'a pas de sens, le dernier mot gagne.
pub fn add(list: &mut Vec<Item>, new: Vec<Item>) {
    for item in new {
        match list.iter_mut().find(|i| i.nom.eq_ignore_ascii_case(&item.nom) || (i.page.is_some() && i.page == item.page)) {
            Some(old) => *old = item,
            None => list.push(item),
        }
    }
}

/// Retire ce qui est nommé. Rend les noms introuvables.
pub fn remove(list: &mut Vec<Item>, said: &[Said]) -> Vec<String> {
    said.iter().filter(|s| {
        let before = list.len();
        list.retain(|i| !i.is(&s.name));
        list.len() == before
    }).map(|s| s.name.clone()).collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routines {
    #[serde(default)]
    pub routines: Vec<Routine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supprimee: Option<Routine>,
}

impl Routines {
    pub fn path() -> PathBuf { crate::AppConfig::config_path().with_file_name("routines.json") }
    pub fn load() -> Self { Self::read(&Self::path()) }
    pub fn save(&self) -> std::io::Result<()> { write(&Self::path(), &serde_json::to_string_pretty(self)?) }

    pub fn read(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else { return Self::default() };
        serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap_or_else(|e| {
            // Modifié à la main avec une faute : on le garde de côté au lieu de l'écraser.
            let aside = path.with_extension("illisible.json");
            tracing::warn!("Unreadable routines file, kept as {}: {e}", aside.display());
            let _ = std::fs::rename(path, aside);
            Self::default()
        })
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        let key = sound_key(name);
        self.routines.iter().position(|r| sound_key(&r.nom) == key)
    }
    pub fn names(&self) -> Vec<String> { self.routines.iter().map(|r| r.nom.clone()).collect() }
}

/// Écrit à côté puis remplace, pour ne jamais laisser un fichier à moitié écrit.
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// « ChatGPT, Opera et Discord »
pub fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => sayf!("{} et {last}", "{} and {last}", head.join(", ")),
    }
}

/// Relit une routine en une phrase : « ChatGPT et Opera, et je ferme Discord ».
pub fn describe(items: &[Item]) -> String {
    let names = |close| items.iter().filter(|i| i.fermer == close).map(|i| match i.place.as_deref() {
        Some(p) => format!("{} {}", i.nom, spoken_place(p)),
        None => i.nom.clone(),
    }).collect::<Vec<_>>();
    match (names(false), names(true)) {
        (o, c) if c.is_empty() => if o.is_empty() { say("rien pour l'instant", "nothing yet").into() } else { list(&o) },
        (o, c) if o.is_empty() => sayf!("je ferme {}", "closing {}", list(&c)),
        (o, c) => sayf!("{}, et je ferme {}", "{}, closing {}", list(&o), list(&c)),
    }
}

/// « haut gauche » se dit « en haut à gauche ».
pub fn spoken_place(place: &str) -> String {
    match place.split_once(' ') {
        _ if crate::persona::english() => format!("on the {}", place.replace("haut", "top").replace("bas", "bottom").replace("gauche", "left").replace("droite", "right")),
        Some((v, h)) => format!("en {v} à {h}"),
        None if matches!(place, "haut" | "bas") => format!("en {place}"),
        None => format!("à {place}"),
    }
}
