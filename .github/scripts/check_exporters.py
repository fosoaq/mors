"""Why a Horizon package's exporters are refused: horizon-prepare's `exporters::available` redone
(the key over the compiler settings, exporters.rs and the parity sources; the classes' hashes),
each part printed. Usage: check_exporters.py PACKAGE_DIR"""
import hashlib, json, os, sys

SETTINGS = b"exporters-v1 --release -proc:none -encoding UTF-8"
PARITY = "mods/horizon/src/test/java/dev/horizonlab/parity"


def files(d):
    out = []
    for e in os.listdir(d):
        p = os.path.join(d, e)
        out += files(p) if os.path.isdir(p) else [p]
    return sorted(out, key=lambda p: p.split(os.sep))


def main(root):
    m = json.load(open(os.path.join(root, "exporters", "manifest.json")))
    h = hashlib.sha256()
    h.update(SETTINGS)
    compiler = open(os.path.join(root, "crates/horizon-prepare/src/exporters.rs"), "rb").read().replace(b"\r", b"")
    h.update(compiler)
    print("exporters.rs", len(compiler), hashlib.sha256(compiler).hexdigest())
    src = [p for p in files(os.path.join(root, PARITY)) if p.endswith(".java")] + [os.path.join(root, "research-lock.json")]
    for p in src:
        data = open(p, "rb").read().replace(b"\r", b"")
        h.update(f"{os.path.relpath(p, root)}\0{len(data)}\0".encode())
        h.update(data)
    lock = open(os.path.join(root, "research-lock.json"), "rb").read()
    print("parity sources", len(src) - 1, "research-lock", len(lock), hashlib.sha256(lock).hexdigest())
    print("key  ", h.hexdigest())
    print("wants", m["key"], "MATCH" if h.hexdigest() == m["key"] else "DIFFERENT")
    d = os.path.join(root, "exporters")
    have = {}
    for r, _, fs in os.walk(d):
        for f in fs:
            rel = os.path.relpath(os.path.join(r, f), d).replace(os.sep, "/")
            if rel != "manifest.json":
                have[rel] = hashlib.sha256(open(os.path.join(r, f), "rb").read()).hexdigest()
    print("classes", len(have), "listed", len(m["classes"]), "MATCH" if have == m["classes"] else "DIFFERENT")
    for k in sorted(set(have) ^ set(m["classes"])):
        print("  only one side:", k)
    for k in sorted(set(have) & set(m["classes"])):
        if have[k] != m["classes"][k]:
            print("  changed:", k)


main(sys.argv[1])
