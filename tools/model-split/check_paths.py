#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Whether every path between core/model and a crate taken out of it leads somewhere (mitcad#6408, README.md).

  python3 -I check_paths.py WORKTREE CRATE        # CRATE: model-leaves

Reads the text after move.py, without a compiler: each `use` and each path of the two crates' files, tests too,
that starts at crate, super, self, a name in scope or a crate of the workspace is followed to its item. It prints
a path that leads nowhere, to a private item, or from one crate to the other's `#[cfg(test)]` module, when the
taken crate wrote it or it leads there.
Not seen: methods, fields, macros' own names, what a glob of an outside crate brings.
Exit status 1 when something is printed.
"""
import multiprocessing
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import graph  # noqa: E402

BASE = ["model-base", "geom2d", "vec3", "expr", "print-keys", "sketch", "3mf", "model-testkit"]
CRATES, ROOTS = {}, {}


class Lost(Exception):
    """A path's end, and the crate it was in."""

    def __init__(self, crate, why):
        super().__init__(why)
        self.crate = crate


def follow(crate, module, path, user, depth=0):
    """Follows path from module; user: (crate, module) that wrote it. None: outside what is read."""
    if depth > 40:
        return
    c = CRATES[crate]
    cur, path, first = module, list(path), True
    while path:
        s = path[0]
        if first and s == "crate" or s == "super" or first and s == "self":
            cur = () if s == "crate" else cur[:-1] if s == "super" else cur
            path.pop(0)
            first = False
            continue

        def seen(vis, home=cur):
            if user[0] != crate:
                return vis == "pub"
            if vis in ("pub", "pub(crate)"):
                return True
            top = home[:-1] if vis == "pub(super)" else home
            return user[1][:len(top)] == top

        d = c.defs[cur].get(s) if cur in c.defs else None
        if d and d[1] == "mod" and len(path) == 1 and s in c.imports.get(cur, ()):
            d = None                                     # a function of its module's name, imported beside it
        if d:
            if d[1] == "macro":
                return
            if not seen(d[2]):
                raise Lost(crate, "%s is not visible (%s)" % (s, d[2] or "private"))
            if d[1] != "mod":
                return
            cur = cur + (s,)
            f = c.files.get(c.modfile.get(cur, ""))
            if user[0] != crate and f is not None and f.test and f.module == cur:
                raise Lost(crate, "%s is a test module of another crate" % s)
            path.pop(0)
            first = False
            continue
        im = c.imports[cur].get(s) if cur in c.imports else None
        if im and not (im[0] == (s,)):
            if not seen(im[1]):
                raise Lost(crate, "the import of %s is not visible" % s)
            who = (crate, cur)
            return follow(crate, cur, tuple(im[0]) + tuple(path[1:]), who, depth + 1)
        for g, vis in c.globs[cur] if cur in c.globs else ():
            try:
                if seen(vis):
                    follow(crate, cur, tuple(g) + tuple(path), (crate, cur), depth + 1)
                    return
            except Lost:
                pass
        if first and s in ROOTS:
            if s == "mitcad_model" and crate != "model":
                raise Lost(crate, "leads up into the model")
            return follow(ROOTS[s], (), path[1:], user, depth + 1)
        if first:
            return                                      # std, a type parameter, a local name
        if any(g[0] in ("mitcad_drafting", "mitcad_cam", "mitcad_subdiv") for g, _ in c.globs.get(cur, ())):
            return
        raise Lost(crate, "%s is not in %s" % (s, "::".join(("crate",) + cur)))


def paths_of(f):
    """(module, path) of a file's paths, those of its inline modules in theirs."""
    body = graph.blank(f.raw)
    spans = [(m.start(), graph.closing(body, m.end() - 1), m.group(1)) for m in re.finditer(r"\bmod\s+(\w+)\s*\{", body)]
    where = lambda at: tuple(n for s, e, n in spans if s < at < e)  # noqa: E731
    local = {}
    for m in re.finditer(r"\buse\s+([^;]+);", body):
        for p, a in graph.use_tree(m.group(1)):
            yield where(m.start()), p, a, m.start()
            if a != "*":
                local.setdefault((where(m.start()), a), p)
    plain = re.sub(r"\buse\s+[^;]+;", lambda m: re.sub(r"[^\n]", " ", m.group(0)), body)
    for m in re.finditer(r"(?<![\w.:])([A-Za-z_]\w*(?:\s*::\s*[A-Za-z_]\w*)+)", plain):
        p = tuple(x.strip() for x in m.group(1).split("::"))
        at = where(m.start())
        for k in range(len(at), -1, -1):
            if (at[:k], p[0]) in local and p[0] != local[(at[:k], p[0])][0]:
                p, at = tuple(local[(at[:k], p[0])]) + p[1:], at[:k]
                break
        yield at, p, None, m.start()


def check(job):
    crate, file = job
    c, f, out = CRATES[crate], CRATES[crate].files[file], []
    for inside, p, alias, at in paths_of(f):
        module = f.module + inside
        # an inline test module is not in the graph: super there is this file
        while module not in c.modfile and p[0] == "super" and module != f.module:
            module, p = module[:-1], p[1:]
            if not p:
                break
        if not p or module not in c.modfile and p[0] not in ("crate",) and p[0] not in ROOTS:
            continue
        if not p[0] in ("crate", "super", "self") and p[0] not in ROOTS and p[0] not in c.defs[module]:
            if p[0] not in c.imports[module]:
                continue
        try:
            follow(crate, module if module in c.modfile else (), p, (crate, module))
        except Lost as e:
            if TAKEN not in (crate, e.crate) or f.test and re.search(
                    r"#\[cfg\(test\)\]\s*pub[^;{]*\b%s\b" % p[-1], "".join(x.raw for x in c.files.values())):
                continue                                 # not between the two; a test's own test-only helper
            out.append("%s:%d: %s: %s" % (os.path.relpath(os.path.join(c.src, file), ROOT), f.raw.count("\n", 0, at) + 1,
                                          "::".join(p), e))
    return out


def read(name):
    return name, graph.Crate(ROOT, name, link=False)


def main():
    global ROOT, TAKEN
    ROOT = os.path.abspath(sys.argv[1])
    crate = TAKEN = sys.argv[2]
    names = ["model", crate] + BASE
    sys.setrecursionlimit(10000)
    with multiprocessing.get_context("fork").Pool(graph.WORKERS) as pool:
        for name, c in pool.imap_unordered(read, names):
            CRATES[name] = c
            ROOTS["mitcad_" + name.replace("-", "_")] = name
    CRATES["model"].defs[("features",)].setdefault("FeatureDef", ("features/mod.rs", "enum", "pub"))   # a macro's
    jobs = [(n, f) for n in ("model", crate) for f in CRATES[n].files]
    with multiprocessing.get_context("fork").Pool(graph.WORKERS) as pool:
        found = sorted({x for xs in pool.imap_unordered(check, jobs, 8) for x in xs})
    for x in found:
        print(x)
    print("%d files, %d paths that lead nowhere" % (len(jobs), len(found)))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
