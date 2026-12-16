#!/usr/bin/env bash
# Development convenience wrapper for this checkout.
#
# - prefers the workspace-local Rust toolchain and Cargo cache under .probe/
# - on Linux, makes the xkbcommon-x11 runtime library available to the linker
#   when the host has libxkbcommon-x11.so.0 but no unversioned .so symlink
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

if [[ -d .probe/rustup ]]; then
    export RUSTUP_HOME="$root/.probe/rustup"
fi
if [[ -d .probe/cargo-home ]]; then
    export CARGO_HOME="$root/.probe/cargo-home"
fi
if [[ -d .probe/target ]]; then
    export CARGO_TARGET_DIR="$root/.probe/target"
fi

runtime_lib=""
for candidate in \
    /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0 \
    /usr/lib/aarch64-linux-gnu/libxkbcommon-x11.so.0 \
    /usr/lib64/libxkbcommon-x11.so.0
do
    if [[ -e "$candidate" ]]; then
        runtime_lib="$candidate"
        break
    fi
done

if [[ -n "$runtime_lib" ]]; then
    mkdir -p .probe/link
    if [[ ! -e .probe/link/libxkbcommon-x11.so ]]; then
        ln -s "$runtime_lib" .probe/link/libxkbcommon-x11.so
    fi
    export LIBRARY_PATH="$root/.probe/link${LIBRARY_PATH:+:$LIBRARY_PATH}"
fi

exec cargo "$@"
