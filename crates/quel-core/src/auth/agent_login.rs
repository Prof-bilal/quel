use anyhow::Result;

/// In-module login flow for an agent CLI. The login command runs headlessly; Quel shows its
/// URL/code in a modal, opens the browser, and forwards any pasted code/token to stdin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentLoginSpec {
    pub agent: &'static str,
    pub aliases: &'static [&'static str],
    pub label: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub input_hint: &'static str,
    /// True when the CLI waits for a pasted OAuth code or token on stdin.
    pub paste_code: bool,
}

pub const AGENT_LOGIN_SPECS: &[AgentLoginSpec] = &[
    AgentLoginSpec {
        agent: "kiro",
        aliases: &["kiro-cli"],
        label: "Kiro",
        program: "kiro-cli",
        args: &["login", "--license", "free", "--use-device-flow"],
        input_hint: "Browser sign-in opens automatically. Paste a code only if asked.",
        paste_code: false,
    },
    AgentLoginSpec {
        agent: "grok",
        aliases: &[],
        label: "Grok",
        program: "grok",
        args: &["login", "--device-auth"],
        input_hint: "Browser sign-in opens automatically. Confirm the code in the browser.",
        paste_code: false,
    },
    AgentLoginSpec {
        agent: "codex",
        aliases: &[],
        label: "Codex",
        program: "codex",
        args: &["login", "--device-auth"],
        input_hint: "Browser sign-in opens automatically. Enter the one-time code in the browser.",
        paste_code: false,
    },
    AgentLoginSpec {
        agent: "amp",
        aliases: &[],
        label: "Amp",
        program: "amp",
        args: &["login"],
        input_hint: "Browser sign-in opens automatically. Confirm the code shown.",
        paste_code: false,
    },
    AgentLoginSpec {
        agent: "agy",
        aliases: &[],
        label: "Agy",
        program: "agy",
        args: &["login"],
        input_hint: "Google sign-in opens in your browser. Finish there.",
        paste_code: false,
    },
    AgentLoginSpec {
        agent: "claude",
        aliases: &[],
        label: "Claude Code",
        program: "claude",
        args: &["auth", "login"],
        input_hint: "Open the browser page, then paste the code here and press Enter.",
        paste_code: true,
    },
    AgentLoginSpec {
        agent: "devin",
        aliases: &[],
        label: "Devin",
        program: "devin",
        args: &["auth", "login", "--force-manual-token-flow"],
        input_hint: "Paste the Devin token here and press Enter.",
        paste_code: true,
    },
];

pub fn agent_login_spec(name: &str) -> Option<&'static AgentLoginSpec> {
    let needle = name
        .trim()
        .trim_start_matches('/')
        .trim_start_matches('@')
        .to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    AGENT_LOGIN_SPECS.iter().find(|spec| {
        spec.agent.eq_ignore_ascii_case(&needle)
            || spec
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(&needle))
    })
}

pub fn supported_agent_login_names() -> String {
    AGENT_LOGIN_SPECS
        .iter()
        .map(|s| format!("/{}", s.agent))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn open_agent_login_url(url: &str) -> Result<()> {
    webbrowser::open(url.trim())?;
    Ok(())
}

/// True when an agent error means the user must sign in first.
pub fn is_agent_login_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    [
        "not logged in",
        "please log in",
        "please login",
        "login required",
        "not signed in",
        "not authenticated",
        "no saved account",
        "sign in to",
        "sign in first",
        "run kiro-cli login",
        "use /login",
        "failed to authenticate",
        "authentication failed",
        "expired credentials",
        "invalid credentials",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentLoginParsed {
    pub url: Option<String>,
    pub code: Option<String>,
}

/// Extract the browser URL and device/user code from agent CLI login output.
pub fn parse_agent_login_output(_agent: &str, text: &str) -> AgentLoginParsed {
    let clean = strip_terminal_noise(text);
    let url = extract_url(&clean);
    let code = url
        .as_deref()
        .and_then(extract_user_code_from_url)
        .or_else(|| extract_code_token(&clean));
    AgentLoginParsed { url, code }
}

fn strip_terminal_noise(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    // Skip CSI sequence until final byte '@'..='~'.
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // Skip OSC until BEL or ST.
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' {
                            break;
                        }
                        if c == '\u{1b}' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
            continue;
        }
        if ch == '\r' {
            out.push('\n');
        } else if ch == '\n' || ch == '\t' || !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

fn extract_url(text: &str) -> Option<String> {
    for raw in text.split_whitespace() {
        let candidate = raw.trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';'
            )
        });
        if let Some(pos) = candidate
            .find("https://")
            .or_else(|| candidate.find("http://"))
        {
            let url = &candidate[pos..];
            let trimmed = url.trim_end_matches(|c: char| {
                matches!(c, '.' | ',' | ';' | ')' | ']' | '}' | '"' | '\'')
            });
            if trimmed.len() > 8 {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn extract_user_code_from_url(url: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=')
            && key.eq_ignore_ascii_case("user_code")
        {
            let decoded = value.replace("%2D", "-").replace("%2d", "-");
            let trimmed = decoded.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn extract_code_token(text: &str) -> Option<String> {
    for raw in text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                ':' | ',' | ';' | '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>'
            )
    }) {
        let token = raw.trim_matches('.');
        if token.len() < 7 || token.len() > 20 {
            continue;
        }
        if !token.contains('-') {
            continue;
        }
        if !token
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
        {
            continue;
        }
        let letters = token.chars().filter(|c| c.is_ascii_uppercase()).count();
        let digits = token.chars().filter(|c| c.is_ascii_digit()).count();
        if letters >= 4 && (digits >= 1 || token.matches('-').count() == 1) {
            return Some(token.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_agent_login_names() {
        assert_eq!(agent_login_spec("kiro").unwrap().agent, "kiro");
        assert_eq!(agent_login_spec("/kiro-cli").unwrap().agent, "kiro");
        assert_eq!(agent_login_spec("@devin").unwrap().agent, "devin");
        assert_eq!(agent_login_spec("codex").unwrap().program, "codex");
        assert!(agent_login_spec("unknown").is_none());
        assert!(supported_agent_login_names().contains("/kiro"));
    }

    #[test]
    fn parses_kiro_device_output() {
        let text = "\nConfirm the following code in the browser\nCode: VZGM-ZZNP\n\nOpen this URL: https://view.awsapps.com/start/#/device?user_code=VZGM-ZZNP\n\u{1b}[?25l\r▰▱ Logging in...";
        let parsed = parse_agent_login_output("kiro", text);
        assert_eq!(parsed.code.as_deref(), Some("VZGM-ZZNP"));
        assert!(
            parsed
                .url
                .as_deref()
                .unwrap()
                .contains("user_code=VZGM-ZZNP")
        );
    }

    #[test]
    fn parses_codex_one_time_code() {
        let text = "1. Open this link in your browser and sign in\n   https://auth.openai.com/codex/device\n\n2. Enter this one-time code (expires in 15 minutes)\n   G97U-3O0L2\n";
        let parsed = parse_agent_login_output("codex", text);
        assert_eq!(
            parsed.url.as_deref(),
            Some("https://auth.openai.com/codex/device")
        );
        assert_eq!(parsed.code.as_deref(), Some("G97U-3O0L2"));
    }

    #[test]
    fn parses_grok_and_claude_output() {
        let grok = "https://accounts.x.ai/oauth2/device?user_code=X8YA-2S6B\n\n  X8YA-2S6B";
        let parsed = parse_agent_login_output("grok", grok);
        assert_eq!(parsed.code.as_deref(), Some("X8YA-2S6B"));
        let claude = "Opening browser to sign in…\nIf the browser didn't open, visit:\nhttps://claude.ai/oauth/authorize?code=abc\nPaste code here if prompted >";
        let parsed = parse_agent_login_output("claude", claude);
        assert!(
            parsed
                .url
                .as_deref()
                .unwrap()
                .starts_with("https://claude.ai/oauth/authorize")
        );
        assert!(parsed.code.is_none());
    }

    #[test]
    fn detects_login_errors() {
        assert!(is_agent_login_error(
            "kiro exited: Not logged in. Set KIRO_API_KEY"
        ));
        assert!(is_agent_login_error("Please log in to use Devin"));
        assert!(!is_agent_login_error("model not found"));
    }
}
