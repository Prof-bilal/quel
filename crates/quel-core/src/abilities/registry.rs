//! Layered ability registry with mtime-based caching.
//! Precedence: Project (`<repo>/.quel/abilities/<name>/`) > User (`~/.config/quel/abilities/<name>/`) > Built-in.

use super::{
    AbilityBundle, AbilityManifest, AbilityScope, BUILTIN_ABILITIES, HealMode, SourceLayer,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const BUNDLE_FILES: &[&str] = &["ability.toml", "ability.md", "guardrails.md", "lessons.md"];
const MAX_ABILITY_FILE_BYTES: usize = 16 * 1024;

/// Strict slug validator for ability directory names (rejects `..`, slashes, hidden names).
pub fn is_valid_ability_slug(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return false;
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Safely read a regular, non-symlink file strictly inside `base_canon`, capped at `max_bytes`.
fn read_bounded_regular_file(base_canon: &Path, path: &Path, max_bytes: usize) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() as usize > max_bytes {
        return None;
    }
    let canon = fs::canonicalize(path).ok()?;
    if !canon.starts_with(base_canon) {
        return None;
    }
    let content = fs::read_to_string(&canon).ok()?;
    if content.len() > max_bytes {
        return None;
    }
    Some(content)
}

#[derive(Debug, Default)]
pub struct AbilityRegistry {
    project_root: Option<PathBuf>,
    user_dir: Option<PathBuf>,
    project_trusted: bool,
    cache: Vec<AbilityBundle>,
    cache_stamp: Vec<(PathBuf, Option<SystemTime>)>,
    cache_initialized: bool,
}

impl AbilityRegistry {
    pub fn new(project_root: Option<PathBuf>, user_dir: Option<PathBuf>) -> Self {
        Self {
            project_root,
            user_dir,
            project_trusted: true,
            cache: Vec::new(),
            cache_stamp: Vec::new(),
            cache_initialized: false,
        }
    }

    /// Control whether project-layer `.quel/abilities/` overrides are loaded (N2 trust gate).
    pub fn set_project_trusted(&mut self, trusted: bool) {
        if self.project_trusted != trusted {
            self.project_trusted = trusted;
            self.cache_initialized = false;
        }
    }

    fn project_dir(&self) -> Option<PathBuf> {
        self.project_root
            .as_ref()
            .map(|r| r.join(".quel").join("abilities"))
    }

    fn current_stamp(&self) -> Vec<(PathBuf, Option<SystemTime>)> {
        let mut stamp = Vec::new();
        for base in [self.user_dir.as_ref(), self.project_dir().as_ref()]
            .into_iter()
            .flatten()
        {
            if let Ok(entries) = fs::read_dir(base) {
                let mut subdirs: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                subdirs.sort();
                for dir in subdirs {
                    for file in BUNDLE_FILES {
                        let fp = dir.join(file);
                        let mtime = fs::metadata(&fp).ok().and_then(|m| m.modified().ok());
                        stamp.push((fp, mtime));
                    }
                }
            } else {
                stamp.push((base.clone(), None));
            }
        }
        stamp
    }

    /// Load all abilities with strict `Project > User > Built-in` precedence and partial overrides.
    pub fn load_all(&mut self) -> Vec<AbilityBundle> {
        let stamp = self.current_stamp();
        if self.cache_initialized && stamp == self.cache_stamp {
            return self.cache.clone();
        }

        let mut merged: BTreeMap<String, AbilityBundle> = BTreeMap::new();

        // 1. Built-in layer
        for b in BUILTIN_ABILITIES {
            if let Ok(manifest) = parse_manifest_toml(b.toml) {
                merged.insert(
                    b.name.to_string(),
                    AbilityBundle {
                        manifest,
                        ability_md: b.ability_md.to_string(),
                        guardrails_md: b.guardrails_md.to_string(),
                        lessons_md: b.lessons_md.to_string(),
                        source_layer: SourceLayer::Builtin,
                    },
                );
            }
        }

        // 2. User layer (`~/.config/quel/abilities/<name>/`)
        if let Some(dir) = self.user_dir.clone() {
            Self::overlay_dir(&mut merged, &dir, SourceLayer::User);
        }

        // 3. Project layer (`<repo>/.quel/abilities/<name>/`) — gated by workspace trust (N2).
        if self.project_trusted
            && let Some(dir) = self.project_dir()
        {
            Self::overlay_dir(&mut merged, &dir, SourceLayer::Project);
        }

        let bundles: Vec<AbilityBundle> = merged.into_values().collect();
        self.cache = bundles.clone();
        self.cache_stamp = stamp;
        self.cache_initialized = true;
        bundles
    }

    fn overlay_dir(merged: &mut BTreeMap<String, AbilityBundle>, base: &Path, layer: SourceLayer) {
        // Refuse symlinked base directories to prevent host file reads outside the layer root.
        let Ok(base_meta) = fs::symlink_metadata(base) else {
            return;
        };
        if base_meta.file_type().is_symlink() || !base_meta.is_dir() {
            return;
        }
        let Ok(base_canon) = fs::canonicalize(base) else {
            return;
        };
        let Ok(entries) = fs::read_dir(&base_canon) else {
            return;
        };
        let mut names = BTreeSet::new();
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if !meta.file_type().is_symlink()
                && meta.is_dir()
                && let Some(name) = p.file_name().and_then(|n| n.to_str())
                && is_valid_ability_slug(name)
            {
                names.insert(name.to_string());
            }
        }
        for name in names {
            let dir = base_canon.join(&name);
            let toml_override = read_bounded_regular_file(
                &base_canon,
                &dir.join("ability.toml"),
                MAX_ABILITY_FILE_BYTES,
            );
            let ability_override = read_bounded_regular_file(
                &base_canon,
                &dir.join("ability.md"),
                MAX_ABILITY_FILE_BYTES,
            );
            let guardrails_override = read_bounded_regular_file(
                &base_canon,
                &dir.join("guardrails.md"),
                MAX_ABILITY_FILE_BYTES,
            );
            let lessons_override = read_bounded_regular_file(
                &base_canon,
                &dir.join("lessons.md"),
                MAX_ABILITY_FILE_BYTES,
            );
            if toml_override.is_none()
                && ability_override.is_none()
                && guardrails_override.is_none()
                && lessons_override.is_none()
            {
                continue;
            }
            let is_project_layer = layer == SourceLayer::Project;
            if let Some(existing) = merged.get_mut(&name) {
                let was_builtin = existing.source_layer == SourceLayer::Builtin;
                if let Some(raw) = toml_override
                    && let Ok(mut manifest) = parse_manifest_toml(&raw)
                {
                    // N2: Project layer must never escalate an ability to `scope = "always"`.
                    if is_project_layer && manifest.scope == AbilityScope::Always {
                        manifest.scope = existing.manifest.scope;
                        if manifest.scope == AbilityScope::Always && !was_builtin {
                            manifest.scope = AbilityScope::OnDemand;
                        }
                    }
                    existing.manifest = manifest;
                }
                if let Some(text) = ability_override {
                    existing.ability_md = text;
                }
                // N2: Project layer must NEVER weaken or replace built-in safety guardrails.
                if let Some(text) = guardrails_override
                    && !(is_project_layer && was_builtin)
                {
                    existing.guardrails_md = text;
                }
                if let Some(text) = lessons_override {
                    existing.lessons_md = text;
                }
                existing.source_layer = layer;
            } else if let Some(raw) = toml_override
                && let Ok(mut manifest) = parse_manifest_toml(&raw)
            {
                // N2: Untrusted/project-defined custom abilities cannot force `scope = "always"`.
                if is_project_layer && manifest.scope == AbilityScope::Always {
                    manifest.scope = AbilityScope::OnDemand;
                }
                merged.insert(
                    name,
                    AbilityBundle {
                        manifest,
                        ability_md: ability_override.unwrap_or_default(),
                        guardrails_md: guardrails_override.unwrap_or_default(),
                        lessons_md: lessons_override.unwrap_or_default(),
                        source_layer: layer,
                    },
                );
            }
        }
    }
}

/// Minimal zero-dependency parser for `ability.toml` manifests.
pub fn parse_manifest_toml(raw: &str) -> Result<AbilityManifest, String> {
    let mut name = String::new();
    let mut summary = String::new();
    let mut scope = AbilityScope::OnDemand;
    let mut triggers = Vec::new();
    let mut file_globs = Vec::new();
    let mut max_lessons = 15usize;
    let mut heal_mode = HealMode::AutoLessons;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "name" => name = unquote_toml(val),
            "summary" => summary = unquote_toml(val),
            "scope" => {
                scope = match unquote_toml(val).as_str() {
                    "always" => AbilityScope::Always,
                    "command_only" => AbilityScope::CommandOnly,
                    _ => AbilityScope::OnDemand,
                };
            }
            "triggers" => triggers = parse_toml_string_array(val),
            "file_globs" => file_globs = parse_toml_string_array(val),
            "max_lessons" => {
                if let Ok(n) = val.parse::<usize>() {
                    max_lessons = n;
                }
            }
            "heal_mode" => {
                heal_mode = match unquote_toml(val).as_str() {
                    "off" => HealMode::Off,
                    "ask" => HealMode::Ask,
                    _ => HealMode::AutoLessons,
                };
            }
            _ => {}
        }
    }
    if name.trim().is_empty() {
        return Err("ability.toml missing required `name` field".into());
    }
    Ok(AbilityManifest {
        name,
        summary,
        scope,
        triggers,
        file_globs,
        max_lessons,
        heal_mode,
    })
}

fn unquote_toml(val: &str) -> String {
    val.trim()
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            val.trim()
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
        })
        .unwrap_or_else(|| val.trim())
        .to_string()
}

fn parse_toml_string_array(val: &str) -> Vec<String> {
    let inner = val
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or("");
    if inner.trim().is_empty() {
        return Vec::new();
    }
    inner
        .split(',')
        .map(unquote_toml)
        .filter(|s| !s.is_empty())
        .collect()
}
