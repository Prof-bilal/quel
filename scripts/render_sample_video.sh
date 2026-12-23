#!/usr/bin/env bash
# Build the 15–20s product_launch sample and render it through:
#   audio-first local WAV clips -> ffprobe lock -> captions -> strict 3-zone SVG
#   -> check_frames QA linter -> resvg PNG raster -> FFmpeg mux.
# Requires: ffmpeg, ffprobe, cargo (no Node or Chromium).
# Uses local WAV input per scene (no TTS API key needed).
set -euo pipefail
cd "$(dirname "$0")/.."

DEMO_DIR="${QUEL_DEMO_DIR:-.quel/media/video_demo}"
SHOTS="$DEMO_DIR/shots"
OUT="$DEMO_DIR/out"
rm -rf "$DEMO_DIR"
mkdir -p "$SHOTS" "$OUT"
cp examples/video/product_launch_demo/storyboard.json "$DEMO_DIR/storyboard.json"

# Audio-first local WAV voice inputs (exact measured durations via ffprobe later).
ffmpeg -y -hide_banner -loglevel error -f lavfi -i "sine=frequency=220:duration=1.90" -ar 48000 -ac 2 "$SHOTS/s01-hook.wav"
ffmpeg -y -hide_banner -loglevel error -f lavfi -i "sine=frequency=260:duration=4.60" -ar 48000 -ac 2 "$SHOTS/s02-proof.wav"
ffmpeg -y -hide_banner -loglevel error -f lavfi -i "sine=frequency=300:duration=6.30" -ar 48000 -ac 2 "$SHOTS/s03-flow.wav"
ffmpeg -y -hide_banner -loglevel error -f lavfi -i "sine=frequency=340:duration=3.00" -ar 48000 -ac 2 "$SHOTS/s04-end.wav"

# Manually dropped media in shots/ (mix with local SVG render in the same storyboard):
#   s02-proof.png = dropped still image
#   s03-flow.mp4  = dropped video clip
ffmpeg -y -hide_banner -loglevel error -f lavfi -i "color=c=0x111827:s=1280x720" \
  -vf "drawbox=x=80:y=80:w=1120:h=560:color=0x1F2937:t=fill,drawbox=x=120:y=160:w=120:h=16:color=0xF59E0B:t=fill,drawbox=x=120:y=220:w=760:h=32:color=0xE2E8F0:t=fill,drawbox=x=120:y=290:w=560:h=24:color=0x94A3B8:t=fill,drawbox=x=120:y=360:w=320:h=140:color=0x0B1220:t=fill,drawbox=x=480:y=360:w=320:h=140:color=0x0B1220:t=fill,drawbox=x=840:y=360:w=320:h=140:color=0x0B1220:t=fill" \
  -frames:v 1 "$SHOTS/s02-proof.png"
ffmpeg -y -hide_banner -loglevel error -f lavfi -i "testsrc2=s=1280x720:r=30:d=2" \
  -c:v libx264 -preset veryfast -pix_fmt yuv420p "$SHOTS/s03-flow.mp4"

echo "==> SVG frames + check_frames QA + resvg raster + FFmpeg render"
cargo run -q -p quel-tui -- video render "$DEMO_DIR/storyboard.json" --out "$OUT" --project . --embed-subs
