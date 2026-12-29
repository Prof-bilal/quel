//! Worktree secret discovery for Warden policies.
//!
//! Warden natively masks `.env*`, `id_rsa*`, `id_ed25519*`, `*.pem` and `*.key` (verified live) but
//! it does NOT mask `.envrc`, `.npmrc`, `.pypirc`, `.netrc`, `credentials.json`, tfstate, `*.p12`, ...
//! and it skips `vendor/`, `node_modules/`, `.venv/` and `target/` entirely. This module finds the
//! files Warden would miss so they can be passed as `filesystem.deny` entries.
//!
//! Results are cached per canonical worktree and validated by `stat`-ing every directory that was
//! visited, so a secret added in a nested directory invalidates the cache (a root-only mtime check
//! would never notice it).

use super::warden::{
    contains_forbidden_mount_component, is_sensitive_filename, is_sensitive_symlink_target,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::SystemTime;

/// Directories never walked (dependency / VCS trees: huge and not user secrets).
const WALK_SKIP: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".cargo",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    "Pods",
];

/// Directories Warden's native masking does not look into (verified live): a native-pattern file
/// found below one of these still needs an explicit deny.
const NATIVE_BLIND_DIRS: &[&str] = &["vendor", "node_modules", ".venv", "target"];

const MAX_DEPTH: usize = 12;
const MAX_ENTRIES: usize = 400_000;
const MAX_CACHE_ENTRIES: usize = 64;
const SNIFF_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecretScan {
    /// Files Warden will NOT mask on its own: must be passed as `filesystem.deny`.
    pub extra_masks: Vec<PathBuf>,
    /// Count of files Warden masks natively (informational).
    pub native_masked: usize,
    /// Native-blind directories (`node_modules`, `target`, `.venv`, `vendor`) skipped without walking.
    pub blind_dirs_skipped: Vec<PathBuf>,
    /// `true` when the walk hit the entry budget (results are a lower bound).
    pub truncated: bool,
}

struct CachedScan {
    dirs: Vec<(PathBuf, SystemTime)>,
    scan: SecretScan,
    deny_masks: Vec<PathBuf>,
}

static SCAN_CACHE: LazyLock<RwLock<HashMap<PathBuf, CachedScan>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

fn cache_is_fresh(cached: &CachedScan) -> bool {
    cached.dirs.iter().all(|(dir, mtime)| {
        std::fs::metadata(dir)
            .and_then(|m| m.modified())
            .is_ok_and(|now| now == *mtime)
    })
}

/// Scan `worktree` (canonicalized) for secret files Warden does not mask natively.
pub fn scan_worktree_secrets(worktree: &Path) -> SecretScan {
    scan_worktree_secrets_bundle(worktree).0
}

/// Return every sensitive path inside `worktree` that should be explicitly denied in the Warden
/// policy. This includes `.env*`, `*.pem`/`*.key` private keys, and `id_rsa*`/`id_ed25519*` even
/// though Warden's "native" masking is not reliable on every binary version; harmless public
/// certificates are excluded. Uses the same cached directory walk as `scan_worktree_secrets`.
pub fn collect_worktree_secret_masks(worktree: &Path) -> Vec<PathBuf> {
    scan_worktree_secrets_bundle(worktree).1
}

fn scan_worktree_secrets_bundle(worktree: &Path) -> (SecretScan, Vec<PathBuf>) {
    if !worktree.exists() {
        return (SecretScan::default(), Vec::new());
    }
    let root = std::fs::canonicalize(worktree).unwrap_or_else(|_| worktree.to_path_buf());
    if let Ok(cache) = SCAN_CACHE.read()
        && let Some(hit) = cache.get(&root)
        && cache_is_fresh(hit)
    {
        return (hit.scan.clone(), hit.deny_masks.clone());
    }
    let mut scan = SecretScan::default();
    let mut dirs = Vec::new();
    let mut deny_masks = Vec::new();
    let mut budget = MAX_ENTRIES;
    walk(
        &root,
        0,
        false,
        &mut scan,
        &mut dirs,
        &mut deny_masks,
        &mut budget,
    );
    // F4: Mask `.git/config` whenever it embeds remote tokens (`https://user:token@...` or `ghp_`).
    let git_config = root.join(".git").join("config");
    if git_config.is_file()
        && let Ok(raw) = std::fs::read_to_string(&git_config)
        && git_config_has_embedded_secret(&raw)
    {
        if let Ok(canon) = std::fs::canonicalize(&git_config) {
            scan.extra_masks.push(canon.clone());
            deny_masks.push(canon);
        }
    }
    scan.extra_masks.sort();
    scan.extra_masks.dedup();
    deny_masks.sort();
    deny_masks.dedup();
    if let Ok(mut cache) = SCAN_CACHE.write() {
        if cache.len() >= MAX_CACHE_ENTRIES {
            cache.clear();
        }
        cache.insert(
            root,
            CachedScan {
                dirs,
                scan: scan.clone(),
                deny_masks: deny_masks.clone(),
            },
        );
    }
    (scan, deny_masks)
}

/// Drop every cached scan (used by tests and after a guard restore).
pub fn clear_secret_scan_cache() {
    if let Ok(mut cache) = SCAN_CACHE.write() {
        cache.clear();
    }
}

/// F4: Detect embedded credentials inside `.git/config` (`https://user:token@...`, `ghp_`, `oauth2:`).
fn git_config_has_embedded_secret(raw: &str) -> bool {
    for line in raw.lines() {
        let lower = line.trim().to_ascii_lowercase();
        if lower.contains("ghp_")
            || lower.contains("gho_")
            || lower.contains("glpat-")
            || lower.contains("oauth2:")
            || lower.contains("x-access-token:")
        {
            return true;
        }
        if let Some(pos) = lower.find("://") {
            let after_scheme = &lower[pos + 3..];
            if let Some(at) = after_scheme.find('@') {
                let auth = &after_scheme[..at];
                if auth.contains(':') && !auth.contains('/') {
                    return true;
                }
            }
        }
    }
    false
}

fn walk(
    dir: &Path,
    depth: usize,
    native_blind: bool,
    scan: &mut SecretScan,
    dirs: &mut Vec<(PathBuf, SystemTime)>,
    deny_masks: &mut Vec<PathBuf>,
    budget: &mut usize,
) {
    if depth > MAX_DEPTH {
        scan.truncated = true;
        return;
    }
    if let Ok(mtime) = std::fs::metadata(dir).and_then(|m| m.modified()) {
        dirs.push((dir.to_path_buf(), mtime));
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if *budget == 0 {
            scan.truncated = true;
            return;
        }
        *budget -= 1;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            let sensitive = is_sensitive_filename(&name)
                || std::fs::read_link(&path)
                    .ok()
                    .is_some_and(|raw| is_sensitive_symlink_target(&raw))
                || std::fs::canonicalize(&path)
                    .ok()
                    .is_some_and(|res| is_sensitive_symlink_target(&res));
            if sensitive {
                scan.extra_masks.push(path.clone());
                deny_masks.push(path);
            }
            // Never recurse into symlinked directories.
            continue;
        }
        if ft.is_dir() {
            // Check NATIVE_BLIND_DIRS before WALK_SKIP so blind-spot reporting stays
            // accurate without walking huge dependency/build trees unnecessarily.
            let is_blind_dir = NATIVE_BLIND_DIRS.contains(&name.as_str());
            if WALK_SKIP.contains(&name.as_str()) {
                if is_blind_dir {
                    scan.blind_dirs_skipped.push(path);
                }
                continue;
            }
            let blind = native_blind || is_blind_dir;
            walk(&path, depth + 1, blind, scan, dirs, deny_masks, budget);
        } else {
            match classify_file(&path, &name, native_blind) {
                SecretClass::None => {}
                SecretClass::Native => {
                    scan.native_masked += 1;
                    let lower = name.to_ascii_lowercase();
                    let key_blob = lower.ends_with(".pem") || lower.ends_with(".key");
                    if !key_blob || sniff(&path).contains("PRIVATE KEY") {
                        deny_masks.push(path);
                    }
                }
                SecretClass::Extra => {
                    scan.extra_masks.push(path.clone());
                    deny_masks.push(path);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretClass {
    /// Not a secret.
    None,
    /// A secret Warden masks natively (no explicit deny needed).
    Native,
    /// A secret Warden would expose: needs an explicit deny.
    Extra,
}

fn sniff(path: &Path) -> String {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else {
        return String::new();
    };
    let mut buf = vec![0u8; SNIFF_BYTES];
    let n = f.read(&mut buf).unwrap_or(0);
    buf.truncate(n);
    String::from_utf8_lossy(&buf).into_owned()
}

fn parent_name(path: &Path) -> String {
    path.parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Classify one regular file. `native_blind` is `true` below `vendor/`, `.venv/`, ... where
/// Warden's own masking does not look.
pub fn classify_file(path: &Path, name: &str, native_blind: bool) -> SecretClass {
    let lower = name.to_ascii_lowercase();

    // 1. Patterns Warden masks natively.
    if is_sensitive_filename(name) {
        if !native_blind {
            return SecretClass::Native;
        }
        // Below a native-blind dir only deny real secrets (public certs / keys are harmless).
        let is_key_blob = lower.ends_with(".pem") || lower.ends_with(".key");
        if is_key_blob && !sniff(path).contains("PRIVATE KEY") {
            return SecretClass::None;
        }
        return SecretClass::Extra;
    }

    // 2. Patterns Warden does NOT mask.
    let by_name = matches!(
        lower.as_str(),
        ".envrc"
            | ".pypirc"
            | ".netrc"
            | "_netrc"
            | ".git-credentials"
            | ".dockercfg"
            | ".htpasswd"
            | "credentials.json"
            | "terraform.tfstate"
            | "terraform.tfstate.backup"
    ) || lower.ends_with(".p12")
        || lower.ends_with(".pfx")
        || lower.ends_with(".kdbx")
        || lower.ends_with(".jks")
        || lower.ends_with(".keystore")
        || lower.ends_with(".tfvars")
        || (lower.starts_with("secrets.")
            && matches!(
                lower.rsplit('.').next().unwrap_or(""),
                "yaml" | "yml" | "json" | "toml" | "env"
            ));
    if by_name {
        return SecretClass::Extra;
    }

    // 3. Patterns that need a content check to avoid masking harmless config.
    if lower == ".npmrc" {
        let body = sniff(path);
        if body.contains("_authToken") || body.contains("_auth=") || body.contains("_password") {
            return SecretClass::Extra;
        }
        return SecretClass::None;
    }
    if (lower.starts_with("service-account") || lower.starts_with("service_account"))
        && lower.ends_with(".json")
        && sniff(path).contains("\"private_key\"")
    {
        return SecretClass::Extra;
    }
    if lower == "config.json" && parent_name(path) == ".docker" && sniff(path).contains("\"auth\"")
    {
        return SecretClass::Extra;
    }
    if lower == "config" && parent_name(path) == ".kube" {
        return SecretClass::Extra;
    }
    SecretClass::None
}

/// `true` when any path component is `.ssh`, `.gnupg`, `.aws`, or `.env*` (used by mount checks).
pub fn path_has_forbidden_component(path: &Path) -> bool {
    contains_forbidden_mount_component(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("quel-secrets-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn finds_gap_secrets_warden_does_not_mask_and_ignores_native_and_harmless() {
        clear_secret_scan_cache();
        let wt = tmp();
        std::fs::create_dir_all(wt.join("deploy/nested")).unwrap();
        std::fs::write(wt.join(".env"), "A=1").unwrap(); // native
        std::fs::write(wt.join("deploy/nested/.envrc"), "export X=1").unwrap();
        std::fs::write(wt.join("credentials.json"), "{}").unwrap();
        std::fs::write(wt.join("infra.p12"), "bin").unwrap();
        std::fs::write(wt.join("terraform.tfstate"), "{}").unwrap();
        std::fs::write(wt.join(".npmrc"), "//registry.npmjs.org/:_authToken=abc").unwrap();
        std::fs::write(wt.join("pub.pem"), "-----BEGIN CERTIFICATE-----").unwrap(); // native
        std::fs::write(wt.join("README.md"), "hello").unwrap();

        let scan = scan_worktree_secrets(&wt);
        let names: Vec<String> = scan
            .extra_masks
            .iter()
            .map(|p| {
                p.strip_prefix(std::fs::canonicalize(&wt).unwrap())
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert!(
            names.contains(&"deploy/nested/.envrc".to_string()),
            "{names:?}"
        );
        assert!(names.contains(&"credentials.json".to_string()));
        assert!(names.contains(&"infra.p12".to_string()));
        assert!(names.contains(&"terraform.tfstate".to_string()));
        assert!(names.contains(&".npmrc".to_string()));
        assert!(
            !names.contains(&".env".to_string()),
            "native-masked .env must not be denied"
        );
        assert!(!names.contains(&"pub.pem".to_string()));
        assert!(scan.native_masked >= 2);
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn harmless_npmrc_is_not_masked_but_token_npmrc_is() {
        clear_secret_scan_cache();
        let wt = tmp();
        std::fs::write(
            wt.join(".npmrc"),
            "registry=https://registry.npmjs.org/\nsave-exact=true\n",
        )
        .unwrap();
        assert!(scan_worktree_secrets(&wt).extra_masks.is_empty());
        std::fs::write(
            wt.join(".npmrc"),
            "//registry.npmjs.org/:_authToken=npm_xxx\n",
        )
        .unwrap();
        // Rewrite does not change the dir mtime on all filesystems: force a fresh scan.
        clear_secret_scan_cache();
        assert_eq!(scan_worktree_secrets(&wt).extra_masks.len(), 1);
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn env_inside_native_blind_dirs_is_denied_but_public_certs_are_not() {
        clear_secret_scan_cache();
        let wt = tmp();
        std::fs::create_dir_all(wt.join("vendor/pkg")).unwrap();
        std::fs::write(wt.join("vendor/pkg/.env"), "K=1").unwrap();
        std::fs::write(wt.join("vendor/pkg/ca.pem"), "-----BEGIN CERTIFICATE-----").unwrap();
        std::fs::write(
            wt.join("vendor/pkg/id.key"),
            "-----BEGIN PRIVATE KEY-----\nabc",
        )
        .unwrap();
        let scan = scan_worktree_secrets(&wt);
        let root = std::fs::canonicalize(&wt).unwrap();
        assert!(scan.extra_masks.contains(&root.join("vendor/pkg/.env")));
        assert!(scan.extra_masks.contains(&root.join("vendor/pkg/id.key")));
        assert!(!scan.extra_masks.contains(&root.join("vendor/pkg/ca.pem")));
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn deny_masks_cover_native_env_and_private_keys_but_not_public_certs() {
        clear_secret_scan_cache();
        let wt = tmp();
        std::fs::write(wt.join(".env"), "S=1").unwrap();
        std::fs::write(wt.join("pub.pem"), "-----BEGIN CERTIFICATE-----").unwrap();
        std::fs::write(wt.join("priv.key"), "-----BEGIN PRIVATE KEY-----\nabc").unwrap();
        let masks = collect_worktree_secret_masks(&wt);
        let root = std::fs::canonicalize(&wt).unwrap();
        assert!(masks.contains(&root.join(".env")), "{masks:?}");
        assert!(masks.contains(&root.join("priv.key")), "{masks:?}");
        assert!(!masks.contains(&root.join("pub.pem")), "{masks:?}");
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn nested_secret_added_after_first_scan_invalidates_cache() {
        clear_secret_scan_cache();
        let wt = tmp();
        std::fs::create_dir_all(wt.join("a/b/c")).unwrap();
        assert!(scan_worktree_secrets(&wt).extra_masks.is_empty());
        // Root mtime does NOT change when a deeply nested file is created. Force a distinct mtime
        // on the nested directory instead of sleeping, so the cache invalidation is deterministic
        // even on filesystems with coarse timestamp granularity.
        let nested = wt.join("a/b/c");
        std::fs::write(nested.join("credentials.json"), "{}").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(30);
        std::fs::File::open(&nested)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let scan = scan_worktree_secrets(&wt);
        assert_eq!(scan.extra_masks.len(), 1, "stale cache hid a nested secret");
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn heavy_dependency_dirs_are_skipped_but_other_build_dirs_are_scanned() {
        clear_secret_scan_cache();
        let wt = tmp();
        for d in ["node_modules/x", "build/out", "dist"] {
            std::fs::create_dir_all(wt.join(d)).unwrap();
        }
        std::fs::write(wt.join("node_modules/x/credentials.json"), "{}").unwrap();
        std::fs::write(wt.join("build/out/credentials.json"), "{}").unwrap();
        std::fs::write(wt.join("dist/terraform.tfstate"), "{}").unwrap();
        let scan = scan_worktree_secrets(&wt);
        assert_eq!(scan.extra_masks.len(), 2, "{:?}", scan.extra_masks);
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn scan_cache_limit_is_bounded_and_clear_invalidates_all_entries() {
        let wt = tmp();
        let wt_canon = std::fs::canonicalize(&wt).unwrap();
        {
            let mut cache = SCAN_CACHE.write().unwrap();
            cache.clear();
            for i in 0..MAX_CACHE_ENTRIES {
                cache.insert(
                    PathBuf::from(format!("/tmp/quel-scan-cache-fill-{i}")),
                    CachedScan {
                        dirs: Vec::new(),
                        scan: SecretScan::default(),
                        deny_masks: Vec::new(),
                    },
                );
            }
            assert_eq!(cache.len(), MAX_CACHE_ENTRIES);
        }
        let scan = scan_worktree_secrets(&wt);
        assert!(scan.extra_masks.is_empty());
        {
            let cache = SCAN_CACHE.read().unwrap();
            assert!(
                cache.len() <= MAX_CACHE_ENTRIES,
                "cache grew past limit: {}",
                cache.len()
            );
            assert!(
                cache.contains_key(&wt_canon),
                "new scan entry missing after limit eviction"
            );
        }
        clear_secret_scan_cache();
        assert!(
            !SCAN_CACHE.read().unwrap().contains_key(&wt_canon),
            "clear_secret_scan_cache did not invalidate test entry"
        );
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_to_sensitive_targets_are_denied_and_harmless_ones_ignored() {
        let base = tmp();
        let wt = base.join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(base.join(".env"), "S=1").unwrap();
        std::fs::write(base.join("doc.txt"), "x").unwrap();
        std::os::unix::fs::symlink(
            "/run/systemd/resolve/stub-resolv.conf",
            wt.join("resolv.conf"),
        )
        .unwrap();
        std::os::unix::fs::symlink(base.join("doc.txt"), wt.join("doc")).unwrap();
        std::os::unix::fs::symlink(base.join(".env"), wt.join("cfg")).unwrap();
        let scan = scan_worktree_secrets(&wt);
        let root = std::fs::canonicalize(&wt).unwrap();
        assert_eq!(scan.extra_masks, vec![root.join("cfg")]);
        let _ = std::fs::remove_dir_all(&base);
    }
}

// ---- Consolidated OS keychain secret store (moved from crate::secrets) ----
use crate::traits::{SecretBackendKind, SecretError, SecretStore};
use async_trait::async_trait;
use std::sync::Arc;
use zeroize::Zeroizing;

const SERVICE_NAME: &str = "dev.quel.secrets";

/// OS Keychain secret store backed by `keyring` + `zeroize::Zeroizing<String>`,
/// with deterministic fallback to session-only RAM storage when headless / D-Bus locked.
pub struct KeychainSecretStore {
    backend: SecretBackendKind,
    ram_fallback: Arc<RwLock<HashMap<String, Zeroizing<String>>>>,
}

impl KeychainSecretStore {
    pub fn new() -> Self {
        let probe_ok = keyring::Entry::new(SERVICE_NAME, "__quel_probe__").is_ok();
        Self {
            backend: if probe_ok {
                SecretBackendKind::OsKeychain
            } else {
                SecretBackendKind::SessionRamOnly
            },
            ram_fallback: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn session_ram_only() -> Self {
        Self {
            backend: SecretBackendKind::SessionRamOnly,
            ram_fallback: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

impl Default for KeychainSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl SecretStore for KeychainSecretStore {
    async fn get(&self, alias: &str) -> Result<Option<Zeroizing<String>>, SecretError> {
        {
            let guard = self.ram_fallback.read().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = guard.get(alias) {
                return Ok(Some(cached.clone()));
            }
        }
        if self.backend == SecretBackendKind::OsKeychain {
            let alias_owned = alias.to_string();
            let res = tokio::task::spawn_blocking(move || {
                let entry = keyring::Entry::new(SERVICE_NAME, &alias_owned)
                    .map_err(|e| SecretError::Unavailable(e.to_string()))?;
                match entry.get_password() {
                    Ok(pw) => Ok(Some(Zeroizing::new(pw))),
                    Err(keyring::Error::NoEntry) => Ok(None),
                    Err(e) => Err(SecretError::Unavailable(e.to_string())),
                }
            })
            .await
            .map_err(|e| SecretError::Storage(e.to_string()))?;

            if let Ok(Some(found)) = res {
                let mut guard = self.ram_fallback.write().unwrap_or_else(|e| e.into_inner());
                guard.insert(alias.to_string(), found.clone());
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    async fn set(&self, alias: &str, secret: Zeroizing<String>) -> Result<(), SecretError> {
        // Always update in-memory zeroizing cache so immediate reads & UI status reflect it cleanly
        {
            let mut guard = self.ram_fallback.write().unwrap_or_else(|e| e.into_inner());
            guard.insert(alias.to_string(), secret.clone());
        }
        if self.backend == SecretBackendKind::OsKeychain {
            let alias_owned = alias.to_string();
            let sec_clone = secret.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, &alias_owned) {
                    let _ = entry.set_password(&sec_clone);
                }
            })
            .await;
        }
        Ok(())
    }

    async fn delete(&self, alias: &str) -> Result<(), SecretError> {
        if self.backend == SecretBackendKind::OsKeychain {
            let alias_owned = alias.to_string();
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, &alias_owned) {
                    let _ = entry.delete_credential();
                }
            })
            .await;
        }
        let mut guard = self.ram_fallback.write().unwrap_or_else(|e| e.into_inner());
        guard.remove(alias);
        Ok(())
    }

    fn backend_kind(&self) -> SecretBackendKind {
        self.backend
    }
}

#[cfg(test)]
mod keychain_secret_store_tests {
    use super::*;

    #[tokio::test]
    async fn zeroizing_ram_fallback_roundtrip() {
        let store = KeychainSecretStore::session_ram_only();
        store
            .set("anthropic_api_key", Zeroizing::new("sk-test-123".into()))
            .await
            .unwrap();
        let val = store.get("anthropic_api_key").await.unwrap().unwrap();
        assert_eq!(val.as_str(), "sk-test-123");
        store.delete("anthropic_api_key").await.unwrap();
        assert!(store.get("anthropic_api_key").await.unwrap().is_none());
    }

    #[test]
    fn blind_dirs_are_recorded_before_walk_skip() {
        let root = std::env::temp_dir().join(format!("quel-blind-dirs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::create_dir_all(root.join(".venv")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let scan = scan_worktree_secrets(&root);
        let names: Vec<String> = scan
            .blind_dirs_skipped
            .iter()
            .filter_map(|p| p.file_name()?.to_str().map(str::to_string))
            .collect();
        assert!(names.contains(&"node_modules".to_string()));
        assert!(names.contains(&"target".to_string()));
        assert!(names.contains(&".venv".to_string()));
        assert!(!names.contains(&".git".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
