#!/bin/bash
# Mors.app from the built launcher: make_app.sh PROGRAM VERSION OUT_DIR
# Signed ad hoc (no Developer ID, so not notarized). Checked before it is done: the signature, only
# the system's own libraries, and that it runs on the macOS its Info.plist promises.
set -euo pipefail
program=$1 version=$2 out=$3
here=$(cd "$(dirname "$0")" && pwd)
app="$out/Mors.app"
[ ! -e "$app" ] || { echo "$app is there already"; exit 1; }
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$program" "$app/Contents/MacOS/mors-launcher"
cp "$here/../../assets/icon/Mors.icns" "$app/Contents/Resources/Mors.icns"
sed "s/VERSION/$version/" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"
"$here/check_program.sh" "$(plutil -extract LSMinimumSystemVersion raw "$app/Contents/Info.plist")" "$app/Contents/MacOS/mors-launcher"
