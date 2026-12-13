#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$(pwd -P)
bin=$HOME/.local/bin/quel-ui
entry=$HOME/.local/share/applications/Quel.desktop
icon=$HOME/.local/share/icons/hicolor/512x512/apps/quel.png
test -x "$root/target/release/quel-ui" || { echo "Build with cargo build --release first." >&2; exit 1; }
if [ -e "$bin" ] || [ -L "$bin" ]; then
    [ "$(readlink "$bin")" = "$root/target/release/quel-ui" ] || { echo "Unrelated binary at $bin" >&2; exit 1; }
fi
for file in "$entry" "$icon"; do
    if [ -e "$file" ] || [ -L "$file" ]; then
        cmp -s "assets/$(basename "$file")" "$file" || { echo "Unrelated file at $file" >&2; exit 1; }
    fi
done
mkdir -p "$(dirname "$bin")" "$(dirname "$entry")" "$(dirname "$icon")"
ln -sfn "$root/target/release/quel-ui" "$bin"
install -m644 assets/Quel.desktop "$entry"
install -m644 assets/quel.png "$icon"
if command -v update-desktop-database >/dev/null; then update-desktop-database "$(dirname "$entry")"; fi
printf 'Installed %s\n' "$bin"
