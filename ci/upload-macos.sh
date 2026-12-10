#!/usr/bin/env bash
# Upload the Mac-built, unsigned package before creating/pushing the matching mors-vX.Y.Z tag.
# Expected directory: manifest-macos-arm64.json, Mors-macOS-arm64.dmg, release archives, and
# notes.md. Generates assets-macos-arm64.json automatically. Linux/Windows CI signs the manifests
# at publish time.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
. "$ROOT/ci/lib.sh"

VERSION=${1:?usage: upload-macos.sh <version> <package-dir>}
DIR=${2:?usage: upload-macos.sh <version> <package-dir>}
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "invalid version: $VERSION"
[ -d "$DIR" ] || die "no such directory: $DIR"
for required in manifest-macos-arm64.json Mors-macOS-arm64.dmg notes.md; do
  [ -f "$DIR/$required" ] || die "missing $DIR/$required"
done
shopt -s nullglob
release_files=()
for f in "$DIR"/*; do
  [ -f "$f" ] || continue
  case "$(basename "$f")" in
    assets-*.json|notes.md|*.minisig) continue ;;
  esac
  release_files+=("$f")
done
[ "${#release_files[@]}" -gt 0 ] || die "the package directory holds no release files"
"$PY" "$ROOT/ci/release.py" assets "${release_files[@]}" > "$DIR/assets-macos-arm64.json"
for f in "${release_files[@]}" "$DIR/assets-macos-arm64.json" "$DIR/notes.md"; do
  pkg_put mors "$VERSION" "$f"
done
echo "Mac assets for mors-v$VERSION are ready in the GitLab package registry. Push that tag to start CI."
