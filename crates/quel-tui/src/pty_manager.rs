use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// A single background interactive PTY playground session (e.g. `freebuff`, `colab`, `claude`, shell).
pub struct PtySession {
    pub id: String,
    pub title: String,
    pub command: String,
    pub parser: Arc<Mutex<vt100::Parser>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    killer: Arc<Mutex<Box<dyn ChildKiller + Send + Sync>>>,
    pub alive: Arc<AtomicBool>,
    pub unread: Arc<AtomicBool>,
    pub rows: u16,
    pub cols: u16,
}

impl PtySession {
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn is_unread(&self) -> bool {
        self.unread.load(Ordering::Relaxed)
    }

    pub fn clear_unread(&self) {
        self.unread.store(false, Ordering::Relaxed);
    }

    /// Snapshot plain text from the virtual terminal screen (useful for tests/debugging).
    #[cfg(test)]
    pub fn screen_contents(&self) -> String {
        self.parser
            .lock()
            .map(|p| p.screen().contents())
            .unwrap_or_default()
    }
}

/// Manages multiple concurrent background PTY playground sessions without blocking the TUI loop.
pub struct PtyManager {
    sessions: HashMap<String, PtySession>,
    order: Vec<String>,
    focused_id: Arc<Mutex<Option<String>>>,
    redraw_tx: Option<mpsc::Sender<String>>,
    next_seq: usize,
}

impl Default for PtyManager {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Drop for PtyManager {
    fn drop(&mut self) {
        for (_, sess) in self.sessions.drain() {
            if let Ok(mut killer) = sess.killer.lock() {
                let _ = killer.kill();
            }
            sess.alive.store(false, Ordering::Relaxed);
        }
        self.order.clear();
    }
}

impl PtyManager {
    pub fn new(redraw_tx: Option<mpsc::Sender<String>>) -> Self {
        Self {
            sessions: HashMap::new(),
            order: Vec::new(),
            focused_id: Arc::new(Mutex::new(None)),
            redraw_tx,
            next_seq: 1,
        }
    }

    pub fn set_redraw_tx(&mut self, tx: mpsc::Sender<String>) {
        self.redraw_tx = Some(tx);
    }

    pub fn focused_session_id(&self) -> Option<String> {
        self.focused_id.lock().ok().and_then(|g| g.clone())
    }

    /// Tell reader tasks which PTY session is currently focused so redraw notifications
    /// fire ONLY when the active session updates (keeping background sessions at 0.0% UI CPU).
    pub fn set_focused(&self, session_id: Option<&str>) {
        if let Ok(mut guard) = self.focused_id.lock() {
            *guard = session_id.map(str::to_string);
        }
        if let Some(id) = session_id
            && let Some(sess) = self.sessions.get(id)
        {
            sess.clear_unread();
        }
    }

    /// Spawn a new concurrent background PTY session and return its unique `session_id`.
    pub fn spawn_session(
        &mut self,
        title: impl Into<String>,
        bin: &str,
        args: &[String],
        cwd: Option<&Path>,
        rows: u16,
        cols: u16,
    ) -> Result<String> {
        let rows = rows.max(4);
        let cols = cols.max(20);
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("failed to allocate PTY pair")?;

        let mut cmd = CommandBuilder::new(bin);
        for a in args {
            cmd.arg(a);
        }
        if let Some(dir) = cwd
            && dir.is_dir()
        {
            cmd.cwd(dir);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("failed to spawn PTY command `{bin}`"))?;
        let killer = child.clone_killer();
        // Drop slave handle in parent so EOF is observed cleanly when child exits.
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .context("failed to clone PTY reader")?;
        let writer = pair
            .master
            .take_writer()
            .context("failed to take PTY writer")?;

        let id = format!("pty-{}", self.next_seq);
        self.next_seq += 1;

        let raw_title = title.into();
        // F3: Explicitly label interactive PTY sessions that are not wrapped by Warden.
        let is_warden_wrapped = Path::new(bin)
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("warden"));
        let title_str = if is_warden_wrapped || raw_title.contains("[UNSANDBOXED]") {
            raw_title
        } else {
            format!("{raw_title} [UNSANDBOXED]")
        };
        let command_str = if args.is_empty() {
            bin.to_string()
        } else {
            format!("{bin} {}", args.join(" "))
        };

        let parser = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, 1000)));
        let alive = Arc::new(AtomicBool::new(true));
        let unread = Arc::new(AtomicBool::new(false));

        let parser_bg = parser.clone();
        let alive_bg = alive.clone();
        let unread_bg = unread.clone();
        let focused_bg = self.focused_id.clone();
        let redraw_bg = self.redraw_tx.clone();
        let id_bg = id.clone();

        // Dedicated non-blocking reader thread (blocks only on OS read(), never on Tokio reactor).
        std::thread::Builder::new()
            .name(format!("quel-{id_bg}"))
            .spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if let Ok(mut p) = parser_bg.lock() {
                                p.process(&buf[..n]);
                            }
                            let is_focused = focused_bg
                                .lock()
                                .ok()
                                .and_then(|g| g.as_deref().map(|f| f == id_bg))
                                .unwrap_or(false);
                            if is_focused {
                                if let Some(tx) = &redraw_bg {
                                    let _ = tx.try_send(id_bg.clone());
                                }
                            } else {
                                unread_bg.store(true, Ordering::Relaxed);
                            }
                        }
                        Err(_) => break,
                    }
                }
                let _ = child.wait();
                alive_bg.store(false, Ordering::Relaxed);
                if let Some(tx) = &redraw_bg {
                    let _ = tx.try_send(id_bg);
                }
            })
            .context("failed to spawn PTY reader thread")?;

        let session = PtySession {
            id: id.clone(),
            title: title_str,
            command: command_str,
            parser,
            writer: Arc::new(Mutex::new(writer)),
            master: Arc::new(Mutex::new(pair.master)),
            killer: Arc::new(Mutex::new(killer)),
            alive,
            unread,
            rows,
            cols,
        };

        self.sessions.insert(id.clone(), session);
        self.order.push(id.clone());
        Ok(id)
    }

    pub fn write_bytes(&self, session_id: &str, bytes: &[u8]) -> Result<()> {
        let Some(sess) = self.sessions.get(session_id) else {
            anyhow::bail!("PTY session `{session_id}` not found");
        };
        if !sess.is_alive() {
            return Ok(());
        }
        let mut w = sess
            .writer
            .lock()
            .map_err(|_| anyhow::anyhow!("PTY writer lock poisoned"))?;
        w.write_all(bytes)?;
        w.flush()?;
        Ok(())
    }

    pub fn write_key(&self, session_id: &str, key: KeyEvent) -> Result<()> {
        let bytes = encode_key_event(key);
        if !bytes.is_empty() {
            self.write_bytes(session_id, &bytes)?;
        }
        Ok(())
    }

    pub fn resize_session(&mut self, session_id: &str, rows: u16, cols: u16) {
        let rows = rows.max(4);
        let cols = cols.max(20);
        if let Some(sess) = self.sessions.get_mut(session_id) {
            if sess.rows == rows && sess.cols == cols {
                return;
            }
            sess.rows = rows;
            sess.cols = cols;
            if let Ok(master) = sess.master.lock() {
                let _ = master.resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                });
            }
            if let Ok(mut parser) = sess.parser.lock() {
                parser.screen_mut().set_size(rows, cols);
            }
        }
    }

    pub fn resize_all(&mut self, rows: u16, cols: u16) {
        let ids: Vec<String> = self.order.clone();
        for id in ids {
            self.resize_session(&id, rows, cols);
        }
    }

    /// Cleanly terminate and remove a playground session.
    pub fn close_session(&mut self, session_id: &str) -> bool {
        self.order.retain(|id| id != session_id);
        if let Some(sess) = self.sessions.remove(session_id) {
            if let Ok(mut killer) = sess.killer.lock() {
                let _ = killer.kill();
            }
            sess.alive.store(false, Ordering::Relaxed);
            if let Ok(mut guard) = self.focused_id.lock()
                && guard.as_deref() == Some(session_id)
            {
                *guard = None;
            }
            true
        } else {
            false
        }
    }

    pub fn get(&self, session_id: &str) -> Option<&PtySession> {
        self.sessions.get(session_id)
    }

    pub fn ordered_sessions(&self) -> Vec<&PtySession> {
        self.order
            .iter()
            .filter_map(|id| self.sessions.get(id))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn session_by_index(&self, idx: usize) -> Option<&str> {
        self.order.get(idx).map(String::as_str)
    }

    pub fn next_session_id(&self, current: &str) -> Option<String> {
        if self.order.is_empty() {
            return None;
        }
        let pos = self.order.iter().position(|id| id == current).unwrap_or(0);
        let next = (pos + 1) % self.order.len();
        self.order.get(next).cloned()
    }

    pub fn default_shell() -> String {
        std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "/bin/sh".to_string())
    }
}

/// Convert a crossterm `KeyEvent` into VT100/xterm input bytes for an embedded PTY.
pub fn encode_key_event(key: KeyEvent) -> Vec<u8> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let mut out = Vec::new();
    if alt {
        out.push(0x1b);
    }
    match key.code {
        KeyCode::Char(c) => {
            if ctrl {
                let lower = c.to_ascii_lowercase();
                if lower.is_ascii_lowercase() {
                    out.push((lower as u8) - b'a' + 1);
                } else if c == ' ' || c == '@' {
                    out.push(0);
                } else if c == '[' {
                    out.push(0x1b);
                } else if c == '\\' {
                    out.push(0x1c);
                } else if c == ']' {
                    out.push(0x1d);
                }
            } else {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
        KeyCode::Enter => out.push(b'\r'),
        KeyCode::Backspace => out.push(0x7f),
        KeyCode::Tab => out.push(b'\t'),
        KeyCode::BackTab => out.extend_from_slice(b"\x1b[Z"),
        KeyCode::Esc => out.push(0x1b),
        KeyCode::Up => out.extend_from_slice(b"\x1b[A"),
        KeyCode::Down => out.extend_from_slice(b"\x1b[B"),
        KeyCode::Right => out.extend_from_slice(b"\x1b[C"),
        KeyCode::Left => out.extend_from_slice(b"\x1b[D"),
        KeyCode::Home => out.extend_from_slice(b"\x1b[H"),
        KeyCode::End => out.extend_from_slice(b"\x1b[F"),
        KeyCode::PageUp => out.extend_from_slice(b"\x1b[5~"),
        KeyCode::PageDown => out.extend_from_slice(b"\x1b[6~"),
        KeyCode::Insert => out.extend_from_slice(b"\x1b[2~"),
        KeyCode::Delete => out.extend_from_slice(b"\x1b[3~"),
        KeyCode::F(n) => {
            let seq: &[u8] = match n {
                1 => b"\x1bOP",
                2 => b"\x1bOQ",
                3 => b"\x1bOR",
                4 => b"\x1bOS",
                5 => b"\x1b[15~",
                6 => b"\x1b[17~",
                7 => b"\x1b[18~",
                8 => b"\x1b[19~",
                9 => b"\x1b[20~",
                10 => b"\x1b[21~",
                11 => b"\x1b[23~",
                12 => b"\x1b[24~",
                _ => b"",
            };
            out.extend_from_slice(seq);
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn spawns_two_concurrent_sessions_without_blocking_and_closes_cleanly() {
        let (tx, mut rx) = mpsc::channel(64);
        let mut mgr = PtyManager::new(Some(tx));

        // 1. Short-lived echo session
        let id1 = mgr
            .spawn_session(
                "echo-test",
                "/bin/sh",
                &["-c".into(), "echo QUEL_PTY_ONE".into()],
                None,
                24,
                80,
            )
            .expect("spawn echo session");

        // 2. Concurrent interactive `sh` session
        let id2 = mgr
            .spawn_session("shell-test", "/bin/sh", &[], None, 24, 80)
            .expect("spawn sh session");

        assert_eq!(mgr.len(), 2);
        mgr.set_focused(Some(&id2));

        // Send a command to the interactive shell
        mgr.write_bytes(&id2, b"echo QUEL_PTY_TWO\n")
            .expect("write to sh");

        // Wait up to 3s for both outputs to arrive in vt100 parsers
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut saw_one = false;
        let mut saw_two = false;
        while Instant::now() < deadline && !(saw_one && saw_two) {
            if let Some(s1) = mgr.get(&id1)
                && s1.screen_contents().contains("QUEL_PTY_ONE")
            {
                saw_one = true;
            }
            if let Some(s2) = mgr.get(&id2)
                && s2.screen_contents().contains("QUEL_PTY_TWO")
            {
                saw_two = true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        assert!(saw_one, "first concurrent PTY should capture QUEL_PTY_ONE");
        assert!(saw_two, "second concurrent PTY should capture QUEL_PTY_TWO");
        // Focused session should have sent at least one redraw notification
        assert!(
            rx.try_recv().is_ok(),
            "focused session should emit redraw ping"
        );

        // Detach focus and verify close_session cleans up cleanly
        mgr.set_focused(None);
        assert!(mgr.close_session(&id2));
        assert!(mgr.close_session(&id1));
        assert!(mgr.is_empty());
    }

    #[test]
    fn encodes_control_and_arrow_keys() {
        assert_eq!(
            encode_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            vec![0x03]
        );
        assert_eq!(
            encode_key_event(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)),
            b"\x1b[A".to_vec()
        );
        assert_eq!(
            encode_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            vec![b'\r']
        );
    }
}
