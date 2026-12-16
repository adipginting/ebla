#!/usr/bin/env bash
# Install ebla for the current user, including the desktop entry and icons
# that Wayland launchers/taskbars use. This is a user-level installer, not a
# distribution package.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [[ -n "${EBLA_BIN:-}" ]]; then
    source_bin="$EBLA_BIN"
elif [[ -x "$root/.probe/target/release/ebla" ]]; then
    source_bin="$root/.probe/target/release/ebla"
elif [[ -x "$root/target/release/ebla" ]]; then
    source_bin="$root/target/release/ebla"
else
    printf 'No release binary found. Build one first:\n  %s/scripts/cargo.sh build --release\n' "$root" >&2
    exit 1
fi

if [[ ! -x "$source_bin" ]]; then
    printf 'Binary is not executable: %s\n' "$source_bin" >&2
    exit 1
fi

data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
bin_dir="${HOME}/.local/bin"
applications="$data_home/applications"
hicolor="$data_home/icons/hicolor"

install -Dm755 "$source_bin" "$bin_dir/ebla"

quote_desktop_exec() {
    local value="$1"
    value="${value//%/%%}"
    if [[ "$value" =~ [[:space:]\"\\] ]]; then
        value="${value//\\/\\\\}"
        value="${value//\"/\\\"}"
        printf '"%s"' "$value"
    else
        printf '%s' "$value"
    fi
}

exec_value="$(quote_desktop_exec "$bin_dir/ebla")"
tmp_desktop="$(mktemp)"
trap 'rm -f "$tmp_desktop"' EXIT
while IFS= read -r line || [[ -n "$line" ]]; do
    if [[ "$line" == Exec=* ]]; then
        printf 'Exec=%s %%F\n' "$exec_value"
    else
        printf '%s\n' "$line"
    fi
done < "$root/assets/ebla.desktop" > "$tmp_desktop"
install -Dm644 "$tmp_desktop" "$applications/ebla.desktop"

install -Dm644 "$root/assets/ebla.svg" "$hicolor/scalable/apps/ebla.svg"
for size in 32 48 64 128 256 512; do
    install -Dm644 "$root/assets/ebla-$size.png" "$hicolor/${size}x${size}/apps/ebla.png"
done

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t "$hicolor" >/dev/null 2>&1 || true
fi

printf 'Installed binary: %s\n' "$bin_dir/ebla"
printf 'Installed launcher: %s\n' "$applications/ebla.desktop"
printf 'Installed icons: %s\n' "$hicolor"
printf 'If the launcher icon does not refresh immediately, log out and back in.\n'
