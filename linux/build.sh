#!/bin/sh
# Native Linux only. Keep all products out of the Windows release directory.
set -eu
cd "$(dirname "$0")/.."
[ "$(uname -s)-$(uname -m)" = Linux-x86_64 ] || { echo "Requires Linux x86_64" >&2;exit 1; }
: "${CARGO_TARGET_DIR:=$PWD/target/linux-x64}"
export CARGO_TARGET_DIR
dest=$CARGO_TARGET_DIR/desktop
mkdir -p "$dest"
case "${1:-build}" in
  build) define= ;;
  check) define=-DIRISM_CHECK ;;
  *) echo "Usage: sh linux/build.sh [build|check]" >&2;exit 2 ;;
esac
python3 linux/labels.py > "$dest/labels.h"
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_INCREMENTAL=0
# Rust panic locations can include the absolute paths of Cargo's cached sources.
# Keep caller-supplied flags and support workspace paths containing spaces.
sep=$(printf '\037')
if [ -z "${CARGO_ENCODED_RUSTFLAGS:-}" ] && [ -n "${RUSTFLAGS:-}" ]; then
    CARGO_ENCODED_RUSTFLAGS=$(printf '%s' "$RUSTFLAGS" | tr ' ' '\037')
fi
for prefix in "$HOME=/build" "${CARGO_HOME:-$HOME/.cargo}=/cargo" "$PWD=/src"; do
    CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS:+$CARGO_ENCODED_RUSTFLAGS$sep}--remap-path-prefix=$prefix"
done
export CARGO_ENCODED_RUSTFLAGS
cargo build --locked --release -p irism-core --features experimental-workspace
# GTK_CC may point to a compiler wrapper with an isolated GTK sysroot.
compile() {
    if [ -n "${GTK_CC:-}" ];then
        "$GTK_CC" "$@" -l:libjson-c.so.5 -l:libgio-2.0.so.0
    else
        pkg-config --exists gtk+-3.0 json-c
        "${CC:-cc}" $(pkg-config --cflags gtk+-3.0 json-c) "$@" $(pkg-config --libs gtk+-3.0 json-c) -lm -ldl -pthread
    fi
}
out="$dest/Irism"
if [ -n "$define" ];then out="$dest/irism-check";fi
compile -Wall -Wextra -Werror=implicit-function-declaration -Wl,-z,relro,-z,now -std=gnu11 -O2 "-ffile-prefix-map=$HOME=/build" "-ffile-prefix-map=$PWD=/src" -I"$dest" -Icore/include $define linux/main.c "$CARGO_TARGET_DIR/release/libirism_core.a" -o "$out"
if [ -n "$define" ];then
    out=$(realpath "$out")
    demo=$(mktemp -d)
    echo "Synthetic document checks in $demo"
    cd "$demo"
    G_DEBUG=fatal-criticals GSETTINGS_BACKEND=memory "$out" --test --lang="${IRISM_LANG:-zh-TW}"
else
    echo "$out"
fi
