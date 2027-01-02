//! Zero-friction SSH config auto-discovery, dedicated `quel_ed25519` key manager,
//! 1-line `quel pair` reverse-enrollment generator, and 1-click remote Ollama SSH tunnel builder.

use crate::exec::posix_single_quote;
use crate::store::RemoteBoxRecord;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Parsed non-wildcard host block from `~/.ssh/config`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SshConfigHost {
    pub alias: String,
    pub hostname: String,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
    pub proxy_jump: Option<String>,
}

impl SshConfigHost {
    pub fn ssh_target(&self) -> String {
        let host = if self.hostname.is_empty() {
            &self.alias
        } else {
            &self.hostname
        };
        match self.user.as_deref().filter(|u| !u.is_empty()) {
            Some(u) => format!("{u}@{host}"),
            None => host.to_string(),
        }
    }

    pub fn to_remote_box_record(&self) -> RemoteBoxRecord {
        RemoteBoxRecord {
            id: format!("ssh:{}", self.alias),
            name: self.alias.clone(),
            provider_id: "ssh-config".into(),
            kind: "vps".into(),
            ssh_target: self.ssh_target(),
            tailscale_ip: String::new(),
            ssh_key_path: self.identity_file.clone().unwrap_or_default(),
            ollama_url: String::new(),
            warden_ready: false,
            last_checked_at: 0,
        }
    }
}

/// Parse `~/.ssh/config` content into concrete connectable hosts (skipping wildcard `*`/`?` patterns
/// and negation `!` entries).
pub fn parse_ssh_config_str(raw: &str) -> Vec<SshConfigHost> {
    let mut out = Vec::new();
    let mut current: Vec<SshConfigHost> = Vec::new();

    let flush = |cur: &mut Vec<SshConfigHost>, dst: &mut Vec<SshConfigHost>| {
        for h in cur.drain(..) {
            if !h.alias.is_empty() && !h.alias.starts_with('-') {
                dst.push(h);
            }
        }
    };

    for raw_line in raw.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (key, val) = if let Some((k, v)) = line.split_once('=') {
            (k.trim(), v.trim())
        } else {
            let mut parts = line.splitn(2, char::is_whitespace);
            let k = parts.next().unwrap_or("").trim();
            let v = parts.next().unwrap_or("").trim();
            (k, v)
        };
        if key.is_empty() || val.is_empty() {
            continue;
        }
        let key_lower = key.to_ascii_lowercase();
        if key_lower == "host" {
            flush(&mut current, &mut out);
            for pat in val.split_whitespace() {
                if pat.contains('*') || pat.contains('?') || pat.starts_with('!') {
                    continue;
                }
                current.push(SshConfigHost {
                    alias: pat.to_string(),
                    hostname: pat.to_string(),
                    user: None,
                    port: None,
                    identity_file: None,
                    proxy_jump: None,
                });
            }
            continue;
        }
        if key_lower == "match" {
            flush(&mut current, &mut out);
            continue;
        }
        let clean_val = val.trim_matches('"');
        for host in &mut current {
            match key_lower.as_str() {
                "hostname" => host.hostname = clean_val.to_string(),
                "user" => host.user = Some(clean_val.to_string()),
                "port" => host.port = clean_val.parse::<u16>().ok(),
                "identityfile" => {
                    if host.identity_file.is_none() {
                        host.identity_file = Some(expand_tilde(clean_val));
                    }
                }
                "proxyjump" => host.proxy_jump = Some(clean_val.to_string()),
                _ => {}
            }
        }
    }
    flush(&mut current, &mut out);
    out
}

fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest).to_string_lossy().into_owned();
    }
    path.to_string()
}

/// Read and parse the local user's `~/.ssh/config` (returns empty vec if absent).
pub fn discover_ssh_config_hosts() -> Vec<SshConfigHost> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let path = home.join(".ssh").join("config");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_ssh_config_str(&raw)
}

/// Default location for Quel's dedicated Ed25519 keypair (`~/.config/quel/keys/quel_ed25519`).
pub fn default_quel_ssh_key_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("quel")
        .join("keys")
        .join("quel_ed25519")
}

/// Ensure Quel's dedicated Ed25519 keypair exists (`0700` dir, `0600` private key) and return
/// `(private_key_path, public_key_contents)` so users never manually run `ssh-keygen`.
pub fn ensure_quel_ssh_key_at(key_path: &Path) -> Result<(PathBuf, String)> {
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create ssh key dir {}", parent.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let pub_path = PathBuf::from(format!("{}.pub", key_path.display()));
    if !key_path.is_file() || !pub_path.is_file() {
        let status = std::process::Command::new("ssh-keygen")
            .args([
                "-t",
                "ed25519",
                "-N",
                "",
                "-C",
                "quel-dev-studio",
                "-f",
                &key_path.to_string_lossy(),
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .status()
            .context("failed to execute `ssh-keygen` (install openssh-client)")?;
        if !status.success() {
            anyhow::bail!("ssh-keygen exited with {status}");
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(key_path, std::fs::Permissions::from_mode(0o600));
    }
    let pub_key = std::fs::read_to_string(&pub_path)
        .with_context(|| format!("read public key {}", pub_path.display()))?
        .trim()
        .to_string();
    Ok((key_path.to_path_buf(), pub_key))
}

pub fn ensure_quel_ssh_key() -> Result<(PathBuf, String)> {
    ensure_quel_ssh_key_at(&default_quel_ssh_key_path())
}

/// Generate a 1-line reverse-enrollment command (`Path C`) that works on ANY VPS console
/// (including Oracle Always Free, Netcup, RackNerd, Contabo, behind NAT) with zero manual SSH keys.
pub fn generate_quel_pair_command(hostname: &str, tailscale_authkey: Option<&str>) -> String {
    let clean_host = if hostname.trim().is_empty() {
        "quel-box"
    } else {
        hostname.trim()
    };
    let q_host = posix_single_quote(clean_host);
    let auth_flag = match tailscale_authkey.map(str::trim).filter(|k| !k.is_empty()) {
        Some(key) => format!(" --authkey={}", posix_single_quote(key)),
        None => String::new(),
    };
    format!(
        "sh -c 'curl -fsSL https://tailscale.com/install.sh | sudo sh && sudo tailscale up --hostname={q_host}{auth_flag} --ssh && sudo ufw default deny incoming && sudo ufw allow in on tailscale0 && sudo ufw --force enable && (sudo apt-get update && sudo apt-get install -y bubblewrap git sqlite3 || true) && curl -fsSL https://raw.githubusercontent.com/Prof-bilal/Warden/main/install.sh | sh || true && sudo loginctl enable-linger $USER'"
    )
}

/// Build validated `ssh -N -L` arguments for 1-click remote Ollama / vLLM local port forwarding
/// (blocks leading `-` option injection in `ssh_target` and `key_path`).
pub fn build_ollama_port_forward_args(
    ssh_target: &str,
    key_path: Option<&str>,
    local_port: u16,
    remote_port: u16,
) -> Result<Vec<String>> {
    let target = ssh_target.trim();
    if target.is_empty()
        || target.starts_with('-')
        || target.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        anyhow::bail!("invalid SSH target `{target}`");
    }
    let mut args = vec![
        "-N".to_string(),
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "ExitOnForwardFailure=yes".to_string(),
        "-L".to_string(),
        format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}"),
    ];
    if let Some(kp) = key_path.map(str::trim).filter(|k| !k.is_empty()) {
        if kp.starts_with('-') {
            anyhow::bail!("invalid SSH identity file `{kp}`");
        }
        args.push("-i".to_string());
        args.push(kp.to_string());
    }
    args.push("--".to_string());
    args.push(target.to_string());
    Ok(args)
}

/// Detect installed cloud/mesh CLIs already available on `$PATH` for Path A zero-click discovery.
pub fn detect_installed_cloud_clis() -> Vec<&'static str> {
    const CLOUD_CLIS: &[&str] = &[
        "tailscale",
        "hcloud",
        "doctl",
        "flyctl",
        "oci",
        "gcloud",
        "aws",
        "az",
        "modal",
        "railway",
    ];
    CLOUD_CLIS
        .iter()
        .copied()
        .filter(|bin| crate::runtime::find_in_path(bin).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssh_config_and_skips_wildcards() {
        let sample = r#"
# Global defaults
Host *
    ServerAliveInterval 60

Host oracle-arm
    HostName 100.84.12.9
    User ubuntu
    Port 22
    IdentityFile ~/.ssh/id_ed25519

Host hetzner-dev hetzner-staging
    HostName 49.12.1.2
    User deploy
    ProxyJump bastion
"#;
        let hosts = parse_ssh_config_str(sample);
        assert_eq!(hosts.len(), 3);
        assert_eq!(hosts[0].alias, "oracle-arm");
        assert_eq!(hosts[0].ssh_target(), "ubuntu@100.84.12.9");
        assert_eq!(hosts[1].alias, "hetzner-dev");
        assert_eq!(hosts[1].proxy_jump.as_deref(), Some("bastion"));
        assert_eq!(hosts[2].alias, "hetzner-staging");
    }

    #[test]
    fn port_forward_blocks_option_injection() {
        assert!(build_ollama_port_forward_args("-oProxyCommand=id", None, 11435, 11434).is_err());
        let ok = build_ollama_port_forward_args(
            "ubuntu@100.64.0.10",
            Some("/tmp/quel_ed25519"),
            11435,
            11434,
        )
        .unwrap();
        assert!(ok.contains(&"127.0.0.1:11435:127.0.0.1:11434".to_string()));
        assert_eq!(ok.last().map(String::as_str), Some("ubuntu@100.64.0.10"));
    }

    #[test]
    fn quel_pair_command_quotes_hostname_and_authkey() {
        let cmd = generate_quel_pair_command("my-box", Some("tskey-auth-123"));
        assert!(cmd.contains("--hostname='my-box'"));
        assert!(cmd.contains("--authkey='tskey-auth-123'"));
        assert!(cmd.contains("ufw allow in on tailscale0"));
        assert!(cmd.contains("bubblewrap"));
    }
}
