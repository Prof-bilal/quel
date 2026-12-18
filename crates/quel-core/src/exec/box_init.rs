use serde::{Deserialize, Serialize};

/// Configuration for a 1-Command "Quel Box" (Oracle Cloud Always Free ARM 4 OCPU / 24 GB RAM,
/// Hetzner VPS, or Raspberry Pi / spare Linux PC over private Tailscale mesh).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuelBoxSpec {
    pub hostname: String,
    pub ssh_user: String,
    pub tailscale_authkey_placeholder: String,
}

impl Default for QuelBoxSpec {
    fn default() -> Self {
        Self {
            hostname: "quel-box".into(),
            ssh_user: "ubuntu".into(),
            tailscale_authkey_placeholder: "tskey-auth-REPLACE_WITH_EPHEMERAL_KEY".into(),
        }
    }
}

/// Discovered Linux machine on the user's private Tailscale mesh (`tailscale status --json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TailscalePeer {
    pub hostname: String,
    pub dns_name: String,
    pub ip: String,
    pub os: String,
    pub online: bool,
}

/// Parse `tailscale status --json` output into online/available Linux peers.
pub fn parse_tailscale_status_json(raw: &str) -> Vec<TailscalePeer> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(peers) = val.get("Peer").and_then(|p| p.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (_key, peer) in peers {
        let os = peer
            .get("OS")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        if os != "linux" {
            continue;
        }
        let hostname = peer
            .get("HostName")
            .and_then(|v| v.as_str())
            .unwrap_or("linux-node")
            .to_string();
        let dns_name = peer
            .get("DNSName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_end_matches('.')
            .to_string();
        let ip = peer
            .get("TailscaleIPs")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let online = peer
            .get("Online")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        out.push(TailscalePeer {
            hostname,
            dns_name,
            ip,
            os,
            online,
        });
    }
    out.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then_with(|| a.hostname.cmp(&b.hostname))
    });
    out
}

/// Auto-discover Linux peers on the local machine's Tailscale network.
pub async fn discover_tailscale_linux_peers() -> Vec<TailscalePeer> {
    let Ok(out) = tokio::process::Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        .await
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_tailscale_status_json(&String::from_utf8_lossy(&out.stdout))
}

/// Generate a copy-paste Ubuntu ARM64/x86_64 `cloud-init` script for Oracle Cloud Always Free
/// (or any VPS). Installs Tailscale SSH (zero public ports needed), locks down `ufw` to `tailscale0`,
/// installs Bubblewrap & Warden, and enables `loginctl enable-linger` for 24/7 PC-off scheduled bots.
pub fn generate_oracle_cloud_init(spec: &QuelBoxSpec) -> String {
    format!(
        r#"#cloud-config
# Quel Box 1-Step Bootstrap (Oracle Cloud Always Free ARM / Any Ubuntu VPS)
# Paste into Cloud Provider -> Create Instance -> User Data / Cloud-Init
package_update: true
packages:
  - bubblewrap
  - curl
  - git
  - ca-certificates
  - sqlite3
  - ufw

runcmd:
  # 1. Install Tailscale (private encrypted mesh: zero public SSH keys or firewall ports!)
  - curl -fsSL https://tailscale.com/install.sh | sh
  - tailscale up --hostname="{hostname}" --authkey="{authkey}" --ssh
  # 2. Lock down firewall: allow ONLY Tailscale mesh traffic, drop all public inbound ports
  - ufw default deny incoming
  - ufw default allow outgoing
  - ufw allow in on tailscale0
  - ufw --force enable
  # 3. Enable systemd user lingering so scheduled bots run 24/7 even when laptop is off
  - loginctl enable-linger {user}
  # 4. Prepare Quel data & runtime dirs
  - su - {user} -c "mkdir -p ~/.local/share/quel ~/.config/systemd/user"
  # 5. Install Warden fail-closed sandbox CLI (MIT)
  - curl -fsSL https://raw.githubusercontent.com/Prof-bilal/Warden/main/install.sh | sh || true
  - echo "Quel Box ready! Connect locally via: ssh {user}@{hostname}"
"#,
        hostname = spec.hostname,
        authkey = spec.tailscale_authkey_placeholder,
        user = spec.ssh_user,
    )
}

/// Generate a 1-command SSH bootstrap string for an already-created VPS (`quel box init`).
/// Every user-supplied argument is POSIX single-quoted to prevent command injection.
pub fn generate_ssh_bootstrap_cmd(user_ip: &str, key_path: Option<&str>, hostname: &str) -> String {
    let key_flag = key_path
        .map(|k| format!("-i {} ", crate::exec::posix_single_quote(k)))
        .unwrap_or_default();
    let q_user_ip = crate::exec::posix_single_quote(user_ip);
    let q_hostname = crate::exec::posix_single_quote(hostname);
    let inner = format!(
        "curl -fsSL https://tailscale.com/install.sh | sudo sh && sudo tailscale up --hostname={q_hostname} --ssh && sudo apt-get update && sudo apt-get install -y bubblewrap git sqlite3 && sudo loginctl enable-linger $USER"
    );
    let q_inner = crate::exec::posix_single_quote(&inner);
    format!("ssh {key_flag}{q_user_ip} {q_inner}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_init_contains_tailscale_ufw_bwrap_and_linger() {
        let yaml = generate_oracle_cloud_init(&QuelBoxSpec::default());
        assert!(yaml.contains("#cloud-config"));
        assert!(yaml.contains("tailscale up --hostname=\"quel-box\""));
        assert!(yaml.contains("ufw allow in on tailscale0"));
        assert!(yaml.contains("bubblewrap"));
        assert!(yaml.contains("loginctl enable-linger ubuntu"));
    }

    #[test]
    fn parses_tailscale_linux_peers() {
        let sample = r#"{
            "Peer": {
                "a": {"HostName": "quel-box", "DNSName": "quel-box.tail.ts.net.", "TailscaleIPs": ["100.64.0.10"], "OS": "linux", "Online": true},
                "b": {"HostName": "my-iphone", "DNSName": "iphone.tail.ts.net.", "TailscaleIPs": ["100.64.0.11"], "OS": "iOS", "Online": true}
            }
        }"#;
        let peers = parse_tailscale_status_json(sample);
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].hostname, "quel-box");
        assert!(peers[0].online);
    }

    #[test]
    fn ssh_bootstrap_cmd_posix_quotes_all_user_arguments() {
        let cmd = generate_ssh_bootstrap_cmd(
            "root@1.2.3.4;id",
            Some("/tmp/my 'key'.pem"),
            "box$(whoami)",
        );
        assert!(cmd.contains("-i '/tmp/my '\\''key'\\''.pem'"));
        assert!(cmd.contains("'root@1.2.3.4;id'"));
        assert!(cmd.contains("--hostname='\\''box$(whoami)'\\''"));
    }
}
