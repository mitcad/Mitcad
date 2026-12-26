#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""No merge conflict markers in the files (mitcad#5410).

A merge that stops on a conflict leaves `<<<<<<< ` and `>>>>>>> ` lines
(and `||||||| ` with diff3) in the file; committed by mistake, the next
configure or compile fails at once (bundle-dev-1004: app/CMakeLists.txt
and app/COMMANDS.md). This check names every such line.

  conflict-markers.py [ROOT] [--base REF] [--files F...] [--all]
      the worktree's files: those the branch changed, the given ones, or
      with --all every file git tracks or would add (text files only).
  conflict-markers.py [ROOT] --ref REF
      a commit's whole tree, as git has it (a bundle merge's result before
      its push: no checkout needed, under a second).

Run with `python3 -I`.
"""

import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "conflict-markers"
PATTERN = r"^(<<<<<<< |>>>>>>> |\|\|\|\|\|\|\| )"
MARKER = re.compile(PATTERN)


def grep(root, options, revisions):
    """`git grep -nIE` of the markers with these options and revisions: its
    file:line: lines. git grep exits 1 when nothing matches."""
    result = subprocess.run(["git", "-c", "grep.threads=2", "-C", root, "grep", "-nIE", *options, "-e", PATTERN, *revisions, "--"],
                            capture_output=True, text=True)
    if result.returncode not in (0, 1):
        raise lclib.SetupError(f"git grep: {result.stderr.strip()}")
    out = []
    for line in result.stdout.splitlines():
        if revisions and line.startswith(revisions[0] + ":"):
            line = line[len(revisions[0]) + 1:]
        parts = line.split(":", 2)
        if len(parts) == 3:
            out.append(f"{parts[0]}:{parts[1]}: {parts[2]}")
    return out


def in_files(root, names):
    findings = []
    for name in names:
        path = os.path.join(root, name)
        try:
            with open(path, "rb") as handle:
                data = handle.read()
        except OSError:
            continue
        if b"\0" in data[:8192]:
            continue
        for number, line in enumerate(data.decode("utf-8", errors="replace").split("\n"), 1):
            if MARKER.match(line):
                findings.append(f"{name}:{number}: {line.rstrip()}")
    return findings


def main():
    made = lclib.parser(__doc__.split("\n")[0])
    made.add_argument("--ref", help="a commit whose whole tree to check, as git has it")
    args = made.parse_args()
    root = os.path.abspath(args.root)
    if args.ref:
        lclib.git(root, "rev-parse", "--verify", args.ref + "^{commit}")
        findings = grep(root, [], [args.ref])
    elif args.all:
        findings = grep(root, ["--untracked"], [])
    else:
        selection = lclib.Selection(args)
        findings = in_files(root, selection.files(lambda name: True))
    findings = [f"{line}  <- a conflict marker" for line in findings]
    return lclib.report(CHECK, findings, "conflict markers; resolve the conflict, keeping both sides' additions")


if __name__ == "__main__":
    lclib.run(CHECK, main)
