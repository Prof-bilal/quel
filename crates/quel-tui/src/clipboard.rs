use base64::Engine as _;
use quel_core::ChatMessage;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Format an OSC 52 clipboard write sequence (`\x1b]52;c;<base64>\x07`) for Ghostty, tmux, Herdr, and SSH.
pub fn format_osc52(text: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    format!("\x1b]52;c;{b64}\x07")
}

/// Strip leading TUI box-drawing characters (such as streaming `│ ` borders) from copied text
/// while preserving intentional indentation.
pub fn strip_box_borders(text: &str) -> String {
    text.lines()
        .map(|line| {
            let trimmed_lead = line.trim_start_matches(' ');
            if let Some(rest) = trimmed_lead
                .strip_prefix("│ ")
                .or_else(|| trimmed_lead.strip_prefix('│'))
                .or_else(|| trimmed_lead.strip_prefix("┃ "))
                .or_else(|| trimmed_lead.strip_prefix('┃'))
            {
                rest
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Format an entire chat thread as clean Markdown for `Y` full-thread copy.
pub fn format_thread_as_markdown(messages: &[ChatMessage]) -> String {
    let mut sections = Vec::new();
    for msg in messages {
        if msg.body.trim().is_empty() {
            continue;
        }
        let author = if msg.is_user {
            "You".to_string()
        } else if !msg.handle.is_empty() {
            msg.handle.clone()
        } else {
            msg.sender.clone()
        };
        let clean_body = strip_box_borders(&msg.body);
        sections.push(format!("### {author}\n\n{clean_body}"));
    }
    sections.join("\n\n---\n\n")
}

/// Universal 3-layer non-blocking clipboard writer:
/// 1. Emits OSC 52 (`\x1b]52;c;<base64>\x07`) off-thread for Ghostty, tmux, Herdr, and SSH.
/// 2. On Wayland/Hyprland, invokes `wl-copy` first and lets its daemonized selection owner live
///    (never killing it after 2s and avoiding `arboard` display stalls).
/// 3. Otherwise writes via `arboard` with `xclip` / `xsel` fallback on a background thread.
pub fn copy_to_clipboard(text: &str) {
    let clean = strip_box_borders(text);
    let seq = format_osc52(&clean);
    spawn_blocking_detached(move || {
        // Emit OSC 52 on the background thread so stdout flush never stalls mouse/key frames.
        let _ = io::stdout().write_all(seq.as_bytes());
        let _ = io::stdout().flush();
        write_os_clipboard(clean);
    });
}

fn spawn_blocking_detached<F>(f: F)
where
    F: FnOnce() + Send + 'static,
{
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn_blocking(f);
    } else {
        std::thread::spawn(f);
    }
}

fn write_os_clipboard(owned: String) {
    // On Wayland/Hyprland, `wl-copy` forks a lightweight clipboard owner and returns immediately.
    // Running it first (and NEVER killing it if it stays resident) avoids `arboard` XWayland stalls
    // and keeps the clipboard alive after copy completes.
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && let Ok(mut child) = std::process::Command::new("wl-copy")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(owned.as_bytes());
        }
        // Reap the short-lived parent process if it forked; never kill a resident selection owner.
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(150);
        while std::time::Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        return;
    }

    let arboard_ok = arboard::Clipboard::new()
        .and_then(|mut cb| cb.set_text(owned.clone()))
        .is_ok();
    if !arboard_ok {
        for (bin, args) in [
            ("wl-copy", &[][..]),
            ("xclip", &["-selection", "clipboard"][..]),
            ("xsel", &["--clipboard", "--input"][..]),
        ] {
            if let Ok(mut child) = std::process::Command::new(bin)
                .args(args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(owned.as_bytes());
                }
                wait_with_timeout(&mut child, HELPER_TIMEOUT);
                break;
            }
        }
    }
}

const HELPER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// Wait for `child` up to `timeout`, then kill + reap it so helpers can never hang or zombie.
fn wait_with_timeout(child: &mut std::process::Child, timeout: std::time::Duration) {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

/// Run a short-lived helper command to completion on a blocking thread with a hard timeout.
fn run_with_timeout_ms(
    bin: &str,
    args: &[&str],
    timeout: std::time::Duration,
) -> Option<std::process::Output> {
    use std::io::Read;
    let mut child = std::process::Command::new(bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    wait_with_timeout(&mut child, timeout);
    let status = child.wait().ok()?;
    let stdout = reader.join().ok()?;
    Some(std::process::Output {
        status,
        stdout,
        stderr: Vec::new(),
    })
}

fn run_with_timeout(bin: &str, args: &[&str]) -> Option<std::process::Output> {
    run_with_timeout_ms(bin, args, HELPER_TIMEOUT)
}

/// Read text from the system clipboard (`arboard` with `wl-paste` / `xclip` fallback) for `Ctrl+V`.
/// Every external helper is bounded by a 2s timeout so the TUI event loop can never freeze.
pub fn read_clipboard_text() -> Option<String> {
    if let Ok(mut cb) = arboard::Clipboard::new()
        && let Ok(text) = cb.get_text()
        && !text.is_empty()
    {
        return Some(text);
    }
    for (bin, args) in [
        ("wl-paste", &["--no-newline"][..]),
        ("xclip", &["-o", "-selection", "clipboard"][..]),
        ("xsel", &["--clipboard", "--output"][..]),
    ] {
        if let Some(out) = run_with_timeout(bin, args)
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

/// Read an image from the system clipboard (`arboard`, `wl-paste --type image/png`, or
/// `xclip -selection clipboard -t image/png -o`) and save it as `.quel/attachments/<uuid>.png`.
#[allow(dead_code)]
pub fn read_clipboard_image() -> Option<PathBuf> {
    save_clipboard_image_to(Path::new(".quel/attachments"))
}

/// Read an image from the system clipboard and save it as `<uuid>.png` inside `attachments_dir`.
pub fn save_clipboard_image_to(attachments_dir: &Path) -> Option<PathBuf> {
    let png_bytes = read_clipboard_png_bytes()?;
    std::fs::create_dir_all(attachments_dir).ok()?;
    let path = attachments_dir.join(format!("{}.png", next_attachment_uuid()));
    std::fs::write(&path, &png_bytes).ok()?;
    Some(path)
}

fn read_clipboard_png_bytes() -> Option<Vec<u8>> {
    let image_probe_timeout = std::time::Duration::from_millis(500);
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        // Fast Wayland probe: check `--list-types` first so text clipboards return in <10ms
        if let Some(types) = run_with_timeout_ms("wl-paste", &["--list-types"], image_probe_timeout)
            && types.status.success()
            && String::from_utf8_lossy(&types.stdout).contains("image/png")
            && let Some(out) =
                run_with_timeout_ms("wl-paste", &["--type", "image/png"], HELPER_TIMEOUT)
            && out.status.success()
            && out.stdout.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return Some(out.stdout);
        }
    } else if std::env::var_os("DISPLAY").is_some()
        && let Some(out) = run_with_timeout_ms(
            "xclip",
            &["-selection", "clipboard", "-t", "image/png", "-o"],
            image_probe_timeout,
        )
        && out.status.success()
        && out.stdout.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        return Some(out.stdout);
    }

    None
}

fn next_attachment_uuid() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let hi = (nanos >> 64) as u64 ^ ((pid as u64) << 16) ^ seq;
    let lo = nanos as u64 ^ seq.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        (hi >> 32) as u32,
        ((hi >> 16) & 0xffff) as u16,
        (hi & 0x0fff) as u16,
        ((lo >> 48) as u16 & 0x3fff) | 0x8000,
        lo & 0x0000_ffff_ffff_ffff,
    )
}

/// Open `path` with `mpv` (for video files if installed) or `xdg-open`, without blocking the event loop.
pub fn open_media_detached(path: &str) -> std::io::Result<&'static str> {
    let lower = path.to_lowercase();
    let is_video = lower.ends_with(".mp4")
        || lower.ends_with(".webm")
        || lower.ends_with(".mkv")
        || lower.ends_with(".mov");
    if is_video && quel_core::find_in_path("mpv").is_some() {
        let mut child = std::process::Command::new("mpv")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        spawn_blocking_detached(move || {
            let _ = child.wait();
        });
        return Ok("mpv");
    }
    open_path_detached(path)?;
    Ok("xdg-open")
}

/// Open `path` with `xdg-open` without blocking the event loop: the child is reaped (or killed
/// after a timeout) on a background thread. Returns an error only if spawning fails.
pub fn open_path_detached(path: &str) -> std::io::Result<()> {
    let mut child = std::process::Command::new("xdg-open")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    spawn_blocking_detached(move || {
        wait_with_timeout(&mut child, std::time::Duration::from_secs(10))
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc52_encodes_base64_with_bel_terminator() {
        let seq = format_osc52("hello quel");
        assert_eq!(seq, "\x1b]52;c;aGVsbG8gcXVlbA==\x07");
    }

    #[test]
    fn strip_box_borders_removes_streaming_bars_without_touching_code() {
        let raw = "  │ fn main() {\n  │     println!(\"hi\");\n  │ }";
        assert_eq!(
            strip_box_borders(raw),
            "fn main() {\n    println!(\"hi\");\n}"
        );
    }

    #[test]
    fn formats_thread_as_clean_markdown() {
        let msgs = vec![
            ChatMessage {
                sender: "You".into(),
                handle: "@you".into(),
                timestamp: "now".into(),
                body: "Explain Rust ownership".into(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: true,
            },
            ChatMessage {
                sender: "Builder".into(),
                handle: "@builder".into(),
                timestamp: "now".into(),
                body: "Each value has one owner.".into(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: false,
            },
        ];
        let md = format_thread_as_markdown(&msgs);
        assert!(md.contains("### You\n\nExplain Rust ownership"));
        assert!(md.contains("### @builder\n\nEach value has one owner."));
        assert!(md.contains("---"));
    }
}
