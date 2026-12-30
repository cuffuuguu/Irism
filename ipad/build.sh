#!/bin/sh
# Irism(IriSpectrum) • Apple Silicon Mac, local toolchain and cached dependencies only.
set -eu
umask 077
mode=${1:-all}
case "$mode" in
    doctor|mac|sim|device|all|smoke|verify) ;;
    *) echo "Usage: sh ipad/build.sh [doctor|mac|sim|device|all|smoke|verify] [test-card.irsp]" >&2; exit 2 ;;
esac
fail() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
[ "$#" -le 2 ] || fail "Too many arguments"
card=${2:-}
if [ -n "$card" ]; then
    case "$mode" in smoke|verify) ;; *) fail "An input card requires smoke or verify" ;; esac
    case "$card" in /*) ;; *) card="$PWD/$card" ;; esac
    case "$card" in *.irsp) ;; *) fail "Expected an .irsp test card" ;; esac
    [ -f "$card" ] && [ -r "$card" ] || fail "Cannot read $card"
fi
[ "$(uname -s)" = Darwin ] || fail "Use an Apple Silicon Mac with Xcode."
[ "$(uname -m)" = arm64 ] || fail "Use a native arm64 terminal, without Rosetta."
cd "$(dirname "$0")/.."
root="$(pwd -P)"
cd "$root"
prebuilt=${IRISM_PREBUILT:-0}
if [ "$prebuilt" = 1 ]; then
    [ -s SHA256SUMS ] || fail "Missing prebuilt kit checksums."
    shasum -a 256 -c SHA256SUMS >/dev/null || fail "Kit integrity check failed"
    tools="xcodebuild xcrun"
else
    tools="xcodebuild xcrun rustc cargo"
fi
for tool in $tools; do
    command -v "$tool" >/dev/null || fail "Missing $tool"
done
[ -f core/include/studio.h ] && [ -f Cargo.lock ] || fail "Copy the full workspace with Cargo.lock."
export CARGO_TARGET_DIR="$root/target"
export CARGO_NET_OFFLINE=true
# Prevent rustup proxies from fetching a missing toolchain.
export RUSTUP_AUTO_INSTALL=0
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
out="$root/ipad/build"
mkdir -p "$out"
run="$(mktemp -d "$out/$mode.XXXXXXXX")"
printf 'Run diagnostics: %s\n' "$run"

logged() {
    label=$1
    shift
    printf '→ %s\n' "$label"
    if "$@" >"$run/$label.log" 2>&1; then
        tail -n 5 "$run/$label.log"
    else
        tail -n 60 "$run/$label.log" >&2
        fail "See $run/$label.log"
    fi
}

logged xcode xcodebuild -version
if [ "$prebuilt" != 1 ]; then
logged rust rustc -vV
grep -q '^host: aarch64-apple-darwin$' "$run/rust.log" || fail "Expected native Apple Silicon Rust."
logged cargo cargo --version
fi
logged project plutil -lint ipad/Studio.xcodeproj/project.pbxproj
check_target() {
    if [ "$prebuilt" = 1 ]; then
        [ -s "$root/target/$1/release/libirism_core.a" ] || fail "Missing $1 archive"
    else
    libdir="$(rustc --target "$1" --print target-libdir)"
    [ -d "$libdir" ] || fail "Missing preinstalled Rust target $1"
    fi
    xcrun --sdk "$2" --show-sdk-path
}
inventory() {
    xcrun simctl list devices available --json >"$run/devices.json"
    udid="$(xcrun --sdk macosx swift ipad/SelectSimulator.swift <"$run/devices.json")"
    [ -n "$udid" ] || fail "Missing iPad simulator UDID"
    printf '%s\n' "$udid" >"$run/udid.txt"
}

host_test() {
    if [ "$prebuilt" = 1 ]; then
        check_target aarch64-apple-darwin macosx
        mkdir -p "$run/target/smoke"
        logged compile-mac xcrun --sdk macosx clang -arch arm64 -std=c11 tools/test_bridge.c \
            target/aarch64-apple-darwin/release/libirism_core.a -lsqlite3 -liconv -lc++ -lz \
            -framework CoreFoundation -framework Security -framework SystemConfiguration -o "$run/mac-bridge"
        (cd "$run"; logged mac-bridge "$run/mac-bridge")
        logged compile-swift xcrun --sdk macosx swiftc -swift-version 5 -import-objc-header core/include/studio.h \
            ipad/BridgeSmoke.swift target/aarch64-apple-darwin/release/libirism_core.a -lsqlite3 -liconv -lc++ -lz \
            -framework Security -framework SystemConfiguration -o "$run/mac-swift"
        logged swift-handoff "$run/mac-swift" "$root/four-studies.irsp" "$run/returned-from-mac.irsp"
        return
    fi
    logged mac-bridge cargo test --frozen -p irism-core --lib apple_bridge_roundtrip_with_active_work
    grep -q 'apple_bridge_roundtrip_with_active_work .* ok' "$run/mac-bridge.log" || fail "Bridge test did not run"
}

build_app() {
    triple=$1
    sdk=$2
    variant=$3
    shift 3
    check_target "$triple" "$sdk"
    if [ "$prebuilt" != 1 ]; then
        logged "rust-$variant" cargo build --frozen --release -p irism-core --no-default-features --target "$triple"
    fi
    [ -s "$CARGO_TARGET_DIR/$triple/release/libirism_core.a" ] || fail "Missing static library for $triple"
    # Separate SDKs and smoke builds. Keep Xcode intermediates out of the source directory.
    products="$out/$variant/products"
    app="$products/Studio.app"
    logged "xcode-$variant" xcodebuild -project "$root/ipad/Studio.xcodeproj" \
        -target Studio -sdk "$sdk" -configuration Release -jobs 2 \
        ARCHS=arm64 ONLY_ACTIVE_ARCH=NO "SYMROOT=$out/$variant/sym" \
        "OBJROOT=$out/$variant/obj" "CONFIGURATION_BUILD_DIR=$products" \
        "$@" build
    [ -s "$app/Studio" ] || fail "Missing $app/Studio"
    printf 'Built %s\n' "$app"
}

simulator() {
    kind=$1
    shift
    build_app aarch64-apple-ios-sim iphonesimulator "$kind" CODE_SIGN_IDENTITY=- \
        CODE_SIGN_STYLE=Manual "$@"
}
device() {
    build_app aarch64-apple-ios iphoneos device CODE_SIGNING_ALLOWED=NO
}

smoke() {
    inventory
    bundle=studio.irism.Drawing.smoke
    simulator smoke "PRODUCT_BUNDLE_IDENTIFIER=$bundle" \
        'INFOPLIST_KEY_CFBundleDisplayName=Irism Smoke' SWIFT_ACTIVE_COMPILATION_CONDITIONS=IRISM_SMOKE
    actual="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Info.plist")"
    [ "$actual" = "$bundle" ] || fail "Refusing to install non-smoke bundle"
    logged boot xcrun simctl bootstatus "$udid" -b
    logged install xcrun simctl install "$udid" "$app"
    data="$(xcrun simctl get_app_container "$udid" "$bundle" data)"
    [ -d "$data" ] || fail "Missing simulator data directory"
    token="$(uuidgen)"
    stage="$data/Documents/$token"
    mkdir -p "$stage"
    use_card=0
    if [ -n "$card" ]; then
        cp "$card" "$stage/input.irsp"
        use_card=1
    fi
    logged launch env "SIMCTL_CHILD_IRISM_RUN=$token" "SIMCTL_CHILD_IRISM_CARD=$use_card" \
        xcrun simctl launch --terminate-running-process "$udid" "$bundle"
    n=0
    while [ ! -s "$stage/result.txt" ]; do
        n=$((n+1))
        [ "$n" -le 90 ] || fail "Timed out. See $run/launch.log and the Irism Smoke app on $udid"
        sleep 1
    done
    cp "$stage/result.txt" "$run/result.txt"
    cat "$run/result.txt"
    [ "$(head -n 1 "$run/result.txt")" = "PASS $token" ] || fail "Smoke test failed"
    for file in 作畫.irsp 試筆.png canvas.png; do
        [ -s "$stage/$file" ] || fail "Missing $file"
        cp "$stage/$file" "$run/$file"
    done
    if [ "$use_card" = 1 ]; then
        [ -s "$stage/returned.irsp" ] || fail "No card returned"
        cp "$stage/returned.irsp" "$run/returned.irsp"
    fi
    printf 'Verified simulator output: %s\n' "$run"
}

case "$mode" in
    doctor)
        check_target aarch64-apple-ios-sim iphonesimulator
        check_target aarch64-apple-ios iphoneos
        inventory
        if [ "$prebuilt" != 1 ]; then cargo metadata --frozen --format-version 1 --no-deps >"$run/workspace.json"; fi
        printf 'Toolchain and workspace checks passed. Dependencies are tested during the actual build.\n'
        ;;
    mac) host_test ;;
    sim) simulator sim ;;
    device) device ;;
    all) simulator sim; device ;;
    smoke) smoke ;;
    verify) host_test; smoke; device ;;
esac
