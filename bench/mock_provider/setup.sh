#!/usr/bin/env bash
# Install the deterministic local mock provider where Warden mounts it into the opencode sandbox
# (~/.cache/opencode/quel-bench-mock), then start the host-side copy used by the base arm.
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
DEST="$HOME/.cache/opencode/quel-bench-mock"
mkdir -p "$DEST"
cp "$DIR/mock_llm.py" "$DIR/opencode-mock.json" "$DIR/opencode-mock-wrapper.sh" "$DEST/"
chmod +x "$DEST/opencode-mock-wrapper.sh"
echo "installed mock provider to $DEST"
echo "start host mock (base arm):"
echo "  MOCK_LOG=\"$DEST/mock_requests_host.log\" python3 \"$DEST/mock_llm.py\" 47971 &"
