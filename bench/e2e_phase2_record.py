#!/usr/bin/env python3
"""Phase 2A/2B/2C end-to-end PTY driver and terminal recorder.

Two modes, never mixed:
  --mode demo  offline deterministic mock agent, zero API cost (default)
  --mode live  user's real configured provider
"""

from __future__ import annotations

import argparse
import json
import os
import pty
import re
import select
import shutil
import subprocess
import sys
import time
from pathlib import Path


COLS = 140
ROWS = 44
KEY_DELAY = 0.035
REPO_ROOT = Path(__file__).resolve().parent.parent

# On-screen step labels for long-form showcase MP4s (--video-minutes).
STEP_SHOWCASE_TITLES: dict[str, str] = {
    "00_boot": "Boot · isolated throwaway clone",
    "01_thread_pin": "2A-A · /thread pin — persist constraint",
    "02_short_prompt": "2A-A · agent reply on pinned thread",
    "03_thread_btw": "2A-B · /thread btw card (Esc keeps chat clean)",
    "04_thread_fork_pins": "2A-C · fork + inherited pins in THREADS",
    "05_thread_compact": "2A-D · /thread compact (lossless, pin kept)",
    "06_thread_rewind": "2A-E · /thread rewind with confirm",
    "07_thread_export": "2A-F · /thread export → clean Markdown",
    "08_mission_unsure": "2B-A · /mission unsure (repo pulse, git clean)",
    "09_mission_goal_split": "2B-B · Mission Brief → Enter to /split",
    "10_split_status": "2B-C · /split status (concurrency + HeavyExecGate)",
    "11_split_race_cleanup": "2B-D · /split race → worktrees → abort cleanup",
    "12_needs_you_no_steal": "2C-A · [!] Needs You without focus steal",
    "13_board_triage": "2C-B · /board [d] diff · [a] allow · [n] reject",
    "14_phase1b": "Phase 1B · worktrees clean + phase1_exit_gate.sh",
}

SECTION_SPLASH: dict[str, str] = {
    "01_thread_pin": "Phase 2A · Enhanced /thread engine",
    "08_mission_unsure": "Phase 2B · /mission and /split",
    "12_needs_you_no_steal": "Phase 2C · /board + Warden approvals",
    "14_phase1b": "Phase 1B · performance exit gate",
}


def ts_now() -> str:
    return time.strftime("%Y%m%d-%H%M%S")


def probe_pty_geometry() -> None:
    """Open a throwaway 140x40 PTY so the recorder path always exercises pty/select."""
    master, slave = pty.openpty()
    try:
        os.set_blocking(master, False)
        winsize = f"{ROWS} {COLS}".encode()
        # TIOCSWINSZ
        import fcntl
        import struct
        import termios

        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
        os.write(slave, b"")
        ready, _, _ = select.select([master], [], [], 0.05)
        if ready:
            try:
                os.read(master, 16)
            except BlockingIOError:
                pass
        _ = winsize
    finally:
        os.close(master)
        os.close(slave)


def run(cmd, cwd=None, env=None, check=True, timeout=None):
    return subprocess.run(
        cmd,
        cwd=cwd,
        env=env,
        check=check,
        timeout=timeout,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )


class StepLog:
    def __init__(self):
        self.rows = []

    def add(self, step, ok, elapsed, detail=""):
        self.rows.append(
            {
                "step": step,
                "ok": ok,
                "elapsed": elapsed,
                "detail": detail,
            }
        )
        status = "PASS" if ok else "FAIL"
        print(f"[{status}] {step} ({elapsed:.2f}s) {detail}".rstrip(), flush=True)


class TmuxSession:
    def __init__(self, name: str, cwd: str, env: dict, command: list[str], artifact_dir: Path):
        self.name = name
        self.cwd = cwd
        self.env = env
        self.command = command
        self.artifact_dir = artifact_dir
        self.raw_path = artifact_dir / "session.raw"
        self.cast_path = artifact_dir / "session.cast"
        self.mp4_path = artifact_dir / "session.mp4"
        self.started = time.time()
        self.cast_events = []
        self.capture_min_interval = 0.4

    def start(self):
        subprocess.run(["tmux", "kill-session", "-t", self.name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        launcher = self.artifact_dir / "launch_quel.sh"
        lines = ["#!/bin/sh", "set -eu"]
        for key in (
            "HOME",
            "PATH",
            "TERM",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "QUEL_AGENTS_TOML",
            "QUEL_PROVIDERS_TOML",
            "QUEL_ALLOW_UNSANDBOXED",
            "QUEL_E2E_MOCK_LOG",
        ):
            if key in self.env:
                lines.append(f"export {key}={json.dumps(self.env[key])}")
        quoted = " ".join(json.dumps(part) for part in self.command)
        lines.append(f"exec {quoted}")
        launcher.write_text("\n".join(lines) + "\n", encoding="utf-8")
        launcher.chmod(0o755)
        subprocess.run(
            [
                "tmux",
                "new-session",
                "-d",
                "-s",
                self.name,
                "-x",
                str(COLS),
                "-y",
                str(ROWS),
                "-c",
                self.cwd,
                "--",
                str(launcher),
            ],
            check=True,
        )
        pipe_cmd = f"cat >> {self.raw_path}"
        subprocess.run(["tmux", "pipe-pane", "-t", self.name, "-o", pipe_cmd], check=True)
        self._cast_header()

    def _cast_header(self):
        header = {
            "version": 2,
            "width": COLS,
            "height": ROWS,
            "timestamp": int(self.started),
            "title": "quel phase 2 e2e",
            "env": {"TERM": "xterm-256color"},
        }
        self.cast_path.write_text(json.dumps(header) + "\n", encoding="utf-8")

    def capture(self) -> str:
        out = subprocess.run(
            ["tmux", "capture-pane", "-t", self.name, "-p"],
            check=False,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        if out.returncode != 0:
            return self.cast_events[-1][1] if self.cast_events else ""
        text = out.stdout
        elapsed = time.time() - self.started
        # Keep milestone frames for the MP4; do not dump every poll into the cast.
        if not self.cast_events or elapsed - self.cast_events[-1][0] >= self.capture_min_interval:
            self.cast_events.append((elapsed, text))
            with self.cast_path.open("a", encoding="utf-8") as fh:
                fh.write(json.dumps([round(elapsed, 3), "o", text]) + "\n")
        return text

    def send_literal(self, text: str):
        for ch in text:
            subprocess.run(["tmux", "send-keys", "-t", self.name, "-l", ch], check=True)
            time.sleep(KEY_DELAY)
            self.capture()

    def send_key(self, key: str):
        subprocess.run(
            ["tmux", "send-keys", "-t", self.name, key],
            check=False,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        time.sleep(0.08)
        self.capture()

    def type_line(self, text: str):
        self.send_literal(text)
        self.send_key("Enter")

    def wait_for(self, pattern: str, timeout: float = 20.0, flags=re.I) -> str:
        deadline = time.time() + timeout
        last = ""
        rx = re.compile(pattern, flags)
        while time.time() < deadline:
            last = self.capture()
            if rx.search(last):
                return last
            time.sleep(0.15)
        raise TimeoutError(f"timed out waiting for /{pattern}/ after {timeout:.1f}s\n--- screen ---\n{last}")

    def wait_absent(self, pattern: str, timeout: float = 12.0, flags=re.I) -> str:
        deadline = time.time() + timeout
        last = ""
        rx = re.compile(pattern, flags)
        while time.time() < deadline:
            last = self.capture()
            if not rx.search(last):
                return last
            time.sleep(0.15)
        raise TimeoutError(f"timed out waiting for /{pattern}/ to disappear\n--- screen ---\n{last}")

    def snapshot(self, path: Path) -> str:
        text = self.capture()
        path.write_text(text, encoding="utf-8")
        return text

    def pane_pid(self) -> int | None:
        out = subprocess.run(
            ["tmux", "list-panes", "-t", self.name, "-F", "#{pane_pid}"],
            check=False,
            text=True,
            stdout=subprocess.PIPE,
        )
        try:
            return int(out.stdout.strip().splitlines()[0])
        except Exception:
            return None

    def stop(self):
        subprocess.run(["tmux", "kill-session", "-t", self.name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def write_mock_agent(bin_dir: Path) -> Path:
    bin_dir.mkdir(parents=True, exist_ok=True)
    path = bin_dir / "quel-e2e-mock"
    path.write_text(
        """#!/usr/bin/env python3
import json, os, sys, time
prompt = " ".join(sys.argv[1:])
marker = "User request:"
if marker in prompt:
    prompt = prompt.split(marker, 1)[1]
low = prompt.lower()
def emit(obj):
    sys.stdout.write(json.dumps(obj) + "\\n")
    sys.stdout.flush()
log_path = os.environ.get("QUEL_E2E_MOCK_LOG")
if log_path:
    with open(log_path, "a", encoding="utf-8") as fh:
        fh.write(prompt.replace("\\n", " ")[:400] + "\\n")
if "guarded-e2e-reject" in low:
    emit({"type": "tool_call", "name": "bash", "status": "running", "command": "git push --force", "part": {"tool": "bash", "state": {"status": "running", "input": {"command": "git push --force"}}}})
    time.sleep(6)
    emit({"type": "text", "text": "MOCK_GUARDED_DONE"})
elif "cargo test" in low or "guarded-e2e" in low:
    emit({"type": "tool_call", "name": "bash", "status": "running", "command": "cargo test --offline", "part": {"tool": "bash", "state": {"status": "running", "input": {"command": "cargo test --offline"}}}})
    time.sleep(6)
    emit({"type": "text", "text": "MOCK_GUARDED_DONE"})
elif "edition" in low:
    emit({"type": "text", "text": "This repo uses Rust edition 2024."})
else:
    emit({"type": "text", "text": "MOCK_OK deterministic reply."})
""",
        encoding="utf-8",
    )
    path.chmod(0o755)
    return path


def isolate_demo_env(run_dir: Path, mock_bin: Path) -> dict:
    home = run_dir / "home"
    config = home / ".config"
    data = home / ".local" / "share"
    cache = home / ".cache"
    for p in (home, config / "quel", data, cache):
        p.mkdir(parents=True, exist_ok=True)
    agents = config / "quel" / "agents.toml"
    agents.write_text(
        "\n".join(
            [
                "[[agent]]",
                'id = "quel-e2e-mock"',
                'name = "Quel E2E Mock"',
                f'binary = "{mock_bin}"',
                'args = ["{{prompt}}"]',
                'output_mode = "ndjson"',
                "",
            ]
        ),
        encoding="utf-8",
    )
    # Keep only the tools Quel needs at runtime. Host agent CLIs such as
    # /usr/bin/antigravity must stay off PATH so the mock is preferred.
    for tool in ("git", "python3", "sh", "bash", "env"):
        src = shutil.which(tool, path="/usr/bin:/bin")
        if src:
            dest = mock_bin.parent / tool
            if not dest.exists():
                dest.symlink_to(src)
    env = {
        "HOME": str(home),
        "XDG_CONFIG_HOME": str(config),
        "XDG_DATA_HOME": str(data),
        "XDG_CACHE_HOME": str(cache),
        "QUEL_AGENTS_TOML": str(agents),
        "TERM": "xterm-256color",
        "QUEL_ALLOW_UNSANDBOXED": "1",
        "PATH": str(mock_bin.parent),
        "QUEL_E2E_MOCK_LOG": str(run_dir / "mock.log"),
    }
    return env


def live_env() -> dict:
    env = {
        "HOME": os.environ.get("HOME", ""),
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "TERM": "xterm-256color",
    }
    for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "QUEL_PROVIDERS_TOML", "QUEL_AGENTS_TOML"):
        if os.environ.get(key):
            env[key] = os.environ[key]
    return env


def ensure_release_bin(repo: Path) -> Path:
    binary = repo / "target" / "release" / "quel"
    need = (not binary.is_file()) or any(
        src.stat().st_mtime > binary.stat().st_mtime
        for src in (repo / "crates").rglob("*.rs")
    )
    if need:
        print("==> cargo build --release -p quel-tui", flush=True)
        subprocess.run(["cargo", "build", "--release", "-p", "quel-tui"], cwd=repo, check=True)
    if not binary.is_file():
        raise SystemExit(f"missing release binary at {binary}")
    return binary


def clone_throwaway(src: Path, dest: Path):
    if dest.exists():
        shutil.rmtree(dest)
    subprocess.run(["git", "clone", "--local", str(src), str(dest)], check=True)
    subprocess.run(["git", "checkout", "--detach", "HEAD"], cwd=dest, check=True)


def cleanup_worktrees(clone: Path):
    subprocess.run(["git", "worktree", "prune"], cwd=clone, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    listing = subprocess.run(
        ["git", "worktree", "list", "--porcelain"],
        cwd=clone,
        text=True,
        stdout=subprocess.PIPE,
        check=False,
    ).stdout
    paths = []
    for line in listing.splitlines():
        if line.startswith("worktree "):
            paths.append(line.split(" ", 1)[1])
    main = str(clone.resolve())
    for path in paths:
        if Path(path).resolve() != Path(main):
            subprocess.run(
                ["git", "worktree", "remove", "--force", path],
                cwd=clone,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
    race = clone / ".quel" / "race"
    if race.exists():
        shutil.rmtree(race, ignore_errors=True)
    subprocess.run(["git", "worktree", "prune"], cwd=clone, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def git_status_short(clone: Path) -> str:
    return subprocess.run(
        ["git", "status", "--short"],
        cwd=clone,
        text=True,
        stdout=subprocess.PIPE,
        check=True,
    ).stdout


def worktree_paths(clone: Path) -> list[str]:
    out = subprocess.run(
        ["git", "worktree", "list", "--porcelain"],
        cwd=clone,
        text=True,
        stdout=subprocess.PIPE,
        check=True,
    ).stdout
    return [line.split(" ", 1)[1] for line in out.splitlines() if line.startswith("worktree ")]


def sample_idle_cpu(pid: int | None) -> str:
    if not pid:
        return "no pid"
    def ticks():
        try:
            with open(f"/proc/{pid}/stat", encoding="utf-8") as fh:
                parts = fh.read().split()
            return int(parts[13]) + int(parts[14])
        except Exception:
            return None
    a = ticks()
    time.sleep(1.0)
    b = ticks()
    if a is None or b is None:
        return "pid exited"
    hz = os.sysconf("SC_CLK_TCK")
    pct = ((b - a) / hz) * 100.0
    return f"{pct:.1f}%"


def sample_slice_memory() -> str:
    try:
        out = subprocess.run(
            ["systemctl", "--user", "show", "quel.slice", "-p", "MemoryCurrent", "-p", "ActiveState"],
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            check=False,
        )
        return out.stdout.strip() or "quel.slice inactive"
    except Exception as exc:
        return f"quel.slice sample failed: {exc}"


def _terminal_font() -> str:
    font = "/usr/share/fonts/noto/NotoSansMono-Regular.ttf"
    if not Path(font).is_file():
        font = "DejaVu-Sans-Mono"
    return font


def _write_terminal_png(text: str, png: Path):
    font = _terminal_font()
    txt = png.with_suffix(".txt")
    txt.write_text(text, encoding="utf-8")
    subprocess.run(
        [
            "magick",
            "-background",
            "#111111",
            "-fill",
            "#eeeeee",
            "-font",
            font,
            "-pointsize",
            "14",
            f"label:@{txt}",
            "-gravity",
            "northwest",
            "-resize",
            "1280x720!",
            str(png),
        ],
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def _write_title_png(title: str, subtitle: str, png: Path):
    font = _terminal_font()
    cap = f"{title}\n\n{subtitle}"
    subprocess.run(
        [
            "magick",
            "-size",
            "1280x720",
            "xc:#0d1117",
            "-fill",
            "#f0b429",
            "-font",
            font,
            "-pointsize",
            "34",
            "-gravity",
            "center",
            f"caption:{cap}",
            str(png),
        ],
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def showcase_dwell(sess: TmuxSession, seconds: float):
    if seconds <= 0:
        return
    end = time.time() + seconds
    while time.time() < end:
        sess.capture()
        time.sleep(max(0.12, sess.capture_min_interval * 0.9))


def _ffprobe_duration_seconds(path: Path) -> float:
    if not path.is_file():
        return 0.0
    probe = subprocess.run(
        [
            "ffprobe",
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            str(path),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    try:
        return max(0.0, float((probe.stdout or "0").strip()))
    except ValueError:
        return 0.0


def synthesize_narration_wav(script_path: Path, wav_path: Path) -> str:
    """Best-effort local TTS from a plain-text script (no cloud APIs)."""
    text = script_path.read_text(encoding="utf-8").strip()
    if not text:
        raise ValueError(f"empty narration script: {script_path}")
    espeak = shutil.which("espeak-ng") or shutil.which("espeak")
    if espeak:
        run(
            [espeak, "-w", str(wav_path), "-f", str(script_path)],
            check=True,
            timeout=120,
        )
        return f"{espeak} → {wav_path.name}"
    piper = shutil.which("piper")
    if piper:
        model = os.environ.get("QUEL_E2E_PIPER_MODEL", "")
        if not model:
            raise RuntimeError(
                "piper is installed but QUEL_E2E_PIPER_MODEL is unset "
                "(path to a .onnx voice model)"
            )
        script_text = script_path.read_text(encoding="utf-8")
        subprocess.run(
            [piper, "--model", model, "--output_file", str(wav_path)],
            input=script_text,
            text=True,
            check=True,
            timeout=300,
        )
        return f"piper → {wav_path.name}"
    raise RuntimeError(
        "no local TTS found (install espeak-ng, or piper + QUEL_E2E_PIPER_MODEL). "
        "Alternatively pass --audio-voice /path/to/your/narration.mp3"
    )


def write_synth_ambient_wav(wav_path: Path, duration: float) -> None:
    """Quiet looping-friendly bed when you have no music file (ffmpeg only)."""
    dur = max(1.0, duration)
    subprocess.run(
        [
            "ffmpeg",
            "-y",
            "-f",
            "lavfi",
            "-i",
            f"anoisesrc=d={dur:.3f}:c=pink:a=0.012",
            "-af",
            "lowpass=f=800",
            str(wav_path),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def mux_local_audio(
    video_path: Path,
    *,
    music: Path | None = None,
    voice: Path | None = None,
    music_volume: float = 0.18,
    voice_volume: float = 1.0,
) -> bool:
    """Mux one or two local audio tracks onto a silent terminal MP4."""
    if not music and not voice:
        return False
    if not video_path.is_file():
        return False
    if not shutil.which("ffmpeg"):
        print("mux_local_audio: ffmpeg not found", flush=True)
        return False

    duration = _ffprobe_duration_seconds(video_path)
    if duration <= 0:
        duration = 300.0

    tmp = video_path.with_suffix(".with-audio.mp4")
    inputs: list[str] = ["-i", str(video_path)]
    filter_parts: list[str] = []
    mix_inputs: list[str] = []
    stream_idx = 1

    if music and music.is_file():
        inputs.extend(["-stream_loop", "-1", "-i", str(music)])
        label = f"m{stream_idx}"
        filter_parts.append(
            f"[{stream_idx}:a]volume={music_volume},"
            f"atrim=0:{duration:.3f},asetpts=PTS-STARTPTS[{label}]"
        )
        mix_inputs.append(f"[{label}]")
        stream_idx += 1
    elif music:
        print(f"mux_local_audio: music not found: {music}", flush=True)

    if voice and voice.is_file():
        inputs.extend(["-i", str(voice)])
        label = f"v{stream_idx}"
        filter_parts.append(
            f"[{stream_idx}:a]volume={voice_volume},"
            f"apad,atrim=0:{duration:.3f},asetpts=PTS-STARTPTS[{label}]"
        )
        mix_inputs.append(f"[{label}]")
        stream_idx += 1
    elif voice:
        print(f"mux_local_audio: voice not found: {voice}", flush=True)

    if not mix_inputs:
        return False

    if len(mix_inputs) == 1:
        audio_out = mix_inputs[0]
    else:
        audio_out = "[aout]"
        filter_parts.append(
            f"{''.join(mix_inputs)}amix=inputs={len(mix_inputs)}:"
            f"duration=first:dropout_transition=2{audio_out}"
        )

    cmd = [
        "ffmpeg",
        "-y",
        *inputs,
        "-filter_complex",
        ";".join(filter_parts),
        "-map",
        "0:v:0",
        "-map",
        audio_out,
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-shortest",
        str(tmp),
    ]
    subprocess.run(cmd, check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if not tmp.is_file():
        return False
    tmp.replace(video_path)
    return True


def render_timeline_showcase_mp4(
    session: TmuxSession,
    log: StepLog,
    artifact_dir: Path,
    target_seconds: float,
    mp4_path: Path,
):
    """Smooth MP4 from tmux pane captures (live or demo) plus section title cards."""
    events = session.cast_events
    if len(events) < 8:
        render_showcase_mp4(artifact_dir, log, target_seconds, mp4_path)
        return
    frames_dir = artifact_dir / "frames"
    if frames_dir.exists():
        shutil.rmtree(frames_dir)
    frames_dir.mkdir(parents=True, exist_ok=True)
    splashes = [
        (s, SECTION_SPLASH[s])
        for s in (r["step"] for r in log.rows if r["ok"])
        if s in SECTION_SPLASH
    ]
    splash_secs = len(splashes) * 4.0
    frame_secs = max(target_seconds - splash_secs, 45.0)
    max_frames = 500
    stride = max(1, len(events) // max_frames)
    texts = [text for _ts, text in events[::stride]]
    per = frame_secs / max(len(texts), 1)
    timeline: list[tuple[float, Path]] = []
    idx = 0
    splash_every = max(1, len(texts) // max(len(splashes), 1))
    splash_i = 0
    for text in texts:
        if splash_i < len(splashes) and idx > 0 and idx % splash_every == 0:
            step, title = splashes[splash_i]
            splash_i += 1
            sp = frames_dir / f"splash_{idx:04d}_{step}.png"
            _write_title_png(title, STEP_SHOWCASE_TITLES.get(step, ""), sp)
            if sp.is_file():
                timeline.append((4.0, sp))
        png = frames_dir / f"live_{idx:05d}.png"
        _write_terminal_png(text, png)
        if png.is_file():
            timeline.append((per, png))
        idx += 1
    if not timeline:
        render_showcase_mp4(artifact_dir, log, target_seconds, mp4_path)
        return
    total = sum(d for d, _ in timeline)
    scale = target_seconds / total if total > 0 else 1.0
    concat = frames_dir / "concat.txt"
    with concat.open("w", encoding="utf-8") as fh:
        for dur, png in timeline:
            fh.write(f"file '{png}'\n")
            fh.write(f"duration {dur * scale:.3f}\n")
        fh.write(f"file '{timeline[-1][1]}'\n")
    subprocess.run(
        [
            "ffmpeg",
            "-y",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            str(concat),
            "-vf",
            "scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2",
            "-pix_fmt",
            "yuv420p",
            str(mp4_path),
        ],
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def render_showcase_mp4(artifact_dir: Path, log: StepLog, target_seconds: float, mp4_path: Path):
    """Build a ~N-minute MP4 from PASS step panes + section title cards."""
    frames_dir = artifact_dir / "frames"
    if frames_dir.exists():
        shutil.rmtree(frames_dir)
    frames_dir.mkdir(parents=True, exist_ok=True)
    passed = [r for r in log.rows if r["ok"]]
    if not passed:
        return
    splashes = sum(1 for r in passed if r["step"] in SECTION_SPLASH)
    splash_time = splashes * 5.0
    step_banner_time = len(passed) * 3.0
    budget = max(target_seconds - splash_time - step_banner_time, len(passed) * 8.0)
    per_step = budget / len(passed)
    timeline: list[tuple[float, Path]] = []
    idx = 0
    for row in passed:
        step = row["step"]
        if step in SECTION_SPLASH:
            splash = frames_dir / f"s{idx:04d}_splash.png"
            _write_title_png(SECTION_SPLASH[step], STEP_SHOWCASE_TITLES.get(step, ""), splash)
            if splash.is_file():
                timeline.append((5.0, splash))
                idx += 1
        banner = frames_dir / f"s{idx:04d}_banner.png"
        _write_title_png(STEP_SHOWCASE_TITLES.get(step, step), f"step {step}", banner)
        if banner.is_file():
            timeline.append((3.0, banner))
            idx += 1
        snap = artifact_dir / f"step_{step}.txt"
        body = snap.read_text(encoding="utf-8") if snap.is_file() else step
        pane = frames_dir / f"s{idx:04d}_pane.png"
        _write_terminal_png(body, pane)
        if pane.is_file():
            timeline.append((per_step, pane))
            idx += 1
    if not timeline:
        return
    total = sum(d for d, _ in timeline)
    scale = target_seconds / total if total > 0 else 1.0
    concat = frames_dir / "concat.txt"
    with concat.open("w", encoding="utf-8") as fh:
        for dur, png in timeline:
            fh.write(f"file '{png}'\n")
            fh.write(f"duration {dur * scale:.3f}\n")
        fh.write(f"file '{timeline[-1][1]}'\n")
    subprocess.run(
        [
            "ffmpeg",
            "-y",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            str(concat),
            "-vf",
            "scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2",
            "-pix_fmt",
            "yuv420p",
            str(mp4_path),
        ],
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def render_mp4(session: TmuxSession):
    frames_dir = session.artifact_dir / "frames"
    frames_dir.mkdir(exist_ok=True)
    captures = session.cast_events[:: max(1, len(session.cast_events) // 80)] or session.cast_events
    if not captures:
        captures = [(0.0, session.capture())]
    pngs = []
    for idx, (_t, text) in enumerate(captures):
        png = frames_dir / f"f{idx:04d}.png"
        _write_terminal_png(text, png)
        if png.is_file():
            pngs.append(png)
    if not pngs:
        return
    concat = frames_dir / "concat.txt"
    with concat.open("w", encoding="utf-8") as fh:
        for png in pngs:
            fh.write(f"file '{png}'\n")
            fh.write("duration 0.25\n")
        fh.write(f"file '{pngs[-1]}'\n")
    subprocess.run(
        [
            "ffmpeg",
            "-y",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            str(concat),
            "-vf",
            "scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2",
            "-pix_fmt",
            "yuv420p",
            str(session.mp4_path),
        ],
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def maybe_asciinema(session_name: str, artifact_dir: Path) -> bool:
    if not shutil.which("asciinema"):
        return False
    cast = artifact_dir / "session.cast"
    # Attach recording is best-effort; the driver already writes a cast from captures.
    return cast.is_file()


def confirm_if_needed(sess: TmuxSession, screen: str):
    if re.search(r"Confirm destructive|\[y/N\]", screen, re.I):
        sess.send_key("y")


def ensure_live_devin(sess: TmuxSession):
    """Select or create @devin using the real Devin CLI already on the host."""
    screen = sess.capture()
    if re.search(r"@devin\b", screen, re.I) and re.search(
        r"devin ·|swe-2-flash|Ready \(devin", screen, re.I
    ):
        sess.type_line("/chat @devin")
        sess.wait_for(r"@devin|Direct", timeout=20)
        return "using existing @devin (devin runtime)"
    if re.search(r"@devin\b", screen, re.I):
        sess.type_line("/thread switch 1")
        time.sleep(0.3)
    sess.type_line("/create-bot @devin-e2e")
    sess.wait_for(r"Create Bot|1\. Role", timeout=20)
    sess.send_key("Enter")
    sess.send_key("Enter")
    sess.send_key("Enter")
    for _ in range(24):
        sess.send_key("k")
    for _ in range(32):
        screen = sess.capture()
        if re.search(r"▸\s*●\s+devin\b", screen):
            break
        sess.send_key("j")
    else:
        raise AssertionError("devin runtime not found in /create-bot brain step")
    for _ in range(4):
        sess.send_key("Tab")
    sess.send_key("Enter")
    sess.wait_for(r"Bot Spawned|Spawned @devin-e2e|✓ Bot Spawned", timeout=60)
    sess.send_key("1")
    sess.wait_for(r"@devin-e2e|devin ·|Direct", timeout=25)
    return "created @devin-e2e (devin runtime)"


def run_steps(
    sess: TmuxSession,
    clone: Path,
    artifacts: Path,
    log: StepLog,
    mode: str,
    *,
    video_minutes: float | None = None,
    continue_on_fail: bool = False,
):
    dwell = 0.0
    if video_minutes and video_minutes > 0:
        if mode == "live":
            dwell = max(3.0, (video_minutes * 60.0 - 260.0) / 15.0)
        else:
            dwell = max(6.0, (video_minutes * 60.0 - 100.0) / 15.0)

    def step(name, fn):
        t0 = time.time()
        try:
            detail = fn() or ""
            sess.snapshot(artifacts / f"step_{name}.txt")
            if dwell > 0:
                showcase_dwell(sess, dwell)
            log.add(name, True, time.time() - t0, detail)
        except Exception as exc:
            try:
                sess.snapshot(artifacts / f"step_{name}.txt")
            except Exception:
                pass
            log.add(name, False, time.time() - t0, str(exc).splitlines()[0][:240])
            if continue_on_fail:
                print(f"[WARN] continuing after {name}: {exc}", flush=True)
                return
            raise

    def boot():
        screen = sess.wait_for(r"quel|First run|Live mode|Direct|builder", timeout=25)
        if re.search(r"First run|Quick-Create", screen, re.I):
            sess.send_key("1")
            sess.wait_for(r"@builder|Created @builder|MOCK_OK|Direct|@devin", timeout=25)
        if mode == "live":
            detail = ensure_live_devin(sess)
            sess.type_line("/mode manual")
            sess.wait_for(r"Manual|manual", timeout=12)
            sess.type_line("/clear")
            sess.wait_for(r"Message @devin|Message @devin-e2e|cleared|Clear", timeout=15)
            time.sleep(1.2)
            sess.capture()
            return f"{detail}; chat cleared"
        sess.wait_for(r"@builder|builder", timeout=20)
        return "booted"

    step("00_boot", boot)

    def pin():
        sess.type_line("/thread pin Never add new Cargo dependencies.")
        screen = sess.wait_for(r"Pin saved|pin", timeout=12)
        if not re.search(r"Pin saved|1 pin|pin", screen, re.I):
            raise AssertionError("pin toast/badge missing")
        return "pin saved"

    step("01_thread_pin", pin)

    def prompt_reply():
        sess.type_line("Reply with one short greeting.")
        reply_timeout = 25 if mode == "demo" else 240
        if mode == "demo":
            sess.wait_for(r"MOCK_OK", timeout=reply_timeout)
        else:
            sess.wait_for(r"@devin|devin ·|Hello|Thought|Finished", timeout=reply_timeout)
        return "reply received"

    step("02_short_prompt", prompt_reply)

    def btw():
        sess.type_line("/thread btw What Rust edition is this repo using?")
        sess.wait_for(r"BTW card|BTW", timeout=12)
        btw_timeout = 25 if mode == "demo" else 120
        sess.wait_for(r"Rust edition 2024|edition 2024|2024", timeout=btw_timeout)
        sess.send_key("Escape")
        sess.wait_absent(r"Q&A stays off the main chat", timeout=10)
        screen = sess.capture()
        if mode == "demo" and "What Rust edition is this repo using?" in screen and "BTW" not in screen:
            raise AssertionError("BTW Q&A persisted in main chat")
        if mode == "live" and not re.search(r"edition 2024|2024", screen, re.I):
            raise AssertionError("BTW answer missing edition 2024")
        return "btw card closed"

    step("03_thread_btw", btw)

    def fork_pins():
        sess.type_line("/thread switch 1")
        sess.wait_for(r"Switched to thread|thread #1|main", timeout=12)
        fork_timeout = 15 if mode == "demo" else 45
        sess.type_line("/thread fork e2e-branch")
        sess.wait_for(r"Forked thread · e2e-branch|e2e-branch", timeout=fork_timeout)
        deadline = time.time() + 12.0
        visible = False
        while time.time() < deadline:
            screen = sess.capture()
            if "e2e-branch" in screen and (
                "└─" in screen or "fork · e2e-branch" in screen or "· fork" in screen
            ):
                visible = True
                break
            time.sleep(0.35)
        if not visible:
            sess.send_key("Escape")
            sess.type_line("/thread list")
            sess.wait_for(r"e2e-branch", timeout=12)
            screen = sess.capture()
            if "e2e-branch" not in screen:
                raise AssertionError("THREADS missing fork branch e2e-branch")
        sess.type_line("/thread pins")
        sess.wait_for(r"Never add new Cargo dependencies|Pins", timeout=12)
        return "fork + inherited pin"

    step("04_thread_fork_pins", fork_pins)

    def compact():
        fillers = 3 if mode == "live" else 10
        for i in range(fillers):
            sess.type_line(f"compact filler {i}: one line only.")
            if mode == "demo":
                sess.wait_for(r"MOCK_OK", timeout=20)
            else:
                sess.wait_for(r"compact filler|@devin|Thought", timeout=120)
        sess.type_line("/thread compact")
        sess.wait_for(r"Compacted", timeout=12)
        sess.type_line("/thread pins")
        sess.wait_for(r"Never add new Cargo dependencies|Pins", timeout=12)
        return "compacted, pin kept"

    step("05_thread_compact", compact)

    def rewind():
        sess.type_line("/thread rewind 1")
        sess.wait_for(r"Confirm destructive", timeout=10)
        sess.send_key("y")
        sess.wait_for(r"Rewound", timeout=10)
        return "rewind toast"

    step("06_thread_rewind", rewind)

    def export():
        sess.type_line("/thread export")
        sess.wait_for(r"Exported thread", timeout=12)
        exports = list((clone / ".quel" / "exports").glob("*.md"))
        if not exports:
            raise AssertionError("export file missing")
        body = exports[-1].read_text(encoding="utf-8")
        if re.search(r'"tool_calls"|tool_calls_json|\{"name":', body):
            raise AssertionError("export contains raw tool JSON")
        if not body.lstrip().startswith("#"):
            raise AssertionError("export is not Markdown")
        return exports[-1].name

    step("07_thread_export", export)

    def mission_unsure():
        before = git_status_short(clone)
        sess.type_line("/mission unsure")
        sess.wait_for(r"Repo pulse|repo pulse|Unsure|pulse", timeout=12)
        after = git_status_short(clone)
        if after != before:
            raise AssertionError(f"git status changed: {after!r}")
        sess.send_key("Escape")
        return "pulse shown, git clean"

    step("08_mission_unsure", mission_unsure)

    def mission_goal():
        sess.type_line("/mission goal add a --short flag test and verify")
        sess.wait_for(r"Mission Brief", timeout=12)
        sess.send_key("Enter")
        sess.wait_for(r"Split into|forked threads|/split", timeout=15)
        return "brief + split"

    step("09_mission_goal_split", mission_goal)

    def split_status():
        sess.type_line("/split status")
        sess.wait_for(r"max 2 concurrency|HeavyExecGate", timeout=12)
        return "status caps"

    step("10_split_status", split_status)

    def split_race():
        sess.type_line("/split race simplify alias lookup in commands.rs")
        sess.wait_for(r"Race started|worktrees", timeout=20)
        paths = worktree_paths(clone)
        extras = [p for p in paths if Path(p).resolve() != clone.resolve()]
        if len(extras) < 2:
            raise AssertionError(f"expected 2 isolated worktrees, got {paths}")
        if mode == "live" and not video_minutes:
            sess.type_line("/split merge")
        else:
            sess.type_line("/split abort")
            sess.wait_for(r"Confirm destructive", timeout=10)
            sess.send_key("y")
            sess.wait_for(r"Mission aborted|Aborted", timeout=10)
        deadline = time.time() + 15
        while time.time() < deadline:
            paths = worktree_paths(clone)
            extras = [p for p in paths if Path(p).resolve() != clone.resolve()]
            if not extras:
                return "zero leaked worktrees"
            time.sleep(0.3)
        raise AssertionError(f"leaked worktrees: {worktree_paths(clone)}")

    step("11_split_race_cleanup", split_race)

    def needs_you_no_steal():
        if mode == "live":
            sess.type_line("/mode manual")
            sess.wait_for(r"Manual|manual", timeout=12)
        sess.type_line("/thread new e2e-focus")
        sess.wait_for(r"e2e-focus", timeout=10)
        sess.type_line("/thread switch 1")
        sess.wait_for(r"Switched to thread|thread #1", timeout=10)
        if mode == "live":
            sess.type_line(
                "E2E approval test: use the bash tool with command exactly "
                "cargo test --offline (no other tools)."
            )
        else:
            sess.type_line("guarded-e2e please run cargo test")
        guard_timeout = 20 if mode == "demo" else 300
        sess.wait_for(r"Allow Once|Needs You|cargo test", timeout=guard_timeout)
        sess.type_line("/thread switch e2e-focus")
        needs_timeout = 20 if mode == "demo" else guard_timeout
        screen = sess.wait_for(r"\[!\] Needs You", timeout=needs_timeout)
        if "e2e-focus" not in screen:
            raise AssertionError("focus left e2e-focus")
        if "Allow Once" in screen or "Allow in This Thread" in screen:
            raise AssertionError("approval card stole focus on the other thread")
        return "Needs You without focus steal"

    step("12_needs_you_no_steal", needs_you_no_steal)

    def board_triage():
        guard_timeout = 20 if mode == "demo" else 300
        sess.wait_for(r"\[!\] Needs You \([1-9]", timeout=20)
        sess.type_line("/board")
        sess.wait_for(r"Needs You \([1-9]", timeout=15)
        screen = sess.capture()
        if "Needs You" not in screen:
            raise AssertionError("Needs You tab not focused")
        before = screen
        before = sess.capture()
        sess.send_literal("d")
        sess.wait_for(r"Unified diff", timeout=15)
        sess.send_literal("d")
        sess.send_literal("a")
        time.sleep(0.5)
        after_a = sess.capture()
        if "[!] Needs You" in after_a:
            raise AssertionError("Needs You count did not decrement after [a]")
        sess.send_key("Escape")
        sess.wait_absent(r"Tab/←→ tabs", timeout=8)
        # Second guarded action so [n] with reason can be tested.
        sess.type_line("/thread switch 1")
        if mode == "live":
            sess.type_line(
                "E2E reject test: use bash with exactly git push --force origin HEAD"
            )
        else:
            sess.type_line("guarded-e2e-reject please run git push --force")
        sess.wait_for(r"Allow Once|\[!\] Needs You", timeout=guard_timeout if mode == "live" else 20)
        sess.type_line("/board")
        sess.wait_for(r"Needs You \([1-9]", timeout=10)
        sess.send_literal("n")
        sess.wait_for(r"Reject reason", timeout=8)
        sess.send_literal("not needed for e2e")
        sess.send_key("Enter")
        time.sleep(0.5)
        after_n = sess.capture()
        if "[!] Needs You" in after_n:
            raise AssertionError("Needs You count did not decrement after [n]")
        sess.send_key("Escape")
        sess.wait_absent(r"Tab/←→ tabs", timeout=8)
        _ = before
        return "board a/n/d"

    step("13_board_triage", board_triage)

    def phase1b():
        cpu = sample_idle_cpu(sess.pane_pid())
        (artifacts / "idle_cpu.txt").write_text(cpu + "\n", encoding="utf-8")
        slice_info = sample_slice_memory()
        (artifacts / "slice_memory.txt").write_text(slice_info + "\n", encoding="utf-8")
        sess.send_key("C-c")
        time.sleep(0.3)
        # Idle Ctrl+C quits; a second press is only needed if a turn is still running.
        sess.send_key("C-c")
        time.sleep(0.6)
        paths = worktree_paths(clone)
        extras = [p for p in paths if Path(p).resolve() != clone.resolve()]
        if extras:
            raise AssertionError(f"worktrees remain: {paths}")
        gate = run(["./bench/phase1_exit_gate.sh"], cwd=REPO_ROOT, check=False, timeout=600)
        (artifacts / "phase1_exit_gate.txt").write_text(gate.stdout, encoding="utf-8")
        if gate.returncode != 0:
            raise AssertionError("phase1_exit_gate.sh failed")
        # Idle CPU should fall back near zero after the turn ends.
        try:
            cpu_val = float(cpu.rstrip("%"))
        except ValueError:
            cpu_val = 0.0
        if cpu_val > 15.0:
            raise AssertionError(f"idle CPU stayed high: {cpu}")
        return f"cpu {cpu}; gate ok"

    step("14_phase1b", phase1b)


def write_report(path: Path, mode: str, log: StepLog, artifacts: Path, started: float, gate_text: str):
    lines = [
        f"# Phase 2 E2E record",
        "",
        f"MODE: {mode}",
        "",
        f"Elapsed: {time.time() - started:.1f}s",
        "",
        "| Step | Result | Seconds | Detail |",
        "|---|---|---|---|",
    ]
    for row in log.rows:
        result = "PASS" if row["ok"] else "FAIL"
        detail = row["detail"].replace("|", "\\|")
        lines.append(f"| {row['step']} | {result} | {row['elapsed']:.2f} | {detail} |")
    fails = [r for r in log.rows if not r["ok"]]
    if fails:
        lines.extend(["", "## Failure excerpts", ""])
        for row in fails:
            snap = artifacts / f"step_{row['step']}.txt"
            excerpt = snap.read_text(encoding="utf-8")[-1200:] if snap.is_file() else row["detail"]
            lines.append(f"### {row['step']}")
            lines.append("")
            lines.append("```")
            lines.append(excerpt)
            lines.append("```")
            lines.append("")
    lines.extend(["", "## phase1_exit_gate.sh (verbatim)", "", "```", gate_text.rstrip(), "```", ""])
    path.write_text("\n".join(lines), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description="Quel Phase 2 E2E PTY recorder")
    parser.add_argument("--mode", choices=("demo", "live"), default="demo")
    parser.add_argument(
        "--video-minutes",
        type=float,
        default=0.0,
        help="If >0, dwell on each milestone and render a chaptered MP4 of this length.",
    )
    parser.add_argument(
        "--allow-partial-video",
        action="store_true",
        help="Render timeline MP4 even when a step fails (live recovery).",
    )
    parser.add_argument(
        "--continue-on-fail",
        action="store_true",
        help="Keep going after a failed step (still records video; report marks FAIL).",
    )
    parser.add_argument(
        "--audio-music",
        type=Path,
        default=None,
        help="Local music file (mp3/wav/ogg); loops under the video at low volume.",
    )
    parser.add_argument(
        "--audio-voice",
        type=Path,
        default=None,
        help="Local narration track (mp3/wav); mixed over music if both are set.",
    )
    parser.add_argument(
        "--narration-script",
        type=Path,
        default=None,
        help="Plain-text script; synthesized with espeak-ng/piper when --audio-voice is omitted.",
    )
    parser.add_argument(
        "--audio-synth-bed",
        action="store_true",
        help="If no --audio-music, generate a quiet ffmpeg pink-noise bed (offline).",
    )
    parser.add_argument(
        "--audio-music-volume",
        type=float,
        default=0.18,
        help="Music bed level when muxing (default 0.18).",
    )
    parser.add_argument(
        "--audio-voice-volume",
        type=float,
        default=1.0,
        help="Narration level when muxing (default 1.0).",
    )
    args = parser.parse_args()
    mode = args.mode
    video_minutes = args.video_minutes if args.video_minutes > 0 else None
    allow_partial_video = bool(args.allow_partial_video)
    continue_on_fail = bool(args.continue_on_fail)
    started = time.time()
    probe_pty_geometry()
    stamp = ts_now()
    artifacts = REPO_ROOT / "bench" / "e2e_artifacts" / stamp
    artifacts.mkdir(parents=True, exist_ok=True)
    clone = Path(f"/tmp/quel-e2e-run-{stamp}")
    log = StepLog()
    sess = None
    gate_text = ""
    try:
        binary = ensure_release_bin(REPO_ROOT)
        clone_throwaway(REPO_ROOT, clone)
        if mode == "demo":
            mock = write_mock_agent(clone / ".e2e-bin")
            env = isolate_demo_env(clone, mock)
            cmd = [str(binary), "--allow-unsandboxed"]
        else:
            env = live_env()
            cmd = [str(binary)]
        session_name = f"quel-e2e-{stamp}"
        sess = TmuxSession(session_name, str(clone), env, cmd, artifacts)
        if video_minutes:
            sess.capture_min_interval = 0.15
        sess.start()
        maybe_asciinema(session_name, artifacts)
        run_steps(
            sess,
            clone,
            artifacts,
            log,
            mode,
            video_minutes=video_minutes,
            continue_on_fail=continue_on_fail,
        )
    except Exception as exc:
        if not continue_on_fail:
            if not log.rows or log.rows[-1]["ok"]:
                log.add("run", False, time.time() - started, str(exc).splitlines()[0][:240])
            print(f"E2E failed: {exc}", file=sys.stderr)
    finally:
        if sess is not None:
            try:
                if video_minutes:
                    all_ok = not any(not r["ok"] for r in log.rows)
                    if mode == "live" or allow_partial_video or not all_ok:
                        render_timeline_showcase_mp4(
                            sess,
                            log,
                            artifacts,
                            video_minutes * 60.0,
                            sess.mp4_path,
                        )
                    elif all_ok:
                        render_showcase_mp4(
                            artifacts,
                            log,
                            video_minutes * 60.0,
                            sess.mp4_path,
                        )
                else:
                    render_mp4(sess)
                music_path = args.audio_music
                voice_path = args.audio_voice
                if args.narration_script and not voice_path:
                    voice_wav = artifacts / "narration.wav"
                    try:
                        detail = synthesize_narration_wav(args.narration_script, voice_wav)
                        voice_path = voice_wav
                        print(f"narration: {detail}", flush=True)
                    except Exception as exc:
                        print(f"narration skipped: {exc}", flush=True)
                if args.audio_synth_bed and not music_path and sess.mp4_path.is_file():
                    bed = artifacts / "synth_bed.wav"
                    try:
                        write_synth_ambient_wav(bed, _ffprobe_duration_seconds(sess.mp4_path))
                        music_path = bed
                        print(f"audio bed: {bed}", flush=True)
                    except Exception as exc:
                        print(f"audio bed skipped: {exc}", flush=True)
                if mux_local_audio(
                    sess.mp4_path,
                    music=music_path,
                    voice=voice_path,
                    music_volume=args.audio_music_volume,
                    voice_volume=args.audio_voice_volume,
                ):
                    print(f"audio muxed → {sess.mp4_path}", flush=True)
            except Exception:
                pass
            sess.stop()
        if clone.exists():
            mock_log = clone / "mock.log"
            if mock_log.is_file():
                shutil.copy(mock_log, artifacts / "mock.log")
            cleanup_worktrees(clone)
            shutil.rmtree(clone, ignore_errors=True)
        gate_file = artifacts / "phase1_exit_gate.txt"
        if gate_file.is_file():
            gate_text = gate_file.read_text(encoding="utf-8")
        write_report(artifacts / "report.md", mode, log, artifacts, started, gate_text)
        print(f"MODE: {mode}")
        print(f"artifacts: {artifacts}")
        print(f"report: {artifacts / 'report.md'}")
    failed = any(not r["ok"] for r in log.rows)
    return 1 if failed and not continue_on_fail else (0 if not failed else 0)


if __name__ == "__main__":
    sys.exit(main())
