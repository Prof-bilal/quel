//! Layered ability registry with mtime-based caching.
//! Precedence: Project (`<repo>/.quel/abilities/<name>/`) > User (`~/.config/quel/abilities/<name>/`) > Built-in.

use super::{AbilityBundle, AbilityManifest, AbilityScope, BUILTIN_ABILITIES, HealMode, SourceLayer};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const BUNDLE_FILES: &[&str] = &["ability.toml", "ability.md", "guardrails.md", "lessons.md"];

#[derive(Debug, Default)]
pub struct AbilityRegistry {
    project_root: Option<PathBuf>,
    user_dir: Option<PathBuf>,
    cache: Vec<AbilityBundle>,
    cache_stamp: Vec<(PathBuf, Option<SystemTime>)>,
    cache_initialized: bool,
}

impl AbilityRegistry {
    pub fn new(project_root: Option<PathBuf>, user_dir: Option<PathBuf>) -> Self {
        Self {
            project_root,
            user_dir,
            cache: Vec::new(),
            cache_stamp: Vec::new(),
            cache_initialized: false,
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

        // 3. Project layer (`<repo>/.quel/abilities/<name>/`)
        if let Some(dir) = self.project_dir() {
            Self::overlay_dir(&mut merged, &dir, SourceLayer::Project);
        }

        let bundles: Vec<AbilityBundle> = merged.into_values().collect();
        self.cache = bundles.clone();
        self.cache_stamp = stamp;
        self.cache_initialized = true;
        bundles
    }

    fn overlay_dir(
        merged: &mut BTreeMap<String, AbilityBundle>,
        base: &Path,
        layer: SourceLayer,
    ) {
        let Ok(entries) = fs::read_dir(base) else {
            return;
        };
        let mut names = BTreeSet::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir()
                && let Some(name) = p.file_name().and_then(|n| n.to_str())
                && !name.starts_with('.')
            {
                names.insert(name.to_string());
            }
        }
        for name in names {
            let dir = base.join(&name);
            let toml_override = fs::read_to_string(dir.join("ability.toml")).ok();
            let ability_override = fs::read_to_string(dir.join("ability.md")).ok();
            let guardrails_override = fs::read_to_string(dir.join("guardrails.md")).ok();
            let lessons_override = fs::read_to_string(dir.join("lessons.md")).ok();
            if toml_override.is_none()
                && ability_override.is_none()
                && guardrails_override.is_none()
                && lessons_override.is_none()
            {
                continue;
            }
            if let Some(existing) = merged.get_mut(&name) {
                if let Some(raw) = toml_override
                    && let Ok(manifest) = parse_manifest_toml(&raw)
                {
                    existing.manifest = manifest;
                }
                if let Some(text) = ability_override {
                    existing.ability_md = text;
                }
                if let Some(text) = guardrails_override {
                    existing.guardrails_md = text;
                }
                if let Some(text) = lessons_override {
                    existing.lessons_md = text;
                }
                existing.source_layer = layer;
            } else if let Some(raw) = toml_override
                && let Ok(manifest) = parse_manifest_toml(&raw)
            {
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
