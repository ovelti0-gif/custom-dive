//! Les points gardés sur ce PC : une page qui s'ouvre toute seule, et ses données à côté pour la mettre à jour.
use super::Point;
use anyhow::{Context, Result};
use buadive_core::daily::work::Which;
use buadive_core::french::fold;
use std::path::{Path, PathBuf};

pub fn folder() -> PathBuf {
    if let Some(d) = std::env::var_os("POINTS_DIR") { return d.into(); }
    crate::alerts::place(buadive_core::daily::facts::Place::Documents).or_else(|| buadive_core::paths::home_dir().map(|h| h.join("Documents"))).unwrap_or_else(std::env::temp_dir).join(buadive_core::persona::name()).join("Points")
}
fn slug(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect::<String>().trim().to_string()
}
/// « 2026-12-31 actualité IA » : la date d'abord, pour que le dossier se range tout seul.
pub fn file_name(date: &str, subject: &str) -> String { let s = slug(subject); format!("{date} {}", if s.is_empty() { buadive_core::persona::say("actualité", "news").into() } else { s }) }

pub fn save(dir: &Path, p: &Point, html: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir.join("donnees")).with_context(|| format!("dossier {}", dir.display()))?;
    let name = file_name(&p.jour, &p.sujet);
    let page = dir.join(format!("{name}.html"));
    // Écrits à côté puis renommés : jamais une page à moitié.
    for (path, text) in [(dir.join("donnees").join(format!("{name}.json")), serde_json::to_string(p)?), (page.clone(), html.to_string())] {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &path)?;
    }
    Ok(page)
}

/// Du plus récent au plus ancien.
pub fn list(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut all: Vec<_> = std::fs::read_dir(dir.join("donnees")).into_iter().flatten().flatten().filter_map(|e| { let p = e.path(); (p.extension()? == "json").then(|| Some((p.file_stem()?.to_string_lossy().into_owned(), p.clone(), e.metadata().ok()?.modified().ok()?))).flatten() }).collect();
    all.sort_by(|a, b| b.0.get(..10).cmp(&a.0.get(..10)).then(b.2.cmp(&a.2)));
    all.into_iter().map(|(n, p, _)| (n, p)).collect()
}
pub fn find(dir: &Path, which: &Which, today: chrono::NaiveDate) -> Option<Point> {
    let all = list(dir);
    let hit = match which {
        Which::Last => all.first(),
        Which::DaysAgo(n) => { let day = (today - chrono::Days::new(u64::from(*n))).format("%Y-%m-%d").to_string(); all.iter().find(|(name, _)| name.starts_with(&day)) }
        Which::About(words) => { let want: Vec<String> = fold(words).split_whitespace().filter(|w| w.len() > 1).map(str::to_string).collect(); all.iter().find(|(name, _)| { let n = fold(name); !want.is_empty() && want.iter().all(|w| n.contains(w.trim_end_matches('s'))) }) }
    }?;
    serde_json::from_str(&std::fs::read_to_string(&hit.1).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_point_is_found_again_by_day_or_subject() {
        let dir = std::env::temp_dir().join(format!("points-{}", uuid::Uuid::new_v4()));
        let p = |d: &str, s: &str| Point { jour: d.into(), sujet: s.into(), ..Default::default() };
        save(&dir, &p("2026-12-30", "actualité IA"), "<p>a").unwrap();
        let page = save(&dir, &p("2026-12-31", "robots : cuisine/\"maison\""), "<p>b").unwrap();
        assert!(page.ends_with("2026-12-31 robots cuisine maison.html"), "{}", page.display());
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let hit = |w: Which| find(&dir, &w, day).map(|p| p.sujet);
        assert_eq!(hit(Which::DaysAgo(1)).as_deref(), Some("actualité IA"));
        assert!(hit(Which::Last).unwrap().starts_with("robots") && hit(Which::About("robot".into())).is_some());
        assert_eq!((hit(Which::DaysAgo(5)), hit(Which::About("vélo".into()))), (None, None));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
