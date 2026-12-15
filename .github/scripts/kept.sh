#!/bin/bash
# kept.sh FILE...: each archive a workflow kept in the `deps` release is the one named in
# .github/deps.sha256, before anything in it runs. A run that builds a new one prints its line;
# that line is committed there once the run is checked.
set -euo pipefail
list="$(cd "$(dirname "$0")/.." && pwd)/deps.sha256"
for f in "$@"; do
  name=$(basename "$f")
  sum=$( (sha256sum "$f" 2>/dev/null || shasum -a 256 "$f") | sed 's/^\\//' | cut -d' ' -f1)
  if ! grep -Fxq "$sum  $name" "$list"; then
    echo "::error::$name ($sum) is not in .github/deps.sha256"
    exit 1
  fi
  echo "$name: the kept one"
done
