#!/bin/sh
# sha256sum where there is one (Linux, Windows' Git Bash), else shasum (macOS): the same arguments, the same output.
if command -v sha256sum > /dev/null 2>&1; then exec sha256sum "$@"; fi
exec shasum -a 256 "$@"
