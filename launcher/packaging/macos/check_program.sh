#!/bin/bash
# check_program.sh MACOS FILE...: each program or library starts on that macOS version or an older
# one, and links nothing that only the computer it was built on has (Homebrew's libraries, say). The
# build's own libraries may name one another by the folder they were built in: the game loads them itself.
set -euo pipefail
promised=$1; shift
bad=0
for f in "$@"; do
  least=$(xcrun vtool -show-build "$f" | awk '$1 == "minos" || $1 == "version" {print $2; exit}')
  [ -n "$least" ] || { echo "$f: no macOS version in it"; bad=1; continue; }
  if [ "$(printf '%s\n' "$least" "$promised" | sort -V | tail -1)" != "$promised" ]; then
    echo "$f needs macOS $least, not $promised"; bad=1
  fi
  foreign=$(otool -L "$f" | awk 'NR > 1 {print $1}' | grep -vE '^(/usr/lib/|/System/|@rpath/|@executable_path/|@loader_path/)' || true)
  for own in "$@"; do
    foreign=$(grep -vE "(^|/)$(basename "$own" | sed 's/[.]/[.]/g')\$" <<< "$foreign" || true)
  done
  [ -z "$foreign" ] || { echo "$f links $foreign"; bad=1; }
  echo "$(basename "$f"): macOS $least"
done
exit "$bad"
