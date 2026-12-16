#!/usr/bin/env bash
# Build a local Debian package (.deb) for ebla.
#
# The flow is deliberately plain shell and runs in this order:
#   1. Resolve package metadata.
#   2. Build the release binary, unless a prebuilt binary was supplied.
#   3. Stage the /usr layout and the package metadata templates.
#   4. Validate the staged files.
#   5. Build the .deb with dpkg-deb and copy it to the output directory.
#
# This is a native-architecture convenience package, not a Debian source
# package. It does not sign, upload, or publish anything.
set -euo pipefail
umask 022

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
package_name="ebla"
icon_sizes=(32 48 64 128 256 512)

die() {
    printf 'package-deb: %s\n' "$*" >&2
    exit 1
}

step() {
    printf '==> %s\n' "$*"
}

usage() {
    cat <<EOF
Usage: $(basename "$0") [options]

Build a local Debian package from the ebla checkout.

Options:
  -b, --binary PATH       Use PATH instead of building the release binary.
  -o, --output-dir DIR    Where to write the .deb (default: $root/dist).
  -v, --version VERSION   Debian package version (default: Cargo version + -1).
  -m, --maintainer TEXT   Maintainer in "Name <email>" form (default: git identity).
  -h, --help              Show this help.

Environment defaults:
  EBLA_BIN, DEB_OUTPUT_DIR, DEB_VERSION, DEB_MAINTAINER.

The package installs /usr/bin/ebla, the desktop entry, hicolor icons, and
/usr/share/doc/ebla documentation. It uses the host's native Debian
architecture and does not build a source package or APT repository.
EOF
}

# --- Command-line options --------------------------------------------------
binary="${EBLA_BIN:-}"
output_dir="${DEB_OUTPUT_DIR:-$root/dist}"
version="${DEB_VERSION:-}"
maintainer="${DEB_MAINTAINER:-}"

while [[ $# -gt 0 ]]; do
    case "$1" in
        -h|--help)
            usage
            exit 0
            ;;
        -b|--binary)
            [[ $# -ge 2 ]] || die "$1 requires a path"
            binary="$2"
            shift 2
            ;;
        -o|--output-dir)
            [[ $# -ge 2 ]] || die "$1 requires a directory"
            output_dir="$2"
            shift 2
            ;;
        -v|--version)
            [[ $# -ge 2 ]] || die "$1 requires a version"
            version="$2"
            shift 2
            ;;
        -m|--maintainer)
            [[ $# -ge 2 ]] || die "$1 requires a maintainer"
            maintainer="$2"
            shift 2
            ;;
        *)
            printf 'package-deb: unknown option: %s\n\n' "$1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

# --- Required tools --------------------------------------------------------
for tool in awk dpkg dpkg-deb du grep install mktemp sh; do
    command -v "$tool" >/dev/null 2>&1 || die "required tool not found: $tool"
done

dpkg_help="$(dpkg-deb --help 2>&1 || true)"
if [[ "$dpkg_help" != *"--root-owner-group"* ]]; then
    die "this dpkg-deb cannot set root ownership; dpkg >= 1.19 is required"
fi

# --- 1. Resolve package metadata ------------------------------------------
if [[ -z "$version" ]]; then
    cargo_version="$(awk -F'"' '/^version = "/ { print $2; exit }' "$root/Cargo.toml")"
    [[ -n "$cargo_version" ]] || die "could not read the package version from Cargo.toml"
    version="${cargo_version}-1"
fi
[[ "$version" =~ ^[0-9][A-Za-z0-9.+:~-]*$ ]] \
    || die "not a valid Debian version: $version"

if [[ -z "$maintainer" ]]; then
    if command -v git >/dev/null 2>&1; then
        git_name="$(git -C "$root" config user.name 2>/dev/null || true)"
        git_email="$(git -C "$root" config user.email 2>/dev/null || true)"
        if [[ -n "$git_name" && -n "$git_email" ]]; then
            maintainer="$git_name <$git_email>"
        fi
    fi
fi
[[ -n "$maintainer" ]] \
    || die "no maintainer set; use --maintainer, DEB_MAINTAINER, or git user.name/user.email"
[[ "$maintainer" == *"<"*">"* ]] \
    || die "maintainer must be in 'Name <email>' form: $maintainer"

arch="$(dpkg --print-architecture)"
[[ -n "$arch" ]] || die "could not determine the native Debian architecture"
[[ "$arch" =~ ^[a-z0-9][a-z0-9-]*$ ]] \
    || die "not a valid Debian architecture: $arch"

[[ -n "$output_dir" ]] || die "output directory cannot be empty"
mkdir -p "$output_dir"
output_dir="$(cd "$output_dir" && pwd)"
deb_name="${package_name}_${version}_${arch}.deb"
deb_path="$output_dir/$deb_name"

printf 'package:      %s\n' "$package_name"
printf 'version:      %s\n' "$version"
printf 'architecture: %s\n' "$arch"
printf 'maintainer:   %s\n' "$maintainer"
printf 'output:       %s\n' "$deb_path"

# --- 2. Build or locate the release binary --------------------------------
if [[ -n "$binary" ]]; then
    step "Using prebuilt binary: $binary"
else
    step "Building release binary"
    [[ -x "$root/scripts/cargo.sh" ]] || die "missing executable: $root/scripts/cargo.sh"
    "$root/scripts/cargo.sh" build --release
    if [[ -x "$root/.probe/target/release/ebla" ]]; then
        binary="$root/.probe/target/release/ebla"
    elif [[ -x "$root/target/release/ebla" ]]; then
        binary="$root/target/release/ebla"
    else
        die "could not find the release binary after the build"
    fi
fi
[[ -f "$binary" ]] || die "binary not found: $binary"
[[ -x "$binary" ]] || die "binary is not executable: $binary"

# --- 3. Stage the /usr layout ----------------------------------------------
workdir="$(mktemp -d "${TMPDIR:-/tmp}/ebla-deb.XXXXXX")"
pkgroot="$workdir/package"
trap 'rm -rf -- "$workdir"' EXIT

step "Staging package files"
install -Dm755 "$binary" "$pkgroot/usr/bin/ebla"
install -Dm644 "$root/assets/ebla.desktop" \
    "$pkgroot/usr/share/applications/ebla.desktop"
install -Dm644 "$root/assets/ebla.svg" \
    "$pkgroot/usr/share/icons/hicolor/scalable/apps/ebla.svg"
for size in "${icon_sizes[@]}"; do
    install -Dm644 "$root/assets/ebla-$size.png" \
        "$pkgroot/usr/share/icons/hicolor/${size}x${size}/apps/ebla.png"
done
install -Dm644 "$root/packaging/deb/copyright" \
    "$pkgroot/usr/share/doc/ebla/copyright"
install -Dm644 "$root/LICENSE-MIT" "$pkgroot/usr/share/doc/ebla/LICENSE-MIT"
install -Dm644 "$root/LICENSE-APACHE" "$pkgroot/usr/share/doc/ebla/LICENSE-APACHE"
install -Dm644 "$root/assets/OFL-1.1.txt" \
    "$pkgroot/usr/share/doc/ebla/OFL-1.1.txt"

installed_size="$(du -sk "$pkgroot" | awk '{ print $1 }')"
[[ "$installed_size" =~ ^[0-9]+$ ]] || die "could not compute Installed-Size"

# --- 4. Write and validate package metadata --------------------------------
step "Writing package metadata"
mkdir -p "$pkgroot/DEBIAN"
while IFS= read -r line || [[ -n "$line" ]]; do
    line="${line//@VERSION@/$version}"
    line="${line//@ARCH@/$arch}"
    line="${line//@MAINTAINER@/$maintainer}"
    line="${line//@INSTALLED_SIZE@/$installed_size}"
    printf '%s\n' "$line"
done < "$root/packaging/deb/control.in" > "$pkgroot/DEBIAN/control"
install -Dm755 "$root/packaging/deb/postinst" "$pkgroot/DEBIAN/postinst"
install -Dm755 "$root/packaging/deb/postrm" "$pkgroot/DEBIAN/postrm"

step "Validating staged package"
for required in \
    usr/bin/ebla \
    usr/share/applications/ebla.desktop \
    usr/share/icons/hicolor/scalable/apps/ebla.svg \
    usr/share/doc/ebla/copyright \
    usr/share/doc/ebla/LICENSE-MIT \
    usr/share/doc/ebla/LICENSE-APACHE \
    usr/share/doc/ebla/OFL-1.1.txt
do
    [[ -f "$pkgroot/$required" ]] || die "staged file missing: $required"
done
for size in "${icon_sizes[@]}"; do
    [[ -f "$pkgroot/usr/share/icons/hicolor/${size}x${size}/apps/ebla.png" ]] \
        || die "staged icon missing: ${size}x${size}"
done
[[ -x "$pkgroot/usr/bin/ebla" ]] || die "staged binary is not executable"
sh -n "$pkgroot/DEBIAN/postinst" || die "postinst has a shell syntax error"
sh -n "$pkgroot/DEBIAN/postrm" || die "postrm has a shell syntax error"
if grep -q '@[A-Z_]*@' "$pkgroot/DEBIAN/control"; then
    die "unresolved placeholder in control file"
fi

# --- 5. Build the package ---------------------------------------------------
step "Building .deb"
dpkg-deb --root-owner-group --build "$pkgroot" "$workdir/$deb_name"
install -Dm644 "$workdir/$deb_name" "$deb_path"
[[ -f "$deb_path" ]] || die "package was not created: $deb_path"

package_size="$(du -h "$deb_path" | awk '{ print $1 }')"
printf '\nBuilt %s (%s)\n' "$deb_path" "$package_size"
printf 'Install it with:\n  sudo apt install "%s"\n' "$deb_path"
