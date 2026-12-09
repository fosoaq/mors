#!/usr/bin/env bash
# Publish the signed repository feeds and their referenced files from the checkout into the
# package registry. The launcher reads these through GitLab with either a read_api personal token
# or a read_package_registry deploy token.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
. "$ROOT/ci/lib.sh"

say "The signed profiles feed"
for f in "$ROOT"/profiles/*; do
  [ -f "$f" ] || continue
  pkg_put mors-index main "$f" "profiles__$(basename "$f")"
done

say "The signed optional mods feed and icons"
for f in "$ROOT"/mods/index.json "$ROOT"/mods/index.json.minisig "$ROOT"/mods/icons/*; do
  [ -f "$f" ] || continue
  rel=${f#"$ROOT"/}
  name=${rel//\//__}
  pkg_put mors-index main "$f" "$name"
done
