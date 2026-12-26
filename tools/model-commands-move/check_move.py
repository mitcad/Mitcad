#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What a compiler would refuse after move.py's move, as far as the text shows it (mitcad#6410).

  python3 -I check_move.py BEFORE AFTER

BEFORE: a tree without core/model-commands, AFTER: the same one after the move. Compiles nothing. Prints, each under
its heading: paths through crate, super and self that lead nowhere; items shown to the new crate that are not `pub`;
imports of the model that nothing reads any more; public items that show a less public type; files of other crates,
and inline modules of the new one, that call a method of a moved one's name without the prelude, and crate-wide
methods of the model whose name the new crate calls (both to look at: another type may have a method of that name).
Exits 1 when one of the other headings has a line.
"""
import collections
import glob
import os
import re
import sys
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import graph  # noqa: E402

CRATE = "model-commands"
CALL = re.compile(r"\.\s*(\w+)\s*(?:::\s*<[^()]*?>\s*)?\(|\b(?:Document|DocState)(?:::\s*<[^()]*?>)?::\s*(\w+)")
WORD = re.compile(r"\w+")
LOOK = "callers of a moved name without the prelude, to look at"
CLOSED = "crate-wide methods and constants whose name the new crate reads, to look at (`open` in the piece)"
# Written by a macro, so the text does not show it as an item.
BY_MACRO = {"crate::features::FeatureDef"}


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def modules(b):
    """(start, end, name) of the inline modules of a blanked text."""
    return [(m.start(), graph.closing(b, m.end() - 1), m.group(1)) for m in re.finditer(r"\bmod\s+(\w+)\s*\{", b)]


def paths(f, local=False):
    """(module, path, is a glob) of every path the file names through crate, super or self, and of its imports;
    `local`: also of those through any other name (`filaments::Entry`)."""
    b = graph.blank(f.raw)
    inline = modules(b)

    def here(at):
        return f.module + tuple(n for s, e, n in inline if s < at < e)

    for m in re.finditer(r"\buse\s+([^;]+);", b):
        for q, a in graph.use_tree(m.group(1)):
            yield here(m.start()), tuple(q), a == "*"
    body = re.sub(r"\buse\s+[^;]+;", lambda m: " " * len(m.group(0)), b)
    first = r"\w+" if local else "crate|super|self"
    for m in re.finditer(r"(?<![\w.:$])((?:%s)(?:\s*::\s*[A-Za-z_]\w*)+)" % first, body):
        yield here(m.start()), tuple(x.strip() for x in m.group(1).split("::")), False


def leads(c, module, q, seen=()):
    """Whether a path leads to an item, a module or another crate."""
    q, cur, first = list(q), module, True
    while q:
        s = q[0]
        if first and s in ("crate", "self") or s == "super":
            cur = () if s == "crate" else cur[:-1] if s == "super" else cur
            q.pop(0)
            first = False
            continue
        first = False
        d = c.defs[cur].get(s)
        if d:
            if d[1] != "mod":
                return True
            cur += (s,)
            q.pop(0)
            continue
        im = c.imports[cur].get(s)
        if im and (cur, s) not in seen:
            p = im[0]
            if p[0] not in ("crate", "self", "super") and p[0] not in c.defs[cur] and (
                    p[0] not in c.imports[cur] or p[0] == s):
                return True
            return leads(c, cur, tuple(p) + tuple(q[1:]), seen + ((cur, s),))
        for g, _ in c.globs[cur]:
            if g[0] not in ("crate", "self", "super") and g[0] not in c.defs[cur]:
                return True                              # another crate's glob: not read here
            if (cur, g) not in seen and leads(c, cur, tuple(g) + tuple(q), seen + ((cur, g),)):
                return True
        return False
    return True


def nowhere(c):
    return {(p, "::".join(q)) for p, f in c.files.items() for module, q, _ in paths(f, True)
            if (q[0] in ("crate", "super", "self") or q[0] in c.imports[module]) and not leads(c, module, q)}


def unread(c):
    """(file, name) of the private and crate-wide imports nothing reads."""
    named, globs, words = collections.defaultdict(set), collections.defaultdict(set), {}
    for p, f in c.files.items():
        words[p] = set(WORD.findall(re.sub(r"\buse\s+[^;]+;", " ", graph.blank(f.raw))))
        for module, q, is_glob in paths(f):
            cur, q = module, list(q)
            if q[0] in ("crate", "self"):
                cur = () if q.pop(0) == "crate" else cur
            while q and q[0] == "super":
                cur = cur[:-1]
                q.pop(0)
            whole = cur + tuple(q)
            if is_glob:
                globs[whole].add(p)
            for k in range(1, len(whole) + 1):
                named[whole[:k]].add(p)
    return {(p, a) for module, names in c.imports.items() for a, (_, vis, p) in names.items()
            if vis != "pub" and a != "_" and a not in words[p] and not named.get(module + (a,))
            and not any(a in words[q] for q in globs.get(module, ()))}


def interfaces(c):
    """(public item, less public type it shows)"""
    out = set()
    def look(p, module, owner, text):
        for q in graph.types_in(text):
            r = c.resolve(module, q)
            if r and r[0] and r[1] != "(module)" and r[2] != "pub": out.add((p, owner, q[-1], r[2] or "private"))
    top = {}
    for module, names in c.defs.items():
        for n, (p, kind, v) in names.items():
            if kind in ("struct", "enum", "trait", "fn", "type", "const") and v == "pub": top[(p, n)] = (module, kind)
    for (p, n), (module, kind) in top.items():
        if c.files[p].test: continue
        t = c.files[p].text
        m = re.search(r"\b%s\s+%s\b" % (kind, n), t)
        if not m: continue
        k = re.compile(r"[^;{]*[;{]").match(t, m.end())
        if not k: continue
        k = k.end() - 1
        head = t[m.start():k]
        if kind == "const": head = head.split("=")[0]
        look(p, module, n, head)
        if t[k] != "{": continue
        body = t[k:graph.closing(t, k)]
        if kind == "struct": look(p, module, n, "\n".join(re.findall(r"^\s*pub\s+\w+\s*:([^\n]*)", body, re.M)))
        elif kind == "enum": look(p, module, n, body)
        elif kind == "trait": look(p, module, n, "\n".join(re.findall(r"\bfn\s[^;{]*", body)))
    for p, f in c.files.items():
        if f.test: continue
        for ty, n, v, trait, a, b in f.methods:
            if trait is None and v == "pub":
                r = c.resolve(f.module, (ty,))
                if r and r[2] == "pub": look(p, f.module, ty + "::" + n, re.match(r"[^{;]*", f.text[a:b]).group(0))
    return out


def closed_members(model, new):
    """`Type::name` of the model's crate-wide methods and constants that the new crate may read, with one place."""
    read_at, typed = {}, {}
    for p, f in new.files.items():
        b = graph.blank(f.raw)
        for m in re.finditer(r"\.\s*(\w+)\s*(?:::\s*<[^()]*?>\s*)?\(", b):
            read_at.setdefault(m.group(1), "%s:%d" % (p, b.count("\n", 0, m.start(1)) + 1))
        for m in re.finditer(r"\b([A-Z]\w*)(?:::\s*<[^()]*?>)?::(\w+)", b):
            typed.setdefault(m.groups(), "%s:%d" % (p, b.count("\n", 0, m.start(1)) + 1))
    out = set()
    for p, f in model.files.items():
        if f.test:
            continue
        members = [(ty, n, "self" in f.text[s:e].split(")", 2)[1]) for ty, n, v, trait, s, e in f.methods
                   if trait is None and v.startswith("pub(")]
        for ty, trait, s, e in f.impls:
            if trait is None:
                members += [(ty, m.group(1), False) for m in re.finditer(
                    r"^    pub\([^)]*\) const (\w+)\s*:", f.text[s:e], re.M)]
        for ty, n, has_self in members:
            at = typed.get((ty, n)) or has_self and read_at.get(n)
            if at:
                out.add("%s::%s (%s): %s" % (ty, n, p, at))
    return sorted(out)


def callers(job):
    """The moved methods a file calls where the prelude is not in scope."""
    path, mine = job
    raw = read(path)
    own = "/core/%s/src/" % CRATE in path                # the new crate's own files: their inline modules
    if "mitcad_model" not in raw and not own:
        return None
    b = graph.blank(raw)
    inline = modules(b)
    has = [m.start() for m in re.finditer(
        r"\bcrate::(?:prelude|ops)::\*" if own else r"mitcad_model_commands::prelude", b)]
    out = set()
    for m in CALL.finditer(b):
        name = m.group(1) or m.group(2)
        if name not in mine:
            continue
        scopes = [(s, e) for s, e, _ in inline if s < m.start() < e]
        # the innermost module, and outwards as long as a module takes its parent's names
        seen = False
        for s, e in reversed([(0, len(b))] + scopes):
            inner = [(x, y) for x, y, _ in inline if s < x and y < e]
            if any(s <= h < e and not any(x < h < y for x, y in inner) for h in has):
                seen = True
                break
            if "super::*" not in b[s:e]:
                break
        if not seen:
            out.add(name)
    return (path, out) if out else None


def main():
    before, after = sys.argv[1:3]
    with ProcessPoolExecutor(3) as pool:
        a, b, new = pool.map(graph.Crate, (before, after, after), ("model", "model", CRATE))
    moved = {p for p in a.files if p not in b.files}
    found = collections.OrderedDict()
    found["paths that lead nowhere"] = sorted(
        "%s: %s" % x for x in nowhere(b) - nowhere(a) if x[1] not in BY_MACRO) + sorted("%s: %s" % x for x in nowhere(new))
    shown = graph.blank(read(os.path.join(after, "core/model/src/internal.rs")))
    shown = shown[shown.index("pub mod for_" + CRATE.replace("-", "_")):]
    found["shown items that are not pub"] = closed = []
    for m in re.finditer(r"pub use ([^;]+);", shown):
        for q, _ in graph.use_tree(m.group(1)):
            r = b.resolve((), q)
            if "::".join(q) not in BY_MACRO and (r is None or r[1] != "(module)" and r[2] != "pub"):
                closed.append("::".join(q))
    found["imports of the model that nothing reads any more"] = sorted("%s: %s" % x for x in unread(b) - unread(a))
    old = {x[:3] for x in interfaces(a)}
    found["public items that show a less public type"] = sorted(
        "%s: %s shows %s (%s)" % x for x in interfaces(b) if x[:3] not in old)
    mine = {n for p in moved for ty, n, v, trait, *_ in a.files[p].methods
            if v == "pub" and trait is None and ty in ("Document", "DocState")}
    others = [(p, mine) for p in glob.glob(os.path.join(after, "core/**/*.rs"), recursive=True)
              if "/core/model/" not in p and "/target/" not in p]
    with ProcessPoolExecutor(4) as pool:
        found[LOOK] = sorted(
            "%s: %s" % (os.path.relpath(p, after), ", ".join(sorted(names)))
            for p, names in filter(None, pool.map(callers, others, chunksize=60)))
    found[CLOSED] = closed_members(b, new)
    for what, lines in found.items():
        print("%s: %d" % (what, len(lines)))
        for line in lines:
            print("  " + line)
    return 1 if any(lines for what, lines in found.items() if what not in (LOOK, CLOSED)) else 0


if __name__ == "__main__":
    sys.exit(main())
