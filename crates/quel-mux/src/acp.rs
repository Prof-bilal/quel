use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Negotiated ACP v1 agent capabilities.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AcpCapabilities {
    pub supports_resume: bool,
    pub supports_close: bool,
    pub supports_load_session: bool,
}

/// MCP server descriptor injected into `session/new` `mcpServers`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcpMcpServer {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
}

/// CLI transport resolution ladder: Native ACP -> Adapter ACP -> Direct PTY fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportKind {
    NativeAcp { bin: String, args: Vec<String> },
    PtyFallback { bin: String, args: Vec<String> },
}

pub fn resolve_cli_transport(runtime: &str) -> TransportKind {
    match runtime.trim().to_lowercase().as_str() {
        "gemini" => TransportKind::NativeAcp {
            bin: "gemini".into(),
            args: vec!["--acp".into()],
        },
        "devin" | "devin acp" => TransportKind::NativeAcp {
            bin: "devin".into(),
            args: vec!["acp".into()],
        },
        "codex" => TransportKind::PtyFallback {
            bin: "codex".into(),
            args: vec![],
        },
        _ => TransportKind::PtyFallback {
            bin: "claude".into(),
            args: vec![],
        },
    }
}

/// Lightweight, 100% `Send` ACP v1 JSON-RPC 2.0 client over stdio.
pub struct AcpClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    pub capabilities: AcpCapabilities,
    pub session_id: Option<String>,
}

impl AcpClient {
    pub async fn spawn(bin: &str, args: &[String], cwd: &Path) -> Result<Self> {
        let mut cmd = Command::new(bin);
        cmd.args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd
            .spawn()
            .with_context(|| format!("failed to spawn ACP agent `{bin}`"))?;

        let stdin = child.stdin.take().context("missing ACP child stdin")?;
        let stdout = BufReader::new(child.stdout.take().context("missing ACP child stdout")?);

        Ok(Self {
            child,
            stdin,
            stdout,
            next_id: 1,
            capabilities: AcpCapabilities::default(),
            session_id: None,
        })
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    async fn rpc_call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let mut line = serde_json::to_string(&req)?;
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).await?;
        self.stdin.flush().await?;

        let mut resp_line = String::new();
        loop {
            resp_line.clear();
            let n = self.stdout.read_line(&mut resp_line).await?;
            if n == 0 {
                anyhow::bail!("ACP agent EOF while waiting for `{method}` response");
            }
            let val: Value = serde_json::from_str(resp_line.trim())?;
            if val.get("id").and_then(|v| v.as_u64()) == Some(id) {
                if let Some(err) = val.get("error") {
                    anyhow::bail!("ACP `{method}` error: {err}");
                }
                return Ok(val.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    async fn rpc_notify(&mut self, method: &str, params: Value) -> Result<()> {
        let notif = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        let mut line = serde_json::to_string(&notif)?;
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).await?;
        self.stdin.flush().await?;
        Ok(())
    }

    pub async fn initialize(&mut self) -> Result<AcpCapabilities> {
        let res = self
            .rpc_call(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true } }
                }),
            )
            .await?;

        let caps = res.get("agentCapabilities").unwrap_or(&Value::Null);
        let sess = caps.get("sessionCapabilities").unwrap_or(&Value::Null);
        self.capabilities = AcpCapabilities {
            supports_resume: sess.get("resume").is_some_and(|v| !v.is_null()),
            supports_close: sess.get("close").is_some_and(|v| !v.is_null()),
            supports_load_session: caps
                .get("loadSession")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        };
        Ok(self.capabilities.clone())
    }

    pub async fn session_new(
        &mut self,
        cwd: &Path,
        mcp_servers: &[AcpMcpServer],
    ) -> Result<String> {
        let res = self
            .rpc_call(
                "session/new",
                json!({
                    "cwd": cwd.to_string_lossy(),
                    "mcpServers": mcp_servers,
                }),
            )
            .await?;
        let sid = res
            .get("sessionId")
            .and_then(|v| v.as_str())
            .context("missing sessionId in ACP session/new response")?
            .to_string();
        self.session_id = Some(sid.clone());
        Ok(sid)
    }

    pub async fn session_resume_or_load(
        &mut self,
        session_id: &str,
        cwd: &Path,
        mcp_servers: &[AcpMcpServer],
    ) -> Result<bool> {
        if self.capabilities.supports_resume {
            let _ = self
                .rpc_call(
                    "session/resume",
                    json!({
                        "sessionId": session_id,
                        "cwd": cwd.to_string_lossy(),
                        "mcpServers": mcp_servers,
                    }),
                )
                .await?;
            self.session_id = Some(session_id.to_string());
            return Ok(true);
        }
        if self.capabilities.supports_load_session {
            let _ = self
                .rpc_call(
                    "session/load",
                    json!({
                        "sessionId": session_id,
                        "cwd": cwd.to_string_lossy(),
                        "mcpServers": mcp_servers,
                    }),
                )
                .await?;
            self.session_id = Some(session_id.to_string());
            return Ok(true);
        }
        Ok(false)
    }

    pub async fn session_cancel(&mut self) -> Result<()> {
        if let Some(sid) = self.session_id.clone() {
            self.rpc_notify("session/cancel", json!({ "sessionId": sid }))
                .await?;
        }
        Ok(())
    }

    /// Send ACP `session/cancel` (best-effort, 100ms timeout) and terminate the child's
    /// process group with `SIGINT` -> `grace` (500ms) -> `SIGKILL`.
    pub async fn cancel_and_terminate(&mut self, grace: std::time::Duration) -> Result<()> {
        let _ = tokio::time::timeout(std::time::Duration::from_millis(100), self.session_cancel())
            .await;
        crate::governor::terminate_process_group(&mut self.child, grace).await;
        Ok(())
    }

    pub async fn session_close(&mut self) -> Result<()> {
        if let Some(sid) = self.session_id.take()
            && self.capabilities.supports_close
        {
            let _ = self
                .rpc_call("session/close", json!({ "sessionId": sid }))
                .await;
        }
        let _ = self.child.kill().await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_native_acp_vs_pty_fallback() {
        assert_eq!(
            resolve_cli_transport("gemini"),
            TransportKind::NativeAcp {
                bin: "gemini".into(),
                args: vec!["--acp".into()]
            }
        );
        assert_eq!(
            resolve_cli_transport("claude"),
            TransportKind::PtyFallback {
                bin: "claude".into(),
                args: vec![]
            }
        );
    }
}
