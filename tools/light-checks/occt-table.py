#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Writes occt-headers.tsv, what cpp-slips.py knows of OCCT's headers (mitcad#6777).

  python3 -I tools/light-checks/occt-table.py INCLUDE_FOLDER [ROOT]

INCLUDE_FOLDER: OCCT's installed headers (a build's
vcpkg_installed/<triplet>/include/opencascade); ROOT: the worktree. A row
per header the sources include, and per header one of those reaches: its
name without .hxx, the headers it includes, and `function:Class` for each
function that gives a class the header only declares, so that a caller needs
that class's own header. A class whose header has no row is not checked, so
an old table never makes a finding; run it again when the OCCT version
changes or sources use many new classes.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
INCLUDE = re.compile(r'^\s*#\s*include\s*[<"]([A-Za-z0-9_]+)\.(hxx|lxx|gxx)[>"]', re.M)
GIVES = re.compile(r"(?:const\s+)?(?:(?:occ::|opencascade::)?handle<(\w+)>\s*&?|(\w+)\s*&?)\s*(?<=[\s&>])(\w+)\s*\(")


def main():
    if len(sys.argv) not in (2, 3):
        print(__doc__)
        return 2
    folder, root = sys.argv[1], sys.argv[2] if len(sys.argv) == 3 else os.path.dirname(os.path.dirname(HERE))
    used = set(re.findall(r"<(\w+)\.hxx>", lclib.git(root, "grep", "-hE", r"#include <[A-Za-z0-9_]+\.hxx>", "--",
                                                     "*.cpp", "*.hpp", "*.h", "*.mm")))
    texts, waiting = {}, sorted(used)
    while waiting:
        name = waiting.pop()
        path = os.path.join(folder, name if "." in name else name + ".hxx")
        if name in texts or not os.path.isfile(path):
            continue
        with open(path, encoding="utf-8", errors="replace") as handle:
            texts[name] = re.sub(r"//[^\n]*|/\*.*?\*/", " ", handle.read(), flags=re.S)
        waiting += [stem if end == "hxx" else f"{stem}.{end}" for stem, end in INCLUDE.findall(texts[name])]
    includes = {name: sorted({stem if end == "hxx" else f"{stem}.{end}" for stem, end in INCLUDE.findall(text)})
                for name, text in texts.items()}

    def reached(name):
        out, queue = {name}, [name]
        while queue:
            for other in includes.get(queue.pop(), ()):
                if other not in out:
                    out.add(other)
                    queue.append(other)
        return out
    with open(os.path.join(HERE, "occt-headers.tsv"), "w", encoding="utf-8", newline="\n") as handle:
        handle.write("# SPDX-License-Identifier: MIT\n# OCCT's headers by their includes; written by occt-table.py.\n"
                     "# header\tits includes\tfunction:the class it gives, only declared there\n")
        for name in sorted(texts):
            gives = {}
            if name in used:
                declared = set(re.findall(r"^\s*class\s+(\w+)\s*;", texts[name], re.M)) - reached(name)
                for match in GIVES.finditer(texts[name]):
                    given = match.group(1) or match.group(2)
                    if given in declared:
                        gives[match.group(3)] = given
            handle.write(f"{name}\t{' '.join(includes[name])}\t{' '.join(f'{k}:{v}' for k, v in sorted(gives.items()))}\n")
    print(f"occt-table: {len(texts)} headers")
    return 0


if __name__ == "__main__":
    lclib.run("occt-table", main)
