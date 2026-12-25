//! User-extensible custom API providers (`~/.config/quel/providers.toml`) and custom agent CLIs
//! (`~/.config/quel/agents.toml`).
//!
//! Files are parsed without shell execution. Missing files are fine, and partially invalid files
//! return concise warnings instead of crashing. The config file locations can be overridden with
//! `QUEL_PROVIDERS_TOML` / `QUEL_AGENTS_TOML` (used by tests and portable installs).

use super::{
    PermissionFlagStyle, PromptDelivery, RuntimeDescriptor, SandboxNetworkMode, StreamMode,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

pub const PROVIDERS_TOML_ENV: &str = "QUEL_PROVIDERS_TOML";
pub const AGENTS_TOML_ENV: &str = "QUEL_AGENTS_TOML";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomApiFormat {
    OpenAiCompat,
    Anthropic,
    Gemini,
}

impl CustomApiFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAiCompat => "openai_compat",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "openai_compat" | "openai-compat" | "openai" => Some(Self::OpenAiCompat),
            "anthropic" => Some(Self::Anthropic),
            "gemini" | "google" => Some(Self::Gemini),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomProviderConfig {
    pub id: String,
    pub name: String,
    pub api_format: CustomApiFormat,
    pub base_url: String,
    pub api_key_env: Option<String>,
    pub default_model: Option<String>,
    pub models: Vec<String>,
    pub models_endpoint: Option<String>,
}

impl CustomProviderConfig {
    /// Keychain alias used to store this provider's API key.
    pub fn keychain_alias(&self) -> String {
        format!("custom_provider:{}", self.id)
    }

    /// Effective models endpoint: explicit `models_endpoint` or `GET {base_url}/models`.
    pub fn resolved_models_endpoint(&self) -> String {
        self.models_endpoint
            .clone()
            .unwrap_or_else(|| format!("{}/models", self.base_url.trim_end_matches('/')))
    }

    pub fn effective_default_model(&self) -> String {
        self.default_model
            .clone()
            .or_else(|| self.models.first().cloned())
            .unwrap_or_else(|| "default".to_string())
    }

    pub fn static_models(&self) -> Vec<String> {
        let mut out = Vec::new();
        push_unique(&mut out, &self.effective_default_model());
        for m in &self.models {
            push_unique(&mut out, m);
        }
        out
    }

    pub fn is_local_endpoint(&self) -> bool {
        let lower = self.base_url.to_ascii_lowercase();
        lower.contains("://127.0.0.1")
            || lower.contains("://localhost")
            || lower.contains("://[::1]")
            || lower.contains("://0.0.0.0")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomOutputMode {
    Text,
    Ndjson,
    Acp,
}

impl CustomOutputMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Ndjson => "ndjson",
            Self::Acp => "acp",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "text" | "plain" => Some(Self::Text),
            "ndjson" | "jsonl" | "json-lines" => Some(Self::Ndjson),
            "acp" => Some(Self::Acp),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomAgentConfig {
    pub id: String,
    pub name: String,
    pub binary: String,
    pub args: Vec<String>,
    pub resume_args: Vec<String>,
    pub models_cmd: Vec<String>,
    pub output_mode: CustomOutputMode,
    pub allow_hosts: Vec<String>,
    pub config_dirs: Vec<String>,
}

impl CustomAgentConfig {
    /// Command used for live model sync (`models_cmd`), or a single non-empty `models_cmd`.
    pub fn effective_models_cmd(&self) -> Option<(String, Vec<String>)> {
        let first = self.models_cmd.first()?.trim().to_string();
        if first.is_empty() {
            return None;
        }
        Some((first, self.models_cmd.iter().skip(1).cloned().collect()))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomRegistry {
    pub providers: Vec<CustomProviderConfig>,
    pub agents: Vec<CustomAgentConfig>,
    pub warnings: Vec<String>,
}

pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .map(|d| d.join("quel"))
}

pub fn providers_path() -> Option<PathBuf> {
    std::env::var_os(PROVIDERS_TOML_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| config_dir().map(|d| d.join("providers.toml")))
}

pub fn agents_path() -> Option<PathBuf> {
    std::env::var_os(AGENTS_TOML_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| config_dir().map(|d| d.join("agents.toml")))
}

pub fn load_custom_registry() -> CustomRegistry {
    load_custom_registry_from_paths(providers_path().as_deref(), agents_path().as_deref())
}

pub fn load_custom_registry_from_dir(dir: &Path) -> CustomRegistry {
    let providers = dir.join("providers.toml");
    let agents = dir.join("agents.toml");
    load_custom_registry_from_paths(Some(&providers), Some(&agents))
}

pub fn load_custom_registry_from_paths(
    providers_file: Option<&Path>,
    agents_file: Option<&Path>,
) -> CustomRegistry {
    let mut registry = CustomRegistry::default();
    if let Some(path) = providers_file {
        match std::fs::read_to_string(path) {
            Ok(raw) => {
                let (providers, mut warnings) = parse_custom_providers_toml(&raw);
                registry.providers.extend(providers);
                registry.warnings.append(&mut warnings);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => registry
                .warnings
                .push(format!("{}: cannot read ({e})", path.display())),
        }
    }
    if let Some(path) = agents_file {
        match std::fs::read_to_string(path) {
            Ok(raw) => {
                let (agents, mut warnings) = parse_custom_agents_toml(&raw);
                registry.agents.extend(agents);
                registry.warnings.append(&mut warnings);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => registry
                .warnings
                .push(format!("{}: cannot read ({e})", path.display())),
        }
    }
    registry
}

pub fn parse_custom_providers_toml(raw: &str) -> (Vec<CustomProviderConfig>, Vec<String>) {
    let mut warnings = Vec::new();
    let tables = parse_toml_tables(raw, "provider", &mut warnings);
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (idx, table) in tables.into_iter().enumerate() {
        if let Some(cfg) = provider_from_table(table, idx + 1, &mut warnings) {
            if !seen.insert(cfg.id.clone()) {
                warnings.push(format!(
                    "[[provider]] #{}: duplicate id `{}` ignored",
                    idx + 1,
                    cfg.id
                ));
                continue;
            }
            out.push(cfg);
        }
    }
    (out, warnings)
}

pub fn parse_custom_agents_toml(raw: &str) -> (Vec<CustomAgentConfig>, Vec<String>) {
    let mut warnings = Vec::new();
    let tables = parse_toml_tables(raw, "agent", &mut warnings);
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (idx, table) in tables.into_iter().enumerate() {
        if let Some(cfg) = agent_from_table(table, idx + 1, &mut warnings) {
            if !seen.insert(cfg.id.clone()) {
                warnings.push(format!(
                    "[[agent]] #{}: duplicate id `{}` ignored",
                    idx + 1,
                    cfg.id
                ));
                continue;
            }
            out.push(cfg);
        }
    }
    (out, warnings)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RawValue {
    Str(String),
    Arr(Vec<String>),
}

type RawTable = BTreeMap<String, RawValue>;

fn parse_toml_tables(raw: &str, expected: &str, warnings: &mut Vec<String>) -> Vec<RawTable> {
    let mut tables = Vec::new();
    let mut current: Option<(RawTable, bool)> = None;
    let mut lines = raw.lines().enumerate();
    while let Some((idx, orig)) = lines.next() {
        let line_no = idx + 1;
        let stripped_owned = strip_comment(orig);
        let stripped = stripped_owned.trim();
        if stripped.is_empty() {
            continue;
        }
        if stripped.starts_with("[[") {
            if let Some((table, keep)) = current.take()
                && keep
                && !table.is_empty()
            {
                tables.push(table);
            }
            if !stripped.ends_with("]]") || stripped.len() < 4 {
                warnings.push(format!("line {line_no}: malformed section header"));
                current = Some((RawTable::new(), false));
                continue;
            }
            let name = stripped[2..stripped.len() - 2].trim();
            if name == expected {
                current = Some((RawTable::new(), true));
            } else {
                warnings.push(format!(
                    "line {line_no}: unexpected section [[{name}]] (expected [[{expected}]])"
                ));
                current = Some((RawTable::new(), false));
            }
            continue;
        }
        if stripped.starts_with('[') {
            warnings.push(format!(
                "line {line_no}: table sections other than [[{expected}]] are ignored"
            ));
            current = Some((RawTable::new(), false));
            continue;
        }
        let Some((table, keep)) = current.as_mut() else {
            warnings.push(format!(
                "line {line_no}: key/value outside [[{expected}]] section ignored"
            ));
            continue;
        };
        if !*keep {
            continue;
        }
        let Some(eq) = find_unquoted(stripped, '=') else {
            warnings.push(format!("line {line_no}: missing `=`; line ignored"));
            continue;
        };
        let key = stripped[..eq].trim().to_ascii_lowercase();
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            warnings.push(format!("line {line_no}: invalid key `{key}`"));
            continue;
        }
        let mut value = stripped[eq + 1..].trim().to_string();
        if value.starts_with('[') {
            while bracket_depth(&value) > 0 {
                let Some((_, next_raw)) = lines.next() else {
                    warnings.push(format!("line {line_no}: unterminated array for `{key}`"));
                    break;
                };
                let next = strip_comment(next_raw);
                let next = next.trim();
                if !next.is_empty() {
                    value.push(' ');
                    value.push_str(next);
                }
            }
        }
        match parse_value(&value) {
            Ok(v) => {
                table.insert(key, v);
            }
            Err(e) => {
                warnings.push(format!("line {line_no}: `{key}`: {e}"));
                // Mark the whole entry invalid so a partially-written record is never applied
                // with unsafe defaults; other valid entries in the file still load.
                table.insert("__invalid__".to_string(), RawValue::Str(e));
            }
        }
    }
    if let Some((table, keep)) = current
        && keep
        && !table.is_empty()
    {
        tables.push(table);
    }
    tables
}

fn strip_comment(line: &str) -> String {
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in line.chars() {
        if let Some(q) = quote {
            out.push(c);
            if q == '"' && escaped {
                escaped = false;
            } else if q == '"' && c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '#' => break,
            '"' | '\'' => {
                quote = Some(c);
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

fn find_unquoted(s: &str, needle: char) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if q == '"' && escaped {
                escaped = false;
            } else if q == '"' && c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == needle {
            return Some(i);
        }
    }
    None
}

fn bracket_depth(s: &str) -> i32 {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in s.chars() {
        if let Some(q) = quote {
            if q == '"' && escaped {
                escaped = false;
            } else if q == '"' && c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn parse_value(raw: &str) -> Result<RawValue, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("empty value".into());
    }
    if s.starts_with('"') || s.starts_with('\'') {
        let (val, rest) = parse_quoted(s)?;
        if !rest.trim().is_empty() {
            return Err(format!("unexpected trailing characters `{}`", rest.trim()));
        }
        return Ok(RawValue::Str(val));
    }
    if s.starts_with('[') {
        if !s.ends_with(']') {
            return Err("unterminated array".into());
        }
        let inner = &s[1..s.len() - 1];
        let mut items = Vec::new();
        let mut rest = inner;
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
            if rest.is_empty() {
                break;
            }
            if !(rest.starts_with('"') || rest.starts_with('\'')) {
                return Err("array items must be quoted strings".into());
            }
            let (val, after) = parse_quoted(rest)?;
            items.push(val);
            rest = after;
        }
        return Ok(RawValue::Arr(items));
    }
    // Bare scalar: accept as string so partially hand-written TOML still works.
    Ok(RawValue::Str(s.to_string()))
}

fn parse_quoted(s: &str) -> Result<(String, &str), String> {
    let quote = s.chars().next().ok_or_else(|| "empty string".to_string())?;
    if quote != '"' && quote != '\'' {
        return Err("expected quoted string".into());
    }
    let mut out = String::new();
    let mut chars = s[quote.len_utf8()..].char_indices();
    while let Some((idx, c)) = chars.next() {
        if c == quote {
            let consumed = quote.len_utf8() + idx + c.len_utf8();
            return Ok((out, &s[consumed..]));
        }
        if quote == '"' && c == '\\' {
            let Some((_, esc)) = chars.next() else {
                return Err("unterminated escape".into());
            };
            match esc {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(c);
        }
    }
    Err("unterminated quoted string".into())
}

fn take_string(
    table: &mut RawTable,
    key: &str,
    ctx: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    match table.remove(key) {
        None => None,
        Some(RawValue::Str(s)) => Some(s),
        Some(RawValue::Arr(_)) => {
            warnings.push(format!("{ctx}: `{key}` must be a string"));
            None
        }
    }
}

fn take_array(
    table: &mut RawTable,
    key: &str,
    ctx: &str,
    warnings: &mut Vec<String>,
) -> Option<Vec<String>> {
    match table.remove(key) {
        None => None,
        Some(RawValue::Arr(v)) => Some(v),
        Some(RawValue::Str(s)) => {
            warnings.push(format!("{ctx}: `{key}` must be an array of strings"));
            Some(vec![s])
        }
    }
}

fn provider_from_table(
    mut table: RawTable,
    idx: usize,
    warnings: &mut Vec<String>,
) -> Option<CustomProviderConfig> {
    if table.contains_key("__invalid__") {
        return None;
    }
    let ctx = format!("[[provider]] #{idx}");
    let id_raw = take_string(&mut table, "id", &ctx, warnings)?;
    let id = normalize_id(&id_raw);
    if !is_safe_id(&id) {
        warnings.push(format!(
            "{ctx}: invalid id `{id_raw}` (use letters, digits, . _ -)"
        ));
        return None;
    }
    let ctx = format!("[[provider]] `{id}`");
    let name = take_string(&mut table, "name", &ctx, warnings)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| id.clone());
    let api_format_raw = take_string(&mut table, "api_format", &ctx, warnings)?;
    let Some(api_format) = CustomApiFormat::parse(&api_format_raw) else {
        warnings.push(format!(
            "{ctx}: invalid api_format `{api_format_raw}` (use openai_compat, anthropic, or gemini)"
        ));
        return None;
    };
    let base_url = take_string(&mut table, "base_url", &ctx, warnings)
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .unwrap_or_default();
    if !is_http_url(&base_url) {
        warnings.push(format!(
            "{ctx}: base_url must be an http:// or https:// URL"
        ));
        return None;
    }
    let api_key_env = take_string(&mut table, "api_key_env", &ctx, warnings)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .and_then(|s| {
            if s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                Some(s)
            } else {
                warnings.push(format!("{ctx}: invalid api_key_env `{s}` ignored"));
                None
            }
        });
    let default_model = take_string(&mut table, "default_model", &ctx, warnings)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mut models = Vec::new();
    for m in take_array(&mut table, "models", &ctx, warnings).unwrap_or_default() {
        push_unique(&mut models, m.trim());
    }
    let models_endpoint = take_string(&mut table, "models_endpoint", &ctx, warnings)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .and_then(|s| {
            if is_http_url(&s) {
                Some(s)
            } else {
                warnings.push(format!("{ctx}: invalid models_endpoint `{s}` ignored"));
                None
            }
        });
    Some(CustomProviderConfig {
        id,
        name,
        api_format,
        base_url,
        api_key_env,
        default_model,
        models,
        models_endpoint,
    })
}

fn agent_from_table(
    mut table: RawTable,
    idx: usize,
    warnings: &mut Vec<String>,
) -> Option<CustomAgentConfig> {
    if table.contains_key("__invalid__") {
        return None;
    }
    let ctx = format!("[[agent]] #{idx}");
    let id_raw = take_string(&mut table, "id", &ctx, warnings)?;
    let id = normalize_id(&id_raw);
    if !is_safe_id(&id) {
        warnings.push(format!(
            "{ctx}: invalid id `{id_raw}` (use letters, digits, . _ -)"
        ));
        return None;
    }
    let ctx = format!("[[agent]] `{id}`");
    let name = take_string(&mut table, "name", &ctx, warnings)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| id.clone());
    let binary = take_string(&mut table, "binary", &ctx, warnings)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if binary.is_empty() {
        warnings.push(format!("{ctx}: binary is required"));
        return None;
    }
    let mut args = take_array(&mut table, "args", &ctx, warnings).unwrap_or_default();
    if args.is_empty() {
        args = vec!["{{prompt}}".to_string()];
    }
    let resume_args = take_array(&mut table, "resume_args", &ctx, warnings).unwrap_or_default();
    let models_cmd = take_array(&mut table, "models_cmd", &ctx, warnings).unwrap_or_default();
    let output_mode = match take_string(&mut table, "output_mode", &ctx, warnings) {
        Some(raw) => match CustomOutputMode::parse(&raw) {
            Some(mode) => mode,
            None => {
                warnings.push(format!(
                    "{ctx}: invalid output_mode `{raw}` (use text, ndjson, or acp)"
                ));
                return None;
            }
        },
        None => CustomOutputMode::Text,
    };
    let mut allow_hosts = Vec::new();
    for host in take_array(&mut table, "allow_hosts", &ctx, warnings).unwrap_or_default() {
        let h = host.trim().to_ascii_lowercase();
        if is_valid_allow_host(&h) {
            push_unique(&mut allow_hosts, &h);
        } else if !h.is_empty() {
            warnings.push(format!("{ctx}: invalid allow_hosts entry `{host}` ignored"));
        }
    }
    let mut config_dirs = Vec::new();
    for dir in take_array(&mut table, "config_dirs", &ctx, warnings).unwrap_or_default() {
        let d = dir.trim().trim_end_matches('/').to_string();
        if !d.is_empty() {
            push_unique(&mut config_dirs, &d);
        }
    }
    Some(CustomAgentConfig {
        id,
        name,
        binary,
        args,
        resume_args,
        models_cmd,
        output_mode,
        allow_hosts,
        config_dirs,
    })
}

fn normalize_id(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id != "."
        && id != ".."
        && !id.contains("..")
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn is_http_url(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && s.len() > "https://".len()
        && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn is_valid_allow_host(h: &str) -> bool {
    if h.is_empty() || h.len() > 253 || h.contains('/') || h.contains(':') || h.contains('@') {
        return false;
    }
    let trimmed = h.strip_prefix("*.").unwrap_or(h);
    !trimmed.is_empty()
        && trimmed.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

fn push_unique(out: &mut Vec<String>, s: &str) {
    let t = s.trim();
    if !t.is_empty() && !out.iter().any(|x| x == t) {
        out.push(t.to_string());
    }
}

/// Warden `allow_hosts` list generated from a custom CLI config.
pub fn custom_agent_allow_hosts(cfg: &CustomAgentConfig) -> Vec<String> {
    let mut out = Vec::new();
    for h in &cfg.allow_hosts {
        let lower = h.trim().to_ascii_lowercase();
        if is_valid_allow_host(&lower) {
            push_unique(&mut out, &lower);
        }
    }
    out
}

/// Expand `{{prompt}}`, `{{model}}`, `{{cwd}}`, and `{{session_id}}` inside each argv element.
/// Substitution is literal and never uses a shell, so quotes or shell metacharacters in the
/// prompt/model remain inside the same argument.
pub fn expand_agent_template(
    template: &[String],
    prompt: &str,
    model: &str,
    cwd: &Path,
    session_id: Option<&str>,
) -> Vec<String> {
    let cwd_str = cwd.to_string_lossy();
    let session = session_id.unwrap_or("");
    template
        .iter()
        .map(|arg| {
            arg.replace("{{prompt}}", prompt)
                .replace("{{model}}", model)
                .replace("{{cwd}}", cwd_str.as_ref())
                .replace("{{session_id}}", session)
        })
        .collect()
}

/// Pick `resume_args` when resuming a session (and `resume_args` is configured), otherwise `args`,
/// and expand placeholders safely.
pub fn expand_agent_launch_args(
    cfg: &CustomAgentConfig,
    prompt: &str,
    model: &str,
    cwd: &Path,
    session_id: Option<&str>,
) -> Vec<String> {
    let use_resume =
        session_id.is_some_and(|s| !s.trim().is_empty()) && !cfg.resume_args.is_empty();
    let template = if use_resume {
        &cfg.resume_args
    } else {
        &cfg.args
    };
    expand_agent_template(template, prompt, model, cwd, session_id)
}

pub fn expand_tilde(path: &str) -> PathBuf {
    let t = path.trim();
    if let Some(rest) = t.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    if t == "~"
        && let Some(home) = dirs::home_dir()
    {
        return home;
    }
    PathBuf::from(t)
}

/// Resolve a custom CLI binary from an absolute/relative path or `$PATH` (plus shim dirs).
pub fn resolve_agent_binary(cfg: &CustomAgentConfig) -> Option<PathBuf> {
    let expanded = expand_tilde(&cfg.binary);
    if expanded.components().count() > 1 || expanded.is_absolute() {
        return expanded.is_file().then_some(expanded);
    }
    super::find_in_path(cfg.binary.trim())
}

/// Render one `[[provider]]` TOML block (never includes API key values).
pub fn render_provider_block(cfg: &CustomProviderConfig) -> String {
    let mut out = String::from("[[provider]]\n");
    out.push_str(&format!("id = {}\n", toml_string(&cfg.id)));
    out.push_str(&format!("name = {}\n", toml_string(&cfg.name)));
    out.push_str(&format!(
        "api_format = {}\n",
        toml_string(cfg.api_format.as_str())
    ));
    out.push_str(&format!("base_url = {}\n", toml_string(&cfg.base_url)));
    if let Some(env) = &cfg.api_key_env {
        out.push_str(&format!("api_key_env = {}\n", toml_string(env)));
    }
    if let Some(model) = &cfg.default_model {
        out.push_str(&format!("default_model = {}\n", toml_string(model)));
    }
    if !cfg.models.is_empty() {
        out.push_str(&format!("models = {}\n", toml_array(&cfg.models)));
    }
    if let Some(ep) = &cfg.models_endpoint {
        out.push_str(&format!("models_endpoint = {}\n", toml_string(ep)));
    }
    out
}

/// Render one `[[agent]]` TOML block.
pub fn render_agent_block(cfg: &CustomAgentConfig) -> String {
    let mut out = String::from("[[agent]]\n");
    out.push_str(&format!("id = {}\n", toml_string(&cfg.id)));
    out.push_str(&format!("name = {}\n", toml_string(&cfg.name)));
    out.push_str(&format!("binary = {}\n", toml_string(&cfg.binary)));
    out.push_str(&format!("args = {}\n", toml_array(&cfg.args)));
    if !cfg.resume_args.is_empty() {
        out.push_str(&format!("resume_args = {}\n", toml_array(&cfg.resume_args)));
    }
    if !cfg.models_cmd.is_empty() {
        out.push_str(&format!("models_cmd = {}\n", toml_array(&cfg.models_cmd)));
    }
    out.push_str(&format!(
        "output_mode = {}\n",
        toml_string(cfg.output_mode.as_str())
    ));
    if !cfg.allow_hosts.is_empty() {
        out.push_str(&format!("allow_hosts = {}\n", toml_array(&cfg.allow_hosts)));
    }
    if !cfg.config_dirs.is_empty() {
        out.push_str(&format!("config_dirs = {}\n", toml_array(&cfg.config_dirs)));
    }
    out
}

fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn toml_array(items: &[String]) -> String {
    let body = items
        .iter()
        .map(|s| toml_string(s))
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{body}]")
}

pub fn providers_example_header() -> &'static str {
    "# Quel custom API providers (edit freely; invalid entries are skipped with a warning)\n\
     # Schema: [[provider]]\n\
     #   id = \"groq\"                         # slug: letters, digits, . _ -\n\
     #   name = \"Groq\"\n\
     #   api_format = \"openai_compat\"        # openai_compat | anthropic | gemini\n\
     #   base_url = \"https://api.groq.com/openai/v1\"\n\
     #   api_key_env = \"GROQ_API_KEY\"        # optional; keychain alias custom_provider:<id> also works\n\
     #   default_model = \"llama-3.3-70b-versatile\"\n\
     #   models = [\"llama-3.3-70b-versatile\"] # optional static list\n\
     #   models_endpoint = \"https://api.groq.com/openai/v1/models\" # optional; defaults to {base_url}/models\n\
     #\n\
     # Examples:\n\
     #   LM Studio: base_url = \"http://127.0.0.1:1234/v1\" (no api_key_env)\n\
     #   DeepSeek:  base_url = \"https://api.deepseek.com/v1\", api_key_env = \"DEEPSEEK_API_KEY\"\n"
}

pub fn agents_example_header() -> &'static str {
    "# Quel custom agent CLIs (edit freely; invalid entries are skipped with a warning)\n\
     # Schema: [[agent]]\n\
     #   id = \"aider\"\n\
     #   name = \"Aider\"\n\
     #   binary = \"aider\"                    # path or name in $PATH\n\
     #   args = [\"--message\", \"{{prompt}}\", \"--model\", \"{{model}}\"]\n\
     #   resume_args = [\"--message\", \"{{prompt}}\", \"--model\", \"{{model}}\"] # optional\n\
     #   models_cmd = [\"aider\", \"--list-models\"] # optional live model sync\n\
     #   output_mode = \"text\"                # text | ndjson | acp\n\
     #   allow_hosts = [\"api.openai.com\"]\n\
     #   config_dirs = [\"~/.aider\"]\n"
}

/// Append a new provider block to `providers.toml`, creating a commented example header if the
/// file does not exist yet.
pub fn upsert_custom_provider(cfg: &CustomProviderConfig) -> anyhow::Result<PathBuf> {
    let path =
        providers_path().ok_or_else(|| anyhow::anyhow!("cannot resolve config directory"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = if path.exists() {
        std::fs::read_to_string(&path)?
    } else {
        providers_example_header().to_string()
    };
    let (parsed, _) = parse_custom_providers_toml(&existing);
    if parsed.iter().any(|p| p.id == cfg.id) {
        anyhow::bail!("provider `{}` already exists in {}", cfg.id, path.display());
    }
    let mut content = existing;
    if !content.ends_with('\n') {
        content.push('\n');
    }
    content.push('\n');
    content.push_str(&render_provider_block(cfg));
    std::fs::write(&path, content)?;
    refresh_custom_registry_cache();
    Ok(path)
}

/// Append a new agent block to `agents.toml`, creating a commented example header if the file
/// does not exist yet.
pub fn upsert_custom_agent(cfg: &CustomAgentConfig) -> anyhow::Result<PathBuf> {
    let path = agents_path().ok_or_else(|| anyhow::anyhow!("cannot resolve config directory"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = if path.exists() {
        std::fs::read_to_string(&path)?
    } else {
        agents_example_header().to_string()
    };
    let (parsed, _) = parse_custom_agents_toml(&existing);
    if parsed.iter().any(|a| a.id == cfg.id) {
        anyhow::bail!("agent `{}` already exists in {}", cfg.id, path.display());
    }
    let mut content = existing;
    if !content.ends_with('\n') {
        content.push('\n');
    }
    content.push('\n');
    content.push_str(&render_agent_block(cfg));
    std::fs::write(&path, content)?;
    refresh_custom_registry_cache();
    Ok(path)
}

// ---------------------------------------------------------------------------------------------
// Cached snapshot of config files + leaked `'static` RuntimeDescriptor values.
// ---------------------------------------------------------------------------------------------

type FileSig = Option<(PathBuf, Option<(Option<SystemTime>, u64)>)>;

fn file_sig(path: Option<PathBuf>) -> FileSig {
    let path = path?;
    let meta = std::fs::metadata(&path).ok();
    let mtime_len = meta.map(|m| (m.modified().ok(), m.len()));
    Some((path, mtime_len))
}

fn snapshot_signature() -> (FileSig, FileSig) {
    (file_sig(providers_path()), file_sig(agents_path()))
}

struct CustomSnapshot {
    loaded: bool,
    signature: (FileSig, FileSig),
    registry: CustomRegistry,
    agent_configs: Vec<CustomAgentConfig>,
    provider_configs: Vec<CustomProviderConfig>,
    descriptors: Vec<&'static RuntimeDescriptor>,
    agent_descriptor_ids: Vec<&'static str>,
}

static SNAPSHOT: LazyLock<Mutex<CustomSnapshot>> = LazyLock::new(|| {
    Mutex::new(CustomSnapshot {
        loaded: false,
        signature: (None, None),
        registry: CustomRegistry::default(),
        agent_configs: Vec::new(),
        provider_configs: Vec::new(),
        descriptors: Vec::new(),
        agent_descriptor_ids: Vec::new(),
    })
});

static DESCRIPTOR_CACHE: LazyLock<Mutex<HashMap<String, &'static RuntimeDescriptor>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(test)]
fn descriptor_cache_len() -> usize {
    DESCRIPTOR_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .len()
}

fn leak_str(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn leak_strs(v: Vec<String>) -> &'static [&'static str] {
    let leaked: Vec<&'static str> = v.into_iter().map(leak_str).collect();
    Box::leak(leaked.into_boxed_slice())
}

/// Build a static [`RuntimeDescriptor`] for a custom agent CLI.
pub fn descriptor_for_agent(cfg: &CustomAgentConfig) -> &'static RuntimeDescriptor {
    let key = format!("agent:{cfg:?}");
    let mut cache = DESCRIPTOR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.get(&key) {
        return existing;
    }
    let desc = build_descriptor_for_agent(cfg);
    cache.insert(key, desc);
    desc
}

fn build_descriptor_for_agent(cfg: &CustomAgentConfig) -> &'static RuntimeDescriptor {
    let id = leak_str(cfg.id.clone());
    let mut aliases = vec![id];
    let name = cfg.name.trim().to_ascii_lowercase();
    if !name.is_empty() && name != cfg.id {
        aliases.push(leak_str(name));
    }
    let aliases = Box::leak(aliases.into_boxed_slice());
    let binaries = leak_strs(vec![cfg.binary.clone()]);
    let default_model = leak_str("default".to_string());
    let fallback_models = leak_strs(vec!["default".to_string()]);
    let allow_hosts = leak_strs(custom_agent_allow_hosts(cfg));
    let home_dirs = leak_strs(cfg.config_dirs.clone());
    let stream_mode = match cfg.output_mode {
        CustomOutputMode::Ndjson => StreamMode::JsonLines,
        CustomOutputMode::Text | CustomOutputMode::Acp => StreamMode::PlainChunks,
    };
    let tier = match cfg.output_mode {
        CustomOutputMode::Acp => "Custom ACP",
        _ => "Custom CLI",
    };
    Box::leak(Box::new(RuntimeDescriptor {
        id,
        aliases,
        binaries,
        tier,
        default_model,
        fallback_models,
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode,
        permission_style: PermissionFlagStyle::None,
        allow_hosts,
        allow_env: &[],
        home_dirs,
        dispatchable: true,
    }))
}

/// Build a static [`RuntimeDescriptor`] metadata entry for a custom API provider.
pub fn descriptor_for_provider(cfg: &CustomProviderConfig) -> &'static RuntimeDescriptor {
    let key = format!("provider:{cfg:?}");
    let mut cache = DESCRIPTOR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.get(&key) {
        return existing;
    }
    let desc = build_descriptor_for_provider(cfg);
    cache.insert(key, desc);
    desc
}

fn build_descriptor_for_provider(cfg: &CustomProviderConfig) -> &'static RuntimeDescriptor {
    let id = leak_str(cfg.id.clone());
    let mut aliases = vec![id];
    let name = cfg.name.trim().to_ascii_lowercase();
    if !name.is_empty() && name != cfg.id {
        aliases.push(leak_str(name));
    }
    let aliases = Box::leak(aliases.into_boxed_slice());
    let default_model = leak_str(cfg.effective_default_model());
    let mut models = cfg.static_models();
    push_unique(&mut models, "default");
    let fallback_models = leak_strs(models);
    Box::leak(Box::new(RuntimeDescriptor {
        id,
        aliases,
        binaries: &[],
        tier: "Custom API",
        default_model,
        fallback_models,
        model_flag: None,
        base_args: &[],
        prompt_delivery: PromptDelivery::PositionalAfterDashDash,
        stream_mode: StreamMode::None,
        permission_style: PermissionFlagStyle::None,
        allow_hosts: &[],
        allow_env: &[],
        home_dirs: &[],
        dispatchable: false,
    }))
}

fn ensure_snapshot_loaded(snapshot: &mut CustomSnapshot) {
    let sig = snapshot_signature();
    if snapshot.loaded && snapshot.signature == sig {
        return;
    }
    let registry = load_custom_registry();
    let agent_configs = registry.agents.clone();
    let provider_configs = registry.providers.clone();
    let mut descriptors = Vec::new();
    let mut agent_descriptor_ids = Vec::new();
    for cfg in &provider_configs {
        let d = descriptor_for_provider(cfg);
        descriptors.push(d);
    }
    for cfg in &agent_configs {
        let d = descriptor_for_agent(cfg);
        descriptors.push(d);
        agent_descriptor_ids.push(d.id);
    }
    *snapshot = CustomSnapshot {
        loaded: true,
        signature: sig,
        registry,
        agent_configs,
        provider_configs,
        descriptors,
        agent_descriptor_ids,
    };
}

/// Force the next lookup to reload `providers.toml` / `agents.toml`.
pub fn refresh_custom_registry_cache() {
    if let Ok(mut snapshot) = SNAPSHOT.lock() {
        snapshot.loaded = false;
    }
}

/// Snapshot of the currently loaded registry (from cached config files).
pub fn cached_registry() -> CustomRegistry {
    let mut guard = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    ensure_snapshot_loaded(&mut guard);
    guard.registry.clone()
}

pub fn custom_registry_warnings() -> Vec<String> {
    let mut guard = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    ensure_snapshot_loaded(&mut guard);
    guard.registry.warnings.clone()
}

pub fn custom_provider_config(id_or_name: &str) -> Option<CustomProviderConfig> {
    let needle = id_or_name.trim().to_ascii_lowercase();
    let mut guard = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    ensure_snapshot_loaded(&mut guard);
    guard
        .provider_configs
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(&needle) || p.name.trim().eq_ignore_ascii_case(&needle))
        .cloned()
}

pub fn custom_agent_config(id_or_name: &str) -> Option<CustomAgentConfig> {
    let needle = id_or_name.trim().to_ascii_lowercase();
    let mut guard = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    ensure_snapshot_loaded(&mut guard);
    guard
        .agent_configs
        .iter()
        .find(|a| a.id.eq_ignore_ascii_case(&needle) || a.name.trim().eq_ignore_ascii_case(&needle))
        .cloned()
}

/// Find a cached `RuntimeDescriptor` for a custom provider or custom agent.
pub fn custom_runtime_descriptor(name_or_alias: &str) -> Option<&'static RuntimeDescriptor> {
    let needle = name_or_alias.trim().to_ascii_lowercase();
    let mut guard = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    ensure_snapshot_loaded(&mut guard);
    guard
        .descriptors
        .iter()
        .copied()
        .find(|d| d.id == needle || d.aliases.iter().any(|a| *a == needle))
}

pub fn custom_agent_descriptors() -> Vec<&'static RuntimeDescriptor> {
    let mut guard = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    ensure_snapshot_loaded(&mut guard);
    let ids = guard.agent_descriptor_ids.clone();
    let descs = guard.descriptors.clone();
    descs.into_iter().filter(|d| ids.contains(&d.id)).collect()
}

pub fn custom_agent_configs() -> Vec<CustomAgentConfig> {
    let mut guard = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    ensure_snapshot_loaded(&mut guard);
    guard.agent_configs.clone()
}

pub fn custom_provider_configs() -> Vec<CustomProviderConfig> {
    let mut guard = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    ensure_snapshot_loaded(&mut guard);
    guard.provider_configs.clone()
}

/// Expand `config_dirs` for Warden mounts: absolute, `~`, or relative to `$HOME`.
pub fn resolve_config_dir(dir: &str) -> PathBuf {
    let expanded = expand_tilde(dir);
    if expanded.is_absolute() {
        expanded
    } else if let Some(home) = dirs::home_dir() {
        home.join(expanded)
    } else {
        expanded
    }
}

/// Helper for tests/UI: ensure base URL looks valid.
pub fn validate_http_url(s: &str) -> bool {
    is_http_url(s)
}

/// Helper used when UI saves a quick provider: infer format from URL if not specified.
pub fn infer_api_format(base_url: &str) -> CustomApiFormat {
    let lower = base_url.to_ascii_lowercase();
    if lower.contains("anthropic") {
        CustomApiFormat::Anthropic
    } else if lower.contains("generativelanguage.googleapis.com") || lower.contains("gemini") {
        CustomApiFormat::Gemini
    } else {
        CustomApiFormat::OpenAiCompat
    }
}

/// Sandbox network mode helper kept for callers that want the effective Warden host list.
pub fn warden_allow_hosts_for_custom_agent(
    cfg: &CustomAgentConfig,
    network_mode: SandboxNetworkMode,
) -> Vec<String> {
    let mut hosts = custom_agent_allow_hosts(cfg);
    if network_mode == SandboxNetworkMode::Dev {
        for h in super::DEV_NETWORK_ALLOW_HOSTS {
            if !hosts.iter().any(|x| x == h) {
                hosts.push((*h).to_string());
            }
        }
    }
    hosts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_providers_and_agents_toml() {
        let providers_raw = r#"
# comment
[[provider]]
id = "groq"
name = "Groq"
api_format = "openai_compat"
base_url = "https://api.groq.com/openai/v1"
api_key_env = "GROQ_API_KEY"
default_model = "llama-3.3-70b-versatile"
models = ["llama-3.3-70b-versatile", "qwen-qwq-32b"]

[[provider]]
id = "lmstudio"
api_format = "openai_compat"
base_url = "http://127.0.0.1:1234/v1"
models = [
  "local-model-1",
  "local-model-2",
]
"#;
        let (providers, warnings) = parse_custom_providers_toml(providers_raw);
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(providers.len(), 2);
        assert_eq!(providers[0].id, "groq");
        assert_eq!(providers[0].api_format, CustomApiFormat::OpenAiCompat);
        assert_eq!(providers[0].api_key_env.as_deref(), Some("GROQ_API_KEY"));
        assert_eq!(
            providers[0].resolved_models_endpoint(),
            "https://api.groq.com/openai/v1/models"
        );
        assert_eq!(providers[1].models, vec!["local-model-1", "local-model-2"]);
        assert_eq!(providers[1].name, "lmstudio");

        let agents_raw = r#"
[[agent]]
id = "aider"
name = "Aider"
binary = "aider"
args = ["--message", "{{prompt}}", "--model", "{{model}}", "--cwd", "{{cwd}}"]
resume_args = ["--resume", "{{session_id}}", "--message", "{{prompt}}"]
models_cmd = ["aider", "--list-models"]
output_mode = "ndjson"
allow_hosts = ["api.openai.com", "*.openrouter.ai"]
config_dirs = ["~/.aider", "~/.config/aider"]
"#;
        let (agents, warnings) = parse_custom_agents_toml(agents_raw);
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(agents.len(), 1);
        let a = &agents[0];
        assert_eq!(a.id, "aider");
        assert_eq!(a.output_mode, CustomOutputMode::Ndjson);
        assert_eq!(a.allow_hosts, vec!["api.openai.com", "*.openrouter.ai"]);
        assert_eq!(
            a.effective_models_cmd(),
            Some(("aider".into(), vec!["--list-models".into()]))
        );
    }

    #[test]
    fn expands_template_args_without_shell_injection() {
        let cfg = CustomAgentConfig {
            id: "aider".into(),
            name: "Aider".into(),
            binary: "aider".into(),
            args: vec![
                "--message".into(),
                "{{prompt}}".into(),
                "--model={{model}}".into(),
                "--cwd".into(),
                "{{cwd}}".into(),
            ],
            resume_args: vec![
                "--session={{session_id}}".into(),
                "--message".into(),
                "{{prompt}}".into(),
            ],
            models_cmd: vec![],
            output_mode: CustomOutputMode::Text,
            allow_hosts: vec![],
            config_dirs: vec![],
        };
        let evil_prompt = "hello\"; rm -rf / # $(touch /tmp/pwn) `id`";
        let args = expand_agent_launch_args(
            &cfg,
            evil_prompt,
            "gpt-4o; echo hacked",
            Path::new("/work/project"),
            None,
        );
        assert_eq!(args.len(), 5);
        assert_eq!(args[0], "--message");
        assert_eq!(
            args[1], evil_prompt,
            "prompt must stay one literal argv token"
        );
        assert_eq!(args[2], "--model=gpt-4o; echo hacked");
        assert_eq!(args[3], "--cwd");
        assert_eq!(args[4], "/work/project");
        let resume = expand_agent_launch_args(
            &cfg,
            "next prompt",
            "model",
            Path::new("/work"),
            Some("sess-123"),
        );
        assert_eq!(resume[0], "--session=sess-123");
        assert_eq!(resume[2], "next prompt");
    }

    #[test]
    fn generates_warden_allow_hosts_for_custom_agent() {
        let cfg = CustomAgentConfig {
            id: "mycli".into(),
            name: "My CLI".into(),
            binary: "/usr/local/bin/mycli".into(),
            args: vec!["{{prompt}}".into()],
            resume_args: vec![],
            models_cmd: vec![],
            output_mode: CustomOutputMode::Text,
            allow_hosts: vec![
                "API.Example.com".into(),
                "*.example.org".into(),
                "bad/host".into(),
            ],
            config_dirs: vec![],
        };
        let hosts = custom_agent_allow_hosts(&cfg);
        assert_eq!(hosts, vec!["api.example.com", "*.example.org"]);
        let desc = descriptor_for_agent(&cfg);
        assert_eq!(desc.id, "mycli");
        assert_eq!(desc.allow_hosts, hosts.as_slice());
        assert_eq!(desc.tier, "Custom CLI");
        let dev_hosts = warden_allow_hosts_for_custom_agent(&cfg, SandboxNetworkMode::Dev);
        assert!(dev_hosts.contains(&"api.example.com".to_string()));
        assert!(dev_hosts.contains(&"github.com".to_string()));
    }

    #[test]
    fn malformed_toml_warns_without_crashing_and_keeps_valid_entries() {
        let raw = r#"
[[provider]]
id = "broken
base_url = "https://example.com/v1"
api_format = "openai_compat"

[[provider]]
id = "good"
api_format = "anthropic"
base_url = "https://api.anthropic.com/v1"
models = ["claude-sonnet-4-6"]
"#;
        let (providers, warnings) = parse_custom_providers_toml(raw);
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].id, "good");
        assert!(!warnings.is_empty());

        let (agents, warnings) = parse_custom_agents_toml(
            "[[agent]]\nid = \"a\"\nbinary = \"a\"\nargs = [\"unterminated\n",
        );
        assert!(agents.is_empty());
        assert!(!warnings.is_empty());

        let (agents2, warnings2) = parse_custom_agents_toml(
            "[[agent]]\nid = \"ok\"\nbinary = \"ok\"\noutput_mode = \"text\"\n",
        );
        assert_eq!(agents2.len(), 1);
        assert!(warnings2.is_empty(), "warnings: {warnings2:?}");
    }

    fn readme_toml_example(readme: &str, marker: &str) -> String {
        let start_marker = format!("<!-- {marker} -->");
        let start = readme
            .find(&start_marker)
            .unwrap_or_else(|| panic!("missing README marker {marker}"))
            + start_marker.len();
        let rest = &readme[start..];
        let fence = rest
            .find("```toml\n")
            .unwrap_or_else(|| panic!("missing toml fence after {marker}"))
            + "```toml\n".len();
        let body = &rest[fence..];
        let end = body
            .find("\n```")
            .unwrap_or_else(|| panic!("unterminated toml fence after {marker}"));
        body[..end].trim().to_string()
    }

    #[test]
    fn readme_custom_provider_and_agent_examples_load_cleanly() {
        let readme = include_str!("../../../../README.md");
        let providers_raw = readme_toml_example(readme, "docs:providers.toml");
        let agents_raw = readme_toml_example(readme, "docs:agents.toml");

        let tmp =
            std::env::temp_dir().join(format!("quel-readme-examples-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let providers_file = tmp.join("providers.toml");
        let agents_file = tmp.join("agents.toml");
        std::fs::write(&providers_file, &providers_raw).unwrap();
        std::fs::write(&agents_file, &agents_raw).unwrap();

        let reg = load_custom_registry_from_paths(Some(&providers_file), Some(&agents_file));
        assert!(
            reg.warnings.is_empty(),
            "README examples produced warnings: {:?}",
            reg.warnings
        );
        assert_eq!(reg.providers.len(), 3);
        assert!(reg.providers.iter().any(|p| {
            p.id == "groq"
                && p.api_format == CustomApiFormat::OpenAiCompat
                && p.api_key_env.as_deref() == Some("GROQ_API_KEY")
                && p.resolved_models_endpoint() == "https://api.groq.com/openai/v1/models"
        }));
        assert!(reg.providers.iter().any(|p| {
            p.id == "lmstudio"
                && p.is_local_endpoint()
                && p.api_key_env.is_none()
                && p.models == vec!["local-model-1", "local-model-2"]
        }));
        assert!(reg.providers.iter().any(|p| {
            p.id == "anthropic-direct"
                && p.api_format == CustomApiFormat::Anthropic
                && p.default_model.as_deref() == Some("claude-sonnet-4-6")
        }));

        assert_eq!(reg.agents.len(), 1);
        let aider = &reg.agents[0];
        assert_eq!(aider.id, "aider");
        assert_eq!(aider.output_mode, CustomOutputMode::Ndjson);
        assert_eq!(aider.allow_hosts, vec!["api.openai.com", "*.openrouter.ai"]);
        assert_eq!(aider.config_dirs, vec!["~/.aider", "~/.config/aider"]);
        assert_eq!(
            aider.effective_models_cmd(),
            Some(("aider".into(), vec!["--list-models".into()]))
        );
        let args = expand_agent_launch_args(
            aider,
            "hello",
            "gpt-4o-mini",
            Path::new("/work/app"),
            Some("sess-1"),
        );
        assert_eq!(args, vec!["--resume", "sess-1", "--message", "hello"]);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reloading_registry_reuses_descriptors_and_provider_ids_without_growth() {
        let tmp =
            std::env::temp_dir().join(format!("quel-registry-reload-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let providers = tmp.join("providers.toml");
        let agents = tmp.join("agents.toml");
        std::fs::write(
            &providers,
            "[[provider]]\nid = \"groq\"\nname = \"Groq\"\napi_format = \"openai_compat\"\nbase_url = \"https://api.groq.com/openai/v1\"\ndefault_model = \"llama-3.3-70b-versatile\"\nmodels = [\"llama-3.3-70b-versatile\"]\n",
        )
        .unwrap();
        std::fs::write(
            &agents,
            "[[agent]]\nid = \"aider\"\nname = \"Aider\"\nbinary = \"aider\"\nargs = [\"{{prompt}}\"]\noutput_mode = \"text\"\n",
        )
        .unwrap();

        // SAFETY: this test owns the two env vars for its duration and restores them on drop.
        unsafe {
            std::env::set_var(PROVIDERS_TOML_ENV, &providers);
            std::env::set_var(AGENTS_TOML_ENV, &agents);
        }
        struct EnvRestore;
        impl Drop for EnvRestore {
            fn drop(&mut self) {
                unsafe {
                    std::env::remove_var(PROVIDERS_TOML_ENV);
                    std::env::remove_var(AGENTS_TOML_ENV);
                }
                refresh_custom_registry_cache();
            }
        }
        let _restore = EnvRestore;

        refresh_custom_registry_cache();
        let first_registry = cached_registry();
        assert_eq!(first_registry.providers[0].id, "groq");
        let first_provider_desc = custom_runtime_descriptor("groq").unwrap();
        let first_agent_desc = custom_runtime_descriptor("aider").unwrap();
        let cache_entries = descriptor_cache_len();

        for _ in 0..100 {
            refresh_custom_registry_cache();
            let registry = cached_registry();
            assert_eq!(registry.providers[0].id, "groq");
            assert!(std::ptr::eq(
                first_provider_desc,
                custom_runtime_descriptor("groq").unwrap()
            ));
            assert!(std::ptr::eq(
                first_agent_desc,
                custom_runtime_descriptor("aider").unwrap()
            ));
            let native = crate::runtime::native_http_provider_from_runtime("groq").unwrap();
            assert_eq!(native.custom_id(), Some("groq"));
        }
        assert_eq!(
            descriptor_cache_len(),
            cache_entries,
            "reloading the registry must not allocate new leaked descriptors"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn renders_and_reparses_config_blocks() {
        let cfg = CustomProviderConfig {
            id: "groq".into(),
            name: "Groq".into(),
            api_format: CustomApiFormat::OpenAiCompat,
            base_url: "https://api.groq.com/openai/v1".into(),
            api_key_env: Some("GROQ_API_KEY".into()),
            default_model: Some("llama-3.3-70b-versatile".into()),
            models: vec!["llama-3.3-70b-versatile".into()],
            models_endpoint: None,
        };
        let block = render_provider_block(&cfg);
        let (parsed, warnings) = parse_custom_providers_toml(&block);
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(parsed, vec![cfg]);
        let agent = CustomAgentConfig {
            id: "aider".into(),
            name: "Aider".into(),
            binary: "aider".into(),
            args: vec!["--message".into(), "{{prompt}}".into()],
            resume_args: vec![],
            models_cmd: vec!["aider".into(), "--list-models".into()],
            output_mode: CustomOutputMode::Ndjson,
            allow_hosts: vec!["api.openai.com".into()],
            config_dirs: vec!["~/.aider".into()],
        };
        let (parsed_a, warnings) = parse_custom_agents_toml(&render_agent_block(&agent));
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(parsed_a, vec![agent]);
    }
}
