#!/usr/bin/env bash
# Publishes a Mors release from a tag pipeline (mors-vX.Y.Z): names the launcher in the Linux and
# Windows manifests, signs every manifest with the release key (MORS_SIGN_KEY_B64 and
# MORS_SIGN_PASSWORD, protected variables, so only protected tags see them), checks the whole release
# as the launcher does, and only then lists it in mors-index/main/releases.json: until that last
# upload the launcher never sees a half-made release.
#
# Before the tag, on the Mac (macOS is built there): ci/upload-macos.sh uploads the unsigned
# macOS set, its assets-macos-arm64.json and notes.md to mors/<version>/.
#
# The launcher archives come from this pipeline's launcher jobs (out/), or, with BUILD_LAUNCHER=false,
# from the newest release on GitLab that has them.
set -euo pipefail
shopt -s nullglob
ROOT=$(cd "$(dirname "$0")/.." && pwd)
. "$ROOT/ci/lib.sh"
cd "$ROOT"

TAG=${CI_COMMIT_TAG:?publish runs in a tag pipeline}
VERSION=${TAG#mors-v}
REL="$ROOT/out/bin/mors-release"
[ -x "$REL" ] || die "no mors-release from the linux job"
[ -n "${MORS_SIGN_KEY_B64:-}" ] && [ -n "${MORS_SIGN_PASSWORD:-}" ] \
  || die "MORS_SIGN_KEY_B64 / MORS_SIGN_PASSWORD are not set (protected CI/CD variables; is the tag protected?)"
MORS_SIGN_KEY=$(printf '%s' "$MORS_SIGN_KEY_B64" | base64 -d)
export MORS_SIGN_KEY MORS_SIGN_PASSWORD
work=$(mktemp -d)
cd "$work"

say "The macOS set the Mac uploaded"
mkdir -p dl
pkg_get mors "$VERSION" manifest-macos-arm64.json dl/manifest-macos-arm64.json \
  || die "mors/$VERSION/manifest-macos-arm64.json is missing: run ci/upload-macos.sh first"
pkg_get mors "$VERSION" assets-macos-arm64.json assets-macos-arm64.json || die "mors/$VERSION/assets-macos-arm64.json is missing"
pkg_get mors "$VERSION" notes.md notes.md || { echo "no notes.md: an empty release body"; : > notes.md; }

say "The launcher for Linux and Windows"
mkdir -p old
declare -A reused
for p in linux-x64 windows-x64; do
  built=("$ROOT"/out/mors-launcher-*-"$p".*)
  if [ "${#built[@]}" -gt 0 ]; then
    cp "${built[@]}" old/
    reused[$p]=0
  else
    pkg_get mors-index main releases.json releases-now.json || die "no launcher built and no releases.json to take one from"
    read -r from file < <("$PY" "$ROOT/ci/release.py" launcher-in releases-now.json "$p")
    echo "$p: the launcher of $from ($file)"
    pkg_get mors "${from#mors-v}" "$file" "old/$file"
    if [ "$p" = windows-x64 ]; then
      pkg_get mors "${from#mors-v}" Mors-Windows-x64.zip old/Mors-Windows-x64.zip 2> /dev/null || true
    fi
    reused[$p]=1
  fi
done
ls -la old

for p in linux-x64 windows-x64; do
  cp "$ROOT/out/manifest-$p.json" "dl/manifest-$p.json" 2> /dev/null \
    || die "no manifest-$p.json from the $p job"
  rm -rf "app-$p"
  matches=(old/mors-launcher-*-"$p".tar.gz old/mors-launcher-*-"$p".zip)
  [ "${#matches[@]}" -gt 0 ] || die "no launcher archive for $p"
  a=$(printf '%s\n' "${matches[@]}" | sort -V | tail -1)
  if [ "${reused[$p]}" = 1 ]; then
    # Archives from a prior release were packed by add-launcher and already hold mors-launcher/.
    mkdir -p "app-$p"
    case "$a" in
      *.zip) mkdir -p "app-$p/mors-launcher" && "$PY" "$ROOT/ci/release.py" unzip "$a" "app-$p/mors-launcher" ;;
      *) tar -xzf "$a" -C "app-$p" ;;
    esac
  else
    mkdir -p "app-$p/mors-launcher"
    case "$a" in
      *.zip) "$PY" "$ROOT/ci/release.py" unzip "$a" "app-$p/mors-launcher" ;;
      *) tar -xzf "$a" -C "app-$p/mors-launcher" ;;
    esac
  fi
  v=$(basename "$a" | sed -e 's/^mors-launcher-//' -e "s/-$p\.\(tar\.gz\|zip\)\$//")
  chmod +x "app-$p/mors-launcher"/* || true
  "$REL" add-launcher --manifest "dl/manifest-$p.json" --launcher-app "app-$p/mors-launcher" \
    --launcher-version "$v" --out "out-$p"
done

say "The download-link copies: the launcher's own first-install files, no version in the name"
mkdir -p out-copies
linux_launchers=(out-linux-x64/mors-launcher-*-linux-x64.tar.gz)
[ "${#linux_launchers[@]}" -gt 0 ] || die "no repacked linux launcher archive"
cp "$(printf '%s\n' "${linux_launchers[@]}" | sort -V | tail -1)" out-copies/Mors-Linux-x64.tar.gz
if [ -f old/Mors-Windows-x64.zip ]; then
  cp old/Mors-Windows-x64.zip out-copies/Mors-Windows-x64.zip
else
  win_zips=(old/mors-launcher-*-windows-x64.zip)
  if [ "${#win_zips[@]}" -gt 0 ]; then
    cp "$(printf '%s\n' "${win_zips[@]}" | sort -V | tail -1)" out-copies/Mors-Windows-x64.zip
  fi
fi

say "The macOS manifest, signed"
"$REL" sign --manifest dl/manifest-macos-arm64.json --platform macos-arm64 --version "$VERSION" --out out-mac

say "Upload: files first, the manifests last"
declare -A seen
files=()
for f in out-*/*.tar.gz out-*/*.zip out-*/*.sha256; do
  n=$(basename "$f"); [ -z "${seen[$n]:-}" ] || continue
  seen[$n]=1; files+=("$f")
done
for f in "${files[@]}"; do pkg_put mors "$VERSION" "$f"; done
manifests=(out-*/manifest-*.json out-*/manifest-*.json.minisig)
for f in "${manifests[@]}"; do pkg_put mors "$VERSION" "$f"; done

say "Check the whole release as the launcher does"
"$PY" "$ROOT/ci/release.py" assets "${files[@]}" "${manifests[@]}" > assets-here.json
"$PY" "$ROOT/ci/release.py" merge assets.json \
  assets-macos-arm64.json "$ROOT/out/assets-linux-x64.json" "$ROOT/out/assets-windows-x64.json" assets-here.json
# What the Mac uploaded unsigned is replaced by the signed manifests: those are the ones listed.
rm -rf chk && mkdir chk
cp out-*/manifest-*.json out-*/manifest-*.json.minisig chk/
for f in chk/*; do pkg_get mors "$VERSION" "$(basename "$f")" "$f"; done
cp assets.json chk/assets.json
"$REL" verify chk

say "The repository files the launcher reads (profiles, the mods feed)"
"$ROOT/ci/sync-index.sh"

say "Listed: $TAG is the newest release"
pkg_get mors-index main releases.json releases-now.json 2> /dev/null || echo "[]" > releases-now.json
"$PY" - assets.json <<'EOF'
import json, sys
p = sys.argv[1]
d = json.load(open(p))
# Only what a player downloads: the bookkeeping files stay out of the list.
d["assets"] = [a for a in d["assets"] if not a["name"].startswith("assets-") and a["name"] != "notes.md"]
json.dump(d, open(p, "w"), indent=1)
EOF
"$PY" "$ROOT/ci/release.py" releases releases-now.json "$TAG" notes.md assets.json releases.json
pkg_put mors-index main releases.json

say "A GitLab release for the tag (a page to read; the launcher reads releases.json)"
"$PY" - "$PKG" "$VERSION" assets.json notes.md "$TAG" > release-body.json <<'EOF'
import json, sys
pkg, version, assets, notes, tag = sys.argv[1:]
links = [{"name": a["name"], "url": f"{pkg}/mors/{version}/{a['name']}", "link_type": "package"}
         for a in json.load(open(assets))["assets"]]
print(json.dumps({"tag_name": tag, "name": f"Mors {version}", "description": open(notes).read() or f"Mors {version}",
                  "assets": {"links": links}}))
EOF
curl -sS --fail -o /dev/null -X POST -H "$AUTH" -H "Content-Type: application/json" \
  --data @release-body.json "$CI_API_V4_URL/projects/$CI_PROJECT_ID/releases" \
  && echo "release page made" || echo "warning: the release page was not made (the release itself is out)"
echo "$TAG is out"
