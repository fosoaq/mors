#!/usr/bin/env python3
"""Tests of deps_cleanup.py without the network: python3 -I .github/scripts/deps_cleanup_test.py"""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import deps_cleanup as dc  # noqa: E402


def toml(pin):
    return f'[native]\nhorizon = "{pin * 40}"\n'


def label(sha):
    return f"version=nightly-2026-12-20\nnightly=2026-12-20 {sha}\n"


class Plan(unittest.TestCase):
    def test_keys(self):
        self.assertEqual(dc.key_of(toml("a"), label("c666da0")), ("aaaaaaa", "c666da0"))
        self.assertEqual(dc.key_of(toml("a"), None), ("aaaaaaa", None))
        with self.assertRaises(ValueError):
            dc.key_of("nothing", None)

    def test_only_old_bases_go(self):
        assets = [
            "base-aaaaaaa-c666da0-linux-x64.tar.gz",
            "base-bbbbbbb-c666da0-linux-x64.tar.gz",
            "base-ccccccc-c666da0-macos-arm64.tar.gz",
            "base-ddddddd-linux-x64.tar.gz",
            "base-aaaaaaa-1111111-windows-x64.tar.gz",
            "exporters-aa3b280.tar.gz",
            "mixins-tool-e59da9094f0c-52eaeef7cac1-linux-x64.tar.gz",
            "base-aaaaaaa-c666da0-linux-x64.tar.gz.sig",
            "SHA256SUMS-mors",
        ]
        keep = dc.keep_set([("aaaaaaa", "c666da0"), ("bbbbbbb", "c666da0"), None])
        drop, kept = dc.plan(assets, keep)
        self.assertEqual(drop, ["base-aaaaaaa-1111111-windows-x64.tar.gz", "base-ccccccc-c666da0-macos-arm64.tar.gz",
                                "base-ddddddd-linux-x64.tar.gz"])
        self.assertEqual(kept, ["base-aaaaaaa-c666da0-linux-x64.tar.gz", "base-bbbbbbb-c666da0-linux-x64.tar.gz"])


class History(unittest.TestCase):
    def test_keys_of_the_history(self):
        d = Path(tempfile.mkdtemp())
        env = {**os.environ, "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_SYSTEM": "/dev/null"}

        def git(*a):
            subprocess.run(["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@t", *a], check=True,
                           capture_output=True, env=env)

        def commit(pin, sha, other=""):
            (d / "mod").mkdir(exist_ok=True)
            (d / ".github").mkdir(exist_ok=True)
            (d / "mod/horizon-mod.toml").write_text(toml(pin))
            if sha:
                (d / ".github/official-build.txt").write_text(label(sha))
            (d / "x").write_text(other)
            git("add", "-A")
            git("commit", "-m", "c")

        git("init", "-q")
        commit("a", None)
        commit("b", None)             # an old pin without a label
        commit("b", "1111111", "1")   # the label appears
        commit("b", "1111111", "2")   # unrelated commit
        commit("b", "2222222", "3")   # the label moves
        old = os.getcwd()
        os.chdir(d)
        try:
            self.assertEqual(dc.history_keys("HEAD"), [("bbbbbbb", "2222222"), ("bbbbbbb", "1111111"),
                                                       ("bbbbbbb", None), ("aaaaaaa", None)])
            self.assertEqual(dc.history_keys("HEAD~3"), [("bbbbbbb", None), ("aaaaaaa", None)])
            self.assertEqual(dc.history_keys("HEAD~4"), [("aaaaaaa", None)])
        finally:
            os.chdir(old)


if __name__ == "__main__":
    unittest.main()
