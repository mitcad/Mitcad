#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The geometry tests' shared headers bring no more of MitCad than they use (mitcad#6631).

check.hpp included mitcad/geometry/geometry.hpp, the umbrella of the whole
geometry API, so that a change in any of its headers compiled nearly every
geometry test again, also the port's tests, which test OCCT alone. This
check refuses

- the umbrella in a header of geometry/tests, whichever include leads to it:
  the test that uses an operation includes that operation's header;
- any header of MitCad's libraries in check_core.hpp and port/port_test.hpp,
  or in a header of geometry/tests or tools/test-bundle that they include.

  geometry-test-headers.py [ROOT] [--base REF] [--files F...] [--all]

All of those headers are read once a branch changed a header under geometry/
or tools/test-bundle/. Includes are read as text, comments left out, those
under an #if too. Run with `python3 -I`.
"""

import os
import posixpath
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "geometry-test-headers"
TESTS = "geometry/tests"
UMBRELLA = "geometry/include/mitcad/geometry/geometry.hpp"
CORE = (TESTS + "/check_core.hpp", TESTS + "/port/port_test.hpp")
# Where an include is looked for, after the including file's folder.
FOLDERS = ("geometry/include", "geometry/analysis/include", "geometry/io/include", TESTS, "tools/test-bundle",
           "geometry/src")
# The tests' own headers.
OWN = (TESTS + "/", "tools/test-bundle/")
SUFFIXES = (".hpp", ".h", ".inc")
COMMENT = re.compile(r'"(?:[^"\\\n]|\\.)*"|/\*.*?\*/|//[^\n]*', re.DOTALL)
INCLUDE = re.compile(r'^[ \t]*#[ \t]*include[ \t]*(?:"([^"\n]+)"|<([^>\n]+)>)', re.MULTILINE)


class Tree:
    def __init__(self, root):
        self.root = root
        self.read = {}

    def includes(self, name):
        """[(line, the include as written, its file in the tree or None)]."""
        if name not in self.read:
            text = COMMENT.sub(lambda match: match.group() if match.group().startswith('"')
                               else re.sub(r"[^\n]", " ", match.group()), lclib.read_text(self.root, name))
            self.read[name] = [(text.count("\n", 0, match.start(match.lastindex)) + 1, match.group(match.lastindex),
                                self.file(name, match.group(match.lastindex))) for match in INCLUDE.finditer(text)]
        return self.read[name]

    def file(self, name, included):
        for folder in (posixpath.dirname(name), *FOLDERS):
            path = posixpath.normpath(posixpath.join(folder, included))
            if not path.startswith("..") and os.path.isfile(os.path.join(self.root, path)):
                return path
        return None

    def leads_to(self, name, wanted):
        """Whether an include of `name`, or one it leads to, is `wanted`."""
        seen, left = {name}, [name]
        while left:
            for _, _, path in self.includes(left.pop()):
                if path == wanted:
                    return True
                if path is not None and path not in seen:
                    seen.add(path)
                    left.append(path)
        return False


def library(included, path):
    """Whether an include is a header of MitCad's libraries."""
    if path is not None:
        return not path.startswith(OWN)
    return included.startswith("mitcad/")


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    accept = lambda name: name.startswith(("geometry/", OWN[1])) and name.endswith(SUFFIXES)  # noqa: E731
    if selection.mode != "all" and not selection.files(accept):
        return lclib.report(CHECK, [], "")
    for name in CORE:
        if not os.path.isfile(os.path.join(selection.root, name)):
            raise lclib.SetupError(f"no {name}")
    tree = Tree(selection.root)
    findings = []
    for name in lclib.walk(selection.root, TESTS, SUFFIXES):
        for line, included, path in tree.includes(name):
            if path == UMBRELLA or included.endswith("mitcad/geometry/geometry.hpp"):
                findings.append(f"{name}:{line}: includes the umbrella {included}: a change in any header of the "
                                f"geometry compiles every test with this header again; include the headers it uses")
            elif path is not None and not path.startswith(OWN) and tree.leads_to(path, UMBRELLA):
                findings.append(f"{name}:{line}: {included} brings the umbrella mitcad/geometry/geometry.hpp")
    # The core headers and the tests' own headers they lead to.
    seen, left = set(CORE), [(name, name) for name in CORE]
    while left:
        name, core = left.pop(0)
        for line, included, path in tree.includes(name):
            if library(included, path):
                by = "" if name == core else f" ({core} includes this file)"
                findings.append(f"{name}:{line}: includes MitCad's {included}{by}: the port's tests test OCCT "
                                f"alone; a test that needs it includes it itself, or check.hpp does")
            elif path is not None and path not in seen:
                seen.add(path)
                left.append((path, core))
    return lclib.report(CHECK, sorted(findings), "shared headers of the geometry tests that bring too much of MitCad "
                        "(docs/development.md, \"What a geometry test includes\")")


if __name__ == "__main__":
    lclib.run(CHECK, main)
