#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""No query of the model API runs a command (mitcad#6633).

A query that hands a command to the document (`fork.command(...)`) makes
the compiler reach every command from every query, so that the crate that
compiles the queries for a kernel (core/ffi-queries for the application,
core/model-tests/support-queries for the tests) compiles the commands too,
at twice its memory. A query calls the function that does the work
instead (`export_drawing_command`, `try_parameter_value`).

The check follows the calls from the queries' entry points (`query` of
`DocumentApi`, the methods of `AnalysisApi` and `ReportApi`) through the
functions of core/model-api/src by their names, and names each function
reached that calls the command dispatch, with the way to it. It reads the
text, without types: a method's name stands for the methods of that name of
`Document` and of every type that a function reached so far names (itself,
or as a field of a type it names), so it may follow a call that is another
type's. A function given on as a value is followed within its file.

  query-commands.py [ROOT] [--base REF] [--files F...] [--all]

The branch's check runs when it changed a source of core/model-api/src.
Run with `python3 -I`.
"""

import collections
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import rustscan  # noqa: E402

CHECK = "query-commands"
FOLDER = "core/model-api/src"
# The traits whose methods answer without changing the document.
QUERY_TRAITS = {"DocumentApi": {"query"}, "AnalysisApi": None, "ReportApi": None}
# What runs commands: the dispatch and what calls it for a caller.
COMMANDS = {"command", "run_command", "run_checked_command", "run_document_command", "command_families",
            "run_script", "run_script_timed", "run_script_steps", "command_with_print_reader"}


class Function:
    __slots__ = ("name", "file", "line", "owner", "trait", "method", "body", "types")

    def __init__(self, name, file, line, owner, trait, method, body, types):
        self.name = name
        self.file = file
        self.line = line
        self.owner = owner
        self.trait = trait
        self.method = method
        self.body = body
        self.types = types


def lined_tokens(text):
    """rustscan's tokens with the line each starts on: [(kind, value, line)]."""
    out = []
    for number, (kind, value) in _positions(text):
        out.append((kind, value, number))
    return out


def _positions(text):
    # rustscan.tokens drops the places; its regular expression run again
    # here gives them, a block comment and a raw string skipped as there.
    at = 0
    line = 1
    size = len(text)
    while at < size:
        match = rustscan.TOKEN.match(text, at)
        start_line = line
        end = match.end()
        token = None
        if match.group("block") is not None:
            depth = 1
            while end < size and depth:
                if text.startswith("/*", end):
                    depth, end = depth + 1, end + 2
                elif text.startswith("*/", end):
                    depth, end = depth - 1, end + 2
                else:
                    end += 1
        elif match.group("raw") is not None:
            close = '"' + match.group("hashes")
            stop = text.find(close, end)
            stop = size if stop < 0 else stop
            token = ("str", "")
            end = min(size, stop + len(close))
        elif match.group("str") is not None:
            token = ("str", "")
        elif match.group("char") is not None:
            token = ("char", "")
        elif match.group("id") is not None:
            token = ("id", match.group("id"))
        elif match.group("two") is not None:
            token = ("p", match.group("two"))
        elif match.group("one") is not None:
            token = ("p", match.group("one"))
        line += text.count("\n", at, end)
        at = end
        if token:
            yield start_line, token


def is_test(attributes):
    return any(text.replace(" ", "") in ("cfg(test)", "test") for text in attributes)


def skip_generics(toks, i):
    """The index after a `<...>` at i (`->` is one token, so no `>` of it)."""
    if i < len(toks) and toks[i] == ("p", "<"):
        depth = 0
        while i < len(toks):
            if toks[i] == ("p", "<"):
                depth += 1
            elif toks[i] == ("p", ">"):
                depth -= 1
                if depth == 0:
                    return i + 1
            i += 1
    return i


def last_name(toks, start, end):
    """The type a path names: its last identifier outside `<...>`."""
    name = None
    i = start
    while i < end:
        if toks[i] == ("p", "<"):
            i = skip_generics(toks, i)
            continue
        if toks[i] == ("id", "where"):
            break
        if toks[i][0] == "id" and toks[i][1] not in ("dyn", "mut", "crate", "super", "self"):
            name = toks[i][1]
        i += 1
    return name


def type_names(toks):
    """The names of types (and variants) among tokens."""
    return {token[1] for token in toks if token[0] == "id" and token[1][:1].isupper()}


def functions(file, text, fields):
    """The functions of a source outside its tests; into `fields` the types
    that each struct and enum of it names."""
    lined = lined_tokens(text)
    toks = [(kind, value) for kind, value, _ in lined]
    found = []

    def read(i, end, owner, trait):
        while i < end:
            if toks[i] == ("p", "#") and i + 1 < end and toks[i + 1] == ("p", "["):
                attributes, i = rustscan.read_attributes(toks, i)
                if is_test(attributes):
                    # The item it stands on, to its `;` or its body's end.
                    while i < end and toks[i] not in (("p", ";"), ("p", "{")):
                        i = rustscan.matching(toks, i) + 1 if toks[i][1] in ("(", "[") and toks[i][0] == "p" else i + 1
                    i = rustscan.matching(toks, i) + 1 if i < end and toks[i] == ("p", "{") else i + 1
                continue
            if toks[i] in (("id", "impl"), ("id", "trait")):
                word = toks[i][1]
                start = skip_generics(toks, i + 1)
                k = start
                split = None
                while k < end and toks[k] not in (("p", "{"), ("p", ";")):
                    if toks[k] == ("id", "for") and split is None and toks[k + 1] != ("p", "<"):
                        split = k
                    k = skip_generics(toks, k) if toks[k] == ("p", "<") else k + 1
                if k >= end or toks[k] == ("p", ";"):
                    i = k + 1
                    continue
                close = rustscan.matching(toks, k)
                if word == "trait":
                    name = toks[i + 1][1]
                    read(k + 1, close, name, name)
                elif split is None:
                    read(k + 1, close, last_name(toks, start, k), None)
                else:
                    read(k + 1, close, last_name(toks, split + 1, k), last_name(toks, start, split))
                i = close + 1
                continue
            if toks[i] in (("id", "struct"), ("id", "enum")) and i + 1 < end and toks[i + 1][0] == "id":
                name = toks[i + 1][1]
                k = skip_generics(toks, i + 2)
                while k < end and toks[k] not in (("p", "{"), ("p", ";"), ("p", "(")):
                    k += 1
                close = rustscan.matching(toks, k) if k < end and toks[k] != ("p", ";") else k
                fields[name] |= type_names(toks[k:close])
                i = close + 1
                continue
            if toks[i] == ("id", "fn") and i + 1 < end and toks[i + 1][0] == "id":
                start = i
                name, line = toks[i + 1][1], lined[i + 1][2]
                k = skip_generics(toks, i + 2)
                if k >= end or toks[k] != ("p", "("):
                    i += 1
                    continue
                parameters = rustscan.matching(toks, k)
                method = ("id", "self") in toks[k + 1:min(parameters, k + 6)]
                k = parameters + 1
                while k < end and toks[k] not in (("p", "{"), ("p", ";")):
                    k = rustscan.matching(toks, k) + 1 if toks[k] in (("p", "("), ("p", "[")) else k + 1
                if k < end and toks[k] == ("p", "{"):
                    close = rustscan.matching(toks, k)
                    found.append(Function(name, file, line, owner, trait, method, lined[k + 1:close],
                                          type_names(toks[start:close]) | ({owner} if owner else set())))
                    k = close
                i = k + 1
                continue
            i += 1

    read(0, len(toks), None, None)
    return found


def module_of(file):
    """The module a source is: `drawing` for drawing.rs, `parts` for
    sheet_parts/parts.rs, `drawing` for drawing/mod.rs."""
    stem = os.path.splitext(os.path.basename(file))[0]
    return os.path.basename(os.path.dirname(file)) if stem == "mod" else stem


def imports(text):
    """What a source's `use` lines bring in from the api's own modules:
    {name here: (name there, the path's modules)}; a glob under "*"."""
    toks = rustscan.tokens(text)
    brought = {}
    globs = []

    def read(i, end, path):
        """One `a::b::{c, d as e}` tree; the index after it."""
        path = list(path)
        while i < end:
            if toks[i] == ("p", "{"):
                close = rustscan.matching(toks, i)
                k = i + 1
                while k < close:
                    k = read(k, close, path)
                    k += k < close and toks[k] == ("p", ",")
                return close + 1
            if toks[i] == ("p", "*"):
                globs.append(path)
                return i + 1
            if toks[i][0] != "id":
                return i + 1
            name = toks[i][1]
            if i + 1 < end and toks[i + 1] == ("p", "::"):
                path.append(name)
                i += 2
                continue
            here, after = name, i + 1
            if after + 1 < end and toks[after] == ("id", "as"):
                here, after = toks[after + 1][1], after + 2
            brought[here] = (name, path)
            return after
        return i

    for i, token in enumerate(toks):
        if token == ("id", "use") and i + 1 < len(toks) and toks[i + 1][1] in ("super", "crate", "self"):
            end = i + 1
            while end < len(toks) and toks[end] != ("p", ";"):
                end += 1
            read(i + 1, end, [])
    return brought, globs


class Calls:
    def __init__(self, every, used):
        self.used = used
        self.methods = collections.defaultdict(list)
        self.free = collections.defaultdict(list)
        self.by_owner = collections.defaultdict(list)
        for function in every:
            if function.owner is None:
                self.free[function.name].append(function)
            else:
                self.by_owner[(function.owner, function.name)].append(function)
                if function.method:
                    self.methods[function.name].append(function)

    def of(self, function):
        """The functions of the api a function calls, and the command calls
        in it: ([Function], [(name, line)])."""
        body = function.body
        called = []
        commands = []
        # A closure or a value of a function's own hides a function's name.
        local = set()
        for i, token in enumerate(body):
            if token[:2] == ("id", "let"):
                k = i + 1 + (i + 1 < len(body) and body[i + 1][1] == "mut")
                if k < len(body) and body[k][0] == "id":
                    local.add(body[k][1])
        for i, (kind, name, line) in enumerate(body):
            if kind != "id":
                continue
            before = body[i - 1][1] if i and body[i - 1][0] == "p" else ""
            k = i + 1
            if k + 1 < len(body) and body[k][:2] == ("p", "::") and body[k + 1][:2] == ("p", "<"):
                k = skip_generics([token[:2] for token in body[k + 1:k + 200]], 0) + k + 1
            call = k < len(body) and body[k][:2] == ("p", "(")
            if before == "." or before == "::":
                if name in COMMANDS and call and (before == "." or body[i - 2][1] in ("Self", "Document", "DocumentApi")):
                    commands.append((name, line))
                    continue
            if before == ".":
                if call:
                    called += self.methods.get(name, [])
            elif before == "::":
                space = body[i - 2][1] if i >= 2 else ""
                if space == "Self":
                    space = function.owner
                owned = self.by_owner.get((space, name))
                if owned:
                    called += owned
                else:
                    if space in ("self", "super", "crate"):
                        called += self.named(name, self.beside(function.file, space))
                    else:
                        called += [f for f in self.free.get(name, []) if module_of(f.file) == space]
            elif name not in local and (name in self.free or name in self.used[function.file][0]):
                called += self.named(name, function.file)
        return called, commands

    def beside(self, file, word):
        """The source that `crate`, `super` or `self` is in a source."""
        if word == "self":
            return file
        folder = os.path.dirname(file)
        if word == "crate" or folder == FOLDER:
            return FOLDER + "/lib.rs"
        if os.path.basename(file) == "mod.rs":
            folder = os.path.dirname(folder)
            return FOLDER + "/lib.rs" if folder == FOLDER else folder + "/mod.rs"
        inside = folder + "/mod.rs"
        return inside if inside in self.used else folder + ".rs"

    def named(self, name, file, seen=()):
        """The free functions a bare name means in a source: its own, or
        what its `use` lines bring in from the api."""
        if file in seen or file not in self.used:
            return []
        own = [f for f in self.free.get(name, []) if f.file == file]
        if own:
            return own
        brought, globs = self.used[file]
        if name in brought:
            there, path = brought[name]
            paths = [path]
        else:
            there, paths = name, globs
        found = []
        for path in paths:
            modules = [part for part in path if part not in ("super", "crate", "self")]
            if modules:
                found += [f for f in self.free.get(there, []) if module_of(f.file) == modules[-1]]
            else:
                parent = file
                for word in path:
                    parent = self.beside(parent, word)
                found += self.named(there, parent, (*seen, file))
        return found


def findings(every, fields, used):
    calls = Calls(every, used)
    roots = [f for f in every if f.owner == "Document" and f.trait in QUERY_TRAITS
             and (QUERY_TRAITS[f.trait] is None or f.name in QUERY_TRAITS[f.trait])]
    if not any(f.trait == "DocumentApi" for f in roots):
        raise lclib.SetupError(f"no `query` of `impl DocumentApi for Document` in {FOLDER}")
    traits = {f.trait for f in every if f.trait}
    way = {}
    queue = collections.deque()
    named = {"Document"} | traits
    # Methods called whose type no function reached names yet: by the type.
    waiting = collections.defaultdict(list)

    def reach(target, caller):
        if id(target) not in way:
            way[id(target)] = (target, caller)
            queue.append(target)

    def name_types(names):
        fresh = [name for name in names if name not in named]
        while fresh:
            name = fresh.pop()
            if name in named:
                continue
            named.add(name)
            for target, caller in waiting.pop(name, []):
                reach(target, caller)
            fresh += fields.get(name, ())

    for root in roots:
        reach(root, None)
    out = []
    while queue:
        function = queue.popleft()
        name_types(function.types)
        called, commands = calls.of(function)
        for name, line in commands:
            path = []
            step = function
            while step is not None:
                path.append(step.name)
                step = way[id(step)][1]
            out.append(f"{function.file}:{line}: `{name}` runs a command in a query ("
                       + " → ".join(reversed(path)) + "): call the function that does the command's work")
        for target in called:
            if target.owner is None or target.owner in named:
                reach(target, function)
            else:
                waiting[target.owner].append((target, function))
    return sorted(out), len(way)


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    sources = [name for name in lclib.walk(root, FOLDER, (".rs",)) if not name.endswith("tests.rs")]
    wanted = set(sources)
    if not selection.files(lambda name: name in wanted, lambda: sources):
        print(f"{CHECK}: no source of {FOLDER} changed")
        return 0
    every = []
    fields = collections.defaultdict(set)
    used = {}
    for name in sources:
        text = lclib.read_text(root, name)
        every += functions(name, text, fields)
        used[name] = imports(text)
    found, reached = findings(every, fields, used)
    print(f"{CHECK}: {reached} of the api's {len(every)} functions followed from its queries")
    return lclib.report(CHECK, found, "commands run by queries")


if __name__ == "__main__":
    lclib.run(CHECK, main)
