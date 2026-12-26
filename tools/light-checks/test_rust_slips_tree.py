#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""rust-slips.py's check C over every Rust file of this tree (mitcad#6863):
the tree compiles, so a finding here is false. A text search first leaves
out the files that cannot have one, which are most."""

import importlib.util
import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402
import rustmap  # noqa: E402
import slipslib  # noqa: E402
import treelib  # noqa: E402

SPEC = importlib.util.spec_from_file_location("rust_slips", os.path.join(lctest.HERE, "rust-slips.py"))
# The index of the tree's words is kept beside the build, for its next run.
if os.environ.get("LIGHT_CHECKS_WORK"):
    os.environ["MITCAD_LIGHT_CACHE"] = os.path.join(os.environ["LIGHT_CHECKS_WORK"], "index")

slips = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(slips)

# Without a \b before them: they are found quicker by their first letters, and
# one hit more does no harm.
LET = re.compile(r"let\s+(mut\s+)?([^=;]*)")
MADE = re.compile(r"fn\s+(?:r#)?(\w+)")
USED = re.compile(r"use\s[^;]*;")
WORD = re.compile(r"\w+")
GROWN = re.compile(slips.GROWN % r"(\w+)")


def may_tell(raw, functions):
    """Whether a text binds a name in a pattern and calls it, where a
    function of that name is its own or imported (`functions`: the tree's,
    for a `*`), or writes to a list whose name another `let` has."""
    bound, lists, others = set(), set(), set()
    for match in LET.finditer(raw):
        words = WORD.findall(match.group(2))
        if any(char in match.group(2) for char in "({["):
            bound.update(words)
        elif words:
            (lists if match.group(1) else others).add(words[0])
    bound = {name for name in bound & functions if calls(raw, name)}
    if bound:
        used = " ".join(USED.findall(raw))
        if "*" in used or not bound.isdisjoint(MADE.findall(raw)) or not bound.isdisjoint(WORD.findall(used)):
            return True
    lists &= others
    return bool(lists) and not lists.isdisjoint(match.group(1) for match in GROWN.finditer(raw))


def calls(raw, name):
    """Whether a text calls a name that is no method's or path's (rustfmt
    writes a call without a space). An expression made for each of so many
    names takes longer than this."""
    at = raw.find(name + "(")
    while at >= 0:
        if not at or not (raw[at - 1].isalnum() or raw[at - 1] in "_.:"):
            return True
        at = raw.find(name + "(", at + 1)
    return False


def functions_of(tree, rust):
    """The names of every function of the tree."""
    return {name for path in rust for name in MADE.findall(tree.read(path) or "")}


class Tree(unittest.TestCase):
    def test_c_tells_nothing_on_the_whole_tree(self):
        tree = treelib.Tree(lctest.REPO)
        rust = [path for path in tree.files if path.endswith(".rs")]
        self.assertGreater(len(rust), 1000)
        functions = functions_of(tree, rust)
        files = [path for path in rust if may_tell(tree.read(path) or "", functions)]
        self.assertIn("third_party/solidcraft/format.rs", files)
        print(f"{len(files)} of {len(rust)} files to read", flush=True)
        world = rustmap.World(tree)
        told = [f"{finding.places[0][0]}:{finding.places[0][1]}: {finding.text}"
                for check in (slips.hides, slips.hidden_lists) for finding in check(world, files, slipslib.everything)]
        self.assertEqual(told, [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
