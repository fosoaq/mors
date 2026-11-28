"""What Horizon's launcher (`native-build`) would fetch from horizon-rust on GitHub, which 404s while
that organization is flagged, put into its data folder from the CI's own checkout, and the mark of
a prepared base (CI has no Minecraft files; the mod's build never reads them, and mors-release
leaves `.local` out of the package).

Usage: native_inputs.py LAUNCHER_HOME BASE CHECKOUT MIXINS_REV MIXINS_DATE

- versions/BASE/.local/horizon-client/<game>/horizon-resources.json: `backend::ready` asks for it;
- native/source/<pin>/: the pin's source for `[[native.mixin]]` builds (the commit's own bytes, links
  left out, `.horizon-revision` = the pin), as `native_mods::source` unpacks codeload's archive;
- native/commit-dates.json: the dates `native_mods::committed` would ask api.github.com for.
"""
import io
import json
import os
import subprocess
import sys
import tarfile
from pathlib import Path


def git(checkout: Path, *args: str) -> bytes:
    return subprocess.run(["git", "-C", str(checkout), "-c", "core.autocrlf=false", *args],
                          check=True, stdout=subprocess.PIPE, env={**os.environ, "TZ": "UTC"}).stdout


def prepared_mark(home: Path, base: str) -> None:
    version = home / "versions" / base
    if not version.is_dir():
        sys.exit(f"no {version}: developer-install put the base elsewhere")
    try:
        game = json.loads((version / "research-lock.json").read_text())["minecraft"]["version"]
    except (OSError, ValueError, KeyError):
        game = "26.3"
    resources = version / ".local" / "horizon-client" / game
    resources.mkdir(parents=True, exist_ok=True)
    manifest = resources / "horizon-resources.json"
    if not manifest.exists():
        manifest.write_text("{}\n")
    print(f"prepared mark: {manifest}")


def source(home: Path, checkout: Path, pin: str) -> None:
    folder = home / "native" / "source" / pin
    if (folder / ".horizon-revision").is_file():
        return
    folder.mkdir(parents=True, exist_ok=True)
    archive = tarfile.open(fileobj=io.BytesIO(git(checkout, "archive", "--format=tar", pin)))
    files = [m for m in archive.getmembers() if m.isfile() or m.isdir()]
    archive.extractall(folder, members=files, filter="data")
    (folder / ".horizon-revision").write_text(pin)
    print(f"source: {folder} ({sum(m.isfile() for m in files)} files)")


def dates(home: Path, checkout: Path, pin: str, mixins_rev: str, mixins_date: str) -> None:
    file = home / "native" / "commit-dates.json"
    known = json.loads(file.read_text()) if file.is_file() else {}
    committed = git(checkout, "log", "-1", "--format=%cd", "--date=format-local:%Y-%m-%dT%H:%M:%SZ", pin)
    known[f"horizon-rust/horizon@{pin}"] = committed.decode().strip()
    known[f"horizon-rust/horizon-mixins@{mixins_rev}"] = mixins_date
    file.write_text(json.dumps(known, indent=2) + "\n")
    print(f"commit dates: {known}")


def main() -> None:
    home, base, checkout, mixins_rev, mixins_date = sys.argv[1:]
    home, checkout = Path(home), Path(checkout)
    pin = git(checkout, "rev-parse", "HEAD").decode().strip()
    prepared_mark(home, base)
    source(home, checkout, pin)
    dates(home, checkout, pin, mixins_rev, mixins_date)


if __name__ == "__main__":
    main()
