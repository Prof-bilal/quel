#!/usr/bin/env python3
"""Retest the image benchmark against the current Quel image pipeline.

Uses a fresh isolated workdir and state so the user's real Quel data is untouched.
"""
import json
import os
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
RESULTS = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import audit_lib  # noqa: E402

RUN_ID = "retest-images-2026-12-22"
WORKDIR = os.path.join(RESULTS, "work", RUN_ID)
STATE = os.path.join(WORKDIR, ".audit-state")
OUTDIR = os.path.join(RESULTS, "images", RUN_ID)
LOGDIR = os.path.join(RESULTS, "logs")
PROMPTS = json.load(open(os.path.join(RESULTS, "prompts.json"), encoding="utf-8"))


def file_info(path):
    out = subprocess.check_output(["file", "-b", path], text=True).strip()
    return out


def save_case(result, label, copied):
    for nf in result.get("new_files", []):
        src = nf["path"]
        if os.path.exists(src):
            ext = os.path.splitext(src)[1]
            dst = os.path.join(OUTDIR, f"{label}_{os.path.basename(src)}")
            if not os.path.exists(dst):
                shutil.copy2(src, dst)
                copied.append(dst)
    audit_lib.save_json(os.path.join(LOGDIR, f"retest-{label}.json"), result)
    print(f"\n=== {label} ===")
    print(f"status={result['status']} elapsed={result['elapsed_s']}s "
          f"peakPSS={result['peak_pss_mib']} postPSS={result['post_settle_pss_mib']}")
    print("files:")
    for nf in result.get("new_files", []):
        p = nf["path"]
        extra = file_info(p) if os.path.exists(p) else "missing"
        print(f"  {p} bytes={nf['size']} :: {extra}")
    print("messages:")
    for m in result.get("new_messages", []):
        if not m["is_user"]:
            body = m["body"].replace("\n", " | ")
            print(f"  {body[:1400]}")


def main():
    if os.path.isdir(WORKDIR):
        shutil.rmtree(WORKDIR)
    for d in [
        os.path.join(WORKDIR, ".quel/media/images"),
        os.path.join(WORKDIR, ".quel/media/videos"),
        os.path.join(WORKDIR, ".quel/media/clips"),
        OUTDIR,
        LOGDIR,
    ]:
        os.makedirs(d, exist_ok=True)

    copied = []
    summary = {}
    prompts = PROMPTS["images"]
    diagram_prompt = prompts["concept2_cloudflare_diagram"]["prompt"]
    ui_prompt = prompts["concept2_cloudflare_ui_mockup"]["prompt"]
    hero_prompt = prompts["concept3_pollinations_hero_raw"]["prompt"]
    mascot_prompt = prompts["concept1_localbrandsvg_mascot"]["prompt"]

    # --- Cloudflare Worker AI FLUX ---
    audit_lib.prepare_state(image_provider="cloudflare_flux", state_dir=STATE, workdir=WORKDIR)
    info = audit_lib.start_tui("qretest", STATE, WORKDIR, label=f"retest-cf")
    r = audit_lib.run_command(
        info, f"/imggen {diagram_prompt}", "cf-diagram-cold", timeout=120
    )
    summary["cf-diagram-cold"] = r
    save_case(r, "cf-diagram-cold", copied)

    r = audit_lib.run_command(
        info, f"/imggen {ui_prompt}", "cf-uimockup-warm", timeout=120
    )
    summary["cf-uimockup-warm"] = r
    save_case(r, "cf-uimockup-warm", copied)

    arch_probe = (
        "System architecture diagram of ten bot actors multiplexed inside one pooled "
        "process chamber with a translucent Warden sandbox wall, dark UI palette, minimal labels."
    )
    r = audit_lib.run_command(info, f"/imggen {arch_probe}", "cf-arch-probe", timeout=120)
    summary["cf-arch-probe"] = r
    save_case(r, "cf-arch-probe", copied)

    typo_probe = (
        "Clean terminal dashboard interface mockup for a local AI coding studio: dark charcoal UI "
        "with a left sidebar of ten compact bot indicators, central terminal log panel, green "
        "status pills and a security shield badge in the header. Crisp typography, minimal labels."
    )
    r = audit_lib.run_command(info, f"/imggen {typo_probe}", "cf-typography-probe", timeout=120)
    summary["cf-typography-probe"] = r
    save_case(r, "cf-typography-probe", copied)

    vector_probe = (
        "Benchmark comparison card: 3,300 MiB and 48 processes vs 609 MiB and 10 processes. "
        "Dark mode, crisp text."
    )
    r = audit_lib.run_command(info, f"/imggen {vector_probe}", "cf-vector-route-note", timeout=90)
    summary["cf-vector-route-note"] = r
    save_case(r, "cf-vector-route-note", copied)
    audit_lib.tmux("kill-session", "-t", info["session"], check=False)

    # --- Pollinations FLUX ---
    audit_lib.prepare_state(image_provider="pollinations", state_dir=STATE, workdir=WORKDIR)
    info = audit_lib.start_tui("qretest", STATE, WORKDIR, label="retest-pollinations")
    r = audit_lib.run_command(info, f"/rawimage {hero_prompt}", "pollinations-raw-cold", timeout=130)
    summary["pollinations-raw-cold"] = r
    save_case(r, "pollinations-raw-cold", copied)

    r = audit_lib.run_command(
        info, f"/rawimage {hero_prompt}", "pollinations-raw-immediate-warm", timeout=60
    )
    summary["pollinations-raw-immediate-warm"] = r
    save_case(r, "pollinations-raw-immediate-warm", copied)

    print("\nWaiting 47s for Pollinations free-tier window...", flush=True)
    time.sleep(47)
    r = audit_lib.run_command(
        info, f"/rawimage {hero_prompt}", "pollinations-raw-after-47s", timeout=130
    )
    summary["pollinations-raw-after-47s"] = r
    save_case(r, "pollinations-raw-after-47s", copied)
    audit_lib.tmux("kill-session", "-t", info["session"], check=False)

    # --- Local Brand SVG ---
    audit_lib.prepare_state(image_provider="local_svg", state_dir=STATE, workdir=WORKDIR)
    info = audit_lib.start_tui("qretest", STATE, WORKDIR, label="retest-local")
    r = audit_lib.run_command(info, f"/imggen --local {mascot_prompt}", "local-svg-imggen", timeout=90)
    summary["local-svg-imggen"] = r
    save_case(r, "local-svg-imggen", copied)

    svg_path = os.path.join(RESULTS, "images", "concept1_mascot_1x1.svg")
    svg = " ".join(open(svg_path, encoding="utf-8").read().split())
    r = audit_lib.run_command(info, f"/rawimage {svg}", "local-svg-raw-export", timeout=90)
    summary["local-svg-raw-export"] = r
    save_case(r, "local-svg-raw-export", copied)

    # Open /dev-studio and capture the newest media preview.
    audit_lib.tmux("send-keys", "-t", info["session"], "-l", "/dev-studio")
    time.sleep(0.1)
    audit_lib.tmux("send-keys", "-t", info["session"], "Enter")
    time.sleep(1.5)
    audit_lib.capture_pane(info["session"], os.path.join(LOGDIR, "retest-devstudio-pane.txt"))
    audit_lib.capture_pane(
        info["session"], os.path.join(LOGDIR, "retest-devstudio-pane-ansi.txt"), ansi=True
    )
    audit_lib.tmux("kill-session", "-t", info["session"], check=False)

    audit_lib.save_json(os.path.join(LOGDIR, "retest-summary.json"), summary)
    print(f"\nSaved case JSONs and summary to {LOGDIR}/retest-*.json")
    print(f"Copied {len(copied)} media files to {OUTDIR}")


if __name__ == "__main__":
    main()
