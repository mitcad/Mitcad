#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Carries another branch's edits of core/model-api/src/threads.rs into the two
files it became (mitcad#6575): the resolver of the `threads` query and its
tests went to core/model/src/document/threads.rs, so that the model itself can
ask for the threads of its bodies; the size queries stayed where they were.

For the merge of a branch cut before the move: `--incoming` is the ref with
the old file edited. Each half of the edit is merged into its new file
(`git merge-file`: the file here, the old file where the two parted, the
incoming one). Without a change in the old file both files stay as they are.
Exits with 1, conflict markers in the file, where an edit meets the lines the
move changed (the imports, the listing's options).

  python3 tools/move-threads-resolver.py --incoming <ref> [--base <ref>] [--check]

`--base`: the ref the incoming edits start from (their merge base with HEAD
when left out). `--check` writes nothing and says what would change.
"""

import argparse
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OLD = "core/model-api/src/threads.rs"
RESOLVER = "core/model/src/document/threads.rs"
QUERIES = "/// The `thread_sizes` query (P9, P11)"
TESTS = "#[cfg(test)]\nmod tests {"
# The files `git merge-file` reads, written over by each run.
WORK = os.path.join(ROOT, "build", "move-threads-resolver")


def git(*args, ok=(0,)):
    done = subprocess.run(["git", "-C", ROOT, *args], capture_output=True, check=False)
    if done.returncode not in ok:
        sys.exit(f"git {' '.join(args)}: {done.stderr.decode('utf-8', 'replace')}")
    return done.stdout.decode("utf-8")


def halves(text, where):
    """The old file's resolver with its tests, and its size queries; the
    imports above are both halves'."""
    for anchor in (QUERIES, TESTS):
        if text.count(anchor) != 1:
            sys.exit(f"{OLD} at {where}: not the file before the move (`{anchor.splitlines()[0]}`)")
    first, tests = text.index(QUERIES), text.index(TESTS)
    head = text[:text.index("\n/// ")]
    return text[:first] + text[tests:], head + "\n" + text[first:tests]


def merged(ours, base, incoming):
    os.makedirs(WORK, exist_ok=True)
    names = []
    for name, text in (("ours", ours), ("base", base), ("incoming", incoming)):
        names.append(os.path.join(WORK, name))
        with open(names[-1], "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    done = subprocess.run(["git", "merge-file", "-p", *names], capture_output=True, check=False)
    if done.returncode > 127:
        sys.exit(done.stderr.decode("utf-8", "replace"))
    return done.stdout.decode("utf-8"), done.returncode


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--incoming", required=True)
    parser.add_argument("--base")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    base = args.base or git("merge-base", "HEAD", args.incoming).strip()
    before = halves(git("show", f"{base}:{OLD}"), base)
    after = halves(git("show", f"{args.incoming}:{OLD}"), args.incoming)
    conflicts = 0
    for path, old, new in zip((RESOLVER, OLD), before, after):
        ours = git("show", f"HEAD:{path}")
        text, found = merged(ours, old, new)
        conflicts += found
        print(f"{path}: {'unchanged' if text == ours else 'changed'}, {found} conflict(s)")
        if not args.check and text != ours:
            with open(os.path.join(ROOT, path), "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
    return 1 if conflicts else 0


if __name__ == "__main__":
    sys.exit(main())
