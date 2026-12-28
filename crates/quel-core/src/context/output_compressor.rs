/// Deterministic 4-8 KiB build/test output compressor + secret redactor.
/// Strips ANSI codes and noisy `Compiling ...` lines while preserving compiler errors,
/// failing test names/assertions, and the tail summary.
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 6_144; // 6 KiB (within 4-8 KiB target)

/// Hard ceiling (64 KiB) for captured tool/command output stored in memory per message.
pub const MAX_CAPTURED_OUTPUT_BYTES: usize = 64 * 1024;

/// Truncate `input` to at most `max_bytes` bytes on a valid UTF-8 char boundary.
/// When truncated and space permits, appends `\n...[truncated]` while keeping the
/// returned string's byte length `<= max_bytes`.
pub fn truncate_utf8_bytes(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_string();
    }
    const MARKER: &str = "\n...[truncated]";
    if max_bytes <= MARKER.len() {
        let end = floor_char_boundary(input, max_bytes);
        return input[..end].to_string();
    }
    let keep = floor_char_boundary(input, max_bytes - MARKER.len());
    let mut out = String::with_capacity(keep + MARKER.len());
    out.push_str(&input[..keep]);
    out.push_str(MARKER);
    out
}

pub fn compress_tool_output(raw: &str, max_bytes: usize, full_log_path: Option<&str>) -> String {
    let cap = max_bytes.clamp(1024, 8192);
    let cleaned = redact_secrets(&strip_ansi(raw));

    let mut kept_lines: Vec<&str> = Vec::new();
    let all_lines: Vec<&str> = cleaned.lines().collect();

    for line in &all_lines {
        let t = line.trim();
        if t.starts_with("Compiling ")
            || t.starts_with("Downloading ")
            || t.starts_with("Downloaded ")
            || t.starts_with("Checking ")
            || t.starts_with("Fresh ")
            || t.is_empty()
        {
            continue;
        }
        kept_lines.push(line);
    }

    // Always retain the last 8 lines as tail summary
    let tail_start = all_lines.len().saturating_sub(8);
    let tail = all_lines[tail_start..].join("\n");

    let mut result = kept_lines.join("\n");
    if !result.ends_with(&tail) && !tail.trim().is_empty() {
        result.push_str("\n--- tail ---\n");
        result.push_str(&tail);
    }

    if result.len() <= cap {
        return result;
    }

    // Hard cap at `cap` preserving head errors + tail summary
    let head_budget = cap / 2;
    let tail_budget = cap.saturating_sub(head_budget + 120);
    let head_end = floor_char_boundary(&result, head_budget);
    let tail_begin = ceil_char_boundary(&result, result.len().saturating_sub(tail_budget));
    let dropped_kib = (result.len().saturating_sub(cap) as f32) / 1024.0;
    let log_hint = full_log_path.unwrap_or("<memory>");

    format!(
        "{}\n\n[truncated {:.1} KiB; full log at {log_hint}]\n\n{}",
        &result[..head_end],
        dropped_kib,
        &result[tail_begin..]
    )
}

pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Redact common API token patterns before output enters LLM context or logs.
pub fn redact_secrets(input: &str) -> String {
    let mut out = input.to_string();
    for prefix in [
        "sk-ant-", "sk-", "ghp_", "AIza", "xoxb-", "Bearer ", "hf_", "cf_", "cfut_", "cfat_",
    ] {
        let mut search_start = 0;
        while let Some(rel) = out[search_start..].find(prefix) {
            let idx = search_start + rel;
            let start = idx + prefix.len();
            if out[start..].starts_with("[REDACTED]") {
                search_start = start + "[REDACTED]".len();
                continue;
            }
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ')'))
                .map(|o| start + o)
                .unwrap_or(out.len());
            let token = &out[start..end];
            if end > start && token != "[REDACTED]" && !token.ends_with("[REDACTED]") {
                out.replace_range(start..end, "[REDACTED]");
                search_start = start + "[REDACTED]".len();
            } else {
                search_start = start.max(idx + 1);
            }
        }
    }
    let out = redact_aws_access_keys(&out);
    redact_kv_secrets(&out)
}

/// Redact standalone AWS access key IDs (`AKIA` followed by 16 uppercase ASCII
/// letters/digits) even when they are not in a recognized key-value pair.
fn redact_aws_access_keys(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        let boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        let has_key = i + 20 <= bytes.len()
            && &bytes[i..i + 4] == b"AKIA"
            && bytes[i + 4..i + 20]
                .iter()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            && (i + 20 == bytes.len() || !bytes[i + 20].is_ascii_alphanumeric());
        if boundary && has_key {
            out.push_str("[REDACTED]");
            i += 20;
            continue;
        }
        let ch = input[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_sensitive_kv_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower == "token"
        || lower == "password"
        || lower == "api_key"
        || lower == "api-key"
        || lower == "apikey"
        || lower.ends_with("_token")
        || lower.ends_with("-token")
        || lower.ends_with("_password")
        || lower.ends_with("-password")
        || lower.ends_with("_api_key")
        || lower.ends_with("-api-key")
        || lower.ends_with("_apikey")
}

/// Redact `token=`, `password=`, and `api_key=` style key-value pairs while
/// preserving the key name and surrounding quotes.
fn redact_kv_secrets(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            let mut key_end = i;
            while key_end > 0 && bytes[key_end - 1].is_ascii_whitespace() {
                key_end -= 1;
            }
            let mut key_start = key_end;
            while key_start > 0
                && (bytes[key_start - 1].is_ascii_alphanumeric()
                    || matches!(bytes[key_start - 1], b'_' | b'-'))
            {
                key_start -= 1;
            }
            if key_start < key_end && is_sensitive_kv_key(&input[key_start..key_end]) {
                out.push('=');
                let mut j = i + 1;
                while j < bytes.len() && matches!(bytes[j], b' ' | b'\t') {
                    out.push(bytes[j] as char);
                    j += 1;
                }
                let already_redacted = input[j..].starts_with("[REDACTED]");
                if j < bytes.len() && matches!(bytes[j], b'"' | b'\'') {
                    let quote = bytes[j];
                    out.push(quote as char);
                    j += 1;
                    let value_start = j;
                    while j < bytes.len() && bytes[j] != quote && !matches!(bytes[j], b'\n' | b'\r')
                    {
                        j += 1;
                    }
                    if j > value_start {
                        if &input[value_start..j] == "[REDACTED]" {
                            out.push_str(&input[value_start..j]);
                        } else {
                            out.push_str("[REDACTED]");
                        }
                    }
                    i = j;
                    continue;
                }
                if already_redacted {
                    out.push_str("[REDACTED]");
                    i = j + "[REDACTED]".len();
                    continue;
                }
                let value_start = j;
                while j < bytes.len()
                    && !bytes[j].is_ascii_whitespace()
                    && !matches!(bytes[j], b',' | b'&' | b';' | b'"' | b'\'' | b'}' | b']')
                {
                    j += 1;
                }
                if j > value_start {
                    out.push_str("[REDACTED]");
                }
                i = j;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_common_provider_tokens_and_key_value_secrets() {
        let input = "sk-secret123 ghp_secret456 AKIAABCDEFGHIJKLMNOP hf_secret789 cf_secretabc Bearer tok_secretxyz token=abc123 password=hunter2 api_key=key456";
        let out = redact_secrets(input);
        for secret in [
            "sk-secret123",
            "ghp_secret456",
            "AKIAABCDEFGHIJKLMNOP",
            "hf_secret789",
            "cf_secretabc",
            "tok_secretxyz",
            "abc123",
            "hunter2",
            "key456",
        ] {
            assert!(!out.contains(secret), "secret `{secret}` survived: {out}");
        }
        assert!(out.contains("[REDACTED]"));
        assert!(out.contains("token=[REDACTED]"));
        assert!(out.contains("password=[REDACTED]"));
        assert!(out.contains("api_key=[REDACTED]"));

        let multiple = redact_secrets("sk-one sk-two ghp_three ghp_four");
        for secret in ["sk-one", "sk-two", "ghp_three", "ghp_four"] {
            assert!(
                !multiple.contains(secret),
                "multiple secret `{secret}` survived: {multiple}"
            );
        }
        assert_eq!(
            multiple,
            redact_secrets(&multiple),
            "redaction must be idempotent"
        );
    }

    #[test]
    fn compresses_noisy_cargo_output_and_redacts_secrets() {
        let mut raw = String::new();
        for i in 0..200 {
            raw.push_str(&format!("   Compiling crate_{i} v0.1.0\n"));
        }
        raw.push_str("\x1b[31merror[E0425]\x1b[0m: cannot find value `x`\n");
        raw.push_str("token=sk-ant-supersecret12345\n");
        raw.push_str("test result: FAILED. 10 passed; 1 failed\n");

        let out = compress_tool_output(&raw, 4096, Some("/tmp/build.log"));
        assert!(out.len() <= 4096);
        assert!(!out.contains("Compiling crate_0"));
        assert!(out.contains("error[E0425]"));
        assert!(out.contains("test result: FAILED"));
        assert!(!out.contains("supersecret12345"));
        assert!(out.contains("[REDACTED]"));
    }

    #[test]
    fn truncate_utf8_bytes_respects_char_boundaries_and_64k_cap() {
        // Multi-byte UTF-8 characters (4-byte emoji + 3-byte CJK) must never panic or exceed max_bytes.
        let emoji_str = "🦀日本語".repeat(6_000); // > 64 KiB
        assert!(emoji_str.len() > MAX_CAPTURED_OUTPUT_BYTES);
        let capped = truncate_utf8_bytes(&emoji_str, MAX_CAPTURED_OUTPUT_BYTES);
        assert!(capped.len() <= MAX_CAPTURED_OUTPUT_BYTES);
        assert!(capped.ends_with("\n...[truncated]"));

        // Cutting right in the middle of a 4-byte emoji with a tiny cap never panics.
        let tiny = truncate_utf8_bytes("🦀🦀🦀", 5);
        assert!(tiny.len() <= 5);
        assert_eq!(tiny, "🦀");

        // Short strings pass through untouched.
        assert_eq!(truncate_utf8_bytes("hello 🦀", 64), "hello 🦀");
    }
}
