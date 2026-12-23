#!/bin/bash
# official_label.sh BASE_DIR [EXE]: the base (bin/ and sdk/) carries the official build's label
# (.github/official-build.txt), so a build of it announces that build to Horizon servers. Run on a base
# before it is kept and on a kept one before it is used.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
version=$(sed -n 's/^version=//p' "$here/official-build.txt")
nightly=$(sed -n 's/^nightly=//p' "$here/official-build.txt")
[ -n "$version" ] && [ -n "$nightly" ]
dir=$1
exe=${2:-}
said=$("$dir/bin/horizon-server$exe" --version)
if [ "$said" != "horizon-server $version" ]; then
  echo "::error::the base's server says '$said', not 'horizon-server $version': it was built without the official label"
  exit 1
fi
# The game's libraries (`nightly_label`) hold the nightly's `<date> <sha>` as a string.
found=$(LC_ALL=C grep -rlaF -- "$nightly" "$dir/sdk" || true)
[ -n "$found" ] || { echo "::error::no library of the SDK holds '$nightly': the base was built without the official label"; exit 1; }
echo "The base is labelled '$nightly' ($version)."
