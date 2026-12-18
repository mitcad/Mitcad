#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every query an external client may run has its purpose (mitcad#5410).

`model_reference {"query": ...}` answers a query's purpose, a sentence or
two from `QUERY_PURPOSES` (core/mcp/src/query_purposes.rs); core/mcp's
tests fail for an external query without one (bundle-dev-1004: a new
query of class Model). This check reads the QUERIES table of
core/model-api/src/classes.rs (class Model, or named in
QUERY_MODEL_FORMS) and the purposes' names, and names each query without
one, and each purpose of a query that is not external.

  query-purposes.py [ROOT] [--base REF] [--files F...] [--all]

The branch's check runs when it changed either file. Run with
`python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import apinames  # noqa: E402
import lclib  # noqa: E402

CHECK = "query-purposes"
PURPOSES = "core/mcp/src/query_purposes.rs"


def purposes(text):
    """The names of QUERY_PURPOSES with their lines, in order (a name
    listed twice twice)."""
    start = text.find("const QUERY_PURPOSES")
    if start < 0:
        return []
    end = text.find("\n];", start)
    block = text[start:end if end >= 0 else len(text)]
    return [(match.group(1), text.count("\n", 0, start + match.start()) + 1)
            for match in re.finditer(r'\(\s*"([a-z0-9_.]+)"\s*,', block)]


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    wanted = (apinames.CLASSES, PURPOSES)
    if not selection.files(lambda name: name in wanted, lambda: list(wanted)):
        print(f"{CHECK}: neither {apinames.CLASSES} nor {PURPOSES} changed")
        return 0
    for name in wanted:
        if not os.path.isfile(os.path.join(root, name)):
            raise lclib.SetupError(f"no {name} in the worktree")
    _, queries = apinames.external(root)
    listed = purposes(lclib.read_text(root, PURPOSES))
    if not listed:
        raise lclib.SetupError(f"no QUERY_PURPOSES in {PURPOSES}")
    known = {name for name, _ in listed}
    external = {name for name, _ in queries}
    findings = [f"{apinames.CLASSES}:{line}: query {name}: no purpose in {PURPOSES} (append its sentence at "
                "the end of QUERY_PURPOSES: what it tells, in words)"
                for name, line in queries if name not in known]
    seen = set()
    for name, line in listed:
        if name in seen:
            findings.append(f"{PURPOSES}:{line}: query {name}: its purpose a second time")
        elif name not in external:
            findings.append(f"{PURPOSES}:{line}: query {name}: a purpose of a name that is no external query "
                            f"(of class Model in {apinames.CLASSES})")
        seen.add(name)
    return lclib.report(CHECK, findings, "external queries and their purposes")


if __name__ == "__main__":
    lclib.run(CHECK, main)
