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

use super::warden::{contains_forbidden_mount_component, is_sensitive_filename, is_sensitive_symlink_target};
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
    /// `true` when the walk hit the entry budget (results are a lower bound).
    pub truncated: bool,
}

struct CachedScan {
    dirs: Vec<(PathBuf, SystemTime)>,
    scan: SecretScan,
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
    if !worktree.exists() {
        return SecretScan::default();
    }
    let root = std::fs::canonicalize(worktree).unwrap_or_else(|_| worktree.to_path_buf());
    if let Ok(cache) = SCAN_CACHE.read()
        && let Some(hit) = cache.get(&root)
        && cache_is_fresh(hit)
    {
        return hit.scan.clone();
    }
    let mut scan = SecretScan::default();
    let mut dirs = Vec::new();
    let mut budget = MAX_ENTRIES;
    walk(&root, 0, false, &mut scan, &mut dirs, &mut budget);
    scan.extra_masks.sort();
    scan.extra_masks.dedup();
    if let Ok(mut cache) = SCAN_CACHE.write() {
        if cache.len() >= MAX_CACHE_ENTRIES {
            cache.clear();
        }
        cache.insert(
            root,
            CachedScan {
                dirs,
                scan: scan.clone(),
            },
        );
    }
    scan
}

/// Drop every cached scan (used by tests and after a guard restore).
pub fn clear_secret_scan_cache() {
    if let Ok(mut cache) = SCAN_CACHE.write() {
        cache.clear();
    }
}

fn walk(
    dir: &Path,
    depth: usize,
    native_blind: bool,
    scan: &mut SecretScan,
    dirs: &mut Vec<(PathBuf, SystemTime)>,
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
                scan.extra_masks.push(path);
            }
            // Never recurse into symlinked directories.
            continue;
        }
        if ft.is_dir() {
            if WALK_SKIP.contains(&name.as_str()) {
                continue;
            }
            let blind = native_blind || NATIVE_BLIND_DIRS.contains(&name.as_str());
            walk(&path, depth + 1, blind, scan, dirs, budget);
        } else {
            match classify_file(&path, &name, native_blind) {
                SecretClass::None => {}
                SecretClass::Native => scan.native_masked += 1,
                SecretClass::Extra => scan.extra_masks.push(path),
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
    if lower == "config.json" && parent_name(path) == ".docker" && sniff(path).contains("\"auth\"") {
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
            .map(|p| p.strip_prefix(std::fs::canonicalize(&wt).unwrap()).unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"deploy/nested/.envrc".to_string()), "{names:?}");
        assert!(names.contains(&"credentials.json".to_string()));
        assert!(names.contains(&"infra.p12".to_string()));
        assert!(names.contains(&"terraform.tfstate".to_string()));
        assert!(names.contains(&".npmrc".to_string()));
        assert!(!names.contains(&".env".to_string()), "native-masked .env must not be denied");
        assert!(!names.contains(&"pub.pem".to_string()));
        assert!(scan.native_masked >= 2);
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn harmless_npmrc_is_not_masked_but_token_npmrc_is() {
        clear_secret_scan_cache();
        let wt = tmp();
        std::fs::write(wt.join(".npmrc"), "registry=https://registry.npmjs.org/\nsave-exact=true\n").unwrap();
        assert!(scan_worktree_secrets(&wt).extra_masks.is_empty());
        std::fs::write(wt.join(".npmrc"), "//registry.npmjs.org/:_authToken=npm_xxx\n").unwrap();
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
        std::fs::write(wt.join("vendor/pkg/id.key"), "-----BEGIN PRIVATE KEY-----\nabc").unwrap();
        let scan = scan_worktree_secrets(&wt);
        let root = std::fs::canonicalize(&wt).unwrap();
        assert!(scan.extra_masks.contains(&root.join("vendor/pkg/.env")));
        assert!(scan.extra_masks.contains(&root.join("vendor/pkg/id.key")));
        assert!(!scan.extra_masks.contains(&root.join("vendor/pkg/ca.pem")));
        let _ = std::fs::remove_dir_all(&wt);
    }

    #[test]
    fn nested_secret_added_after_first_scan_invalidates_cache() {
        clear_secret_scan_cache();
        let wt = tmp();
        std::fs::create_dir_all(wt.join("a/b/c")).unwrap();
        assert!(scan_worktree_secrets(&wt).extra_masks.is_empty());
        // Root mtime does NOT change when a deeply nested file is created.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(wt.join("a/b/c/credentials.json"), "{}").unwrap();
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

    #[cfg(unix)]
    #[test]
    fn symlinks_to_sensitive_targets_are_denied_and_harmless_ones_ignored() {
        clear_secret_scan_cache();
        let base = tmp();
        let wt = base.join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(base.join(".env"), "S=1").unwrap();
        std::fs::write(base.join("doc.txt"), "x").unwrap();
        std::os::unix::fs::symlink("/run/systemd/resolve/stub-resolv.conf", wt.join("resolv.conf")).unwrap();
        std::os::unix::fs::symlink(base.join("doc.txt"), wt.join("doc")).unwrap();
        std::os::unix::fs::symlink(base.join(".env"), wt.join("cfg")).unwrap();
        let scan = scan_worktree_secrets(&wt);
        let root = std::fs::canonicalize(&wt).unwrap();
        assert_eq!(scan.extra_masks, vec![root.join("cfg")]);
        let _ = std::fs::remove_dir_all(&base);
    }
}
