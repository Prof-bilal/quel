#!/usr/bin/env python3
"""Controlled PTY driver for TerminalDriver.

Reads a capture plan JSON, launches the target CLI/TUI inside a real PTY,
drives scripted keystrokes with a realistic typing cadence, and records
timestamped terminal snapshots so the Rust side can render crisp 1080p frames.

Usage: python3 pty_driver.py <plan.json> <output.json>
"""
import errno
import fcntl
import json
import os
import pty
import re
import select
import signal
import struct
import sys
import termios
import time

def _pyte_deps_candidates():
    """Locate a bundled `pyte` without requiring PYTHONPATH.

    Checks QUEL_PYTE_DEPS, then walks ancestors of the script and the cwd
    for `tools/pyte-deps` / `pyte-deps` directories (the layout used by
    examples/video/*/tools/pyte-deps).
    """
    candidates = []
    env_dir = os.environ.get("QUEL_PYTE_DEPS")
    if env_dir:
        candidates.append(env_dir)
    seen = set()
    for start in (os.path.dirname(os.path.abspath(__file__)), os.getcwd()):
        here = os.path.abspath(start)
        for _ in range(8):
            for sub in ("tools/pyte-deps", "pyte-deps"):
                cand = os.path.join(here, sub)
                if cand not in seen:
                    seen.add(cand)
                    candidates.append(cand)
            parent = os.path.dirname(here)
            if parent == here:
                break
            here = parent
    return candidates


for _cand in _pyte_deps_candidates():
    if os.path.isdir(os.path.join(_cand, "pyte")) and _cand not in sys.path:
        sys.path.insert(0, _cand)
        break

try:
    import pyte

    _HAS_PYTE = True
except Exception:  # pragma: no cover - pyte optional; falls back to raw stream
    pyte = None
    _HAS_PYTE = False

ANSI_RE = re.compile(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07|\x1b[@-Z\\-_]")


def clean(raw: str) -> str:
    raw = ANSI_RE.sub("", raw)
    raw = raw.replace("\r\n", "\n").replace("\r", "\n")
    raw = raw.replace("\x08", "")
    return raw


def set_winsize(fd: int, rows: int, cols: int) -> None:
    winsize = struct.pack("HHHH", rows, cols, 0, 0)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, winsize)


KEY_MAP = {
    "enter": "\r",
    "return": "\r",
    "tab": "\t",
    "space": " ",
    "esc": "\x1b",
    "escape": "\x1b",
    "backspace": "\x7f",
    "up": "\x1b[A",
    "down": "\x1b[B",
    "right": "\x1b[C",
    "left": "\x1b[D",
    "ctrl+c": "\x03",
    "ctrl+d": "\x04",
}


def key_bytes(value: str) -> str:
    low = value.strip().lower()
    if low in KEY_MAP:
        return KEY_MAP[low]
    if low.startswith("ctrl+") and len(low) == 6:
        return chr(ord(low[-1]) - ord("a") + 1)
    if low.startswith("key:"):
        return key_bytes(low[4:])
    return value


def main() -> int:
    if len(sys.argv) < 3:
        print("usage: pty_driver.py <plan.json> <output.json>", file=sys.stderr)
        return 2
    with open(sys.argv[1], "r", encoding="utf-8") as fh:
        plan = json.load(fh)
    out_path = sys.argv[2]
    command = plan.get("app_command") or []
    if not command:
        print("capture plan has no app_command", file=sys.stderr)
        return 2
    cols = int(plan.get("terminal_cols") or 120)
    rows = int(plan.get("terminal_rows") or 34)
    steps = plan.get("steps") or []
    min_duration = float(plan.get("min_duration_s") or 3.5)

    pid, fd = pty.fork()
    if pid == 0:
        env = os.environ.copy()
        env["TERM"] = "xterm-256color"
        env["COLUMNS"] = str(cols)
        env["LINES"] = str(rows)
        try:
            os.execvpe(command[0], command, env)
        except Exception as exc:  # pragma: no cover
            print(f"exec failed: {exc}", file=sys.stderr)
            os._exit(127)
    set_winsize(fd, rows, cols)
    flags = fcntl.fcntl(fd, fcntl.F_GETFL)
    fcntl.fcntl(fd, fcntl.F_SETFL, flags | os.O_NONBLOCK)

    started = time.monotonic()
    buf = ""
    snapshots = []
    screen = None
    stream = None
    if _HAS_PYTE:
        try:
            screen = pyte.Screen(cols, rows)
            stream = pyte.Stream(screen)
        except Exception:
            screen = None
            stream = None

    def snapshot_text() -> str:
        if screen is not None:
            return "\n".join(screen.display)
        return clean(buf)

    def record(force: bool = False) -> None:
        now = time.monotonic() - started
        text = snapshot_text()
        if snapshots and not force and snapshots[-1]["text"] == text:
            return
        if snapshots and abs(snapshots[-1]["t"] - now) < 0.01 and not force:
            return
        snapshots.append({"t": round(now, 4), "text": text})

    def pump(duration: float) -> None:
        nonlocal buf
        end = time.monotonic() + duration
        while time.monotonic() < end:
            wait = max(0.0, min(0.05, end - time.monotonic()))
            try:
                r, _, _ = select.select([fd], [], [], wait)
            except OSError:
                break
            if fd in r:
                try:
                    chunk = os.read(fd, 65536)
                except OSError as exc:
                    if exc.errno in (errno.EAGAIN, errno.EWOULDBLOCK):
                        continue
                    break
                if not chunk:
                    break
                text_chunk = chunk.decode("utf-8", errors="replace")
                buf += text_chunk
                if stream is not None:
                    try:
                        stream.feed(text_chunk)
                    except Exception:
                        pass
                # Answer terminal queries the emulator cannot: cursor
                # position report (ESC[6n) so full-screen TUIs boot. Reply
                # even without pyte (1;1 fallback) — crossterm/ratatui abort
                # with "cursor position could not be read" otherwise.
                if "\x1b[6n" in text_chunk:
                    row, col = 1, 1
                    if screen is not None:
                        row, col = screen.cursor.y + 1, screen.cursor.x + 1
                    try:
                        os.write(fd, f"\x1b[{row};{col}R".encode())
                    except OSError:
                        pass
                record()

    def send(text: str) -> None:
        try:
            os.write(fd, text.encode("utf-8"))
        except OSError:
            return

    # Let the app paint its first screen.
    pump(0.45)
    record(force=True)

    exit_seen = False
    for step in steps:
        action = str(step.get("action") or "").lower()
        value = str(step.get("value") or "")
        ms = step.get("ms")
        if action in ("type", "fill"):
            delay = (float(ms) / 1000.0 / max(1, len(value))) if ms else 0.045
            delay = max(0.012, min(0.12, delay))
            for ch in value:
                send(ch)
                pump(delay)
                record(force=True)
            pump(0.12)
        elif action in ("key", "enter", "press", "keypress"):
            if action in ("enter", "press", "keypress") and not value:
                value = action
            send(key_bytes(value))
            pump(0.3)
            record(force=True)
        elif action == "wait":
            pump(max(0.05, (float(ms) / 1000.0) if ms else 0.5))
            record(force=True)
        elif action == "goto":
            continue
        else:
            pump(0.1)

    # Settle and hold the final state long enough for a readable clip.
    pump(0.8)
    record(force=True)
    now = time.monotonic() - started
    if now < min_duration:
        pump(min_duration - now)
        record(force=True)

    # Terminate the child and reap it.
    exit_code = 0
    deadline = time.monotonic() + 1.0
    while time.monotonic() < deadline:
        try:
            done, status = os.waitpid(pid, os.WNOHANG)
        except ChildProcessError:
            exit_seen = True
            break
        if done == pid:
            exit_seen = True
            if os.WIFEXITED(status):
                exit_code = os.WEXITSTATUS(status)
            break
        pump(0.05)
    if not exit_seen:
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
        time.sleep(0.1)
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass
        try:
            os.waitpid(pid, 0)
        except OSError:
            pass
    try:
        os.close(fd)
    except OSError:
        pass

    duration = max(time.monotonic() - started, min_duration)
    if not snapshots:
        snapshots.append({"t": 0.0, "text": snapshot_text()})
    snapshots.append({"t": round(duration, 4), "text": snapshot_text()})
    payload = {
        "duration_s": round(duration, 4),
        "exit_code": exit_code,
        "snapshots": snapshots,
    }
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(payload, fh)
    return 0


if __name__ == "__main__":
    sys.exit(main())
