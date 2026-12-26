#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What stands in the way of moving a set of core/model's files to a crate above it (mitcad#6409).

`problems` reads the text only and gives, for the files that move:
  broken   items that move and that the staying files use (each must move back or be inverted first)
  orphan   `impl` blocks that would be in another crate than their type (E0116/E0117)
  macro    macro_rules! used over the line
"""
import re


def owned_tests(c, moved):
    """Test files declared by a file of the set (`mod x_tests;` beside it)."""
    out = {}
    by_module = {f.module: p for p, f in c.files.items()}
    for p, f in c.files.items():
        if f.test and f.module:
            parent = f.module[:-1]
            q = by_module.get(parent)
            while q is not None and c.files[q].test:
                parent = parent[:-1]
                q = by_module.get(parent)
            if q in moved:
                out[p] = q
    return out


def problems(c, moved):
    r = {"broken": [], "orphan": [], "macro": []}
    kinds = {(f, n): kind for names in c.defs.values() for n, (f, kind, _) in names.items()}
    for (user, definer), items in c.edges.items():
        if (user in moved) == (definer in moved):
            continue
        for i in items:
            if kinds.get((definer, i)) == "macro":
                r["macro"].append("%s %s! used by %s" % (definer, i, user))
            elif definer in moved:
                r["broken"].append((definer, i, user))
    types = {}
    for (f, n), kind in kinds.items():
        if kind in ("struct", "enum", "union", "trait", "type"):
            types.setdefault(n, set()).add(f)
    for p, f in c.files.items():
        if f.test:
            continue
        for ty, trait, _, _ in f.impls:
            homes = types.get(ty)
            if not homes or p in homes or len(homes) > 1:
                continue
            home = next(iter(homes))
            if (home in moved) == (p in moved):
                continue
            if trait:
                tn = re.sub(r"<.*", "", trait, flags=re.S).split("::")[-1].strip()
                if any((x in moved) == (p in moved) for x in types.get(tn, set())):
                    continue
            r["orphan"].append("%s: impl %s%s (its type is in %s)" % (p, (trait + " for ") if trait else "", ty, home))
    return r
