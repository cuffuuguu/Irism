#!/bin/sh
# Build from the repository root or a complete, hash-verified offline kit.
set -eu
umask 077
fail() { printf 'Irism: %s\n' "$*" >&2; exit 1; }
mode=${1:-build}
[ "$#" -le 1 ] || fail "Use sh macos/build.sh [doctor|build|smoke|run|verify]"
case "$mode" in
    doctor|build|smoke|run|verify) ;;
    *) fail "Use sh macos/build.sh [doctor|build|smoke|run|verify]" ;;
esac
[ "$(uname -s)" = Darwin ] || fail "Run this on macOS."
case "$(uname -m)" in
    arm64) arch=arm64; triple=aarch64-apple-darwin ;;
    x86_64)
        if [ "$(sysctl -in sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
            fail "Use a native terminal instead of Rosetta."
        fi
        arch=x86_64; triple=x86_64-apple-darwin ;;
    *) fail "Unsupported CPU." ;;
esac
cd "$(dirname "$0")/.."
root=$(pwd -P)
for file in core/include/studio.h core/include/workspace.h apple/SpectrumPanel.swift macos/Info.plist macos/Drawing.swift macos/Canvas.swift macos/Studio.swift macos/MacTools.swift macos/MacFiles.swift macos/FigureEditor.swift macos/BrushEditor.swift macos/L10n.swift macos/WorkspacePanel.swift macos/CanvasSetup.swift macos/ArtistWorkspace.swift macos/IllustrationTools.swift macos/AtlasDownload.swift macos/InkInspector.swift macos/InputLearning.swift macos/Updater.swift macos/main.swift; do
    [ -s "$file" ] || fail "Missing $file"
done
# A verified kit must always link the exact archive covered by its SHA256SUMS.
if [ "${IRISM_PREBUILT:-0}" = 1 ] && [ -n "${IRISM_MAC_TARGET_DIR:-}" ]; then
    fail "IRISM_MAC_TARGET_DIR is only for source builds."
fi
# Keep Rust's native dependencies and the Swift host on the same deployment floor.
export MACOSX_DEPLOYMENT_TARGET=11.0
export CARGO_NET_OFFLINE=true RUSTUP_AUTO_INSTALL=0 CARGO_TARGET_DIR="${IRISM_MAC_TARGET_DIR:-$root/target}"
sdk=$(xcrun --sdk macosx --show-sdk-path) || fail "Install a macOS SDK and Swift toolchain."
swiftc=$(xcrun --sdk macosx --find swiftc)
"$swiftc" -version
printf 'Target %s  SDK %s\n' "$triple" "$sdk"
plutil -lint macos/Info.plist
library="$CARGO_TARGET_DIR/$triple/release/libirism_core.a"
case "${IRISM_PREBUILT:-0}" in
    1)
        [ -s "$library" ] || fail "Missing $triple library. Obtain the matching kit or build from source."
        [ -s macos/vendor/sqlite3.c ] || fail "Missing the offline SQLite source."
        [ -s SHA256SUMS ] && shasum -a 256 -c SHA256SUMS >/dev/null || fail "Kit checksum verification failed."
        ;;
    0)
        [ -f Cargo.lock ] && [ -f core/Cargo.toml ] || fail "Missing workspace or lockfile."
        command -v cargo >/dev/null && command -v rustc >/dev/null || fail "Missing native Rust toolchain."
        rustc -vV | grep -q "^host: $triple$" || fail "Install the native $triple Rust toolchain."
        cargo metadata --frozen --no-deps --format-version 1 >/dev/null
        if [ "$mode" != doctor ]; then
            cargo build --frozen --release --target "$triple" --features experimental-workspace -p irism-core -j "${CARGO_BUILD_JOBS:-2}"
        fi
        ;;
    *) fail "IRISM_PREBUILT must be 0 or 1." ;;
esac
# Let Swift typecheck the actual AppKit entry points even before a Rust build.
set -- -swift-version 5 -parse-as-library -sdk "$sdk" -target "$arch-apple-macosx11.0" \
    -import-objc-header core/include/workspace.h apple/SpectrumPanel.swift macos/Drawing.swift macos/Canvas.swift macos/Studio.swift macos/MacTools.swift macos/MacFiles.swift macos/FigureEditor.swift macos/BrushEditor.swift macos/L10n.swift macos/WorkspacePanel.swift macos/CanvasSetup.swift macos/ArtistWorkspace.swift macos/IllustrationTools.swift macos/AtlasDownload.swift macos/InkInspector.swift macos/InputLearning.swift macos/Updater.swift macos/main.swift
# Leave Metal out of the normal build so unsupported drivers or toolchains
# cannot block the fallback drawing workspace.
if [ "${IRISM_METAL:-0}" = 1 ]; then
    set -- "$@" -D IRISM_METAL macos/MetalPresenter.swift -framework Metal -framework QuartzCore
fi
if [ "$mode" = doctor ]; then
    "$swiftc" -typecheck "$@"
    printf 'PASS  Swift type checking for %s. A linked build and device test are still required.\n' "$arch"
    exit 0
fi
[ -s "$library" ] || fail "Missing $library"
xcrun lipo "$library" -verify_arch "$arch"
mkdir -p "$root/macos/build"
run=$(mktemp -d "$root/macos/build/$arch.XXXXXXXX")
app="$run/Irism.app"
mkdir -p "$app/Contents/MacOS"
cp macos/Info.plist "$app/Contents/Info.plist"
mkdir -p "$app/Contents/Resources"
cp core/resources/lab-ui.tsv "$app/Contents/Resources/"
# Prebuilt archives come from a non-Apple host. Build the exact locked
# SQLite amalgamation locally so dyld never needs a newer system SQLite.
if [ "${IRISM_PREBUILT:-0}" = 1 ]; then
    xcrun --sdk macosx clang -arch "$arch" -isysroot "$sdk" -mmacosx-version-min=11.0 \
        -O2 -DSQLITE_THREADSAFE=1 -DSQLITE_ENABLE_COLUMN_METADATA -DSQLITE_ENABLE_FTS5 \
        -c macos/vendor/sqlite3.c -o "$run/sqlite3.o"
    set -- "$@" "$run/sqlite3.o"
fi
"$swiftc" -O "$@" "$library" -liconv -lc++ -lz \
    -framework AppKit -framework IOKit -framework UniformTypeIdentifiers -framework CoreFoundation \
    -framework Security -framework SystemConfiguration -o "$app/Contents/MacOS/Irism"
xcrun nm -u "$app/Contents/MacOS/Irism" > "$run/undefined.txt"
if grep -q ' _sqlite3_' "$run/undefined.txt"; then
    fail "Unexpected unresolved SQLite API in the desktop executable."
fi
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict "$app"
printf 'Built %s\n' "$app"
case "$mode" in
    smoke|verify)
        "$app/Contents/MacOS/Irism" --smoke "$run/check" >"$run/smoke.log"
        grep '^PASS ' "$run/smoke.log" || fail "See $run/smoke.log"
        if [ "$mode" = verify ]; then open "$app"; fi
        ;;
    run) open "$app" ;;
esac
