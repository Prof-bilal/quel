//! Deterministic zero-LLM Branded MCP Result Summarizer & 3-tier brand icon registry.
//!
//! Renders recognizable brand badges (`󰊫 Gmail`, ` GitHub`, ` Slack`, ` Postgres`, etc.)
//! with automatic `[GM]`/`[GH]` ASCII fallback when `QUEL_NERD_FONTS=0`, and extracts concise
//! 2-3 line previews of collected MCP data with `redact_secrets()` applied before display.

use crate::context::redact_secrets;
use crate::models::ToolCallRecord;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpBrand {
    pub server_id: &'static str,
    pub display_name: &'static str,
    pub nerd_glyph: &'static str,
    pub monogram: &'static str,
    pub color_rgb: (u8, u8, u8),
}

impl McpBrand {
    pub fn icon(&self) -> &'static str {
        if std::env::var("QUEL_NERD_FONTS")
            .is_ok_and(|v| v == "0" || v.eq_ignore_ascii_case("false"))
        {
            self.monogram
        } else {
            self.nerd_glyph
        }
    }
}

/// Branded MCP collected-data card rendered inline in chat and inspectable in the Right Side Panel.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpCollectedCard {
    pub server_id: String,
    pub tool_name: String,
    pub display_name: String,
    pub icon: String,
    pub monogram: String,
    pub color_rgb: (u8, u8, u8),
    pub headline: String,
    pub preview_lines: Vec<String>,
    pub item_count: usize,
    pub byte_len: usize,
    pub duration_ms: u64,
    pub read_only: bool,
    pub redacted_payload: String,
}

const BRAND_TABLE: &[McpBrand] = &[
    McpBrand {
        server_id: "gmail",
        display_name: "Gmail",
        nerd_glyph: "󰊫",
        monogram: "[GM]",
        color_rgb: (234, 67, 53),
    },
    McpBrand {
        server_id: "google-drive",
        display_name: "Google Drive",
        nerd_glyph: "󰊶",
        monogram: "[GD]",
        color_rgb: (52, 168, 83),
    },
    McpBrand {
        server_id: "google-calendar",
        display_name: "Calendar",
        nerd_glyph: "󰃭",
        monogram: "[GC]",
        color_rgb: (66, 133, 244),
    },
    McpBrand {
        server_id: "google-docs",
        display_name: "Google Docs",
        nerd_glyph: "󰈙",
        monogram: "[DO]",
        color_rgb: (66, 133, 244),
    },
    McpBrand {
        server_id: "google-sheets",
        display_name: "Google Sheets",
        nerd_glyph: "󰧷",
        monogram: "[GS]",
        color_rgb: (15, 157, 88),
    },
    McpBrand {
        server_id: "github",
        display_name: "GitHub",
        nerd_glyph: "",
        monogram: "[GH]",
        color_rgb: (230, 237, 243),
    },
    McpBrand {
        server_id: "slack",
        display_name: "Slack",
        nerd_glyph: "",
        monogram: "[SL]",
        color_rgb: (224, 30, 90),
    },
    McpBrand {
        server_id: "discord",
        display_name: "Discord",
        nerd_glyph: "󰙯",
        monogram: "[DC]",
        color_rgb: (88, 101, 242),
    },
    McpBrand {
        server_id: "postgres",
        display_name: "Postgres",
        nerd_glyph: "",
        monogram: "[PG]",
        color_rgb: (51, 103, 145),
    },
    McpBrand {
        server_id: "supabase",
        display_name: "Supabase",
        nerd_glyph: "⚡",
        monogram: "[SB]",
        color_rgb: (62, 207, 142),
    },
    McpBrand {
        server_id: "linear",
        display_name: "Linear",
        nerd_glyph: "◈",
        monogram: "[LN]",
        color_rgb: (94, 106, 210),
    },
    McpBrand {
        server_id: "notion",
        display_name: "Notion",
        nerd_glyph: "󰈙",
        monogram: "[NT]",
        color_rgb: (240, 240, 240),
    },
    McpBrand {
        server_id: "stripe",
        display_name: "Stripe",
        nerd_glyph: "󰆬",
        monogram: "[ST]",
        color_rgb: (99, 91, 255),
    },
    McpBrand {
        server_id: "figma",
        display_name: "Figma",
        nerd_glyph: "cv",
        monogram: "[FG]",
        color_rgb: (162, 89, 255),
    },
    McpBrand {
        server_id: "sentry",
        display_name: "Sentry",
        nerd_glyph: "󰀨",
        monogram: "[SN]",
        color_rgb: (108, 95, 199),
    },
    McpBrand {
        server_id: "cloudflare",
        display_name: "Cloudflare",
        nerd_glyph: "󰅟",
        monogram: "[CF]",
        color_rgb: (243, 128, 32),
    },
    McpBrand {
        server_id: "vercel",
        display_name: "Vercel",
        nerd_glyph: "▲",
        monogram: "[VC]",
        color_rgb: (245, 245, 245),
    },
    McpBrand {
        server_id: "filesystem",
        display_name: "Filesystem",
        nerd_glyph: "󰉋",
        monogram: "[FS]",
        color_rgb: (255, 189, 78),
    },
    McpBrand {
        server_id: "git",
        display_name: "Git",
        nerd_glyph: "",
        monogram: "[GT]",
        color_rgb: (240, 80, 50),
    },
    McpBrand {
        server_id: "fetch",
        display_name: "Web Fetch",
        nerd_glyph: "󰖟",
        monogram: "[WB]",
        color_rgb: (86, 182, 194),
    },
    McpBrand {
        server_id: "memory",
        display_name: "Memory",
        nerd_glyph: "󰧑",
        monogram: "[MM]",
        color_rgb: (198, 120, 221),
    },
    McpBrand {
        server_id: "repo-spine",
        display_name: "RepoSpine",
        nerd_glyph: "󰙅",
        monogram: "[RS]",
        color_rgb: (80, 200, 120),
    },
];

pub fn mcp_brand_for(server_id: &str) -> McpBrand {
    let lower = server_id.trim().to_ascii_lowercase();
    if let Some(hit) = BRAND_TABLE
        .iter()
        .find(|b| b.server_id == lower || lower.contains(b.server_id))
    {
        return *hit;
    }
    McpBrand {
        server_id: "mcp",
        display_name: "MCP",
        nerd_glyph: "󰌘",
        monogram: "[MC]",
        color_rgb: (255, 189, 78),
    }
}

/// Detect `(server_id, tool_name)` from an MCP tool name (`mcp__gmail__search`, `github.list_prs`, etc.).
pub fn detect_mcp_server_from_tool_name(raw_tool: &str) -> Option<(String, String)> {
    let trimmed = raw_tool.trim();
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("mcp__") {
        let mut parts = rest.splitn(2, "__");
        let server = parts.next()?.trim();
        let tool = parts.next().unwrap_or(rest).trim();
        if !server.is_empty() {
            return Some((server.to_string(), tool.to_string()));
        }
    }
    if let Some((prefix, tool)) = lower.split_once('.')
        && BRAND_TABLE.iter().any(|b| b.server_id == prefix)
    {
        return Some((prefix.to_string(), tool.to_string()));
    }
    for brand in BRAND_TABLE {
        if brand.server_id == "git" || brand.server_id == "fetch" || brand.server_id == "filesystem"
        {
            continue;
        }
        if lower.starts_with(&format!("{}_", brand.server_id))
            || lower.starts_with(&format!("{}-", brand.server_id))
        {
            return Some((brand.server_id.to_string(), trimmed.to_string()));
        }
    }
    None
}

/// Deterministically summarize any MCP tool payload (0 LLM tokens!) with secret redaction.
pub fn summarize_mcp_result(
    server_id: &str,
    tool_name: &str,
    raw_payload: &str,
    duration_ms: u64,
    read_only: bool,
) -> McpCollectedCard {
    let brand = mcp_brand_for(server_id);
    let redacted = redact_secrets(raw_payload);
    let byte_len = redacted.len();

    let mut preview_lines = Vec::new();
    let mut item_count = 0usize;

    if let Ok(val) = serde_json::from_str::<Value>(&redacted) {
        if let Some(arr) = extract_primary_array(&val) {
            item_count = arr.len();
            for item in arr.iter().take(3) {
                if let Some(line) = format_json_item(brand.server_id, item) {
                    preview_lines.push(truncate_preview(&line, 88));
                }
            }
        } else if let Some(obj) = val.as_object() {
            item_count = 1;
            if let Some(line) = format_json_item(brand.server_id, &val) {
                preview_lines.push(truncate_preview(&line, 88));
            } else {
                let keys: Vec<&str> = obj.keys().take(4).map(String::as_str).collect();
                preview_lines.push(format!("Fields: {}", keys.join(", ")));
            }
        }
    }

    if preview_lines.is_empty() {
        let first_lines: Vec<String> = redacted
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(3)
            .map(|l| truncate_preview(l, 88))
            .collect();
        item_count = first_lines.len().max(1);
        preview_lines = first_lines;
    }

    let unit = match brand.server_id {
        "gmail" => "threads",
        "github" => "items",
        "postgres" | "supabase" => "rows",
        "slack" | "discord" => "messages",
        "linear" => "issues",
        _ => "items",
    };
    let headline = format!(
        "{} · Collected {} {unit} ({} · {})",
        brand.display_name,
        item_count,
        format_bytes_compact(byte_len),
        if read_only { "🛡 RO" } else { "🛡 RW" }
    );

    McpCollectedCard {
        server_id: server_id.to_string(),
        tool_name: tool_name.to_string(),
        display_name: brand.display_name.to_string(),
        icon: brand.icon().to_string(),
        monogram: brand.monogram.to_string(),
        color_rgb: brand.color_rgb,
        headline,
        preview_lines,
        item_count,
        byte_len,
        duration_ms,
        read_only,
        redacted_payload: redacted,
    }
}

/// Extract branded MCP cards from a completed turn's `ToolCallRecord` list so external CLI
/// agents automatically get Branded MCP Collected-Data Cards.
pub fn extract_mcp_cards_from_tool_calls(tool_calls: &[ToolCallRecord]) -> Vec<McpCollectedCard> {
    let mut cards = Vec::new();
    for tc in tool_calls {
        let Some((server_id, tool_name)) = detect_mcp_server_from_tool_name(&tc.name) else {
            continue;
        };
        let lower_tool = tool_name.to_ascii_lowercase();
        let read_only = ![
            "write", "create", "delete", "update", "send", "post", "push", "drop",
        ]
        .iter()
        .any(|kw| lower_tool.contains(kw));
        let payload = if tc.summary.trim().is_empty() {
            format!("Executed `{}`", tc.name)
        } else {
            tc.summary.clone()
        };
        cards.push(summarize_mcp_result(
            &server_id,
            &tool_name,
            &payload,
            tc.duration_ms.unwrap_or(0),
            read_only,
        ));
    }
    cards
}

fn extract_primary_array(val: &Value) -> Option<&Vec<Value>> {
    if let Some(arr) = val.as_array() {
        return Some(arr);
    }
    for key in [
        "items", "messages", "threads", "rows", "results", "issues", "prs", "data", "files",
    ] {
        if let Some(arr) = val.get(key).and_then(|v| v.as_array()) {
            return Some(arr);
        }
    }
    None
}

fn format_json_item(server_id: &str, item: &Value) -> Option<String> {
    let obj = item.as_object()?;
    let pick = |keys: &[&str]| -> Option<String> {
        keys.iter().find_map(|k| {
            obj.get(*k).and_then(|v| match v {
                Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
        })
    };
    match server_id {
        "gmail" => {
            let subj = pick(&["subject", "title", "snippet"])?;
            let from = pick(&["from", "sender"]).unwrap_or_default();
            if from.is_empty() {
                Some(format!("• \"{subj}\""))
            } else {
                Some(format!("• \"{subj}\"  from {from}"))
            }
        }
        "github" | "linear" => {
            let title = pick(&["title", "name", "summary"])?;
            let num = pick(&["number", "id", "key"]).unwrap_or_default();
            let state = pick(&["state", "status"]).unwrap_or_default();
            let prefix = if num.is_empty() {
                String::new()
            } else {
                format!("#{num} ")
            };
            let suffix = if state.is_empty() {
                String::new()
            } else {
                format!(" · {state}")
            };
            Some(format!("• {prefix}\"{title}\"{suffix}"))
        }
        _ => {
            let title = pick(&["title", "name", "subject", "path", "url", "id", "message"])?;
            Some(format!("• {title}"))
        }
    }
}

fn format_bytes_compact(bytes: usize) -> String {
    if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_gmail_and_github_and_redacts_secrets() {
        let gmail_json = r#"{"threads":[
            {"subject":"Stripe Payout #4821","from":"billing@stripe.com"},
            {"subject":"API Key leak sk-ant-api03-secretvalue123456789012345","from":"ops@acme.dev"}
        ]}"#;
        let card = summarize_mcp_result("gmail", "search_messages", gmail_json, 410, true);
        assert_eq!(card.display_name, "Gmail");
        assert_eq!(card.item_count, 2);
        assert!(card.headline.contains("Collected 2 threads"));
        assert!(!card.redacted_payload.contains("secretvalue123456789012345"));

        let detected = detect_mcp_server_from_tool_name("mcp__github__list_pull_requests");
        assert_eq!(
            detected,
            Some(("github".into(), "list_pull_requests".into()))
        );
    }
}
