#!/usr/bin/env bash
# The Mors launcher app (the window) for Linux x64 or Windows x64, into out/ as the job's artifacts;
# the publish job names it in the release's manifests. macOS: built locally on a Mac.
# MSVC with a static CRT on Windows, as Horizon's own launcher: no runtime DLLs to install.
#
# Usage: ci/build-launcher.sh linux-x64|windows-x64
set -euo pipefail
P=${1:?usage: build-launcher.sh linux-x64|windows-x64}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
. "$ROOT/ci/lib.sh"
OUT="$ROOT/out"; mkdir -p "$OUT"

case "$P" in
  linux-x64) BIN=mors-launcher; TOOLCHAIN=stable ;;
  windows-x64) BIN=mors-launcher.exe; TOOLCHAIN=stable-x86_64-pc-windows-msvc; export RUSTFLAGS="-C target-feature=+crt-static" ;;
  *) die "unknown platform $P" ;;
esac

rust_toolchain "$TOOLCHAIN"
cd "$ROOT/launcher"
say "Tests"
cargo test --release --locked --lib
say "The app"
cargo build --release --locked --bin mors-launcher
version=$(toml_value version Cargo.toml)
name="mors-launcher-$version-$P"
if [ "$P" = windows-x64 ]; then
  "$PY" "$ROOT/ci/release.py" zip "$OUT/$name.zip" "target/release/$BIN"
else
  tar -czf "$OUT/$name.tar.gz" -C target/release "$BIN"
fi
(cd "$OUT" && sha256sum "$name".* | tee "$name.sha256")
ls -la "$OUT"
