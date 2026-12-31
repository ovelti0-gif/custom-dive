//! Mises à jour, depuis notre dépôt et lui seul (`brand::REPOSITORY`).
//!
//! - Rien n'est demandé au réseau sans un clic sur « Vérifier ». L'application ne contient aucun jeton.
//! - Aujourd'hui, une nouvelle version s'ouvre dans le navigateur : rien n'est téléchargé ni installé d'ici.
//! - Le jour où notre clé de signature est posée (`PINNED_RELEASE_PUBKEY_HEX`), `download` prend le relais, toujours sur un clic :
//!   un programme n'est installé que si sa signature Ed25519, faite avec la clé gardée hors ligne, couvre sa version,
//!   son nom, sa taille et son empreinte, revérifiée juste avant l'installation.
//!
//! Pour publier : `CustomDive.exe release-keygen --out clé`, mettre la clé publique dans `PINNED_RELEASE_PUBKEY_HEX`,
//! `CustomDive.exe sign-release --key clé --tag v1.2.3 --file Custom-Dive-Setup.exe`, déposer les deux fichiers et `version.json` : `{ "version": "1.2.3", "sha256": "…", "size": 123 }`.

use crate::package::{self, ASSET};
use buadive_core::brand::{NAME, REPOSITORY, VERSION};
use anyhow::{anyhow, ensure, Context, Result};
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::io::AsyncWriteExt;

const LIMIT: u64 = 128 * 1024 * 1024;
const SIG_LIMIT: u64 = 4096;

/// Fichiers de la branche principale : `version.json`, l'installateur, et sa signature quand notre clé sera posée.
fn link(file: &str) -> String { format!("{REPOSITORY}/raw/main/{file}") }
/// Le fichier de signature porte le nom de l'installateur, suivi de `.sig`.
fn sig_asset() -> String { format!("{ASSET}.sig") }

/// Compile-time pinned Ed25519 public key (64 hex chars = 32 raw bytes) whose private key
/// is kept strictly **off GitHub** (generated via `release-keygen`).
/// Can also be injected at release build time via `CUSTOM_DIVE_RELEASE_PUBKEY=<64-hex>`.
const PINNED_RELEASE_PUBKEY_HEX: &str = "";

pub fn pinned_release_pubkey() -> Result<Option<[u8; 32]>> {
    let raw = option_env!("CUSTOM_DIVE_RELEASE_PUBKEY")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(PINNED_RELEASE_PUBKEY_HEX)
        .trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let bytes = decode_hex(raw).context("Invalid pinned Ed25519 release public key hex")?;
    let key: [u8; 32] = bytes
        .try_into()
        .map_err(|_| anyhow!("Pinned Ed25519 public key must be 32 bytes (64 hex chars)"))?;
    Ok(Some(key))
}

/// Canonical domain-separated signing payload preventing rollback, relabeling, and substitution.
pub fn canonical_release_payload(tag: &str, asset: &str, size: u64, sha256_hex: &str) -> Vec<u8> {
    format!(
        "custom-dive-release-v1\ntag={}\nasset={}\nsize={}\nsha256={}\n",
        tag.trim(),
        asset.trim(),
        size,
        sha256_hex.trim().to_ascii_lowercase()
    )
    .into_bytes()
}

/// Parses a detached `.sig` file (accepts either 128 hex chars or base64 for the 64-byte Ed25519
/// signature, ignoring blank lines and `#` comment lines).
pub fn parse_signature_bytes(raw: &str) -> Result<[u8; 64]> {
    let token = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .context("Release signature file is empty")?;
    let bytes = if token.len() == 128 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        decode_hex(token)?
    } else {
        base64::engine::general_purpose::STANDARD
            .decode(token)
            .context("Release signature is neither valid hex nor base64")?
    };
    bytes
        .try_into()
        .map_err(|_| anyhow!("Ed25519 signature must be exactly 64 bytes"))
}

/// Verifies an Ed25519 release signature against the canonical payload.
pub fn verify_release_signature(
    pubkey: &[u8; 32],
    tag: &str,
    asset: &str,
    size: u64,
    sha256_hex: &str,
    signature: &[u8; 64],
) -> Result<()> {
    let payload = canonical_release_payload(tag, asset, size, sha256_hex);
    let verifier = UnparsedPublicKey::new(&ED25519, pubkey);
    verifier
        .verify(&payload, signature)
        .map_err(|_| anyhow!("Release Ed25519 signature verification failed"))
}

/// Generates a new off-GitHub Ed25519 signing keypair and writes the PKCS#8 private key to `out`.
/// Returns the 64-char hex public key to embed in `PINNED_RELEASE_PUBKEY_HEX` or `CUSTOM_DIVE_RELEASE_PUBKEY`.
pub fn generate_signing_keypair(out: &Path) -> Result<String> {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|_| anyhow!("Failed to generate Ed25519 signing keypair"))?;
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
        .map_err(|_| anyhow!("Generated Ed25519 PKCS#8 keypair failed validation"))?;
    let pub_hex = encode_hex(kp.public_key().as_ref());
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let encoded_priv = format!(
        "# {NAME} offline Ed25519 release signing private key (KEEP OFF GITHUB!)\n# pubkey={pub_hex}\n{}\n",
        base64::engine::general_purpose::STANDARD.encode(pkcs8.as_ref())
    );
    std::fs::write(out, encoded_priv)
        .with_context(|| format!("Failed to write private key to {}", out.display()))?;
    Ok(pub_hex)
}

/// Signs a built installer offline using a PKCS#8 private key file created by `generate_signing_keypair`,
/// writing `<installer>.sig` right beside it (or to `sig_out`).
pub fn sign_release_file(
    key_path: &Path,
    tag: &str,
    installer_path: &Path,
    sig_out: Option<&Path>,
) -> Result<(PathBuf, String)> {
    let raw_key = std::fs::read_to_string(key_path)
        .with_context(|| format!("Could not read signing key {}", key_path.display()))?;
    let b64 = raw_key
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .context("Signing key file is empty")?;
    let pkcs8 = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .context("Signing key file is not valid base64 PKCS#8")?;
    let kp = Ed25519KeyPair::from_pkcs8(&pkcs8)
        .map_err(|_| anyhow!("Invalid Ed25519 PKCS#8 private key"))?;

    let meta = std::fs::metadata(installer_path)
        .with_context(|| format!("Could not stat installer {}", installer_path.display()))?;
    let size = meta.len();
    let asset = installer_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(ASSET);
    let mut file = std::fs::File::open(installer_path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    let sha256_hex = format!("{:x}", hasher.finalize());

    let payload = canonical_release_payload(tag, asset, size, &sha256_hex);
    let sig = kp.sign(&payload);
    let sig_hex = encode_hex(sig.as_ref());

    let dest = sig_out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(format!("{}.sig", installer_path.display())));
    let content = format!(
        "# custom-dive-release-v1 tag={tag} asset={asset} size={size} sha256={sha256_hex}\n{sig_hex}\n"
    );
    std::fs::write(&dest, content)
        .with_context(|| format!("Could not write signature to {}", dest.display()))?;
    Ok((dest, sha256_hex))
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn decode_hex(s: &str) -> Result<Vec<u8>> {
    ensure!(s.len() % 2 == 0, "Hex string must have even length");
    let mut out = Vec::with_capacity(s.len() / 2);
    for chunk in s.as_bytes().chunks_exact(2) {
        let hex = std::str::from_utf8(chunk)?;
        out.push(u8::from_str_radix(hex, 16)?);
    }
    Ok(out)
}

/// Ce que dit `version.json` sur la branche principale du dépôt. `size` ne sert qu'à l'installation signée.
#[derive(Deserialize)]
struct Release { version: String, sha256: String, #[serde(default)] size: u64 }

/// La version publiée, si elle est plus récente que celle-ci.
fn newer(rel: &Release) -> Result<Option<Version>> {
    let version = Version::parse(rel.version.trim_start_matches('v')).map_err(|_| anyhow!("Unexpected version name"))?;
    ensure!(rel.sha256.len() == 64 && rel.sha256.bytes().all(|b| b.is_ascii_hexdigit()), "Invalid installer digest");
    Ok((version.pre.is_empty() && version.build.is_empty() && version > Version::parse(VERSION)?).then_some(version))
}

struct Pending {
    file: PathBuf,
    hash: String,
    version: Version,
}
static PENDING: parking_lot::Mutex<Option<Pending>> = parking_lot::Mutex::new(None);
static RESTART: AtomicBool = AtomicBool::new(false);

/// Best-effort startup cleanup of leftover update downloads and previous-version backups.
pub fn cleanup_stale() {
    if let Ok(dir) = package::updates_dir() {
        cleanup_stale_in(&dir, None);
    }
    #[cfg(windows)]
    if let Ok(target) = package::installed_path() {
        if let Some(folder) = target.parent() {
            cleanup_previous_exes(folder);
        }
    }
}

fn cleanup_stale_in(updates_dir: &Path, keep_file: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(updates_dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if keep_file.is_some_and(|k| k == path) {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) == Some("download") {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(windows)]
fn cleanup_previous_exes(install_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(install_dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let lower = name.to_ascii_lowercase();
        let stem = buadive_core::brand::EXE.trim_end_matches(".exe").to_ascii_lowercase();
        let stale_backup = lower.ends_with(".exe") && (lower.starts_with(&format!("{stem}.previous.")) || lower.starts_with(&format!("{stem}.failed.")));
        if stale_backup {
            let _ = std::fs::remove_file(path);
        }
    }
}

static FOUND: parking_lot::Mutex<Option<Version>> = parking_lot::Mutex::new(None);

/// Notre clé est posée : l'installation signée peut se faire d'ici. Sinon, la page du projet s'ouvre dans le navigateur.
pub fn installs() -> bool { matches!(pinned_release_pubkey(), Ok(Some(_))) }
/// La version plus récente trouvée par `check`.
pub fn found() -> Option<String> { FOUND.lock().as_ref().map(ToString::to_string) }
pub fn page() -> String { REPOSITORY.into() }

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().https_only(true).user_agent(format!("{}/{VERSION}", NAME.replace(' ', "-"))).timeout(Duration::from_secs(300)).build()?)
}
async fn latest() -> Result<Release> {
    let answer = client()?.get(link("version.json")).timeout(Duration::from_secs(15)).send().await?.error_for_status()?;
    ensure!(answer.content_length().is_none_or(|n| n <= SIG_LIMIT), "Unexpected response size");
    Ok(answer.json().await?)
}

/// Regarde s'il y a une version plus récente. Ne télécharge et n'installe rien, et ne se plaint jamais.
pub async fn check() -> String {
    match latest().await.and_then(|rel| newer(&rel)) {
        Ok(next) => {
            let text = next.as_ref().map_or_else(|| "You have the latest version.".into(), |v| format!("Version {v} is available."));
            *FOUND.lock() = next;
            text
        }
        Err(e) => { tracing::info!("Update check: {e:#}"); "Could not reach the page right now. Try again later.".into() }
    }
}

/// Télécharge la version trouvée, après un clic. La signature est vérifiée avant et après le téléchargement.
pub async fn download() -> Result<String> {
    static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = LOCK.lock().await;
    let key = pinned_release_pubkey()?.context("No release key")?;
    let next = latest().await?;
    let version = newer(&next)?.context("You have the latest version.")?;
    ensure!((1..=LIMIT).contains(&next.size), "Unexpected installer size");
    let (tag, hash) = (format!("v{version}"), next.sha256.to_ascii_lowercase());
    let client = client()?;
    let raw = client.get(link(&sig_asset())).timeout(Duration::from_secs(15)).send().await?.error_for_status()?.bytes().await?;
    ensure!(raw.len() as u64 <= SIG_LIMIT, "Unexpected signature file size");
    let signature = parse_signature_bytes(std::str::from_utf8(&raw).context("Signature file is not UTF-8")?)?;
    verify_release_signature(&key, &tag, ASSET, next.size, &hash, &signature)?;
    let dir = package::updates_dir()?;
    tokio::fs::create_dir_all(&dir).await?;
    let file = dir.join(format!("{}.download", std::process::id()));
    let done = async {
        let mut response = client.get(link(ASSET)).send().await?.error_for_status()?;
        let mut out = tokio::fs::File::create(&file).await?;
        let (mut sha, mut size) = (Sha256::new(), 0);
        while let Some(chunk) = response.chunk().await? {
            size += chunk.len() as u64;
            ensure!(size <= next.size, "Unexpected response size");
            sha.update(&chunk);
            out.write_all(&chunk).await?;
        }
        out.flush().await?;
        drop(out);
        verify_release_signature(&key, &tag, ASSET, size, &format!("{:x}", sha.finalize()), &signature)
    }.await;
    if let Err(e) = done { let _ = tokio::fs::remove_file(&file).await; return Err(e); }
    let text = format!("Version {version} ready");
    *PENDING.lock() = Some(Pending { file, hash, version });
    Ok(text)
}

pub fn ready() -> bool {
    PENDING.lock().is_some()
}
pub fn restart() {
    RESTART.store(true, Ordering::Release);
}
pub fn finish() -> Result<()> {
    let Some(next) = PENDING.lock().take() else {
        return Ok(());
    };
    // Fermer l'application n'installe rien : il faut avoir cliqué sur « Installer et redémarrer ».
    if !RESTART.load(Ordering::Acquire) { let _ = std::fs::remove_file(next.file); return Ok(()); }
    install(next, true)
}

#[cfg(unix)]
fn install(next: Pending, restart: bool) -> Result<()> {
    let result = match package::installed_path() {
        Err(err) if restart => Err(err),
        Err(_) => Ok(()),
        Ok(target) => verify_file(&next.file, &next.hash)
            .and_then(|_| package::replace_bundle(&target, &next.file))
            .and_then(|_| if restart { package::launch(&target) } else { Ok(()) }),
    };
    let _ = std::fs::remove_file(next.file);
    result
}

#[cfg(windows)]
fn same_exe_path(a: &Path, b: &Path) -> bool {
    fn norm(p: &Path) -> String {
        let resolved = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let s = resolved.to_string_lossy();
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_ascii_lowercase()
    }
    norm(a) == norm(b)
}

#[cfg(windows)]
fn install(next: Pending, restart: bool) -> Result<()> {
    let target = package::installed_path()?;
    let current = std::env::current_exe()?;
    let installed = same_exe_path(&current, &target);
    tracing::info!(
        "updates::install: version={} installed={} restart={} current={} target={}",
        next.version,
        installed,
        restart,
        current.display(),
        target.display()
    );
    if !installed && !restart {
        let _ = std::fs::remove_file(next.file);
        return Ok(());
    }
    if !installed {
        verify_file(&next.file, &next.hash)?;
        package::setup(&next.file, true)?;
        let _ = std::fs::remove_file(next.file);
        return Ok(());
    }
    replace_image(&target, &next.file, &next.hash, restart)
}

#[cfg(windows)]
fn replace_image(
    target: &Path,
    staged: &Path,
    hash: &str,
    restart: bool,
) -> Result<()> {
    verify_file(staged, hash)?;
    // Rename our own image on exit. Never overwrite another running application.
    let backup = target.with_extension(format!("previous.{}.exe", std::process::id()));
    let _ = std::fs::remove_file(&backup);
    package::rename_with_retry(target, &backup)?;
    if let Err(err) = package::rename_with_retry(staged, target) {
        let _ = package::rename_with_retry(&backup, target);
        return Err(err.into());
    }
    if restart {
        if let Err(err) = package::launch_app(target) {
            let failed = target.with_extension(format!("failed.{}.exe", std::process::id()));
            let _ = std::fs::remove_file(&failed);
            let _ = package::rename_with_retry(target, &failed);
            let _ = package::rename_with_retry(&backup, target);
            let _ = std::fs::remove_file(&failed);
            return Err(err);
        }
    }
    Ok(())
}

fn verify_file(file: &Path, expected: &str) -> Result<()> {
    let mut input = std::fs::File::open(file)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut input, &mut hash)?;
    ensure!(
        format!("{:x}", hash.finalize()) == expected,
        "Update changed after download"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_with_a_checksum_is_offered() -> Result<()> {
        let rel = |v: &str| -> Release { serde_json::from_value(serde_json::json!({ "version": v, "sha256": "a".repeat(64) })).unwrap() };
        assert!(newer(&rel("0.0.1"))?.is_none() && newer(&rel("99.0.0-beta.1"))?.is_none() && newer(&rel(VERSION))?.is_none());
        assert_eq!(newer(&rel("v99.0.0"))?.unwrap(), Version::new(99, 0, 0));
        assert!(newer(&rel("../other")).is_err());
        assert!(newer(&Release { version: "99.0.0".into(), sha256: "abc".into(), size: 0 }).is_err());
        assert_eq!(link("version.json"), "https://github.com/ovelti0-gif/custom-dive/raw/main/version.json");
        Ok(())
    }

    #[tokio::test]
    async fn without_our_key_nothing_is_downloaded() {
        if !installs() { assert!(download().await.is_err()); }
    }

    #[test]
    fn ed25519_release_signing_rejects_tampered_binary_wrong_tag_and_forged_key() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("custom-dive-ed25519-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let key_path = dir.join("release.key");
        let other_key_path = dir.join("attacker.key");
        let installer = dir.join(ASSET);
        std::fs::write(&installer, b"legitimate-installer-bytes")?;

        let pub_hex = generate_signing_keypair(&key_path)?;
        let other_pub_hex = generate_signing_keypair(&other_key_path)?;
        let pubkey: [u8; 32] = decode_hex(&pub_hex)?.try_into().unwrap();
        let other_pubkey: [u8; 32] = decode_hex(&other_pub_hex)?.try_into().unwrap();

        let (sig_path, sha_hex) = sign_release_file(&key_path, "v3.0.0", &installer, None)?;
        let sig = parse_signature_bytes(&std::fs::read_to_string(&sig_path)?)?;
        let size = std::fs::metadata(&installer)?.len();

        // 1. Valid signature passes
        verify_release_signature(&pubkey, "v3.0.0", ASSET, size, &sha_hex, &sig)?;
        // 2. Compromised GitHub account substituting malicious bytes + matching SHA-256 fails!
        let evil_hash = format!("{:x}", Sha256::digest(b"malware-bytes"));
        assert!(verify_release_signature(&pubkey, "v3.0.0", ASSET, 13, &evil_hash, &sig).is_err());
        // 3. Version rollback / tag relabeling fails!
        assert!(verify_release_signature(&pubkey, "v3.0.1", ASSET, size, &sha_hex, &sig).is_err());
        // 4. Signature verified against wrong public key fails!
        assert!(verify_release_signature(&other_pubkey, "v3.0.0", ASSET, size, &sha_hex, &sig).is_err());

        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn update_rejects_tampering_and_restores_unlaunchable_replacements() -> Result<()> {
        let root = std::env::temp_dir().join(format!("custom-dive-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let current = root.join("CustomDive.exe");
        let staged = root.join("release.download");
        let hash = format!("{:x}", Sha256::digest(b"next"));
        std::fs::write(&current, b"original")?;
        std::fs::write(&staged, b"corrupt")?;
        assert!(replace_image(&current, &staged, &hash, false).is_err());
        assert_eq!(std::fs::read(&current)?, b"original");
        std::fs::write(&staged, b"next")?;
        assert!(replace_image(&current, &staged, &hash, true).is_err());
        assert_eq!(std::fs::read(&current)?, b"original");
        std::fs::write(&staged, b"next")?;
        replace_image(&current, &staged, &hash, false)?;
        assert_eq!(std::fs::read(&current)?, b"next");
        cleanup_previous_exes(&root);
        assert!(current.exists());
        assert_eq!(std::fs::read_dir(&root)?.count(), 1);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn same_exe_path_ignores_windows_case_and_verbatim_prefix() {
        let a = Path::new(r"C:\Users\Alice\AppData\Local\Programs\Custom Dive\CustomDive.exe");
        let b = Path::new(r"\\?\c:\users\alice\appdata\local\programs\custom dive\CUSTOMDIVE.EXE");
        assert!(same_exe_path(a, b));
        assert!(!same_exe_path(a, Path::new(r"C:\Temp\CustomDive.exe")));
    }

    #[test]
    fn cleanup_stale_removes_leftover_downloads_only() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("custom-dive-stale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let old = dir.join("1234.download");
        let active = dir.join("5678.download");
        let keep = dir.join("notes.txt");
        std::fs::write(&old, b"old")?;
        std::fs::write(&active, b"active")?;
        std::fs::write(&keep, b"keep")?;
        cleanup_stale_in(&dir, Some(&active));
        assert!(!old.exists());
        assert!(active.exists());
        assert!(keep.exists());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
