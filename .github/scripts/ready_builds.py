#!/usr/bin/env python3
"""The first-party mods' ready builds: what build-game.yml needs besides Horizon's launcher program.

  ready_builds.py fetch INDEX DIR      downloads each native mod of the signed feed (INDEX, mods/index.json) from its
                                       release into DIR, checked against the feed's size and SHA-256, and writes
                                       DIR/ready.json (id, version, sha256, file of each)
  ready_builds.py sets DIR/ready.json  the sets of mods to build, one line each: ids joined by commas, every
                                       non-empty combination (a player may turn any of them on)
  ready_builds.py stage DIR IDS PIN MIXINS STAGE
                                       unpacks the mods IDS (comma separated) of DIR into STAGE/<id>, pinned to the
                                       game commit PIN and the mixins tool MIXINS, as Mors and Baritone are
  ready_builds.py mods DIR/ready.json IDS
                                       IDS as `mors-release prebuilt-pack --mods` wants them: id:version:sha256,...

Reads GitHub with `gh` (GH_TOKEN)."""
import hashlib
import itertools
import json
import re
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

# Every combination is a build per system: more mods than this need a decision, not a silent 2^n.
MOST = 3


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def manifest_of(hmod):
    with zipfile.ZipFile(hmod) as z:
        return tomllib.loads(z.read("horizon-mod.toml").decode())


def fetch(index, out):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    ready = []
    for m in json.loads(Path(index).read_text())["mods"]:
        path = out / m["file"]
        subprocess.check_call(
            ["gh", "release", "download", m["tag"], "-R", m["repo"], "-p", m["file"], "-D", str(out), "--clobber"]
        )
        if path.stat().st_size != m["size"] or sha256(path) != m["sha256"]:
            sys.exit(f"{m['file']} is not the file the signed feed names")
        info = manifest_of(path)
        if info.get("id") != m["id"] or info.get("version") != m["version"]:
            sys.exit(f"{m['file']} is not {m['id']} {m['version']}")
        # A content or WebAssembly mod needs no build.
        if "native" in info:
            ready.append({"id": m["id"], "version": m["version"], "sha256": m["sha256"], "file": m["file"]})
    if len(ready) > MOST:
        sys.exit(f"{len(ready)} native mods in the feed: every combination is a build, raise MOST on purpose")
    (out / "ready.json").write_text(json.dumps(ready))
    return ready


def sets(ready):
    ids = sorted(m["id"] for m in ready)
    return [",".join(c) for n in range(1, len(ids) + 1) for c in itertools.combinations(ids, n)]


def repin(text, pin, mixins):
    """The manifest with its `[native]` horizon and mixins set, nothing else touched."""
    section, lines = "", []
    for line in text.splitlines(keepends=True):
        t = line.strip()
        if t.startswith("["):
            section = t.strip("[]").strip()
        elif section == "native":
            key = t.split("=")[0].strip() if "=" in t else ""
            if key in ("horizon", "mixins"):
                value = pin if key == "horizon" else mixins
                line = f'{key} = "{value}"' + ("\r\n" if line.endswith("\r\n") else "\n" if line.endswith("\n") else "")
        lines.append(line)
    return "".join(lines)


def stage(directory, ids, pin, mixins, into):
    ready = {m["id"]: m for m in json.loads((Path(directory) / "ready.json").read_text())}
    for mod_id in ids.split(","):
        if not re.fullmatch(r"[a-z0-9_-]+", mod_id) or mod_id not in ready:
            sys.exit(f"no native mod {mod_id!r}")
        target = Path(into) / mod_id
        with zipfile.ZipFile(Path(directory) / ready[mod_id]["file"]) as z:
            for name in z.namelist():
                parts = Path(name).parts
                if Path(name).is_absolute() or ".." in parts:
                    sys.exit(f"{ready[mod_id]['file']} holds the path {name}")
            z.extractall(target)
        manifest = target / "horizon-mod.toml"
        manifest.write_text(repin(manifest.read_text(), pin, mixins))


def mods_arg(ready, ids):
    by = {m["id"]: m for m in ready}
    return ",".join(f"{i}:{by[i]['version']}:{by[i]['sha256']}" for i in ids.split(","))


def main(argv):
    # Bash reads what is printed: no carriage returns on Windows.
    sys.stdout.reconfigure(newline="\n")
    match argv:
        case ["fetch", index, out]:
            fetch(index, out)
        case ["sets", ready]:
            print("\n".join(sets(json.loads(Path(ready).read_text()))))
        case ["stage", directory, ids, pin, mixins, into]:
            stage(directory, ids, pin, mixins, into)
        case ["mods", ready, ids]:
            print(mods_arg(json.loads(Path(ready).read_text()), ids))
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
