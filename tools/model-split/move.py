#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Moves one piece of core/model into a crate of its own (mitcad#6408, README.md).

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
WORD = re.compile(r"[A-Za-z_]\w*")


def read_piece(path):
    p = {"files": [], "extract": [], "tests": [], "doc": [], "free": set(), "data": [], "replace": [], "dep": [],
         "reads": [], "dev": []}
    with open(path) as f:
        for line in f:
            line = re.split(r"(?:^|\s)#", line)[0].strip()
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
            elif k in ("data", "reads"):  # a file of core/model/data; a file the moved tests open outside core/
                p[k].append(v)
            elif k == "replace":      # OLD => NEW in the moved files: a path that must not lead through the model
                p["replace"].append(tuple(x.strip() for x in v.split("=>")))
            elif k in ("dep", "dev"):     # a dependency's line | what it is for
                p[k].append(tuple(x.strip() for x in v.split("|")))
            elif k == "free":         # a match by name only, looked at by a person: no real reference
                p["free"].add(tuple(v.split("::")))
            elif k == "extract":      # SRC::A,B -> DEST [| header line | header line]
                what, _, rest = v.partition("->")
                dest, *head = [x.strip() for x in rest.split("|")]
                src, _, names = what.strip().partition("::")
                p["extract"].append((src, names.split(","), dest, head))
            else:
                sys.exit("%s: unknown line: %s" % (path, line))
    return p


def noted(dep):
    return ("# %s\n" % dep[1] if len(dep) > 1 else "") + dep[0]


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
        for p in sorted((self.moved | self.tests) & set(self.c.files)):   # before anything is resolved
            raw = self.c.files[p].raw
            for old, new in piece["replace"]:
                raw = re.sub(r"(?<![\w:])" + re.escape(old) + r"\b", new, raw)
            self.c.files[p].raw = raw
        self.text = {p: f.raw for p, f in self.c.files.items()}
        self.modof = {f.module: p for p, f in self.c.files.items()}
        self.extracted = {}                             # (src file, name) -> module of its new home
        self.expose = collections.defaultdict(set)      # upper: module -> names the model must show
        self.problems = []
        self.others = {}
        self.gated = set()                              # the test-only modules the tests read
        self.above = "for_" + self.crate.replace("-", "_")
        # Types a macro writes, which the text does not show as items.
        self.made_by_macro = {("features",): {"FeatureDef"}}
        for module, names in self.made_by_macro.items():
            for n in names:
                self.c.defs[module].setdefault(n, (self.c.modfile[module], "enum", "pub"))

    # -- before anything is written -------------------------------------------------------------------------

    def check(self):
        gone = sorted((self.moved | self.tests) - set(self.c.files))
        gone += ["data/" + d for d in self.p["data"] if not os.path.exists(os.path.join(self.wt, "core/model/data", d))]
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
            words = set(WORD.findall(plain))
            for module, q, a in uses:
                if a == "*":
                    r = self.locate(module, q)
                    if r and r[0] == "mod" and not self.going(self.c.modfile.get(r[1], "")):
                        for n in sorted(words & (set(self.c.defs[r[1]]) | set(self.c.imports[r[1]]))):
                            need[(r[1], n)] = None
                    continue
                cur, q = module, list(q)
                first = True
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
                        if d and d[1] == "mod":
                            cur = cur + (s,)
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
                k = m.end()
                while text[k] not in ";{":               # not the `;` of an array's type
                    k = graph.closing(text, k) if text[k] in "([" else k + 1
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
        self.widen_words(p, raw[at:raw.find("{", at, e) if raw.find("{", at, e) > 0 else e])

    @staticmethod
    def hidden(raw, s, at):
        head = raw[s:at]
        indent = re.match(r"\s*", raw[raw.rfind("\n", 0, at) + 1:at]).group(0)
        lead = head[:len(head) - len(indent)] if indent else head
        return lead + indent + "#[doc(hidden)]\n" + indent

    def widen_words(self, p, signature):
        module = self.c.files[p].module
        for w in set(re.findall(r"\b[A-Z]\w+\b", graph.blank(signature))):
            r = self.locate(module, ("self", w))
            if r and r[0] == "item":
                home = self.c.defs[r[1]][r[2]]
                if not self.going(home[0]) and home[2] != "pub":
                    self.widen_item(home[0], r[2])

    def widen_methods_and_fields(self):
        """Methods and fields of the model's types that the upper files use by name."""
        called, fields = set(), set()
        for p in self.moved | self.tests:
            body = graph.blank(self.c.files[p].raw)
            called |= set(re.findall(r"(?:\.|::)\s*(\w+)\s*(?:::\s*<[^()]*>\s*)?\(", body))
            called |= set(re.findall(r"::\s*(\w+)\b", body))
            fields |= set(re.findall(r"\.\s*(\w+)\b(?!\s*\()", body)) | set(re.findall(r"\b(\w+)\s*:", body))
        near = {b for (a, b) in self.c.edges if a in self.moved} | {"document.rs"}
        for p in sorted(near - self.moved):
            f = self.c.files[p]
            names = {(ty, n) for ty, n, v, trait, *_ in f.methods if trait is None and v != "pub" and n in called}
            own = {n for q in self.moved for ty, n, *_ in self.c.files[q].methods}
            for ty, n in sorted(names):
                # another type's method: only where an upper file is seen to call this file's
                if ty not in ("Document", "DocState") and (n in own or not any(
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
            self.widen_fields(p, fields)

    def widen_fields(self, p, fields):
        raw = self.text[p]
        masked = graph.blank(raw)
        edits, types = [], []
        for m in re.finditer(r"^\s*(?:pub(?:\s*\([^)]*\))?\s+)?struct\s+(\w+)[^;{(]*\{", masked, re.M):
            e = graph.closing(masked, m.end() - 1)
            for fm in re.finditer(r"^([ \t]+)(pub\s*\([^)]*\)\s+)?(\w+)\s*:(?!:)([^\n]*)", masked[m.end():e], re.M):
                if fm.group(3) in fields and (p == "document.rs" or fm.group(2)):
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
        out, last, n, made = [], 0, 0, []
        test = re.search(r"#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*mod\s", text)
        for m in re.finditer(r"^impl(<K: Kernel>)?\s+(?:crate::(?:document::)?)?(Document<K>|DocState|CamState)\s*\{", text, re.M):
            if test and m.start() > test.start():
                break
            n += 1
            end = graph.closing(text, m.end() - 1)
            gen, use = ("<K: Kernel>", "<K>") if m.group(1) else ("", "")
            suffix = "" if n == 1 else str(n)
            if m.group(2) != "Document<K>":
                suffix = m.group(2) + suffix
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
                name = stem + kind + suffix
                made.append((kind, name))
                what = "The document's methods of this file, an extension trait: the commands live above the model."
                if kind == "Ops":
                    what = "This crate's own part of the methods above."
                block += "/// %s\n%s trait %s%s {\n%s}\n\nimpl%s %s%s for %s {\n%s}\n\n" % (
                    what, vis, name, gen, "\n".join(g[0] for g in groups[kind]),
                    gen, name, use, m.group(2), "\n".join(g[1] for g in groups[kind]))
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
            last = path.split("::")[-1]
            names[module].append("pub(crate) use %s%s;" % (path, "" if last == name else " as " + name))
        children = collections.defaultdict(list)
        for p in sorted(self.moved | self.tests):
            m = self.c.files[p].module
            parent = self.modof_parent(m[:-1])
            if not self.going(parent):
                attr = "#[cfg(test)]\n" if self.c.files[p].test else ""
                plain = "/".join(m)
                if p not in (plain + ".rs", plain + "/mod.rs"):      # the model declares it with #[path]
                    attr += '#[path = "%s"]\n' % os.path.relpath(p, "/".join(m[:-1]) or ".")
                children[m[:-1]].append("%s%smod %s;" % (attr, "" if self.c.files[p].test else "pub ", m[-1]))
        nodes = set(names) | set(children)
        for n in list(nodes):
            for k in range(len(n)):
                nodes.add(n[:k])
        files = {}

        def show(module, inline):
            body = []
            for x in sorted(set(children.get(module, []))):
                body.append(x)
            if names.get(module):
                body.append("")
                for x in sorted(set(names[module])):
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

    def drop_unused(self, p):
        """The imports that only the items taken out of p used."""
        was, raw = graph.blank(self.c.files[p].raw), self.text[p]
        for m in reversed(list(re.finditer(r"^use\s[^;]+;", graph.blank(raw), re.M))):
            line = raw[m.start():m.end()]
            for w in set(WORD.findall(line)):
                uses = lambda s: len(re.findall(r"\b%s\b" % w, s))  # noqa: E731
                if uses(graph.blank(raw)) == 1 < uses(was) and re.search(r"[{,]\s*%s\s*[,}]" % w, line):
                    line = re.sub(r"([{,]\s*)%s\s*(?:,\s*|(?=\}))" % w, r"\1", line)
            raw = raw[:m.start()] + line + raw[m.end():]
        self.text[p] = raw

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
                s = self.with_docs(raw, hit.start()) if self.c.files[p].test else s
                line = ""
            else:
                line = "%s use %s::%s;\n" % (vis, self.lib, "::".join(m))
            self.text[parent] = raw[:s] + line.lstrip() + raw[hit.end():]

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
                text = ""
                if keep:
                    text = "%s%suse {%s};\n" % (m.group(1), m.group(2), ", ".join(
                        "::".join(q) + ("::*" if a == "*" else "" if a == q[-1] else " as " + a) for q, a, _ in keep))
                edits.append((m.start(), m.end(), text))
            for s, e, t in reversed(edits):
                raw = raw[:s] + t + raw[e:]
            self.text[p] = raw
        return root

    def expose_names(self, need):
        self.widened = set()
        for module in sorted(self.expose):
            for n in sorted(self.expose[module]):
                self.widen_item(self.c.defs[module][n][0], n)
            for k in range(1, len(module) + 1):       # `mod x;` readable from `internal`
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

        mark = "// The model's own items that `%s` reads (written by model-split/move.py).\n" % self.lib
        old = self.text["internal.rs"]
        body = "\npub mod %s {\n" % self.above + "    " + mark + show(top, "    ") + "}\n"
        self.text["internal.rs"] = old.rstrip("\n") + "\n" + body

    def outside(self, root, made):
        """The other crates: paths of the types that moved, and the prelude where a moved method is called."""
        types = {}
        for r, a in root:
            if r[0] == "item":
                types[a] = "%s::%s" % (self.lib, a)
        methods = collections.Counter(n for f in self.c.files.values() if not f.test for n in {x[1] for x in f.methods})
        mine = {n for p in self.moved for ty, n, v, t, *_ in self.c.files[p].methods
                if v == "pub" and t is None and ty in ("Document", "DocState") and methods[n] == 1
                and n not in self.c.below and n not in graph.STD}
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
                    if "mitcad_model" not in raw and not any("." + n in raw for n in ()):
                        continue
                    new = self.outside_text(raw, types, mine)
                    if new != raw:
                        with open(path, "w", encoding="utf-8") as h:
                            h.write(new)
                        changed.append(os.path.relpath(path, self.wt))
        crates = set()
        for path in changed:
            d = os.path.dirname(path)
            while not os.path.exists(os.path.join(self.wt, d, "Cargo.toml")):
                d = os.path.dirname(d)
            crates.add(d)
        for d in sorted(crates):
            self.depend(os.path.join(self.wt, d, "Cargo.toml"), os.path.relpath(
                os.path.join(self.wt, "core", self.crate), os.path.join(self.wt, d)))
        return changed

    def outside_text(self, raw, types, mine):
        masked = graph.blank(raw)
        edits = []
        for m in re.finditer(r"^([ \t]*)((?:pub(?:\s*\([^)]*\))?\s+)?)use\s+(mitcad_model\s*::[^;]+);", masked, re.M):
            leaves = graph.use_tree(m.group(3))
            gone = [(q, a) for q, a in leaves if q[-1] in types and a != "*" and (
                len(q) == 2 or len(q) == 4 and q[1] == "internal")]
            if not gone:
                continue
            keep = [x for x in leaves if x not in gone]
            line = lambda ls: "%s%suse {%s};" % (m.group(1), m.group(2), ", ".join(  # noqa: E731
                "::".join(q) + ("::*" if a == "*" else "" if a == q[-1] else " as " + a) for q, a in ls))
            moved = [((self.lib, q[-1]), a) for q, a in gone]
            edits.append((m.start(), m.end(), "\n".join(line(x) for x in (keep, moved) if x)))
        for s, e, t in reversed(edits):
            raw = raw[:s] + t + raw[e:]
        raw = re.sub(r"\bmitcad_model::(?:internal::\w+::)?(%s)\b" % "|".join(sorted(types) or ["\0"]), lambda m: types[m.group(1)], raw)
        body = graph.blank(raw)
        called = set(re.findall(r"(?:\.|::)\s*(\w+)\s*(?:::\s*<[^()]*>\s*)?\(", body))
        if called & mine and self.lib + "::prelude" not in raw:
            raw = self.after_header(raw, "use %s::prelude::*;\n" % self.lib)
        return raw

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

    def depend(self, toml, rel):
        with open(toml, encoding="utf-8") as f:
            t = f.read()
        if "mitcad-%s " % self.crate in t:
            return
        line = "mitcad-%s = { path = \"%s\" }\n" % (self.crate, rel)
        t = re.sub(r"^\[dependencies\]\n", lambda m: m.group(0) + line, t, count=1, flags=re.M)
        with open(toml, "w", encoding="utf-8") as f:
            f.write(t)

    # -- all of it ------------------------------------------------------------------------------------------

    def run(self):
        need = self.needs()
        lib = LICENCE + "".join("//! %s\n" % x for x in self.p["doc"]) + "\n"
        extracted_files = {}
        for src, names, dest, head in self.p["extract"]:
            parts = [LICENCE + "//! What `%s` of the model and this crate both use.\n" % src, "\n".join(head)]
            shown = collections.defaultdict(list)
            for n in names:
                s, e, at = self.item_span(src, n)
                shown[re.compile(r"(?:pub(?:\s*\([^)]*\))?)?").match(self.text[src], at).group(0)].append(n)
                parts.append(re.sub(r"\bpub\s*\([^)]*\)", "pub", self.text[src][s:e]))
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
            self.drop_unused(src)
            left = graph.blank(self.text[src])     # a private helper that nothing left there names is not shown
            shown = {v: [n for n in ns if v or re.search(r"\b%s\b" % n, left)] for v, ns in shown.items()}
            self.text[src] = self.after_header(self.text[src], "".join(
                "%s use %s::{%s};\n" % (vis, home, ", ".join(ns))
                for vis, ns in shown.items() if ns).replace("\n ", "\n").lstrip())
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
        root, parents = self.new_modules(need)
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
        else:
            self.expose_names(need)
            for p in sorted(self.moved):
                made[p] = self.traits(p)
                self.text[p] = re.sub(r"^(struct|enum|type|union)\s", r"pub(crate) \1 ", self.text[p], flags=re.M)
        self.drop_modules()
        rooted = self.drop_uses() if self.way == "upper" else []
        if self.way == "lower":
            lib += "".join("pub mod %s;\n" % d[:-3] for d in sorted(extracted_files)) + root
            lib += self.test_lines()
        else:
            lib += root + self.test_lines() + "\n"
            shown = set()
            for r, a in sorted(rooted, key=lambda x: x[1]):
                if r[0] == "item" and a not in shown:
                    shown.add(a)
                    path = "crate::" + "::".join(r[1] + (r[2],))
                    lib += "pub use %s%s;\n" % (path, "" if r[2] == a else " as " + a)
            pub, ops = "", ""
            for p, traits in made.items():
                at = "crate::" + "::".join(self.c.files[p].module)
                for kind, name in traits:
                    if kind == "Commands":
                        pub += "    pub use %s::%s;\n" % (at, name)
                    ops += "    pub(crate) use %s::%s;\n" % (at, name)
            lib += "\n/// The commands on a [`Document`](mitcad_model::Document): import them to call them.\npub mod prelude {\n%s}\n" % pub
            lib += "\n/// Every method of this crate, for its own files.\npub(crate) mod ops {\n%s}\n" % ops
            for p in self.moved | self.tests:
                self.text[p] = self.after_header(self.text[p], "#[allow(unused_imports)]\nuse crate::ops::*;\n")
        if self.problems:
            refuse(sorted(set(self.problems)))
        self.write(lib, parents, extracted_files)
        if self.way == "upper":
            changed = self.outside(rooted, made)
            print("other crates' files changed: %d" % len(changed))
        self.finish()

    def finish(self):
        """The lock file's new entry, and rustfmt on the crates that changed (not the whole workspace)."""
        toml = os.path.join(self.wt, "core/Cargo.toml")
        subprocess.run(["git", "-C", self.wt, "add", "-A", "core"], check=True)
        r = subprocess.run(["git", "-C", self.wt, "diff", "--cached", "--name-only", "--diff-filter=d", "-M", "HEAD", "--",
                            "core"], capture_output=True, text=True, check=True)
        packages = set()
        for f in r.stdout.split("\n"):
            if self.way == "lower" and not f.startswith(("core/model/", "core/%s/" % self.crate)):
                continue                     # only comments changed there
            d = os.path.dirname(f)
            while f.endswith(".rs") and d and not os.path.exists(os.path.join(self.wt, d, "Cargo.toml")):
                d = os.path.dirname(d)
            if f.endswith(".rs") and d:
                with open(os.path.join(self.wt, d, "Cargo.toml"), encoding="utf-8") as h:
                    packages.add(re.search(r'^name = "([^"]+)"', h.read(), re.M).group(1))
        subprocess.run(["cargo", "update", "--workspace", "--offline", "--quiet", "--manifest-path", toml], check=True)
        runs = [subprocess.Popen(["cargo", "fmt", "--manifest-path", toml, "-p", q]) for q in sorted(packages)]
        if any([x.wait() for x in runs]):
            refuse(["cargo fmt failed"])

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
            os.rename(os.path.join(self.src, p), to)     # git sees the rename: `git add -A` in finish()
            text = self.text[p]
            up = p.count("/") + 1
            text = re.sub(r'(include_(?:str|bytes)!\(\s*")' + re.escape("../" * up + "data/") + r'([^"]+)',
                          lambda m: m.group(0) if m.group(2) in self.p["data"]
                          else m.group(1) + "../" * (up + 1) + "model/data/" + m.group(2), text)
            put(to, text)
        for d in self.p["data"]:
            to = os.path.join(self.wt, "core", self.crate, "data", d)
            os.makedirs(os.path.dirname(to), exist_ok=True)
            os.rename(os.path.join(self.wt, "core/model/data", d), to)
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

    # Read-only or a record of what was.
    KEPT = ("docs/ui-reference/", "docs/ui/", "docs/ui-conventions.md", "tools/reference-move/", "tools/model-split/")

    def paths_elsewhere(self):
        """The moved files' paths in the documents, tools and other crates' comments, and in the UI tests' source
        lists: a listed folder that lost files names the new crate's folder too. A path joined from its parts
        ("core", "model", "data", "x.json") counts, and so do the moved files themselves, which git does not track yet."""
        r = subprocess.run(["git", "-C", self.wt, "grep", "--untracked", "-lIE", "-e", "core/model(/|$|[^-a-z_])",
                            "-e", "[\"']core(/model)?[\"'] *,"], capture_output=True, text=True)
        gone = {"src/" + p for p in self.moved | self.tests} | {"data/" + d for d in self.p["data"]}
        stay = {x for x in os.listdir(os.path.join(self.wt, "core/model/data"))}
        pat = re.compile(r"core/model/((?:src|data)/[\w/]+\.(?:rs|json))")
        parts = re.compile(r"""(["'])core(?:/model)?\1(?:\s*,\s*(["'])[\w./-]+\2)+""")
        new = "core/%s" % self.crate
        data = re.compile(r"core/model/data(?=/(?!%s)|`|$)" % "|".join(sorted(map(re.escape, stay)) or ["$"]))
        n = 0

        def joined(m):
            whole = "/".join(re.findall(r"""["']([\w./-]+)["']""", m.group(0)))
            if not whole.startswith("core/model/") or whole[len("core/model/"):] not in gone:
                return m.group(0)
            return re.sub(r"""(?<=["'/])model(?=["'/])""", self.crate, m.group(0), count=1)

        def source(m):
            words = m.group(2).split(" ")
            for w in list(words):
                k = re.match(r"core/model(?:/((?:src|data)(?:/.*)?))?$", w)
                if k and not w.endswith((".rs", ".json")) and any(
                        g.startswith(((k.group(1) or "") + "/").lstrip("/")) for g in gone):
                    to = new + w[len("core/model"):]
                    at = words.index(w)
                    left = any(fs for _, _, fs in os.walk(os.path.join(self.wt, w)))
                    words[at:at + 1] = ([w] if left else []) + ([to] if to not in words else [])
            return m.group(1) + " ".join(words)

        for f in r.stdout.split("\n"):
            path = os.path.join(self.wt, f)
            if not f or f.startswith(self.KEPT) or not os.path.isfile(path):
                continue
            with open(path, encoding="utf-8", newline="") as h:
                old = h.read()
            text = pat.sub(lambda m: "%s/%s" % (new, m.group(1)) if m.group(1) in gone else m.group(0), old)
            if self.p["data"]:
                text = data.sub(new + "/data", text)
            text = parts.sub(joined, text)
            text = re.sub(r"(?m)^(# check-all sources: )([^\r\n]*)", source, text)
            if text != old:
                n += 1
                with open(path, "w", encoding="utf-8", newline="") as h:
                    h.write(text)
        print("files that named a moved path: %d" % n)
        path = os.path.join(self.wt, "tools/light-checks/rustscan.py")
        with open(path, encoding="utf-8") as f:
            t = f.read()
        if '"%s/src"' % new not in t:
            t = re.sub(r'^(FOLDERS = \([^)]*)\)', lambda m: m.group(1) + ', "%s/src")' % new, t, count=1, flags=re.M)
            with open(path, "w", encoding="utf-8") as f:
                f.write(t)

    def manifest(self):
        core = os.path.join(self.wt, "core")
        with open(os.path.join(core, "model/Cargo.toml"), encoding="utf-8") as f:
            model = f.read()
        deps = re.search(r"^\[dependencies\]\n(.*?)(?=^\[)", model, re.S | re.M).group(1)
        used = {w for b, _, fs in os.walk(self.dst) for x in fs if x.endswith(".rs")
                for w in re.findall(r"\b(mitcad_\w+|\w+(?=::))", graph.blank(open(os.path.join(b, x), encoding="utf-8").read()))}
        lines = []
        for line in deps.split("\n"):
            m = re.match(r"([\w-]+)(?:\.workspace)?\s*=", line)
            if m and m.group(1).replace("-", "_") in used and "optional" not in line:
                lines.append(line)
        if self.p["dep"]:                    # as the piece writes them; what is used must be there
            named = {re.match(r"[\w-]+", x[0]).group(0) for x in self.p["dep"]}
            for x in lines:
                if re.match(r"[\w-]+", x).group(0) not in named:
                    print("note: the crate uses %s, which the piece has no `dep` line for" % x)
            for x in sorted(named):
                if x.replace("-", "_") not in used:
                    print("note: the crate uses no %s, which the piece has a `dep` line for" % x)
            lines = [noted(x) for x in self.p["dep"]]
        if self.way == "upper":
            lines.insert(0, "mitcad-model.workspace = true")
            dev = "mitcad-model = { path = \"../model\", features = [\"testing\"] }\n"
        else:
            dev = ""
        text = ("# SPDX-License-Identifier: MIT\n[package]\nname = \"mitcad-%s\"\ndescription = \"%s\"\n" % (
            self.crate, self.p["describe"]) + "".join("%s.workspace = true\n" % k for k in (
                "version", "edition", "license", "rust-version", "publish")) +
            "\n[dependencies]\n" + "\n".join(lines) + "\n\n[dev-dependencies]\n" +
            "".join(noted(x) + "\n" for x in self.p["dev"]) + dev +
            "\n[features]\n# Test readers of these files, for other crates' tests; the model's `testing`\n# turns it on.\ntesting = []\n")
        with open(os.path.join(core, self.crate, "Cargo.toml"), "w", encoding="utf-8") as f:
            f.write(text)
        if self.way == "lower":
            self.depend(os.path.join(core, "model/Cargo.toml"), "../" + self.crate)
            t = open(os.path.join(core, "model/Cargo.toml"), encoding="utf-8").read()
            t = t.replace("[dependencies]\nmitcad-%s " % self.crate, "[dependencies]\n# %s,\n# re-exported at their old paths (mitcad#6408).\n"
                          "mitcad-%s " % (self.p["describe"].replace("the MitCad model's core", "the core"), self.crate), 1)
            t = t.replace('testing = ["dep:mitcad-model-testkit"]',
                          'testing = ["dep:mitcad-model-testkit", "mitcad-%s/testing"]' % self.crate)
            t = t.replace("[dev-dependencies]\n", "[dev-dependencies]\n# Its test readers, for the model's own unit tests.\n"
                          "mitcad-%s = { path = \"../%s\", features = [\"testing\"] }\n" % (self.crate, self.crate), 1)
            with open(os.path.join(core, "model/Cargo.toml"), "w", encoding="utf-8") as f:
                f.write(t)
        path = os.path.join(core, "Cargo.toml")
        t = open(path, encoding="utf-8").read()
        t = re.sub(r'^(members = \[.*?)\]$', lambda m: m.group(1) + ', "%s"]' % self.crate, t, count=1, flags=re.M)
        with open(path, "w", encoding="utf-8") as f:
            f.write(t)
        path = os.path.join(core, "CMakeLists.txt")
        t = open(path, encoding="utf-8").read()
        mark = "  mitcad_cargo_test(core.model_testkit mitcad-model-testkit)\n"
        if mark not in t:
            refuse(["core/CMakeLists.txt: no line to put the crate's test after"])
        reads = "\n    READS " + " ".join(self.p["reads"]) if self.p["reads"] else ""
        t = t.replace(mark, mark + "  # Taken out of the model (mitcad#6408).\n  mitcad_cargo_test(core.%s mitcad-%s%s)\n" % (
            self.crate.replace("-", "_"), self.crate, reads), 1)
        for x in self.p["reads"]:            # the model's own tests open it no more
            t = re.sub(r"(mitcad_cargo_test\(core\.model mitcad-model\s[^)]*?) " + re.escape(x), r"\1", t, count=1)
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
