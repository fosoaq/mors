#!/usr/bin/env python3
"""Tests of official_nightly.py without the network: python3 -I .github/scripts/official_nightly_test.py"""
import sys
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import official_nightly as on  # noqa: E402

FULL_A = "a" * 40
FULL_B = "b" * 40
NOW = datetime(2026, 12, 24, 12, 0, tzinfo=timezone.utc)


def checkout(label="2026-12-20 c666da0", unreleased="", platforms=("linux-x64", "macos-arm64")):
    root = Path(tempfile.mkdtemp())
    (root / ".github").mkdir()
    (root / "mod").mkdir()
    (root / "horizon-patches/aa3b280").mkdir(parents=True)
    (root / "horizon-patches/aa3b280/UPSTREAM").write_text("c" * 40 + "\n")
    (root / ".github/official-build.txt").write_text(
        f"# comment\nversion=nightly-{label.split()[0]}\nnightly={label}\n"
    )
    (root / "mod/horizon-mod.toml").write_text(f'[native]\nhorizon = "{"d" * 40}"\ngame = "26.3"\n')
    (root / ".github/game-platforms.json").write_text(
        "[" + ",".join(f'{{"platform": "{p}"}}' for p in platforms) + "]"
    )
    (root / ".github/deps.sha256").write_text("0" * 64 + "  other.tar.gz\n")
    (root / "CHANGELOG.md").write_text(f"# Changelog\n\nIntro.\n\n## Unreleased\n{unreleased}\n## 0.1.0\n\n### New\n- x\n")
    return root


class Newest(unittest.TestCase):
    def setUp(self):
        self.found = (None, [])
        self.diff = []
        self.patched = [f"{on.SRC}/net.rs"]
        on.newest_nightly = lambda game, pretend=None, look=12: self.found
        on.handshake_diff = lambda ours, theirs: self.diff
        on.patched_watched = lambda patches: self.patched

    def nightly(self, short="1234567", hours=10):
        stamp = datetime(2026, 12, 24, 12, 0, tzinfo=timezone.utc).timestamp() - hours * 3600
        published = datetime.fromtimestamp(stamp, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        return {"date": "2026-12-24", "short": short, "full": FULL_A, "published": published, "game": "26.3"}

    def test_the_label_is_the_newest(self):
        self.found = (self.nightly("c666da0"), [])
        self.assertEqual(on.check(checkout(), now=NOW)["state"], "current")

    def test_a_newer_nightly_with_the_same_code_moves_the_label(self):
        self.found = (self.nightly(), [])
        self.assertEqual(on.check(checkout(), now=NOW)["state"], "move")

    def test_a_fresh_nightly_waits(self):
        self.found = (self.nightly(hours=2), [])
        self.assertEqual(on.check(checkout(), min_age=6, now=NOW)["state"], "waiting")

    def test_other_handshake_code_blocks(self):
        self.found = (self.nightly(), [])
        self.diff = ["M crates/horizon-client/src/net.rs"]
        result = on.check(checkout(), now=NOW)
        self.assertEqual(result["state"], "blocked")
        self.assertIn("handshake", result["reasons"][0])

    def test_a_patch_in_an_unverified_handshake_file_blocks(self):
        self.found = (self.nightly(), [])
        self.patched = [f"{on.SRC}/raw_payloads/engine.rs"]
        self.assertEqual(on.check(checkout(), now=NOW)["state"], "blocked")

    def test_no_nightly_of_the_game_is_unknown(self):
        self.found = (None, [{"date": "2026-12-24", "short": "1234567", "game": "26.4", "note": "Minecraft 26.4"}])
        self.assertEqual(on.check(checkout(), now=NOW)["state"], "unknown")

    def test_an_unreadable_list_is_unknown(self):
        def broken(game, pretend=None, look=12):
            raise OSError("offline")

        on.newest_nightly = broken
        result = on.check(checkout(), now=NOW)
        self.assertEqual(result["state"], "unknown")
        self.assertIn("offline", result["reasons"][0])

    def test_the_summary_names_every_state(self):
        for state in ("current", "waiting", "move", "blocked", "unknown"):
            result = {"state": state, "game": "26.3", "label": "x y", "upstream": "u" * 40, "reasons": [], "differs": [], "seen": []}
            self.assertIn("##", on.summary(result))


class Watched(unittest.TestCase):
    def test_what_counts(self):
        self.assertTrue(on.watched(f"{on.SRC}/net.rs"))
        self.assertTrue(on.watched(f"{on.SRC}/net/known_packs.rs"))
        self.assertTrue(on.watched("crates/horizon-protocol/src/mod_list.rs"))
        self.assertFalse(on.watched(f"{on.SRC}/net/queued_writer/tests.rs"))
        self.assertFalse(on.watched("crates/horizon-protocol/examples/probe.rs"))
        self.assertFalse(on.watched(f"{on.SRC}/render.rs"))

    def test_patches(self):
        folder = Path(tempfile.mkdtemp())
        (folder / "0001.patch").write_text(
            f"diff --git a/{on.SRC}/net.rs b/{on.SRC}/net.rs\n+x\ndiff --git a/crates/other.rs b/crates/other.rs\n+y\n"
        )
        self.assertEqual(on.patched_watched(folder), [f"{on.SRC}/net.rs"])


class Label(unittest.TestCase):
    def test_the_file_and_a_new_improved_section(self):
        root = checkout()
        on.write_label(root, "2026-12-24", "1234567")
        self.assertEqual(on.read_label(root), ("nightly-2026-12-24", "2026-12-24", "1234567"))
        text = (root / ".github/official-build.txt").read_text()
        self.assertTrue(text.startswith("# comment\n"))
        log = (root / "CHANGELOG.md").read_text()
        self.assertIn("## Unreleased\n\n### Improved\n- **Server Spoof**: a Horizon server is now told", log)
        self.assertIn("Nightly 2026-12-24", log)
        self.assertIn("\n## 0.1.0\n", log)

    def test_a_line_joins_an_improved_section(self):
        root = checkout(unreleased="\n### Improved\n- **Other**: better.\n")
        on.write_label(root, "2026-12-24", "1234567")
        log = (root / "CHANGELOG.md").read_text()
        self.assertLess(log.index("Server Spoof"), log.index("Other"))
        self.assertEqual(log.count("### Improved"), 1)

    def test_a_line_joins_other_sections(self):
        root = checkout(unreleased="\n### New\n- **Thing**: new.\n")
        on.write_label(root, "2026-12-24", "1234567")
        log = (root / "CHANGELOG.md").read_text()
        self.assertIn("- **Thing**: new.\n\n### Improved\n- **Server Spoof**", log)


class Bases(unittest.TestCase):
    def test_names_and_checksums(self):
        root = checkout()
        self.assertEqual(
            on.base_names(root),
            ["base-ddddddd-c666da0-linux-x64.tar.gz", "base-ddddddd-c666da0-macos-arm64.tar.gz"],
        )
        added, missing = on.settle(root, kept={"base-ddddddd-c666da0-linux-x64.tar.gz": "url"}, digest=lambda url: "1" * 64)
        self.assertEqual(added, ["1" * 64 + "  base-ddddddd-c666da0-linux-x64.tar.gz"])
        self.assertEqual(missing, ["base-ddddddd-c666da0-macos-arm64.tar.gz"])
        self.assertTrue((root / ".github/deps.sha256").read_text().endswith(added[0] + "\n"))
        # Again: the listed one is left alone.
        again, _ = on.settle(root, kept={n: "url" for n in on.base_names(root)}, digest=lambda url: "2" * 64)
        self.assertEqual(again, ["2" * 64 + "  base-ddddddd-c666da0-macos-arm64.tar.gz"])
        self.assertEqual(on.settle(root, kept={n: "u" for n in on.base_names(root)}, digest=lambda u: "3" * 64), ([], []))


class Verify(unittest.TestCase):
    def test_only_the_workflows_own_files_and_author(self):
        root = checkout()
        ok = {"author": {"login": "bot"}, "baseRefName": "main", "files": [{"path": "CHANGELOG.md"}]}
        self.assertIn("not opened by", on.verify(root, root, dict(ok, author={"login": "x"}), "bot"))
        self.assertIn("changes no file", on.verify(root, root, dict(ok, files=[]), "bot"))
        other = dict(ok, files=[{"path": "CHANGELOG.md"}, {"path": ".github/workflows/ci.yml"}])
        self.assertIn("other files: .github/workflows/ci.yml", on.verify(root, root, other, "bot"))


if __name__ == "__main__":
    unittest.main()
