#!/bin/sh
# Builds the app, puts it in /Applications in place of the copy there, and opens it.
set -eu
cd "$(dirname "$0")/../.."

name="Gukhanmun Lens"
target="/Applications/$name.app"
new="/Applications/.$name.app.new"
old="/Applications/.$name.app.old"

if [ -e "$target" ]; then
    id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$target/Contents/Info.plist" 2>/dev/null) || id=
    if [ "$id" != dev.chann.gukhanmun-lens ]; then
        echo "$target is another app; not replacing it" >&2
        exit 1
    fi
fi

sh apps/macos/build.sh

rm -rf "$new"
trap 'rm -rf "$new"' EXIT
ditto "target/$name.app" "$new"
codesign --verify --strict "$new"

# Any running copy, since `open` would bring that one forward and not start the new one.
pkill -x "$name" || true
tries=0
while pgrep -x "$name" >/dev/null; do
    tries=$((tries + 1))
    if [ $tries -gt 50 ]; then
        echo "$name does not quit" >&2
        exit 1
    fi
    sleep 0.1
done

if [ -e "$target" ]; then
    rm -rf "$old"
    mv "$target" "$old"
fi
if ! mv "$new" "$target"; then
    [ ! -e "$old" ] || mv "$old" "$target"
    exit 1
fi
rm -rf "$old"
open "$target"
