#!/usr/bin/env bash
# Builds Mors (Baritone compiled in) for one platform and, in a tag pipeline, uploads it to the
# release's package (mors/<version>/): the fork's game at the pin (the base), its prebuilt SDK, Mors'
# native build against it, then the package with Horizon's own signed launcher program
# (launcher@$LAUNCHER, from deps/, checked by its checksum). The manifest is left unsigned: the
# publish job names the launcher in it and signs it.
#
# The base needs no Minecraft files and no Java: the exporters and the wasm std are platform
# independent and come built on a Mac (deps/). The base (SDK + the game's programs) is
# built once per pin and kept in deps/ as base-<short>-<platform>.tar.gz; later runs at that pin
# only build Mors.
#
# Usage: ci/build-game.sh linux-x64|windows-x64
set -euo pipefail
P=${1:?usage: build-game.sh linux-x64|windows-x64}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
. "$ROOT/ci/lib.sh"
cd "$ROOT"

case "$P" in
  linux-x64)
    W=${W:-/w}; EXE=""
    HL_ARCHIVE="horizon-launcher-$LAUNCHER-linux-x86_64.tar.gz"; HL_SHA256=$LAUNCHER_SHA256_LINUX
    TOOLCHAIN=$RUST
    ;;
  windows-x64)
    W=${W:-/c/w}; EXE=".exe"
    HL_ARCHIVE="horizon-launcher-$LAUNCHER-windows-x64.zip"; HL_SHA256=$LAUNCHER_SHA256_WINDOWS
    # windows-gnu, as Horizon's own nightlies.
    TOOLCHAIN="$RUST-x86_64-pc-windows-gnu"
    git config --global core.longpaths true
    ;;
  *) die "unknown platform $P" ;;
esac
mkdir -p "$W"
export HORIZON_LAUNCHER_HOME; HORIZON_LAUNCHER_HOME=$(native "$W/hl")
OUT="$ROOT/out"; mkdir -p "$OUT"

say "The pin"
horizon=$(toml_value horizon mod/horizon-mod.toml)
version=$(toml_value version mod/horizon-mod.toml)
[ -n "$horizon" ] && [ -n "$version" ] || die "mod/horizon-mod.toml names no horizon or version"
short=${horizon:0:7}
# The fork = upstream Horizon + Mors' hook commits (horizon-patches/<upstream short>/), applied here so
# the fork itself stays private. Exporters, the wasm std and the base name follow upstream.
[ "$(ls -d horizon-patches/*/ | wc -l | tr -d ' ')" -eq 1 ] || die "not exactly one horizon-patches/<short>/"
patches=$(ls -d horizon-patches/*/ | head -1)
upstream=$(tr -d '\r\n' < "${patches}UPSTREAM")
ushort=${upstream:0:7}
base_asset="base-$short-$P.tar.gz"
if [ -n "${CI_COMMIT_TAG:-}" ]; then
  [ "${CI_COMMIT_TAG#mors-v}" = "$version" ] || die "tag $CI_COMMIT_TAG but mod/horizon-mod.toml says $version"
fi
echo "Horizon $horizon (upstream $upstream), Mors $version, $P"

say "Inputs from deps/, and Horizon's launcher program starting"
mkdir -p "$W/deps"
for f in "$HL_ARCHIVE" "exporters-$ushort.tar.gz" "horizon-wasm-std-$ushort.wasm" "horizon-mixins-${MIXINS_REV:0:12}.tar.gz"; do
  pkg_get deps 1 "$f" "$W/deps/$f" || die "deps/1/$f is not in the package registry"
done
(cd "$W/deps" && printf '%s  %s\n' \
  "$HL_SHA256" "$HL_ARCHIVE" \
  "$EXPORTERS_SHA256" "exporters-$ushort.tar.gz" \
  "$WASM_SHA256" "horizon-wasm-std-$ushort.wasm" \
  "$MIXINS_SHA256" "horizon-mixins-${MIXINS_REV:0:12}.tar.gz" | sha256sum -c -)
mkdir -p "$W/deps/horizon-launcher"
case "$HL_ARCHIVE" in
  *.zip) "$PY" ci/release.py unzip "$(native "$W/deps/$HL_ARCHIVE")" "$(native "$W/deps/horizon-launcher")" ;;
  *) tar -xzf "$W/deps/$HL_ARCHIVE" -C "$W/deps/horizon-launcher" ;;
esac
L="$W/deps/horizon-launcher/horizon-launcher$EXE"
chmod +x "$L" 2> /dev/null || true
if [ "$P" = windows-x64 ]; then
  # Ensure MinGW gcc is on PATH early (needed both for the windows-gnu toolchain and for any
  # headless Server Core GUI DLL stubs if horizon-launcher.exe cannot load System32 GUI DLLs).
  if ! command -v gcc > /dev/null 2>&1; then
    for d in /c/msys64/mingw64/bin /c/mingw64/bin /c/ProgramData/mingw64/mingw64/bin /c/ProgramData/chocolatey/lib/mingw/tools/install/mingw64/bin; do
      [ -x "$d/gcc.exe" ] && export PATH="$d:$PATH" && break
    done
    if ! command -v gcc > /dev/null 2>&1; then
      choco install mingw -y --no-progress > /dev/null
      for d in /c/ProgramData/mingw64/mingw64/bin /c/ProgramData/chocolatey/lib/mingw/tools/install/mingw64/bin; do
        [ -x "$d/gcc.exe" ] && export PATH="$d:$PATH" && break
      done
      if ! command -v gcc > /dev/null 2>&1; then
        gcc_bin=$(find /c/ProgramData/mingw64 /c/ProgramData/chocolatey/lib/mingw -maxdepth 5 -name gcc.exe 2>/dev/null | head -1 || true)
        [ -n "$gcc_bin" ] && export PATH="$(dirname "$gcc_bin"):$PATH"
      fi
    fi
    command -v gcc > /dev/null 2>&1 || die "gcc not found after installing mingw"
  fi
  if ! "$L" --version; then
    echo "horizon-launcher.exe failed to start directly (likely missing GUI DLLs on Windows Server Core); building local headless stubs"
    rm -rf "$W/hl-run" && mkdir -p "$W/hl-run/stubs"
    cp "$L" "$W/hl-run/horizon-launcher.exe"
    while IFS= read -r dll; do
      dll=$(printf '%s' "$dll" | tr -d '\r')
      [ -n "$dll" ] || continue
      echo "  stubbing missing DLL: $dll"
      gcc -shared -static-libgcc -o "$W/hl-run/$dll" "$W/hl-run/stubs/$dll.c"
    done < <("$PY" ci/release.py pe-stubs "$(native "$W/hl-run/horizon-launcher.exe")" "$(native "$W/hl-run/stubs")")
    L="$W/hl-run/horizon-launcher.exe"
    if ! "$L" --version; then
      "$PY" -c 'import subprocess, sys; r = subprocess.run([sys.argv[1], "--version"]); print(f"NTSTATUS/exit: {r.returncode} (0x{r.returncode & 0xFFFFFFFF:08X})")' "$(native "$L")"
      die "horizon-launcher.exe still failed to start"
    fi
  fi
else
  "$L" --version
fi

say "Baritone's source (the mods/baritone submodule)"
[ -f mods/baritone/mod/horizon-mod.toml ] || die "mods/baritone is not checked out (GIT_SUBMODULE_STRATEGY, and fosoaq/mors in baritone-mors' job token allowlist)"
git -C mods/baritone log -1 --format='%H %s'

say "Rust ($TOOLCHAIN), and mors-release"
rust_toolchain "$TOOLCHAIN"
[ "$P" != windows-x64 ] || rustc -vV | grep -q '^host: x86_64-pc-windows-gnu'
(cd launcher && CARGO_TARGET_DIR="$(native "$W/target-launcher")" cargo build --release --locked --no-default-features --bin mors-release)
REL="$W/target-launcher/release/mors-release$EXE"
mkdir -p "$OUT/bin" && cp "$REL" "$OUT/bin/"

say "Horizon at the pin (the public mirror of horizon-rust/horizon + horizon-patches)"
rm -rf "$W/horizon"
git init -q "$W/horizon"
(
  cd "$W/horizon"
  git -c core.autocrlf=false fetch -q --depth 1 https://github.com/rdbtCVS/horizon "$upstream"
  git -c core.autocrlf=false checkout -q FETCH_HEAD
  # The hook commits, unsigned and dated as in the fork, come out with the fork's own hashes.
  from=$(sed -n 's/^From: \(.*\) <\(.*\)>$/\1|\2/p' "$ROOT/${patches}"0001-*.patch | head -1 | tr -d '\r')
  GIT_COMMITTER_NAME="${from%%|*}" GIT_COMMITTER_EMAIL="${from#*|}" \
    git -c commit.gpgsign=false -c core.autocrlf=false am -q --committer-date-is-author-date "$ROOT/${patches}"*.patch
  git log -1 --format='%H %s'
  [ "$(git rev-parse HEAD)" = "$horizon" ] || die "the patches don't make the pin"
  tar -xzf "$W/deps/exporters-$ushort.tar.gz" -C .
  # Made on macOS: its AppleDouble `._*` entries come out as files, which the launcher refuses.
  find exporters -name '._*' -delete
  [ "$(find exporters -type f ! -name manifest.json | wc -l)" -gt 0 ]
)

say "The base"
if pkg_has deps 1 "$base_asset"; then
  echo "kept in deps/: no game build"
  pkg_get deps 1 "$base_asset" "$W/$base_asset"
  tar -xzf "$W/$base_asset" -C "$W" && rm "$W/$base_asset"
else
  echo "no base at this pin yet: building it (once; hours on a small runner)"
  (
    cd "$W/horizon"
    if [ "$P" = windows-x64 ]; then
      # The vendored wgpu-hal's dx12 code warns, and prebuilt_game.py builds with -D warnings.
      sed -i 's/ + " -D warnings"//' tools/prebuilt_game.py
    fi
    export CARGO_TARGET_DIR; CARGO_TARGET_DIR=$(native "$W/target")
    export CARGO_PROFILE_RELEASE_LTO=false
    cargo build --locked --release -p horizon-official --bin horizon-official \
      -p horizon-client-lib --bin horizon-ctl -p horizon-prepare --bin horizon-prepare -p horizon-server --bin horizon-server
    mkdir -p "$W/bin"
    cp "$W/target/release/horizon-official$EXE" "$W/bin/horizon-client$EXE"
    for b in horizon-ctl horizon-prepare horizon-server; do cp "$W/target/release/$b$EXE" "$W/bin/"; done
    cp "$W/deps/horizon-wasm-std-$ushort.wasm" "$W/bin/horizon-wasm-std.wasm"
    rm -rf "$W/target/release"
    "$PY" tools/prebuilt_game.py build "$(native "$W/sdk")"
    rm -rf "$W/target"
    git checkout -- tools/prebuilt_game.py
  )
  (cd "$W" && tar -czf "$base_asset" bin sdk)
  pkg_put deps 1 "$W/$base_asset"
  rm "$W/$base_asset"
fi
ls "$W/bin" "$W/sdk" > /dev/null

say "The developer base"
export HORIZON_LAUNCHER_DEVELOPER_SDK; HORIZON_LAUNCHER_DEVELOPER_SDK=$(native "$W/sdk")
git -C "$W/horizon" status --short --untracked-files=no
"$L" developer-install "$(native "$W/horizon")" --program "$(native "$W/bin/horizon-client$EXE")" --trust-unsigned 2>&1 | tee "$W/install.log"
BASE=$(grep -o 'developer-[0-9a-f]*' "$W/install.log" | tail -1)
[ -n "$BASE" ] || die "developer-install named no base"
echo "base=$BASE"

# What native-build would fetch from horizon-rust (404 while the org is flagged), and the mark of a
# prepared base: no Minecraft files in CI, the mod's build never reads them.
say "The pin's source, commit dates and the prepared mark"
"$PY" -I .github/scripts/native_inputs.py "$HORIZON_LAUNCHER_HOME" "$BASE" "$(native "$W/horizon")" "$MIXINS_REV" "$MIXINS_DATE"

say "The horizon-mixins tool"
release=$(cd "$W/horizon" && cargo run --locked -q -p xtask -- mixins-tool release | tr -d '\r')
echo "$release"
tag=$(sed -n 's/^tag=//p' <<< "$release")
[ "$(sed -n 's/^rev=//p' <<< "$release")" = "$MIXINS_REV" ] || die "the pin's mixins REV is not $MIXINS_REV"
hash=${tag##*-}
MIXINS_DIR="$W/hl/native/tools/${MIXINS_REV:0:12}/patched-$hash"
mixins_asset="$tag-$P.tar.gz"
mkdir -p "$MIXINS_DIR"
if pkg_has deps 1 "$mixins_asset"; then
  pkg_get deps 1 "$mixins_asset" "$W/$mixins_asset"
  tar -xzf "$W/$mixins_asset" -C "$MIXINS_DIR" && rm "$W/$mixins_asset"
else
  tar -xzf "$W/deps/horizon-mixins-${MIXINS_REV:0:12}.tar.gz" -C "$W"
  (cd "$W/horizon" && cargo run --locked -q -p xtask -- mixins-tool patch "$(native "$W/horizon-mixins")")
  cargo install --locked --path "$(native "$W/horizon-mixins/crates/horizon-mixins-cli")" --root "$(native "$MIXINS_DIR")"
  tar -czf "$W/$mixins_asset" -C "$MIXINS_DIR" bin
  pkg_put deps 1 "$W/$mixins_asset"
  rm "$W/$mixins_asset"
fi
ls "$MIXINS_DIR/bin"

say "Mors and Baritone built on the developer base"
rm -rf "$W/stage" && mkdir -p "$W/stage/mors" "$W/stage/baritone"
(cd mod && cp -R horizon-mod.toml Cargo.toml src assets README.md LICENSE NOTICE.md "$W/stage/mors/")
(cd mods/baritone/mod && cp -R horizon-mod.toml Cargo.toml src icon.png README.md CREDITS.md LICENSE LICENSE-GPL-3.0 "$W/stage/baritone/")
sed -i "s/^horizon = \".*\"/horizon = \"$horizon\"/" "$W/stage/baritone/horizon-mod.toml"
"$L" native-build "$(native "$W/stage")" --version "$BASE" --trust-native-code 2>&1 | tee "$W/build.log" || {
  echo "== native build failed; its log:"; tail -120 "$W/hl/native/build.log" || true; exit 1; }
BUILD=$(grep -o 'native-[0-9a-f]\{7\}-[0-9a-f]*' "$W/build.log" | tail -1)
[ -n "$BUILD" ] || die "native-build named no build"
VERSIONS="$W/hl/versions"
[ -f "$VERSIONS/$BUILD/native-mods.json" ] || die "no $BUILD/native-mods.json under $VERSIONS"
"$PY" ci/release.py has-mod "$(native "$VERSIONS/$BUILD/native-mods.json")" baritone || die "baritone missing from $BUILD"
echo "build=$BUILD"

say "The package (unsigned: the publish job signs it)"
rm -rf "$W/dist" && mkdir -p "$W/dist"
"$REL" package --versions "$(native "$VERSIONS")" --build "$BUILD" \
  --base-name "nightly-2026-11-24-$ushort" \
  --cli-app "$(native "$W/deps/horizon-launcher")" --cli-version "$LAUNCHER" \
  --version "$version" --out "$(native "$W/dist")" --no-sign yes \
  --sdk "$(native "$W/sdk")" --developer "$(native "$VERSIONS/$BASE")" --mixins "$(native "$MIXINS_DIR")"
ls -la "$W/dist"

cp "$W/dist/manifest-$P.json" "$OUT/"
(cd "$W/dist" && "$PY" "$ROOT/ci/release.py" assets *) > "$OUT/assets-$P.json"
if [ -n "${CI_COMMIT_TAG:-}" ]; then
  say "Uploaded to mors/$version/"
  # The archives only: the manifest goes up signed, from the publish job.
  for f in "$W"/dist/*; do
    case "$(basename "$f")" in manifest-*) continue ;; esac
    pkg_put mors "$version" "$f"
  done
else
  echo "a trial build (no tag): nothing uploaded; the manifest is in the job's artifacts"
fi
