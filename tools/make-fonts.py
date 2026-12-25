#!/usr/bin/env python3
"""Rebuilds the cut fonts in mod/assets/mors/font from the upstream variable fonts.

    python3 -m venv /path/to/venv && /path/to/venv/bin/pip install fonttools
    /path/to/venv/bin/python tools/make-fonts.py [--cache DIR]

Every font is a static instance of an upstream variable font (the weights are in WEIGHTS), cut down to Latin, Cyrillic
and a few symbols. The `kern` feature stays in GPOS: the text layout of the game reads its pairs ("AV", "To"). The
sources are downloaded from a pinned commit of the Google Fonts repository (SIL OFL, licences in font/licences) and
checked against their SHA-256 before use.
"""
import argparse
import hashlib
import os
import sys
import urllib.parse
import urllib.request

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

COMMIT = "ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9"
# name: (path in ofl/, sha256 of the file, (medium weight, bold weight))
SOURCES = {
    "inter": ("inter/Inter[opsz,wght].ttf", "29160a80ff49ddcab2c97711247e08b1fab27a484a329ce8b813d820dc559031", (500, 700)),
    "onest": ("onest/Onest[wght].ttf", "966c5c29b4755da84b6854d5c21dd4eaa2420225d0e9874de602de176d4a9f31", (500, 600)),
    "manrope": ("manrope/Manrope[wght].ttf", "3ae11c49db0455a3cc33e37d380f20fdb8c7f8b41dc07625c177e3d87a9d6ae6", (600, 700)),
    "golostext": ("golostext/GolosText[wght].ttf", "7beaf350d662e9304e61f0781d90ff340ed013c04b2e56607a160db444be2a4c", (500, 600)),
    "geologica": ("geologica/Geologica[CRSV,SHRP,slnt,wght].ttf", "9124d9e88ac6c11d761f35241713a51d68e2c4ebedce0edaca834717a00959ec", (400, 600)),
    "rubik": ("rubik/Rubik[wght].ttf", "1b3a7437ba2af80e465e773ed60c5036d1ba6ace492d89046dbcf18fb31e4e88", (500, 600)),
    "unbounded": ("unbounded/Unbounded[wght].ttf", "323b511be380c8d474ef030686b71aedde501f8d9cd46da558b7c40454372c3f", (400, 600)),
    "exo2": ("exo2/Exo2[wght].ttf", "205a448676a2586f9c57c25f3d5c58ca8db7e6cf5edf7506783a010c6fe2bfb5", (600, 700)),
    "montserrat": ("montserrat/Montserrat[wght].ttf", "0f7b311b2f3279e4eef9b2f968bcdbab6e28f4daeb1f049f4f278a902bcd82f7", (600, 700)),
}
# Inter at the weight and optical size the in-game font pack uses, besides the interface weights above.
EXTRA = [("inter", 600, "inter_game")]
OPSZ = 14
UNICODES = (
    list(range(0x20, 0x7F))
    + list(range(0xA0, 0x180))
    + list(range(0x400, 0x530))
    + [0x2010, 0x2011, 0x2012, 0x2013, 0x2014, 0x2018, 0x2019, 0x201A, 0x201C, 0x201D, 0x201E, 0x2020, 0x2022, 0x2026,
       0x2030, 0x2039, 0x203A, 0x20AC, 0x20BD, 0x2116, 0x2122, 0x2190, 0x2191, 0x2192, 0x2193, 0x2212, 0x00D7]
)


def fetch(name, cache):
    rel, sha, _ = SOURCES[name]
    path = os.path.join(cache, f"{name}.ttf")
    if not os.path.exists(path):
        url = f"https://raw.githubusercontent.com/google/fonts/{COMMIT}/ofl/{urllib.parse.quote(rel)}"
        with urllib.request.urlopen(url, timeout=60) as r, open(path, "wb") as out:
            out.write(r.read())
    with open(path, "rb") as f:
        if hashlib.sha256(f.read()).hexdigest() != sha:
            sys.exit(f"{path}: SHA-256 differs from the pinned source")
    return path


def make(src, weight, out):
    font = TTFont(src)
    axes = {a.axisTag: a.defaultValue for a in font["fvar"].axes}
    axes["wght"] = weight
    if "opsz" in axes:
        axes["opsz"] = OPSZ
    font = instantiateVariableFont(font, axes)
    opts = subset.Options()
    opts.layout_features = ["kern"]
    opts.hinting = False
    opts.name_IDs = [0, 1, 2, 13, 14]
    opts.notdef_outline = True
    sub = subset.Subsetter(opts)
    sub.populate(unicodes=UNICODES)
    sub.subset(font)
    font.save(out)
    return os.path.getsize(out)


def main():
    os.environ.setdefault("SOURCE_DATE_EPOCH", "1766620800")  # the same bytes on every run
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser()
    ap.add_argument("--cache", default=os.path.join(here, "..", "..", "..", "local", "tmp", "font-sources"))
    ap.add_argument("--out", default=os.path.join(here, "..", "mod", "assets", "mors", "font"))
    args = ap.parse_args()
    os.makedirs(args.cache, exist_ok=True)
    jobs = []
    for name, (_, _, (medium, bold)) in SOURCES.items():
        jobs += [(name, medium, f"{name}_medium"), (name, bold, f"{name}_bold")]
    jobs += EXTRA
    for name, weight, stem in jobs:
        size = make(fetch(name, args.cache), weight, os.path.join(args.out, stem + ".ttf"))
        print(f"{stem}.ttf {size}")


if __name__ == "__main__":
    main()
