#!/usr/bin/env python3
"""Keeps mods/index.json (the signed feed the launcher's Discover reads) at each first-party mod's newest release.

  mods_feed.py plan [REPO]          prints, one JSON object a line, the releases newer than the feed
                                    (REPO: only that repository, which may be new to the feed; its newest
                                    release is read again even if the feed has it, e.g. after its notes change)
  mods_feed.py apply PLAN RELEASE   downloads each planned .hmod and runs `mors-release publish-mod` on it
                                    (RELEASE: the mors-release program; it signs with MORS_SIGN_KEY). A mod id
                                    stays with its repository (and follows it when GitHub says it was renamed);
                                    a new one needs ALLOW_NEW=1 (a run by hand)

Reads GitHub with `gh` (GH_TOKEN): public repositories need nothing more than the workflow's own token."""
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

INDEX = Path("mods/index.json")


def gh_json(*args):
    return json.loads(subprocess.check_output(["gh", "api", *args]))


def current_name(repo):
    """What `repo` is called now: GitHub answers a renamed repository's old name with the repository itself."""
    return gh_json(f"repos/{repo}")["full_name"]


def renamed(old, new):
    """Whether `new` is what GitHub now calls `old`, under the same owner."""
    return old.split("/")[0] == new.split("/")[0] and current_name(old) == new


def move(mod_id, repo):
    """Points the feed's entry at its repository's new name, for `publish-mod` to sign."""
    index = json.loads(INDEX.read_text())
    next(m for m in index["mods"] if m["id"] == mod_id)["repo"] = repo
    INDEX.write_text(json.dumps(index, indent=2, ensure_ascii=False))


def changelog(body: str) -> str:
    """The release notes as one plain paragraph (the feed shows a line or two). GitHub's generated notes
    ("* fix: x by @user in https://...") lose their authors and links."""
    parts = []
    for line in (body or "").splitlines():
        line = line.strip()
        # Headings only group the notes: in one paragraph they would read as stray words.
        if not line or line.startswith(("#", "**Full Changelog")):
            continue
        line = line.replace("**", "")
        line = re.sub(r"\s+by @\S+ in \S+$", "", line)
        line = re.sub(r"https?://\S+", "", line).lstrip("-*# ").strip()
        if line:
            parts.append(line.rstrip(".;"))
    return re.sub(r"\s+", " ", "; ".join(parts))[:600]


def plan(only=None):
    feed = json.loads(INDEX.read_text())["mods"]
    repos = [only] if only else [m["repo"] for m in feed]
    for name in repos:
        try:
            # A renamed repository is planned under its new name: the feed still has the old one.
            repo = current_name(name)
            rel = gh_json(f"repos/{repo}/releases/latest")
        except subprocess.CalledProcessError:
            print(f"{name}: no release", file=sys.stderr)
            continue
        hmods = [a for a in rel["assets"] if a["name"].endswith(".hmod")]
        if len(hmods) != 1:
            print(f"{repo} {rel['tag_name']}: expected one .hmod, found {len(hmods)}", file=sys.stderr)
            continue
        have = next((m for m in feed if m["repo"] == repo), None)
        if not only and have and have["tag"] == rel["tag_name"] and have["file"] == hmods[0]["name"]:
            print(f"{repo}: {rel['tag_name']} is in the feed", file=sys.stderr)
            continue
        print(json.dumps({"repo": repo, "tag": rel["tag_name"], "file": hmods[0]["name"],
                          "published": rel["published_at"], "changelog": changelog(rel.get("body") or "")}))


def hmod_id(path):
    """A first look only: `mors-release publish-mod` checks the id it reads itself."""
    with zipfile.ZipFile(path) as z:
        names = z.namelist()
        if len(names) != len(set(names)):
            sys.exit(f"{path.name} holds a file twice: refused")
        return tomllib.loads(z.read("horizon-mod.toml").decode())["id"]


def apply(plan_file, release, allow_new):
    """Each mod id stays with the repository that brought it: a release whose .hmod names another repository's id is
    refused, and a new id goes in only when allowed (a run by hand for that one repository)."""
    feed = {m["id"]: m["repo"] for m in json.loads(INDEX.read_text())["mods"]}
    done = []
    for line in Path(plan_file).read_text().splitlines():
        p = json.loads(line)
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.check_call(["gh", "release", "download", p["tag"], "-R", p["repo"], "-p", p["file"], "-D", tmp])
            mid = hmod_id(Path(tmp) / p["file"])
            signed = INDEX.read_bytes()
            if mid in feed and feed[mid] != p["repo"]:
                if not renamed(feed[mid], p["repo"]):
                    sys.exit(f"{p['repo']} {p['tag']}: its .hmod is '{mid}', which belongs to {feed[mid]} in the feed: refused")
                move(mid, p["repo"])
                feed[mid] = p["repo"]
            if mid not in feed and not allow_new:
                sys.exit(f"{p['repo']} {p['tag']}: '{mid}' is not in the feed; add it with a run by hand for that repository")
            cmd = [release, "publish-mod", "--hmod", str(Path(tmp) / p["file"]), "--repo", p["repo"], "--tag", p["tag"],
                   "--mods-dir", "mods", "--published", p["published"], "--fallback-release", "none"]
            if p["changelog"]:
                cmd += ["--changelog", p["changelog"]]
            if allow_new:
                cmd += ["--allow-new", "yes"]
            try:
                subprocess.check_call(cmd)
            except subprocess.CalledProcessError:
                # Never leave the feed changed under its old signature (a rename is written before this).
                INDEX.write_bytes(signed)
                raise
        done.append(f"{p['repo'].split('/')[-1]} {p['tag']}")
    print(", ".join(done))


if __name__ == "__main__":
    if sys.argv[1] == "plan":
        plan(sys.argv[2] if len(sys.argv) > 2 and sys.argv[2] else None)
    else:
        apply(sys.argv[2], sys.argv[3], allow_new=os.environ.get("ALLOW_NEW") == "1")
