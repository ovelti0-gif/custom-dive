//! Port du correctif 123 de BUADive (Aniruddh Dubey, MIT, voir THIRD_PARTY_LICENSES.md), avec relecture de chaque clé
//! avant d'effacer l'ancienne copie. Sous Linux, les clés restent dans config.json (lisible par le seul utilisateur).
//! Only opaque credential references belong in config.json. Legacy inline keys
//! remain readable until the next successful save.
use super::{AppConfig, ByokConfig};
use anyhow::{Context, Result, anyhow, ensure};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};
use uuid::Uuid;

type References = BTreeMap<String, Uuid>;

#[derive(Default, Deserialize)]
struct Metadata {
    #[serde(default)]
    credential_refs: References,
}

pub(super) trait Store {
    const KEEPS_SECRETS: bool = true;
    fn get(&self, id: Uuid) -> Result<Option<String>>;
    fn put(&self, id: Uuid, value: &str) -> Result<()>;
    fn remove(&self, id: Uuid) -> Result<()>;
}

pub(super) struct SystemStore;

#[cfg(not(target_os = "linux"))]
fn entry(id: Uuid) -> Result<keyring::Entry> {
    keyring::Entry::new("com.buadive.app.byok", &id.to_string())
        .map_err(|_| anyhow!("Cannot open the OS credential store"))
}

#[cfg(not(target_os = "linux"))]
impl Store for SystemStore {
    fn get(&self, id: Uuid) -> Result<Option<String>> {
        match entry(id)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => anyhow::bail!(
                "Cannot read API keys. Unlock the OS credential store and restart the app."
            ),
        }
    }

    fn put(&self, id: Uuid, value: &str) -> Result<()> {
        entry(id)?
            .set_password(value)
            .map_err(|_| anyhow!("Cannot save API key. Check the OS credential store."))
    }

    fn remove(&self, id: Uuid) -> Result<()> {
        match entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => anyhow::bail!("Cannot delete retired API key"),
        }
    }
}

/// Sans coffre commun à tous les bureaux Linux, aucune référence n'est créée : `save` garde les clés dans le fichier.
#[cfg(target_os = "linux")]
impl Store for SystemStore {
    const KEEPS_SECRETS: bool = false;
    fn get(&self, _: Uuid) -> Result<Option<String>> { Ok(None) }
    fn put(&self, _: Uuid, _: &str) -> Result<()> { anyhow::bail!("No OS credential store") }
    fn remove(&self, _: Uuid) -> Result<()> { Ok(()) }
}

fn slots(cfg: &mut AppConfig) -> BTreeMap<String, &mut String> {
    let mut keys = BTreeMap::new();
    let accounts = std::iter::once(("default".to_owned(), &mut cfg.byok)).chain(
        cfg.accounts
            .iter_mut()
            .map(|a| (a.id.to_string(), &mut a.api)),
    );
    for (owner, api) in accounts {
        let ByokConfig {
            openai_api_key,
            anthropic_api_key,
            gemini_api_key,
            freebuff_api_key,
            ..
        } = api;
        for (name, key) in [
            ("openai", openai_api_key),
            ("anthropic", anthropic_api_key),
            ("gemini", gemini_api_key),
            ("freebuff", freebuff_api_key),
        ] {
            keys.insert(format!("{owner}/{name}"), key);
        }
    }
    keys
}

pub(super) fn decode(raw: &str, store: &impl Store) -> Result<AppConfig> {
    let mut cfg: AppConfig = serde_json::from_str(raw)?;
    let metadata: Metadata = serde_json::from_str(raw)?;
    let mut unavailable = false;
    for (slot, value) in slots(&mut cfg) {
        if let Some(&id) = metadata.credential_refs.get(&slot) {
            value.clear();
            match store.get(id) {
                Ok(Some(secret)) => *value = secret,
                Ok(None) => tracing::warn!("Stored API key missing. Re-enter it in Settings."),
                Err(_) => unavailable = true,
            }
        }
    }
    if unavailable {
        tracing::warn!(
            "Cannot read API keys. Unlock the OS credential store and restart the app."
        );
    }
    cfg.credentials_unavailable = unavailable;
    Ok(cfg)
}

fn cleanup(store: &impl Store, ids: impl Iterator<Item = Uuid>) {
    for id in ids {
        if store.remove(id).is_err() {
            tracing::warn!("Could not remove an unused the app credential from the OS store");
        }
    }
}

pub(super) fn save<S: Store>(cfg: &AppConfig, path: &Path, store: &S) -> Result<()> {
    ensure!(
        !cfg.credentials_unavailable,
        "Unlock the OS credential store and restart the app before saving settings."
    );
    let dir = path.parent().context("Missing settings directory")?;
    fs::create_dir_all(dir)?;
    // Serialize the read/replace/cleanup sequence across GUI and CLI writers.
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    let old = match fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<Metadata>(&bytes)?.credential_refs,
        Err(e) if e.kind() == ErrorKind::NotFound => References::new(),
        Err(e) => return Err(e.into()),
    };

    // Never overwrite a live credential. Publish new IDs only after every
    // write succeeds, then retire keys belonging to removed accounts too.
    let mut next = References::new();
    let mut staged = Vec::new();
    let result = (|| -> Result<()> {
        for (slot, value) in slots(&mut cfg.clone()) {
            if value.is_empty() || !S::KEEPS_SECRETS {
                continue;
            }
            if let Some(&id) = old.get(&slot) {
                if store.get(id)?.as_ref() == Some(value) {
                    next.insert(slot, id);
                    continue;
                }
            }
            let id = Uuid::new_v4();
            staged.push(id);
            store.put(id, value)?;
            // Relue avant de quitter le fichier : une clé jamais perdue.
            ensure!(store.get(id)?.as_ref() == Some(value), "The OS credential store did not keep the API key");
            next.insert(slot, id);
        }
        let mut json = serde_json::to_value(cfg)?;
        if !S::KEEPS_SECRETS {
            for (slot, value) in slots(&mut cfg.clone()) {
                let Some((owner, name)) = slot.split_once('/').filter(|_| !value.is_empty()) else { continue };
                let at = cfg.accounts.iter().position(|a| a.id.to_string() == owner);
                let api = match at { Some(i) => &mut json["accounts"][i]["api"], None => &mut json["byok"] };
                api[format!("{name}_api_key")] = value.as_str().into();
            }
        }
        if !next.is_empty() {
            json["credential_refs"] = serde_json::to_value(&next)?;
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut tmp, &json)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    })();
    if result.is_err() {
        cleanup(store, staged.into_iter());
    } else {
        cleanup(
            store,
            old.into_values()
                .filter(|id| !next.values().any(|v| v == id)),
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProviderKind;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Fake {
        entries: RefCell<BTreeMap<Uuid, String>>,
        locked: Cell<bool>,
    }

    impl Store for Fake {
        fn get(&self, id: Uuid) -> Result<Option<String>> {
            ensure!(!self.locked.get(), "locked");
            Ok(self.entries.borrow().get(&id).cloned())
        }

        fn put(&self, id: Uuid, value: &str) -> Result<()> {
            ensure!(value != "reject", "write failed");
            self.entries.borrow_mut().insert(id, value.to_owned());
            Ok(())
        }

        fn remove(&self, id: Uuid) -> Result<()> {
            self.entries.borrow_mut().remove(&id);
            Ok(())
        }
    }

    #[test]
    fn legacy_keys_migrate_and_follow_account_ids() -> Result<()> {
        let store = Fake::default();
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.json");
        let mut cfg = AppConfig::default();
        cfg.add_account(ProviderKind::OpenAiByok, "Gateway", "custom")?;
        let mut legacy = serde_json::to_value(cfg)?;
        legacy["byok"]["openai_api_key"] = "fake-default".into();
        legacy["byok"]["anthropic_api_key"] = "fake-anthropic".into();
        legacy["byok"]["gemini_api_key"] = "fake-gemini".into();
        legacy["byok"]["freebuff_api_key"] = "fake-freebuff".into();
        legacy["accounts"][0]["api"]["openai_api_key"] = "fake-named".into();
        fs::write(&path, legacy.to_string())?;
        let cfg = decode(&fs::read_to_string(&path)?, &store)?;
        assert!(!serde_json::to_string(&cfg)?.contains("fake-"));
        save(&cfg, &path, &store)?;
        let raw = fs::read_to_string(&path)?;
        assert!(!raw.contains("fake-"));
        assert_eq!(store.entries.borrow().len(), 5);
        let mut cfg = decode(&raw, &store)?;
        assert_eq!(cfg.byok.openai_api_key, "fake-default");
        assert_eq!(cfg.byok.anthropic_api_key, "fake-anthropic");
        assert_eq!(cfg.byok.gemini_api_key, "fake-gemini");
        assert_eq!(cfg.byok.freebuff_api_key, "fake-freebuff");
        cfg.accounts[0].name = "Renamed".into();
        cfg.byok.openai_api_key = "fake-new".into();
        cfg.byok.gemini_api_key.clear();
        save(&cfg, &path, &store)?;
        let mut cfg = decode(&fs::read_to_string(&path)?, &store)?;
        assert_eq!(cfg.accounts[0].api.openai_api_key, "fake-named");
        assert_eq!(cfg.byok.openai_api_key, "fake-new");
        assert!(cfg.byok.gemini_api_key.is_empty());
        cfg.accounts.clear();
        save(&cfg, &path, &store)?;
        assert_eq!(store.entries.borrow().len(), 3);
        Ok(())
    }

    /// Un coffre qui répond « oui » sans rien garder.
    struct Forgetful;
    impl Store for Forgetful {
        fn get(&self, _: Uuid) -> Result<Option<String>> { Ok(None) }
        fn put(&self, _: Uuid, _: &str) -> Result<()> { Ok(()) }
        fn remove(&self, _: Uuid) -> Result<()> { Ok(()) }
    }

    #[test]
    fn a_key_is_read_back_before_leaving_the_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.json");
        let old = r#"{"byok":{"openai_api_key":"fake-old"}}"#;
        fs::write(&path, old)?;
        let mut cfg = AppConfig::default();
        cfg.byok.openai_api_key = "fake-old".into();
        assert!(save(&cfg, &path, &Forgetful).is_err());
        assert_eq!(fs::read_to_string(&path)?, old);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn without_a_store_the_keys_stay_readable_by_the_user_only() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.json");
        let mut cfg = AppConfig::default();
        cfg.byok.gemini_api_key = "fake-g".into();
        save(&cfg, &path, &SystemStore)?;
        assert_eq!(decode(&fs::read_to_string(&path)?, &SystemStore)?.byok.gemini_api_key, "fake-g");
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o077, 0);
        Ok(())
    }

    #[test]
    fn failure_rolls_back_staged_keys_and_keeps_previous_file() -> Result<()> {
        let store = Fake::default();
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.json");
        let mut cfg = AppConfig::default();
        cfg.byok.openai_api_key = "original".into();
        save(&cfg, &path, &store)?;
        let original = fs::read_to_string(&path)?;
        cfg.byok.anthropic_api_key = "staged".into();
        cfg.byok.openai_api_key = "reject".into();
        assert!(save(&cfg, &path, &store).is_err());
        assert_eq!(fs::read_to_string(&path)?, original);
        assert_eq!(store.entries.borrow().len(), 1);
        assert_eq!(decode(&original, &store)?.byok.openai_api_key, "original");
        store.locked.set(true);
        let locked = decode(&original, &store)?;
        assert!(locked.credentials_unavailable);
        assert!(save(&locked, &path, &store).is_err());
        assert_eq!(fs::read_to_string(&path)?, original);
        Ok(())
    }

    #[test]
    fn failed_migration_leaves_the_legacy_file_intact() -> Result<()> {
        let store = Fake::default();
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.json");
        let mut legacy = serde_json::to_value(AppConfig::default())?;
        legacy["byok"]["openai_api_key"] = "reject".into();
        let raw = legacy.to_string();
        fs::write(&path, &raw)?;
        assert!(save(&decode(&raw, &store)?, &path, &store).is_err());
        assert_eq!(fs::read_to_string(&path)?, raw);
        assert!(store.entries.borrow().is_empty());
        Ok(())
    }

    #[test]
    #[ignore = "creates and removes a dummy credential in the current OS keyring"]
    fn native_store_round_trip() -> Result<()> {
        let id = Uuid::new_v4();
        let store = SystemStore;
        store.put(id, "buadive-test")?;
        let read = store.get(id);
        store.remove(id)?;
        assert_eq!(read?.as_deref(), Some("buadive-test"));
        assert!(store.get(id)?.is_none());
        Ok(())
    }
}
