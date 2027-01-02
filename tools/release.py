#!/usr/bin/env python3
"""Versions, changelogs and release notes of Mors.

  tools/release.py check                   the versions agree everywhere, the changelogs are well formed
  tools/release.py bump [auto|patch|minor|major] [--launcher auto|patch|minor|none]
                                           raise Mors' version (and the launcher's when it changed since the last
                                           release) and turn each changelog's "## Unreleased" into the new version
  tools/release.py notes VERSION [--launcher VERSION] [--tag TAG]
                                           the body of the GitHub release: Download, What's new, Launcher
  tools/release.py version [--launcher]    the current version
  tools/release.py lint FILE...            check text against the release notes standard

A PR that raises the version is a release: CI rehearses the whole release on it, and release.yml publishes it once
it is on main. Release notes come only from CHANGELOG.md (the game) and launcher/CHANGES.md (the launcher).
"""
import hashlib
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CHANGELOG = ROOT / "CHANGELOG.md"
CHANGES = ROOT / "launcher" / "CHANGES.md"
REPO = "fosoaq/mors"

# Where each version is written: (file, pattern whose group 1 is the version).
MORS_PLACES = [
    ("mod/horizon-mod.toml", r'(?m)^version = "([^"]+)"'),
    ("mod/Cargo.toml", r'(?m)^version = "([^"]+)"'),
    ("mod/src/core/Cargo.toml", r'(?m)^version = "([^"]+)"'),
    ("mod/src/core/Cargo.lock", r'name = "mors-core"\nversion = "([^"]+)"'),
    ("mod/src/core/src/runtime.rs", r'pub const VERSION: &str = "([^"]+)";'),
    ("launcher/Cargo.lock", r'name = "mors-core"\nversion = "([^"]+)"'),
]
LAUNCHER_PLACES = [
    ("launcher/Cargo.toml", r'(?m)^version = "([^"]+)"'),
    ("launcher/Cargo.lock", r'name = "mors-launcher"\nversion = "([^"]+)"'),
]

# Names that never appear in anything public. Kept as hashes so this public file names none of them; a word or a
# pair of words is hashed the same way (lowercase, single spaces).
BANNED = {
    "c857d09db23e6822", "c70eca6b0f88f44d", "5d72436256ada538", "7d3194f79e645c42", "60965168ce762e94",
    "57de4cf40144bdf7", "3ea125d0bff386e6", "053ea4804ef1bb33", "ac0a3dfd6dddb209", "2f015f4765837d10",
    "b065e2e076eb2d4b", "cf6de2b076750055", "4910f51956b5942c", "b8ea7b7963a0fa7b", "32d045bf7b195864",
    "72eb2e570340a6f1", "5c784ed2704a2207",
}
HYPE = re.compile(r"\b(seamless(ly)?|blazing|revolutionary|game-?changing|groundbreaking|cutting-edge|"
                  r"from the ground up|complete (ui/ux )?redesign|zero-\w+)\b", re.I)
SUBSECTIONS = {"New", "Improved", "Fixed", "Removed"}


def fail(msg):
    print(f"release.py: {msg}", file=sys.stderr)
    sys.exit(1)


def banned_words(text):
    """The banned names in text, as found (word or two-word phrase)."""
    words = re.findall(r"[a-z0-9]+", text.lower())
    found = []
    for i, w in enumerate(words):
        for cand in (w, " ".join(words[i:i + 2])):
            if hashlib.sha256(cand.encode()).hexdigest()[:16] in BANNED:
                found.append(cand)
    return found


def read(rel):
    return (ROOT / rel).read_text(encoding="utf-8")


def found_versions(places):
    out = {}
    for rel, pat in places:
        m = re.search(pat, read(rel))
        if not m:
            fail(f"no version in {rel}")
        out[rel] = m.group(1)
    return out


def current(places):
    vs = found_versions(places)
    if len(set(vs.values())) != 1:
        fail("the versions disagree:\n" + "\n".join(f"  {k}: {v}" for k, v in vs.items()))
    return next(iter(vs.values()))


def set_version(places, new):
    for rel, pat in places:
        text = read(rel)
        m = re.search(pat, text)
        text = text[:m.start(1)] + new + text[m.end(1):]
        (ROOT / rel).write_text(text, encoding="utf-8")


def parse(v):
    m = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", v)
    if not m:
        fail(f"not a version: {v}")
    return tuple(int(x) for x in m.groups())


def raised(v, part):
    major, minor, patch = parse(v)
    if part == "major":
        return f"{major + 1}.0.0"
    if part == "minor":
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def git(*args):
    return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True, check=True).stdout.strip()


def last_tag():
    tags = git("tag", "--list", "mors-v*", "--sort=-v:refname").splitlines()
    return tags[0] if tags else None


def sections(path):
    """[(heading, body)] of the file's ## sections, in order."""
    text = path.read_text(encoding="utf-8")
    parts = re.split(r"(?m)^## (.+)\n", text)
    return [(parts[i].strip(), parts[i + 1].strip()) for i in range(1, len(parts), 2)]


def section(path, heading):
    for h, body in sections(path):
        if h == heading:
            return body
    return None


def lint(text, where, launcher=False):
    """Problems of a changelog section's text against docs' release notes standard."""
    problems = []
    items = 0
    for n, line in enumerate(text.splitlines(), 1):
        at = f"{where}:{n}"
        if line.startswith("#"):
            if launcher:
                problems.append(f"{at}: the launcher's notes are a plain list, no headings")
            elif not line.startswith("### ") or line[4:].strip() not in SUBSECTIONS:
                problems.append(f"{at}: headings are ### New, ### Improved, ### Fixed or ### Removed")
        if line.lstrip().startswith("|"):
            problems.append(f"{at}: no tables (the launcher shows paragraphs and lists only)")
        if re.match(r"\s*- ", line):
            items += 1
        bolds = re.findall(r"\*\*[^*]+\*\*", line)
        if bolds and not (len(bolds) == 1 and re.match(r"- \*\*[^*]+\*\*", line)):
            problems.append(f"{at}: bold only for the module name that opens an item")
        if "—" in line or " · " in line:
            problems.append(f"{at}: no em dash or middle dot as a separator")
        if re.search(r"[Ѐ-ӿ]", line):
            problems.append(f"{at}: release notes are English only")
        if re.search(r"[\U0001F300-\U0001FAFF☀-➿]", line):
            problems.append(f"{at}: no emoji")
        if HYPE.search(line):
            problems.append(f"{at}: plain words, not '{HYPE.search(line).group(0)}'")
        if banned_words(line):
            problems.append(f"{at}: names something that never appears in public")
        if re.search(r"\bthe owner\b|\bowner's\b", line, re.I):
            problems.append(f"{at}: nothing about the author in the third person")
    if items > 15:
        problems.append(f"{where}: {items} items; keep it to about 12")
    return problems


def check():
    mors = current(MORS_PLACES)
    launcher = current(LAUNCHER_PLACES)
    problems = []
    if section(CHANGELOG, mors) is None:
        problems.append(f"CHANGELOG.md has no ## {mors} section")
    if not section(CHANGES, launcher):
        problems.append(f"launcher/CHANGES.md has no ## {launcher} section")
    for path, is_launcher, version in ((CHANGELOG, False, mors), (CHANGES, True, launcher)):
        heads = [h for h, _ in sections(path)]
        if heads and heads[0] != "Unreleased":
            problems.append(f"{path.name}: the first section is ## Unreleased")
        # The version's own section too: a pull request that raises it has nothing under Unreleased, and
        # its notes would otherwise be read first by the release on main.
        for heading in ("Unreleased", version):
            body = section(path, heading) or ""
            problems += lint(body, f"{path.relative_to(ROOT)} ({heading})", launcher=is_launcher)
    if problems:
        fail("\n  " + "\n  ".join(problems))
    print(f"Mors {mors}, launcher {launcher}: versions agree, changelogs are well formed")


def commits_since(tag, path=None):
    args = ["log", "--format=%s", f"{tag}..HEAD"] if tag else ["log", "--format=%s"]
    if path:
        args += ["--", path]
    return git(*args).splitlines()


def bump(args):
    part = "auto"
    lpart = "auto"
    rest = list(args)
    while rest:
        a = rest.pop(0)
        if a == "--launcher":
            lpart = rest.pop(0)
        elif a in ("auto", "patch", "minor", "major"):
            part = a
        else:
            fail(f"unknown argument {a}")
    mors, launcher = current(MORS_PLACES), current(LAUNCHER_PLACES)
    tag = last_tag()
    game_notes = section(CHANGELOG, "Unreleased") or ""
    launcher_notes = section(CHANGES, "Unreleased") or ""
    if tag and parse(mors) > parse(tag.removeprefix("mors-v")):
        fail(f"{mors} is already above the last release ({tag}): this branch raised it; to redo, reset the "
             "version files to main's first")
    if part == "auto":
        part = "minor" if any(re.match(r"feat(\(|!|:)", s) for s in commits_since(tag)) else "patch"
    if lpart == "auto":
        # The launcher counts as changed when anything but its changelog did.
        changed = (any(f != "launcher/CHANGES.md" for f in git("diff", "--name-only", f"{tag}..HEAD", "--", "launcher").splitlines())
                   if tag else True)
        if not changed and not launcher_notes:
            lpart = "none"
        else:
            lpart = "minor" if any(re.match(r"feat\(launcher\)", s) for s in commits_since(tag, "launcher")) else "patch"
    if lpart != "none" and not launcher_notes:
        fail("the launcher changed: write its lines under ## Unreleased in launcher/CHANGES.md first")
    if lpart == "none" and launcher_notes:
        fail("launcher/CHANGES.md has Unreleased lines: raise the launcher too (--launcher patch)")
    if not game_notes and not launcher_notes:
        fail("nothing to release: CHANGELOG.md and launcher/CHANGES.md have no Unreleased lines")
    new = raised(mors, part)
    set_version(MORS_PLACES, new)
    text = CHANGELOG.read_text(encoding="utf-8")
    if not game_notes:
        game_notes = f"A fix in the launcher; the game is the same as in {mors}."
    text = re.sub(r"(?ms)^## Unreleased\n.*?(?=^## |\Z)", lambda _: f"## Unreleased\n\n## {new}\n\n{game_notes}\n\n", text, count=1)
    CHANGELOG.write_text(text, encoding="utf-8")
    lnew = launcher
    if lpart != "none":
        lnew = raised(launcher, lpart)
        set_version(LAUNCHER_PLACES, lnew)
        text = CHANGES.read_text(encoding="utf-8")
        text = re.sub(r"(?ms)^## Unreleased\n.*?(?=^## |\Z)", lambda _: f"## Unreleased\n\n## {lnew}\n\n{launcher_notes}\n\n", text, count=1)
        CHANGES.write_text(text, encoding="utf-8")
    check()
    print(f"Mors {mors} -> {new} ({part})" + (f", launcher {launcher} -> {lnew} ({lpart})" if lnew != launcher else ""))


DOWNLOAD = """## Download

You only need the **launcher**. It downloads the client itself and keeps both up to date.

| Your computer | File |
| --- | --- |
| Mac with Apple silicon (M1 or newer), macOS 13 or newer | [**`Mors-macOS-arm64.dmg`**](https://github.com/{repo}/releases/download/{tag}/Mors-macOS-arm64.dmg) |
| Windows, 64-bit | [**`Mors-Windows-x64.zip`**](https://github.com/{repo}/releases/download/{tag}/Mors-Windows-x64.zip) |
| Linux, 64-bit, glibc 2.39 or newer | [**`Mors-Linux-x64.tar.gz`**](https://github.com/{repo}/releases/download/{tag}/Mors-Linux-x64.tar.gz) |

There is no build for Intel Macs. The other files on this release are used by the launcher; “Source code” is added by GitHub and is not an app.
"""


def notes(args):
    version, launcher, tag = None, None, None
    rest = list(args)
    while rest:
        a = rest.pop(0)
        if a == "--launcher":
            launcher = rest.pop(0)
        elif a == "--tag":
            tag = rest.pop(0)
        elif version is None:
            version = a
        else:
            fail(f"unknown argument {a}")
    if not version:
        fail("notes VERSION [--launcher VERSION] [--tag TAG]")
    tag = tag or f"mors-v{version}"
    game = section(CHANGELOG, version)
    if not game:
        fail(f"CHANGELOG.md has no ## {version} section")
    problems = lint(game, f"CHANGELOG.md ({version})")
    mc = re.search(r'(?m)^game = "([^"]+)"', read("mod/horizon-mod.toml"))
    out = [DOWNLOAD.format(repo=REPO, tag=tag), f"## What's new in {version}\n\n{game}\n"]
    if launcher:
        body = section(CHANGES, launcher)
        if not body:
            fail(f"launcher/CHANGES.md has no ## {launcher} section")
        problems += lint(body, f"launcher/CHANGES.md ({launcher})", launcher=True)
        out.append(f"## Launcher {launcher}\n\n{body}\n")
    if mc:
        out.append(f"<!-- mors-game: {mc.group(1)} -->\n")
    if problems:
        fail("\n  " + "\n  ".join(problems))
    print("\n".join(out), end="")


def main():
    if len(sys.argv) < 2:
        print(__doc__.strip())
        sys.exit(2)
    cmd, args = sys.argv[1], sys.argv[2:]
    if cmd == "check":
        check()
    elif cmd == "bump":
        bump(args)
    elif cmd == "notes":
        notes(args)
    elif cmd == "version":
        print(current(LAUNCHER_PLACES if "--launcher" in args else MORS_PLACES))
    elif cmd == "lint":
        problems = []
        for f in args:
            problems += lint(Path(f).read_text(encoding="utf-8"), f)
        if problems:
            fail("\n  " + "\n  ".join(problems))
    else:
        print(__doc__.strip())
        sys.exit(2)


if __name__ == "__main__":
    main()
