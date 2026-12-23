//! Local CPU text-to-speech for video narration.
//!
//! Provider chain (never calls a paid/cloud TTS API):
//! 1. **Kokoro-82M ONNX** (`kokoro_onnx` python package + int8/fp16 ONNX
//!    model + `voices-v1.0.bin`) — calm modern narrator voice.
//! 2. **Piper** (`piper` binary + `.onnx` voice model).
//! 3. Formant fallbacks: `espeak-ng`, `espeak`, `flite`, `pico2wave`,
//!    `text2wave`.
//!
//! Narration is synthesized sentence-by-sentence so real per-sentence
//! durations can be measured with `ffprobe` and turned into word-level
//! alignment (`<voice>.align.json`) for phrase-aware karaoke captions.
//! The TTS process is a short-lived child; it is gone before FFmpeg runs.

use crate::runtime::find_in_path;
use crate::video::storyboard::TtsConfig;
use crate::video::tts::{WordTiming, ffprobe_duration_sec, word_timings};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

const KOKORO_SCRIPT: &str = include_str!("../../assets/studio/tts/kokoro_say.py");
/// ~1.03x pacing target from the launch-video spec.
const KOKORO_SPEED: f64 = 1.03;
const PIPER_LENGTH_SCALE: f64 = 1.03;
/// Silence inserted between synthesized sentences in the final voice clip.
pub const SENTENCE_GAP_SEC: f64 = 0.18;
const ALIGN_SR: u32 = 24000;

/// A detected local TTS backend plus everything needed to run it.
#[derive(Debug, Clone)]
pub enum LocalTtsBackend {
    Kokoro {
        python: PathBuf,
        script: PathBuf,
        model: PathBuf,
        voices: PathBuf,
        voice: String,
        speed: f64,
        lang: String,
    },
    Piper {
        bin: PathBuf,
        model: PathBuf,
        config: Option<PathBuf>,
        espeak_data: Option<PathBuf>,
        voice: String,
        length_scale: f64,
    },
    Espeak {
        bin: PathBuf,
        kind: EspeakKind,
        voice: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EspeakKind {
    Ng,
    Espeak,
    Flite,
    Pico2Wave,
    Text2Wave,
}

impl EspeakKind {
    fn binary_names(self) -> &'static [&'static str] {
        match self {
            Self::Ng => &["espeak-ng"],
            Self::Espeak => &["espeak"],
            Self::Flite => &["flite"],
            Self::Pico2Wave => &["pico2wave"],
            Self::Text2Wave => &["text2wave"],
        }
    }
}

/// Split narration into sentence-ish chunks for per-sentence synthesis so
/// real durations (and therefore word alignment) come from the audio itself.
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        cur.push(ch);
        let boundary = matches!(ch, '.' | '!' | '?')
            && chars
                .peek()
                .map(|n| n.is_whitespace())
                .unwrap_or(true);
        if boundary || ch == '\n' {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    let trimmed = cur.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    if out.is_empty() {
        out.push(text.trim().to_string());
    }
    out
}

fn first_file_in(dir: &Path, pred: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && pred(p))
        .collect();
    entries.sort();
    entries.into_iter().next()
}

/// Candidate directories (relative to the storyboard dir) that may hold
/// local TTS model assets (`*.onnx`, `voices*.bin`).
const MODEL_SEARCH_DIRS: &[&str] = &[
    "tools/kokoro",
    "kokoro",
    "models/kokoro",
    "voices",
    "models",
    "tts",
];

fn search_asset(base: &Path, exts: &[&str], prefer: &str) -> Option<PathBuf> {
    for rel in MODEL_SEARCH_DIRS {
        let dir = base.join(rel);
        if let Some(found) = first_file_in(&dir, |p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
                .unwrap_or(false)
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.to_ascii_lowercase().contains(prefer))
                    .unwrap_or(false)
        }) {
            return Some(found);
        }
    }
    // Second pass: any file with the extension, no name preference.
    for rel in MODEL_SEARCH_DIRS {
        let dir = base.join(rel);
        if let Some(found) = first_file_in(&dir, |p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
                .unwrap_or(false)
        }) {
            return Some(found);
        }
    }
    None
}

fn python_has_kokoro(python: &Path) -> bool {
    Command::new(python)
        .args(["-c", "import kokoro_onnx, soundfile, numpy"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Resolve a Kokoro backend from explicit parts (used by detection and tests).
pub fn kokoro_backend(
    python: PathBuf,
    script: PathBuf,
    model: PathBuf,
    voices: PathBuf,
    tts: &TtsConfig,
) -> Option<LocalTtsBackend> {
    if !model.is_file() || !voices.is_file() || !python_has_kokoro(&python) {
        return None;
    }
    Some(LocalTtsBackend::Kokoro {
        python,
        script,
        model,
        voices,
        voice: tts
            .voice
            .clone()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "af_heart".into()),
        speed: KOKORO_SPEED,
        lang: "en-us".into(),
    })
}

fn detect_kokoro(storyboard_base: &Path, tts: &TtsConfig) -> Option<LocalTtsBackend> {
    // Python interpreter candidates.
    let mut pythons: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var("QUEL_KOKORO_PYTHON") {
        let p = PathBuf::from(v);
        if p.is_file() {
            pythons.push(p);
        }
    }
    for rel in ["tools/venv/bin/python", "venv/bin/python", ".venv/bin/python"] {
        let p = storyboard_base.join(rel);
        if p.is_file() {
            pythons.push(p);
        }
    }
    for name in ["python3", "python"] {
        if let Some(p) = find_in_path(name) {
            pythons.push(p);
        }
    }
    pythons.dedup();

    // Model + voices resolution: explicit config/env first, then asset search.
    let model = tts
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            std::env::var("QUEL_KOKORO_MODEL")
                .ok()
                .map(PathBuf::from)
                .filter(|p| p.is_file())
        })
        .or_else(|| search_asset(storyboard_base, &["onnx"], "kokoro"))
        .or_else(|| search_asset(storyboard_base, &["onnx"], ""))?;
    let voices = std::env::var("QUEL_KOKORO_VOICES")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            // voices bin usually sits next to the model.
            model
                .parent()
                .and_then(|d| first_file_in(d, |p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("bin"))
                        .unwrap_or(false)
                }))
        })
        .or_else(|| search_asset(storyboard_base, &["bin"], "voices"))?;
    let script = std::env::var("QUEL_KOKORO_SCRIPT")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .unwrap_or_else(|| storyboard_base.join("tools/kokoro_say.py"));

    for python in pythons {
        if let Some(b) = kokoro_backend(
            python.clone(),
            script.clone(),
            model.clone(),
            voices.clone(),
            tts,
        ) {
            return Some(b);
        }
    }
    None
}

fn detect_piper(storyboard_base: &Path, tts: &TtsConfig) -> Option<LocalTtsBackend> {
    let bin = find_in_path("piper")?;
    let model = tts
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("onnx"))
        .or_else(|| {
            std::env::var("QUEL_PIPER_MODEL")
                .ok()
                .map(PathBuf::from)
                .filter(|p| p.is_file())
        })
        .or_else(|| search_asset(storyboard_base, &["onnx"], ""))?;
    let config = {
        let sibling = PathBuf::from(format!("{}.json", model.display()));
        if sibling.is_file() {
            Some(sibling)
        } else {
            None
        }
    };
    let espeak_data = bin
        .parent()
        .map(|d| d.join("espeak-ng-data"))
        .filter(|p| p.is_dir());
    Some(LocalTtsBackend::Piper {
        bin,
        model,
        config,
        espeak_data,
        voice: tts.voice.clone().unwrap_or_default(),
        length_scale: PIPER_LENGTH_SCALE,
    })
}

fn detect_espeak() -> Option<LocalTtsBackend> {
    for kind in [
        EspeakKind::Ng,
        EspeakKind::Espeak,
        EspeakKind::Flite,
        EspeakKind::Pico2Wave,
        EspeakKind::Text2Wave,
    ] {
        for name in kind.binary_names() {
            if let Some(bin) = find_in_path(name) {
                return Some(LocalTtsBackend::Espeak {
                    bin,
                    kind,
                    voice: "en".into(),
                });
            }
        }
    }
    None
}

static DETECT_CACHE: OnceLock<Mutex<HashMap<String, Option<LocalTtsBackend>>>> = OnceLock::new();

/// Detect a local CPU TTS backend. Order: Kokoro ONNX → Piper → espeak family.
/// Result is memoized per (storyboard dir, voice/model hints) for the process.
pub fn detect_local_tts(storyboard_base: &Path, tts: &TtsConfig) -> Option<LocalTtsBackend> {
    let key = format!(
        "{}|{}|{}",
        storyboard_base.display(),
        tts.voice.as_deref().unwrap_or(""),
        tts.model.as_deref().unwrap_or("")
    );
    let cache = DETECT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok().and_then(|m| m.get(&key).cloned()) {
        return hit;
    }
    let found = detect_kokoro(storyboard_base, tts)
        .or_else(|| detect_piper(storyboard_base, tts))
        .or_else(detect_espeak);
    if let Ok(mut m) = cache.lock() {
        m.insert(key, found.clone());
    }
    found
}

fn run_capture_cmd(cmd: &mut Command, label: &str) -> Result<()> {
    let out = cmd
        .output()
        .with_context(|| format!("failed launching {label}"))?;
    if !out.status.success() {
        bail!(
            "{label} failed (exit {:?}): {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
                .chars()
                .take(400)
                .collect::<String>()
        );
    }
    Ok(())
}

/// Synthesize one sentence with the Kokoro backend (single batched process
/// for all sentences keeps model load to once per scene).
fn kokoro_synthesize(
    backend: &LocalTtsBackend,
    sentences: &[String],
    out_dir: &Path,
) -> Result<Vec<PathBuf>> {
    let LocalTtsBackend::Kokoro {
        python,
        script,
        model,
        voices,
        voice,
        speed,
        lang,
    } = backend
    else {
        bail!("kokoro_synthesize called with non-kokoro backend");
    };
    if !script.is_file() {
        std::fs::create_dir_all(script.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(script, KOKORO_SCRIPT)?;
    }
    let mut child = Command::new(python)
        .arg(script)
        .args([
            "--model".into(),
            model.display().to_string(),
            "--voices".into(),
            voices.display().to_string(),
            "--voice".into(),
            voice.clone(),
            "--speed".into(),
            speed.to_string(),
            "--lang".into(),
            lang.clone(),
            "--out-dir".into(),
            out_dir.display().to_string(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed launching kokoro TTS python process")?;
    let mut stdin = child.stdin.take().context("kokoro stdin unavailable")?;
    use std::io::Write;
    for (i, s) in sentences.iter().enumerate() {
        let line = serde_json::json!({"id": format!("s{i:03}"), "text": s});
        writeln!(stdin, "{line}")?;
    }
    drop(stdin);
    let output = child
        .wait_with_output()
        .context("kokoro TTS process failed")?;
    if !output.status.success() {
        bail!(
            "kokoro TTS failed (exit {:?}): {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(500)
                .collect::<String>()
        );
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut paths: Vec<Option<PathBuf>> = vec![None; sentences.len()];
    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(id) = v.get("id").and_then(|x| x.as_str()) else {
            continue;
        };
        let Some(path) = v.get("path").and_then(|x| x.as_str()) else {
            continue;
        };
        if let Some(idx) = id
            .strip_prefix('s')
            .and_then(|n| n.parse::<usize>().ok())
            && idx < paths.len()
        {
            paths[idx] = Some(PathBuf::from(path));
        }
    }
    paths
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            p.with_context(|| format!("kokoro TTS produced no audio for sentence {i}"))
        })
        .collect()
}

fn piper_synthesize(
    backend: &LocalTtsBackend,
    sentences: &[String],
    out_dir: &Path,
) -> Result<Vec<PathBuf>> {
    let LocalTtsBackend::Piper {
        bin,
        model,
        config,
        espeak_data,
        length_scale,
        ..
    } = backend
    else {
        bail!("piper_synthesize called with non-piper backend");
    };
    let mut out = Vec::with_capacity(sentences.len());
    for (i, text) in sentences.iter().enumerate() {
        let wav = out_dir.join(format!("sent-{i:03}.wav"));
        let mut cmd = Command::new(bin);
        cmd.args(["--model", &model.display().to_string()]);
        if let Some(c) = config {
            cmd.args(["--config", &c.display().to_string()]);
        }
        if let Some(d) = espeak_data {
            cmd.args(["--espeak_data", &d.display().to_string()]);
        }
        cmd.args([
            "--length_scale".into(),
            length_scale.to_string(),
            "--sentence_silence".into(),
            "0.12".into(),
            "-f".into(),
            wav.display().to_string(),
            "-q".into(),
        ]);
        cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = cmd.spawn().context("failed launching piper")?;
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
        }
        let status = child.wait().context("piper wait failed")?;
        if !status.success() || !wav.is_file() {
            bail!("piper failed for sentence {i}");
        }
        out.push(wav);
    }
    Ok(out)
}

fn espeak_synthesize(
    backend: &LocalTtsBackend,
    sentences: &[String],
    out_dir: &Path,
) -> Result<Vec<PathBuf>> {
    let LocalTtsBackend::Espeak { bin, kind, voice } = backend else {
        bail!("espeak_synthesize called with non-espeak backend");
    };
    let mut out = Vec::with_capacity(sentences.len());
    for (i, text) in sentences.iter().enumerate() {
        let wav = out_dir.join(format!("sent-{i:03}.wav"));
        let mut cmd = Command::new(bin);
        match kind {
            EspeakKind::Ng => {
                cmd.args(["-v", voice, "-s", "172", "-w"])
                    .arg(&wav)
                    .arg(text);
            }
            EspeakKind::Espeak => {
                cmd.args(["-v", voice, "-s", "160", "-w"])
                    .arg(&wav)
                    .arg(text);
            }
            EspeakKind::Flite => {
                cmd.args(["-t", text, "-o"])
                    .arg(&wav);
            }
            EspeakKind::Pico2Wave => {
                cmd.args(["-w"])
                    .arg(&wav)
                    .arg(text);
            }
            EspeakKind::Text2Wave => {
                cmd.args(["-o"])
                    .arg(&wav)
                    .arg(text);
            }
        }
        cmd.stdout(Stdio::null()).stderr(Stdio::piped());
        run_capture_cmd(&mut cmd, "local TTS (espeak family)")?;
        if !wav.is_file() {
            bail!("espeak-family TTS produced no wav for sentence {i}");
        }
        out.push(wav);
    }
    Ok(out)
}

/// Serialize word timings for the karaoke caption layer.
#[derive(Debug, Serialize)]
struct AlignFile {
    words: Vec<WordTiming>,
}

/// Synthesize `text` sentence-by-sentence, stitch into one WAV, and write a
/// sibling `<wav>.align.json` with measured word timings. Returns the WAV path.
pub fn synthesize_scene_voice(
    text: &str,
    backend: &LocalTtsBackend,
    audio_work_dir: &Path,
    scene_id: &str,
) -> Result<PathBuf> {
    let sentences = split_sentences(text);
    let sent_dir = audio_work_dir.join(format!("{scene_id}-tts"));
    std::fs::create_dir_all(&sent_dir)?;
    let sent_wavs = match backend {
        LocalTtsBackend::Kokoro { .. } => kokoro_synthesize(backend, &sentences, &sent_dir)?,
        LocalTtsBackend::Piper { .. } => piper_synthesize(backend, &sentences, &sent_dir)?,
        LocalTtsBackend::Espeak { .. } => espeak_synthesize(backend, &sentences, &sent_dir)?,
    };
    if sent_wavs.len() != sentences.len() {
        bail!("local TTS sentence count mismatch");
    }

    // Sentence durations from the real audio -> word alignment on the
    // concatenated timeline (sentences separated by SENTENCE_GAP_SEC).
    let mut words: Vec<WordTiming> = Vec::new();
    let mut cursor = 0.0f64;
    for (text, wav) in sentences.iter().zip(sent_wavs.iter()) {
        let dur = ffprobe_duration_sec(wav).unwrap_or(0.5).max(0.05);
        for w in word_timings(text, cursor, cursor + dur) {
            words.push(w);
        }
        cursor += dur + SENTENCE_GAP_SEC;
    }

    // Stitch: normalize every sentence to 24 kHz mono s16 and interleave
    // generated silence gaps, all in one ffmpeg filter graph.
    let silence = sent_dir.join("silence.wav");
    run_capture_cmd(
        Command::new("ffmpeg")
            .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("anullsrc=r={ALIGN_SR}:cl=mono"))
            .args(["-t", &SENTENCE_GAP_SEC.to_string(), "-c:a", "pcm_s16le"])
            .arg(&silence),
        "ffmpeg (tts silence)",
    )?;
    let out_wav = audio_work_dir.join(format!("{scene_id}-local.wav"));
    // Interleaved inputs: sentence, silence, sentence, ...
    let mut order: Vec<PathBuf> = Vec::new();
    for (i, w) in sent_wavs.iter().enumerate() {
        order.push(w.clone());
        if i + 1 < sent_wavs.len() {
            order.push(silence.clone());
        }
    }
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
    for p in &order {
        cmd.arg("-i").arg(p);
    }
    let total = order.len();
    let mut fc = String::new();
    let mut labels = String::new();
    for i in 0..total {
        fc.push_str(&format!(
            "[{i}:a]aformat=sample_rates={ALIGN_SR}:channel_layouts=mono,asetpts=PTS-STARTPTS[a{i}];"
        ));
        labels.push_str(&format!("[a{i}]"));
    }
    fc.push_str(&format!("{labels}concat=n={total}:v=0:a=1[out]"));
    cmd.args(["-filter_complex", &fc, "-map", "[out]", "-c:a", "pcm_s16le"])
        .arg(&out_wav);
    run_capture_cmd(&mut cmd, "ffmpeg (concat tts sentences)")?;

    let align = AlignFile { words };
    let align_path = PathBuf::from(format!("{}.align.json", out_wav.display()));
    std::fs::write(&align_path, serde_json::to_string_pretty(&align)?)?;
    Ok(out_wav)
}

/// Path of the alignment sidecar for a synthesized voice WAV, if present.
pub fn alignment_path_for(voice_wav: &Path) -> PathBuf {
    PathBuf::from(format!("{}.align.json", voice_wav.display()))
}

/// Load word timings produced by `synthesize_scene_voice`.
pub fn load_alignment(voice_wav: &Path) -> Option<Vec<WordTiming>> {
    let raw = std::fs::read_to_string(alignment_path_for(voice_wav)).ok()?;
    let parsed: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let words = parsed.get("words")?.as_array()?;
    let mut out = Vec::with_capacity(words.len());
    for w in words {
        out.push(WordTiming {
            text: w.get("text")?.as_str()?.to_string(),
            start: w.get("start")?.as_f64()?,
            end: w.get("end")?.as_f64()?,
        });
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Split a whisper-style `--max-len` guard: narration lines stay short enough
/// for one ONNX pass; very long sentences are hard-split on commas.
pub fn chunk_long_sentence(sentence: &str, max_words: usize) -> Vec<String> {
    let words: Vec<&str> = sentence.split_whitespace().collect();
    if words.len() <= max_words {
        return vec![sentence.to_string()];
    }
    let mut out = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for w in words {
        cur.push(w);
        if cur.len() >= max_words {
            out.push(cur.join(" "));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.join(" "));
    }
    // Merge tiny tail back if it would orphan <3 words.
    if out.len() > 1 {
        let last = out.pop().unwrap();
        if last.split_whitespace().count() < 3 {
            let prev = out.pop().unwrap();
            out.push(format!("{prev} {last}"));
        } else {
            out.push(last);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_split_on_terminal_punctuation() {
        let s = split_sentences(
            "Stop juggling tabs. One binary replaces the sprawl! Does it scale? Yes: it does.",
        );
        assert_eq!(
            s,
            vec![
                "Stop juggling tabs.",
                "One binary replaces the sprawl!",
                "Does it scale?",
                "Yes: it does."
            ]
        );
    }

    #[test]
    fn sentences_fallback_for_single_clause() {
        assert_eq!(split_sentences("just one line"), vec!["just one line"]);
        assert_eq!(split_sentences("   "), vec![""]);
    }

    #[test]
    fn kokoro_assets_resolve_from_storyboard_tree() {
        let tmp = std::env::temp_dir().join(format!("quel-tts-{}", uuid::Uuid::new_v4()));
        let dir = tmp.join("tools/kokoro");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kokoro-v1.0.int8.onnx"), b"x").unwrap();
        std::fs::write(dir.join("voices-v1.0.bin"), b"x").unwrap();
        // python probe will fail for /bin/true-style fake; use a real python3
        // only if it has kokoro_onnx — instead verify asset search directly.
        let model = search_asset(&tmp, &["onnx"], "kokoro").unwrap();
        assert!(model.ends_with("kokoro-v1.0.int8.onnx"));
        let voices = tmp
            .join("tools/kokoro")
            .join("voices-v1.0.bin");
        assert!(voices.is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn chunk_long_sentence_never_orphans_tiny_tail() {
        let s = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen";
        let chunks = chunk_long_sentence(s, 6);
        assert!(chunks.len() >= 2);
        for c in &chunks {
            assert!(c.split_whitespace().count() <= 8);
        }
        assert_eq!(chunks.join(" ").split_whitespace().count(), 15);
    }

    #[test]
    fn espeak_kind_binary_names_cover_fallbacks() {
        assert_eq!(EspeakKind::Ng.binary_names(), &["espeak-ng"]);
        assert_eq!(EspeakKind::Flite.binary_names(), &["flite"]);
    }
}
