//! Compteur local de jetons. Rien ne quitte le PC.
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayUsage {
    pub turns: u64,
    pub input: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub output: u64,
}

impl DayUsage {
    pub fn total(&self) -> u64 {
        self.input + self.cache_write + self.cache_read + self.output
    }
    fn add(&mut self, o: DayUsage) {
        self.turns += o.turns;
        self.input += o.input;
        self.cache_write += o.cache_write;
        self.cache_read += o.cache_read;
        self.output += o.output;
    }
}

type Days = BTreeMap<String, DayUsage>;
static DAYS: Mutex<Option<Days>> = Mutex::new(None);
/// Depuis le lancement : la différence entre deux lectures donne le coût d'une tâche.
static SESSION: Mutex<DayUsage> = Mutex::new(DayUsage { turns: 0, input: 0, cache_write: 0, cache_read: 0, output: 0 });
pub fn session() -> DayUsage { *SESSION.lock() }
impl std::ops::Sub for DayUsage {
    type Output = Self;
    fn sub(self, o: Self) -> Self { Self { turns: self.turns.saturating_sub(o.turns), input: self.input.saturating_sub(o.input), cache_write: self.cache_write.saturating_sub(o.cache_write), cache_read: self.cache_read.saturating_sub(o.cache_read), output: self.output.saturating_sub(o.output) } }
}

fn file() -> PathBuf {
    crate::paths::config_root().join("BUADive-Computer").join("claude-usage.json")
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn load() -> Days {
    std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Reads the `usage` object of a Claude Code `result` event.
pub fn parse(usage: &serde_json::Value) -> DayUsage {
    let n = |k: &str| usage.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    DayUsage {
        turns: 1,
        input: n("input_tokens"),
        cache_write: n("cache_creation_input_tokens"),
        cache_read: n("cache_read_input_tokens"),
        output: n("output_tokens"),
    }
}

pub fn record(usage: &serde_json::Value) {
    SESSION.lock().add(parse(usage));
    let mut guard = DAYS.lock();
    let days = guard.get_or_insert_with(load);
    days.entry(today()).or_default().add(parse(usage));
    if let Ok(bytes) = serde_json::to_vec_pretty(days) {
        let path = file();
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(path, bytes);
    }
}

pub fn today_usage() -> DayUsage {
    DAYS.lock().get_or_insert_with(load).get(&today()).copied().unwrap_or_default()
}

fn short(n: u64) -> String {
    if n >= 1_000_000 { format!("{:.1} M", n as f64 / 1e6) }
    else if n >= 1_000 { format!("{} k", (n + 500) / 1000) }
    else { n.to_string() }
}

pub fn label() -> String {
    let u = today_usage();
    format!("Claude: {} tokens / {} calls", short(u.total()), u.turns)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adds_every_kind_of_token() {
        let v = serde_json::json!({"input_tokens": 5, "cache_creation_input_tokens": 100, "cache_read_input_tokens": 2000, "output_tokens": 40});
        let mut day = parse(&v);
        day.add(parse(&v));
        assert_eq!((day.turns, day.total()), (2, 4290));
        assert_eq!(parse(&serde_json::json!({})).total(), 0);
        assert_eq!(short(1_250_000), "1.2 M");
        assert_eq!(short(12_600), "13 k");
    }
}
