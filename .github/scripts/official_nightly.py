#!/usr/bin/env python3
"""Keeps the game base's official label (.github/official-build.txt) at the newest official Horizon Nightly.

A Horizon client names its build to a Horizon server (`horizon:build`). The base is built with the label of an
official Nightly of the pin's Minecraft version, so Mors looks like the biggest crowd of real players. When
Horizon publishes a newer Nightly the players move to it, and the label has to follow, but only while the
Nightly's network code is the code the pin has: otherwise the label would name a build that negotiates
differently.

  official_nightly.py check [--pretend "DATE SHA40"] [--min-age HOURS] [--body FILE]
      the newest Nightly of the pin's Minecraft version against the label, and (when it is newer) a source diff
      of everything the handshake is made of between its commit and the pin's upstream commit. Prints the
      verdict as JSON and a summary for the job (GITHUB_STEP_SUMMARY, GITHUB_OUTPUT). Exit 0: nothing to do or a
      label that can move; exit 1: the label can't move, or the answer is unknown (the run fails, so it is seen).
  official_nightly.py label --date DATE --short SHA7
      writes the label and a line in the changelog for players
  official_nightly.py settle DIR
      adds the checksums of the kept bases of the label that DIR (a checkout) names to its .github/deps.sha256
  official_nightly.py verify PR MAIN INFO AUTHOR
      PR (a checkout of a label pull request) is exactly what this script and tools/release.py make of MAIN
  official_nightly.py bases DIR
      the names of the bases the label needs

Standard library only. The text it reads from GitHub is data: it is checked by pattern before it is used.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.request
from datetime import datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HORIZON = "horizon-rust/horizon"
OURS = os.environ.get("GITHUB_REPOSITORY", "fosoaq/mors")
SRC = "crates/horizon-client/src"
# A Nightly's release title: "Nightly 2026-12-20 · c666da0" (the launcher names the version from it).
TITLE = re.compile(r"^Nightly (\d{4}-\d{2}-\d{2}) \u00b7 ([0-9a-f]{7})$")
FULL = re.compile(r"^[0-9a-f]{40}$")

# What the handshake is made of: the Horizon protocol crate (protocol version, ids, the payload negotiation, the
# mod list, the configuration packets), the client's negotiation (net.rs: brand, build, payloads, mod list,
# known packs in net/) and the modules that add to it (raw payloads, the build check, datapacks, content
# identity, menu extras, viewed levels, data maps), the payload transport of the mods. A difference in any of
# them means the label would name a build whose negotiation is not ours.
WATCHED = [
    "crates/horizon-protocol",
    f"{SRC}/net.rs",
    f"{SRC}/net",
    f"{SRC}/raw_payloads.rs",
    f"{SRC}/raw_payloads",
    f"{SRC}/build_mismatch.rs",
    f"{SRC}/datapack_net.rs",
    f"{SRC}/content_identity.rs",
    f"{SRC}/menu_extra_net.rs",
    f"{SRC}/viewed_levels_net.rs",
    f"{SRC}/data_maps_net.rs",
    f"{SRC}/lan/menu_extra_rev.rs",
    f"{SRC}/lan/viewed_levels/capability.rs",
    f"{SRC}/game/modding/payload_transport.rs",
    f"{SRC}/game/modding/payload_transport",
    f"{SRC}/game/modding/typed_payloads.rs",
]
# Tests, benchmarks and probes never reach the wire.
IGNORED = [
    ":(exclude,glob)**/*tests.rs",
    ":(exclude,glob)**/tests/**",
    ":(exclude,glob)**/test_support.rs",
    ":(exclude,glob)crates/horizon-protocol/examples/**",
    ":(exclude,glob)crates/horizon-protocol/benches/**",
]
# The fork's patches may touch these watched files: they are the ones compared with an official client on the wire.
# A patch in any other watched file would change the negotiation, and the label would lie about it.
PATCHED_AND_VERIFIED = {
    f"{SRC}/net.rs",
    f"{SRC}/net/queued_writer.rs",
    f"{SRC}/net/play_loop.rs",
    f"{SRC}/net/reason.rs",
}


# The files a label pull request changes, and nothing else.
LABEL_FILES = {
    ".github/official-build.txt", ".github/deps.sha256", "CHANGELOG.md", "mod/horizon-mod.toml", "mod/Cargo.toml",
    "mod/src/core/Cargo.toml", "mod/src/core/Cargo.lock", "mod/src/core/src/runtime.rs", "launcher/Cargo.lock",
}


def read_label(root):
    text = (root / ".github/official-build.txt").read_text()
    version = re.search(r"(?m)^version=(.+)$", text)
    nightly = re.search(r"(?m)^nightly=(\d{4}-\d{2}-\d{2}) ([0-9a-f]{7})$", text)
    if not version or not nightly:
        sys.exit("official-build.txt has no label")
    return version.group(1), nightly.group(1), nightly.group(2)


def pin(root):
    toml = (root / "mod/horizon-mod.toml").read_text()
    horizon = re.search(r'(?m)^horizon = "([0-9a-f]{40})"', toml)
    game = re.search(r'(?m)^game = "([0-9.]+)"', toml)
    if not horizon or not game:
        sys.exit("horizon-mod.toml has no pin or no game version")
    return horizon.group(1), game.group(1)


def upstream(root):
    found = sorted((root / "horizon-patches").glob("*/UPSTREAM"))
    if len(found) != 1:
        sys.exit("expected one horizon-patches/<short>/UPSTREAM")
    sha = found[0].read_text().strip()
    if not FULL.match(sha):
        sys.exit("UPSTREAM is not a commit")
    return sha, found[0].parent


# ---- GitHub ------------------------------------------------------------------------------------------------

def fetch(url, api=False):
    request = urllib.request.Request(url, headers={"User-Agent": "mors-ci", "Accept": "application/vnd.github+json"})
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if api and token and url.startswith("https://api.github.com/"):
        request.add_header("Authorization", f"Bearer {token}")
    return urllib.request.urlopen(request, timeout=120)


def get_json(url):
    with fetch(url, api=True) as response:
        return json.load(response)


def releases():
    return get_json(f"https://api.github.com/repos/{HORIZON}/releases?per_page=100")


def build_info(release):
    """What a Nightly's sdk.json says about its build (full commit, game version), or None while it has none."""
    for asset in release.get("assets", []):
        if asset.get("name") == "sdk.json":
            with fetch(asset["browser_download_url"]) as response:
                build = json.load(response).get("build", {})
            commit, game = str(build.get("commit", "")), str(build.get("game", ""))
            return {"commit": commit, "game": game} if FULL.match(commit) else None
    return None


def newest_nightly(game, pretend=None, look=12):
    """(the newest Nightly for `game`, the Nightlies seen), each {date, short, full, published, game, note}."""
    if pretend:
        date, full = pretend
        return {"date": date, "short": full[:7], "full": full, "published": None, "game": game}, []
    seen, found, listed = [], None, []
    for release in releases():
        match = TITLE.match(str(release.get("name", "")))
        if release.get("draft") or not match:
            continue
        listed.append((str(release.get("published_at") or ""), release, match))
    listed.sort(key=lambda item: item[0], reverse=True)
    for published, release, match in listed[:look]:
        info = build_info(release)
        entry = {"date": match.group(1), "short": match.group(2), "published": published, "full": None, "game": None}
        if info is None or not info["commit"].startswith(match.group(2)):
            entry["note"] = "no sdk.json yet"
        else:
            entry.update(full=info["commit"], game=info["game"])
            if info["game"] != game:
                entry["note"] = f"Minecraft {info['game']}"
            elif found is None:
                found = entry
        seen.append(entry)
        if found:
            break
    return found, seen


def nightly_of(date, short, game):
    """The Nightly `date short` as Horizon publishes it for `game` ({date, short, full, ...}), or None."""
    for release in releases():
        match = TITLE.match(str(release.get("name", "")))
        if release.get("draft") or not match or (match.group(1), match.group(2)) != (date, short):
            continue
        info = build_info(release)
        if info and info["game"] == game and info["commit"].startswith(short):
            return {"date": date, "short": short, "full": info["commit"]}
    return None


# ---- the gate ---------------------------------------------------------------------------------------------

def git(*args, cwd=None):
    env = dict(os.environ, GIT_TERMINAL_PROMPT="0")
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, check=True, env=env).stdout


def handshake_diff(ours, theirs):
    """The watched files that differ between two commits of Horizon (names with their status), by their trees."""
    scratch = tempfile.mkdtemp(prefix="horizon-", dir=os.environ.get("RUNNER_TEMP") or None)
    git("init", "-q", scratch)
    for sha in (ours, theirs):
        git("fetch", "-q", "--depth", "1", f"https://github.com/{HORIZON}", sha, cwd=scratch)
    out = git("diff", "--no-renames", "--name-status", ours, theirs, "--", *WATCHED, *IGNORED, cwd=scratch)
    return [line.replace("\t", " ") for line in out.splitlines() if line]


def watched(path):
    """Is `path` one of the watched ones (a file named, or in a folder named), and not a test."""
    inside = any(path == w or path.startswith(w + "/") for w in WATCHED)
    test = re.search(r"(tests\.rs$|/tests/|/test_support\.rs$|^crates/horizon-protocol/(examples|benches)/)", path)
    return inside and not test


def patched_watched(patches):
    """The watched files the fork's patches change."""
    files = set()
    for patch in sorted(Path(patches).glob("*.patch")):
        for line in patch.read_text(errors="replace").splitlines():
            m = re.match(r"diff --git a/(\S+) b/\S+$", line)
            if m and watched(m.group(1)):
                files.add(m.group(1))
    return sorted(files)


# ---- check ------------------------------------------------------------------------------------------------

def check(root, pretend=None, min_age=6.0, now=None):
    now = now or datetime.now(timezone.utc)
    horizon, game = pin(root)
    base, patches = upstream(root)
    _, label_date, label_short = read_label(root)
    result = {
        "state": "unknown", "game": game, "label": f"{label_date} {label_short}", "upstream": base,
        "reasons": [], "differs": [], "seen": [],
    }
    try:
        newest, seen = newest_nightly(game, pretend)
    except Exception as error:  # the network: the run must fail loudly, not look like "nothing new"
        result["reasons"].append(f"the list of Horizon's Nightlies could not be read: {error}")
        return result
    result["seen"] = seen
    if newest is None:
        result["reasons"].append(f"none of the newest Nightlies is for Minecraft {game}")
        return result
    result.update(date=newest["date"], short=newest["short"], full=newest["full"], published=newest["published"])
    if newest["short"] == label_short:
        result["state"] = "current"
        return result
    if newest["published"]:
        age = now - datetime.fromisoformat(newest["published"].replace("Z", "+00:00"))
        if age < timedelta(hours=min_age):
            result["state"] = "waiting"
            result["reasons"].append(
                f"Nightly {newest['date']} ({newest['short']}) is {age.total_seconds() / 3600:.1f} h old; "
                f"the label waits {min_age:g} h, so a second build of the day is not chased"
            )
            return result
    try:
        found = patched_watched(patches)
        stray = [f for f in found if f not in PATCHED_AND_VERIFIED]
        if stray:
            result["state"] = "blocked"
            result["reasons"].append(
                "the fork's patches change handshake files that were not compared with an official client: "
                + ", ".join(stray)
            )
            return result
        result["patched"] = found
        result["differs"] = handshake_diff(base, newest["full"])
    except subprocess.CalledProcessError as error:
        result["reasons"].append(f"git failed: {error.stderr.strip()[:300]}")
        return result
    if result["differs"]:
        result["state"] = "blocked"
        result["reasons"].append(
            f"Nightly {newest['date']} ({newest['short']}) changes the code the handshake is made of: "
            "a label naming it would not be true to what Mors negotiates. Compare Mors with an official client of "
            "that build on the wire, then either bring the pin's code to it or keep the label."
        )
    else:
        result["state"] = "move"
    return result


def summary(result):
    state = result["state"]
    title = {
        "current": "The label is the newest official Nightly",
        "waiting": "A newer Nightly is too fresh to follow yet",
        "move": "The label can move to the newest official Nightly",
        "blocked": "The label can NOT move: the handshake code differs",
        "unknown": "Could not tell which Nightly is the newest",
    }[state]
    lines = [f"## {title}", ""]
    lines.append(f"- Label now: `{result['label']}`; Minecraft {result['game']}")
    if result.get("date"):
        lines.append(f"- Newest official Nightly for it: `{result['date']} {result['short']}` ({result.get('full')})")
    for reason in result["reasons"]:
        lines.append(f"- {reason}")
    if state in ("move", "blocked"):
        lines.append(f"- Compared with the pin's upstream commit `{result['upstream'][:10]}`: "
                     f"{len(result['differs'])} differing handshake file(s); the fork's patches touch "
                     f"{', '.join(result.get('patched', [])) or 'none'} of them")
    if result["differs"]:
        lines += ["", "```"] + result["differs"][:40] + ["```"]
    if result["seen"]:
        lines += ["", "| Nightly | Minecraft | |", "|---|---|---|"]
        for s in result["seen"]:
            lines.append(f"| `{s['date']} {s['short']}` | {s.get('game') or '?'} | {s.get('note', '')} |")
    return "\n".join(lines) + "\n"


def body(result):
    """The pull request text for a label that can move (public: the project's own words)."""
    checked = (
        f"The code the handshake is made of (the protocol crate, the client's negotiation in `net.rs` and the modules "
        f"it lists, the mod payload transport: {len(WATCHED)} paths, without tests) is identical in Nightly "
        f"{result['date']} ({result['short']}) and in the pin's upstream commit `{result['upstream'][:10]}`."
    )
    return (
        f"The newest official Horizon Nightly for Minecraft {result['game']} is `Nightly {result['date']} \u00b7 "
        f"{result['short']}`. Players move to it as the launcher updates them, so the build Mors names to a Horizon "
        f"server moves to it too (`.github/official-build.txt`, now `{result['date']} {result['short']}`).\n\n"
        f"What was checked:\n- {checked}\n"
        f"- The fork's patches change handshake files only in `net.rs`, `net/queued_writer.rs` and `net/play_loop.rs`, which were "
        f"compared with an official client on the wire.\n\n"
        f"How it is tested: CI builds the game base under the new label (named after the Nightly's commit) on all "
        f"three systems and rehearses the release.\n\n"
        f"Left out: a capture against a running official client of that Nightly, which needs the game's files "
        f"and so is not done here.\n\n"
        f"The checksums of the new bases go into `.github/deps.sha256` once the bases exist, and the pull request "
        f"merges itself after that, which releases it.\n"
    )


# ---- the label --------------------------------------------------------------------------------------------

def write_label(root, date, short):
    path = root / ".github/official-build.txt"
    text = path.read_text()
    text = re.sub(r"(?m)^version=.*$", f"version=nightly-{date}", text)
    text = re.sub(r"(?m)^nightly=.*$", f"nightly={date} {short}", text)
    path.write_text(text)
    line = (f"- **Server Spoof**: a Horizon server is now told the name of the newest official Horizon build, "
            f"Nightly {date}, as an official client updated to it does.")
    changelog = root / "CHANGELOG.md"
    text = changelog.read_text()
    m = re.search(r"(?ms)^## Unreleased\n(.*?)(?=^## |\Z)", text)
    if not m:
        sys.exit("CHANGELOG.md has no ## Unreleased")
    unreleased = m.group(1)
    if re.search(r"(?m)^### Improved$", unreleased):
        new = re.sub(r"(?m)^### Improved\n", f"### Improved\n{line}\n", unreleased, count=1)
    else:
        new = "\n" + unreleased.strip("\n") + ("\n\n" if unreleased.strip() else "") + f"### Improved\n{line}\n\n"
    changelog.write_text(text[:m.start(1)] + new + text[m.end(1):])


# ---- the bases --------------------------------------------------------------------------------------------

def base_names(root):
    horizon, _ = pin(root)
    _, _, short = read_label(root)
    platforms = [p["platform"] for p in json.loads((root / ".github/game-platforms.json").read_text())]
    return [f"base-{horizon[:7]}-{short}-{p}.tar.gz" for p in platforms]


def deps_assets():
    names, page = {}, 1
    release_id = get_json(f"https://api.github.com/repos/{OURS}/releases/tags/deps")["id"]
    while True:
        chunk = get_json(f"https://api.github.com/repos/{OURS}/releases/{release_id}/assets?per_page=100&page={page}")
        # Only what CI itself uploaded counts: a file somebody put there by hand never gets a checksum from here.
        names.update({a["name"]: a["browser_download_url"] for a in chunk
                      if a.get("state") == "uploaded" and (a.get("uploader") or {}).get("login") == "github-actions[bot]"})
        if len(chunk) < 100:
            return names
        page += 1


def sha256_of(url):
    digest = hashlib.sha256()
    with fetch(url) as response:
        while block := response.read(1 << 20):
            digest.update(block)
    return digest.hexdigest()


def settle(root, kept=None, digest=sha256_of):
    """Add the checksum of each base of the label that is kept in `deps` and not yet listed. Returns
    (added, missing): the lines written and the bases that are not built yet."""
    listing = root / ".github/deps.sha256"
    lines = listing.read_text().splitlines()
    kept = deps_assets() if kept is None else kept
    added, missing = [], []
    for name in base_names(root):
        listed = [l.split("  ", 1)[0] for l in lines if l.endswith("  " + name)]
        if listed:
            continue
        if name not in kept:
            missing.append(name)
            continue
        line = f"{digest(kept[name])}  {name}"
        lines.append(line)
        added.append(line)
    if added:
        listing.write_text("\n".join(lines) + "\n")
    return added, missing


# ---- is it the workflow's own pull request ---------------------------------------------------------------------

def verify(pr, main, info, expect_author, kept=None, hash_of=None):
    """Why the pull request in `pr` (a checkout of its head `info['headRefOid']`) is not exactly what this workflow
    makes from `main` (a checkout of main, with its tags), or None when it is. Only such a pull request is changed or
    set to merge itself: whoever else can push to a branch of this name, what merges is what the scripts of main make."""
    hash_of = hash_of or sha256_of
    if (info.get("author") or {}).get("login") != expect_author:
        return f"it was not opened by {expect_author}"
    if info.get("baseRefName") != "main":
        return "it does not merge into main"
    changed = {f["path"] for f in info.get("files", [])}
    if not changed:
        return "it changes no file"
    if changed - LABEL_FILES:
        return "it changes other files: " + ", ".join(sorted(changed - LABEL_FILES))
    _, date, short = read_label(pr)
    if info.get("headRefName") != f"ci/official-label-{short}":
        return "its branch is not named after its label"
    # The label is the PR's own claim: it must be a real Nightly of the pin's game whose handshake code is the pin's.
    _, game = pin(main)
    base, patches = upstream(main)
    nightly = nightly_of(date, short, game)
    if nightly is None:
        return f"Nightly {date} {short} for Minecraft {game} is not in Horizon's releases"
    if handshake_diff(base, nightly["full"]) or set(patched_watched(patches)) - PATCHED_AND_VERIFIED:
        return "the handshake code of that Nightly is not the pin's"
    scratch = Path(tempfile.mkdtemp(prefix="expected-", dir=os.environ.get("RUNNER_TEMP") or None)) / "main"
    git("worktree", "add", "-q", "--detach", str(scratch), "HEAD", cwd=main)
    write_label(scratch, date, short)
    done = subprocess.run([sys.executable, "-I", "tools/release.py", "bump", "auto"], cwd=scratch, capture_output=True, text=True)
    if done.returncode:
        return f"main's own bump does not run: {done.stderr.strip()[-200:]}"
    for name in sorted(LABEL_FILES - {".github/deps.sha256"}):
        if (pr / name).read_bytes() != (scratch / name).read_bytes():
            return f"{name} is not what main makes of this label"
    # The checksums: main's lines, and for the bases of this label only the lines the workflow adds.
    have = (main / ".github/deps.sha256").read_text().splitlines()
    got = (pr / ".github/deps.sha256").read_text().splitlines()
    wanted = set(base_names(pr))
    extra = [l for l in got if l not in have]
    bad = [l for l in extra if not (re.fullmatch(r"[0-9a-f]{64}  \S+", l) and l.split("  ", 1)[1] in wanted)]
    names = [l.split("  ", 1)[1] for l in extra if "  " in l]
    if bad or len(names) != len(set(names)) or [l for l in have if l not in got]:
        return "deps.sha256 is not main's plus the checksums of this label's bases"
    # Each added checksum is the one of the file CI kept, not a claim of the pull request.
    kept = deps_assets() if kept is None else kept
    for line in extra:
        digest, name = line.split("  ", 1)
        if name not in kept or hash_of(kept[name]) != digest:
            return f"the checksum of {name} is not the one of the file CI kept"
    return None


# ---- commands ---------------------------------------------------------------------------------------------

def output(**values):
    path = os.environ.get("GITHUB_OUTPUT")
    if not path:
        return
    with open(path, "a") as out:
        for key, value in values.items():
            value = str(value or "")
            assert re.fullmatch(r"[0-9a-z -]*", value), f"{key} is not plain: {value!r}"
            out.write(f"{key}={value}\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check")
    c.add_argument("--pretend", help='"DATE SHA40": treat this as the newest Nightly (a test of the gate)')
    c.add_argument("--min-age", type=float, default=6.0)
    c.add_argument("--body", help="write the pull request text here when the label can move")
    c.add_argument("--root", default=str(ROOT))
    lab = sub.add_parser("label")
    lab.add_argument("--date", required=True)
    lab.add_argument("--short", required=True)
    lab.add_argument("--root", default=str(ROOT))
    v = sub.add_parser("verify")
    v.add_argument("root", metavar="pr")
    v.add_argument("main")
    v.add_argument("info", help="`gh pr view --json author,files,headRefOid` of the pull request")
    v.add_argument("author", help="who opens the workflow's pull requests")
    for name in ("settle", "bases"):
        s = sub.add_parser(name)
        s.add_argument("root")
    args = parser.parse_args()

    if args.cmd == "check":
        pretend = None
        if args.pretend:
            m = re.fullmatch(r"(\d{4}-\d{2}-\d{2}) ([0-9a-f]{40})", args.pretend)
            if not m:
                sys.exit('--pretend takes "YYYY-MM-DD <40 hex>"')
            pretend = (m.group(1), m.group(2))
        result = check(Path(args.root), pretend, args.min_age)
        text = summary(result)
        print(json.dumps(result, indent=2))
        if os.environ.get("GITHUB_STEP_SUMMARY"):
            with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as out:
                out.write(text)
        output(state=result["state"], date=result.get("date"), short=result.get("short"), full=result.get("full"))
        for reason in result["reasons"]:
            if result["state"] in ("blocked", "unknown"):
                print(f"::error::{reason}")
        if result["state"] == "move" and args.body:
            Path(args.body).write_text(body(result))
        sys.exit(1 if result["state"] in ("blocked", "unknown") else 0)
    root = Path(args.root)
    if args.cmd == "label":
        if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", args.date) or not re.fullmatch(r"[0-9a-f]{7}", args.short):
            sys.exit("a date and a 7 character commit")
        write_label(root, args.date, args.short)
    elif args.cmd == "verify":
        why = verify(root, Path(args.main).resolve(), json.loads(Path(args.info).read_text()), args.author)
        if why:
            print(f"not the workflow's own: {why}")
            sys.exit(1)
        print("the workflow's own")
    elif args.cmd == "bases":
        print("\n".join(base_names(root)))
    elif args.cmd == "settle":
        added, missing = settle(root)
        print(json.dumps({"added": added, "missing": missing}, indent=2))
        output(added=len(added), missing=len(missing))


if __name__ == "__main__":
    main()
