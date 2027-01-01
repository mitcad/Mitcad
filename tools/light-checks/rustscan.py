# SPDX-License-Identifier: MIT
"""The JSON commands of the model API as the Rust sources declare them
(mitcad#5410): each `cmd` name with the fields its serde variant reads, read
from the text of `core/` without a build.

A command enum is an internally tagged enum (`#[serde(tag = "cmd")]`),
written plain or through `named_enum!` (`"name" => Variant { ... }`). A
variant's wire name is its `named_enum!` literal, its own
`#[serde(rename = "...")]`, or its identifier under the enum's `rename_all`.
Its fields are a struct variant's fields (their `rename` and `alias` names,
`r#type` as `type`; `skip` ones left out), or, for a newtype variant
(`Variant(Box<Struct>)`), the fields of that struct. A variant takes any
key (it is "open") when the enum or the struct has no `deny_unknown_fields`
(serde ignores unknown keys then), when a field is `flatten`ed, or when its
struct is not found.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import kept  # noqa: E402


TOKEN = re.compile(r"""
    (?P<space>\s+)
  | (?P<line>//[^\n]*)
  | (?P<block>/\*)
  | (?P<raw>b?r(?P<hashes>\#*)")
  | (?P<str>b?"(?P<body>(?:[^"\\]|\\.)*)")
  | (?P<char>'(?P<value>\\u\{[0-9a-fA-F]+\}|\\.|[^\\'])')
  | (?P<life>'\w+)
  | (?P<id>(?:r\#)?\w+)
  | (?P<two>=>|->|::)
  | (?P<one>.)
""", re.S | re.X)


def tokens(text):
    """Rust source as tokens: identifiers, numbers, string literals (their
    contents, as ("str", text)), char literals, punctuation; comments and
    lifetimes dropped."""
    out = []
    i = 0
    n = len(text)
    while i < n:
        match = TOKEN.match(text, i)
        kind = match.lastgroup
        if kind in ("hashes", "body", "value"):
            kind = next(name for name in ("raw", "str", "char") if match.group(name) is not None)
        i = match.end()
        if kind in ("space", "line", "life"):
            continue
        if kind == "block":
            depth = 1
            while i < n and depth:
                if text.startswith("/*", i):
                    depth += 1
                    i += 2
                elif text.startswith("*/", i):
                    depth -= 1
                    i += 2
                else:
                    i += 1
        elif kind == "raw":
            close = '"' + match.group("hashes")
            end = text.find(close, i)
            end = n if end < 0 else end
            out.append(("str", text[i:end]))
            i = end + len(close)
        elif kind == "str":
            out.append(("str", match.group("body")))
        elif kind == "char":
            out.append(("char", match.group("value")))
        elif kind == "id":
            out.append(("id", match.group(0)))
        else:
            out.append(("p", match.group(0)))
    return out


OPEN = {"(": ")", "[": "]", "{": "}"}


def matching(toks, at):
    """The index of the bracket closing the one at `at`."""
    stack = []
    for k in range(at, len(toks)):
        kind, value = toks[k]
        if kind != "p":
            continue
        if value in OPEN:
            stack.append(OPEN[value])
        elif value in (")", "]", "}"):
            if not stack or stack[-1] != value:
                return k
            stack.pop()
            if not stack:
                return k
    return len(toks) - 1


def attribute_text(toks, start, end):
    """An attribute's tokens as text: `serde(tag = "cmd", deny_unknown_fields)`."""
    parts = []
    for kind, value in toks[start:end]:
        parts.append(f'"{value}"' if kind == "str" else value)
    return " ".join(parts)


def serde_options(attributes):
    """The `serde(...)` options of attribute texts: a dict of name -> list
    of values (True for a bare word)."""
    out = {}
    for text in attributes:
        match = re.match(r"serde \( (.*) \)$", text)
        if not match:
            continue
        for part in re.split(r" , ", match.group(1)):
            pair = re.match(r'(\w+) = "(.*)"$', part.strip())
            if pair:
                out.setdefault(pair.group(1), []).append(pair.group(2))
            elif re.match(r"\w+$", part.strip()):
                out.setdefault(part.strip(), []).append(True)
    return out


def read_attributes(toks, i):
    """The attributes (`#[...]`) from token i: their texts and the index
    after them."""
    attributes = []
    while i + 1 < len(toks) and toks[i] == ("p", "#") and toks[i + 1] == ("p", "["):
        end = matching(toks, i + 1)
        attributes.append(attribute_text(toks, i + 2, end))
        i = end + 1
    return attributes, i


def snake(name):
    return re.sub(r"(?<=[a-z0-9])([A-Z])", r"_\1", name).lower()


def renamed(name, rule):
    if rule == "snake_case":
        return snake(name)
    if rule == "lowercase":
        return name.lower()
    if rule == "kebab-case":
        return snake(name).replace("_", "-")
    if rule == "SCREAMING_SNAKE_CASE":
        return snake(name).upper()
    return name


def struct_fields(toks, start, end, rule=None):
    """The keys of a struct body's fields (tokens start..end, inside its
    braces) and whether a field is flattened."""
    keys = set()
    flattened = False
    i = start
    while i < end:
        attributes, i = read_attributes(toks, i)
        if i >= end:
            break
        while i < end and toks[i] == ("id", "pub"):
            i += 1
            if i < end and toks[i] == ("p", "("):
                i = matching(toks, i) + 1
        if i + 1 < end and toks[i][0] == "id" and toks[i + 1] == ("p", ":"):
            name = toks[i][1]
            if name.startswith("r#"):
                name = name[2:]
            options = serde_options(attributes)
            if "flatten" in options:
                flattened = True
            elif not ({"skip", "skip_deserializing"} & set(options)):
                own = [value for value in options.get("rename", []) if value is not True]
                keys.add(own[0] if own else renamed(name, rule) if rule else name)
                keys.update(value for value in options.get("alias", []) if value is not True)
            # The type, to the comma at this depth.
            i += 2
            depth = 0
            while i < end:
                kind, value = toks[i]
                if kind == "p" and value in OPEN:
                    i = matching(toks, i) + 1
                    continue
                if kind == "p" and value == "<":
                    depth += 1
                elif kind == "p" and value == ">":
                    depth -= 1
                elif kind == "p" and value == "," and depth <= 0:
                    i += 1
                    break
                i += 1
        else:
            i += 1
    return keys, flattened


class Variant:
    __slots__ = ("enum", "name", "keys", "open", "struct", "path", "line")

    def __init__(self, enum, name, keys, open_, struct, path, line):
        self.enum = enum
        self.name = name
        self.keys = keys
        self.open = open_
        self.struct = struct
        self.path = path
        self.line = line


class Source:
    """The `.rs` files of some folders, tokenized once each."""

    def __init__(self, root, folders):
        self.root = root
        self.files = {}
        for folder in folders:
            for current, dirs, names in os.walk(os.path.join(root, folder)):
                dirs[:] = sorted(d for d in dirs if d not in ("target", ".git"))
                for name in sorted(names):
                    if name.endswith(".rs"):
                        path = os.path.join(current, name)
                        rel = os.path.relpath(path, root).replace(os.sep, "/")
                        with open(path, encoding="utf-8", errors="replace") as handle:
                            self.files[rel] = handle.read()
        self._tokens = {}
        self._structs = None

    @classmethod
    def of(cls, files, share=None):
        """The sources as given ({relative path: text}), e.g. another
        revision's, read from git; a file whose text is the same as in
        `share` (another Source) takes its tokens from there."""
        made = cls(None, ())
        made.files = dict(files)
        made._share = share
        return made

    _share = None

    def tokens(self, rel):
        if rel not in self._tokens:
            share = self._share
            if share is not None and share.files.get(rel) == self.files[rel]:
                self._tokens[rel] = share.tokens(rel)
            else:
                self._tokens[rel] = tokens(self.files[rel])
        return self._tokens[rel]

    def structs(self):
        """name -> [(file, keys, open)] of every struct with named fields."""
        if self._structs is not None:
            return self._structs
        self._structs = {}
        texts = kept.Kept("rust-structs", [os.path.abspath(__file__)])
        for rel, text in self.files.items():
            if "struct" not in text:
                continue
            for name, keys, open_ in texts.of(kept.key(text), lambda: file_structs(self.tokens(rel))):
                self._structs.setdefault(name, []).append((rel, set(keys), open_))
        texts.save()
        return self._structs

    def enums(self, tag="cmd"):
        """Every variant of every enum tagged with `tag`."""
        variants = []
        marker = f'tag = "{tag}"'
        texts = kept.Kept("rust-enums", [os.path.abspath(__file__)])
        for rel, text in self.files.items():
            if marker.replace(" ", "") not in text.replace(" ", ""):
                continue
            for enum, names, keys, open_, struct, held, line in texts.of(
                    kept.key(tag + "\0" + text), lambda: file_variants(text, self.tokens(rel), tag)):
                keys = set(keys)
                if held:                # a newtype variant: its struct's fields
                    found = self.structs().get(struct, []) if struct else []
                    if len(found) == 1:
                        _, keys, open_ = found[0]
                        keys = set(keys)
                    else:
                        open_ = True
                variants += [Variant(enum, name, keys, open_, struct, rel, line) for name in names]
        texts.save()
        return variants


def file_structs(toks):
    """[(name, keys, open)] of a file's structs with named fields."""
    out = []
    for i, token in enumerate(toks):
        if token != ("id", "struct") or i + 2 >= len(toks) or toks[i + 1][0] != "id":
            continue
        name = toks[i + 1][1]
        k = i + 2
        if toks[k] == ("p", "<"):
            depth = 0
            while k < len(toks):
                if toks[k] == ("p", "<"):
                    depth += 1
                elif toks[k] == ("p", ">"):
                    depth -= 1
                    if depth == 0:
                        k += 1
                        break
                k += 1
        while k < len(toks) and toks[k] not in (("p", "{"), ("p", ";"), ("p", "(")):
            k += 1
        if k >= len(toks) or toks[k] != ("p", "{"):
            continue
        attributes = attributes_before(toks, i)
        options = serde_options(attributes)
        rule = (options.get("rename_all") or [None])[0]
        keys, flattened = struct_fields(toks, k + 1, matching(toks, k), rule)
        out.append((name, sorted(keys), flattened or "deny_unknown_fields" not in options))
    return out


def file_variants(text, toks, tag):
    """[(enum, names, keys, open, struct, whether its fields are the
    struct's, line)] of a file's enums tagged with `tag`."""
    out = []
    for i, token in enumerate(toks):
        if token != ("id", "enum") or i + 1 >= len(toks) or toks[i + 1][0] != "id":
            continue
        options = serde_options(attributes_before(toks, i))
        if options.get("tag") != [tag]:
            continue
        k = i + 2
        while k < len(toks) and toks[k] != ("p", "{"):
            k += 1
        out += enum_variants(text, toks, toks[i + 1][1], k, options)
    return out


def enum_variants(text, toks, enum, start, options):
    rule = (options.get("rename_all") or [None])[0]
    strict = "deny_unknown_fields" in options
    end = matching(toks, start)
    out = []
    i = start + 1
    while i < end:
        attributes, i = read_attributes(toks, i)
        if i >= end:
            break
        wire = None
        if toks[i][0] == "str" and i + 1 < end and toks[i + 1] == ("p", "=>"):
            wire = toks[i][1]
            i += 2
        if toks[i][0] != "id":
            i += 1
            continue
        ident = toks[i][1]
        i += 1
        own = serde_options(attributes)
        if wire is None:
            wire = (own.get("rename") or [None])[0] or renamed(ident, rule)
        names = [wire] + [a for a in own.get("alias", []) if a is not True]
        keys, open_, struct, held = set(), not strict, None, False
        if i < end and toks[i] == ("p", "{"):
            close = matching(toks, i)
            field_rule = (own.get("rename_all") or [None])[0]
            keys, flattened = struct_fields(toks, i + 1, close, field_rule)
            open_ = open_ or flattened
            i = close + 1
        elif i < end and toks[i] == ("p", "("):
            close = matching(toks, i)
            inner = [value for kind, value in toks[i + 1:close] if kind == "id"]
            inner = [name for name in inner if name not in ("Box", "Option")]
            struct, held = inner[-1] if inner else None, True
            i = close + 1
        out.append((enum, names, sorted(keys), open_, struct, held, line_of(text, ident)))
        while i < end and toks[i] != ("p", ","):
            i += 1
        i += 1
    return out


def attributes_before(toks, i):
    """The attributes before an item at token i (`pub`, `pub(crate)` and the
    item's keyword between them and it), innermost last."""
    k = i - 1
    while k >= 0 and (toks[k][0] == "id" and toks[k][1] in ("pub", "crate", "super", "self")
                      or toks[k] in (("p", "("), ("p", ")"))):
        k -= 1
    attributes = []
    while k >= 0 and toks[k] == ("p", "]"):
        # Back to its `#[`.
        depth = 0
        j = k
        while j >= 0:
            if toks[j] == ("p", "]"):
                depth += 1
            elif toks[j] == ("p", "["):
                depth -= 1
                if depth == 0:
                    break
            j -= 1
        if j < 1 or toks[j - 1] != ("p", "#"):
            break
        attributes.insert(0, attribute_text(toks, j + 1, k))
        k = j - 2
    return attributes


def line_of(text, ident):
    match = re.search(r"\b%s\b" % re.escape(ident), text)
    return text.count("\n", 0, match.start()) + 1 if match else 1


# The folders the command enums and their structs are read from.
FOLDERS = ("core/model-api/src", "core/model/src", "core/model-commands/src", "core/model-base/src", "core/model-leaves/src", "core/model-cam/src", "core/model-build/src")


def commands(root):
    """name -> [Variant] of every command enum of the model API, and the
    variants of the preview's own enum (`PreviewCommand`)."""
    source = Source(root, FOLDERS)
    every = {}
    preview = {}
    for variant in source.enums("cmd"):
        target = preview if variant.enum == "PreviewCommand" else every
        target.setdefault(variant.name, []).append(variant)
    return every, preview
