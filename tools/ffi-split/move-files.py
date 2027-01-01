#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Moves the bridges' kernel and imports into crates of their own (mitcad#6633).

  python3 -I tools/ffi-split/move-files.py [WORKTREE] [--dry-run]

Run again after every merge of the target branch: what is done stays as it
is, and what the merge brought to the old places follows (a new kernel
file in core/ffi/src/kernel/, a citation of an old path).

1. `git mv` with unchanged content: core/ffi/src/kernel/, brep_import.rs
   and memory.rs to core/ffi-kernel/src/; the importers to
   core/ffi-imports/src/.
2. The items of them that a crate above calls become `pub` (PUBLIC).
3. Every tracked text that cites a moved file by its path gets the new
   path; a test that declares the whole of core/ffi in its
   `# check-all sources:` declares the crates split from it too. Not in
   the UI standards nor in the records of tools/reference-move.

It writes nothing else: the crates' Cargo.toml and lib.rs and
core/CMakeLists.txt are edited by hand. A file of the kernel that is new
on the target branch needs its line in the kernel's `FILES` there.
Exit 1 when a file is at both places (a merge to settle by hand).
"""

import argparse
import os
import re
import subprocess
import sys

OLD = "core/ffi/src/"
KERNEL = "core/ffi-kernel/src/"
IMPORTS = "core/ffi-imports/src/"
IMPORTERS = ("assembly_stack", "dwg_import", "exchange", "f3d_import", "f3d_references", "fcstd_import",
             "iam_import", "ifc_import", "import_3dm", "ipt_history", "ipt_import", "rvt_import", "serp_test",
             "sldprt_history", "sldprt_import", "solidcraft_import", "xt_import", "par_import")
FILES = {"brep_import.rs": KERNEL, "memory.rs": KERNEL, **{name + ".rs": IMPORTS for name in IMPORTERS}}
SPLIT = ("core/ffi-kernel", "core/ffi-queries", "core/ffi-commands", "core/ffi-parts", "core/ffi-imports")

# What the crates above call, by file: a pattern of the item after
# `pub(crate) `.
PUBLIC = {
    KERNEL + "brep_import.rs": r"(mod ffi|struct Source|fn to_ffi|fn neutral_to_ffi)\b",
    **{IMPORTS + name + ".rs":
       r"fn (add_base_feature|import_(f3d|fcstd|ipt|iam|ifc|rvt|solidcraft|dwg|3dm|sldprt|xt)(_command|_timeline)?"
       r"|locate_missing_file_command|\w+_report_(text|passes)|\w+_write_(test_files?|building_test)"
       r"|ifc_test_building|solidcraft_file_check)\b" for name in IMPORTERS},
}

NOT_CITED = ("docs/ui/", "docs/ui-reference/", "docs/ui-conventions.md", "tools/reference-move/", "tools/ffi-split/")
DECLARED = re.compile(r"^(\s*(?:#|//|<!--) check-all sources:)(.*)$", re.M)


def git(root, *args):
    result = subprocess.run(["git", "-C", root, *args], capture_output=True, text=True)
    if result.returncode:
        sys.exit(f"git {' '.join(args)}: {result.stderr.strip()}")
    return result.stdout


def target(name):
    """Where a tracked file of core/ffi/src/ belongs; None: it stays."""
    rest = name[len(OLD):]
    if rest.startswith("kernel/"):
        return KERNEL + rest
    folder = FILES.get(rest)
    return folder + rest if folder else None


def cited(text):
    """A text with the moved files' paths."""
    text = text.replace(OLD + "kernel", KERNEL + "kernel")
    for name, folder in FILES.items():
        text = text.replace(OLD + name, folder + name)

    def declares(match):
        words = match.group(2).split(" ")
        if "core/ffi" not in words:
            return match.group(0)
        at = words.index("core/ffi") + 1
        words[at:at] = [crate for crate in SPLIT if crate not in words]
        return match.group(1) + " ".join(words)

    return DECLARED.sub(declares, text)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("root", nargs="?", default=".")
    parser.add_argument("--dry-run", action="store_true", help="says what it would do")
    args = parser.parse_args()
    root = os.path.abspath(args.root)
    path = lambda name: os.path.join(root, name)  # noqa: E731

    moves = [(name, target(name)) for name in git(root, "ls-files", OLD).splitlines() if target(name)]
    twice = [name for name, new in moves if os.path.exists(path(new))]
    if twice:
        sys.exit("at both places, settle by hand: " + ", ".join(twice))
    for name, new in moves:
        print(f"move  {name} -> {new}")
        if not args.dry_run:
            os.makedirs(os.path.dirname(path(new)), exist_ok=True)
            git(root, "mv", name, new)

    def rewrite(name, change, what):
        with open(path(name), encoding="utf-8", newline="") as handle:
            old = handle.read()
        new = change(old)
        if new != old:
            print(f"{what:5} {name}")
            if not args.dry_run:
                with open(path(name), "w", encoding="utf-8", newline="") as handle:
                    handle.write(new)

    for name, items in PUBLIC.items():
        if os.path.isfile(path(name)):
            rewrite(name, lambda text, items=items: re.sub(r"\bpub\(crate\) (?=%s)" % items, "pub ", text), "pub")
    names = git(root, "grep", "-lI", "-e", "core/ffi").splitlines()
    for name in names:
        if not name.startswith(NOT_CITED):
            rewrite(name, cited, "cite")
    return 0


if __name__ == "__main__":
    sys.exit(main())
