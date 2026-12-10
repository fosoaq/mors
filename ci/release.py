"""Small helpers of the GitLab CI scripts, so the runners need no jq, zip or unzip.

  release.py assets FILE...                       name, size and sha256 of each file (JSON list)
  release.py merge OUT LIST.json...               the lists as one {"assets": [...]}, later names win
  release.py releases CURRENT TAG NOTES ASSETS OUT  releases.json with TAG first (as GitHub lists it)
  release.py has-mod NATIVE_MODS_JSON ID          exit 1 unless the build holds the mod
  release.py unzip ZIP DIR
  release.py zip ZIP FILE...                      each file at the archive's top
  release.py launcher-in RELEASES PLATFORM        the newest release's launcher archive for PLATFORM
"""
import hashlib
import json
import sys
import time
import zipfile
from pathlib import Path


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def assets(files):
    out = []
    for f in map(Path, files):
        if not f.is_file():
            sys.exit(f"not a file: {f}")
        out.append({"name": f.name, "size": f.stat().st_size, "digest": "sha256:" + sha256(f)})
    if not out:
        sys.exit("no asset files given")
    json.dump(out, sys.stdout, indent=1)
    print()


def merge(out, lists):
    by_name = {}
    for p in lists:
        path = Path(p)
        if not path.is_file():
            continue
        data = json.loads(path.read_text())
        for a in data.get("assets", data) if isinstance(data, dict) else data:
            by_name[a["name"]] = a
    Path(out).write_text(json.dumps({"assets": sorted(by_name.values(), key=lambda a: a["name"])}, indent=1) + "\n")


def version_key(tag: str):
    return [int(p) if p.isdigit() else 0 for p in tag.removeprefix("mors-v").split(".")]


def releases(current, tag, notes, assets_json, out):
    try:
        listed = json.loads(Path(current).read_text())
        if not isinstance(listed, list):
            listed = []
    except (OSError, ValueError):
        listed = []
    body = Path(notes).read_text() if Path(notes).is_file() else ""
    files = json.loads(Path(assets_json).read_text())["assets"]
    entry = {
        "tag_name": tag,
        "body": body,
        "published_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "prerelease": False,
        "draft": False,
        "assets": [{"name": a["name"], "size": a["size"]} for a in files],
    }
    listed = [r for r in listed if r.get("tag_name") != tag] + [entry]
    listed.sort(key=lambda r: version_key(r.get("tag_name", "")), reverse=True)
    Path(out).write_text(json.dumps(listed[:50], indent=1, ensure_ascii=False) + "\n")


def has_mod(native_mods, mod_id):
    mods = json.loads(Path(native_mods).read_text()).get("mods", [])
    sys.exit(0 if any(m.get("id") == mod_id for m in mods) else 1)


def unzip(archive, dest):
    with zipfile.ZipFile(archive) as z:
        z.extractall(dest)


def make_zip(archive, files):
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
        for f in map(Path, files):
            z.write(f, f.name)


def launcher_in(releases_json, platform):
    """`<tag> <file>` of the newest release that carries a launcher archive for `platform`."""
    for r in json.loads(Path(releases_json).read_text()):
        for a in r.get("assets", []):
            name = a["name"]
            if name.startswith("mors-launcher-") and (
                name.endswith(f"-{platform}.tar.gz") or name.endswith(f"-{platform}.zip")
            ):
                print(r["tag_name"], name)
                return
    sys.exit(f"no release on GitLab has a launcher for {platform}")


def main(argv):
    cmd, args = argv[1], argv[2:]
    if cmd == "assets":
        assets(args)
    elif cmd == "merge":
        merge(args[0], args[1:])
    elif cmd == "releases":
        releases(*args)
    elif cmd == "has-mod":
        has_mod(*args)
    elif cmd == "unzip":
        unzip(*args)
    elif cmd == "zip":
        make_zip(args[0], args[1:])
    elif cmd == "launcher-in":
        launcher_in(*args)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv)
