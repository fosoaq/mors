#!/bin/bash
# open_label_pr.sh: the label can move (official_nightly.py check says so): a branch with the new label, the
# changelog line and the raised version, and a pull request for it. Runs in a checkout of main, with GH_TOKEN a
# token whose pushes and pull requests start CI (the ones of GITHUB_TOKEN don't, and then `ci-ok` never comes).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
tool="python3 -I $here/official_nightly.py"
gh auth setup-git
git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"

body="$RUNNER_TEMP/body.md"
# The answer again, from this job's own look: it is the one the pull request states.
if ! $tool check --body "$body" > "$RUNNER_TEMP/check.json"; then
  cat "$RUNNER_TEMP/check.json"
  exit 1
fi
state=$(jq -r .state "$RUNNER_TEMP/check.json")
if [ "$state" != move ]; then
  echo "::notice::the label does not move now ($state)"
  exit 0
fi
date=$(jq -r .date "$RUNNER_TEMP/check.json")
short=$(jq -r .short "$RUNNER_TEMP/check.json")
branch="ci/official-label-$short"

open=$(gh pr list --head "$branch" --state open --json number --jq '.[0].number // empty')
if [ -n "$open" ]; then
  echo "Pull request #$open already moves the label to $short."
  exit 0
fi
if git ls-remote --exit-code --heads origin "$branch" > /dev/null; then
  echo "::error::the branch $branch exists without an open pull request: look at it, then delete it or open the pull request"
  exit 1
fi

git switch -c "$branch"
$tool label --date "$date" --short "$short"
python3 -I tools/release.py bump auto
version=$(python3 -I tools/release.py version)
# The bases may be kept already (a label that was tried before): then their checksums go in at once.
$tool settle . > /dev/null
python3 -I tools/release.py check
git commit -q -a -m "build: Mors $version names the newest official Horizon build" \
  -m "Nightly $date ($short) is the newest official Horizon build for the pin's Minecraft version and its handshake code is the pin's."
git push -q -u origin "$branch"
url=$(gh pr create --base main --head "$branch" \
  --title "fix(server_spoof): a Horizon server is told the build of Nightly $date" --body-file "$body")
echo "Opened $url"
echo "Opened $url" >> "$GITHUB_STEP_SUMMARY"

# An older label pull request that did not merge is replaced by this one.
gh pr list --state open --json number,headRefName,isCrossRepository \
  --jq ".[] | select(.isCrossRepository | not) | select(.headRefName | startswith(\"ci/official-label-\")) | select(.headRefName != \"$branch\") | .number" |
  while read -r n; do
    gh pr close "$n" --delete-branch --comment "Nightly $date ($short) is newer: $url moves the label there instead."
  done
