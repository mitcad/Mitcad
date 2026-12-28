# SPDX-License-Identifier: MIT
"""The Rust items of a tree and where a path leads, read from the text
(mitcad#6777). A library of rust-slips.py.

Comments and the contents of strings are blanked first. A file is read when
a path leads to it, so a branch's check reads a small part of the crates. A
path that the text cannot follow (another crate's item, a macro's, a file
made by a build script) is EXTERNAL: nothing is said of it.
"""

import bisect
import posixpath
import re
import tomllib

import treelib

# Each begins with a character of its own, so that a search passes over the
# others quickly; what stands before a `"` says whether its string is raw.
TOKEN = re.compile(r"""//[^\n]*|/\*|"|'(?:\\u\{[0-9a-fA-F_]+\}|\\x[0-9a-fA-F]{2}|\\.|[^\\'\n])'""", re.S)
STRING = re.compile(r'[^"\\]*(?:\\.[^"\\]*)*', re.S)
RAW = re.compile(r"(?<![A-Za-z0-9_])b?r(#*)")
NESTED = re.compile(r"/\*|\*/")
NOT_NEWLINE = re.compile(r"[^\n]")
WORD = re.compile(r"\w+")
OPENING, CLOSING = "([{", ")]}"


def spaces(piece):
    return NOT_NEWLINE.sub(" ", piece) if "\n" in piece else " " * len(piece)


def raw_hashes(src, at, low):
    """The `#`s before the `"` at an index when its string is raw, else
    None; `low`: where the text not read yet starts."""
    if src[at - 1:at] not in ("r", "#"):
        return None
    first = at
    while first > low and src[first - 1] == "#":
        first -= 1
    for start in (first - 2, first - 1):        # br, r
        match = RAW.match(src, start, at) if start >= low else None
        if match and match.end() == at:
            return match.group(1)
    return None


def blank(src):
    """The source with its comments and the contents of its strings as
    spaces, every character where it was."""
    out, last, i, n = [], 0, 0, len(src)
    while True:
        match = TOKEN.search(src, i)
        if not match:
            break
        low = i
        start, i = match.span()
        text = match.group(0)
        if text.startswith("//"):
            wipe = (start, i)
        elif text == "/*":
            depth = 1
            while depth:
                nested = NESTED.search(src, i)
                if not nested:
                    i = n
                    break
                depth += 1 if nested.group(0) == "/*" else -1
                i = nested.end()
            wipe = (start, i)
        elif text == '"':
            hashes = raw_hashes(src, start, low)
            if hashes is None:
                end, close = STRING.match(src, i).end(), '"'
            else:
                close = '"' + hashes
                end = src.find(close, i)
                end = n if end < 0 else end
            wipe = (i, end)
            i = min(n, end + len(close))
        else:
            wipe = (start + 1, i - 1)
        if wipe[1] > wipe[0]:
            out.append(src[last:wipe[0]])
            out.append(spaces(src[wipe[0]:wipe[1]]))
            last = wipe[1]
    out.append(src[last:])
    return "".join(out)


BRACKET = re.compile(r"[(){}\[\]]")


def brackets(text):
    """{the index of an opening bracket: that of its closing one}."""
    pair, stack = {}, []
    for match in BRACKET.finditer(text):
        if match.group(0) in OPENING:
            stack.append(match.start())
        elif stack:
            pair[stack.pop()] = match.start()
    for at in stack:
        pair[at] = len(text)
    return pair


SPLIT = re.compile(r"[(\[{)\]},<>|]")
RETURNS = re.compile(r"\s*->[^{]*(?=\{)")
CLOSURE = re.compile(r"(?:&\s*(?:mut\b)?\s*|\b(?:move|async|static)\b\s*)*")


def split(text, start, end, pair, angles=True):
    """[(start, end)] of the comma-separated parts of text[start:end] at
    its own depth. With `angles` (types) a comma between < and > parts
    nothing; without (arguments) one of a closure's parameters does not."""
    out, depth, first, i = [], 0, start, start
    while True:
        match = SPLIT.search(text, i, end)
        if not match:
            break
        char, at = match.group(0), match.start()
        i = at + 1
        if char in OPENING:
            i = pair.get(at, end) + 1
        elif angles and char == "<":
            depth += 1
        elif angles and char == ">" and text[at - 1] not in "-=":
            depth -= 1
        elif char == "|" and not angles:
            before = text[first:at].strip()
            if CLOSURE.fullmatch(before) or before.endswith(("=", "(", "return")):
                close = text.find("|", at + 1, end)
                while close > 0 and any(text[k] in OPENING and pair.get(k, 0) > close for k in range(at + 1, close)):
                    close = text.find("|", close + 1, end)
                i = close + 1 if close > 0 else at + 1
                given = RETURNS.match(text, i, end)     # its type's commas; a block follows
                i = given.end() if given else i
        elif char == "<" and (text[at - 2:at] == "::" or text[first:at].strip() in ("", "&", "&mut")):
            inner, k = 1, at + 1
            while k < end and inner:
                inner += {"<": 1, ">": 0 if text[k - 1] == "-" else -1}.get(text[k], 0)
                k += 1
            i = k
        elif char == "," and depth <= 0:
            out.append((first, at))
            first = i
    if text[first:end].strip():
        out.append((first, end))
    return out


ITEM = re.compile(
    r"(?P<vis>pub(?:\s*\([^)]*\))?\s+)?"
    r"(?:(?:default|unsafe|async|safe)\s+|extern\s+(?:\"[^\"]*\"\s*)?(?=fn|unsafe)|const\s+(?=fn|unsafe|async|extern))*"
    r"(?P<kind>fn|struct|enum|union|trait|type|const|static|mod|use|impl|macro_rules!)(?=[\s<!{(])"
    r"\s*(?:mut\s+)?(?P<name>(?:r#)?\w+)?")
EXTERN_BLOCK = re.compile(r"(?:unsafe\s+)?extern\s*(?:\"[^\"]*\")?\s*\{")
MACRO_CALL = re.compile(r"((?:\w+\s*::\s*)*\w+)\s*!\s*(?:\w+\s*)?[({\[]")
CFG = re.compile(r"#\s*!?\[\s*cfg(?:_attr)?\s*\(")


def use_tree(text, prefix=()):
    """[(path, alias or "*")] of the leaves of a use tree."""
    out, depth, parts, start = [], 0, [], 0
    for i, char in enumerate(text):
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
        elif char == "," and not depth:
            parts.append(text[start:i])
            start = i + 1
    parts.append(text[start:])
    for part in parts:
        part = part.strip()
        if not part:
            continue
        brace = part.find("{")
        if brace >= 0:
            head = tuple(s.strip().removeprefix("r#") for s in part[:brace].split("::") if s.strip())
            if part.startswith("::"):
                head = ("",) + head
            out += use_tree(part[brace + 1:part.rfind("}")], prefix + head)
            continue
        named = re.match(r"(.*?)\s+as\s+(\w+)$", part, re.S)
        alias = named.group(2) if named else None
        part = named.group(1) if named else part
        path = prefix + (("",) if part.startswith("::") else ()) \
            + tuple(s.strip().removeprefix("r#") for s in part.split("::") if s.strip())
        if path and path[-1] == "self" and len(path) > 1:
            path = path[:-1]
        if not path:
            continue
        if path[-1] == "*":
            out.append((path[:-1], "*"))
        else:
            out.append((path, alias or path[-1]))
    return out


NESTED_ITEM = re.compile(r"(?:pub(?:\([^)]*\))?\s+)?(?:(use)\s+([^;]+);"
                         r"|(?:const\s+|unsafe\s+)?(struct|enum|fn|trait|const|static|type|mod|union)\s+(\w+)"
                         r"|(macro_rules!)\s*(\w+))")


class Item:
    """An item's definition. `module` is its inline module in the file,
    `body` the indexes of its braces or None."""

    __slots__ = ("kind", "name", "vis", "cfg", "start", "head", "body", "file", "module", "attrs", "macro", "owner")

    def __init__(self, kind, name, vis, cfg, start, head, body, file, module, attrs, macro, owner=None):
        self.kind, self.name, self.vis, self.cfg, self.start = kind, name, vis, cfg, start
        self.head, self.body, self.file, self.module = head, body, file, module
        self.attrs, self.macro, self.owner = attrs, macro, owner

    def line(self):
        return self.file.line(self.start)

    def __repr__(self):
        return f"<{self.kind} {self.name} {self.file.path}:{self.line()}>"


class Use:
    __slots__ = ("path", "alias", "vis", "cfg", "start", "end", "file", "module")

    def __init__(self, path, alias, vis, cfg, start, end, file, module):
        self.path, self.alias, self.vis, self.cfg = path, alias, vis, cfg
        self.start, self.end, self.file, self.module = start, end, file, module

    def line(self):
        return self.file.line(self.start)


class Impl:
    """An impl block or a trait's body and its functions."""

    __slots__ = ("type", "args", "generics", "trait", "start", "body", "file", "module", "cfg", "members", "item", "macro")

    def __init__(self, type_, args, generics, trait, start, body, file, module, cfg, item=None, macro=False):
        self.type, self.args, self.generics, self.trait, self.start = type_, args, generics, trait, start
        self.body, self.file, self.module, self.cfg, self.item = body, file, module, cfg, item
        self.members, self.macro = [], macro


class Part:
    """What one file gives to one module."""

    def __init__(self):
        self.items, self.uses, self.opaque, self.includes = [], [], set(), []
        self.unknown = False


class File:
    """A Rust file's items. The functions' bodies are not read here."""

    def __init__(self, path, raw):
        self.path, self.raw = path, raw
        self.text = blank(raw)
        self.pair = brackets(self.text)
        self.parts = {(): Part()}       # an inline module's path -> its part
        self.inline = []                # (start, end, module) of the inline modules
        self.impls = []
        self.generics = set()
        self.macros = []                # the spans of macro_rules! definitions
        self._locals = None
        self._variants = None
        self._names = None
        self._nested = False
        self._starts = None
        self.calls = None               # rust-slips.py's spans of macro calls
        self.scan(0, len(self.text), (), False, None)

    def modules_named(self, name):
        """How many inline modules of a name the file has."""
        return len(re.findall(r"mod\s+%s\s*\{" % re.escape(name), self.text))

    def attributes(self, i, end):
        """The index after the attributes at i, and their text."""
        text, start = self.text, i
        while i < end:
            match = re.compile(r"\s*#\s*!?\s*\[").match(text, i, end)
            if not match:
                break
            i = self.pair.get(match.end() - 1, end) + 1
        return i, self.raw[start:i]

    def scan(self, i, end, module, macro, owner):
        text, pair = self.text, self.pair
        part = self.parts.setdefault(module, Part())
        space = re.compile(r"[\s;,]*")
        while True:
            i = space.match(text, i, end).end()
            if i >= end:
                return
            i, attrs = self.attributes(i, end)
            i = space.match(text, i, end).end()
            if i >= end:
                return
            cfg = bool(attrs) and bool(CFG.search(attrs))
            match = ITEM.match(text, i, end)
            if not match:
                block = EXTERN_BLOCK.match(text, i, end)
                if block:
                    close = pair.get(block.end() - 1, end)
                    self.scan(block.end(), close, module, macro, owner)
                    i = close + 1
                    continue
                call = MACRO_CALL.match(text, i, end)
                if call:
                    close = pair.get(call.end() - 1, end)
                    self.macro_call(part, call.group(1), call.end(), close, module)
                    i = close + 1
                    continue
                stop = re.compile(r"[;{(\[]").search(text, i, end)
                if not stop:
                    return
                i = pair.get(stop.start(), stop.start()) + 1
                continue
            kind, name = match.group("kind"), match.group("name")
            vis = re.sub(r"\s+", " ", (match.group("vis") or "").strip())
            if name and name.startswith("r#"):
                name = name[2:]
            if kind == "use":
                stop = text.find(";", i)
                stop = end if stop < 0 else stop
                first = match.end("kind")
                for path, alias in use_tree(text[first:stop]):
                    part.uses.append(Use(path, alias, vis, cfg, i, stop, self, module))
                i = stop + 1
                continue
            if kind == "macro_rules!":
                open_ = re.compile(r"[({\[]").search(text, match.end(), end)
                close = pair.get(open_.start(), end) if open_ else end
                part.items.append(Item("macro", name, "pub" if "macro_export" in attrs else vis, cfg, i, match.end(),
                                       (open_.start(), close) if open_ else None, self, module, attrs, macro))
                self.macros.append((i, close))
                i = close + 1
                continue
            if kind == "impl":
                i = self.impl(match.end("kind"), i, end, module, cfg, macro)
                continue
            # The item's head, to its body or its `;`.
            k = match.end()
            while k < end and text[k] not in ";{":
                if kind in ("const", "static") and text[k] == "=":
                    break
                k = pair.get(k, k) + 1 if text[k] in "([" else k + 1
            if kind in ("const", "static", "type"):
                head = k
                while k < end and text[k] != ";":
                    k = pair.get(k, k) + 1 if text[k] in OPENING else k + 1
                item = Item(kind, name, vis, cfg, i, head, None, self, module, attrs, macro)
                if name != "_":
                    part.items.append(item)
                self.generic_names(match.end(), head)
                i = k + 1
                continue
            body = (k, pair.get(k, end)) if k < end and text[k] == "{" else None
            if not name:
                i = (body[1] if body else k) + 1
                continue
            item = Item(kind, name, vis, cfg, i, k, body, self, module, attrs, macro)
            part.items.append(item)
            if kind != "mod":
                self.generic_names(match.end(), k)
            if kind == "mod" and body:
                # One of several of its name, each under a cfg of its own, is a module of its own: `system#2`.
                inner = module + (name if not cfg or self.modules_named(name) < 2 else f"{name}#{len(self.inline)}",)
                self.inline.append((body[0], body[1], inner))
                self.scan(body[0] + 1, body[1], inner, macro, None)
            elif kind == "trait" and body:
                made = Impl((name,), "", set(), (name,), i, body, self, module, cfg, item, macro)
                self.impls.append(made)
                self.members(made, body)
            i = (body[1] if body else k) + 1

    def generic_names(self, start, end):
        """The names of the <...> after an item's name."""
        text = self.text
        match = re.compile(r"\s*<").match(text, start, end)
        if not match:
            return ""
        depth, k = 1, match.end()
        while k < end and depth:
            depth += {"<": 1, ">": 0 if text[k - 1] == "-" else -1}.get(text[k], 0)
            k += 1
        names = set()
        for a, b in split(text, match.end(), k - 1, self.pair):
            named = re.match(r"\s*(?:const\s+)?(\w+)", text[a:b])
            if named and not text[a:b].strip().startswith("'"):
                names.add(named.group(1))
        self.generics |= names
        self._last = (names, k)
        return names

    def macro_call(self, part, name, start, end, module):
        """An item written by a macro: the names in its call are known to
        be there, but not what they are."""
        last = name.split("::")[-1].strip()
        if last in ("include", "include_str"):
            literal = re.match(r'\s*"([^"]*)"\s*,?\s*$', self.raw[start:end])
            if literal and last == "include":
                part.includes.append(literal.group(1))
            else:
                part.unknown = True
            return
        part.opaque.update(WORD.findall(self.text, start, end))
        if last not in ("thread_local",):
            part.opaque.add("!" + last)
        self.scan(start, end, module, True, None) if last in ("named_enum", "record", "map_params", "string_serde") else None

    def impl(self, after, start, end, module, cfg, macro):
        text, pair = self.text, self.pair
        k = after
        while k < end and text[k] != "{":
            k = pair.get(k, k) + 1 if text[k] in "([" else k + 1
        if k >= end:
            return end
        generics, head = set(), after
        if re.compile(r"\s*<").match(text, after, k):
            self.generic_names(after, k)
            generics, head = self._last
        whole = re.sub(r"\bwhere\b.*", "", text[head:k], flags=re.S).strip()
        trait = None
        parts = re.match(r"(.*?)\bfor\s+(?!<)(.*)$", whole, re.S)
        if parts:
            trait = tuple(re.findall(r"(\w+)\s*(?:::|<|$)", re.sub(r"<.*", "", parts.group(1), flags=re.S).strip() + " ")) \
                or tuple(WORD.findall(re.sub(r"<.*", "", parts.group(1), flags=re.S)))
            trait = tuple(WORD.findall(re.sub(r"<.*", "", parts.group(1), flags=re.S)))
            whole = parts.group(2).strip()
        typed = re.match(r"(?:::\s*)?((?:\w+\s*::\s*)*\w+)\s*(<.*)?$", whole, re.S)
        type_ = tuple(WORD.findall(typed.group(1))) if typed else None
        args = re.sub(r"\s+", "", typed.group(2) or "") if typed else ""
        body = (k, pair.get(k, end))
        made = Impl(type_, args, generics, trait, start, body, self, module, cfg, None, macro)
        self.impls.append(made)
        self.members(made, body)
        return body[1] + 1

    def members(self, impl, body):
        text, pair = self.text, self.pair
        i, end = body[0] + 1, body[1]
        space = re.compile(r"[\s;,]*")
        while True:
            i = space.match(text, i, end).end()
            if i >= end:
                return
            i, attrs = self.attributes(i, end)
            i = space.match(text, i, end).end()
            match = ITEM.match(text, i, end)
            if not match or match.group("kind") not in ("fn", "const", "type"):
                call = MACRO_CALL.match(text, i, end)
                if call:
                    impl.macro = True
                    i = pair.get(call.end() - 1, end) + 1
                    continue
                stop = re.compile(r"[;{(\[]").search(text, i, end)
                if not stop:
                    return
                i = pair.get(stop.start(), stop.start()) + 1
                continue
            kind, name = match.group("kind"), match.group("name")
            k = match.end()
            while k < end and text[k] not in (";{" if kind == "fn" else ";"):
                k = pair.get(k, k) + 1 if text[k] in OPENING else k + 1
            inner = (k, pair.get(k, end)) if k < end and text[k] == "{" else None
            impl.members.append(Item(kind, name, re.sub(r"\s+", " ", (match.group("vis") or "").strip()),
                                     bool(CFG.search(attrs)), i, k, inner, self, impl.module, attrs, impl.macro, impl))
            if kind == "fn":
                self.generic_names(match.end(), k)
            i = (inner[1] if inner else k) + 1

    # -- inside the functions ---------------------------------------------

    def line(self, at):
        """The line number of an index."""
        if self._starts is None:
            self._starts = [match.start() for match in re.finditer("\n", self.raw)]
        return bisect.bisect_left(self._starts, at) + 1

    def module_at(self, at):
        best = ()
        for start, end, module in self.inline:
            if start < at < end and len(module) > len(best):
                best = module
        return best

    def locals(self):
        """[(scope's start, end, name or "*", Use or None)] of the imports
        and items inside functions."""
        if self._locals is not None:
            return self._locals
        self._locals = []
        known = {use.start for part in self.parts.values() for use in part.uses}
        known |= {item.start for part in self.parts.values() for item in part.items}
        known |= {item.start for impl in self.impls for item in impl.members}
        found = []
        for start in re.finditer(r"[\n{;][ \t]*(?=(?:pub|use|const|unsafe|struct|enum|fn|trait|static|type|mod|union|macro_rules!)\b)",
                                 self.text):
            match = NESTED_ITEM.match(self.text, start.end())
            if not match or match.start() in known:
                continue
            if match.group(1):
                found += [(match.start(), alias, Use(path, alias, "", False, match.start(), match.end(), self, ()))
                          for path, alias in use_tree(match.group(2))]
            else:
                found.append((match.start(), match.group(4) or match.group(6), None))
        opens = sorted(at for at in self.pair if self.text[at] == "{") if found else []
        for at, name, use in found:
            k = bisect.bisect_left(opens, at) - 1
            while k >= 0 and self.pair[opens[k]] < at:
                k -= 1
            if k >= 0:
                self._locals.append((opens[k], self.pair[opens[k]], name, use))
        return self._locals

    def nested_generics(self):
        """The type parameters of every item, also of those in functions."""
        if not self._nested:
            self._nested = True
            for match in re.finditer(r"\b(?:(?:fn|struct|enum|trait|type|union)\s+\w+|impl)\s*(?=<)", self.text):
                self.generic_names(match.end(), len(self.text))
        return self.generics

    def local_names(self):
        if self._names is None:
            self._names = {name for _, _, name, _ in self.locals()}
        return self._names

    def variant_spots(self):
        """Where the variants of the file's enums start, also of those in
        a function."""
        if self._variants is None:
            self._variants = set()
            for match in re.finditer(r"\benum\s+(\w+)[^;{(]*\{", self.text):
                body = (match.end() - 1, self.pair.get(match.end() - 1, match.end()))
                made = Item("enum", match.group(1), "", False, match.start(), body[0], body, self, (), "", False)
                self._variants.update(variant.at for variant in variants(made))
        return self._variants

    def functions(self):
        """Every function item of the file that the scan saw."""
        for part in self.parts.values():
            yield from (item for item in part.items if item.kind == "fn")
        for impl in self.impls:
            yield from (item for item in impl.members if item.kind == "fn")


def parameters(item):
    """(has self, how many others) of a function; None when unreadable."""
    file = item.file
    open_ = item.start
    text = file.text
    named = re.compile(r"\bfn\s+(?:r#)?\w+\s*").search(text, item.start)
    if not named:
        return None
    k = named.end()
    if text[k:k + 1] == "<":
        depth, k = 1, k + 1
        while k < len(text) and depth:
            depth += {"<": 1, ">": 0 if text[k - 1] == "-" else -1}.get(text[k], 0)
            k += 1
    open_ = text.find("(", k)
    if open_ < 0 or text[k:open_].strip():
        return None
    parts = [text[a:b].strip() for a, b in split(text, open_ + 1, file.pair.get(open_, open_), file.pair)]
    if any(CFG.search(part) for part in parts) or "$" in text[open_:file.pair.get(open_, open_)]:
        return None
    parts = [re.sub(r"^(?:#\s*\[[^\]]*\]\s*)+", "", part) for part in parts]
    own = bool(parts) and bool(re.match(r"(?:&\s*(?:'\w+\s+)?)?(?:mut\s+)?self\b", parts[0]))
    return own, len(parts) - own


class Fields:
    __slots__ = ("names", "optional", "types")

    def __init__(self):
        self.names, self.optional, self.types = [], set(), []


FIELD = re.compile(r"\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:r#)?(\w+)\s*:(?!:)")


def named_fields(file, start, end):
    """The fields between a struct's braces."""
    out = Fields()
    for a, b in split(file.text, start, end, file.pair):
        i, attrs = file.attributes(a, b)
        match = FIELD.match(file.text, i, b)
        if match:
            out.names.append(match.group(1))
            out.types.append(file.text[match.end():b].strip())
            if CFG.search(attrs):
                out.optional.add(match.group(1))
    return out


def struct_fields(item):
    """Fields of a struct with named ones; None for another."""
    if item.kind not in ("struct", "union") or not item.body:
        return None
    return named_fields(item.file, item.body[0] + 1, item.body[1])


class Variant:
    __slots__ = ("name", "cfg", "fields", "types", "at")

    def __init__(self, name, cfg, fields, types, at):
        self.name, self.cfg, self.fields, self.types, self.at = name, cfg, fields, types, at


def variants(item):
    """[Variant] of an enum."""
    if item.kind != "enum" or not item.body:
        return []

    def make():
        file, out = item.file, []
        for a, b in split(file.text, item.body[0] + 1, item.body[1], file.pair):
            i, attrs = file.attributes(a, b)
            match = re.compile(r"\s*(?:\"[^\"]*\"\s*=>\s*)?(?:r#)?(\w+)\s*([({]?)").match(file.text, i, b)
            if not match:
                continue
            fields, types = None, []
            if match.group(2):
                open_ = match.end() - 1
                close = file.pair.get(open_, b)
                if match.group(2) == "{":
                    fields = named_fields(file, open_ + 1, close)
                    types = fields.types
                else:
                    types = [file.text[x:y].strip() for x, y in split(file.text, open_ + 1, close, file.pair)]
            out.append(Variant(match.group(1), bool(CFG.search(attrs)), fields, types, match.start(1)))
        return out
    return treelib.keep("variants", (id(item.file), item.start), make)


# ------------------------------------------------------------------ crates

EXTERNAL = "external"
STANDARD = {"std", "core", "alloc", "proc_macro", "test"}
PRELUDE = set("""Option Some None Result Ok Err Vec String Box ToString ToOwned Clone Copy Send Sync Sized Drop Fn
FnMut FnOnce AsyncFn AsyncFnMut AsyncFnOnce AsRef AsMut From Into TryFrom TryInto FromIterator Iterator IntoIterator
Extend DoubleEndedIterator ExactSizeIterator Default PartialEq Eq PartialOrd Ord Debug Hash Unpin UnwindSafe drop
size_of size_of_val align_of align_of_val derive test cfg Future IntoFuture u8 u16 u32 u64 u128 usize i8 i16 i32 i64
i128 isize f32 f64 f16 f128 bool char str Self self super crate""".split())


class Module:
    """A module of a crate: its names, imports and file parts."""

    def __init__(self, crate, path):
        self.crate, self.path = crate, path
        self.names, self.globs, self.opaque = {}, [], set()
        self.unknown = False
        self.children = {}
        self.items = []
        self.uses = []


class Crate:
    def __init__(self, world, name, folder, root, deps, kind):
        self.world, self.name, self.folder, self.root = world, name, folder, root
        self.deps, self.kind = deps, kind
        self.modules = {}

    def module(self, path):
        """The module of a path of names, or None."""
        path = tuple(path)
        if path in self.modules:
            return self.modules[path]
        if not path:
            made = Module(self, ())
            self.modules[()] = made
            self.fill(made, self.root, (), 0)
            return made
        parent = self.module(path[:-1])
        if parent is None or path[-1] not in parent.children:
            return None
        made = Module(self, path)
        self.modules[path] = made
        for source, inner in parent.children[path[-1]]:
            self.fill(made, source, inner, 0)
        return made

    def fill(self, module, source, inner, depth):
        """Adds what the inline module `inner` of a file gives."""
        file = self.world.file(source)
        if file is None:
            module.unknown = True
            return
        part = file.parts.get(inner)
        if part is None:
            return
        module.opaque |= part.opaque
        module.unknown |= part.unknown
        for item in part.items:
            module.items.append(item)
            module.names.setdefault(item.name, []).append(item)
            if item.kind != "mod":
                continue
            if item.body:
                own = next(name for start, _, name in file.inline if start == item.body[0])
                module.children.setdefault(item.name, []).append((source, own))
                if own[-1] != item.name:
                    module.children[own[-1]] = [(source, own)]
            else:
                target = self.world.child_file(source, inner, item)
                module.children.setdefault(item.name, []).append((target, ()))
        for use in part.uses:
            module.uses.append(use)
            if use.alias == "*":
                module.globs.append(use)
            elif use.alias != "_":
                module.names.setdefault(use.alias, []).append(use)
        for name in part.includes:
            target = posixpath.normpath(posixpath.join(posixpath.dirname(source), name))
            if depth > 4 or not target.endswith(".rs") or self.world.tree.key(target) is None:
                module.unknown = True
            else:
                self.fill(module, target, (), depth + 1)


class Found:
    """Where a path leads: `items` (with `rest`, the names after a type),
    or `modules`. A path into another crate has `external`; one that leads
    nowhere has nothing, and `at`, the index of its first unknown name.
    `hidden`: the name is there, but not visible."""

    __slots__ = ("items", "modules", "external", "rest", "at", "hidden", "owner")

    def __init__(self, items=(), modules=(), external=False, rest=(), at=0, hidden=None, owner=None):
        self.items, self.modules, self.external = list(items), list(modules), external
        self.rest, self.at, self.hidden, self.owner = tuple(rest), at, hidden, owner

    def __bool__(self):
        return bool(self.items or self.modules or self.external)


OUT = Found(external=True)
# What a name in the middle of a path is not: `rubber::law` is of a module,
# also beside a function rubber().
VALUES = ("fn", "const", "static", "macro")


class World:
    """The workspace's crates in one tree."""

    def __init__(self, tree):
        self.tree = tree
        self.crates = {}        # a root file -> Crate
        self.libraries = {}     # a crate's name in paths -> its library's Crate
        self.memo = {}
        self._placed = {}
        self._named = {}
        self._elsewhere = None
        self._macro_items = None
        self._exported = None
        self._impls = {}
        self.read_crates()
        self._roots = {}        # a folder -> the crates' root files in it
        for root in self.crates:
            self._roots.setdefault(posixpath.dirname(root), []).append(root)

    def file(self, path):
        key = self.tree.key(path) if path else None
        if key is None:
            return None
        return treelib.keep("rust", (path, key), lambda: File(path, self.tree.read(path)))

    # -- the workspace ----------------------------------------------------

    def read_crates(self):
        tree = self.tree
        manifests = {}
        for name in tree.files:
            if posixpath.basename(name) == "Cargo.toml" and "/vendor/" not in name:
                try:
                    manifests[posixpath.dirname(name)] = tomllib.loads(tree.read(name))
                except tomllib.TOMLDecodeError:
                    pass
        shared = {}
        for data in manifests.values():
            shared.update(data.get("workspace", {}).get("dependencies", {}))
        libraries = {}
        for folder, data in manifests.items():
            if "package" in data:
                name = data.get("lib", {}).get("name") or data["package"]["name"].replace("-", "_")
                libraries[data["package"]["name"]] = (name, folder)
        by_folder = {folder: name for name, folder in libraries.values()}
        roots = {}
        for path in tree.files:
            if path.endswith(".rs"):
                folder = posixpath.dirname(path)
                roots.setdefault(folder, []).append(path)
        for folder, data in manifests.items():
            if "package" not in data:
                continue
            deps = {}
            tables = [data] + list(data.get("target", {}).values())
            for table in tables:
                for key in ("dependencies", "dev-dependencies", "build-dependencies"):
                    for name, spec in table.get(key, {}).items():
                        spec = spec if isinstance(spec, dict) else {}
                        full = dict(shared.get(name, {})) if spec.get("workspace") and isinstance(shared.get(name), dict) \
                            else spec
                        package = spec.get("package") or full.get("package") or name
                        used = name.replace("-", "_")
                        if package in libraries and name == package:
                            used = libraries[package][0]
                        deps[used] = libraries.get(package, (None, None))[1]
            own = by_folder[folder]

            def add(root, kind):
                if tree.key(root) and root not in self.crates:
                    known = dict(deps)
                    if kind != "lib":
                        known[own] = folder
                    self.crates[root] = Crate(self, own, folder, root, known, kind)
            library = posixpath.normpath(posixpath.join(folder, data.get("lib", {}).get("path", "src/lib.rs")))
            add(library, "lib")
            if library in self.crates:
                self.libraries[folder] = self.crates[library]
            for key in ("bin", "test", "example", "bench"):
                for target in data.get(key, []):
                    if "path" in target:
                        add(posixpath.normpath(posixpath.join(folder, target["path"])), key)
            add(posixpath.join(folder, "src/main.rs"), "bin")
            add(posixpath.join(folder, "build.rs"), "build")
            for place in ("src/bin", "tests", "examples", "benches"):
                where = posixpath.join(folder, place)
                for root in roots.get(where, []):
                    add(root, "test")
                for other in roots:
                    if posixpath.dirname(other) == where:
                        add(other + "/main.rs", "test")

    def child_file(self, source, inner, item):
        """The file of `mod name;` in a source."""
        folder = posixpath.dirname(source)
        given = re.search(r'\bpath\s*=\s*"([^"]+)"', item.attrs)
        stem = posixpath.basename(source)[:-3]
        root = stem in ("mod", "lib", "main") or source in self.crates
        below = folder if root else posixpath.join(folder, stem)
        if given:
            start = posixpath.join(below, *inner) if inner else folder
            return posixpath.normpath(posixpath.join(start, given.group(1)))
        below = posixpath.join(below, *inner) if inner else below
        for name in (item.name + ".rs", item.name + "/mod.rs"):
            path = posixpath.normpath(posixpath.join(below, name))
            if self.tree.key(path):
                return path
        return None

    def elsewhere(self):
        """{a file: the files that name it in #[path] or include!}."""
        if self._elsewhere is None:
            self._elsewhere = {}
            look = re.compile(r'^.*(?:#\[(?:cfg_attr\(.*)?path *= *"|include!\( *"[^"\n]*\.rs").*$', re.M)
            for name, line in ((name, line) for name in sorted(self.tree.files_with(("@path",), (".rs",)))
                               for line in look.findall(self.tree.read(name))):
                for given in re.findall(r'"([^"]+\.rs)"', line):
                    folder = posixpath.dirname(name)
                    for start in (folder, posixpath.join(folder, posixpath.basename(name)[:-3])):
                        target = posixpath.normpath(posixpath.join(start, given))
                        if self.tree.key(target):
                            self._elsewhere.setdefault(target, []).append(name)
        return self._elsewhere

    def named_by(self, parent):
        """{a file: (the inline module of the line, the module's name or
        nothing for an include!)} of the files that a file's `mod name;` and
        include! lines name, the first line of each: a folder's root is
        asked once for every file beside it."""
        if parent not in self._named:
            named = self._named[parent] = {}
            file = self.file(parent)
            for inner, part in file.parts.items() if file else ():
                for item in part.items:
                    if item.kind == "mod" and not item.body:
                        named.setdefault(self.child_file(parent, inner, item), (inner, (item.name,)))
                for given in part.includes:
                    named.setdefault(posixpath.normpath(posixpath.join(posixpath.dirname(parent), given)), (inner, ()))
        return self._named[parent]

    def place(self, path):
        """(crate, module path) of a file; None when no module line leads to it."""
        if path in self._placed:
            return self._placed[path]
        self._placed[path] = None
        if path in self.crates:
            self._placed[path] = (self.crates[path], ())
            return self._placed[path]
        folder, base = posixpath.split(path)
        name = base[:-3]
        above = folder if name != "mod" else posixpath.dirname(folder)
        parents = list(self.elsewhere().get(path, ()))
        parents += [posixpath.join(above, root) for root in ("mod.rs", "lib.rs", "main.rs")] + [above + ".rs"]
        parents += self._roots.get(above, ())
        for parent in parents:
            named = self.named_by(parent).get(path) if parent != path else None
            placed = self.place(parent) if named else None
            if placed:
                self._placed[path] = (placed[0], placed[1] + named[0] + named[1])
                return self._placed[path]
        return None

    def exported(self, crate):
        """The macros a crate exports: they stand at its root, wherever
        they are written."""
        if self._exported is None:
            self._exported = {}
            for path in self.tree.files_with(("macro_export",), (".rs",)):
                placed = self.place(path)
                if placed:
                    self._exported.setdefault(id(placed[0]), set()).update(
                        re.findall(r"\bmacro_export\b[^;{}]*?\bmacro_rules!\s*(\w+)", self.file(path).text))
        return self._exported.get(id(crate), ())

    def macro_items(self):
        """The names that the bodies of the tree's macros define."""
        if self._macro_items is None:
            self._macro_items = set()
            for path in self.tree.files_with(("macro_rules",), (".rs",)):
                file = self.file(path)
                for start, end in file.macros:
                    self._macro_items.update(re.findall(
                        r"\b(?:struct|enum|fn|trait|type|const|static|mod|union)\s+(\w+)", file.text[start:end]))
        return self._macro_items

    # -- names ------------------------------------------------------------

    def scope(self, vis, crate, module):
        """Where a visibility reaches: None (everywhere) or (crate, module)."""
        if vis == "pub" or (not vis and self.is_bridge(crate, module)):
            return None
        inside = re.match(r"pub ?\( ?(?:in )?(.*?) ?\)$", vis)
        if not inside:
            return crate, module
        words = [w for w in inside.group(1).split("::") if w]
        at = module
        for word in (w.strip() for w in words):
            if word == "crate":
                at = ()
            elif word == "super":
                at = at[:-1]
            elif word != "self":
                at = at + (word,)
        return crate, at

    def is_bridge(self, crate, module):
        """Whether a module is a cxx bridge, whose types are public."""
        above = crate.module(module[:-1]) if module else None
        return above is not None and any(isinstance(item, Item) and item.kind == "mod" and "cxx::bridge" in item.attrs
                                         for item in above.names.get(module[-1], ()))

    @staticmethod
    def sees(scope, crate, module):
        return scope is None or (scope[0] is crate and module[:len(scope[1])] == scope[1])

    def lookup(self, crate, path, name, viewer, first=False, seen=(), middle=False):
        """[(scope, what)] of a name in a module: `what` an Item, a
        ("module", crate, path) or EXTERNAL; the second value whether a
        name that is there was left out as not visible. In the `middle` of
        a path only modules and types count."""
        key = (id(crate), path, name)
        if key in seen:
            return [], None
        memo = (key, id(viewer[0]), viewer[1], first, middle)
        if not seen and memo in self.memo:
            return self.memo[memo]
        module = crate.module(path)
        out, hidden = [], None
        if module is None:
            return [(None, EXTERNAL)], None
        below = seen + (key,)
        for made in module.names.get(name, ()):
            if middle and isinstance(made, Item) and made.kind in VALUES:
                continue
            scope = self.scope(made.vis, crate, path)
            if made.vis == "" and isinstance(made, Item) and made.file.path.endswith(".rs") and made.owner is None \
                    and self.in_extern(made):
                scope = None
            if not self.sees(scope, *viewer):
                hidden = hidden or (made, scope)
                continue
            if isinstance(made, Item):
                out.append((scope, ("module", crate, path + (name,)) if made.kind == "mod" else made))
                continue
            found = self.follow(made.path, crate, path, below)
            for item in found.items if not found.rest else ():
                if not middle or item.kind not in VALUES:
                    out.append((scope, item))
            for item in found.items if found.rest else ():
                out.append((scope, (item, found.rest)))
            out += [(scope, ("module", *where)) for where in found.modules]
            if not found:
                out.append((scope, EXTERNAL))       # reported at its own line
            if found.external:
                out.append((scope, EXTERNAL))
        if not out:
            for use in module.globs:
                scope = self.scope(use.vis, crate, path)
                if not self.sees(scope, *viewer):
                    continue
                found = self.follow(use.path, crate, path, below)
                if found.external:
                    out.append((scope, EXTERNAL))
                for where in found.modules:
                    got, _ = self.lookup(where[0], where[1], name, (crate, path), False, below, middle)
                    out += [(scope if scope is not None else inner, what) for inner, what in got]
                for item in found.items:
                    if item.kind == "enum":
                        if item.macro or any(v.name == name for v in variants(item)):
                            out.append((scope, (item, (name,))))
                    elif not found.rest:
                        out.append((scope, EXTERNAL))
            known = [pair for pair in out if pair[1] != EXTERNAL]
            out = known or out
        if not out and (module.unknown or name in module.opaque or
                        (any(word.startswith("!") for word in module.opaque) and name in self.macro_items())):
            out.append((None, EXTERNAL))
        if not out and not path and name in self.exported(crate):
            out.append((None, EXTERNAL))
        if not out and first:
            if name in crate.deps:
                folder = crate.deps[name]
                library = self.libraries.get(folder)
                out.append((None, ("module", library, ()) if library else EXTERNAL))
            elif name in STANDARD or name in PRELUDE:
                out.append((None, EXTERNAL))
        if not seen:
            self.memo[memo] = (out, hidden)
        return out, hidden

    def in_extern(self, item):
        """Whether an item stands in an `extern "C++" { }` block."""
        text = item.file.text
        before = text.rfind("extern", 0, item.start)
        if before < 0:
            return False
        block = EXTERN_BLOCK.match(text, before)
        return bool(block) and item.file.pair.get(block.end() - 1, 0) > item.start

    def follow(self, path, crate, module, seen=(), viewer=None):
        """Where a path written in a module leads."""
        path = list(path)
        viewer = viewer or (crate, module)
        cur, i, first = [(crate, module)], 0, True
        if path and path[0] == "":
            path = path[1:]
            if path and path[0] not in crate.deps:
                return OUT
            i = 0
        while i < len(path):
            name = path[i]
            if first and name == "crate":
                cur = [(crate, ())]
            elif name == "self" and i == 0:
                pass
            elif name == "super":
                if not cur[0][1]:
                    return Found(at=i)
                cur = [(c, m[:-1]) for c, m in cur]
            elif name.startswith("$"):
                return OUT
            else:
                got, hidden = [], None
                for c, m in cur:
                    more, kept = self.lookup(c, m, name, viewer, first and i == 0, seen, i < len(path) - 1)
                    got += more
                    hidden = hidden or kept
                last = i == len(path) - 1
                modules = [what[1:] for _, what in got if isinstance(what, tuple) and what[0] == "module"]
                items = [what for _, what in got if isinstance(what, Item)]
                inner = [what for _, what in got if isinstance(what, tuple) and what[0] != "module"]
                external = any(what == EXTERNAL for _, what in got)
                if not got:
                    return Found(at=i, hidden=hidden)
                if last:
                    if inner and not items and not modules:
                        return Found(items=[item for item, _ in inner], rest=inner[0][1], external=external)
                    return Found(items=items, modules=modules, external=external)
                types = [item for item in items if item.kind in ("struct", "enum", "trait", "type", "union")]
                if modules:
                    cur, first = modules, False
                    i += 1
                    continue
                if types:
                    return Found(items=types, rest=path[i + 1:], external=external)
                if inner:
                    return Found(items=[item for item, _ in inner], rest=inner[0][1] + tuple(path[i + 1:]),
                                 external=external)
                if external:
                    return OUT
                return Found(at=i + 1)
            first = False
            i += 1
        return Found(modules=cur)

    def resolve(self, file, at, path, seen=()):
        """Where a path written at an index of a file leads: the imports
        and items of the functions around it come first."""
        placed = self.place(file.path)
        if placed is None:
            return OUT
        crate, module = placed
        module = module + file.module_at(at)
        if path[0] not in file.local_names() and "*" not in file.local_names():
            key = ("resolve", id(crate), module, path)
            if key not in self.memo:
                self.memo[key] = self.follow(path, crate, module)
            return self.memo[key]
        if path[0] not in ("crate", "self", "super", ""):
            around = sorted((x for x in file.locals() if x[0] < at < x[1]), key=lambda x: -x[0])
            for start, _, name, use in around:
                if name == path[0]:
                    if use is None:
                        return OUT
                    if tuple(use.path) == tuple(path[:1]) and len(use.path) == 1:
                        break
                    if (start, name) in seen:
                        return OUT
                    return self.resolve(file, at, tuple(use.path) + tuple(path[1:]), seen + ((start, name),))
            globs = [use for _, _, name, use in around if name == "*"]
            for use in globs:
                if (use.start, "*") in seen:
                    continue
                found = self.resolve(file, at, use.path, seen + ((use.start, "*"),))
                if found.external:
                    return OUT
                for item in found.items:
                    if item.kind == "enum" and any(v.name == path[0] for v in variants(item)):
                        return Found(items=[item], rest=path)
                    if item.kind != "enum" or item.macro:
                        return OUT
                for where in found.modules:
                    got = self.follow(path, *where, viewer=(crate, module))
                    if got and path[0] not in PRELUDE:
                        return got
        return self.follow(path, crate, module)
