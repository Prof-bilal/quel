//! Optional loopback-only HTTP intake (`127.0.0.1:0` ephemeral port, per-run bearer token)
//! strictly reserved for future `Quel Pin` MV3 browser extension intake.
//! Disabled by default; never binds unless explicitly enabled.

use anyhow::{Context, Result};
use rand::RngCore;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

#[derive(Debug, Clone)]
pub struct PinHttpInfo {
    pub addr: SocketAddr,
    pub bearer_token: String,
}

pub fn generate_bearer_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub async fn start_pin_http_server(
    shutdown: Arc<Notify>,
) -> Result<(PinHttpInfo, tokio::task::JoinHandle<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("failed to bind loopback pin HTTP endpoint")?;
    let addr = listener.local_addr()?;
    let bearer_token = generate_bearer_token();
    let expected_auth = format!("Bearer {bearer_token}");

    let handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown.notified() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else { break; };
                    let auth = expected_auth.clone();
                    tokio::spawn(async move {
                        let _ = handle_conn(stream, &auth).await;
                    });
                }
            }
        }
    });

    Ok((PinHttpInfo { addr, bearer_token }, handle))
}

async fn handle_conn(mut stream: TcpStream, expected_auth: &str) -> Result<()> {
    let mut buf = vec![0u8; 16 * 1024];
    let n = stream.read(&mut buf).await?;
    if n == 0 {
        return Ok(());
    }
    let raw = String::from_utf8_lossy(&buf[..n]);
    let mut lines = raw.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut authorized = false;
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("authorization")
            && v.trim() == expected_auth
        {
            authorized = true;
        }
    }

    if !authorized {
        write_json_response(
            &mut stream,
            "401 Unauthorized",
            json!({ "ok": false, "error": "missing or invalid bearer token" }),
        )
        .await?;
        return Ok(());
    }

    match (method, path) {
        ("GET", "/v1/health") => {
            write_json_response(
                &mut stream,
                "200 OK",
                json!({ "ok": true, "service": "quel-pin-intake" }),
            )
            .await?;
        }
        ("POST", "/v1/pin") => {
            let body = raw.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
            let payload: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            write_json_response(
                &mut stream,
                "202 Accepted",
                json!({ "ok": true, "queued": true, "received": payload }),
            )
            .await?;
        }
        _ => {
            write_json_response(
                &mut stream,
                "404 Not Found",
                json!({ "ok": false, "error": "not found" }),
            )
            .await?;
        }
    }
    Ok(())
}

async fn write_json_response(stream: &mut TcpStream, status: &str, body: Value) -> Result<()> {
    let encoded = serde_json::to_string(&body)?;
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{encoded}",
        encoded.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}
