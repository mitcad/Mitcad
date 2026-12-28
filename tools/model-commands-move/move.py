#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Moves one piece of core/model into a crate of its own (mitcad#6410, README.md).

  python3 -I move.py WORKTREE PIECE.piece [--check]

PIECE.piece says the crate, the way (lower: the model depends on the new crate and re-exports it at the old
paths; upper: the new crate depends on the model, its `impl Document` blocks become extension traits, as in
core/model-build), the files and the few items that change sides. The script reads the newest dev itself, so it
is run again at the merge instead of being rebased by hand. It refuses (exit 2, nothing written) when a listed
file is gone, or when dev has grown a reference that goes the wrong way: it then prints the item and its users.
--check stops there.

Text only. It compiles nothing: what it cannot see (inferred types, a glob of another crate, a macro's own
names) the bundle's compile finds. Run `cargo fmt` afterwards.
"""
import collections
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import check_set  # noqa: E402
import graph  # noqa: E402

LICENCE = "// SPDX-License-Identifier: MIT\n"
GONE = "//@gone "
WORD = re.compile(r"[A-Za-z_]\w*")


def read_piece(path):
    p = {"files": [], "extract": [], "tests": [], "doc": [], "free": set(), "open": set()}
    with open(path) as f:
        for line in f:
            line = line.split("#")[0].strip()
            if not line:
                continue
            k, _, v = line.partition(" ")
            v = v.strip()
            if k in ("crate", "way", "describe"):
                p[k] = v
            elif k == "file":
                p["files"].append(v)
            elif k == "test":
                p["tests"].append(v)
            elif k == "doc":
                p["doc"].append(v)
            elif k == "free":         # a match by name only, looked at by a person: no real reference
                p["free"].add(tuple(v.split("::")))
            elif k == "open":         # Type::method: read in the source, as its name alone does not tell its type
                p["open"].add(tuple(v.split("::")))
            elif k == "extract":      # SRC::A,B -> DEST [| header line | header line]
                what, _, rest = v.partition("->")
                dest, *head = [x.strip() for x in rest.split("|")]
                src, _, names = what.strip().partition("::")
                p["extract"].append((src, names.split(","), dest, head))
            else:
                sys.exit("%s: unknown line: %s" % (path, line))
    return p


def use_lines(leaves, vis="", pad=""):
    """`use` lines for (path, alias or '*') leaves, one line for each parent path."""
    by = collections.OrderedDict()
    for q, a in leaves:
        last = "*" if a == "*" else q[-1] + ("" if a == q[-1] else " as " + a)
        by.setdefault(tuple(q) if a == "*" else tuple(q[:-1]), []).append(last)
    out = []
    for parent, names in by.items():
        head = "::".join(parent) + "::" if parent else ""
        names = sorted(dict.fromkeys(names))
        out.append("%s%suse %s%s;" % (pad, vis, head, names[0] if len(names) == 1 else "{%s}" % ", ".join(names)))
    return "\n".join(out)


def refuse(lines):
    for x in lines:
        print("move.py: " + x, file=sys.stderr)
    sys.exit(2)


class Mover:
    def __init__(self, worktree, piece):
        self.wt, self.p = worktree, piece
        self.way = piece["way"]
        self.crate = piece["crate"]                     # core/<crate>, mitcad-<crate>
        self.lib = "mitcad_" + self.crate.replace("-", "_")
        self.c = graph.Crate(worktree)
        self.src = self.c.src
        self.dst = os.path.join(worktree, "core", self.crate, "src")
        self.moved = set(piece["files"])
        self.tests = set(piece["tests"])
        self.text = {p: f.raw for p, f in self.c.files.items()}
        self.modof = {f.module: p for p, f in self.c.files.items()}
        self.extracted = {}                             # (src file, name) -> module of its new home
        self.expose = collections.defaultdict(set)      # upper: module -> names the model must show
        self.problems = []
        self.others = {}
        self.gated = set()                              # the test-only modules the tests read
        # Files whose private fields and methods a moved file sees as a module inside theirs.
        self.parents = set()
        for p in self.moved:
            m = self.c.files[p].module
            for k in range(len(m)):
                self.parents.add(self.modof.get(m[:k], "lib.rs"))
        self.comments = {}                              # moved file -> the comment its module had
        self.shown = collections.defaultdict(list)      # module -> what it re-exported of the moved files
        self.above = "for_" + self.crate.replace("-", "_")
        # Types a macro writes, which the text does not show as items.
        self.made_by_macro = {("features",): {"FeatureDef"}}
        for module, names in self.made_by_macro.items():
            for n in names:
                self.c.defs[module].setdefault(n, (self.c.modfile[module], "enum", "pub"))

    # -- before anything is written -------------------------------------------------------------------------

    def check(self):
        gone = sorted((self.moved | self.tests) - set(self.c.files))
        bad = ["not there any more: %s (renamed or removed on dev? correct the .piece file)" % g for g in gone]
        if gone:
            refuse(bad)
        self.tests |= set(check_set.owned_tests(self.c, self.moved))
        free = set(self.p["free"])
        for src, names, dest, _ in self.p["extract"]:
            for n in names:
                free.add((src, n))
                for f in (self.c.files[src],):
                    for ty, m, *_ in f.methods:
                        if ty == n:
                            free.add((src, "." + m))
                self.extracted[(src, n)] = tuple(dest[:-3].split("/"))
        have = {(x[0], x[1]) for f in self.c.files.values() for x in f.methods}
        bad += ["no such method any more: %s::%s" % x for x in sorted(self.p["open"] - have)]
        r = check_set.problems(self.c, self.way, self.moved, free)
        by = collections.defaultdict(set)
        for d, i, u in r["broken"]:
            by[(d, i)].add(u)
        for (d, i), u in sorted(by.items()):
            bad.append("wrong way: %s :: %s is used by %s" % (d, i, ", ".join(sorted(u)[:5])))
        bad += ["macro over the line: " + x for x in r["macro"]]
        taken = {n for _, names, _, _ in self.p["extract"] for n in names}
        for o in r["orphan"]:
            m = re.search(r"impl (?:.* for )?(\w+) \(", o)
            if self.way == "upper" and m.group(1) in ("Document", "DocState", "CamState") and " for " not in o:
                continue
            if m.group(1) not in taken:
                bad.append("impl away from its type: " + o)
        if bad:
            refuse(bad)
        # new files beside the moved ones: a person decides
        dirs = {os.path.dirname(p) for p in self.moved if os.path.dirname(p)}
        for p in sorted(self.c.prod):
            d = os.path.dirname(p)
            if d in dirs and p not in self.moved and all(q in self.moved for q in self.c.prod
                                                         if os.path.dirname(q) == d and q != p):
                print("note: %s is not in the piece, all its neighbours are" % p)
        print("%s: %d files and %d test files, %d production lines" % (
            self.crate, len(self.moved), len(self.tests), sum(self.c.prod[p] for p in self.moved)))

    # -- names ----------------------------------------------------------------------------------------------

    def going(self, file):
        return file in self.moved or file in self.tests

    def locate(self, module, path, seen=()):
        """('ext', path) | ('item', module, name) | ('mod', module) | None"""
        path = list(path)
        cur, first = module, True
        while path:
            s = path[0]
            if first and s in ("crate", "self", "super"):
                cur = () if s == "crate" else cur if s == "self" else cur[:-1]
                path.pop(0)
                while path and path[0] == "super":
                    cur = cur[:-1]
                    path.pop(0)
                first = False
                continue
            d = self.c.defs[cur].get(s)
            if d and d[1] == "mod":
                cur = cur + (s,)
                path.pop(0)
                first = False
                continue
            if d:
                return ("item", cur, s)
            im = self.c.imports[cur].get(s)
            if im and (cur, s) not in seen:
                p = im[0]
                if p[0] not in ("crate", "self", "super") and p[0] not in self.c.defs[cur] \
                        and not (p[0] in self.c.imports[cur] and p[0] != s):
                    return ("ext", tuple(p) + tuple(path[1:]))
                return self.locate(cur, tuple(p) + tuple(path[1:]), seen + ((cur, s),))
            for g, _ in self.c.globs[cur]:
                if (cur, g) in seen:
                    continue
                r = self.locate(cur, tuple(g) + tuple(path), seen + ((cur, g),))
                if r and (r[0] == "item" or r[0] == "ext" and self.crate_has(r[1])):
                    return r
            if s in self.made_by_macro.get(cur, ()):
                return ("item", cur, s)
            if first and s in ("mitcad_model_base", "std", "core", "serde", "serde_json") or first and s.startswith("mitcad_"):
                return ("ext", tuple(path))
            return None
        return ("mod", cur)

    def crate_has(self, path):
        """Whether another crate of the workspace names path's last word in a public item (a glob's names)."""
        d = os.path.join(self.wt, "core", path[0].replace("mitcad_", "").replace("_", "-"), "src")
        if d not in self.others:
            text = ""
            for b, _, fs in os.walk(d):
                for f in fs:
                    if f.endswith(".rs"):
                        with open(os.path.join(b, f), encoding="utf-8") as h:
                            text += h.read()
            self.others[d] = set(re.findall(r"\bpub (?:const |unsafe )*(?:fn|struct|enum|trait|type|const|static) (\w+)", text))
            self.others[d] |= {w for m in re.finditer(r"\bpub use ([^;]+);", text) for w in WORD.findall(m.group(1))}
        return path[-1] in self.others[d]

    def needs(self):
        """(module, name) every moved file reads through a module that is not moved, with where it leads."""
        need = collections.OrderedDict()
        for p in sorted(self.moved | self.tests):
            f = self.c.files[p]
            body = graph.blank(f.raw)
            spans = []
            for m in re.finditer(r"\bmod\s+(\w+)\s*\{", body):
                spans.append((m.start(), graph.closing(body, m.end() - 1), m.group(1)))
            here = lambda at: f.module + tuple(n for s, e, n in spans if s < at < e)  # noqa: E731
            uses, local = [], {}
            for m in re.finditer(r"\buse\s+([^;]+);", body):
                for q, a in graph.use_tree(m.group(1)):
                    uses.append((here(m.start()), tuple(q), a))
                    if a != "*":
                        local[a] = (here(m.start()), tuple(q))
            plain = re.sub(r"\buse\s+[^;]+;", lambda m: re.sub(r"[^\n]", " ", m.group(0)), body)
            for m in re.finditer(r"(?<![\w.])([A-Za-z_]\w*(?:\s*::\s*[A-Za-z_]\w*)+)", plain):
                q = tuple(x.strip() for x in m.group(1).split("::"))
                if q[0] in ("crate", "super", "self"):
                    uses.append((here(m.start()), q, q[-1]))
                elif q[0] in local and local[q[0]][1][0] in ("crate", "super", "self"):
                    uses.append((local[q[0]][0], local[q[0]][1] + q[1:], q[-1]))
                else:                                    # an import of the parent this file has by a glob
                    for module, g, a in list(uses):
                        r = self.locate(module, g) if a == "*" else None
                        im = self.c.imports[r[1]].get(q[0]) if r and r[0] == "mod" else None
                        if im and im[0][0] in ("crate", "super", "self"):
                            uses.append((r[1], im[0] + q[1:], q[-1]))
            words = set(WORD.findall(plain))
            for module, q, a in uses:
                if a == "*":
                    r = self.locate(module, q)
                    if r and r[0] == "mod" and not self.going(self.c.modfile.get(r[1], "")):
                        for n in sorted(words & (set(self.c.defs[r[1]]) | set(self.c.imports[r[1]]))):
                            need[(r[1], n)] = None
                    continue
                cur, q = module, list(q)
                first, followed = True, set()
                while q:
                    s = q[0]
                    if first and s == "crate":
                        cur = ()
                    elif s == "super":
                        cur = cur[:-1]
                    elif s == "self" and first:
                        pass
                    elif first and s not in ("crate", "super", "self"):
                        break
                    elif self.going(self.c.modfile.get(cur, "")):
                        d = self.c.defs[cur].get(s)
                        im = self.c.imports[cur].get(s)
                        if d and d[1] == "mod":
                            cur = cur + (s,)
                        elif not d and im and im[0][0] in ("crate", "super", "self") and (cur, s) not in followed:
                            followed.add((cur, s))       # through what a moved file imports
                            q = list(im[0]) + q[1:]
                            first = True
                            continue
                        else:
                            break
                    else:
                        d = self.c.defs[cur].get(s)
                        if d and d[1] == "mod" and cur + (s,) in self.c.modfile and d[0] == self.c.modfile.get(cur):
                            cur = cur + (s,)
                        else:
                            need[(cur, s)] = None
                            break
                    first = False
                    q.pop(0)
        out = collections.OrderedDict()
        for module, name in need:
            r = self.locate(module, ("self", name))
            if r is None:
                self.problems.append("no home found for %s::%s" % ("::".join(("crate",) + module), name))
                continue
            out[(module, name)] = r
        return out

    # -- edits of one text ----------------------------------------------------------------------------------

    def widen_all(self, p):
        self.text[p] = re.sub(r"\bpub\s*\((?:crate|super|in [\w:]+)\)", "pub", self.text[p])

    def item_span(self, p, name, kinds="fn|struct|enum|union|trait|type|const|static"):
        """The span of a top-level item with its attributes and documentation."""
        text = graph.blank(self.text[p])
        depth_ok = lambda i: text.count("{", 0, i) == text.count("}", 0, i)  # noqa: E731
        for m in re.finditer(r"(?:pub(?:\s*\([^)]*\))?\s+)?(?:const\s+|unsafe\s+)*(?:%s)\s+%s\b" % (kinds, name), text):
            if depth_ok(m.start()) and not text[:m.start()].rstrip().endswith("pub"):
                k = re.compile(r"[^;{]*[;{]").match(text, m.end()).end() - 1
                e = graph.closing(text, k) if text[k] == "{" else k + 1
                return self.with_docs(self.text[p], m.start()), e, m.start()
        return None

    @staticmethod
    def with_docs(raw, start):
        s = raw.rfind("\n", 0, start) + 1
        while s > 0:
            prev = raw.rfind("\n", 0, s - 1) + 1
            line = raw[prev:s].strip()
            if line.startswith(("///", "#[", "//")) and not line.startswith("//!"):
                s = prev
            else:
                break
        return s

    def widen_item(self, p, name):
        """Makes a top-level item of a staying file `pub`, and what its signature names."""
        if (p, name) in self.widened or p == "lib.rs":
            return
        self.widened.add((p, name))
        span = self.item_span(p, name)
        if span is None:
            return
        s, e, at = span
        raw = self.text[p]
        m = re.compile(r"(pub(?:\s*\([^)]*\))?\s+)?").match(raw, at)
        if (m.group(1) or "").strip() != "pub":
            self.text[p] = raw[:s] + self.hidden(raw, s, at) + "pub " + raw[m.end():]
        self.widen_interface(p, name, at, e)

    def widen_interface(self, p, name, at, e):
        """What an opened item shows: its signature, its public fields, its variants, a trait's and its own public methods."""
        text = graph.blank(self.c.files[p].raw)
        span = self.raw_span(p, name)
        if span is None:
            return
        s, e = span
        k = text.find("{", s, e)
        head = text[s:k if k > 0 else e]
        kind = re.search(r"\b(fn|struct|enum|union|trait|type|const|static)\s+%s\b" % name, text[s:e]).group(1)
        if kind in ("const", "static"):
            head = head.split("=")[0]
        shown = [head]
        if k > 0 and kind == "enum":
            shown.append(text[k:e])
        elif k > 0 and kind == "trait":
            shown += re.findall(r"\bfn\s[^;{]*", text[k:e]) + re.findall(r"\b(?:type|const)\s[^;=]*", text[k:e])
        elif k > 0 and kind in ("struct", "union"):
            shown += re.findall(r"^\s*pub\s+\w+\s*:([^\n]*)", text[k:e], re.M)
        self.widen_words(p, "\n".join(shown))
        if kind in ("struct", "enum", "union"):
            for q, f in self.c.files.items():
                if f.test or self.going(q):
                    continue
                for ty, n, v, trait, a, b in f.methods:
                    if ty == name and trait is None and v == "pub":
                        self.widen_words(q, re.match(r"[^{;]*", f.text[a:b]).group(0))

    def raw_span(self, p, name):
        """(start, end) of a top-level item in the file as it was read."""
        kept, self.text[p] = self.text[p], self.c.files[p].raw
        span = self.item_span(p, name)
        self.text[p] = kept
        return (span[2], span[1]) if span else None

    @staticmethod
    def hidden(raw, s, at):
        head = raw[s:at]
        indent = re.match(r"\s*", raw[raw.rfind("\n", 0, at) + 1:at]).group(0)
        lead = head[:len(head) - len(indent)] if indent else head
        return lead + indent + "#[doc(hidden)]\n" + indent

    def widen_words(self, p, signature):
        module = self.c.files[p].module
        for q in graph.types_in(graph.blank(signature)):
            r = self.locate(module, q if q[0] in ("crate", "self", "super") else ("self",) + q)
            if r and r[0] == "item":
                home = self.c.defs[r[1]][r[2]]
                if not self.going(home[0]) and home[2] != "pub":
                    self.widen_item(home[0], r[2])

    def widen_methods_and_fields(self):
        """Methods and fields of the model's types that the upper files use by name."""
        called, fields, whole = set(), set(), set()
        for p in self.moved | self.tests:
            body = graph.blank(self.c.files[p].raw)
            called |= set(re.findall(r"(?:\.|::)\s*(\w+)\s*(?:::\s*<[^()]*>\s*)?\(", body))
            called |= set(re.findall(r"::\s*(\w+)\b", body))
            fields |= set(WORD.findall(body))         # also the shorthand of a literal or a pattern
            whole |= self.completed(body)
        near = {b for (a, b) in self.c.edges if a in self.moved} | {"document.rs"}
        near |= {p for p, f in self.c.files.items() if not f.test and any((x[0], x[1]) in self.p["open"] for x in f.methods)}
        for module, names in self.c.defs.items():
            near |= {names[n][0] for n in whole if n in names and names[n][1] == "struct"
                     and not self.going(names[n][0])}
        for p in sorted(near - self.moved):
            f = self.c.files[p]
            names = {(ty, n) for ty, n, v, trait, *_ in f.methods if trait is None and v != "pub" and n in called}
            own = {n for q in self.moved for ty, n, *_ in self.c.files[q].methods}
            names |= {(ty, n) for ty, n, v, trait, *_ in f.methods if trait is None and v != "pub" and (ty, n) in self.p["open"]}
            for ty, n in sorted(names):
                # another type's method: only where an upper file is seen to call this file's
                if (ty, n) not in self.p["open"] and ty not in ("Document", "DocState") and (n in own or not any(
                        "." + n in items for (a, b), items in self.c.edges.items() if b == p and a in self.moved)):
                    continue
                pat = re.compile(r"^([ \t]+)((?:pub\s*\([^)]*\)\s+)?)((?:const\s+|unsafe\s+)*fn\s+%s\b)" % n, re.M)
                raw = self.text[p]
                masked = graph.blank(raw)
                signatures = []
                for m in reversed(list(pat.finditer(masked))):
                    at = m.end(1)
                    s = self.with_docs(raw, at)
                    k = masked.find("{", m.end())
                    raw = raw[:s] + self.hidden(raw, s, at) + "pub " + raw[at + len(m.group(2)):]
                    signatures.append(masked[m.end():k])
                self.text[p] = raw
                for x in signatures:         # after the edits: it edits the same text
                    self.widen_words(p, x)
            self.widen_fields(p, fields, whole)

    @staticmethod
    def completed(body):
        """The types of the struct literals that end in `..other`: every field of them must be seen."""
        out = set()
        for m in re.finditer(r"\.\.(?=[\w(*&])", body):
            if not re.search(r"[,{]\s*$", body[max(0, m.start() - 200):m.start()]):
                continue                                 # a range
            depth, i = 0, m.start()
            while i > 0:
                i -= 1
                if body[i] in "})]":
                    depth += 1
                elif body[i] in "{([":
                    if depth == 0:
                        break
                    depth -= 1
            head = re.search(r"([A-Z]\w*)\s*$", body[max(0, i - 80):i])
            if body[i] == "{" and head:
                out.add(head.group(1))
        return out

    def widen_fields(self, p, fields, whole):
        raw = self.text[p]
        masked = graph.blank(raw)
        edits, types = [], []
        for m in re.finditer(r"^\s*(?:pub(?:\s*\([^)]*\))?\s+)?struct\s+(\w+)[^;{(]*\{", masked, re.M):
            e = graph.closing(masked, m.end() - 1)
            for fm in re.finditer(r"^([ \t]+)(pub\s*\([^)]*\)\s+)?(\w+)\s*:(?!:)([^\n]*)", masked[m.end():e], re.M):
                if m.group(1) in whole and "pub" not in (fm.group(2) or "") + fm.group(3) and fm.group(3) != "pub" or \
                        m.group(1) in whole and fm.group(2) or \
                        fm.group(3) in fields and (p in self.parents or fm.group(2)):
                    at = m.end() + fm.end(1)
                    edits.append((at, len(fm.group(2) or "")))
                    end = masked.find("\n", m.end() + fm.end(4))
                    types.append(masked[m.end() + fm.start(4):end])
        for at, n in sorted(edits, reverse=True):
            raw = raw[:at] + "pub " + raw[at + n:]
        self.text[p] = raw
        for t in types:
            self.widen_words(p, t)

    # -- `impl Document` into extension traits --------------------------------------------------------------

    def traits(self, p):
        raw = self.text[p]
        text = graph.blank(raw)
        stem = "".join(x.capitalize() for x in re.split(r"[/_]", p[:-3]) if x not in ("document", "mod"))
        out, last, made = [], 0, []
        count = collections.Counter()
        test = re.search(r"#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*mod\s", text)
        for m in re.finditer(r"^impl(<K: Kernel>)?\s+(crate::(?:document::)?)?(Document<K>|DocState|CamState)\s*\{", text, re.M):
            if test and m.start() > test.start():
                break
            end = graph.closing(text, m.end() - 1)
            gen, use = ("<K: Kernel>", "<K>") if m.group(1) else ("", "")
            of = {"DocState": "State", "CamState": "Cam"}.get(m.group(3), "")   # whose methods, in the trait's name
            count[of] += 1
            suffix = "" if count[of] == 1 else str(count[of])
            groups = {"Commands": [], "Ops": []}
            i = m.end()
            while True:
                fm = re.compile(r"(pub(?:\s*\([^)]*\))?\s+)?((?:const\s+|unsafe\s+|async\s+)*)fn\s+(\w+)").search(text, i, end)
                if not fm:
                    rest = text[i:end - 1].strip()
                    if rest:
                        self.problems.append("%s: left in an impl block: %s" % (p, rest[:60]))
                    break
                b = fm.end()
                while text[b] not in "{;":
                    b = graph.closing(text, b) if text[b] in "([" else b + 1
                fe = graph.closing(text, b)
                if fm.group(2).strip():
                    self.problems.append("%s: %sfn %s cannot be a trait's method" % (p, fm.group(2), fm.group(3)))
                head = raw[i:fm.start()].strip("\n")
                sig = self.signature(raw[fm.start():b], text[fm.start():b])
                body = raw[fm.start() + len(fm.group(1) or ""):fe]
                docs = [x for x in head.split("\n")]
                allow = [x for x in docs if x.strip().startswith(("#[allow", "#[expect", "#[cfg"))]
                notes = [x for x in docs if not x.strip().startswith(("///", "#["))]
                kind = "Commands" if (fm.group(1) or "").strip() == "pub" else "Ops"
                groups[kind].append(("\n".join(x for x in docs if x.strip().startswith(("///", "#["))) + "\n    " + sig + ";\n",
                                     "\n".join([x for x in notes if x.strip()] + allow) + "\n    " + body + "\n"))
                i = fe
            block = ""
            for kind, vis in (("Commands", "pub"), ("Ops", "pub(crate)")):
                if not groups[kind]:
                    continue
                name = stem + of + kind + suffix
                made.append((kind, name))
                what = "The document's methods of this file, an extension trait: the commands live above the model."
                if kind == "Ops":
                    what = "This crate's own part of the methods above."
                block += "/// %s\n%s trait %s%s {\n%s}\n\nimpl%s %s%s for %s {\n%s}\n\n" % (
                    what, vis, name, gen, "\n".join(g[0] for g in groups[kind]),
                    gen, name, use, (m.group(2) or "") + m.group(3), "\n".join(g[1] for g in groups[kind]))
            out.append(raw[last:m.start()] + block)
            last = end
        out.append(raw[last:])
        self.text[p] = "".join(out)
        return made

    @staticmethod
    def signature(raw, text):
        raw = re.sub(r"^pub(?:\s*\([^)]*\))?\s+", "", raw).rstrip()
        k = raw.find("(")
        head, args = raw[:k + 1], raw[k + 1:]
        args = re.sub(r"(^|,|\n)(\s*)mut\s+(\w+\s*:)", r"\1\2\3", args)
        count = [0]

        def plain(m):
            count[0] += 1
            return "%s%sarg_%d: (" % (m.group(1), m.group(2), count[0])

        args = re.sub(r"(^|,|\n)(\s*)\([\w\s,]+\)\s*:\s*\(", plain, args)
        return head + args

    # -- the new crate --------------------------------------------------------------------------------------

    def new_modules(self, need):
        """The texts of the parents the moved files had: they declare the moved children and show the names
        the children read through them."""
        names = collections.defaultdict(list)
        for (module, name), r in need.items():
            if name in ("testing", "test_support") and not module or module[:1] in (("testing",), ("test_support",)):
                self.gated.add(module[0] if module else name)
                continue
            if r[0] == "ext":
                path = "::".join(r[1])
            elif r[0] == "mod":
                if self.going(self.c.modfile.get(r[1], "")):
                    path = "crate::" + "::".join(r[1])
                else:
                    continue
            else:
                home, _, _ = self.c.defs[r[1]][r[2]]
                if (home, r[2]) in self.extracted:
                    base = "crate::" if self.way == "lower" else "mitcad_model::"
                    path = base + "::".join(self.extracted[(home, r[2])]) + "::" + r[2]
                elif self.going(home):
                    path = "crate::" + "::".join(r[1] + (r[2],))
                elif self.way == "lower":
                    self.problems.append("%s is needed below but stays above" % "::".join(r[1] + (r[2],)))
                    continue
                else:
                    self.expose[r[1]].add(r[2])
                    path = "mitcad_model::internal::%s::" % self.above + "::".join(r[1] + (r[2],))
            if path == "crate::" + "::".join(module + (name,)):
                continue
            names[module].append((tuple(path.split("::")), name))
        children = collections.defaultdict(list)
        for p in sorted(self.moved | self.tests):
            m = self.c.files[p].module
            parent = self.modof_parent(m[:-1])
            if not self.going(parent):
                attr = self.comments.get(p, "") + ("#[cfg(test)]\n" if self.c.files[p].test else "")
                plain = "/".join(m)
                if p not in (plain + ".rs", plain + "/mod.rs"):      # the model declares it with #[path]
                    attr += '#[path = "%s"]\n' % os.path.relpath(p, "/".join(m[:-1]) or ".")
                children[m[:-1]].append((m[-1], "%s%smod %s;" % (attr, "" if self.c.files[p].test else "pub ", m[-1])))
        for module, leaves in self.shown.items():
            taken = {a for _, a in leaves}
            names[module] = [x for x in names[module] if x[1] not in taken]
        nodes = set(names) | set(children)
        for n in list(nodes):
            for k in range(len(n)):
                nodes.add(n[:k])
        files = {}

        def show(module, inline):
            body = []
            for _, x in sorted(set(children.get(module, []))):
                body.append(x)
            if self.shown.get(module):
                body.append(use_lines(sorted(set(self.shown[module])), "pub "))
            if names.get(module):
                if body:
                    body.append("")
                if not inline:
                    body.append("// What this crate's files read of the model and of the crates below it, at the paths they had there.")
                for x in use_lines(sorted(set(names[module])), "pub(crate) ").split("\n"):
                    body.append("#[allow(unused_imports)]\n" + x)
            for n in sorted(x for x in nodes if len(x) == len(module) + 1 and x[:-1] == module):
                holds = any(c[:len(n)] == n for c in children)
                if holds:
                    files["/".join(n) + "/mod.rs"] = LICENCE + (
                        "//! The part of `mitcad_model::%s` that lives in this crate.\n\n" % "::".join(n)) + show(n, False)
                    body.append("pub mod %s;" % n[-1])
                else:
                    body.append("pub(crate) mod %s {\n%s}" % (n[-1], show(n, True)))
            return "\n".join(body) + "\n"

        root = show((), False)
        return root, files

    def modof_parent(self, module):
        while module and module not in self.modof:
            module = module[:-1]
        return self.modof.get(module, "lib.rs")

    # -- the model's side -----------------------------------------------------------------------------------

    def drop_modules(self):
        for p in sorted(self.moved | self.tests):
            m = self.c.files[p].module
            parent = self.c.modfile.get(m[:-1], "lib.rs")
            if self.going(parent):
                continue
            pat = re.compile(r"^[ \t]*(pub(?:\s*\([^)]*\))?\s+)?mod\s+%s\s*;[ \t]*\n" % m[-1], re.M)
            raw = self.text[parent]
            hit = pat.search(graph.blank(raw))
            if not hit:
                self.problems.append("%s: no line `mod %s;`" % (parent, m[-1]))
                continue
            vis = (hit.group(1) or "").strip()
            s = hit.start()
            if self.c.files[p].test or self.way == "upper":
                s = self.attributes(raw, hit.start())
                line = "%s%s\n" % (GONE, p)
            else:
                line = "%s use %s::%s;\n" % (vis, self.lib, "::".join(m))
            self.text[parent] = raw[:s] + line.lstrip() + raw[hit.end():]

    @staticmethod
    def attributes(raw, start):
        """The start of the attributes above an item, its comments left out."""
        s = raw.rfind("\n", 0, start) + 1
        while s > 0:
            prev = raw.rfind("\n", 0, s - 1) + 1
            if not raw[prev:s].strip().startswith("#["):
                break
            s = prev
        return s

    def take_comments(self):
        """The comment above a module or a re-export that left goes with it, when nothing else follows it there."""
        self.comments = {}
        for p in self.text:
            if GONE not in self.text[p]:
                continue
            lines = self.text[p].split("\n")
            out = []
            i = 0
            while i < len(lines):
                if not lines[i].startswith(GONE):
                    out.append(lines[i])
                    i += 1
                    continue
                homes = []
                while i < len(lines) and lines[i].startswith(GONE):
                    homes.append(lines[i][len(GONE):])
                    i += 1
                k = len(out)
                while k and out[k - 1].startswith("//") and not out[k - 1].startswith(("///", "//!")):
                    k -= 1
                after = lines[i].strip() if i < len(lines) else ""
                if after and not after.startswith("//"):
                    if k < len(out):
                        print("note: %s: a comment stays above what follows it: %s" % (p, out[k][:70]))
                    continue
                homes = [h for h in homes if h]
                if homes and k < len(out):
                    self.comments[homes[0]] = "\n".join(out[k:]) + "\n"
                del out[k:]
                if not after and out and not out[-1].strip():
                    i += 1                               # one empty line is enough
            self.text[p] = "\n".join(out)

    def drop_uses(self):
        """upper: imports and re-exports in the model of what moved above it."""
        root = []
        for p, f in self.c.files.items():
            if self.going(p):
                continue
            raw = self.text[p]
            masked = graph.blank(raw)
            edits = []
            for m in re.finditer(r"^([ \t]*)((?:pub(?:\s*\([^)]*\))?\s+)?)use\s+([^;]+);[ \t]*\n", masked, re.M):
                leaves = graph.use_tree(m.group(3))
                keep = []
                gone = []
                spans = [x for x in re.finditer(r"\bmod\s+(\w+)\s*\{", masked[:m.start()])]
                module = f.module + tuple(x.group(1) for x in spans
                                          if graph.closing(masked, x.end() - 1) > m.start())
                for q, a in leaves:
                    r = self.locate(module, q)
                    home = None
                    if r and r[0] == "item":
                        home = self.c.defs[r[1]][r[2]][0]
                        if (home, r[2]) in self.extracted:
                            home = None
                    elif r and r[0] == "mod":
                        home = self.c.modfile.get(r[1])
                    (gone if home and self.going(home) else keep).append((q, a, r))
                if not gone:
                    continue
                if p in ("lib.rs", "internal.rs") and m.group(2).strip() == "pub":
                    root += [(r, a) for _, a, r in gone]
                elif m.group(2).strip() == "pub":
                    self.shown[module] += [(("crate",) + r[1] + ((r[2],) if r[0] == "item" else ()), a) for _, a, r in gone]
                text = ""
                if keep:
                    text = use_lines([(q, a) for q, a, _ in keep], m.group(2), m.group(1)) + "\n"
                elif not m.group(1):
                    text = GONE + "\n"
                edits.append((m.start(), m.end(), text))
            for s, e, t in reversed(edits):
                raw = raw[:s] + t + raw[e:]
            self.text[p] = raw
        return root

    def drop_dead_uses(self, need):
        """upper: an import of a staying module that only the moved files read through it."""
        for (module, name) in need:
            p = self.c.modfile.get(module, "lib.rs")
            im = self.c.imports[module].get(name)
            if not im or im[1] == "pub" or im[2] != p or self.going(p):
                continue
            path = "::".join(module + (name,))
            wanted = re.compile(r"\b%s\b" % name)
            by_path = re.compile(r"\b%s\b|\bsuper\b" % (module[-1] if module else "crate"))
            used = False
            for q, f in self.c.files.items():
                if self.going(q):
                    continue
                masked = graph.blank(f.raw)              # as read: `internal` names them by now
                body = re.sub(r"\buse\s+[^;]+;", " ", masked)
                if q == p:
                    used = used or bool(wanted.search(body))
                elif wanted.search(masked) and name not in self.c.defs[f.module]:
                    lines = [m.group(0) for m in re.finditer(r"\buse\s+[^;]+;|(?:\w+\s*::\s*)+%s\b" % name, masked)]
                    globs = [self.locate(f.module, g) for g, _ in self.c.globs[f.module]]
                    used = used or any(wanted.search(x) and by_path.search(x) for x in lines) or ("mod", module) in globs
                if used:
                    break
            if used:
                continue
            masked = graph.blank(self.text[p])
            for m in reversed(list(re.finditer(r"^([ \t]*)((?:pub(?:\s*\([^)]*\))?\s+)?)use\s+([^;]+);[ \t]*\n", masked, re.M))):
                leaves = graph.use_tree(m.group(3))
                keep = [(q, a) for q, a in leaves if a != name]
                if len(keep) != len(leaves):
                    line = use_lines(keep, m.group(2), m.group(1)) + "\n" if keep else GONE + "\n"
                    self.text[p] = self.text[p][:m.start()] + line + self.text[p][m.end():]
                    print("only the moved files read %s: its import leaves the model" % path)

    def expose_names(self, need):
        self.widened = set()
        for module in sorted(self.expose):
            for n in sorted(self.expose[module]):
                self.widen_item(self.c.defs[module][n][0], n)
            for k in range(2, len(module) + 1):       # `mod x;` readable from `internal` (the root's are)
                parent = self.c.modfile.get(module[:k - 1], "lib.rs")
                self.text[parent] = re.sub(r"^([ \t]*)mod(\s+%s\s*[;{])" % module[k - 1], r"\1pub(crate) mod\2",
                                           self.text[parent], flags=re.M)
        self.widen_methods_and_fields()
        tree = lambda: collections.defaultdict(tree)  # noqa: E731
        top = tree()
        for module, ns in self.expose.items():
            node = top
            for x in module:
                node = node[x]
            node[None] = (module, ns)

        def show(node, pad):
            out = ""
            if None in node:
                module, ns = node[None]
                out += "%spub use %s::{%s};\n" % (pad, "::".join(("crate",) + module), ", ".join(sorted(ns)))
            for k in sorted(x for x in node if x is not None):
                out += "%spub mod %s {\n%s%s}\n" % (pad, k, show(node[k], pad + "    "), pad)
            return out

        mark = "// The model's own items that `%s` reads (tools/model-commands-move/move.py).\n" % self.lib
        old = self.text["internal.rs"]
        body = "\npub mod %s {\n" % self.above + "    " + mark + show(top, "    ") + "}\n"
        self.text["internal.rs"] = old.rstrip("\n") + "\n" + body

    def outside(self, root, made):
        """The other crates: paths of the types that moved, and the prelude where a moved method is called."""
        self.at_root = {a for r, a in root}
        going = {n for m, ns in self.c.defs.items() for n, d in ns.items() if self.going(d[0])}
        going |= {self.c.files[p].module[-1] for p in self.moved}
        methods = collections.Counter(n for f in self.c.files.values() if not f.test for n in {x[1] for x in f.methods})
        mine = {n for p in self.moved for ty, n, v, t, *_ in self.c.files[p].methods
                if v == "pub" and t is None and ty in ("Document", "DocState") and methods[n] == 1
                and n not in self.c.below_methods and n not in graph.STD}
        changed = []
        for d in sorted(os.listdir(os.path.join(self.wt, "core"))):
            base = os.path.join(self.wt, "core", d)
            if d in ("model", self.crate) or not os.path.isdir(base):
                continue
            for b, dirs, fs in os.walk(base):
                dirs[:] = [x for x in dirs if x != "target"]
                for f in sorted(fs):
                    if not f.endswith(".rs"):
                        continue
                    path = os.path.join(b, f)
                    with open(path, encoding="utf-8") as h:
                        raw = h.read()
                    if "mitcad_model" not in raw or not (going | mine) & set(WORD.findall(raw)):
                        continue
                    new = self.outside_text(raw, mine)
                    if new != raw:
                        with open(path, "w", encoding="utf-8") as h:
                            h.write(new)
                        changed.append(os.path.relpath(path, self.wt))
        crates = collections.defaultdict(set)
        for path in changed:
            d = os.path.dirname(path)
            while not os.path.exists(os.path.join(self.wt, d, "Cargo.toml")):
                d = os.path.dirname(d)
            crates[d].add(path.endswith("_tests.rs"))
        for d in sorted(crates):
            self.depend(os.path.join(self.wt, d, "Cargo.toml"), os.path.relpath(
                os.path.join(self.wt, "core", self.crate), os.path.join(self.wt, d)), crates[d] == {True})
        return changed

    def new_path(self, q):
        """(the path in the new crate, how many of q's words it stands for) of a path through mitcad_model, or None."""
        for k in range(2, len(q) + 1):
            r = self.locate((), q[1:k])
            if r is None or r[0] == "ext":
                return None
            if r[0] == "item":
                if not self.going(self.c.defs[r[1]][r[2]][0]) or (self.c.defs[r[1]][r[2]][0], r[2]) in self.extracted:
                    return None
                if k == 2 or q[1] == "internal":
                    if q[k - 1] not in self.at_root:
                        self.problems.append("%s: not shown at the new crate's root" % "::".join(q[:k]))
                    return (self.lib, q[k - 1]), k
                return (self.lib,) + tuple(q[1:k]), k
            if self.going(self.c.modfile.get(r[1], "")):
                return (self.lib,) + tuple(q[1:k]), k
        return None

    def outside_text(self, raw, mine):
        masked = graph.blank(raw)
        edits = []
        for m in re.finditer(r"^([ \t]*)((?:pub(?:\s*\([^)]*\))?\s+)?)use\s+(mitcad_model\s*::[^;]+);", masked, re.M):
            leaves = graph.use_tree(m.group(3))
            gone = [(q, a, self.new_path(q)) for q, a in leaves]
            keep = [(q, a) for q, a, n in gone if not n]
            gone = [(q, a, n) for q, a, n in gone if n]
            if not gone:
                continue
            line = lambda ls: use_lines(ls, m.group(2), m.group(1))  # noqa: E731
            moved = [(n[0] + tuple(q[n[1]:]), a) for q, a, n in gone]
            edits.append((m.start(), m.end(), "\n".join(line(x) for x in (keep, moved) if x)))
        for s, e, t in reversed(edits):
            raw = raw[:s] + t + raw[e:]
        masked = re.sub(r"\buse\s+[^;]+;", lambda m: re.sub(r"[^\n]", " ", m.group(0)), graph.blank(raw))
        for m in reversed(list(re.finditer(r"\bmitcad_model(?:::\w+)+", masked))):
            q = tuple(m.group(0).split("::"))
            n = self.new_path(q)
            if n:
                raw = raw[:m.start()] + "::".join(n[0] + q[n[1]:]) + raw[m.end():]
        body = graph.blank(raw)
        if self.lib + "::prelude" in raw:
            return raw
        # `a_crate::name(` and `a_module::name(` call a plain function of that name, not the method (mitcad#7012)
        plain = lambda at: re.search(r"\b[a-z_][a-z0-9_]*\s*$", body[:at])  # noqa: E731
        calls = [m.start() for m in re.finditer(r"(?:\.|::)\s*(\w+)\s*(?:::\s*<[^()]*>\s*)?\(", body)
                 if m.group(1) in mine and (body[m.start()] == "." or m.group(1) not in self.c.below
                                            and not plain(m.start()))]
        inner = []                                       # inline modules that do not take their parent's names
        for m in re.finditer(r"^([ \t]*)(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+\w+\s*\{[ \t]*\n", body, re.M):
            e = graph.closing(body, body.index("{", m.start()))
            if "super::*" not in body[m.end():e] and any(m.end() < x < e for x in calls):
                inner.append((m.end(), e, m.group(1) + "    use %s::prelude::*;\n" % self.lib))
        top = any(not any(s < x < e for s, e, _ in inner) for x in calls)
        for s, _, line in reversed(inner):
            raw = raw[:s] + line + raw[s:]
        if top:
            raw = self.after_header(raw, "use %s::prelude::*;\n" % self.lib)
        return raw

    def inner_uses(self, p):
        """The traits for the inline modules of a moved file that do not take its names (`mod tests` without
        `use super::*`): the prelude, or `ops` where one of the crate's own methods is called."""
        methods = [x[:4] for q in self.moved for x in self.c.files[q].methods]
        shown = {n for ty, n, v, trait in methods if trait is None and v == "pub" and ty in ("Document", "DocState")}
        own = {n for ty, n, v, trait in methods if trait is None and v != "pub" and ty in ("Document", "DocState")}
        types = collections.defaultdict(set)
        for f in self.c.files.values():
            for ty, n, *_ in f.methods:
                types[n].add(ty)
        raw = self.text[p]
        body = graph.blank(raw)
        for m in reversed(list(re.finditer(r"^([ \t]*)mod\s+\w+\s*\{[ \t]*\n", body, re.M))):
            inside = body[m.end():graph.closing(body, body.index("{", m.start()))]
            if re.search(r"\bsuper::\*", inside):
                continue
            called = {x or y for x, y in re.findall(
                r"\.\s*(\w+)\s*(?:::\s*<[^()]*?>\s*)?\(|\b(?:Document|DocState)(?:::\s*<[^()]*?>)?::\s*(\w+)", inside)}
            called &= shown | own
            if not called:
                continue
            sure = any(len(types[n]) == 1 and n not in graph.STD for n in called)
            line = "use crate::%s::*;\n" % ("ops" if called & own else "prelude")
            pad = m.group(1) + "    "
            raw = raw[:m.end()] + ("" if sure else pad + "#[allow(unused_imports)]\n") + pad + line + raw[m.end():]
        self.text[p] = raw

    @staticmethod
    def after_header(raw, line):
        """`line` before the first item, after the file's own documentation and inner attributes."""
        at = 0
        for m in re.finditer(r"[^\n]*\n", raw):
            s = m.group(0).strip()
            if s.startswith(("//!", "#![")) or s == "" or (s.startswith("//") and not s.startswith("///")):
                at = m.end()
            else:
                break
        return raw[:at] + line + raw[at:]

    def depend(self, toml, rel, only_tests=False):
        """The new crate beside `mitcad-model`: a dependency, or one of the tests alone."""
        with open(toml, encoding="utf-8") as f:
            t = f.read()
        if re.search(r"^mitcad-%s\s*=" % self.crate, t, re.M):
            return
        line = "mitcad-%s = { path = \"%s\" }\n" % (self.crate, rel)
        parts = re.split(r"^(?=\[)", t, flags=re.M)
        named = [i for i, x in enumerate(parts) if re.match(r"\[(dev-)?dependencies\]\n", x)]
        own = [i for i in named if parts[i].startswith("[dependencies]")]
        dev = [i for i in named if parts[i].startswith("[dev-dependencies]")]
        model = [i for i in own if re.search(r"^mitcad-model(\.workspace)?\s*=", parts[i], re.M)]
        to = dev if dev and (only_tests or not model and self.way == "upper") else own
        if not to:
            sys.exit("move.py: %s has no dependencies to add to" % toml)
        x = parts[to[0]]
        m = re.search(r"^mitcad-model(\.workspace)?\s*=.*\n", x, re.M)
        at = m.end() if m else x.index("\n") + 1
        parts[to[0]] = x[:at] + line + x[at:]
        with open(toml, "w", encoding="utf-8") as f:
            f.write("".join(parts))

    # -- all of it ------------------------------------------------------------------------------------------

    def run(self):
        need = self.needs()
        lib = LICENCE + "".join("//! %s\n" % x for x in self.p["doc"]) + "\n"
        extracted_files = {}
        for src, names, dest, head in self.p["extract"]:
            parts = [LICENCE + "//! Taken out of `%s`, so that both crates can use it.\n" % src, "\n".join(head)]
            for n in names:
                s, e, _ = self.item_span(src, n)
                parts.append(self.text[src][s:e])
                self.text[src] = self.text[src][:s] + self.text[src][e:]
                while True:                              # its own impl blocks
                    m = re.search(r"^impl(?:<[^>]*>)?\s+%s\b[^{;]*\{" % n, graph.blank(self.text[src]), re.M)
                    if not m:
                        break
                    e = graph.closing(graph.blank(self.text[src]), m.end() - 1)
                    parts.append(re.sub(r"^(    )(?:pub\([^)]*\) )?fn ", r"\1pub fn ", self.text[src][m.start():e], flags=re.M))
                    self.text[src] = self.text[src][:m.start()] + self.text[src][e:]
            extracted_files[dest] = "\n\n".join(parts) + "\n"
            base = self.lib if self.way == "lower" else "mitcad_model"
            home = "::".join([base] + dest[:-3].split("/"))
            self.text[src] = self.after_header(self.text[src], "pub use %s::{%s};\n" % (home, ", ".join(names)))
            if self.way == "upper":                      # it stays in the model: its new file and the paths to it
                parent = "/".join(dest.split("/")[:-1])
                holder = parent + "/mod.rs" if parent + "/mod.rs" in self.text else parent + ".rs"
                self.text[holder] = self.text[holder].rstrip("\n") + "\n\npub mod %s;\n" % dest[:-3].split("/")[-1]
                old = "::".join(self.c.files[src].module)
                for p in self.text:
                    if not self.going(p):
                        for n in names:
                            self.text[p] = self.text[p].replace("crate::%s::%s" % (old, n), "crate::%s::%s" % (
                                "::".join(dest[:-3].split("/")), n))
        made = {}
        if self.way == "lower":
            for p in self.moved | self.tests:
                self.widen_all(p)
            r = check_set.problems(self.c, "lower", self.moved, set(self.p["free"]))
            for d, i, v, _ in r["private"]:
                if v == "private" and not i.startswith("."):
                    span = self.item_span(d, i)
                    if span and not self.text[d][span[2]:].startswith("pub"):
                        self.text[d] = self.text[d][:span[2]] + "pub " + self.text[d][span[2]:]
            for d in {x[0] for x in r["private"]}:
                for _, i, v, _ in [x for x in r["private"] if x[0] == d and x[1].startswith(".") and x[2] == "private"]:
                    self.text[d] = re.sub(r"^([ \t]+)fn(\s+%s\b)" % i[1:], r"\1pub fn\2", self.text[d], flags=re.M)
        else:
            self.new_modules(need)                       # fills self.expose
            self.expose_names(need)
            for p in sorted(self.moved):
                made[p] = self.traits(p)
                self.text[p] = re.sub(r"^(struct|enum|type|union)\s", r"pub(crate) \1 ", self.text[p], flags=re.M)
                # a module inside a moved file: `ops` names its traits
                self.text[p] = re.sub(r"^mod(\s+(?!tests\b|\w+_tests\b)\w+\s*;)", r"pub(crate) mod\1", self.text[p], flags=re.M)
        self.drop_modules()
        rooted = self.drop_uses() if self.way == "upper" else []
        if self.way == "upper":
            self.drop_dead_uses(need)
        self.take_comments()
        root, parents = self.new_modules(need)
        if self.way == "lower":
            lib += "".join("pub mod %s;\n" % d[:-3] for d in sorted(extracted_files)) + root
            lib += self.test_lines()
        else:
            lib += root + self.test_lines() + "\n"
            shown, reexports = set(), []
            for r, a in sorted(rooted, key=lambda x: x[1]):
                if r[0] == "item" and a not in shown:
                    shown.add(a)
                    path = "crate::" + "::".join(r[1] + (r[2],))
                    reexports.append((tuple(path.split("::")), a))
            lib += use_lines(sorted(reexports), "pub ") + "\n"
            pub, ops = "", ""
            for p, traits in made.items():
                at = "crate::" + "::".join(self.c.files[p].module)
                for kind, name in traits:
                    if kind == "Commands":
                        pub += "    pub use %s::%s;\n" % (at, name)
                    ops += "    pub(crate) use %s::%s;\n" % (at, name)
            lib += "\n/// The commands on a [`Document`](mitcad_model::Document): import them to call them.\npub mod prelude {\n%s}\n" % pub
            lib += ("\n/// Every method of this crate, for its own files (some are called in their own file only).\n"
                    "#[allow(unused_imports)]\npub(crate) mod ops {\n%s}\n" % ops)
            own = {n for q in self.moved for ty, n, _, trait, *_ in self.c.files[q].methods
                   if trait is None and ty in ("Document", "DocState", "CamState")}
            for p in self.moved | self.tests:
                self.inner_uses(p)
                if own & set(re.findall(r"(?:\.|::)\s*(\w+)\b", graph.blank(self.c.files[p].raw))):
                    self.text[p] = self.after_header(self.text[p], "#[allow(unused_imports)]\nuse crate::ops::*;\n")
        if self.problems:
            refuse(sorted(set(self.problems)))
        self.write(lib, parents, extracted_files)
        if self.way == "upper":
            changed = self.outside(rooted, made)
            if self.problems:
                sys.exit("\n".join(["move.py: "] + sorted(set(self.problems))))
            print("other crates' files changed: %d" % len(changed))
        self.finish()

    def finish(self):
        """The lock file's new entry, and rustfmt on the crates that changed (not the whole workspace)."""
        toml = os.path.join(self.wt, "core/Cargo.toml")
        subprocess.run(["git", "-C", self.wt, "add", "core"], check=True)
        r = subprocess.run(["git", "-C", self.wt, "diff", "--cached", "--name-only", "--diff-filter=d", "-M", "HEAD", "--",
                            "core"], capture_output=True, text=True, check=True)
        packages = set()
        for f in r.stdout.split("\n"):
            d = os.path.dirname(f)
            while f.endswith(".rs") and d and not os.path.exists(os.path.join(self.wt, d, "Cargo.toml")):
                d = os.path.dirname(d)
            if f.endswith(".rs") and d:
                with open(os.path.join(self.wt, d, "Cargo.toml"), encoding="utf-8") as h:
                    packages.add(re.search(r'^name = "([^"]+)"', h.read(), re.M).group(1))
        subprocess.run(["cargo", "update", "--workspace", "--offline", "--quiet", "--manifest-path", toml], check=True)
        if "--no-format" in sys.argv:                    # a trial read by a person, not one that is committed
            return
        subprocess.run(["cargo", "fmt", "--manifest-path", toml] + [x for q in sorted(packages) for x in ("-p", q)],
                       check=True)

    def test_lines(self):
        """The mock kernel and the model's fixtures, for the tests alone."""
        out = ""
        if "testing" in self.gated:
            out += "#[cfg(test)]\npub(crate) use mitcad_model_testkit as testing;\n"
        if "test_support" in self.gated:
            out += "#[cfg(test)]\npub(crate) use mitcad_model::test_support;\n"
        return out

    def write(self, lib, parents, extracted_files):
        def put(path, text):
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)

        for p in sorted(self.moved | self.tests):
            to = os.path.join(self.dst, p)
            os.makedirs(os.path.dirname(to), exist_ok=True)
            subprocess.run(["git", "-C", self.wt, "mv", os.path.join("core/model/src", p),
                            os.path.join("core", self.crate, "src", p)], check=True)
            text = self.text[p]
            up = p.count("/") + 1
            text = re.sub(r'(include_(?:str|bytes)!\(\s*")' + re.escape("../" * up + "data/"),
                          lambda m: m.group(1) + "../" * (up + 1) + "model/data/", text)
            put(to, text)
        for p, f in self.c.files.items():
            if not self.going(p) and self.text[p] != f.raw:
                put(os.path.join(self.src, p), self.text[p])
        put(os.path.join(self.dst, "lib.rs"), lib)
        for p, t in parents.items():
            put(os.path.join(self.dst, p), t)
        for p, t in extracted_files.items():
            put(os.path.join(self.dst if self.way == "lower" else self.src, p), t)
        self.manifest()
        self.paths_elsewhere()
        self.folder_lists()

    def paths_elsewhere(self):
        """The moved files' paths in the documents, tools and other crates' comments."""
        r = subprocess.run(["git", "-C", self.wt, "grep", "-lIF", "core/model/src/"], capture_output=True, text=True)
        gone = self.moved | self.tests
        pat = re.compile(r"core/model/src/([\w/]+\.rs)")
        n = 0
        for f in r.stdout.split("\n"):
            path = os.path.join(self.wt, f)
            if not f or not os.path.isfile(path):
                continue
            with open(path, encoding="utf-8", newline="") as h:
                old = h.read()
            new = pat.sub(lambda m: "core/%s/src/%s" % (self.crate, m.group(1)) if m.group(1) in gone else m.group(0), old)
            if new != old:
                n += 1
                with open(path, "w", encoding="utf-8", newline="") as h:
                    h.write(new)
        print("files that named a moved path: %d" % n)

    def folder_lists(self):
        """The tests that declare the model's folder as theirs, and the light checks' folders of the command enums."""
        r = subprocess.run(["git", "-C", self.wt, "grep", "-lE", "^# check-all sources:.* core/model( |$)", "--", "tools"],
                           capture_output=True, text=True)
        new = "core/" + self.crate
        n = 0
        for f in r.stdout.split():
            path = os.path.join(self.wt, f)
            with open(path, encoding="utf-8", newline="") as h:
                old = h.read()
            text = re.sub(r"^# check-all sources:.*$", lambda m: m.group(0) if new in m.group(0).split() else re.sub(
                r" core/model(?=\s|$)", " core/model " + new, m.group(0), count=1), old, flags=re.M)
            if text != old:
                n += 1
                with open(path, "w", encoding="utf-8", newline="") as h:
                    h.write(text)
        print("tests that declare the new folder: %d" % n)
        path = os.path.join(self.wt, "tools/light-checks/rustscan.py")
        with open(path, encoding="utf-8") as h:
            text = h.read()
        if '"%s/src"' % new not in text:
            text, k = re.subn(r'^(FOLDERS = \(.*"core/model/src",)', r'\1 "%s/src",' % new, text, count=1, flags=re.M)
            if k != 1:
                sys.exit("move.py: tools/light-checks/rustscan.py has no FOLDERS with core/model/src any more")
            with open(path, "w", encoding="utf-8") as h:
                h.write(text)

    def manifest(self):
        core = os.path.join(self.wt, "core")
        with open(os.path.join(core, "model/Cargo.toml"), encoding="utf-8") as f:
            model = f.read()
        deps = re.search(r"^\[dependencies\]\n(.*?)(?=^\[)", model, re.S | re.M).group(1)
        used = {w for b, _, fs in os.walk(self.dst) for x in fs if x.endswith(".rs")
                for w in re.findall(r"\b(\w+)::|\b(mitcad_\w+)\b",
                                       graph.blank(open(os.path.join(b, x), encoding="utf-8").read())) for w in w if w}
        lines = []
        for line in deps.split("\n"):
            m = re.match(r"([\w-]+)(?:\.workspace)?\s*=", line)
            if m and m.group(1).replace("-", "_") in used and "optional" not in line:
                lines.append(line)
        if self.way == "upper":
            lines.insert(0, "mitcad-model.workspace = true")
            dev = "mitcad-model = { workspace = true, features = [\"testing\"] }\n"
        else:
            dev = ""
        text = ("# SPDX-License-Identifier: MIT\n[package]\nname = \"mitcad-%s\"\ndescription = \"%s\"\n" % (
            self.crate, self.p["describe"]) + "".join("%s.workspace = true\n" % k for k in (
                "version", "edition", "license", "rust-version", "publish")) +
            "\n[dependencies]\n" + "\n".join(lines) + "\n\n[dev-dependencies]\n" +
            "mitcad-model-testkit = { path = \"../model-testkit\" }\n" + dev +
            ("\n[features]\n# What the model's own `testing` shows of these files.\ntesting = []\n" if self.way == "lower" else ""))
        with open(os.path.join(core, self.crate, "Cargo.toml"), "w", encoding="utf-8") as f:
            f.write(text)
        if self.way == "lower":
            self.depend(os.path.join(core, "model/Cargo.toml"), "../" + self.crate)
            t = open(os.path.join(core, "model/Cargo.toml"), encoding="utf-8").read()
            t = t.replace('testing = ["dep:mitcad-model-testkit"]',
                          'testing = ["dep:mitcad-model-testkit", "mitcad-%s/testing"]' % self.crate)
            with open(os.path.join(core, "model/Cargo.toml"), "w", encoding="utf-8") as f:
                f.write(t)
        path = os.path.join(core, "Cargo.toml")
        t = open(path, encoding="utf-8").read()
        t = re.sub(r'^(members = \[.*?)\]$', lambda m: m.group(1) + ', "%s"]' % self.crate, t, count=1, flags=re.M)
        with open(path, "w", encoding="utf-8") as f:
            f.write(t)
        path = os.path.join(core, "CMakeLists.txt")
        t = open(path, encoding="utf-8").read()
        line = "  mitcad_cargo_test(core.%s mitcad-%s)\n" % (self.crate.replace("-", "_"), self.crate)
        t, n = re.subn(r"^  mitcad_cargo_test\(core\.model mitcad-model\b[^)]*\)\n",
                       lambda m: m.group(0) + "  # %s (docs/development.md).\n" % self.p["describe"] + line, t, count=1, flags=re.M)
        if n != 1:
            sys.exit("move.py: core/CMakeLists.txt has no line for core.model any more")
        with open(path, "w", encoding="utf-8") as f:
            f.write(t)


def main():
    worktree, piece = [a for a in sys.argv[1:] if not a.startswith("--")]
    m = Mover(os.path.abspath(worktree), read_piece(piece))
    m.check()
    if "--check" not in sys.argv:
        m.run()


if __name__ == "__main__":
    main()
