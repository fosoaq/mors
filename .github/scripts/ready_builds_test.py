#!/usr/bin/env python3
"""Tests of ready_builds.py without the network: python3 -I .github/scripts/ready_builds_test.py"""
import json
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ready_builds as rb  # noqa: E402

TOML = '''id = "emi"
version = "0.6.0"

[native]
game = "26.3"
horizon = "{old}"
mixins = "{old}"

[[native.module]]
id = "horizon"
name = "x"
'''


class Sets(unittest.TestCase):
    def test_every_combination_once_in_a_fixed_order(self):
        ready = [{"id": "emi"}, {"id": "horizonmatica"}]
        self.assertEqual(rb.sets(ready), ["emi", "horizonmatica", "emi,horizonmatica"])
        self.assertEqual(rb.sets([{"id": "b"}, {"id": "a"}]), rb.sets([{"id": "a"}, {"id": "b"}]))
        self.assertEqual(rb.sets([]), [])


class Stage(unittest.TestCase):
    def test_repin_touches_only_the_native_pin_and_mixins(self):
        text = 'horizon = "keep"\n[native]\nhorizon = "old"\r\nmixins = "old"\ngame = "26.3"\n[other]\nmixins = "keep"\n'
        out = rb.repin(text, "P" * 40, "M" * 40)
        self.assertIn('horizon = "keep"', out)
        self.assertIn(f'horizon = "{"P" * 40}"\r\n', out)
        self.assertIn(f'mixins = "{"M" * 40}"\ngame', out)
        self.assertIn('[other]\nmixins = "keep"', out)

    def test_a_mod_is_unpacked_pinned_beside_the_others(self):
        d = Path(tempfile.mkdtemp())
        with zipfile.ZipFile(d / "emi-0.6.0.hmod", "w") as z:
            z.writestr("horizon-mod.toml", TOML.format(old="o" * 40))
            z.writestr("src/lib.rs", "fn main() {}")
        (d / "ready.json").write_text(json.dumps([{"id": "emi", "version": "0.6.0", "sha256": "a" * 64, "file": "emi-0.6.0.hmod"}]))
        into = d / "stage"
        rb.stage(d, "emi", "P" * 40, "M" * 40, into)
        self.assertTrue((into / "emi/src/lib.rs").is_file())
        pinned = (into / "emi/horizon-mod.toml").read_text()
        self.assertIn("P" * 40, pinned)
        self.assertNotIn("o" * 40, pinned)
        self.assertEqual(rb.mods_arg(json.loads((d / "ready.json").read_text()), "emi"), f"emi:0.6.0:{'a' * 64}")

    def test_a_path_that_leaves_the_folder_is_refused(self):
        d = Path(tempfile.mkdtemp())
        with zipfile.ZipFile(d / "x.hmod", "w") as z:
            z.writestr("../evil", "x")
        (d / "ready.json").write_text(json.dumps([{"id": "x", "version": "1", "sha256": "a" * 64, "file": "x.hmod"}]))
        with self.assertRaises(SystemExit):
            rb.stage(d, "x", "P" * 40, "M" * 40, d / "stage")
        self.assertFalse((d / "evil").exists())

    def test_an_id_that_is_not_a_plain_name_is_refused(self):
        d = Path(tempfile.mkdtemp())
        (d / "ready.json").write_text("[]")
        for bad in ["../x", "a/b", "", "A"]:
            with self.assertRaises(SystemExit):
                rb.stage(d, bad, "P", "M", d / "stage")


if __name__ == "__main__":
    unittest.main()
