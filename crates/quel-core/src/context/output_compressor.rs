/// Deterministic 4-8 KiB build/test output compressor + secret redactor.
/// Strips ANSI codes and noisy `Compiling ...` lines while preserving compiler errors,
/// failing test names/assertions, and the tail summary.
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 6_144; // 6 KiB (within 4-8 KiB target)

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
    for prefix in ["sk-ant-", "sk-", "ghp_", "AIza", "xoxb-", "Bearer "] {
        while let Some(idx) = out.find(prefix) {
            let start = idx + prefix.len();
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',')
                .map(|o| start + o)
                .unwrap_or(out.len());
            if end > start && &out[start..end] != "[REDACTED]" {
                out.replace_range(start..end, "[REDACTED]");
            } else {
                break;
            }
        }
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
}
