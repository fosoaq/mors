#!/usr/bin/env bash
# What a published release was built from, when the checkout is a newer main (build-game.yml `ready_of`):
#
#   release_sources.sh check TAG   exits 0 when the release is at the checkout's Horizon pin (same game commit, same
#                                  mixins tool, same patches and official build label), so this checkout's inputs
#                                  (the exporters, the kept base) are the release's own; else says why and exits 1
#   release_sources.sh put TAG     puts the release's client, its patches, its official build label and its Baritone
#                                  commit (checked out) into the checkout; the tooling (workflows, scripts, the
#                                  launcher) stays main's. Only after the launcher's tools are built: the launcher
#                                  depends on the client's core crate, and its lock file is main's
#
# Both refuse a tag whose commit is not on main: a release is made from main, so a tag pointing anywhere else is not
# a release of ours, and what is built from it is signed with the release key. Run in the root of a checkout made with
# `persist-credentials: false` (the repository is public), with GH_TOKEN for the one question put to GitHub.
set -euo pipefail

[ "$#" -eq 2 ] || { echo "usage: release_sources.sh check|put TAG" >&2; exit 2; }
cmd=$1 tag=$2
[[ "$tag" =~ ^mors-v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "::error::'$tag' is not a Mors release tag"; exit 2; }

git fetch -q --depth 1 origin "refs/tags/$tag:refs/tags/$tag"

# The release's commit must be main's own (or an ancestor of it): GitHub says how main stands to it.
sha=$(git rev-parse "$tag^{commit}")
state=$(gh api "repos/$GITHUB_REPOSITORY/compare/$sha...main" --jq .status)
case "$state" in
  ahead | identical) ;;
  *) echo "::error::$tag ($sha) is not on main ($state)"; exit 1 ;;
esac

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
    baritone=$(git ls-tree "$tag" mods/baritone | awk '$2 == "commit" {print $3}')
    [ -n "$baritone" ] || { echo "::error::$tag holds no Baritone commit"; exit 1; }
    git update-index --add --cacheinfo "160000,$baritone,mods/baritone"
    git submodule update --init --depth 1 mods/baritone
    echo "$tag: client $(sed -n 's/^version = "\(.*\)"/\1/p' mod/horizon-mod.toml | head -1), Baritone $baritone"
    ;;
  *) echo "usage: release_sources.sh check|put TAG" >&2; exit 2 ;;
esac
