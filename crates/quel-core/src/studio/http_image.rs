use crate::studio::NanoBananaResult;
use anyhow::{Context, Result, bail};
use serde_json::json;
use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

fn slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars().take(36) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let s = out.trim_matches('-');
    if s.is_empty() { "image".to_string() } else { s.to_string() }
}

fn image_format_and_dimensions(bytes: &[u8]) -> Result<(&'static str, u32, u32)> {
    if bytes.is_empty() {
        bail!("image provider returned empty bytes");
    }
    if bytes.len() < 16 {
        bail!("image provider returned truncated bytes ({} bytes)", bytes.len());
    }
    let format = image::guess_format(bytes)
        .context("image provider returned data that is not a recognized image")?;
    let ext = match format {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        other => bail!("unsupported image format returned by provider: {other:?}"),
    };
    let (w, h) = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .context("image provider returned an unreadable image header")?
        .into_dimensions()
        .context("invalid image dimensions returned by provider")?;
    if w == 0 || h == 0 {
        bail!("image provider returned {w}x{h} image");
    }
    Ok((ext, w, h))
}

fn write_image(prompt: &str, bytes: Vec<u8>, out_dir: &Path, model: String) -> Result<NanoBananaResult> {
    let (ext, width, height) = image_format_and_dimensions(&bytes)?;
    std::fs::create_dir_all(out_dir)?;
    let suffix = &uuid::Uuid::new_v4().to_string()[..6];
    let path = out_dir.join(format!("{}-{}.{}", slug(prompt), suffix, ext));
    std::fs::write(&path, &bytes)?;
    Ok(NanoBananaResult {
        path,
        model: model.clone(),
        caption: Some(format!(
            "Generated {width}×{height} {} via {model}. File name and extension match the real image bytes.",
            ext.to_ascii_uppercase()
        )),
        bytes_written: bytes.len(),
        review: None,
    })
}

pub async fn generate_pollinations_flux_image(
    prompt: &str,
    width: u32,
    height: u32,
    out_dir: &Path,
) -> Result<NanoBananaResult> {
    let encoded = percent_encoding(prompt.trim());
    let seed = (u32::from_le_bytes(uuid::Uuid::new_v4().as_bytes()[..4].try_into().unwrap_or([1, 2, 3, 4])) % 999_999) + 1;
    let url = format!("https://image.pollinations.ai/prompt/{encoded}?model=flux&width={width}&height={height}&seed={seed}&nologo=true");
    let client = crate::http::shared_http_client();
    let resp = crate::http::send_with_transient_retry(|| client.get(&url).timeout(Duration::from_secs(90)))
        .await.context("failed calling Pollinations FLUX")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        bail!("Pollinations FLUX error ({status}): {}", body.chars().take(160).collect::<String>());
    }
    let bytes = resp.bytes().await?.to_vec();
    write_image(prompt, bytes, out_dir, "pollinations/flux".into())
}

pub async fn generate_cloudflare_flux_image_with_creds(
    prompt: &str,
    account: &str,
    token: &str,
    out_dir: &Path,
) -> Result<NanoBananaResult> {
    let url = format!("https://api.cloudflare.com/client/v4/accounts/{}/ai/run/@cf/black-forest-labs/flux-1-schnell", account.trim());
    let prompt = prompt.chars().take(2048).collect::<String>();
    let client = crate::http::shared_http_client();
    let resp = crate::http::send_with_transient_retry(|| {
        client.post(&url).timeout(Duration::from_secs(90)).bearer_auth(token.trim()).json(&json!({"prompt": prompt, "steps": 4}))
    }).await.context("failed calling Cloudflare Workers AI FLUX")?;
    let status = resp.status();
    let val: serde_json::Value = resp.json().await.context("failed parsing Cloudflare response")?;
    if !status.is_success() {
        bail!("Cloudflare Workers AI error ({status}): {val}");
    }
    let b64 = val.pointer("/result/image").and_then(|v| v.as_str())
        .context("Cloudflare response missing result.image base64")?;
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).context("invalid Cloudflare base64 image")?;
    write_image(&prompt, bytes, out_dir, "cloudflare/flux-1-schnell".into())
}

fn percent_encoding(input: &str) -> String {
    let mut out = String::new();
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}
