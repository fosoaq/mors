#!/usr/bin/env bash
# After mors-release publish-mod updates/signs mods/index.json, upload the .hmod to the package
# consumed by the launcher with a GitLab token. Then run ci/sync-index.sh to publish the signed feed.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
. "$ROOT/ci/lib.sh"

ID=${1:?usage: publish-mod-package.sh <mod-id> <file.hmod>}
FILE=${2:?usage: publish-mod-package.sh <mod-id> <file.hmod>}
[[ "$ID" =~ ^[a-z0-9][a-z0-9_-]*$ ]] || die "invalid mod id: $ID"
[ -f "$FILE" ] || die "no such file: $FILE"
VERSION=$($PY - "$FILE" <<'PY'
import sys, tomllib, zipfile
with zipfile.ZipFile(sys.argv[1]) as z:
    metadata = tomllib.loads(z.read("horizon-mod.toml").decode())
print(metadata["version"])
PY
)
[[ "$VERSION" =~ ^[0-9A-Za-z.+_-]+$ ]] || die "invalid version: $VERSION"
pkg_put "mod-$ID" "$VERSION" "$FILE"
