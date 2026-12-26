#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What stands in the way of moving a set of core/model's files to a crate of their own (mitcad#6408).

  python3 -I check_set.py WORKTREE upper|lower LIST [--cache FILE] [--free=FILE::ITEM ...]

LIST: a file with one path under core/model/src per line (# comments). Reads the text only. It prints, for a
lower set (the crate goes below the model) or an upper one (above it):
  broken   items the wrong side would need (each must move or be inverted first)
  orphan   `impl` blocks that would be in another crate than their type (E0116/E0117)
  macro    macro_rules! used over the line
  private  items and methods used over the line that are not `pub` (the move script widens them)
  tests    inline and own test files of the set that need what is not in the set
  include  include_str!/include_bytes! of the set
Exit status 1 when broken, orphan or macro is not empty.
"""
import collections
import os
import pickle
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import graph  # noqa: E402


def load(worktree, cache):
    if cache and os.path.exists(cache):
        with open(cache, "rb") as f:
            return pickle.load(f)
    c = graph.Crate(worktree)
    c.edges = dict(c.edges)
    if cache:
        with open(cache, "wb") as f:
            pickle.dump(c, f)
    return c


def read_list(path):
    with open(path) as f:
        return [x.split("#")[0].strip() for x in f if x.split("#")[0].strip()]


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


def problems(c, way, moved, free=()):
    r = collections.OrderedDict((k, []) for k in ("broken", "orphan", "macro", "private", "tests", "include"))
    vis = {}
    kinds = {}
    for module, names in c.defs.items():
        for n, (f, kind, v) in names.items():
            kinds[(f, n)] = kind
            vis[(f, n)] = v
    mvis = {}
    for p, f in c.files.items():
        for ty, name, v, trait, *_ in f.methods:
            if trait is None:
                mvis[(p, "." + name)] = v
    crossing = collections.defaultdict(set)
    for (user, definer), items in c.edges.items():
        if (user in moved) == (definer in moved):
            continue
        wrong = (user in moved) if way == "lower" else (definer in moved)
        for i in items:
            if (definer, i) in free or (definer, "*") in free:
                continue
            if kinds.get((definer, i)) == "macro":
                r["macro"].append("%s %s! used by %s" % (definer, i, user))
            elif wrong:
                r["broken"].append((definer, i, user))
            else:
                crossing[(definer, i)].add(user)
    types = {}
    for (f, n), kind in kinds.items():
        if kind in ("struct", "enum", "union", "trait", "type"):
            types.setdefault(n, set()).add(f)
    for p, f in c.files.items():
        if f.test:
            continue
        for ty, trait, s, e in f.impls:
            homes = types.get(ty)
            if homes and len(homes) > 1 and p not in homes:   # two types of one name: the one this file means
                t = c.resolve(f.module, (ty,))
                homes = {t[0]} if t and t[0] in homes else None
            if not homes or p in homes:
                continue
            home = next(iter(homes))
            if (home in moved) == (p in moved):
                continue
            if trait:
                tn = re.sub(r"<.*", "", trait, flags=re.S).split("::")[-1].strip()
                th = types.get(tn, set())
                if any((x in moved) == (p in moved) for x in th):
                    continue
            r["orphan"].append("%s: impl %s%s (its type is in %s)" % (p, (trait + " for ") if trait else "", ty, home))
    for (d, i), users in sorted(crossing.items()):
        v = vis.get((d, i), mvis.get((d, i), "pub"))
        if v != "pub":
            r["private"].append((d, i, v or "private", len(users)))
    own = owned_tests(c, moved)
    for p in sorted(set(moved) | set(own)):
        raw = c.files[p].raw
        module = c.files[p].module
        if p in own:
            body = graph.blank(raw)
        else:
            m = re.search(r"#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*mod\s+(\w+)\s*\{", raw)
            body = graph.blank(raw[m.start():]) if m else ""
            module = module + (m.group(1),) if m else module
        paths = set()
        for m in re.finditer(r"\buse\s+([^;]+);", body):
            paths.update(tuple(q) for q, _ in graph.use_tree(m.group(1)))
        for m in re.finditer(r"\b(?:crate|super)\s*(?:::\s*\w+)+", body):
            paths.add(tuple(x.strip() for x in m.group(0).split("::")))
        bad = set()
        for q in paths:
            if q[0] not in ("crate", "super", "self"):
                continue
            if "test_support" in q:
                bad.add("test_support")
                continue
            t = c.resolve(module, q)
            if t and t[0] and t[0] != "lib.rs" and t[0] not in moved and t[0] not in own and t[1] != "(module)":
                bad.add("%s (%s)" % (t[1], t[0]))
        if way == "lower" and bad:
            r["tests"].append((p, body.count("\n"), sorted(bad)[:6]))
        if p not in moved:
            continue
        for x in re.findall(r"include_(?:str|bytes)!\(\s*\"([^\"]+)\"", raw):
            r["include"].append("%s -> %s" % (p, x))
    if way == "upper":  # tests that stay in the model but call what moves above it
        count = collections.Counter(m[1] for p, f in c.files.items() if not f.test for m in {x[:2]: x for x in f.methods}.values())
        up = {}
        for p in moved:
            for ty, name, v, trait, *_ in c.files[p].methods:
                if trait is None and count[name] == 1 and name not in graph.STD and name not in c.below:
                    up[name] = p
        for (f, n), kind in kinds.items():
            if f in moved and kind != "mod" and types.get(n, {f}) == {f} and n[0].isupper():
                up[n] = f
        for p, f in sorted(c.files.items()):
            if p in moved or p in own:
                continue
            raw = f.raw
            if f.test:
                body = graph.blank(raw)
            else:
                m = re.search(r"#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*mod\s+(\w+)\s*\{", raw)
                body = graph.blank(raw[m.start():]) if m else ""
            used = {n for n in re.findall(r"(?:\.|::)\s*(\w+)\s*\(", body) if n in up} | {
                n for n in re.findall(r"\b[A-Z]\w+\b", body) if n in up}
            if used:
                r["tests"].append((p, body.count("\n"), sorted("%s (%s)" % (n, up[n]) for n in used)))
    return r


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    cache = None
    if "--cache" in sys.argv:
        cache = sys.argv[sys.argv.index("--cache") + 1]
        args.remove(cache)
    free = {tuple(a[7:].split("::")) for a in sys.argv if a.startswith("--free=")}
    worktree, way, listing = args
    c = load(worktree, cache)
    moved = set(read_list(listing))
    missing = sorted(moved - set(c.prod))
    if missing:
        print("not in the crate (or test files):", missing)
        moved -= set(missing)
    print("%d files, %d production lines, %d with their inline tests" % (
        len(moved), sum(c.prod[p] for p in moved), sum(c.files[p].lines for p in moved)))
    r = problems(c, way, moved, free)
    by = collections.defaultdict(set)
    for d, i, u in r["broken"]:
        by[(d, i)].add(u)
    print("broken: %d items" % len(by))
    for (d, i), u in sorted(by.items(), key=lambda x: -len(x[1])):
        print("  %s :: %s <- %s" % (d, i, ", ".join(sorted(u)[:4])))
    for k in ("orphan", "macro"):
        print("%s: %d" % (k, len(r[k])))
        for x in sorted(set(r[k])):
            print("  " + x)
    print("private: %d items to widen in %d files" % (len(r["private"]), len({x[0] for x in r["private"]})))
    print("tests: %d files (%d lines) need what stays" % (len(r["tests"]), sum(x[1] for x in r["tests"])))
    for x in r["tests"]:
        print("  %s (%d lines): %s" % x)
    print("include: %s" % "; ".join(r["include"]))
    return 1 if by or r["orphan"] or r["macro"] else 0


if __name__ == "__main__":
    sys.exit(main())
