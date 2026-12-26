#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Names given twice in CMake's tests and in tables, found by reading (mitcad#6777).

  name-slips.py [ROOT] [--base REF] [--checks LETTERS]
  name-slips.py [ROOT] --merged [--head REV] [--base REF] [--checks LETTERS]

H  two tests of one CMake name: add_test() calls (also of a foreach over
   given items, and of a function called with given arguments), and two
   files of geometry/tests/port with one patch number
K  one key twice: a table or key of a .toml file, the key of a .tsv table
   (its first column, or that with the second or third, or the whole row:
   the first of these that no two rows shared before the change)

P  the properties of a test that no add_test() makes: the configure stops.
   A foreach over a file(GLOB), and what its string() and
   get_filename_component() make of each file, are worked out as CMake does

README.md, "The slip checks", has its numbers on the bundles. Run with
`python3 -I`.
"""

import fnmatch
import os
import posixpath
import re
import sys
import tomllib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import slipslib  # noqa: E402
import treelib  # noqa: E402
from slipslib import Finding  # noqa: E402

CHECK = "name-slips"
COMMAND = re.compile(r"(?<![\w$])([A-Za-z_]\w*)[ \t]*\(")
WORDS = re.compile(r'"((?:[^"\\]|\\.)*)"|([^\s"()]+)')
MARK = re.compile(r'"(?:[^"\\]|\\.)*"|[()]', re.S)
PLATFORM = re.compile(r"\b(WIN32|MSVC|APPLE|UNIX|LINUX|MINGW)\b")
PORT = re.compile(r"geometry/tests/port/p(\d{4})[^/]*\.cpp$")


# ------------------------------------------------------------- H: tests

def commands(text):
    """[(name, [arguments], index)] of a CMake file."""
    text = re.sub(r'"(?:[^"\\]|\\.)*"|#[^\n]*', lambda m: m.group(0) if m.group(0)[0] == '"' else " " * len(m.group(0)), text)
    out, at = [], 0
    while True:
        match = COMMAND.search(text, at)
        if not match:
            return out
        depth, k = 1, match.end()
        while depth:
            mark = MARK.search(text, k)
            if not mark:
                k = len(text)
                break
            depth += {"(": 1, ")": -1}.get(mark.group(0), 0)
            k = mark.end()
        out.append((match.group(1).lower(), [a or b for a, b in WORDS.findall(text[match.end():k - 1])], match.start()))
        at = k


def expand(word, values):
    return re.sub(r"\$\{(\w+)\}", lambda m: values.get(m.group(1), m.group(0)), word)


def named(arguments):
    """The name an add_test() gives."""
    return arguments[1] if len(arguments) > 1 and arguments[0] == "NAME" else arguments[0] if arguments else None


class Script:
    """A CMake file's tests: `tests`, [(name, index, the ifs around)], and
    `makers`, {a function: (its parameters, [the names it gives])}. With
    `worked`, a function(command, arguments, values) that gives {variable:
    value}, more commands than set() are worked out; `given`, [(name,
    index)], are the tests that set_tests_properties() names."""

    def __init__(self, text, worked=None):
        self.text, self.tests, self.makers, self.calls = text, [], {}, []
        self.worked, self.given = worked, []
        self.run(commands(text), {}, ())

    def run(self, listed, values, around):
        values, i, ifs, saved = dict(values), 0, list(around), []
        while i < len(listed):
            name, arguments, at = listed[i]
            if name in ("function", "macro", "foreach"):
                end = depth = 0
                for end in range(i, len(listed)):
                    depth += (listed[end][0] == name) - (listed[end][0] == "end" + name)
                    if not depth:
                        break
                body = listed[i + 1:end]
                if name != "foreach":
                    given = first_branches(body)
                    if arguments:
                        self.makers[arguments[0].lower()] = (arguments[1:], [word for word in given if word])
                else:
                    self.loop(arguments, body, values, tuple(ifs))
                i = end + 1
                continue
            if name == "if":
                ifs.append((at, 0, " ".join(arguments)))
                saved.append((dict(values), set()))
            elif name in ("elseif", "else") and ifs:
                ifs[-1] = (ifs[-1][0], ifs[-1][1] + 1, " ".join(arguments) or "NOT " + ifs[-1][2])
                if saved:
                    values = dict(saved[-1][0])
            elif name == "endif" and ifs:
                ifs.pop()
                if saved:       # what a branch set is not known after it
                    values, made = saved.pop()
                    values.update((name, "${%s}" % name) for name in made)
                    if saved:
                        saved[-1][1].update(made)
            elif name == "set" and arguments:
                items = [expand(word, values) for word in arguments[1:]]
                values[arguments[0]] = ";".join(items)
                if saved:
                    saved[-1][1].add(arguments[0])
            elif self.worked and (made := self.worked(name, [expand(word, values) for word in arguments], values)):
                values.update(made)
                if saved:
                    saved[-1][1].update(made)
            elif name == "set_tests_properties":
                named_ = arguments[:arguments.index("PROPERTIES")] if "PROPERTIES" in arguments else []
                self.given += [(part, at) for word in named_ for part in expand(word, values).split(";") if part]
            elif name in ("string", "list", "math", "get_filename_component"):
                for word in set(arguments) & set(values):   # what it writes is not worked out
                    values[word] = "${%s}" % word
                    if saved:
                        saved[-1][1].add(word)
            elif name == "add_test":
                word = named(arguments)
                if word:
                    self.tests.append((expand(word, values), at, tuple(ifs)))
            else:
                self.calls.append((name, [expand(word, values) for word in arguments], at, tuple(ifs)))
            i += 1

    def loop(self, arguments, body, values, around):
        if not arguments:
            return

        def unknown():
            """The names of a loop over what is not worked out."""
            if self.worked:
                self.run(body, dict(values, **{arguments[0]: "${%s}" % arguments[0]}), around)
        variable, items = arguments[0], arguments[1:]
        if items[:1] == ["IN"]:
            kind, items = items[1:2], items[2:]
            if kind == ["LISTS"]:
                items = [item for word in items for item in values.get(word, "${%s}" % word).split(";")]
            elif kind != ["ITEMS"]:
                return unknown()
        items = [item for word in items for item in expand(word, values).split(";") if item]
        if items[:1] == ["RANGE"] or any("$" in item for item in items) or len(items) * len(body) > 20000:
            return unknown()
        for item in items:
            self.run(body, dict(values, **{variable: item}), around)


def first_branches(body):
    """The names a function's add_test() calls give, those under an else
    or elseif left out: a call makes the tests of one branch."""
    given, other = [], []
    for name, arguments, _ in body:
        if name == "if":
            other.append(False)
        elif name in ("elseif", "else") and other:
            other[-1] = True
        elif name == "endif" and other:
            other.pop()
        elif name == "add_test" and not any(other):
            given.append(named(arguments))
    return given


def apart(one, two):
    """Whether two places of a build's scripts are never both read: two
    branches of one if, or two platforms."""
    for at, branch, _ in one:
        if any(at == other and branch != further for other, further, _ in two):
            return True
    first, second = (set(PLATFORM.findall(" ".join(condition for _, _, condition in place))) for place in (one, two))
    return bool(first or second) and first != second


def cmake(name):
    return (os.path.basename(name) == "CMakeLists.txt" or name.endswith(".cmake")) and "third_party/" not in name


def script(tree, path):
    return treelib.keep("cmake", (path, tree.key(path)), lambda: Script(tree.read(path)))


def same_tests(tree):
    out = []
    numbers = {}
    for path in tree.files:
        number = PORT.match(path)
        if number:
            numbers.setdefault(number.group(1), []).append(path)
    rule = tree.read("geometry/CMakeLists.txt") or ""
    # One test a file; not where the rule passes over a number it has.
    if re.search(r"SUBSTRING\s+\$\{test_stem\}\s+1\s+4", rule) and not re.search(r"\bTEST\s+geometry\.port\.", rule):
        for number, paths in numbers.items():
            if len(paths) > 1:
                out.append(Finding([(sorted(paths)[1], 1), (sorted(paths)[0], 1)],
                                   f"the test geometry.port.{number} is there twice: {sorted(paths)[0]} has patch {number} too",
                                   ("port", number, len(paths))))
    # The configured files: a script that ctest runs registers nothing.
    readable = [path for path in tree.scan(r"\badd_test\s*\(", ("CMakeLists.txt", ".cmake")) if cmake(path)]
    makers = {}
    for path in readable:
        for name, made in script(tree, path).makers.items():
            if made[1]:
                makers[name] = made
    callers = set(readable)
    if makers:
        callers |= {path for path in tree.scan(r"^[ \t]*(?:%s)[ \t]*\(" % "|".join(sorted(makers)), ("CMakeLists.txt", ".cmake")) if cmake(path)}
    places = {}
    for path in sorted(callers):
        made = script(tree, path)
        for name, at, around in made.tests:
            places.setdefault(name, []).append((path, at, around))
        for name, arguments, at, around in made.calls:
            if name in makers:
                parameters, given = makers[name]
                for word in given:
                    full = expand(word, dict(zip(parameters, arguments)))
                    places.setdefault(full, []).append((path, at, around))
    for name, found in places.items():
        if "$" in name or len(found) < 2:
            continue
        for k in range(1, len(found)):
            clash = next((other for other in found[:k] if not apart(other[2], found[k][2])), None)
            if clash:
                path, at, _ = found[k]
                line = treelib.line_at(script(tree, path).text, at)
                first = treelib.line_at(script(tree, clash[0]).text, clash[1])
                out.append(Finding([(path, line), (clash[0], first)],
                                   f"the test {name} is there twice (first in {clash[0]}:{first})", ("test", name)))
                break
    return out


def check_h(after, before, sides):
    if not any(cmake(name) or PORT.match(name) for name in sides.changed):
        return []
    found = same_tests(after)
    if not found:
        return []
    old = {finding.key for finding in same_tests(before)}
    return [finding for finding in found if finding.key not in old]


# ------------------------------------------- P: properties of no test

def replaced(pattern, by, text):
    """CMake's string(REGEX REPLACE): after each match the rest is read as a
    text of its own, so a `^` matches there again. None for a pattern of
    another kind than Python's."""
    if re.search(r"\\[A-Za-z]", pattern) or "${" in pattern + by + text:
        return None
    try:
        look = re.compile(pattern)
    except re.error:
        return None
    out = ""
    while text:
        match = look.search(text)
        if not match or not match.group(0):
            break
        out += text[:match.start()] + re.sub(r"\\+(\d)", lambda m: match.group(int(m.group(1))) or "", by)
        text = text[match.end():]
    return out + text


def worker(tree, path):
    """What Script's `worked` is for a CMake file of a tree."""
    folder = posixpath.dirname(path)
    places = {"CMAKE_CURRENT_SOURCE_DIR": folder, "CMAKE_CURRENT_LIST_DIR": folder, "PROJECT_SOURCE_DIR": "", "CMAKE_SOURCE_DIR": ""}

    def files(pattern):
        full = posixpath.normpath(re.sub(r"\$\{(\w+)\}", lambda m: places.get(m.group(1), m.group(0)) or ".", pattern))
        if "$" in full:
            return None
        look = re.compile(fnmatch.translate(full).replace(".*", "[^/]*"))
        return [name for name in tree.files if look.match(name)]

    def work(name, arguments, values):
        kind = arguments[0] if arguments else ""
        if name == "file" and kind == "GLOB" and len(arguments) > 2 and "RELATIVE" not in arguments:
            found = [files(word) for word in arguments[2:] if word not in ("CONFIGURE_DEPENDS",) and "LIST_DIRECTORIES" not in word]
            if None in found:
                return None
            return {arguments[1]: ";".join(sorted({one for some in found for one in some}))}
        if any("${" in word for word in arguments):
            return None
        if name == "get_filename_component" and len(arguments) == 3:
            base = posixpath.basename(arguments[1])
            made = {"NAME": base, "NAME_WE": base.split(".")[0], "NAME_WLE": posixpath.splitext(base)[0]}.get(arguments[2])
            return None if made is None else {kind: made}
        if name != "string":
            return None
        if arguments[:2] == ["REGEX", "REPLACE"] and len(arguments) == 6:
            made = replaced(arguments[2], arguments[3], arguments[5])
            return None if made is None else {arguments[4]: made}
        if kind == "REPLACE" and len(arguments) == 5:
            return {arguments[3]: arguments[4].replace(arguments[1], arguments[2])}
        if kind == "SUBSTRING" and len(arguments) == 5 and arguments[2].isdigit():
            start, length = int(arguments[2]), int(arguments[3])
            return {arguments[4]: arguments[1][start:] if length < 0 else arguments[1][start:start + length]}
        if kind in ("TOLOWER", "TOUPPER") and len(arguments) == 3:
            return {arguments[2]: arguments[1].lower() if kind == "TOLOWER" else arguments[1].upper()}
        return None
    return work


def named_elsewhere(tree, name):
    """Whether another command than one about a test's properties has the
    name, or what stands before one of its dots (`core.fea` of
    `core.fea.rest`: a call that makes a test in parts)."""
    held = {name} | {name[:match.start()] for match in re.finditer(r"\.", name)} - {name.split(".")[0]}
    for path in tree.files:
        if cmake(path) and any(word in tree.read(path) for word in held):
            for command, arguments, _ in commands(tree.read(path)):
                if command not in ("set_tests_properties", "set_property", "get_test_property", "message") and \
                        any(not held.isdisjoint(word.split(";")) for word in arguments):
                    return True
    return False


def without_test(tree):
    """[Finding] of the tests that set_tests_properties() names and nothing
    makes. A name that another command has too (a function's argument, a
    list) is not told, nor one that a name not worked out may be."""
    readable = [path for path in tree.scan(r"\b(?:add_test|set_tests_properties)\s*\(", ("CMakeLists.txt", ".cmake")) if cmake(path)]
    scripts = {path: Script(tree.read(path), worker(tree, path)) for path in readable}
    makers = {name: made for script_ in scripts.values() for name, made in script_.makers.items() if made[1]}
    tests, open_ = set(), set()
    for script_ in scripts.values():
        names = [name for name, _, _ in script_.tests]
        for name, arguments, _, _ in script_.calls:
            if name in makers:
                parameters, given = makers[name]
                names += [expand(word, dict(zip(parameters, arguments))) for word in given]
        for name in names:
            (open_ if "$" in name else tests).add(name)
    # A name that is all value says nothing: its call or list has the name.
    looks = [re.compile(".*".join(map(re.escape, re.split(r"\$(?:<[^>]*>|\{\w+\})", name)))) for name in open_
             if re.search(r"\w", re.sub(r"\$(?:<[^>]*>|\{\w+\})", "", name))]
    out = []
    for path, script_ in scripts.items():
        for name, at in script_.given:
            if "$" in name or name in tests or any(look.fullmatch(name) for look in looks):
                continue
            if named_elsewhere(tree, name):
                continue
            out.append(Finding([(path, treelib.line_at(script_.text, at))],
                               f"set_tests_properties names the test {name}, which nothing makes", ("properties", name)))
    return out


def check_p(after, before, sides):
    # A test of a globbed file goes with the file.
    if not any(cmake(name) for name in [*sides.changed, *sides.gone]) and \
            not any(posixpath.dirname(name) in folders(after) for name in {*sides.gone} | {*sides.changed} - set(before.files)):
        return []
    found = without_test(after)
    old = {finding.key for finding in without_test(before)} if found else ()
    return [finding for finding in found if finding.key not in old]


def folders(tree):
    """The folders whose CMake file gives a globbed file's test properties."""
    return {posixpath.dirname(name) for name in tree.files if cmake(name) and
            "set_tests_properties" in tree.read(name) and "GLOB" in tree.read(name)}


# -------------------------------------------------------------- K: keys

def rows(text):
    return [(number, line.split("\t")) for number, line in enumerate(text.split("\n"), 1)
            if line.strip() and not line.startswith("#")]


# What may be a table's key: its first column, the first with the second or
# the third (a value of one platform), the whole row.
KEYS = ((0,), (0, 1), (0, 2), None)


def twice(listed, columns):
    """[(line, first line, key)] of the rows whose key another has."""
    seen, out = {}, []
    for number, cells in listed:
        key = tuple(cells[k] if k < len(cells) else "" for k in columns) if columns else tuple(cells)
        if key in seen:
            out.append((number, seen[key], key))
        seen.setdefault(key, number)
    return out


# Tables whose reader takes a row twice as once.
REPEATED = {"tools/test-categories.tsv"}


def check_k(after, before, sides):
    out = []
    for path in sides.changed:
        if "third_party/" in path or path in REPEATED:
            continue
        text, old = after.read(path) if path.endswith((".toml", ".tsv")) else None, before.read(path)
        if text is None:
            continue
        if path.endswith(".toml"):
            try:
                tomllib.loads(text)
            except tomllib.TOMLDecodeError as error:
                try:
                    tomllib.loads(old or "")
                except tomllib.TOMLDecodeError:
                    continue                    # it was so before
                at = re.search(r"at line (\d+)", str(error))
                out.append(Finding([(path, int(at.group(1)) if at else 1)], f"no TOML reader takes it: {error}", (path, "toml")))
            continue
        was, now = rows(old or ""), rows(text)
        if len(was) < 5:
            continue
        columns = next((columns for columns in KEYS if not twice(was, columns)), ())
        for number, first, key in twice(now, columns) if columns != () else ():
            out.append(Finding([(path, number), (path, first)],
                               f"a second row for {' '.join(key)[:80]} (first at line {first})", (path, key)))
    return out


CHECKS = {
    "H": ("tests of one name", check_h),
    "K": ("keys twice in a table", check_k),
    "P": ("properties of no test", check_p),
}
# (on a branch, on a merged tree): README.md has the numbers.
ENABLED = {letter: (True, True) for letter in CHECKS}


if __name__ == "__main__":
    lclib.run(CHECK, lambda: slipslib.main(CHECK, CHECKS, ENABLED, __doc__.split("\n")[0],
                                           lambda sides: (sides.after, sides.before)))
