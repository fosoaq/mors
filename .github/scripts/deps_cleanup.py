#!/usr/bin/env python3
"""Deletes the old game bases (`base-*.tar.gz`) from the `deps` release.

A base is named `base-<pin short>-<official commit>-<platform>.tar.gz` (older ones `base-<pin short>-<platform>`).
The pair (pin short, official commit) is its key. Kept are the bases of

  - the key main has now (`mod/horizon-mod.toml` pin + `.github/official-build.txt` label),
  - the key main had before it that still has a base in the release (the newest such one in main's history): the
    rollback,
  - every key a commit of an open pull request has, so the work bases of a branch in flight are not taken away
    (when the pull request merges or closes they stop being kept).

Every other `base-*` archive is deleted, and nothing else in the release is looked at: exporters, wasm std, the
mixins tool, the launcher archives keep their names and never match. The lines of `.github/deps.sha256` of a deleted
base stay (a line without its archive is harmless and a commit to main would need a pull request).

  deps_cleanup.py [--delete] [--main REF] [--repo OWNER/NAME]

Without --delete it only prints the list. It stops (exit 1, deletes nothing) when it cannot work out the current
key, when the current key has no base in the release, when a pull request's files can't be read, or when main has
moved since the checkout (deleting re-checks it last).
Standard library only; needs `git` (a checkout with the history of main) and an authenticated `gh`.
"""
import argparse
import json
import os
import re
import subprocess
import sys

PIN = ".github/official-build.txt"
TOML = "mod/horizon-mod.toml"
BASE = re.compile(r"^base-([0-9a-f]{7})(?:-([0-9a-f]{7}))?-(linux-x64|windows-x64|macos-arm64)\.tar\.gz$")


def key_of(toml, label):
    """(pin short, official short or None) from the text of horizon-mod.toml and of official-build.txt (or None)."""
    pin = re.search(r'(?m)^horizon = "([0-9a-f]{40})"', toml or "")
    if not pin:
        raise ValueError(f"no pin in {TOML}")
    nightly = re.search(r"(?m)^nightly=\d{4}-\d{2}-\d{2} ([0-9a-f]{7})$", label or "")
    return pin.group(1)[:7], nightly.group(1) if nightly else None


def keep_set(keys):
    return {k for k in keys if k}


def plan(assets, keep):
    """The base archives to delete, and the ones kept, out of the names of the release's assets."""
    bases = sorted(a for a in assets if BASE.match(a))
    drop = [a for a in bases if BASE.match(a).group(1, 2) not in keep]
    return drop, [a for a in bases if a not in drop]


def run(*cmd, check=True):
    p = subprocess.run(cmd, capture_output=True, text=True)
    if check and p.returncode:
        sys.exit(f"{' '.join(cmd[:3])} failed: {p.stderr.strip()}")
    return p


def show(rev, path):
    p = run("git", "show", f"{rev}:{path}", check=False)
    return p.stdout if p.returncode == 0 else None


def history_keys(main):
    """The key at main, then the earlier different keys of main's history, the newest first."""
    current = key_of(show(main, TOML), show(main, PIN))
    keys = [current]
    for c in run("git", "log", "--format=%H", main, "--", TOML, PIN).stdout.split():
        toml = show(f"{c}^", TOML)
        if toml is None:
            break
        key = key_of(toml, show(f"{c}^", PIN))
        if key != keys[-1] and key not in keys:
            keys.append(key)
    return keys


def open_pr_keys(repo):
    """The keys of every commit of every open pull request: the work bases of a branch in flight, also the ones
    its newest commit has already left behind."""
    keys = set()
    prs = json.loads(run("gh", "pr", "list", "-R", repo, "--state", "open", "--limit", "200", "--json",
                         "number").stdout)
    for pr in prs:
        n = pr["number"]
        oids = run("gh", "api", "--paginate", f"repos/{repo}/pulls/{n}/commits?per_page=100", "--jq",
                   ".[].sha").stdout.split()
        found = set()

        def raw(path, oid):
            p = run("gh", "api", "-H", "Accept: application/vnd.github.raw+json",
                    f"repos/{repo}/contents/{path}?ref={oid}", check=False)
            if p.returncode == 0:
                return p.stdout
            if "404" in p.stderr or "Not Found" in p.stderr:
                return None  # the file is not there (a commit older than the label file)
            sys.exit(f"#{n} at {oid[:7]}: {path} cannot be read ({p.stderr.strip()}); nothing is deleted")

        for oid in oids:
            try:
                found.add(key_of(raw(TOML, oid), raw(PIN, oid)))
            except ValueError as e:
                sys.exit(f"#{n} at {oid[:7]}: cannot tell its base ({e}); nothing is deleted")
        print(f"open #{n}: {len(oids)} commit(s), keys {sorted(found, key=str)}")
        keys |= found
    return keys


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--delete", action="store_true")
    ap.add_argument("--main", default="HEAD")
    ap.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", "fosoaq/mors"))
    a = ap.parse_args()
    history = history_keys(a.main)
    current = history[0]
    assets = [x["name"] for x in json.loads(run(
        "gh", "release", "view", "deps", "-R", a.repo, "--json", "assets").stdout)["assets"]]
    held = {BASE.match(x).group(1, 2) for x in assets if BASE.match(x)}
    # The rollback is the newest earlier key that still has a base in the release (a label that never got its
    # bases built is not one).
    previous = next((k for k in history[1:] if k in held), None)
    keys = keep_set([current, previous]) | open_pr_keys(a.repo)
    print(f"current key {current}, previous key {previous}")
    drop, kept = plan(assets, keys)
    if not any(BASE.match(x) and BASE.match(x).group(1, 2) == current for x in assets):
        sys.exit(f"no base of the current key {current} in deps: nothing is deleted")
    print("kept:" + "".join(f"\n  {k}" for k in kept))
    print("to delete:" + ("".join(f"\n  {d}" for d in drop) or " nothing"))
    if not a.delete:
        print("dry run: nothing deleted")
        return
    # Everything above was worked out from this checkout of main and the pull requests read a moment ago: if main
    # has moved since (a newer pin or label has its own run), the answer may be stale, and nothing is deleted.
    here = run("git", "rev-parse", a.main).stdout.strip()
    live = run("gh", "api", f"repos/{a.repo}/commits/main", "--jq", ".sha").stdout.strip()
    if here != live:
        sys.exit(f"main moved ({here[:7]} -> {live[:7]}) while this ran: nothing is deleted, its own run decides")
    for d in drop:
        run("gh", "release", "delete-asset", "deps", d, "-R", a.repo, "--yes")
        print(f"deleted {d}")


if __name__ == "__main__":
    main()
