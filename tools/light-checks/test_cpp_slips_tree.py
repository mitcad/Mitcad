#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""cpp-slips.py's checks R to X over every C++ file of this tree
(mitcad#7158; W reads the sources of test_app): the tree compiles, so a finding here is false. Three
processes share the files; a warning (a long string) is no finding."""

import concurrent.futures
import importlib.util
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

# The index of the tree's words is kept beside the build, for its next run,
# apart from the Rust test's, which may run at the same time.
if os.environ.get("LIGHT_CHECKS_WORK"):
    os.environ["MITCAD_LIGHT_CACHE"] = os.path.join(os.environ["LIGHT_CHECKS_WORK"], "index-cpp")

import cppmap  # noqa: E402
import slipslib  # noqa: E402
import treelib  # noqa: E402

SPEC = importlib.util.spec_from_file_location("cpp_slips", os.path.join(lctest.HERE, "cpp-slips.py"))
slips = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(slips)

PROCESSES = 3
READERS = {"R": slips.beside_namespace, "S": slips.wrong_space, "T": slips.parted_arguments, "U": slips.long_strings, "V": slips.misfits,
           "W": slips.reaches_bridge, "X": slips.without_class}


def sources(tree):
    return sorted(path for path in tree.files if path.endswith(slips.CPP) and "third_party/" not in path)


def read(number):
    """(how many files, the findings) of one process's share."""
    world = cppmap.World(treelib.Tree(lctest.REPO))
    files = sources(world.tree)[number::PROCESSES]
    unit = slips.unit_sources(world.tree, slips.unit_lists(world.tree))
    assert len(unit) > 1000, len(unit)
    return len(files), [f"{finding.places[0][0]}:{finding.places[0][1]}: {letter}: {finding.text}" for letter, reader in READERS.items()
                        for finding in reader(world, [path for path in files if path in unit] if letter == "W" else files, slipslib.everything) if not finding.warns]


class Tree(unittest.TestCase):
    def test_nothing_is_told_on_the_whole_tree(self):
        treelib.Tree(lctest.REPO).index(slips.CPP)      # kept, so that each process need not make it
        with concurrent.futures.ProcessPoolExecutor(PROCESSES) as pool:
            shares = list(pool.map(read, range(PROCESSES)))
        count = sum(files for files, _ in shares)
        print(f"{count} files read", flush=True)
        self.assertGreater(count, 1000)
        self.assertEqual([line for _, told in shares for line in told], [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
