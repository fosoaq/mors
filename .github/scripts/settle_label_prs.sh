#!/bin/bash
# settle_label_prs.sh: each open label pull request (branch ci/official-label-*) gets the checksums of its bases
# in .github/deps.sha256 once CI has built and kept them in `deps`; when all of them are in, the pull request is set
# to merge itself once its checks pass (and the release follows). Runs in a checkout of main (full history and tags:
# its scripts are the ones that run), with GH_TOKEN as in open_label_pr.sh. A pull request is touched only when
# `official_nightly.py verify` finds it exactly what the workflow makes: the pull request's own files are data.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
main="$(cd "$here/../.." && pwd)"
gh auth setup-git
git config --global user.name "github-actions[bot]"
git config --global user.email "41898282+github-actions[bot]@users.noreply.github.com"
me=$(gh api user --jq .login)

list=$(gh pr list --state open --base main --json number,headRefName,isCrossRepository \
  --jq '.[] | select(.isCrossRepository | not) | select(.headRefName | startswith("ci/official-label-")) | "\(.number) \(.headRefName)"')
[ -n "$list" ] || { echo "No label pull request is open."; exit 0; }
while read -r n branch; do
  echo "== #$n $branch"
  info="$RUNNER_TEMP/pr-$n.json"
  gh pr view "$n" --json author,files,headRefOid,headRefName,baseRefName > "$info"
  oid=$(jq -r .headRefOid "$info")
  dir="$RUNNER_TEMP/pr-$n"
  # The very commit that was looked at, not whatever the branch is a moment later.
  git init -q "$dir"
  git -C "$dir" fetch -q --depth 1 "https://github.com/$GITHUB_REPOSITORY" "$oid"
  git -C "$dir" checkout -q --detach FETCH_HEAD
  if ! why=$(python3 -I "$here/official_nightly.py" verify "$dir" "$main" "$info" "$me" 2>&1); then
    echo "::warning::#$n is not left to the workflow ($why): merge it by hand"
    echo "- #$n: not the workflow's own ($why), left alone" >> "$GITHUB_STEP_SUMMARY"
    continue
  fi
  result=$(env -u GITHUB_OUTPUT python3 -I "$here/official_nightly.py" settle "$dir")
  echo "$result"
  added=$(jq '.added | length' <<< "$result")
  missing=$(jq '.missing | length' <<< "$result")
  if [ "$added" -gt 0 ]; then
    git -C "$dir" commit -q -a -m "build: deps checksums of the bases of the official label"
    # On top of the checked commit: a push by anybody in between makes this one fail.
    git -C "$dir" push -q origin "HEAD:refs/heads/$branch"
    oid=$(git -C "$dir" rev-parse HEAD)
    echo "- #$n: $added checksum(s) added" >> "$GITHUB_STEP_SUMMARY"
  fi
  if [ "$missing" -eq 0 ]; then
    # Auto-merge waits for the checks of the head: after a push, those of the new head.
    gh pr merge "$n" --auto --squash --match-head-commit "$oid"
    echo "- #$n: merges itself when its checks pass" >> "$GITHUB_STEP_SUMMARY"
  else
    echo "- #$n: $missing base(s) not built yet" >> "$GITHUB_STEP_SUMMARY"
  fi
done <<< "$list"
