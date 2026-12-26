#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The file and item graph of the crate core/model, read from the text (mitcad#6408).

Reads only; compiles nothing. A library for the other scripts here and a report of its own:

  python3 -I graph.py <worktree> [--json OUT]

How it reads: comments and strings are blanked, `#[cfg(test)]` modules and test files left out, `use` trees
and re-exports followed to the defining file. An edge is (user file, defining file, item). Methods are matched
by name: `self.name(` inside an `impl T` goes to T's method; any other `.name(` counts only when the name is
defined in one file of the crate and nowhere in the crates below it (an ambiguous name is kept apart, in
`ambiguous`). It is a reading of the text, not of the types: what a script moves by it is proven by the
bundle's compile.
"""
import collections
import functools
import json
import multiprocessing
import os
import re
import sys

BELOW = ["model-base", "sketch", "expr", "print-keys", "cam", "subdiv", "drafting", "vec3", "solver", "preview",
         "3mf", "usdz", "dxf", "gltf", "serp", "pcb", "image-trace", "zip", "appinfo", "model-leaves"]
STD = set("""new default from into clone iter iter_mut into_iter map get get_mut insert remove push pop len
is_empty contains contains_key extend entry keys values values_mut first last sort sort_by sort_by_key dedup retain
join split trim parse to_string to_owned as_str as_ref as_mut unwrap expect ok err and_then or_else unwrap_or
unwrap_or_default unwrap_or_else filter filter_map flat_map any all find position fold sum min max rev zip chain
enumerate take skip collect cloned copied eq ne cmp partial_cmp hash fmt drop next peek write read flush lock
is_some is_none is_ok is_err replace swap append clear truncate drain starts_with ends_with chars bytes lines abs
sqrt sin cos tan atan2 powi round floor ceil to_bits to_le_bytes deref index add sub mul div neg not apply set
name kind id label update check run start end point points origin normal direction axis plane text value unit
is_finite is_default with is_zero count length width height angle radius matches resolve run_with build merge edges
faces place edit describe parts title key invert identity step frame as_slice as_mut_slice windows chunks into_inner
borrow borrow_mut read_to_end read_to_string is_dir is_file exists join_all concat copy_from_slice swap_remove
split_off last_mut first_mut to_vec to_lowercase to_uppercase as_bytes as_deref lines_of or_insert or_default
or_insert_with entry_or signum clamp hypot recip to_degrees to_radians total_cmp send recv spawn finish path kernel_of
leak drain_filter is_dir_empty contains_point group groups target source rows columns row column""".split())


WORKERS = min(8, os.cpu_count() or 1)
LINKING = None
TOKEN = re.compile(
    r"//[^\n]*|(?P<block>/\*)|(?<![A-Za-z0-9_])b?r(?P<hash>#*)\"|\"(?:[^\"\\]|\\.)*\"?"
    r"|'(?:\\u\{[0-9a-fA-F_]+\}|\\x[0-9a-fA-F]{2}|\\.|[^\\'])'", re.S)
NOT_LINE_END = re.compile(r"[^\n]")


@functools.lru_cache(maxsize=None)
def blank(src):
    """The source with comments and the contents of strings as spaces, the same length."""
    out, at = [], 0
    m = TOKEN.search(src)
    while m:
        a, b = m.span()
        keep_a = keep_b = 0                     # the quotes stay
        if m.group("block"):
            depth = 1
            while b < len(src) and depth:
                n = re.compile(r"/\*|\*/").search(src, b)
                b = n.end() if n else len(src)
                depth += 0 if not n else 1 if n.group(0) == "/*" else -1
        elif m.group("hash") is not None:
            close = '"' + m.group("hash")
            j = src.find(close, b)
            keep_a, b = b - a, len(src) if j < 0 else j + len(close)
            keep_b = 0 if j < 0 else len(close)
        elif not src.startswith("//", a):
            keep_a, keep_b = 1, 1 if b - a > 1 and src[b - 1] == src[a] else 0
        out += [src[at:a + keep_a], NOT_LINE_END.sub(" ", src[a + keep_a:b - keep_b]), src[b - keep_b:b]]
        at = b
        m = TOKEN.search(src, b)
    out.append(src[at:])
    return "".join(out)


PAIRS = {"{": re.compile(r"[{}]"), "(": re.compile(r"[()]"), "[": re.compile(r"[\[\]]")}
SPACE = re.compile(r"[\s;,]*")


def closing(text, i):
    """The index after the bracket that closes the one at i."""
    o = text[i]
    depth = 0
    for m in PAIRS[o].finditer(text, i):
        depth += 1 if m.group(0) == o else -1
        if depth == 0:
            return m.end()
    return len(text)


ITEM = re.compile(
    r"(?P<vis>pub(?:\s*\([^)]*\))?\s+)?(?:default\s+|unsafe\s+|async\s+|extern\s+\"\s*\"\s+|const\s+(?=fn|unsafe|async))*"
    r"(?P<kind>fn|struct|enum|union|trait|type|const|static|mod|use|impl|macro_rules!)(?=[\s<!{])\s*(?P<name>\w+)?")
IDENT = re.compile(r"[A-Za-z_]\w*")
PATH = re.compile(r"(?<![\w.:$])(?:::\s*)?((?:r#)?[A-Za-z_]\w*(?:\s*::\s*(?:<[^<>]*(?:<[^<>]*>[^<>]*)*>\s*::\s*)?[A-Za-z_]\w*)*)")


def use_tree(text, prefix=()):
    """(path, alias or '*') of each leaf of a use tree."""
    text = text.strip()
    out = []
    depth = 0
    parts, cur = [], ""
    for c in text:
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        if c == "," and depth == 0:
            parts.append(cur)
            cur = ""
        else:
            cur += c
    parts.append(cur)
    for p in parts:
        p = p.strip()
        if not p:
            continue
        k = p.find("{")
        if k >= 0:
            head = tuple(s.strip() for s in p[:k].split("::") if s.strip())
            out += use_tree(p[k + 1:p.rfind("}")], prefix + head)
            continue
        m = re.match(r"(.*?)\s+as\s+(\w+)$", p, re.S)
        alias = None
        if m:
            p, alias = m.group(1), m.group(2)
        segs = prefix + tuple(s.strip() for s in p.split("::") if s.strip())
        if segs[-1] == "self":
            segs = segs[:-1]
        if not segs:
            continue
        if segs[-1] == "*":
            out.append((segs[:-1], "*"))
        else:
            out.append((segs, alias or segs[-1]))
    return out


class File:
    def __init__(self, path, module, test):
        self.path, self.module, self.test = path, module, test
        self.lines = self.test_lines = 0
        self.text = ""
        self.methods = []  # (type, name, vis, trait or None, start, end)
        self.impls = []    # (type, trait, start, end)


class Crate:
    def __init__(self, root, crate="model", link=True):
        self.root = os.path.join(root, "core", crate)
        self.src = os.path.join(self.root, "src")
        self.files = {}
        self.defs = collections.defaultdict(dict)     # module -> name -> (file, kind, vis)
        self.imports = collections.defaultdict(dict)  # module -> name -> (path, vis, file)
        self.globs = collections.defaultdict(list)
        self.local = collections.defaultdict(dict)    # file -> names imported inside functions
        self.modfile = {}
        self.load("lib.rs", (), False)
        if not link:
            return
        self.below = self.names_below(root)
        self.edges = collections.defaultdict(set)     # (user, definer) -> items
        self.ambiguous = collections.defaultdict(set)  # (user, name) -> files
        self.link()

    # -- reading ------------------------------------------------------------------------------------------

    def load(self, rel, module, test):
        with open(os.path.join(self.src, rel), encoding="utf-8") as f:
            raw = f.read()
        fi = File(rel, module, test)
        self.files[rel] = fi
        fi.raw = raw
        fi.lines = raw.count("\n")
        text = blank(raw)
        # test-only items out
        for m in list(re.finditer(r"#\[cfg\((?:test|all\(test[^\]]*|any\(test[^\]]*)\)\]", text)):
            if "any(" in m.group(0):
                continue
            j = m.end()
            while True:
                k = re.compile(r"\s*#\[").match(text, j)
                if not k:
                    break
                j = closing(text, k.end() - 1)
            b = re.compile(r"[^;{]*[;{]").match(text, j)
            if not b:
                continue
            if text[b.end() - 1] == "{":
                e = closing(text, b.end() - 1)
                if not test:
                    fi.test_lines += text.count("\n", m.start(), e) + 1
                text = text[:m.start()] + re.sub(r"[^\n]", " ", text[m.start():e]) + text[e:]
        fi.text = text
        base = os.path.dirname(rel)
        stem = os.path.basename(rel)[:-3]
        child = base if stem in ("lib", "mod") else os.path.join(base, stem)
        self.modfile[module] = rel
        self.scan(fi, text, 0, len(text), module, child, test, base)

    def scan(self, fi, text, i, end, module, child, test, base):
        while i < end:
            i = SPACE.match(text, i).end()
            if i >= end:
                return
            attr = ""
            while text.startswith("#", i):
                k = text.find("[", i)
                e = closing(text, k)
                attr += fi.raw[i:e]
                i = e
                while i < end and text[i].isspace():
                    i += 1
            m = ITEM.match(text, i)
            if not m:
                # a macro call or something else: skip its body
                k = re.compile(r"[^;{(\[]*").match(text, i).end()
                if k >= end:
                    return
                i = closing(text, k) if text[k] in "{([" else k + 1
                continue
            kind, name, vis = m.group("kind"), m.group("name"), (m.group("vis") or "").strip()
            if kind == "use":
                e = text.find(";", i)
                body = text[text.find("use", m.start("kind")) + 3:e]
                for path, alias in use_tree(body):
                    if alias == "*":
                        self.globs[module].append((path, vis))
                    else:
                        self.imports[module][alias] = (path, vis, fi.path)
                i = e + 1
                continue
            if kind == "mod":
                k = re.compile(r"[^;{]*[;{]").match(text, m.end()).end() - 1
                is_test = test or "cfg(test)" in attr.replace(" ", "") or "cfg(any(test" in attr.replace(" ", "")
                if text[k] == ";":
                    pm = re.search(r'path\s*=\s*"([^"]+)"', attr)
                    if pm:
                        rel = os.path.normpath(os.path.join(base, pm.group(1)))
                    else:
                        rel = os.path.join(child, name + ".rs")
                        if not os.path.exists(os.path.join(self.src, rel)):
                            rel = os.path.join(child, name, "mod.rs")
                    self.defs[module][name] = (fi.path, "mod", vis)
                    if os.path.exists(os.path.join(self.src, rel)):
                        self.load(rel, module + (name,), is_test)
                    i = k + 1
                else:
                    e = closing(text, k)
                    self.defs[module][name] = (fi.path, "mod", vis)
                    self.modfile[module + (name,)] = fi.path
                    self.scan(fi, text, k + 1, e - 1, module + (name,), os.path.join(child, name), test, base)
                    i = e
                continue
            if kind == "impl":
                k = i
                depth = 0
                while text[k] != "{" or depth:
                    if text[k] in "([":
                        depth += 1
                    elif text[k] in ")]":
                        depth -= 1
                    k += 1
                head = text[m.end("kind"):k]
                e = closing(text, k)
                self.impl(fi, text, head, k, e, i)
                i = e
                continue
            if kind == "macro_rules!":
                self.defs[module][name] = (fi.path, "macro", vis)
                k = text.find("{", m.end())
                i = closing(text, k)
                continue
            if name:
                self.defs[module].setdefault(name, (fi.path, kind, vis))
            k = m.end()
            depth = 0
            while k < end:
                ch = text[k]
                if ch in "([":
                    k = closing(text, k)
                    continue
                if ch == ";" or ch == "{":
                    break
                k += 1
            if k >= end:
                return
            if kind == "trait" and text[k] == "{":
                e = closing(text, k)
                for fm in re.finditer(r"\bfn\s+(\w+)", text[k:e]):
                    fi.methods.append((name, fm.group(1), vis, name, k + fm.start(), k + fm.end()))
                i = e
                continue
            if text[k] == "{":
                i = closing(text, k)
                if kind in ("const", "static", "type"):
                    i = text.find(";", i) + 1
            else:
                i = k + 1

    def impl(self, fi, text, head, k, e, start):
        h = re.sub(r"\bwhere\b.*", "", head, flags=re.S).strip()
        if h.startswith("<"):
            depth = 0
            for j, c in enumerate(h):
                if c == "<":
                    depth += 1
                elif c == ">" and h[j - 1] != "-":
                    depth -= 1
                    if depth == 0:
                        h = h[j + 1:].strip()
                        break
        trait = None
        m = re.match(r"(.*?)\s+for\s+(.*)$", h, re.S)
        if m:
            trait, h = m.group(1).strip(), m.group(2).strip()
        t = re.match(r"&?(?:'\w+\s+)?(?:mut\s+)?((?:\w+\s*::\s*)*)(\w+)", h)
        ty = t.group(2) if t else h
        fi.impls.append((ty, trait, start, e))
        j = k + 1
        while j < e - 1:
            fm = re.compile(r"(pub(?:\s*\([^)]*\))?\s+)?(?:const\s+|unsafe\s+|async\s+)*fn\s+(\w+)").search(text, j, e)
            if not fm:
                break
            b = fm.end()
            while text[b] not in "{;":
                if text[b] in "([":
                    b = closing(text, b)
                else:
                    b += 1
            fe = closing(text, b) if text[b] == "{" else b + 1
            fi.methods.append((ty, fm.group(2), (fm.group(1) or "").strip(), trait, fm.start(), fe))
            j = fe

    def names_below(self, root):
        names = set()
        for c in BELOW:
            for d, _, fs in os.walk(os.path.join(root, "core", c, "src")):
                for f in fs:
                    if f.endswith(".rs"):
                        with open(os.path.join(d, f), encoding="utf-8") as h:
                            names.update(re.findall(r"\bfn\s+(\w+)", h.read()))
        return names

    # -- resolving ----------------------------------------------------------------------------------------

    def resolve(self, module, path, seen=()):
        """(file, item, vis) a path leads to, or None (another crate, a local name)."""
        if (module, path) in seen or len(seen) > 30:
            return None
        seen = seen + ((module, path),)
        path = list(path)
        cur = module
        first = True
        while path:
            s = path[0]
            if first and s == "crate":
                cur, path = (), path[1:]
                first = False
                continue
            if s == "self" and first:
                path = path[1:]
                first = False
                continue
            if s == "super":
                cur, path = cur[:-1], path[1:]
                first = False
                continue
            first = False
            d = self.defs[cur].get(s)
            if d:
                if d[1] == "mod":
                    if len(path) == 1:
                        return (self.modfile.get(cur + (s,)), "(module)", d[2])
                    cur, path = cur + (s,), path[1:]
                    continue
                return (d[0], s, d[2])
            im = self.imports[cur].get(s)
            if im:
                p = im[0]
                if p[0] not in ("crate", "self", "super") and p[0] == s and len(p) == 1:
                    return None
                return self.resolve(cur, tuple(p) + tuple(path[1:]), seen)
            for g, _ in self.globs[cur]:
                r = self.resolve(cur, tuple(g) + tuple(path), seen)
                if r:
                    return r
            return None
        return None

    def link(self):
        prod = [f for f in self.files.values() if not f.test and f.path != "lib.rs"]
        methods = collections.defaultdict(set)
        by_type = collections.defaultdict(functools.partial(collections.defaultdict, list))
        for f in prod:
            for ty, name, vis, trait, *_ in f.methods:
                methods[name].add(f.path)
                if trait is None or trait == ty:
                    by_type[ty][name].append(f.path)
        self.by_type, self.method_files = by_type, methods
        self.prod = {f.path: f.lines - f.test_lines for f in prod}
        global LINKING
        LINKING = self                                     # the forked workers read it; nothing is sent to them
        with multiprocessing.get_context("fork").Pool(WORKERS) as pool:
            for edges, ambiguous in pool.imap_unordered(linked, [[f.path for f in prod[k::4 * WORKERS]] for k in range(4 * WORKERS)]):
                for k, v in edges.items():
                    self.edges[k] |= v
                for k, v in ambiguous.items():
                    self.ambiguous[k] |= v

    def link_files(self, paths):
        """The edges from these files."""
        by_type, methods = self.by_type, self.method_files
        edges, ambiguous = collections.defaultdict(set), collections.defaultdict(set)
        for path in paths:
            f = self.files[path]
            text = f.text
            used = collections.defaultdict(set)
            local = {}
            for m in re.finditer(r"\buse\s+([^;]+);", text):
                for p, a in use_tree(m.group(1)):
                    if a != "*":
                        local.setdefault(a, p)
            body = re.sub(r"\buse\s+[^;]+;", lambda m: re.sub(r"[^\n]", " ", m.group(0)), text)
            for m in set(PATH.findall(body)):
                segs = tuple(s.strip() for s in re.sub(r"<[^:]*?>\s*(?=::)|<.*>", "", m).split("::") if s.strip())
                if not segs or segs[0] in ("Self", "std", "serde", "Some", "Ok", "Err", "None"):
                    continue
                tries = [segs]
                if segs[0] in local:
                    tries.insert(0, tuple(local[segs[0]]) + segs[1:])
                for t in tries:
                    r = self.resolve(f.module, t)
                    if r and r[0]:
                        if r[1] == "(module)":
                            break
                        used[r[0]].add(r[1])
                        break
            spans = sorted((s, e, ty) for ty, trait, s, e in f.impls)

            def method_of(ty, name):
                """The file of a type's method; two types of one name: the type this file means."""
                found = by_type[ty].get(name, ()) if ty in by_type else ()
                if len(set(found)) < 2 or f.path in found:
                    return f.path if f.path in found else found[0] if found else None
                r = self.resolve(f.module, tuple(local.get(ty, (ty,))))
                return r[0] if r and r[0] in found else found[0] if r is None else None

            for m in re.finditer(r"(\bself\s*)?(?:\.|\b([A-Z]\w*)\s*::\s*)\s*(\w+)\s*(?:::\s*<[^()]*?>\s*)?\(", body):
                name = m.group(3)
                own, ty = m.group(1), m.group(2)
                target = None
                if own or ty == "Self":
                    t = next((t for s, e, t in spans if s <= m.start() < e), None)
                    target = method_of(t, name)
                    if target is None and own:
                        t = {"DocState": "DocState", "Document": "Document"}.get(t)
                elif ty:
                    target = method_of(ty, name)
                    if target is None:
                        continue
                if target is None:
                    recv = body[max(0, m.start() - 40):m.start() + 1]
                    r = re.search(r"(\w+)\s*\.?$", recv)
                    word = r.group(1) if r else ""
                    if word in ("document", "doc"):
                        target = method_of("Document", name)
                    elif word == "state":
                        target = method_of("DocState", name)
                if target is None:
                    fs = methods.get(name)
                    if not fs or name in STD:
                        continue
                    if f.path in fs:
                        continue
                    if len(fs) > 1 or name in self.below:
                        ambiguous[(f.path, name)] |= fs
                        continue
                    target = next(iter(fs))
                used[target].add("." + name)
            for t, items in used.items():
                if t != f.path and t in self.files and not self.files[t].test and t != "lib.rs":
                    edges[(f.path, t)] |= items
        return edges, ambiguous


def linked(paths):
    return LINKING.link_files(paths)


def scc(nodes, succ):
    index, low, stack, on, out = {}, {}, [], set(), []
    counter = [0]
    for root in nodes:
        if root in index:
            continue
        work = [(root, iter(succ.get(root, ())))]
        index[root] = low[root] = counter[0]
        counter[0] += 1
        stack.append(root)
        on.add(root)
        while work:
            v, it = work[-1]
            for w in it:
                if w not in index:
                    index[w] = low[w] = counter[0]
                    counter[0] += 1
                    stack.append(w)
                    on.add(w)
                    work.append((w, iter(succ.get(w, ()))))
                    break
                if w in on:
                    low[v] = min(low[v], index[w])
            else:
                work.pop()
                if work:
                    low[work[-1][0]] = min(low[work[-1][0]], low[v])
                if low[v] == index[v]:
                    comp = []
                    while True:
                        w = stack.pop()
                        on.discard(w)
                        comp.append(w)
                        if w == v:
                            break
                    out.append(comp)
    return out


def main():
    root = sys.argv[1]
    c = Crate(root)
    total = sum(f.lines for f in c.files.values())
    prod = sum(c.prod.values()) + c.files["lib.rs"].lines
    print("files %d (test files %d), lines %d, production %d in %d files, test files %d, inline tests %d" % (
        len(c.files), sum(f.test for f in c.files.values()), total, prod, len(c.prod) + 1,
        sum(f.lines for f in c.files.values() if f.test), sum(f.test_lines for f in c.files.values() if not f.test)))
    on_disk = set()
    for d, _, fs in os.walk(c.src):
        on_disk.update(os.path.relpath(os.path.join(d, x), c.src) for x in fs if x.endswith(".rs"))
    print("not reached by a mod line:", sorted(on_disk - set(c.files))[:10])
    top = collections.Counter()
    cnt = collections.Counter()
    for p, n in c.prod.items():
        k = p.split("/")[0].replace(".rs", "")
        top[k] += n
        cnt[k] += 1
    for k, n in top.most_common(60):
        print("  %7d %4d %s" % (n, cnt[k], k))
    succ = collections.defaultdict(set)
    for (a, b), items in c.edges.items():
        succ[a].add(b)
    comps = sorted(scc(list(c.prod), succ), key=lambda x: -sum(c.prod[p] for p in x))
    print("file cycles:", [(len(x), sum(c.prod[p] for p in x)) for x in comps if len(x) > 1][:8])
    msucc = collections.defaultdict(set)
    for a, b in c.edges:
        x, y = (p.split("/")[0].replace(".rs", "") for p in (a, b))
        if x != y:
            msucc[x].add(y)
    mc = sorted(scc(list(top), msucc), key=lambda x: -sum(top[p] for p in x))
    print("module cycles:", [(len(x), sum(top[p] for p in x)) for x in mc if len(x) > 1][:5])
    print("edges %d, ambiguous method uses %d" % (len(c.edges), len(c.ambiguous)))
    if "--json" in sys.argv:
        with open(sys.argv[sys.argv.index("--json") + 1], "w") as f:
            json.dump({"prod": c.prod, "edges": [[a, b, sorted(i)] for (a, b), i in sorted(c.edges.items())],
                       "ambiguous": [[a, n, sorted(fs)] for (a, n), fs in sorted(c.ambiguous.items())]}, f)


if __name__ == "__main__":
    main()
