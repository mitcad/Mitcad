#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Keeps the texts of the preference Ground first component to one meaning.

The preference grounds a new design's Component1 and a first component made
in the design; a first component that is inserted is grounded with it on or
off (mitcad#5831, mitcad#6175). Three texts say so: the check box's tooltip
(app/view/ViewController.cpp), its row in the guide's table of preference
pages (docs/user-guide/preferences-and-diagnostics.md) and the two
paragraphs of docs/user-guide/components-and-assemblies.md. The row had kept
the older words, which read as if an inserted first component were free with
the preference off (mitcad#6289). This check fails when one of the texts is
missing or leaves out one of the three facts. The page the preference
stands on is not checked.

  check-ground-first-texts.py [ROOT]
      checks the texts of the checkout ROOT (this one without it); prints
      each text that is missing or leaves a fact out and exits 1.
  check-ground-first-texts.py --self-test
      runs the check on texts written in it: the right ones pass, the older
      words of each of the three fail. Writes no file.

Run with `python3 -I`; it needs no build (the ctest
repo.guide-ground-first).
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

TOOLTIP = "app/view/ViewController.cpp"
ROW = "docs/user-guide/preferences-and-diagnostics.md"
PARAGRAPHS = "docs/user-guide/components-and-assemblies.md"

# (name, file, the text's place, {fact: its words}); the place's group 1 is
# the text. Files are read with every run of white space as one space, so
# that a paragraph's line breaks do not matter.
TEXTS = [
    ("the tooltip", TOOLTIP,
     r'groundFirstComponent->setToolTip\( ?tr\("(.*?)"\)\)',
     {"a new design's Component1": r"new design's Component1",
      "a first component made in the design": r"first component you make",
      "an inserted one with the preference on or off": r"inserted one always is"}),
    ("the preferences table's row", ROW,
     r"(\*\*Ground first component\*\* \((?:on|off) by default\).*?)(?: \(see | \*\*| \|)",
     {"a new design's Component1": r"new design's Component1",
      "a first component made in the design": r"first component you make",
      "an inserted one with the preference on or off":
          r"first component you insert[^.]* is grounded with this setting on or off"}),
    ("the components page's paragraphs", PARAGRAPHS,
     r"(\*\*Ground first component\.\*\* .*? with \*\*Ground first component\*\* on or off)",
     {"a new design's Component1": r"new design then starts with Component1 grounded",
      "a first component made in the design": r"first component you make",
      "an inserted one with the preference on or off":
          r"first component you insert[^.]* is grounded as its base, with \*\*Ground first component\*\* on or off"}),
]


def problems(read):
    """What is wrong with the texts; read(file) gives a file's content."""
    found = []
    for name, path, place, facts in TEXTS:
        match = re.search(place, " ".join(read(path).split()))
        if not match:
            found.append("%s: %s about Ground first component is not found" % (path, name))
            continue
        for fact, words in facts.items():
            if not re.search(words, match.group(1)):
                found.append("%s: %s about Ground first component does not say what holds for %s: \"%s\""
                             % (path, name, fact, match.group(1)))
    return found


def read_from(root):
    def read(path):
        with open(os.path.join(root, *path.split("/")), encoding="utf-8") as handle:
            return handle.read()
    return read


def check(root):
    found = problems(read_from(root))
    for problem in found:
        print("check-ground-first-texts: " + problem)
    if not found:
        print("check-ground-first-texts: the %d texts say the same" % len(TEXTS))
    return 1 if found else 0


def self_test():
    right = {
        TOOLTIP: 'groundFirstComponent->setToolTip(\n      tr("Grounds a new design\'s Component1 and a first '
                 'component you make; an inserted one always is"));\n',
        ROW: "| **General** | **Save of a new design**: Ask. **Ground first component** (off by default): grounds a "
             "new design's Component1, and the first component you make in a design that has none. The first "
             "component you insert into an empty assembly is grounded with this setting on or off (see "
             "[Components](x.md)). |\n",
        PARAGRAPHS: "**Ground first component.** Check it. A new design\nthen starts with Component1 grounded, and "
                    "the first component\nyou make in it is grounded too.\n\nThe first component you insert into an "
                    "empty assembly is grounded as\nits base, with **Ground first component** on or off. This\n",
    }
    # The words each text had before it was corrected, and how many of the
    # three facts they leave out (None: the text is not found).
    older = {
        TOOLTIP: ('groundFirstComponent->setToolTip(tr("New designs and an empty design\'s first component start '
                  'grounded"));\n', 3),
        ROW: ("| **General** | **Ground first component** (off by default): new designs start with Component1 "
              "grounded, and the first component placed in an empty root is grounded (see [Components](x.md)). |\n", 3),
        PARAGRAPHS: ("**Ground first component.** A new design\nthen starts with Component1 grounded.\n\nThe first "
                     "component you insert into an empty assembly is grounded as\nits base. This\n", None),
    }
    failures = []
    if problems(right.get):
        failures.append("the right texts are reported: %s" % problems(right.get))
    for path, (text, left_out) in older.items():
        found = problems({**right, path: text}.get)
        if len(found) != (left_out or 1) or not all(problem.startswith(path + ": ") for problem in found):
            failures.append("the older words of %s: %s" % (path, found))
        if left_out is None and not all(problem.endswith("is not found") for problem in found):
            failures.append("the older words of %s are not reported as missing: %s" % (path, found))
    for failure in failures:
        print("self-test: FAIL: " + failure)
    if not failures:
        print("self-test: ok, the right texts pass, the older words of each of the %d fail" % len(TEXTS))
    return 1 if failures else 0


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    if len(argv) > 1 or any(arg.startswith("-") for arg in argv):
        print(__doc__, file=sys.stderr)
        return 2
    return check(argv[0] if argv else ROOT)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
