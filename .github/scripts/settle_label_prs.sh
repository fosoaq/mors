#!/bin/bash
# settle_label_prs.sh: each open label pull request (branch ci/official-label-*) gets the checksums of its bases
# in .github/deps.sha256 once CI has built and kept them in `deps`; when all of them are in, the pull request is set
# to merge itself once its checks pass (and the release follows). Runs in a checkout of main (its scripts are the
# ones that run), with GH_TOKEN as in open_label_pr.sh. The pull request's own files are only data here.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
gh auth setup-git
git config --global user.name "github-actions[bot]"
git config --global user.email "41898282+github-actions[bot]@users.noreply.github.com"

gh pr list --state open --json number,headRefName,isCrossRepository \
  --jq '.[] | select(.isCrossRepository | not) | select(.headRefName | startswith("ci/official-label-")) | "\(.number) \(.headRefName)"' |
  while read -r n branch; do
    echo "== #$n $branch"
    # Only a pull request the workflow itself made, and nobody changed: its commits are the workflow's, and its files are
    # the label, the versions, the changelog and the checksums. Anything else is for a person to merge.
    authors=$(gh pr view "$n" --json commits --jq '[.commits[].authors[].login] | unique | join(" ")')
    outside=$(gh pr view "$n" --json files --jq '.files[].path' | grep -Fvx -f "$here/official_label_files.txt" || true)
    if [ "$authors" != "github-actions[bot]" ] || [ -n "$outside" ]; then
      echo "::warning::#$n is not left to the workflow (commits by: $authors; other files: ${outside:-none}): merge it by hand"
      echo "- #$n: not the workflow's own, left alone" >> "$GITHUB_STEP_SUMMARY"
      continue
    fi
    dir="$RUNNER_TEMP/pr-$n"
    git clone -q --depth 1 --branch "$branch" "https://github.com/$GITHUB_REPOSITORY" "$dir"
    result=$(env -u GITHUB_OUTPUT python3 -I "$here/official_nightly.py" settle "$dir")
    echo "$result"
    added=$(jq '.added | length' <<< "$result")
    missing=$(jq '.missing | length' <<< "$result")
    if [ "$added" -gt 0 ]; then
      git -C "$dir" commit -q -a -m "build: deps checksums of the bases of the official label"
      git -C "$dir" push -q origin "HEAD:$branch"
      echo "- #$n: $added checksum(s) added" >> "$GITHUB_STEP_SUMMARY"
    fi
    if [ "$missing" -eq 0 ]; then
      # Auto-merge waits for the checks of the head: after a push, those of the new head.
      gh pr merge "$n" --auto --squash --match-head-commit "$(git -C "$dir" rev-parse HEAD)"
      echo "- #$n: merges itself when its checks pass" >> "$GITHUB_STEP_SUMMARY"
    else
      echo "- #$n: $missing base(s) not built yet" >> "$GITHUB_STEP_SUMMARY"
    fi
  done
