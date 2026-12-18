#!/usr/bin/env python3
"""What CI checks before anything reaches main: the public repository rules (CONTRIBUTING.md) and the shape
of commits and pull requests.

  guard.py changes BASE HEAD   the commits BASE..HEAD: messages, the files they add, the lines they add
  guard.py pr                  the pull request's title and body (from the event payload)

Names that must never appear are checked by hash (tools/release.py), and a finding is reported without
repeating the word: the logs are public too.
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from release import banned_words  # noqa: E402

CONVENTIONAL = re.compile(r"^(feat|fix|perf|remove|refactor|docs|test|build|ci|chore|revert|style)"
                          r"(\([a-z0-9_.-]+\))?!?: [^ ]")
ATTRIBUTION = re.compile("co-authored-by:|generated with|\U0001F916", re.I)
INSTRUCTION_FILES = re.compile(r"(^|/)AGENTS\.md$|(^|/)\.(agent|agents|cursor)/")

problems = []


def error(msg, file=None, line=None):
    where = f" file={file}" + (f",line={line}" if line else "") if file else ""
    print(f"::error{where}::{msg}")
    problems.append(msg)


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True, check=True).stdout


def check_message(sha, msg):
    subject = msg.splitlines()[0] if msg else ""
    if banned_words(msg):
        error(f"commit {sha[:7]}: its message names something that never appears in public")
    if ATTRIBUTION.search(msg):
        error(f"commit {sha[:7]}: no co-author, 'generated' or robot lines")
    if not subject.startswith(("Merge ", "Revert ")) and not CONVENTIONAL.match(subject):
        error(f"commit {sha[:7]}: subject needs a lowercase conventional prefix, e.g. 'fix(esp): ...'")


def changes(base, head):
    for sha in git("rev-list", "--no-merges", f"{base}..{head}").split():
        check_message(sha, git("log", "-1", "--format=%B", sha).strip())
    for path in git("diff", "--name-only", "--diff-filter=A", base, head).splitlines():
        if INSTRUCTION_FILES.search(path) or banned_words(path):
            error("agent instruction files live in the private workspace, never here", file=path)
    file, line = None, 0
    for raw in git("diff", "-U0", "--no-color", base, head).splitlines():
        if raw.startswith("+++ "):
            file = raw[6:] if raw.startswith("+++ b/") else None
        elif raw.startswith("@@"):
            m = re.search(r"\+(\d+)", raw)
            line = int(m.group(1)) if m else 0
        elif raw.startswith("+") and file:
            if banned_words(raw[1:]):
                error("this line names something that never appears in public", file=file, line=line)
            line += 1


def pull_request():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    pr = event.get("pull_request") or {}
    title, body = pr.get("title") or "", pr.get("body") or ""
    if not CONVENTIONAL.match(title):
        error("the PR title is the squash commit's subject: a lowercase conventional prefix, e.g. 'fix(esp): ...'")
    if banned_words(title) or banned_words(body):
        error("the PR's title or text names something that never appears in public")
    if ATTRIBUTION.search(title + "\n" + body):
        error("the PR's text has a co-author, 'generated' or robot line")


def main():
    if sys.argv[1:2] == ["changes"] and len(sys.argv) == 4:
        changes(sys.argv[2], sys.argv[3])
    elif sys.argv[1:] == ["pr"]:
        pull_request()
    else:
        print(__doc__.strip())
        sys.exit(2)
    if problems:
        sys.exit(1)
    print("guard: nothing found")


if __name__ == "__main__":
    main()
