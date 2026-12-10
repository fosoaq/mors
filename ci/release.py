"""Small helpers of the GitLab CI scripts, so the runners need no jq, zip or unzip.

  release.py assets FILE...                       name, size and sha256 of each file (JSON list)
  release.py merge OUT LIST.json...               the lists as one {"assets": [...]}, later names win
  release.py releases CURRENT TAG NOTES ASSETS OUT  releases.json with TAG first (as GitHub lists it)
  release.py has-mod NATIVE_MODS_JSON ID          exit 1 unless the build holds the mod
  release.py unzip ZIP DIR
  release.py zip ZIP FILE...                      each file at the archive's top
  release.py launcher-in RELEASES PLATFORM        the newest release's launcher archive for PLATFORM
  release.py pe-strip-missing EXE                 strip missing DLL import descriptors from a CI-only PE copy
"""
import hashlib
import json
import os
import struct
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


def pe_strip_missing(exe_path):
    """For headless Windows Server Core runners: probe every DLL imported by `exe_path` with
    LoadLibraryExW(LOAD_LIBRARY_SEARCH_SYSTEM32) + GetProcAddress and strip any missing DLL's
    IMAGE_IMPORT_DESCRIPTOR directly from this disposable CI-only PE copy."""
    import ctypes

    path = Path(exe_path)
    data = bytearray(path.read_bytes())
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe_off : pe_off + 4] != b"PE\0\0":
        sys.exit("not a PE binary")
    num_sec = struct.unpack_from("<H", data, pe_off + 6)[0]
    opt_size = struct.unpack_from("<H", data, pe_off + 20)[0]
    opt_off = pe_off + 24
    if struct.unpack_from("<H", data, opt_off)[0] != 0x20B:
        sys.exit("not a PE32+ binary")
    imp_rva, _ = struct.unpack_from("<II", data, opt_off + 120)
    sec_off = opt_off + opt_size
    sections = []
    for i in range(num_sec):
        s = sec_off + i * 40
        vsize, vaddr, rsize, rptr = struct.unpack_from("<IIII", data, s + 8)
        sections.append((vaddr, max(vsize, rsize), rptr))

    def rva_to_off(rva):
        for vaddr, size, rptr in sections:
            if vaddr <= rva < vaddr + size:
                return rptr + (rva - vaddr)
        raise ValueError(f"bad rva {hex(rva)}")

    on_windows = os.name == "nt"
    if on_windows:
        k32 = ctypes.WinDLL("kernel32", use_last_error=True)
        k32.LoadLibraryExW.argtypes = [ctypes.c_wchar_p, ctypes.c_void_p, ctypes.c_uint32]
        k32.LoadLibraryExW.restype = ctypes.c_void_p
        k32.GetProcAddress.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
        k32.GetProcAddress.restype = ctypes.c_void_p
        LOAD_LIBRARY_SEARCH_SYSTEM32 = 0x00000800
    else:
        sys32 = Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32"

    base_off = rva_to_off(imp_rva)
    off = base_off
    kept = []
    stripped = []
    total = 0
    while True:
        desc = bytes(data[off : off + 20])
        ilt, _, _, name_rva, ft = struct.unpack("<IIIII", desc)
        if name_rva == 0:
            break
        total += 1
        noff = rva_to_off(name_rva)
        dll = bytes(data[noff : data.index(b"\0", noff)]).decode("ascii")
        off += 20
        t_rva = ilt or ft
        funcs = []
        if t_rva:
            toff = rva_to_off(t_rva)
            while True:
                val = struct.unpack_from("<Q", data, toff)[0]
                if val == 0:
                    break
                if not (val & (1 << 63)):
                    hoff = rva_to_off(val & 0x7FFFFFFF) + 2
                    funcs.append(bytes(data[hoff : data.index(b"\0", hoff)]).decode("ascii"))
                toff += 8
        missing = False
        if on_windows:
            h = k32.LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32)
            if not h:
                err = ctypes.get_last_error()
                print(f"probe: {dll} LoadLibraryExW(SYSTEM32) failed (WinError {err})", file=sys.stderr)
                missing = True
            else:
                missing_fns = [fn for fn in funcs if not k32.GetProcAddress(h, fn.encode("ascii"))]
                if missing_fns:
                    print(f"probe: {dll} missing symbols: {missing_fns}", file=sys.stderr)
                    missing = True
        else:
            low = dll.lower()
            if not (low.startswith("api-ms-") or low.startswith("ext-ms-") or (sys32 / dll).is_file()):
                missing = True
        if missing:
            stripped.append(dll)
        else:
            kept.append(desc)

    if stripped:
        pos = base_off
        for desc in kept:
            data[pos : pos + 20] = desc
            pos += 20
        # Zero-fill removed descriptors plus terminator.
        end = base_off + (total + 1) * 20
        data[pos:end] = b"\0" * (end - pos)
        struct.pack_into("<II", data, opt_off + 120, imp_rva, (len(kept) + 1) * 20)
        # Clear PE checksum and Authenticode security directory on this disposable copy.
        struct.pack_into("<I", data, opt_off + 64, 0)
        struct.pack_into("<II", data, opt_off + 112 + 4 * 8, 0, 0)
        path.write_bytes(data)
    for dll in stripped:
        print(dll)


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
    elif cmd == "pe-strip-missing":
        pe_strip_missing(*args)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv)
