#!/usr/bin/env bash
# Upload the Mac-built, unsigned package before creating/pushing the matching mors-vX.Y.Z tag.
# Expected directory: manifest-macos-arm64.json, Mors-macOS-arm64.dmg, release archives,
# assets-macos-arm64.json, and notes.md. Linux/Windows CI signs the manifests at publish time.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
. "$ROOT/ci/lib.sh"

VERSION=${1:?usage: upload-macos.sh <version> <package-dir>}
DIR=${2:?usage: upload-macos.sh <version> <package-dir>}
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "invalid version: $VERSION"
[ -d "$DIR" ] || die "no such directory: $DIR"
for required in manifest-macos-arm64.json Mors-macOS-arm64.dmg assets-macos-arm64.json notes.md; do
  [ -f "$DIR/$required" ] || die "missing $DIR/$required"
done
shopt -s nullglob
files=("$DIR"/*)
[ "${#files[@]}" -gt 0 ] || die "the package directory is empty"
for f in "${files[@]}"; do
  [ -f "$f" ] && pkg_put mors "$VERSION" "$f"
done
echo "Mac assets for mors-v$VERSION are ready in the GitLab package registry. Push that tag to start CI."
