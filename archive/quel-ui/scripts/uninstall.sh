#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
bin=$HOME/.local/bin/quel-ui
if [ "$(readlink "$bin" || true)" = "$(pwd -P)/target/release/quel-ui" ]; then unlink "$bin"; fi
for file in "$HOME/.local/share/applications/Quel.desktop" "$HOME/.local/share/icons/hicolor/512x512/apps/quel.png"; do
    if cmp -s "assets/$(basename "$file")" "$file"; then unlink "$file"; fi
done
if command -v update-desktop-database >/dev/null; then update-desktop-database "$HOME/.local/share/applications"; fi
echo "User data retained."
