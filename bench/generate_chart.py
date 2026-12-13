#!/usr/bin/env python3
"""Generate a clean dark-mode PNG benchmark chart from real measured Quel & Agent-Lean JSONs."""

from pathlib import Path
import subprocess

OUT_DIR = Path(__file__).resolve().parent
SVG_PATH = OUT_DIR / "quel_vs_competitors.svg"
PNG_PATH = OUT_DIR / "quel_vs_competitors.png"

ROWS = [
    ("Quel (Rust/Tokio PoC)", 0.47, "0.00 MiB idle · 2.77 MiB w/ bwrap+tmux · 50 agents ~60 MiB", "#22c55e", True),
    ("Codex CLI (Rust)", 12.9, "12.9 MiB · 0.63 GB @ 50", "#38bdf8", True),
    ("Freebuff", 84.9, "84.9 MiB · 12.3% idle CPU", "#60a5fa", True),
    ("Crush (Go)", 110.9, "110.9 MiB · 5.41 GB @ 50", "#818cf8", True),
    ("Claude Code", 122.4, "122.4 MiB · 5.98 GB @ 50 (OOM)", "#a78bfa", False),
    ("Grok CLI", 192.0, "192.0 MiB · 9.37 GB @ 50 (OOM)", "#f472b6", False),
    ("OpenCode", 232.7, "232.7 MiB · 44.2% idle CPU (OOM)", "#fb923c", False),
    ("Qwen Code (Node)", 234.7, "234.7 MiB · 11.46 GB @ 50 (OOM)", "#f87171", False),
    ("Gemini CLI (Node)", 294.6, "294.6 MiB · 14.38 GB @ 50 (OOM)", "#ef4444", False),
    ("OpenBot (Electron)", 1950.0, "1,950 MiB idle · 5,329 MiB peak · 9.4s stall (Auto-Off)", "#dc2626", False),
]

W, H = 1600, 920
MAX_BAR_W = 760
LEFT_X = 330
TOP_Y = 175
ROW_H = 56


def log_scale(val: float) -> float:
    import math
    if val <= 1.0:
        return 14.0
    return 14.0 + (math.log10(val) / math.log10(2000.0)) * (MAX_BAR_W - 14.0)


svg = [
    f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">',
    '<defs><linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">',
    '<stop offset="0%" stop-color="#0b0f17"/><stop offset="100%" stop-color="#111827"/>',
    '</linearGradient></defs>',
    f'<rect width="{W}" height="{H}" fill="url(#bg)"/>',
    '<text x="64" y="72" fill="#f8fafc" font-family="Inter,DejaVu Sans,sans-serif" font-size="34" font-weight="700">Running Local AI Agents on an 8 GB Linux Laptop (Ryzen 5 7430U)</text>',
    '<text x="64" y="108" fill="#94a3b8" font-family="Inter,DejaVu Sans,sans-serif" font-size="19">Measured 1-Agent Idle PSS (MiB, log scale) · 50-Agent 8 GB Survival · Zero-CLI WebApp Router</text>',
    '<line x1="64" y1="132" x2="1536" y2="132" stroke="#1e293b" stroke-width="2"/>',
]

for i, (name, pss, note, color, fits50) in enumerate(ROWS):
    y = TOP_Y + i * ROW_H
    bw = log_scale(pss)
    badge_bg = "#14532d" if fits50 else "#450a0a"
    badge_fg = "#4ade80" if fits50 else "#fca5a5"
    badge_txt = "50x OK" if fits50 else "OOM @ 50"
    svg.append(f'<text x="64" y="{y + 24}" fill="#e2e8f0" font-family="Inter,DejaVu Sans,sans-serif" font-size="18" font-weight="600">{name}</text>')
    svg.append(f'<rect x="{LEFT_X}" y="{y + 6}" width="{MAX_BAR_W}" height="24" rx="6" fill="#1e293b"/>')
    svg.append(f'<rect x="{LEFT_X}" y="{y + 6}" width="{bw:.1f}" height="24" rx="6" fill="{color}"/>')
    svg.append(f'<text x="{LEFT_X + bw + 14:.1f}" y="{y + 24}" fill="#cbd5e1" font-family="JetBrains Mono,monospace" font-size="15">{note}</text>')
    svg.append(f'<rect x="1435" y="{y + 4}" width="100" height="26" rx="13" fill="{badge_bg}"/>')
    svg.append(f'<text x="1485" y="{y + 22}" text-anchor="middle" fill="{badge_fg}" font-family="Inter,DejaVu Sans,sans-serif" font-size="13" font-weight="700">{badge_txt}</text>')

# Bottom summary card: Agent-Lean Track A + Track B
cy = 760
svg.extend([
    f'<rect x="64" y="{cy}" width="1472" height="118" rx="14" fill="#0f172a" stroke="#1e293b" stroke-width="2"/>',
    f'<text x="92" y="{cy + 36}" fill="#38bdf8" font-family="Inter,DejaVu Sans,sans-serif" font-size="20" font-weight="700">Agent-Lean Desktop (Track A + Track B) — Real Host Gains</text>',
    f'<text x="92" y="{cy + 70}" fill="#e2e8f0" font-family="Inter,DejaVu Sans,sans-serif" font-size="17">• Zero-CLI WebApp Router (42.5 ms): 3-app workload 338.7 → 256.4 MiB PSS (-24.3% PSS / -42.3% Anon)</text>',
    f'<text x="92" y="{cy + 98}" fill="#e2e8f0" font-family="Inter,DejaVu Sans,sans-serif" font-size="17">• Ryzen EPP + Slice Shield + IO-PSI Guard: CPU 77°C → 71°C · IO PSI avg300 6.28% → 2.35%</text>',
    '</svg>',
])

SVG_PATH.write_text("\n".join(svg), encoding="utf-8")
subprocess.run(["rsvg-convert", "-w", str(W), "-h", str(H), str(SVG_PATH), "-o", str(PNG_PATH)], check=True)
print(f"Generated {PNG_PATH} ({PNG_PATH.stat().st_size} bytes)")
