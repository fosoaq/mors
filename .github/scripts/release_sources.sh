#!/usr/bin/env bash
# What a published release was built from, when the checkout is a newer main (build-game.yml `ready_of`):
#
#   release_sources.sh check TAG   exits 0 when the release is at the checkout's Horizon pin (same game commit, same
#                                  mixins tool, same patches and official build label), so this checkout's inputs
#                                  (the exporters, the kept base) are the release's own; else says why and exits 1
#   release_sources.sh put TAG     puts the release's client, its patches, its official build label and its Baritone
#                                  commit into the checkout; the tooling (workflows, scripts, the launcher) stays main's
#
# Run in the root of a checkout made with `persist-credentials: false`: the repository is public.
set -euo pipefail

[ "$#" -eq 2 ] || { echo "usage: release_sources.sh check|put TAG" >&2; exit 2; }
cmd=$1 tag=$2
[[ "$tag" =~ ^mors-v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "::error::'$tag' is not a Mors release tag"; exit 2; }

git fetch -q --depth 1 origin "refs/tags/$tag:refs/tags/$tag"

# `key = "value"` of a file at a commit, the first one.
pin() { git show "$1:mod/horizon-mod.toml" | sed -n "s/^$2 = \"\\(.*\\)\"/\\1/p" | head -1; }

case "$cmd" in
  check)
    for key in horizon mixins; do
      [ "$(pin "$tag" "$key")" = "$(pin HEAD "$key")" ] || { echo "$tag is at another $key than main."; exit 1; }
    done
    git diff --quiet "$tag" HEAD -- horizon-patches .github/official-build.txt \
      || { echo "$tag has other patches or another official build label than main."; exit 1; }
    ;;
  put)
    rm -rf mod horizon-patches
    git checkout "$tag" -- mod horizon-patches .github/official-build.txt
    sha=$(git ls-tree "$tag" mods/baritone | awk '$2 == "commit" {print $3}')
    [ -n "$sha" ] || { echo "::error::$tag holds no Baritone commit"; exit 1; }
    git update-index --add --cacheinfo "160000,$sha,mods/baritone"
    echo "$tag: client $(sed -n 's/^version = "\(.*\)"/\1/p' mod/horizon-mod.toml | head -1), Baritone $sha"
    ;;
  *) echo "usage: release_sources.sh check|put TAG" >&2; exit 2 ;;
esac
