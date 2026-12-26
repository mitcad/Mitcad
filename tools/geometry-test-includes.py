#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Puts into every geometry test the includes it had only through check.hpp
(mitcad#6631).

check.hpp, and with it nearly every file of geometry/tests, included the
umbrella mitcad/geometry/geometry.hpp, so a change in any of its headers
compiled nearly every test again. Now check.hpp brings what its own helpers
use, and a test includes the headers it uses. This script reads the files as
text and adds what is missing:

- the header under the umbrella that declares a name the file uses, where no include of the file reaches it (a header a test already gets
  through another it names, as shape.hpp through dressup.hpp, is not added);
- the OCCT or standard header of a name the file uses, where the file had it
  only through the umbrella;
- in place of the umbrella itself, where a test includes it, the headers of
  the names it uses.

It is run again after a merge that brings tests written against the old
check.hpp, and changes nothing in a file that has what it uses:

  python3 -I tools/geometry-test-includes.py [ROOT] [--occt DIR] [--check]

--occt: OCCT's headers (…/vcpkg_installed/<triplet>/include/opencascade of a
configured build), found under ROOT/build when left out. --check writes
nothing, prints what is missing and exits 1 if anything is.

It compiles nothing: names are read as text, and what it does not see (an
overload of the test's own beside the API's function of the same name) is a
compile error, never a wrong result.
"""

import argparse
import glob
import os
import re
import sys

TESTS = "geometry/tests"
UMBRELLA = "mitcad/geometry/geometry.hpp"
SHARED = ("check.hpp", "check_core.hpp", "port_test.hpp")
# Where a quoted include is looked for, after the including file's folder.
FOLDERS = ("geometry/include", "geometry/analysis/include", "geometry/io/include", "geometry/tests",
           "geometry/tests/port", "tools/test-bundle", "geometry/src")
# The standard headers that the umbrella's headers include, and what each is
# included for (`std::` names, but for the fixed-width integers).
STANDARD = {
    "algorithm": "all_of any_of clamp count count_if equal fill find find_if find_if_not is_sorted "
                 "lower_bound max max_element min min_element minmax minmax_element none_of nth_element "
                 "remove remove_if replace reverse rotate sort stable_sort transform unique upper_bound copy "
                 "copy_if for_each includes set_difference set_intersection adjacent_find binary_search "
                 "is_permutation next_permutation partition lexicographical_compare",
    "array": "array to_array",
    "atomic": "atomic atomic_bool atomic_int atomic_flag memory_order_relaxed",
    "cstddef": "size_t ptrdiff_t byte nullptr_t max_align_t",
    "cstdint": "int8_t int16_t int32_t int64_t uint8_t uint16_t uint32_t uint64_t uintptr_t intptr_t",
    "functional": "function hash less greater ref cref reference_wrapper",
    "initializer_list": "initializer_list",
    "iterator": "back_inserter next prev distance advance inserter istreambuf_iterator",
    "limits": "numeric_limits",
    "map": "map multimap",
    "memory": "shared_ptr unique_ptr weak_ptr make_shared make_unique static_pointer_cast const_pointer_cast "
              "dynamic_pointer_cast",
    "mutex": "mutex lock_guard unique_lock scoped_lock once_flag call_once",
    "optional": "optional nullopt make_optional",
    "set": "set multiset",
    "stdexcept": "runtime_error logic_error invalid_argument out_of_range domain_error length_error",
    "string": "string to_string stoi stod getline",
    "string_view": "string_view",
    "tuple": "tuple make_tuple tie",
    "unordered_map": "unordered_map",
    "unordered_set": "unordered_set",
    "utility": "move forward pair make_pair swap exchange as_const declval",
    "variant": "variant visit get_if holds_alternative monostate",
    "vector": "vector",
}

BLANKED = re.compile(r'R"(?P<mark>[^\s()\\]{0,16})\(.*?\)(?P=mark)"|"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.)+\''
                     r"|/\*.*?\*/|//[^\n]*", re.DOTALL)
DIRECTIVE = re.compile(r"^[ \t]*#[ \t]*(\w+)[ \t]*(.*)$", re.MULTILINE)
TARGET = re.compile(r'(?:"([^"]+)"|<([^>]+)>)')
WORD = re.compile(r"[A-Za-z_]\w*")


def fail(message):
    sys.exit(f"geometry-test-includes: {message}")


def code_of(text):
    """The text with its comments, strings and directives as spaces, each
    place where it was."""
    def spaces(match):
        # A digit separator (40'000) opens no character literal.
        if match.group().startswith("'") and match.start() and text[match.start() - 1].isdigit():
            return match.group()
        blank = re.sub(r"[^\n]", " ", match.group())
        return '"' + blank[1:-1] + '"' if match.group()[0] in "\"R" and len(blank) > 1 else blank
    code = BLANKED.sub(spaces, text)
    return re.sub(r"^[ \t]*#[ \t]*include[^\n]*", lambda m: " " * len(m.group()), code, flags=re.MULTILINE)


class Header:
    """A file as text: what it includes and its code."""

    def __init__(self, path):
        self.path = path
        with open(path, encoding="utf-8", errors="replace") as handle:
            self.text = handle.read()
        # (quoted?, name, only under a condition)
        self.includes = []
        depth, guard = 0, False
        plain = re.sub(r"/\*.*?\*/", lambda m: re.sub(r"[^\n]", " ", m.group()), self.text, flags=re.DOTALL)
        for at, match in enumerate(DIRECTIVE.finditer(plain)):
            word, rest = match.groups()
            if word in ("if", "ifdef", "ifndef"):
                guard = guard or (at == 0 and word == "ifndef")
                depth += 1
            elif word == "endif":
                depth -= 1
            elif word == "include":
                target = TARGET.match(rest)
                if target:
                    self.includes.append((target.group(1) is not None, target.group(1) or target.group(2),
                                          depth > (1 if guard else 0)))
        self._code = None

    @property
    def code(self):
        if self._code is None:
            self._code = code_of(self.text)
        return self._code


class Tree:
    """The files of a checkout and OCCT's headers, each read once."""

    def __init__(self, root, occt):
        self.root = root
        self.occt = occt
        self.headers = {}
        self.reach = {}
        self.symbols = {}
        self.places = {}
        self.occt_files = frozenset(os.listdir(occt))

    def header(self, path):
        if path not in self.headers:
            self.headers[path] = Header(path)
        return self.headers[path]

    def find(self, folder, quoted, name):
        """An include's file, or <name> for one outside the tree and OCCT
        (a standard header)."""
        if quoted and folder != self.occt:
            key = (folder, name)
            if key not in self.places:
                paths = (os.path.normpath(os.path.join(base, name))
                         for base in (folder, *(os.path.join(self.root, each) for each in FOLDERS)))
                self.places[key] = next((path for path in paths if os.path.isfile(path)), None)
            if self.places[key]:
                return self.places[key]
        return os.path.join(self.occt, name) if name in self.occt_files else f"<{name}>"

    def reached(self, path, conditional=False, without=()):
        """Every file an include of `path` leads to, itself left out;
        with `conditional` also through includes under an #if."""
        key = (path, conditional, without)
        if key not in self.reach:
            seen, left = set(), [path]
            while left:
                current = left.pop()
                if current.startswith("<"):
                    continue
                known = self.reach.get((current, conditional, without))
                if known is not None:
                    seen |= known
                    continue
                for quoted, name, under in self.header(current).includes:
                    # A test's own includes under an #if serve its code there.
                    if under and not conditional and (current != path or path.startswith(self.occt)):
                        continue
                    found = self.find(os.path.dirname(current), quoted, name)
                    if found not in seen and found != path and found not in without:
                        seen.add(found)
                        left.append(found)
                        # OCCT's headers are shared by nearly every file: each
                        # one an own file names is worked out once.
                        if found.startswith(self.occt) and not current.startswith(self.occt):
                            self.reached(found, conditional, without)
            self.reach[key] = frozenset(seen - {path})
        return self.reach[key]

    def api(self, path):
        """The names a header of MitCad's API declares at namespace scope:
        (types and constants, functions)."""
        if path not in self.symbols:
            self.symbols[path] = declared(self.header(path).code)
        return self.symbols[path]

    def occt_names(self, path):
        """The names an OCCT header is included for: its own, and the types,
        enumerators and macros it defines."""
        if path not in self.symbols:
            text = self.header(path).code
            names = {os.path.basename(path).rsplit(".", 1)[0]}
            names.update(re.findall(r"\b(?:class|struct)\s+(?:Standard_EXPORT\s+)?(\w+)\s*(?:final\s*)?[:{]", text))
            names.update(re.findall(r"\busing\s+(\w+)\s*=", text))
            names.update(re.findall(r"\btypedef\b[^;{}]*?(\w+)\s*;", text))
            for match in re.finditer(r"\benum\s+(?:class\s+)?(\w*)[^{};]*\{([^}]*)\}", text):
                names.update(WORD.findall(re.sub(r"=[^,]*", "", match.group(2))))
                names.add(match.group(1))
            names.update(re.findall(r"^[ \t]*#[ \t]*define[ \t]+(\w+)", text, re.MULTILINE))
            self.symbols[path] = {name for name in names if name and not name.endswith("_HeaderFile")}
        return self.symbols[path]

    def given(self, path, name):
        """The functions an OCCT header declares that give a `name`."""
        key = (path, name)
        if key not in self.symbols:
            text = self.header(path).text
            self.symbols[key] = frozenset(re.findall(
                r"(?:\bhandle\s*<\s*" + name + r"\s*>|\b" + name + r")\s*&?\s+(\w+)\s*\(", text)
                if name in text else ())
        return self.symbols[key]


def declared(code):
    """The types (and constants) and the functions declared at namespace
    scope in a header's code; forward declarations left out."""
    types, functions = set(), set()
    code = re.sub(r"^[ \t]*#(?:[^\n]*\\\n)*[^\n]*", "", code, flags=re.MULTILINE)
    statement, depth, at = "", 0, 0
    while at < len(code):
        letter = code[at]
        at += 1
        if depth:
            depth += (letter == "{") - (letter == "}")
            continue
        if letter == "}":
            statement = ""  # a namespace's end
            continue
        if letter not in "{;":
            statement += letter
            continue
        said = " ".join(statement.split())
        if letter == "{" and re.match(r"(inline )?namespace\b", said):
            statement = ""
            continue
        # A default argument `= {}` within a declaration's parentheses.
        if letter == "{" and said.count("(") > said.count(")"):
            end = code.index("}", at)
            at = end + 1
            continue
        plain = re.sub(r"^template ?<.*?> (?=\w)", "", said)
        match = re.match(r"(?:struct|class|enum class|enum struct|enum) (\w+)", plain)
        if match:
            if letter == "{":
                types.add(match.group(1))
        elif plain.startswith("using "):
            match = re.match(r"using (\w+) =", plain)
            if match:
                types.add(match.group(1))
        elif "(" in plain:
            match = re.search(r"(\w+) ?\($", plain[:plain.index("(") + 1])
            if match:
                functions.add(match.group(1))
        else:
            match = re.search(r"(\w+)(?: ?=.*)?$", plain)
            if match and "constexpr" in plain:
                types.add(match.group(1))
        if letter == "{":
            depth = 1
        statement = ""
    return types, functions


def aliases(code):
    """What a file calls the namespace mitcad::geometry."""
    return {"geometry", *re.findall(r"\bnamespace\s+(\w+)\s*=\s*(?:::)?mitcad::geometry\s*;", code)}


def own(code, name):
    """Whether a file's code calls a function of its own by this name of the
    API: it defines one, on the API's shapes or called with no `*body` (a
    body of the API's is held by a pointer)."""
    made = re.search(r"(?:^|\n)[ \t]*(?:(?:static|inline|const|constexpr|\[\[\w+\]\])\s+)*(?!return\b|else\b|throw\b)"
                     r"[A-Za-z_][\w:<>, *&]*[\s&*>]" + name + r"(?:\s*=\s*\[[^\]]*\])?\s*\(([^()]*(?:\([^()]*\)[^()]*)*)\)"
                     r"\s*(?:const\s*)?(?:->[^{;]*)?\{", code)
    if made is None:
        return False
    return re.search(r"(?<!TopoDS_)\b(?:Shape\s*&|ShapePtr\b)", made.group(1)) is not None \
        or re.search(r"(?<![\w.>:])" + name + r"\s*\(\s*\*", code) is None


def uses(code, helpers, opened, spaces, api):
    """(types, functions) of the API that a file's code may name: the words
    that are no member, nothing the file declares itself (`T volume(...)`,
    `struct Path {`) and in no other namespace. A name without its namespace counts where the
    file (or, `opened`, a header of the tests it includes) has a `using
    namespace` for it; a call also where the file names the namespace at all
    (its argument's type finds the function). A name check.hpp's helpers
    share with the API (extrude) counts only with its namespace, `spaces`
    being what that may be called and `api` the names of its functions."""
    opened = opened or re.search(r"\busing\s+namespace\s+mitcad::geometry\s*;|\bnamespace\s+mitcad::geometry\b[\w:]*\s*\{",
                                 code) is not None
    known = opened or re.search(r"\bmitcad::geometry\b|\bShapePtr\b", code) is not None
    types, functions, calls, explicit = set(), set(), set(), set()
    for match in WORD.finditer(code):
        word = match.group()
        before = code[max(0, match.start() - 80):match.start()].rstrip()
        if before.endswith((".", "->")):
            continue
        scope = re.search(r"(\w*)\s*::$", before)
        named = scope is not None and scope.group(1) in spaces
        if scope is not None and not named and scope.group(1) not in ("", "detail"):
            continue
        if named:
            types.add(word)
            functions.add(word)
            explicit.add(word)
            continue
        if opened:
            types.add(word)
        if known and word not in helpers and re.match(r"\s*\(", code[match.end():match.end() + 40]):
            last = re.search(r"([A-Za-z_]\w*)$", before)
            if last is None or last.group(1) in ("return", "else", "throw", "case", "and", "or", "not", "do"):
                calls.add(word)
    types -= set(re.findall(r"\b(?:struct|class|enum|using)\s+(\w+)\s*(?:final\s*)?[={:]", code)) - explicit
    functions.update(word for word in calls if word not in api or not own(code, word))
    return types, functions


def missing(tree, path, umbrella, core):
    """The includes a file lacks: ([MitCad's], [OCCT's], [standard])."""
    header = tree.header(path)
    dropped = (umbrella,)
    has = tree.reached(path, without=dropped)
    before = tree.reached(path, conditional=True)
    if not (umbrella in before or any(os.path.basename(each) in SHARED for each in before)):
        return [], [], []
    before = before | tree.reached(umbrella, conditional=True)
    api = [each for each in sorted(tree.reached(umbrella)) if each.startswith(os.path.join(tree.root, "geometry"))]
    beside = [tree.header(each).code for each in has if each.startswith(os.path.join(tree.root, TESTS))]
    opened = any("using namespace mitcad::geometry;" in code for code in beside)
    spaces = aliases(header.code).union(*(aliases(code) for code in beside))
    types, functions = uses(header.code, tree.api(core)[1], opened, spaces,
                            set().union(*(tree.api(each)[1] for each in api)))
    lacked = []
    for each in api:
        if each not in has:
            its_types, its_functions = tree.api(each)
            why = sorted((its_types & types) | (its_functions & functions))
            if why:
                lacked.append((each, why))
    # What the headers added bring counts as had.
    for each, _ in lacked:
        has = has | {each} | tree.reached(each)
    # Of two of them, one that the other brings is not needed.
    lacked = [(each, why) for each, why in lacked
              if not any(each in tree.reached(other) for other, _ in lacked if other != each)]
    mitcad = [(os.path.relpath(each, os.path.join(tree.root, "geometry/include")).replace(os.sep, "/"), why)
              for each, why in lacked]
    lost = before - has
    words = set(WORD.findall(header.code))
    occt = []
    for each in sorted(lost):
        if each.startswith(tree.occt + os.sep):
            why = sorted(tree.occt_names(each) & words)
            if not why:
                why = returned(tree, os.path.basename(each)[:-4], has, header.code)
            if why:
                occt.append((os.path.basename(each), why))
    standard = []
    for name, said in STANDARD.items():
        if f"<{name}>" in lost:
            fixed = name in ("cstdint", "cstddef")
            why = [word for word in said.split()
                   if re.search((r"\b" if fixed else r"\bstd::") + word + r"\b", header.code)]
            if why:
                standard.append((name, why))
    return mitcad, occt, standard


def returned(tree, name, has, code):
    """The functions called in the code that give a `name` the file does not
    name itself: a header that only declares the class leaves it incomplete."""
    called = set(re.findall(r"(?:\.|->|::)\s*(\w+)\s*\(", code))
    out = set()
    for each in has:
        if each.startswith(tree.occt + os.sep):
            out.update(tree.given(each, name) & called)
    return sorted(out)


def with_includes(text, mitcad, occt, standard):
    """The text with the includes in their blocks, in sorted order; the
    umbrella's line taken out."""
    lines = text.split("\n")
    lines = [line for line in lines if not re.match(rf'\s*#\s*include\s*"{re.escape(UMBRELLA)}"', line)]

    def places(pattern):
        return [(at, match.group(1)) for at, line in enumerate(lines) for match in [re.match(pattern, line)] if match]

    def add(names, pattern, form, after):
        for name in names:
            block = places(pattern)
            line = form.format(name)
            if line in lines:
                continue
            if block:
                later = [at for at, there in block if there > name]
                lines.insert(later[0] if later else block[-1][0] + 1, line)
            else:
                after(line)

    def own_block(line):
        # Before the first include of the next kind, with a blank line.
        kinds = [r'\s*#\s*include\s*<(\w+\.hxx)>', r'\s*#\s*include\s*"([^"]+)"']
        if not line.endswith(".hxx>"):
            pass
        else:
            kinds = kinds[1:]
        for kind in kinds:
            block = places(kind)
            if block:
                lines[block[0][0]:block[0][0]] = [line, ""]
                return
        fail(f"no include to put {line} before")

    def after_check(line):
        block = places(r'\s*#\s*include\s*"((?:\.\./)?(?:check|check_core|port_test)\.hpp)"') \
            or places(r'\s*#\s*include\s*"([^"]+)"')
        if block:
            lines.insert(block[-1][0] + 1, line)
        else:
            fail(f"no include to put {line} after")

    add(standard, r"\s*#\s*include\s*<([a-z_]+)>", "#include <{}>", own_block)
    add(occt, r"\s*#\s*include\s*<(\w+\.hxx)>", "#include <{}>", own_block)
    add(mitcad, r'\s*#\s*include\s*"(mitcad/geometry/[^"]+)"', '#include "{}"', after_check)
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("root", nargs="?", default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    parser.add_argument("--occt", help="OCCT's headers (…/include/opencascade)")
    parser.add_argument("--check", action="store_true", help="write nothing; exit 1 where an include is missing")
    args = parser.parse_args()
    root = os.path.abspath(args.root)
    occt = args.occt
    if occt is None:
        found = sorted(glob.glob(os.path.join(root, "build", "*", "vcpkg_installed", "*", "include", "opencascade")))
        if not found:
            fail(f"no OCCT headers under {root}/build: name them with --occt")
        occt = found[0]
    occt = os.path.abspath(occt)
    if not os.path.isfile(os.path.join(occt, "TopoDS_Shape.hxx")):
        fail(f"no TopoDS_Shape.hxx in {occt}")
    tree = Tree(root, occt)
    umbrella = os.path.join(root, "geometry/include", UMBRELLA)
    core = os.path.join(root, TESTS, "check.hpp")
    for needed in (umbrella, core):
        if not os.path.isfile(needed):
            fail(f"no {needed}")
    files = []
    for folder, _, names in os.walk(os.path.join(root, TESTS)):
        files += [os.path.join(folder, name) for name in names
                  if name.endswith((".cpp", ".hpp")) and name not in SHARED]
    # The shared headers of the tests first: what they gain, their users have.
    # The files are read once: their includes are worked out before any is written.
    changed = 0
    for path in sorted(files, key=lambda each: (not each.endswith(".hpp"), each)):
        mitcad, occt_names, standard = missing(tree, path, umbrella, core)
        header = tree.header(path)
        text = with_includes(header.text, [name for name, _ in mitcad], [name for name, _ in occt_names],
                             [name for name, _ in standard])
        if text == header.text:
            continue
        changed += 1
        name = os.path.relpath(path, root).replace(os.sep, "/")
        for added, why in mitcad + occt_names + standard:
            print(f"{name}: {added} for {', '.join(why[:6])}")
        if any(quoted and each == UMBRELLA for quoted, each, _ in header.includes):
            print(f"{name}: without {UMBRELLA}")
        if not args.check:
            with open(path, "w", encoding="utf-8", newline="\n") as handle:
                handle.write(text)
            if path.endswith(".hpp"):
                tree.headers.pop(path)
                tree.reach.clear()
    print(f"geometry-test-includes: {changed} of {len(files)} files "
          + ("lack includes" if args.check else "changed"))
    return 1 if args.check and changed else 0


if __name__ == "__main__":
    sys.exit(main())
