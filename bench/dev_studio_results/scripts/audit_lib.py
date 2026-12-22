#!/usr/bin/env python3
"""Helpers for driving the real Quel TUI in an isolated tmux session and recording metrics."""
import json
import os
import shutil
import signal
import sqlite3
import subprocess
import sys
import time
import uuid

ROOT = "/home/abullah/Documents/agent-lean/quel"
RESULTS = os.path.join(ROOT, "bench/dev_studio_results")
WORKDIR = os.path.join(RESULTS, "work")
STATE = os.path.join(WORKDIR, ".audit-state")
DB = os.path.join(STATE, "quel/quel.db")
LOGS = os.path.join(RESULTS, "logs")
BIN = os.path.join(ROOT, "target/release/quel")
PSS_SCRIPT = os.path.join(RESULTS, "scripts/pss_tree.py")
MEDIA_EXT = {".svg", ".png", ".jpg", ".jpeg", ".webp", ".mp4", ".webm", ".mov"}


def sh(cmd, check=True, capture=True):
    return subprocess.run(cmd, shell=isinstance(cmd, str), check=check,
                          text=True, capture_output=capture)


def tmux(*args, check=True):
    return subprocess.run(["tmux", *args], check=check, text=True,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def reset_workdir():
    if os.path.isdir(WORKDIR):
        shutil.rmtree(WORKDIR)
    os.makedirs(os.path.join(WORKDIR, ".quel/media/images"), exist_ok=True)
    os.makedirs(os.path.join(WORKDIR, ".quel/media/clips"), exist_ok=True)
    os.makedirs(os.path.join(WORKDIR, ".quel/media/videos"), exist_ok=True)
    os.makedirs(os.path.join(WORKDIR, ".quel/inbox"), exist_ok=True)


def db_set_many(settings):
    con = sqlite3.connect(DB, timeout=5)
    for k, v in settings.items():
        con.execute(
            "insert into kv_settings(key,value) values(?,?) "
            "on conflict(key) do update set value=excluded.value",
            (k, str(v)),
        )
    con.commit()
    con.close()


def _launch_tmux(session, state_dir, workdir):
    tmux("kill-session", "-t", session, check=False)
    env_cmd = (
        f"cd {workdir} && "
        f"XDG_DATA_HOME={state_dir} TERM=xterm-256color TERM_PROGRAM=tmux "
        f"{BIN}"
    )
    tmux("new-session", "-d", "-s", session, "-x", "160", "-y", "46", env_cmd)
    time.sleep(3.2)


def prepare_state(image_provider="pollinations", video_provider="hyperframes",
                  state_dir=STATE, workdir=WORKDIR, clean_workdir=False):
    global STATE, DB
    if clean_workdir:
        reset_workdir()
    if state_dir == STATE:
        state_dir = os.path.join(workdir, ".audit-state")
    STATE = state_dir
    DB = os.path.join(STATE, "quel/quel.db")
    tmux("kill-session", "-t", "qinit", check=False)
    if os.path.isdir(STATE):
        shutil.rmtree(STATE)
    os.makedirs(os.path.dirname(DB), exist_ok=True)
    # Devin resolves its XDG data dir from XDG_DATA_HOME inside Warden. Keep that
    # root inside the worktree (mounted by Warden) and expose Devin's real data dir.
    devin_data = os.path.join(STATE, "devin")
    real_devin = os.path.expanduser("~/.local/share/devin")
    if os.path.isdir(real_devin):
        os.symlink(real_devin, devin_data)
    # First launch creates the SQLite schema; then quit.
    _launch_tmux("qinit", STATE, workdir)
    tmux("send-keys", "-t", "qinit", "C-c")
    time.sleep(0.8)
    tmux("kill-session", "-t", "qinit", check=False)
    if not os.path.exists(DB):
        raise RuntimeError("TUI did not create quel.db")
    now = int(time.time())
    con = sqlite3.connect(DB, timeout=5)
    role = json.dumps("CodingBuilder")
    pool = json.dumps("Cold")
    powers = json.dumps({
        "read_repo": True,
        "edit_worktree": True,
        "run_shell": True,
        "shared_mcp": True,
        "web_trend_radar": False,
        "social_mode": "DraftAndApprove",
        "daily_publish_cap": 3,
        "imagegen": True,
        "videogen": True,
        "videocreator": True,
    })
    con.execute(
        "insert into bots (id,name,handle,role,pool_state,runtime,provider,model,effort,"
        "worktree_path,instructions,powers_json,warden_yaml,avatar,created_at,updated_at) "
        "values (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) "
        "on conflict(handle) do update set role=excluded.role, runtime=excluded.runtime, "
        "provider=excluded.provider, model=excluded.model, worktree_path=excluded.worktree_path, "
        "powers_json=excluded.powers_json, updated_at=excluded.updated_at",
        (str(uuid.uuid4()), "builder", "@builder", role, pool, "devin", "devin",
         "swe-2-flash-medium", "high", workdir, "", powers, "", "⚡", now, now),
    )
    con.commit()
    con.close()
    db_set_many({
        "last_provider": "devin",
        "last_model": "swe-2-flash-medium",
        "last_effort": "high",
        "permission_mode": "full-access",
        "studio_image_provider": image_provider,
        "studio_video_provider": video_provider,
        "last_active_bot": "@builder",
    })
    return STATE, DB


def start_tui(session, state_dir, workdir, label="init"):
    _launch_tmux(session, state_dir, workdir)
    pane_pid = int(tmux("list-panes", "-t", session, "-F", "#{pane_pid}").stdout.strip())
    out = tmux("capture-pane", "-t", session, "-p").stdout
    os.makedirs(LOGS, exist_ok=True)
    with open(os.path.join(LOGS, f"{label}-pane-init.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    return {"session": session, "pane_pid": pane_pid, "state_dir": state_dir, "workdir": workdir}


def capture_pane(session, path, ansi=False):
    args = ["capture-pane", "-t", session, "-p"]
    if ansi:
        args = ["capture-pane", "-e", "-t", session, "-p"]
    out = tmux(*args).stdout
    with open(path, "w", encoding="utf-8", errors="replace") as f:
        f.write(out)
    return out


def pane_text(session):
    return tmux("capture-pane", "-t", session, "-p").stdout


def db_messages(db_path):
    try:
        con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=2)
        rows = con.execute(
            "select id, thread_id, sender_handle, is_user, body, created_at "
            "from messages order by created_at, rowid"
        ).fetchall()
        con.close()
        return rows
    except Exception:
        return []


def db_artifacts(db_path):
    try:
        con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=2)
        rows = con.execute(
            "select id, thread_id, path, kind, prompt, style_type, provider, created_at "
            "from thread_artifacts order by created_at, rowid"
        ).fetchall()
        con.close()
        return rows
    except Exception:
        return []


def media_files(workdir):
    out = {}
    base = os.path.join(workdir, ".quel/media")
    for root, _dirs, files in os.walk(base):
        for name in files:
            p = os.path.join(root, name)
            if os.path.splitext(name)[1].lower() not in MEDIA_EXT:
                continue
            try:
                st = os.stat(p)
                out[p] = (st.st_mtime_ns, st.st_size)
            except FileNotFoundError:
                pass
    return out


def tree_pss_once(root_pid):
    out = sh(["python3", PSS_SCRIPT, "--once", str(root_pid)]).stdout.strip()
    parts = out.split(" ", 1)
    total = int(parts[0]) if parts and parts[0].isdigit() else 0
    return total / 1024.0, out


def run_command(info, cmd, label, timeout=120, expect="direct_image", post_settle=2.0,
                imagegen_grace=12.0, timeout_override=None):
    session = info["session"]
    workdir = info["workdir"]
    db_path = os.path.join(info["state_dir"], "quel/quel.db")
    os.makedirs(LOGS, exist_ok=True)

    before_msgs = {r[0] for r in db_messages(db_path)}
    before_files = media_files(workdir)
    before_artifacts = {r[0] for r in db_artifacts(db_path)}
    baseline_pss, baseline_detail = tree_pss_once(info["pane_pid"])

    pss_log = os.path.join(LOGS, f"{label}-pss.tsv")
    sampler = subprocess.Popen(["python3", PSS_SCRIPT, str(info["pane_pid"]), pss_log, "0.08"])
    time.sleep(0.15)
    t0 = time.monotonic()
    tmux("send-keys", "-t", session, "-l", cmd)
    time.sleep(0.1)
    tmux("send-keys", "-t", session, "Enter")

    new_files = []
    new_msgs = []
    status = "timeout"
    stable_since = None
    last_signature = None
    deadline = t0 + timeout
    msg_seen_at = None
    img_seen_at = None
    timed_out = False
    while time.monotonic() < deadline:
        now = time.monotonic()
        cur_files = media_files(workdir)
        added_files = [
            (p, meta) for p, meta in cur_files.items()
            if p not in before_files or cur_files[p] != before_files.get(p)
        ]
        cur_msgs = [r for r in db_messages(db_path) if r[0] not in before_msgs]
        non_user = [r for r in cur_msgs if not r[3]]
        new_files = added_files
        new_msgs = cur_msgs

        if expect == "direct_image":
            if added_files and all(sz > 0 for _p, (_m, sz) in added_files):
                img_seen_at = img_seen_at or now
            if non_user:
                # Error or success message persisted
                status = "done"
                break
            if img_seen_at and now - img_seen_at >= 0.8:
                status = "done"
                break
        elif expect == "imagegen":
            if added_files and all(sz > 0 for _p, (_m, sz) in added_files):
                img_seen_at = img_seen_at or now
                if now - img_seen_at >= 0.8:
                    status = "done"
                    break
            if non_user:
                msg_seen_at = msg_seen_at or now
                body = "\n".join(str(r[4]) for r in non_user)
                if ("Image generation failed" in body or "Generated real raster" in body
                        or "Turn failed" in body):
                    status = "done"
                    break
                if now - msg_seen_at >= imagegen_grace:
                    status = "done"
                    break
        elif expect == "chat":
            if non_user:
                # Wait briefly for any follow-on tool dispatch message.
                sig = (tuple(r[0] for r in non_user), tuple(sorted(added_files)))
                if sig == last_signature:
                    if stable_since is None:
                        stable_since = now
                    elif now - stable_since >= 1.5:
                        status = "done"
                        break
                else:
                    last_signature = sig
                    stable_since = None
        elif expect == "watch":
            # handled by caller; just wait for new file in attachments via timeout
            pass
        time.sleep(0.2)
    else:
        timed_out = True

    elapsed = time.monotonic() - t0
    if timed_out:
        status = "timeout"
    # Post-settle PSS: wait post_settle, sample, then stop sampler.
    time.sleep(post_settle)
    post_pss, post_detail = tree_pss_once(info["pane_pid"])
    sampler.send_signal(signal.SIGTERM)
    try:
        sampler.wait(timeout=2)
    except subprocess.TimeoutExpired:
        sampler.kill()

    peak_kb = 0
    samples = 0
    try:
        with open(pss_log, "r", encoding="utf-8") as f:
            next(f, None)
            for line in f:
                parts = line.rstrip("\n").split("\t")
                if len(parts) >= 2 and parts[1].isdigit():
                    samples += 1
                    peak_kb = max(peak_kb, int(parts[1]))
    except FileNotFoundError:
        pass

    # Refresh message/artifact/file captures after settle
    all_msgs = db_messages(db_path)
    cur_msgs = [r for r in all_msgs if r[0] not in before_msgs]
    cur_artifacts = [r for r in db_artifacts(db_path) if r[0] not in before_artifacts]
    cur_files = media_files(workdir)
    added_files = [
        {"path": p, "mtime_ns": m, "size": sz}
        for p, (m, sz) in cur_files.items()
        if p not in before_files or cur_files[p] != before_files.get(p)
    ]
    pane_plain = capture_pane(session, os.path.join(LOGS, f"{label}-pane.txt"))
    capture_pane(session, os.path.join(LOGS, f"{label}-pane-ansi.txt"), ansi=True)

    result = {
        "label": label,
        "command": cmd,
        "status": status,
        "elapsed_s": round(elapsed, 3),
        "baseline_pss_mib": round(baseline_pss, 2),
        "peak_pss_mib": round(peak_kb / 1024.0, 2),
        "post_settle_pss_mib": round(post_pss, 2),
        "pss_samples": samples,
        "new_messages": [
            {"id": r[0], "thread": r[1], "handle": r[2], "is_user": bool(r[3]),
             "body": r[4], "created_at": r[5]} for r in cur_msgs
        ],
        "new_artifacts": [
            {"id": r[0], "thread": r[1], "path": r[2], "kind": r[3], "prompt": r[4],
             "style_type": r[5], "provider": r[6], "created_at": r[7]} for r in cur_artifacts
        ],
        "new_files": added_files,
        "pane_tail": pane_plain[-4000:],
        "baseline_detail": baseline_detail,
        "post_detail": post_detail,
    }
    return result


def save_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
