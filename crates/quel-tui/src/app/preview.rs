//! Managed host-reachable dev-server preview launcher (`/preview`).
//!
//! Warden isolates sandbox loopback (`bwrap --unshare-net`) and tears down turn process groups
//! when an agent finishes. `/preview` launches the project's dev server on the host bound to
//! `127.0.0.1:<port>` inside its own process group, displays the live URL in the top bar,
//! opens it in the host browser via `xdg-open`, and tears it down cleanly on `/preview stop`
//! or when Quel exits.

use super::*;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Debug)]
pub struct PreviewServer {
    pub pid: u32,
    pub port: u16,
    pub url: String,
    pub command: String,
    pub project_dir: PathBuf,
}

impl PreviewServer {
    pub fn is_listening(&self) -> bool {
        TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], self.port)),
            Duration::from_millis(80),
        )
        .is_ok()
    }
}

impl Drop for PreviewServer {
    fn drop(&mut self) {
        if self.pid > 0 {
            quel_mux::kill_process_group(self.pid);
        }
    }
}

/// Find a free host loopback port preferring `3000..=3059`, falling back to an OS ephemeral port.
pub fn pick_preview_port(preferred: u16) -> Option<u16> {
    for port in preferred..preferred.saturating_add(60) {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Some(port);
        }
    }
    TcpListener::bind(("127.0.0.1", 0))
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
}

/// Auto-detect a safe, host-reachable dev server command for `project_dir`.
pub fn detect_preview_command(project_dir: &Path, port: u16) -> Option<(String, Vec<String>)> {
    let pkg_path = project_dir.join("package.json");
    if pkg_path.is_file()
        && let Ok(raw) = std::fs::read_to_string(&pkg_path)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(scripts) = val.get("scripts").and_then(|s| s.as_object())
    {
        let script_name = if scripts.contains_key("dev") {
            Some("dev")
        } else if scripts.contains_key("start") {
            Some("start")
        } else if scripts.contains_key("preview") {
            Some("preview")
        } else {
            None
        };
        if let Some(script) = script_name {
            let script_body = scripts
                .get(script)
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let pm = if project_dir.join("pnpm-lock.yaml").exists()
                && quel_core::find_in_path("pnpm").is_some()
            {
                "pnpm"
            } else if (project_dir.join("bun.lock").exists()
                || project_dir.join("bun.lockb").exists())
                && quel_core::find_in_path("bun").is_some()
            {
                "bun"
            } else if project_dir.join("yarn.lock").exists()
                && quel_core::find_in_path("yarn").is_some()
            {
                "yarn"
            } else {
                "npm"
            };
            let mut args = vec!["run".to_string(), script.to_string()];
            // Forward explicit host/port flags for Next.js and Vite so the server binds 127.0.0.1:<port>.
            if script_body.contains("next ") || script_body.trim() == "next" {
                args.push("--".into());
                args.push("-H".into());
                args.push("127.0.0.1".into());
                args.push("-p".into());
                args.push(port.to_string());
            } else if script_body.contains("vite") {
                args.push("--".into());
                args.push("--host".into());
                args.push("127.0.0.1".into());
                args.push("--port".into());
                args.push(port.to_string());
            }
            return Some((pm.to_string(), args));
        }
    }

    if project_dir.join("index.html").is_file() || project_dir.join("public/index.html").is_file() {
        let dir = if project_dir.join("index.html").is_file() {
            "."
        } else {
            "public"
        };
        if quel_core::find_in_path("python3").is_some() {
            return Some((
                "python3".into(),
                vec![
                    "-m".into(),
                    "http.server".into(),
                    port.to_string(),
                    "--bind".into(),
                    "127.0.0.1".into(),
                    "--directory".into(),
                    dir.into(),
                ],
            ));
        }
    }
    None
}

impl App {
    pub fn handle_preview_command(&mut self, args: &str) {
        let trimmed = args.trim();
        let mut parts = trimmed.split_whitespace();
        let sub = parts.next().unwrap_or("start");
        let rest: String = parts.collect::<Vec<_>>().join(" ");

        match sub.to_ascii_lowercase().as_str() {
            "stop" | "kill" | "off" => {
                if let Some(srv) = self.preview_server.take() {
                    let url = srv.url.clone();
                    drop(srv);
                    self.state.status_toast = Some(format!("Stopped preview server ({url})"));
                } else {
                    self.state.status_toast = Some("No preview server running".into());
                }
            }
            "open" | "browser" => {
                if let Some(srv) = &self.preview_server {
                    match clipboard::open_path_detached(&srv.url) {
                        Ok(()) => {
                            self.state.status_toast = Some(format!("Opened {} in browser", srv.url));
                        }
                        Err(e) => {
                            self.state.status_toast =
                                Some(format!("Open {} failed: {e}", srv.url));
                        }
                    }
                } else {
                    self.state.status_toast =
                        Some("No preview running — run `/preview` first".into());
                }
            }
            "status" => {
                if let Some(srv) = &self.preview_server {
                    let state = if srv.is_listening() {
                        "listening"
                    } else {
                        "starting..."
                    };
                    self.state.status_toast = Some(format!(
                        "Preview {state}: {} (pid {}, `{}`)",
                        srv.url, srv.pid, srv.command
                    ));
                } else {
                    self.state.status_toast = Some(
                        "Preview stopped · Run `/preview` or `/preview <cmd>` to start on 127.0.0.1"
                            .into(),
                    );
                }
            }
            "start" => {
                self.start_preview_server(if rest.trim().is_empty() {
                    None
                } else {
                    Some(rest.trim())
                });
            }
            _ => {
                // Treat `/preview <custom command...>` as starting that custom command.
                self.start_preview_server(Some(trimmed));
            }
        }
    }

    pub fn start_preview_server(&mut self, custom_cmd: Option<&str>) {
        // If already running for the active project and no custom override was given, open it!
        let project_dir = self.active_project_dir();
        if custom_cmd.is_none()
            && let Some(existing) = &self.preview_server
            && existing.project_dir == project_dir
        {
            let url = existing.url.clone();
            let _ = clipboard::open_path_detached(&url);
            self.state.status_toast = Some(format!(
                "Preview already running: {url} · `/preview stop` to stop"
            ));
            return;
        }
        // Stop any previous preview server cleanly before launching a new one.
        self.preview_server = None;

        let Some(port) = pick_preview_port(3000) else {
            self.state.status_toast = Some("Could not allocate a free loopback port".into());
            return;
        };
        let url = format!("http://127.0.0.1:{port}");

        let (mut cmd, display_cmd) = if let Some(raw) = custom_cmd.filter(|s| !s.trim().is_empty())
        {
            let mut c = Command::new("sh");
            c.args(["-lc", raw]);
            (c, raw.to_string())
        } else if let Some((bin, args)) = detect_preview_command(&project_dir, port) {
            let mut c = Command::new(&bin);
            c.args(&args);
            let disp = format!("{bin} {}", args.join(" "));
            (c, disp)
        } else {
            self.state.status_toast = Some(
                "No dev script or index.html detected · Run `/preview <cmd>` (e.g. `/preview npm run dev`)"
                    .into(),
            );
            return;
        };

        cmd.current_dir(&project_dir)
            .env("PORT", port.to_string())
            .env("HOST", "127.0.0.1")
            .env("HOSTNAME", "127.0.0.1")
            .env("BROWSER", "none")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        match cmd.spawn() {
            Ok(child) => {
                let pid = child.id();
                self.preview_server = Some(PreviewServer {
                    pid,
                    port,
                    url: url.clone(),
                    command: display_cmd.clone(),
                    project_dir,
                });
                self.state.status_toast = Some(format!(
                    "Preview started: {url} (`{display_cmd}`) · `/preview open` or `/preview stop`"
                ));
            }
            Err(e) => {
                self.state.status_toast =
                    Some(format!("Failed to start preview `{display_cmd}`: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_preview_command_picks_next_and_vite_host_port_flags() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("quel-prev-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"dev":"next dev"}}"#,
        )
        .unwrap();
        let (bin, args) = detect_preview_command(&dir, 3005).expect("detect next dev");
        assert!(matches!(bin.as_str(), "npm" | "pnpm" | "bun" | "yarn"));
        assert!(args.contains(&"127.0.0.1".to_string()));
        assert!(args.contains(&"3005".to_string()));

        std::fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"dev":"vite"}}"#,
        )
        .unwrap();
        let (_bin, vargs) = detect_preview_command(&dir, 3006).expect("detect vite");
        assert!(vargs.contains(&"--host".to_string()));
        assert!(vargs.contains(&"3006".to_string()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pick_preview_port_finds_available_loopback_port() {
        let port = pick_preview_port(3000).expect("free loopback port");
        assert!(port >= 1024);
    }
}
