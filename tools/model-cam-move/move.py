#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Moves CAM's commands out of core/model into the crate core/model-cam (mitcad#6409).

  python3 -I move.py WORKTREE FILES.txt [--check]

FILES.txt lists what moves and what stays. The new crate depends on the model; the `impl Document` blocks
become extension traits, as in core/model-build. The script reads the tree as it is, so it is run again on a
newer dev instead of being merged by hand. It refuses (exit 2, nothing written) when a listed file is gone, when
a new file is in no list, or when the model has grown a use of something that moves: it then prints the item and
its users. --check stops there.

Text only: it compiles nothing. What it cannot see (inferred types, a macro's own names) the compile finds.
"""
import collections
import concurrent.futures
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import check_set  # noqa: E402
import graph  # noqa: E402

LICENCE = "// SPDX-License-Identifier: MIT\n"
CRATE = "model-cam"
LIB = "mitcad_model_cam"
DESCRIPTION = "The CAM commands above the MitCad model: setups, operations, holes, stock and posting"
# The model's items for this crate alone: a module of core/model/src/internal.rs.
SHOWN = "model_cam"
DOC = """//! CAM on a document (docs/cam.md): the commands for machines, tools, setups
//! and operations, hole finding, turning, the playback, the stock and the
//! programs posted. A crate of its own above `mitcad-model` (mitcad#6409), so
//! that a change in a CAM command does not compile the model again.
//!
//! What the design file keeps of CAM (`CamState`) stays in the model
//! (`mitcad_model::cam`) and is re-exported by [`cam`], so that this crate is
//! the whole of CAM for its users; the toolpaths are `mitcad-cam`'s. The
//! document's CAM methods are extension traits of
//! [`Document`](mitcad_model::Document): import the [`prelude`] to call them.

// The tests: the model code they reach, compiled for the mock kernel in the
// support crate, is linked from there instead of compiled again
// (mitcad#3741, core/model-tests/README.md).
#[cfg(test)]
use mitcad_model_tests_support as _;

"""
WORD = re.compile(r"[A-Za-z_]\w*")
VIS = r"pub(?:\s*\([^)]*\))?\s+"
# The document's own fields that the moved methods read, and the accessors that read them from outside.
ACCESSORS = {"state": "state", "result": "last_result"}
# How the moved files name a document or its state.
RECEIVER = r"(?:\bself|\bdocument|\bdoc|\bstate|\bstate\(\)|\bnext|\bsource|\bSelf|\bDocument|\bDocState)\s*(?:\.|::)\s*"


def read_files(path):
    p = {"files": set(), "folders": [], "stays": set(), "coming": set()}
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.split("#")[0].strip()
            if not line:
                continue
            k, _, v = line.partition(" ")
            if k == "folder":             # every file dev has in it
                p["folders"].append(v.strip().rstrip("/") + "/")
            elif k in ("file", "stays", "coming"):
                p["files" if k == "file" else k].add(v.strip())
            else:
                sys.exit("%s: unknown line: %s" % (path, line))
    return p


def refuse(lines):
    for x in lines:
        print("move.py: " + x, file=sys.stderr)
    sys.exit(2)


class Mover:
    def __init__(self, worktree, lists):
        self.wt, self.p = worktree, lists
        self.c = graph.Crate(worktree)
        self.src = self.c.src
        self.dst = os.path.join(worktree, "core", CRATE, "src")
        self.moved = lists["files"] | {p for p in self.c.prod for d in lists["folders"] if p.startswith(d)}
        self.tests = set()
        self.text = {p: f.raw for p, f in self.c.files.items()}
        self.modof = {f.module: p for p, f in self.c.files.items()}
        self.shown = {}                  # name -> module: what the model shows this crate alone
        self.widened = set()
        self.problems = []
        self.others = {}
        self.gated = set()               # the test-only modules the tests read
        self.fields = None               # see own_fields
        # Types a macro writes, which the text does not show as items.
        self.made_by_macro = {("features",): {"FeatureDef"}}
        for module, names in self.made_by_macro.items():
            for n in names:
                self.c.defs[module].setdefault(n, (self.c.modfile[module], "enum", "pub"))

    # -- before anything is written -------------------------------------------------------------------------

    def check(self):
        listed = self.p["files"] | self.p["stays"]
        gone = sorted(listed - set(self.c.files))
        if gone:
            refuse("not there any more: %s (renamed or removed on dev? correct the list)" % g for g in gone)
        bad = []
        for d in {os.path.dirname(p) for p in self.p["stays"]}:
            bad += ["new on dev, in neither list: %s" % p for p in sorted(self.c.prod)
                    if os.path.dirname(p) == d and p not in self.moved | self.p["stays"] | self.p["coming"]]
        self.tests = set(check_set.owned_tests(self.c, self.moved))
        r = check_set.problems(self.c, self.moved)
        by = collections.defaultdict(set)
        for d, i, u in r["broken"]:
            by[(d, i)].add(u)
        for (d, i), u in sorted(by.items()):
            bad.append("%s :: %s moves, but the model uses it: %s" % (d, i, ", ".join(sorted(u)[:5])))
        bad += ["a macro of the other side: " + x for x in r["macro"]]
        for o in r["orphan"]:
            m = re.search(r"impl (?:.* for )?(\w+) \(", o)
            if m.group(1) not in ("Document", "DocState", "CamState") or " for " in o:
                bad.append("impl away from its type: " + o)
        if bad:
            refuse(bad)
        print("%s: %d files and %d test files, %d production lines" % (
            CRATE, len(self.moved), len(self.tests), sum(self.c.prod[p] for p in self.moved)))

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

    def open_path(self, module):
        """Whether other crates can name the module: `pub mod` all the way."""
        return all(self.c.defs[module[:k]].get(module[k], (0, 0, ""))[2] == "pub" for k in range(len(module)))

    # -- what the model opens -------------------------------------------------------------------------------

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
        """Makes a top-level item of a staying file `pub`, and the types its signature names."""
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
            self.text[p] = raw[:at] + "#[doc(hidden)]\npub " + raw[m.end():]
        brace = raw.find("{", at, e)
        self.widen_words(p, raw[at:brace if brace > 0 else e])
        self.widen_words(p, self.shown_fields(raw[at:e], r"pub"))

    @staticmethod
    def shown_fields(item, vis):
        """The types a struct's fields of that visibility show, or an enum's whole body: as visible as the item
        itself they must be."""
        text = graph.blank(item)
        brace = text.find("{")
        if brace < 0 or not re.match(r"(?:%s)?(?:struct|enum|union)\b" % VIS, text):
            return ""
        body = text[brace + 1:graph.closing(text, brace) - 1]
        if re.match(r"(?:%s)?enum\b" % VIS, text):
            return body
        return "\n".join(m.group(1) for m in re.finditer(
            r"(?:%s)\s+\w+\s*:(?!:)(.*?)(?=,\s*(?:#|pub\b|\w+\s*:(?!:)|\Z)|\Z)" % vis, body, re.S))

    def widen_words(self, p, signature):
        module = self.c.files[p].module
        for w in sorted(set(re.findall(r"(?:\b\w+\s*::\s*)*\b[A-Z]\w+\b", graph.blank(signature)))):
            path = tuple(x.strip() for x in w.split("::"))
            r = self.locate(module, path if path[0] in ("crate", "super", "self") else ("self",) + path)
            if r and r[0] == "item":
                home = self.c.defs[r[1]][r[2]]
                if not self.going(home[0]) and home[2] != "pub":
                    self.widen_item(home[0], r[2])

    def widen_methods_and_fields(self):
        """The document's methods and fields that the moved files use, and other methods seen to be called."""
        body = "\n".join(graph.blank(self.c.files[p].raw) for p in sorted(self.moved | self.tests))
        called = set(re.findall(RECEIVER + r"(\w+)\s*(?:::\s*<|\()", body))
        read = set(re.findall(r"\bstate(?:\(\))?\s*\.\s*(\w+)\b(?!\s*\()", body))
        own = {n for q in self.moved for _, n, *_ in self.c.files[q].methods}
        for p in sorted(set(self.c.prod) - self.moved):
            f = self.c.files[p]
            seen = {i[1:] for (a, b), items in self.c.edges.items() if b == p and a in self.moved
                    for i in items if i.startswith(".")}
            for ty, n in sorted({(ty, n) for ty, n, v, trait, *_ in f.methods if trait is None and v != "pub"}):
                if n in called if ty in ("Document", "DocState") else n in seen and n not in own:
                    self.widen_method(p, n)
        self.widen_fields("document.rs", "DocState", read)

    def widen_method(self, p, name):
        pat = re.compile(r"^([ \t]+)((?:pub\s*\([^)]*\)\s+)?)((?:const\s+|unsafe\s+)*fn\s+%s\b)" % name, re.M)
        raw = self.text[p]
        masked = graph.blank(raw)
        signatures = []
        for m in reversed(list(pat.finditer(masked))):
            at = m.end(1)
            raw = raw[:at] + "#[doc(hidden)]\n" + m.group(1) + "pub " + raw[at + len(m.group(2)):]
            signatures.append(masked[m.end():masked.find("{", m.end())])
        self.text[p] = raw
        for x in signatures:             # after the edits: it edits the same text
            self.widen_words(p, x)

    def widen_fields(self, p, struct, names):
        raw = self.text[p]
        masked = graph.blank(raw)
        m = re.search(r"^pub struct %s\s*\{" % struct, masked, re.M)
        end = graph.closing(masked, m.end() - 1)
        for fm in reversed(list(re.finditer(r"^([ \t]+)pub\s*\([^)]*\)\s+(\w+)\s*:(?!:)", masked[m.end():end], re.M))):
            if fm.group(2) in names:
                at = m.end()
                raw = raw[:at + fm.end(1)] + "#[doc(hidden)]\n" + fm.group(1) + "pub " + raw[at + fm.start(2):]
        self.text[p] = raw

    # -- `impl Document` into extension traits --------------------------------------------------------------

    def traits(self, p):
        raw = self.text[p]
        text = graph.blank(raw)
        stem = "".join(x.capitalize() for x in re.split(r"[/_]", p[:-3]) if x not in ("document", "mod"))
        out, last, made, count = [], 0, [], collections.Counter()
        for m in re.finditer(r"^impl(<K: Kernel>)?\s+(Document<K>|DocState|CamState)\s*\{", text, re.M):
            end = graph.closing(text, m.end() - 1)
            gen, use = ("<K: Kernel>", "<K>") if m.group(1) else ("", "")
            document = m.group(2) == "Document<K>"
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
                head = [x for x in raw[i:fm.start()].strip("\n").split("\n") if x.strip()]
                sig = self.signature(raw[fm.start():b], text[fm.start():b])
                body = raw[fm.start() + len(fm.group(1) or ""):fe]
                if document:             # the field is the document's own: the accessor reads it
                    body = self.through_accessor(p, body)
                shown = [x for x in head if x.strip().startswith(("///", "#["))]
                kept = [x for x in head if not x.strip().startswith(("///", "#[")) or x.strip().startswith(("#[allow", "#[cfg"))]
                kind = "Commands" if (fm.group(1) or "").strip() == "pub" else "Ops"
                groups[kind].append(("".join(x + "\n" for x in shown) + "    " + sig + ";\n",
                                     "".join(x + "\n" for x in kept) + "    " + body + "\n"))
                self.open_types(p, text[fm.start():b])
                i = fe
            block = ""
            for kind, vis in (("Commands", "pub"), ("Ops", "pub(crate)")):
                if not groups[kind]:
                    continue
                name = stem + ("" if document else m.group(2)) + kind
                count[name] += 1
                name += str(count[name]) if count[name] > 1 else ""
                made.append((kind, name))
                what = "Commands and queries of this file" if kind == "Commands" else "What this crate alone calls of this file"
                block += "/// %s, on a %s.\n%s trait %s%s {\n%s}\n\nimpl%s %s%s for %s {\n%s}\n\n" % (
                    what, "document" if document else "design's CAM", vis, name, gen, "\n".join(g[0] for g in groups[kind]),
                    gen, name, use, m.group(2), "\n".join(g[1] for g in groups[kind]))
            out.append(raw[last:m.start()] + block.rstrip("\n"))
            last = end
        out.append(raw[last:])
        self.text[p] = "".join(out)
        left = re.search(r"^impl[^\n]*\b(?:Document|DocState)\b[^\n]*\{", re.sub(r"(?m)^impl[^\n]* for [^\n]*", "", graph.blank(self.text[p])), re.M)
        if left:
            self.problems.append("%s: an impl block the script does not read: %s" % (p, left.group(0)))
        return made

    def through_accessor(self, p, body):
        masked = graph.blank(body)
        names = "|".join(ACCESSORS)
        for m in re.finditer(r"&\s*mut\s+self\s*\.\s*(%s)\b(?!\s*\()" % names, masked):
            self.problems.append("%s: changes the document's %s in place" % (p, m.group(1)))
        for m in re.finditer(r"\bself\s*\.\s*(\w+)\b(?!\s*(?:\(|::))", masked):
            if m.group(1) in self.own_fields() and m.group(1) not in ACCESSORS:
                self.problems.append("%s: reads the document's own field %s, which has no accessor here" % (p, m.group(1)))
        for m in reversed(list(re.finditer(r"(&\s*)?\bself(\s*)\.\s*(%s)\b(?!\s*\()(?=(\s*\.)?)" % names, masked))):
            s = m.start() if m.group(1) and not m.group(4) else m.start() + len(m.group(1) or "")
            body = body[:s] + "self" + m.group(2) + "." + ACCESSORS[m.group(3)] + "()" + body[m.end():]
        return body

    def own_fields(self):
        """The fields of `Document` that another crate cannot read."""
        if self.fields is None:
            text = graph.blank(self.c.files["document.rs"].raw)
            m = re.search(r"^pub struct Document\b[^{;]*\{", text, re.M)
            body = text[m.end():graph.closing(text, m.end() - 1) - 1]
            self.fields = {x.group(2) for x in re.finditer(r"^    (pub(?:\s*\([^)]*\))?\s+)?(\w+)\s*:(?!:)", body, re.M)
                           if (x.group(1) or "").strip() != "pub"}
        return self.fields

    def open_types(self, p, signature):
        """The moved types a trait's signature names: as visible as the trait, the crate over."""
        module = self.c.files[p].module
        for w in set(re.findall(r"\b[A-Z]\w*\b", signature)):
            r = self.locate(module, ("self", w))
            if r and r[0] == "item":
                file, kind, vis = self.c.defs[r[1]][r[2]]
                if self.going(file) and vis != "pub" and (file, w) not in self.widened and kind in ("struct", "enum", "type"):
                    self.widened.add((file, w))
                    self.opened.add((file, kind, w))
                    if kind == "type":
                        s = graph.blank(self.c.files[file].raw)
                        t = re.search(r"\btype\s+%s\b[^;]*;" % w, s)
                        self.open_types(file, t.group(0))
                    else:                # and the types its fields show
                        s = graph.blank(self.c.files[file].raw)
                        t = re.search(r"^(?:%s)?%s\s+%s\b[^{;]*[{;]" % (VIS, kind, w), s, re.M)
                        end = graph.closing(s, t.end() - 1) if s[t.end() - 1] == "{" else t.end()
                        self.open_types(file, self.shown_fields(s[t.start():end], r"pub(?:\s*\(crate\))?"))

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
        names = collections.defaultdict(lambda: collections.defaultdict(set))
        for (module, name), r in need.items():
            if name in ("testing", "test_support") and not module or module[:1] in (("testing",), ("test_support",)):
                self.gated.add(module[0] if module else name)
                continue
            if module[:1] == ("cam",) and self.open_path(module) and self.model_shows(module, name, r):
                continue                 # `cam` re-exports the whole of `mitcad_model::cam`
            if r[0] == "ext":
                path = r[1]
            elif r[0] == "mod":
                if self.going(self.c.modfile.get(r[1], "")):
                    path = ("crate",) + r[1]
                else:
                    continue
            else:
                home, _, vis = self.c.defs[r[1]][r[2]]
                if self.going(home):
                    path = ("crate",) + r[1] + (r[2],)
                elif vis == "pub" and self.open_path(r[1]):
                    path = ("mitcad_model",) + r[1] + (r[2],)
                elif self.at_root(r):
                    path = ("mitcad_model", r[2])
                else:
                    if self.shown.setdefault(r[2], r[1]) != r[1]:
                        self.problems.append("two items named %s to show" % r[2])
                    self.widen_item(home, r[2])
                    path = ("mitcad_model", "internal", SHOWN, r[2])
            if path == ("crate",) + module + (name,):
                continue
            names[module]["::".join(path[:-1])].add(path[-1] if path[-1] == name else "%s as %s" % (path[-1], name))
        children = collections.defaultdict(list)
        for p in sorted(self.moved | self.tests):
            m = self.c.files[p].module
            if self.going(self.modof_parent(m[:-1])):
                continue
            attr = "#[cfg(test)]\n" if self.c.files[p].test else ""
            plain = "/".join(m)
            if p not in (plain + ".rs", plain + "/mod.rs"):      # the model declares it with #[path]
                attr += '#[path = "%s"]\n' % os.path.relpath(p, "/".join(m[:-1]) or ".")
            note = ""
            if not self.c.files[p].test:             # the comment over its `mod` line goes with it
                parent = self.c.modfile.get(m[:-1], "lib.rs")
                line = re.search(r"^[ \t]*(?:%s)?mod\s+%s\s*;" % (VIS, m[-1]), graph.blank(self.c.files[parent].raw), re.M)
                raw = self.c.files[parent].raw
                note = "".join(x + "\n" for x in raw[self.with_docs(raw, line.start()):line.start()].split("\n") if x.strip())
            children[m[:-1]].append((m[-1], "%s%s%smod %s;" % (note, attr, "" if self.c.files[p].test else "pub ", m[-1])))
        nodes = set(names) | set(children)
        for n in list(nodes):
            for k in range(len(n)):
                nodes.add(n[:k])
        files = {}

        def show(module):
            body = [x for _, x in sorted(children.get(module, []))]
            if module == ("cam",):
                body += ["", "pub use mitcad_model::cam::*;"]
            for prefix, ns in sorted(names.get(module, {}).items()):
                path = prefix + "::{" + ", ".join(sorted(ns)) + "}" if prefix else ", ".join(ns)
                body.append("#[allow(unused_imports)]\npub(crate) use %s;" % path)
            for n in sorted(x for x in nodes if len(x) == len(module) + 1 and x[:-1] == module):
                if any(c[:len(n)] == n for c in children):
                    files["/".join(n) + "/mod.rs"] = LICENCE + HEAD[n] + "\n" + show(n)
                    body.append("pub mod %s;" % n[-1])
                else:
                    body.append("pub(crate) mod %s {\n%s}" % (n[-1], show(n)))
            return "\n".join(body) + "\n"

        return show(()), files

    def model_shows(self, module, name, r):
        """Whether `mitcad_model::<module>::<name>` can be named from outside once it is widened."""
        d = self.c.defs[module].get(name)
        if d:
            if d[1] != "mod" and d[2] != "pub":
                self.widen_item(d[0], name)
            return d[1] != "mod" or d[2] == "pub"
        im = self.c.imports[module].get(name)
        return bool(im) and im[1] == "pub"

    def at_root(self, r):
        im = self.c.imports[()].get(r[2])
        return bool(im) and im[1] == "pub" and self.locate((), ("self", r[2])) == r

    def modof_parent(self, module):
        while module and module not in self.modof:
            module = module[:-1]
        return self.modof.get(module, "lib.rs")

    # -- the model's side -----------------------------------------------------------------------------------

    def drop_modules(self):
        for p in sorted(self.moved):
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
            self.text[parent] = raw[:self.with_docs(raw, hit.start())] + raw[hit.end():]

    def drop_uses(self):
        """Imports in the model of what moved above it."""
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
                    elif r and r[0] == "mod":
                        home = self.c.modfile.get(r[1])
                    (gone if home and self.going(home) else keep).append((q, a, r))
                if not gone:
                    continue
                if p in ("lib.rs", "internal.rs") and m.group(2).strip() == "pub":
                    self.problems.append("%s re-exports %s, which moves" % (p, ", ".join(a for _, a, _ in gone)))
                text = ""
                if keep:
                    text = "%s%suse {%s};\n" % (m.group(1), m.group(2), ", ".join(
                        "::".join(q) + ("::*" if a == "*" else "" if a == q[-1] else " as " + a) for q, a, _ in keep))
                edits.append((m.start(), m.end(), text))
            for s, e, t in reversed(edits):
                raw = raw[:s] + t + raw[e:]
            self.text[p] = raw


    def show_names(self):
        """The module of core/model/src/internal.rs for this crate, and the modules on the way to its items."""
        by = collections.defaultdict(set)
        for name, module in self.shown.items():
            by[module].add(name)
            for k in range(2, len(module) + 1):          # a private `mod x;` readable from `internal`
                parent = self.c.modfile.get(module[:k - 1], "lib.rs")
                self.text[parent] = re.sub(r"^([ \t]*)mod(\s+%s\s*[;{])" % module[k - 1], r"\1pub(crate) mod\2",
                                           self.text[parent], flags=re.M)
        body = "\n/// What the CAM crate (`mitcad-model-cam`, mitcad#6409) reads of the model's\n/// insides.\npub mod %s {\n" % SHOWN
        for module, ns in sorted(by.items()):
            body += "    pub use %s::{%s};\n" % ("::".join(("crate",) + module), ", ".join(sorted(ns)))
        self.text["internal.rs"] = self.text["internal.rs"].rstrip("\n") + "\n" + body + "}\n"

    # -- the other crates -----------------------------------------------------------------------------------

    def outside(self):
        """The other crates: the paths of the modules that moved, and the prelude where a moved method is
        called."""
        calls = {n for p in self.moved for ty, n, v, t, *_ in self.c.files[p].methods
                 if v == "pub" and t is None and ty in ("Document", "DocState", "CamState")}
        inherent = {n for p, f in self.c.files.items() if p not in self.moved for ty, n, _, t, *_ in f.methods
                    if t is None and ty in ("Document", "DocState")}
        both = sorted(calls & inherent)
        if both:
            self.problems.append("methods the document has twice: " + ", ".join(both))
        heads = [self.c.files[p].module for p in self.moved]
        paths = sorted({m for m in heads if self.open_path(m)})
        prefix = re.compile(r"\bmitcad_model(::(?:%s)\b)" % "|".join("::".join(m) for m in paths))
        call = re.compile(r"(?:\.|::)\s*(?:%s)\s*(?:::\s*<[^()]*>\s*)?\(" % "|".join(sorted(calls)))
        maybe = re.compile(r"\b(?:%s)\b" % "|".join(sorted(calls | {m[-1] for m in paths})))
        r = subprocess.run(["git", "-C", self.wt, "grep", "-lE", "mitcad_model|cam", "--", "core/*.rs"],
                           capture_output=True, text=True, check=True)
        changed = []
        for path in r.stdout.split("\n"):
            if not path or path.startswith(("core/model/", "core/%s/" % CRATE)):
                continue
            with open(os.path.join(self.wt, path), encoding="utf-8") as h:
                raw = h.read()
            if not maybe.search(raw):
                continue
            new = self.outside_text(raw, paths, prefix, call)
            if new != raw:
                self.put(os.path.join(self.wt, path), new)
                changed.append(path)
        for d in sorted({self.crate_of(p) for p in changed}):
            self.depend(os.path.join(self.wt, d, "Cargo.toml"),
                        "# The CAM commands (mitcad#6409).\nmitcad-%s = { path = \"%s\" }\n" % (
                            CRATE, os.path.relpath("core/" + CRATE, d)))
        return changed

    def crate_of(self, path):
        d = os.path.dirname(path)
        while not os.path.exists(os.path.join(self.wt, d, "Cargo.toml")):
            d = os.path.dirname(d)
        return d

    def outside_text(self, raw, paths, prefix, call):
        masked = graph.blank(raw)
        edits = []
        for m in re.finditer(r"^([ \t]*)((?:pub(?:\s*\([^)]*\))?\s+)?)use\s+(mitcad_model\s*::[^;]+);", masked, re.M):
            leaves = graph.use_tree(m.group(3))
            gone = [x for x in leaves if any(x[0][1:1 + len(p)] == p for p in paths)]
            if not gone:
                continue
            keep = [x for x in leaves if x not in gone]
            text = ""
            for lib, ls in ((None, keep), (LIB, gone)):
                by = collections.defaultdict(list)
                for q, a in ls:
                    q = (lib or "mitcad_model",) + q[1:]
                    if a == "*":
                        by[q].append("*")
                    else:
                        by[q[:-1]].append(q[-1] + ("" if a == q[-1] else " as " + a))
                for q, ns in by.items():
                    text += "%s%suse %s::%s;\n" % (m.group(1), m.group(2), "::".join(q),
                                                  ns[0] if len(ns) == 1 else "{%s}" % ", ".join(ns))
            edits.append((m.start(), m.end(), text.rstrip("\n")))
        for s, e, t in reversed(edits):
            raw = raw[:s] + t + raw[e:]
        raw = prefix.sub(lambda m: LIB + m.group(1), raw)
        if call.search(graph.blank(raw)) and LIB + "::prelude" not in raw:
            raw = self.with_import(raw, "use %s::prelude::*;\n" % LIB)
        return raw

    @staticmethod
    def with_import(raw, line):
        """`line` before the file's first `use` at its margin (rustfmt sorts it in)."""
        m = re.search(r"^use (?!mitcad_model_tests_support as _)", graph.blank(raw), re.M)
        if m:
            return raw[:m.start()] + line + raw[m.start():]
        return Mover.after_header(raw, line)

    @staticmethod
    def after_header(raw, line):
        """`line` after the file's own documentation and inner attributes."""
        at = 0
        for m in re.finditer(r"[^\n]*\n", raw):
            s = m.group(0).strip()
            if s.startswith(("//!", "#![", "// SPDX")) or s == "":
                at = m.end()
            else:
                break
        return raw[:at] + line + raw[at:]

    @staticmethod
    def depend(toml, lines, section="dependencies"):
        """Adds a dependency at the end of its section."""
        with open(toml, encoding="utf-8") as f:
            t = f.read()
        name = re.search(r"^(mitcad-[\w-]+)", lines, re.M).group(1)
        if re.search(r"^%s\b" % re.escape(name) + r"\s*=", t, re.M):
            return
        if "[%s]" % section not in t:
            section = "dev-dependencies"
        m = re.search(r"^\[%s\]\n.*?(?=\n*(?:^\[|\Z))" % section, t, re.M | re.S)
        t = t[:m.end()] + "\n" + lines.rstrip("\n") + t[m.end():]
        with open(toml, "w", encoding="utf-8") as f:
            f.write(t)

    # -- all of it ------------------------------------------------------------------------------------------

    def run(self):
        self.opened = set()
        need = self.needs()
        root, parents = self.new_modules(need)
        self.widen_methods_and_fields()
        made = {p: self.traits(p) for p in sorted(self.moved)}
        for p in self.moved:             # the prelude names the traits through their files' modules
            self.text[p] = re.sub(r"^mod (\w+);", lambda m: ("pub(crate) " if self.c.files[p].module + (m.group(1),) in {
                self.c.files[q].module for q in self.moved} else "") + m.group(0), self.text[p], flags=re.M)
        for file, kind, name in sorted(self.opened):
            self.text[file], n = re.subn(r"^(?:%s)?%s %s\b" % (VIS, kind, name), "pub(crate) %s %s" % (kind, name),
                                         self.text[file], count=1, flags=re.M)
            if not n:
                self.problems.append("%s: %s %s not found" % (file, kind, name))
        for p in self.moved | self.tests:
            if re.search(r"\.\s*\w+\s*(?:::\s*<[^()]*>\s*)?\(|\bDocument::", graph.blank(self.text[p])) and "Document" in self.text[p] \
                    or p in self.tests or made.get(p):
                self.text[p] = self.with_import(self.text[p], "#[allow(unused_imports)]\nuse crate::ops::*;\n\n")
        self.drop_modules()
        self.drop_uses()
        self.show_names()
        lib = LICENCE + DOC + root
        if "testing" in self.gated:
            lib += "#[cfg(test)]\npub(crate) use mitcad_model_testkit as testing;\n"
        if "test_support" in self.gated:
            lib += "#[cfg(test)]\npub(crate) use mitcad_model::test_support;\n"
        every = [("crate::" + "::".join(self.c.files[p].module), kind, name) for p, ts in made.items() for kind, name in ts]
        lib += "\n/// The CAM commands and queries of a [`Document`](mitcad_model::Document):\n/// import them to call them.\npub mod prelude {\n%s}\n" % "".join(
            "    pub use %s::%s;\n" % (at, name) for at, kind, name in every if kind == "Commands")
        lib += "\n/// Every method of this crate, for its own files (some are called in their own\n/// file only).\n#[allow(unused_imports)]\npub(crate) mod ops {\n    pub(crate) use crate::prelude::*;\n%s}\n" % "".join(
            "    pub(crate) use %s::%s;\n" % (at, name) for at, kind, name in every if kind == "Ops")
        if self.problems:
            refuse(sorted(set(self.problems)))
        self.write(lib, parents)
        changed = self.outside()
        if self.problems:
            refuse(sorted(set(self.problems)))
        print("files of other crates: %d" % len(changed))
        self.finish()

    @staticmethod
    def put(path, text):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(text)

    def write(self, lib, parents):
        for p in sorted(self.moved | self.tests):
            to = os.path.join(self.dst, p)
            os.makedirs(os.path.dirname(to), exist_ok=True)
            os.replace(os.path.join(self.src, p), to)
            self.put(to, self.text[p])
        for p, f in self.c.files.items():
            if not self.going(p) and self.text[p] != f.raw:
                self.put(os.path.join(self.src, p), self.text[p])
        self.put(os.path.join(self.dst, "lib.rs"), lib)
        for p, t in parents.items():
            self.put(os.path.join(self.dst, p), t)
        self.manifests()
        self.paths_elsewhere()

    def paths_elsewhere(self):
        """The moved files' paths in documents, tools and comments, and the folders of the scoped checks."""
        r = subprocess.run(["git", "-C", self.wt, "grep", "-lIF", "core/model"], capture_output=True, text=True, check=True)
        gone = self.moved | self.tests
        file = re.compile(r"core/model/src/([\w/]+\.rs)")
        folder = re.compile(r"core/model/src/(%s)(?!\w|\.\w|/\w)" % "|".join(x.rstrip("/") for x in self.p["folders"]))
        shared = {os.path.dirname(x) for x in self.p["stays"]}
        n = 0
        for f in r.stdout.split("\n"):
            path = os.path.join(self.wt, f)
            # The records of the reference's reading keep the paths and lines they were read at; the light check
            # names the place the commands left.
            if not f or not os.path.isfile(path) or f.startswith(("tools/reference-move/check-", "tools/model-cam-move/",
                                                                 "tools/light-checks/")):
                continue
            with open(path, encoding="utf-8", newline="") as h:
                old = h.read()
            new = file.sub(lambda m: "core/%s/src/%s" % (CRATE, m.group(1)) if m.group(1) in gone else m.group(0), old)
            new = folder.sub(r"core/%s/src/\1" % CRATE, new)
            if "check-all sources:" in new:
                new = "".join(self.sources(line, shared) for line in new.splitlines(True))
            if new != old:
                n += 1
                self.put(path, new)
        print("files that named a moved path: %d" % n)

    @staticmethod
    def sources(line, shared):
        """A test's sources that name a folder both crates share: the new crate's folder beside it."""
        if "check-all sources:" not in line:
            return line
        for d in ["core/model", "core/model/src"] + ["core/model/src/" + x for x in sorted(shared)]:
            to = d.replace("core/model", "core/" + CRATE, 1)
            if re.search(r"(?<= )%s(?=\s|$)" % re.escape(d), line) and not re.search(r"(?<= )%s(?=\s|$)" % re.escape(to), line):
                line = re.sub(r"(?<= )%s(?=\s|$)" % re.escape(d), d + " " + to, line, count=1)
        return line

    def manifests(self):
        core = os.path.join(self.wt, "core")
        with open(os.path.join(core, "model/Cargo.toml"), encoding="utf-8") as f:
            model = f.read()
        deps = re.search(r"^\[dependencies\]\n(.*?)(?=^\[)", model, re.S | re.M).group(1)
        used = set()
        for b, _, fs in os.walk(self.dst):
            for x in fs:
                with open(os.path.join(b, x), encoding="utf-8") as h:
                    used |= set(re.findall(r"\b(?:mitcad_\w+|serde\w*)\b", graph.blank(h.read())))
        lines = ["mitcad-model.workspace = true"]
        for line in deps.split("\n"):
            m = re.match(r"([\w-]+)(?:\.workspace)?\s*=", line)
            if m and m.group(1).replace("-", "_") in used and "optional" not in line:
                lines.append(line)
        self.put(os.path.join(core, CRATE, "Cargo.toml"), """# SPDX-License-Identifier: MIT
[package]
name = "mitcad-%s"
description = "%s"
version.workspace = true
edition.workspace = true
license.workspace = true
rust-version.workspace = true
publish.workspace = true

[dependencies]
%s

[dev-dependencies]
# The mock kernel and the shared fixtures of the model's tests.
mitcad-model = { workspace = true, features = ["testing"] }
mitcad-model-testkit = { path = "../model-testkit" }
# The model code the tests reach, compiled once for the mock kernel there
# (mitcad#3741). A dev-dependency on a crate above this one, which cargo
# allows.
mitcad-model-tests-support = { path = "../model-tests/support" }

[features]
# Counts the operations computed, for the tests of other crates
# (`mitcad_model::cam::operations_computed_on_this_thread`).
testing = ["mitcad-model/testing"]
""" % (CRATE, DESCRIPTION, "\n".join(lines)))
        self.depend(os.path.join(core, "model-tests/support/Cargo.toml"), "# Its count of the operations computed, for the CAM tests"
                    " (mitcad#6409).\nmitcad-%s = { path = \"../../%s\", features = [\"testing\"] }\n" % (CRATE, CRATE))
        self.edit(os.path.join(core, "Cargo.toml"), r'^(members = \[.*?)\]$', r'\1, "%s"]' % CRATE)
        self.edit(os.path.join(core, "CMakeLists.txt"), r"^(  mitcad_cargo_test\(core\.model mitcad-model\b[^)]*\)\n)",
                  r"\1  # CAM's commands above the model (mitcad#6409).\n  mitcad_cargo_test(core.model_cam mitcad-%s)\n" % CRATE)

    @staticmethod
    def edit(path, pattern, to):
        with open(path, encoding="utf-8") as f:
            t = f.read()
        t, n = re.subn(pattern, to, t, count=1, flags=re.M)
        if n != 1:
            refuse(["%s: the place to add to is not there" % path])
        with open(path, "w", encoding="utf-8") as f:
            f.write(t)

    def finish(self):
        """The lock file's new entry, and rustfmt on the files that changed."""
        toml = os.path.join(self.wt, "core/Cargo.toml")
        subprocess.run(["cargo", "update", "--workspace", "--offline", "--quiet", "--manifest-path", toml], check=True)
        subprocess.run(["git", "-C", self.wt, "add", "core"], check=True)
        r = subprocess.run(["git", "-C", self.wt, "diff", "--cached", "--name-only", "--diff-filter=d", "HEAD", "--", "core"],
                           capture_output=True, text=True, check=True)
        crates = sorted({self.crate_of(f) for f in r.stdout.split("\n") if f.endswith(".rs")})
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            done = list(pool.map(lambda d: subprocess.run(
                ["cargo", "fmt", "--manifest-path", os.path.join(self.wt, d, "Cargo.toml")]).returncode, crates))
        if any(done):
            refuse(["rustfmt refused the text of " + ", ".join(d for d, x in zip(crates, done) if x)])


HEAD = {
    ("cam",): "//! CAM's tools, libraries of posts and holes, outlines and simulation options, with\n"
              "//! the stored types of [`mitcad_model::cam`] re-exported beside them.\n",
    ("document",): "//! The document's CAM commands (`cam`) and the model's names they use.\n",
}


def main():
    worktree, lists = [a for a in sys.argv[1:] if not a.startswith("--")]
    m = Mover(os.path.abspath(worktree), read_files(lists))
    m.check()
    if "--check" not in sys.argv:
        m.run()


if __name__ == "__main__":
    main()
