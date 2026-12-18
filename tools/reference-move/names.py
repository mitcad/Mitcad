# SPDX-License-Identifier: MIT
"""The names of the model API (mitcad#5291): the commands and queries of
`core/model-api/src/classes.rs` (those an external client may run, as
`classes::external_commands` and `external_queries` give them) and the
feature types (`pub const TYPE` of `core/model/src/features`), and where
the old reference's sections name them, as `core/mcp/src/reference.rs`
finds them (table rows, headings that list them, examples)."""

import os
import re

import reflib

ROW = re.compile(r'^\s*\("([a-z0-9_.]+)",\s*([A-Za-z]+)\),')
TYPE = re.compile(r'pub const TYPE: &\'static str = "([a-z0-9_]+)";')


def _block(lines, start):
    """The `("name", Class),` rows of a `const X: &[...] = &[` block."""
    out = []
    for line in lines[start + 1:]:
        if line.startswith("];"):
            break
        match = ROW.match(line)
        if match:
            out.append((match.group(1), match.group(2)))
    return out


def permitted():
    """(commands, queries, features) an external client may use."""
    path = os.path.join(reflib.ROOT, "core/model-api/src/classes.rs")
    with open(path, encoding="utf-8") as handle:
        lines = handle.read().split("\n")
    commands, queries, forms, query_forms = [], [], [], []
    for i, line in enumerate(lines):
        if line.startswith("const COMMANDS: "):
            commands = _block(lines, i)
        elif line.startswith("const QUERIES: "):
            queries = _block(lines, i)
        elif line.startswith("const MODEL_FORMS: "):
            for item in lines[i + 1:]:
                if item.startswith("];"):
                    break
                forms += re.findall(r'"([a-z0-9_.]+)"', item.split("//")[0])
        elif line.startswith("const QUERY_MODEL_FORMS: "):
            query_forms = re.findall(r'"([a-z0-9_.]+)"', line)
    commands = [name for name, kind in commands if kind == "Model" or name in forms]
    queries = [name for name, kind in queries if kind == "Model" or name in query_forms]
    features = set()
    base = os.path.join(reflib.ROOT, "core/model/src/features")
    for folder, _, files in os.walk(base):
        for name in files:
            if name.endswith(".rs"):
                with open(os.path.join(folder, name), encoding="utf-8") as handle:
                    features.update(TYPE.findall(handle.read()))
    return commands, queries, sorted(features)


def all_names():
    """Every command and query of `classes.rs`, of any class."""
    path = os.path.join(reflib.ROOT, "core/model-api/src/classes.rs")
    with open(path, encoding="utf-8") as handle:
        lines = handle.read().split("\n")
    out = []
    for i, line in enumerate(lines):
        if line.startswith("const COMMANDS: ") or line.startswith("const QUERIES: "):
            out.extend(name for name, _ in _block(lines, i))
    return out


def normal(text):
    return " ".join(text.replace("`", "").split()).lower()


def listed(title):
    """The names a heading lists (`reference.rs` `listed`)."""
    names = title.rsplit(":", 1)[1] if ":" in title else title
    out = []
    for part in names.split(","):
        for name in part.split(" and "):
            name = normal(name)
            if name:
                out.append(name)
    return out


def first_cell(line):
    parts = line.split("|")
    return parts[1] if len(parts) > 1 else ""


def api_header(cell):
    words = [w for w in normal(cell).split(" ") if w not in ("/", "or", "and")]
    return bool(words) and all(w in ("command", "commands", "query", "queries") for w in words)


def own_names(doc, heading):
    """What a heading's own text says of names: a list of (kind, name, how)
    with kind `command`, `query`, `feature` or `any` and how `row`,
    `heading`, `example` or `prose`."""
    out = []
    start, end = heading.line + 1, doc.own_end(heading)
    header = None
    for i in range(start, end):
        line = doc.lines[i]
        if doc.code[i]:
            header = None
            for key, kind in (("cmd", "command"), ("query", "query"), ("type", "feature")):
                for name in re.findall(r'"%s":\s?"([a-z0-9_.]+)"' % key, line):
                    out.append((kind, name, "example"))
            continue
        if line.startswith("|"):
            if header is None:
                cell = normal(first_cell(line))
                kind = "query" if "quer" in cell else "command" if "command" in cell else None
                header = (i, kind, api_header(first_cell(line)))
            elif i >= header[0] + 2:
                cell = first_cell(line)
                labelled = re.match(r"^\s*(command|query) `([a-z0-9_.]+)`\s*$", cell)
                if labelled:
                    out.append((labelled.group(1), labelled.group(2), "row"))
                elif header[1]:
                    for token in cell.split("`")[1::2]:
                        token = token.strip()
                        if re.fullmatch(r"[a-z][a-z0-9_.]*", token):
                            out.append((header[1], token, "row"))
        else:
            header = None
            for token in re.findall(r"`([a-z][a-z0-9_.]*)`", line):
                out.append(("any", token, "prose"))
    for name in listed(heading.title):
        out.append(("any", name, "heading"))
    return out
