#!/bin/sh
# Checks everything, all parts at once, or one part: sh scripts/check.sh [rust|macos|extension|linux]
set -eu
cd "$(dirname "$0")/.."

rust() {
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo test --workspace --locked
}

macos() {
    sh apps/macos/build.sh
    swiftc -wmo -warnings-as-errors -swift-version 6 -target arm64-apple-macosx14.0 \
        apps/macos/Shortcuts.swift apps/macos/Settings.swift apps/macos/test/shortcuts.swift -o target/shortcuts
    target/shortcuts
}

extension() {
    cd apps/extension
    pnpm install --frozen-lockfile
    pnpm test
}

# On x86_64, since the Mac is arm64. The container's home keeps what it downloads and builds.
linux() {
    mkdir -p target/linux
    docker run --rm --init --platform linux/amd64 \
        -v "$PWD:/src" -w /src -v "$PWD/target/linux:/root" \
        -e CARGO_HOME=/root/.cargo -e CARGO_TARGET_DIR=/root/target \
        rust:1.100.1 sh scripts/check.sh rust
}

case "$#:${1:-}" in
    0:) ;;
    1:rust | 1:macos | 1:extension | 1:linux)
        set -x
        "$1"
        exit
        ;;
    *)
        echo "usage: check.sh [rust|macos|extension|linux]" >&2
        exit 2
        ;;
esac

parts=rust
[ "$(uname)" != Darwin ] || parts="rust macos extension linux"

mkdir -p target
# Background jobs ignore Ctrl-C, so pass it on.
trap 'trap - INT TERM; kill 0' INT TERM
jobs=
for part in $parts; do
    (
        start=$(date +%s)
        log=target/check-$part.log
        result=ok
        sh scripts/check.sh "$part" >"$log" 2>&1 || result=FAILED
        [ $result = ok ] || tail -n 50 "$log"
        echo "$part: $result, $(($(date +%s) - start)) s, $log"
        [ $result = ok ]
    ) &
    jobs="$jobs $!"
done

failed=0
for job in $jobs; do
    wait "$job" || failed=1
done
exit $failed
