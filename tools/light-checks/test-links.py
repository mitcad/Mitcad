#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A test's call of a free function whose .cpp is not in the test's program (mitcad#5806).

Seven bundle checks failed linking a new or changed test (781, 930, 986,
1054, 1064 twice, 1065): the test called a free function whose .cpp the
test's program does not build (an app.unit test of test_app calling
`projectRows`, whose ProjectsTree.cpp only the application builds; a
geometry test of a bundle calling the shared test helpers of test_main.cpp,
which only test_geometry builds). This check reads, for each test source a
branch adds or changes, the free functions it calls, looks each up to the
.cpp that defines it and warns when that .cpp is not a source of the
test's program. It is a warning (run-all.sh prints WARN and does not fail):
the lookup is by text, without the compiler's view of overloads and
namespaces.

The programs it knows, as their CMake files list their sources:

- test_app: app/CMakeLists.txt and app/tests/unit/*.cmake; the functions
  it looks up are those of app/'s .cpp files (test_app links no library
  built from app/).
- the geometry's test bundles (test_geometry_<bundle>):
  geometry/tests/bundled/*.cmake and the geometry's CMakeLists.txt files;
  the functions it looks up are those of geometry/tests/'s .cpp files, the
  shared test helpers, which no library builds (not tests/port/).

Other test programs are not checked: their libraries cannot be told by
text reliably.

A call is warned of when all of these hold: the name is not defined or
declared in the calling file itself (a helper, a lambda, a variable); a
.cpp of the folder above defines a free function of that name (at
namespace scope, not static, inline or in an anonymous namespace) in the
namespace the call names, if it names one; none of these .cpp files is a
source of the program; and a header the calling file includes (directly or
through the folder's own headers) declares it without defining it.

  test-links.py [ROOT] [--base REF] [--files F...] [--all]

By default the sources of those programs that the branch changed (the
lines it added) and every source a changed test registration
(app/tests/unit/*.cmake, geometry/tests/bundled/*.cmake) lists (whole);
--files the given sources or registrations, --all every .cpp source of
the programs. Run with `python3 -I`.
"""

import bisect
import fnmatch
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "test-links"


class Files:
    """The files a check reads: the worktree's. cpp-slips.py puts a commit's
    in their place (mitcad#6777), so that a merged tree is read the same."""

    def read(self, root, name):
        return lclib.read_text(root, name)

    def has(self, root, name):
        return os.path.isfile(os.path.join(root, name))

    def walk(self, root, folder, suffixes):
        return lclib.walk(root, folder, suffixes)

    def defining(self, root, files, names):
        """Those of the files that may define one of the names."""
        return files

    def matching(self, root, pattern):
        folder, _, last = pattern.rpartition("/")
        path = os.path.join(root, folder)
        return [f"{folder}/{name}" for name in sorted(fnmatch.filter(os.listdir(path), last))] if os.path.isdir(path) else []


FILES = Files()
SOURCE = (".cpp", ".cc", ".cxx")
HEADER = (".hpp", ".h", ".hh", ".hxx")


class Program:
    """A family of test programs and where their sources are listed."""

    def __init__(self, label, target, cmake, registrations, local, excluded, include_roots, common=()):
        self.label = label
        self.target = re.compile(target)
        self.cmake = cmake                  # (glob, the folder its relative paths start from)
        self.registrations = registrations  # the folder of the tests' own .cmake files
        self.local = local                  # the folder whose .cpp functions are looked up
        self.excluded = excluded            # folders under `local` that are not looked up
        self.include_roots = include_roots  # where an #include "..." is looked for
        self.common = common                # sources every program of the family has


PROGRAMS = [
    Program("test_app", r"^test_app$",
            [("app/CMakeLists.txt", "app"), ("app/tests/unit/*.cmake", "app")],
            "app/tests/unit/", "app/", ("app/platform/macos/",), ("app", "geometry/include")),
    Program("the geometry's test bundles", r"^test_geometry_\w+$",
            [("geometry/CMakeLists.txt", "geometry"), ("geometry/tests/bundled/*.cmake", "geometry"),
             ("geometry/io/CMakeLists.txt", "geometry/io"),
             ("geometry/analysis/CMakeLists.txt", "geometry/analysis")],
            "geometry/tests/bundled/", "geometry/tests/", ("geometry/tests/port/",),
            ("geometry/tests", "geometry/include", "tools/test-bundle"),
            common=("tools/test-bundle/bundle_main.cpp",)),
]

KEYWORDS = set("""
alignas alignof and asm auto bitand bitor bool break case catch char class co_await co_return co_yield
compl const const_cast consteval constexpr constinit continue decltype default delete do double
dynamic_cast else enum explicit export extern false float for friend goto if inline int long mutable
namespace new noexcept not or operator private protected public register reinterpret_cast requires
return short signed sizeof static static_assert static_cast struct switch template this throw true try
typedef typeid typename union unsigned using virtual void volatile while xor
""".split())

# Words that stand before a call, not before a declared name.
NOT_TYPES = {"return", "else", "case", "throw", "new", "delete", "co_return", "co_yield", "co_await",
             "sizeof", "do", "not", "and", "or", "goto", "typeid", "decltype", "alignof"}


# ---------------------------------------------------------------- C++ text

STRIP = re.compile(r'//[^\n]*|/\*.*?\*/|R"([^(\s]{0,16})\(.*?\)\1"|"(?:\\.|[^"\\\n])*"'
                   r"|(?<![\w'])'(?:\\.|[^'\\\n]){1,8}'|^[ \t]*#(?:\\\n|[^\n])*", re.S | re.M)


def strip(text):
    """The text with comments, string and character literals and
    preprocessor lines blanked out (spaces, the lines kept), so that a
    position is the same in both. A string keeps its quotes (`extern ""`)."""
    def blank(match):
        piece = match.group(0)
        out = "\n".join(" " * len(part) for part in piece.split("\n"))
        if piece.startswith('"') or piece.startswith('R"'):
            out = '"' + out[1:-1] + '"'
        return out
    return STRIP.sub(blank, text)


INCLUDE = re.compile(r'^[ \t]*#[ \t]*include[ \t]*"([^"]+)"', re.M)


def includes(text):
    return INCLUDE.findall(text)


NAMESPACE = re.compile(r'(?:^|[\s;])(?:inline\s+)?namespace\s*([\w:]*)\s*$')
EXTERN_C = re.compile(r'(?:^|\s)extern\s*"\s*"\s*$')
TAIL = re.compile(r"\)\s*(?:(?:const|noexcept(?:\s*\([^()]*\))?|override|final|&&|&|->\s*[\w:<>,\s*&]+)\s*)*$")
NAME_BEFORE = re.compile(r"((?:\w+\s*::\s*)*)(~?\w+)\s*$")


def function_name(head):
    """(qualifier parts, name) of a function definition's head (the text
    from the last `;`, `{` or `}` to its body's `{`) at namespace scope, or
    None when the head is no free function definition of external
    linkage."""
    head = head.strip()
    if not TAIL.search(head):
        return None
    depth = 0
    angle = 0
    first = -1
    for index, char in enumerate(head):
        if char == "<":
            angle += 1
        elif char == ">" and angle:
            angle -= 1
        elif char == "(" and depth == 0 and angle == 0:
            first = index
            break
    if first < 0:
        return None
    before = head[:first]
    match = NAME_BEFORE.search(before)
    if not match:
        return None
    prefix = before[:match.start()]
    name = match.group(2)
    if name in KEYWORDS or name.startswith("~") or "=" in prefix:
        return None
    words = re.findall(r"\w+", prefix)
    if not words or {"static", "inline", "constexpr", "consteval"} & set(words):
        return None
    if words[-1] in ("template", "operator"):
        return None
    qualifier = [part for part in re.split(r"\s*::\s*", match.group(1)) if part]
    return qualifier, name


def definitions(text):
    """The free functions of external linkage a .cpp defines:
    [(namespace parts, name, position)]. `text` is stripped."""
    found = []
    stack = []          # "ns:<parts>", "anon", "paren", "other"
    names = []          # the namespace parts of each "ns" entry
    boundary = 0
    for match in re.finditer(r"[{}]", text):
        at = match.start()
        at_namespace_scope = all(kind in ("ns", "anon", "paren") for kind in stack)
        if match.group(0) == "{":
            if not at_namespace_scope:
                stack.append("other")
                continue
            semicolon = text.rfind(";", boundary, at)
            head = text[max(boundary, semicolon + 1):at]
            if head.count("(") > head.count(")"):
                stack.append("paren")           # a default argument's `{}`
                continue
            boundary = at + 1
            space = NAMESPACE.search(head)
            if space:
                parts = [part for part in space.group(1).split("::") if part]
                stack.append("ns" if parts else "anon")
                names.append(parts)
                continue
            if EXTERN_C.search(head):
                stack.append("ns")
                names.append([])
                continue
            stack.append("other")
            if "anon" in stack[:-1] or "paren" in stack[:-1]:
                continue
            named = function_name(head)
            if not named:
                continue
            qualifier, name = named
            if qualifier and not all(part[:1].islower() for part in qualifier):
                continue                        # a class's member
            namespace = [part for parts in names for part in parts] + qualifier
            found.append((tuple(namespace), name, at))
        else:
            if not stack:
                continue
            kind = stack.pop()
            if kind in ("ns", "anon"):
                names.pop()
            if kind != "paren" and all(k in ("ns", "anon", "paren") for k in stack):
                boundary = at + 1
    return found


def bodies(text):
    """[(start, end)] of the braces at namespace scope that are no
    namespace's (classes, functions, initialisers) in stripped text: what
    is inside them is no free function's declaration."""
    out = []
    depth = 0           # the depth of non-namespace braces
    stack = []
    boundary = 0
    start = 0
    for match in re.finditer(r"[{}]", text):
        at = match.start()
        if match.group(0) == "{":
            if depth:
                depth += 1
                continue
            semicolon = text.rfind(";", boundary, at)
            head = text[max(boundary, semicolon + 1):at]
            boundary = at + 1
            if NAMESPACE.search(head) or EXTERN_C.search(head):
                stack.append("ns")
                continue
            depth = 1
            start = at
        elif depth:
            depth -= 1
            if not depth:
                out.append((start, at + 1))
                boundary = at + 1
        elif stack:
            stack.pop()
            boundary = at + 1
    if depth:
        out.append((start, len(text)))
    return out


def inside(ranges, position):
    return any(start < position < end for start, end in ranges)


CALL = re.compile(r"(?<!\w)([A-Za-z_]\w*)\s*\(")
QUALIFIER = re.compile(r"(?:(?<![\w:])|::)((?:\w+\s*::\s*)+)\Z")


def calls(text):
    """[(qualifier parts, name, position)] of the calls in stripped text:
    not a member's (`.f(`, `->f(`), not a destructor's."""
    out = []
    for match in CALL.finditer(text):
        name = match.group(1)
        if name in KEYWORDS:
            continue
        start = match.start()
        qualifier = []
        if start >= 2 and text[start - 2:start] == "::":
            found = QUALIFIER.search(text, max(0, start - 200), start)
            if found:
                qualifier = [part for part in re.split(r"\s*::\s*", found.group(1)) if part]
                start = found.start(1)
        before = text[start - 1] if start else ""
        if before in (".", "~") or text[max(0, start - 2):start] == "->":
            continue
        out.append((qualifier, name, match.start(1)))
    return out


def declares_itself(text, name):
    """Whether stripped text declares or defines `name` itself: a function,
    a lambda, a variable or a parameter (`Type name(`, `auto name =`,
    `Type& name,`, a member `Type Class::name(`)."""
    for match in re.finditer(r"(?<!\w)" + re.escape(name) + r"\s*[=({;,)\[]", text):
        before = PRECEDING.search(text, max(0, match.start() - 160), match.start())
        if before and before.group(1) not in NOT_TYPES:
            return True
    return False


PRECEDING = re.compile(r"((?<!\w)\w+\b|[>*&])\s*[*&]*\s*(?:\w+\s*::\s*)*\Z")


def declares_only(text, name, ranges):
    """In a header's stripped text: 'declared' when it declares the free
    function without its body, 'defined' when it defines it (inline, a
    template), None when it does not name it as a free function (a class's
    member, a call; `ranges` are the header's `bodies()`)."""
    found = None
    for match in re.finditer(r"(?<![\w.>~:])" + re.escape(name) + r"\s*\(", text):
        if inside(ranges, match.start()):
            continue
        depth = 0
        end = None
        for index in range(match.end() - 1, len(text)):
            char = text[index]
            if char == "(":
                depth += 1
            elif char == ")":
                depth -= 1
                if depth == 0:
                    end = index + 1
                    break
        if end is None:
            continue
        rest = text[end:end + 200]
        tail = re.match(r"\s*(?:(?:const|noexcept(?:\s*\([^()]*\))?|override|final|&&|&)\s*)*"
                        r"(?:->\s*[\w:<>,\s*&]+)?\s*([;{=])", rest)
        if not tail:
            continue
        if tail.group(1) == "{":
            return "defined"
        if tail.group(1) == ";":
            found = "declared"
    return found


# ---------------------------------------------------------------- CMake

COMMAND = re.compile(r"\b(target_sources|add_executable|qt_add_executable|set|list)\s*\(", re.I)


def cmake_arguments(text, start):
    """The arguments of a CMake command whose `(` ends at `start`, and the
    position after its `)`."""
    depth = 1
    index = start
    while index < len(text) and depth:
        if text[index] == "(":
            depth += 1
        elif text[index] == ")":
            depth -= 1
        index += 1
    body = text[start:index - 1]
    return re.findall(r'"[^"]*"|[^\s"]+', body), index


# The commands of a registration that add no source to its program.
KNOWN_COMMANDS = {"target_sources", "target_link_libraries", "target_include_directories",
                  "target_compile_definitions", "target_compile_options", "target_link_options",
                  "add_dependencies", "add_test", "set_tests_properties", "set_target_properties",
                  "set_source_files_properties", "qt_add_resources", "add_executable", "qt_add_executable",
                  "mitcad_add_test_bundle"}


def cmake_strip(text):
    return re.sub(r"#[^\n]*", "", text)


class Sources:
    """Each target's sources as the CMake files of a program family list
    them (all branches of an if(), a variable from set() and
    list(APPEND))."""

    def __init__(self, root, program):
        self.root = root
        self.program = program
        self.targets = {}           # target -> set of relative paths
        self.listed_by = {}         # registration file -> set of relative paths
        self.lists = {}             # a set() or list(APPEND) variable -> its paths
        self.opaque = set()         # registrations that add sources by other CMake code
        self.variables = {"PROJECT_SOURCE_DIR": "", "CMAKE_SOURCE_DIR": "",
                          "MITCAD_TEST_BUNDLE_DIR": "tools/test-bundle"}
        files = []
        for pattern, folder in program.cmake:
            for path in FILES.matching(root, pattern):
                files.append((path, folder))
        for name, folder in files:
            self.read(name, folder)

    def expand(self, word, folder):
        word = word.strip('"')
        variables = dict(self.variables, CMAKE_CURRENT_SOURCE_DIR=folder, CMAKE_CURRENT_LIST_DIR=folder)
        unknown = []

        def value(match):
            name = match.group(1)
            if name not in variables:
                unknown.append(name)
                return ""
            return variables[name]
        out = re.sub(r"\$\{(\w+)\}", value, word)
        if unknown or "$<" in out:
            return None
        return out

    def path(self, word, folder):
        if word.startswith("${") and word.endswith("}") and word[2:-1] in self.lists:
            return self.lists[word[2:-1]]
        expanded = self.expand(word, folder)
        if not expanded:
            return []
        if word.strip('"').startswith(("${PROJECT_SOURCE_DIR}", "${CMAKE_SOURCE_DIR}")):
            expanded = expanded.lstrip("/")
        elif not word.strip('"').startswith("${"):
            expanded = folder + "/" + expanded
        return [os.path.normpath(expanded).replace(os.sep, "/")]

    def read(self, name, folder):
        text = cmake_strip(FILES.read(self.root, name))
        for match in COMMAND.finditer(text):
            command = match.group(1).lower()
            args, _ = cmake_arguments(text, match.end())
            if not args:
                continue
            if command == "set":
                paths = []
                for word in args[1:]:
                    if word in ("PARENT_SCOPE", "CACHE"):
                        break
                    paths += self.path(word, folder)
                self.lists[args[0]] = paths
                continue
            if command == "list":
                if len(args) > 2 and args[0].upper() == "APPEND":
                    paths = []
                    for word in args[2:]:
                        paths += self.path(word, folder)
                    self.lists.setdefault(args[1], []).extend(paths)
                continue
            target = args[0]
            if not self.program.target.match(target):
                continue
            words = [word for word in args[1:] if word not in ("PRIVATE", "PUBLIC", "INTERFACE",
                                                                  "WIN32", "MACOSX_BUNDLE", "MANUAL_FINALIZATION")]
            paths = []
            for word in words:
                paths += self.path(word, folder)
            self.targets.setdefault(target, set()).update(paths)
            if name.startswith(self.program.registrations):
                self.listed_by.setdefault(name, set()).update(paths)
        # A command of another CMake file given the program
        # (`mitcad_keyboard_layout_input(test_app)`) adds sources this
        # check cannot see: the sources of that registration are not
        # checked.
        if name.startswith(self.program.registrations):
            for match in re.finditer(r"\b(\w+)\s*\(\s*(\w+)", text):
                if self.program.target.match(match.group(2)) and match.group(1).lower() not in KNOWN_COMMANDS:
                    self.opaque.add(name)

    def programs_of(self, source):
        if any(source in self.listed_by.get(name, ()) for name in self.opaque):
            return []
        return sorted(target for target, paths in self.targets.items() if source in paths)

    def has(self, target, source):
        return source in self.targets.get(target, ()) or source in self.program.common


# ---------------------------------------------------------------- the check

class Index:
    """The free functions the .cpp files of a folder define, read on
    demand for the names asked about."""

    def __init__(self, root, program):
        self.root = root
        self.program = program
        self.files = [name for name in FILES.walk(root, program.local.rstrip("/"), SOURCE)
                      if not name.startswith(program.excluded)]
        self.parsed = set()
        self.done = set()
        self.by_name = {}

    def need(self, names):
        """Reads the definitions of the files that name any of `names`."""
        wanted = sorted(set(names) - self.done)
        if not wanted:
            return
        self.done.update(wanted)
        # A few names (a branch's calls): only the files that name one;
        # many (--all): every file, each read once.
        pattern = None
        if len(wanted) <= 64:
            pattern = re.compile(r"\b(?:" + "|".join(re.escape(name) for name in wanted) + r")\s*\(")
        for name in FILES.defining(self.root, self.files, wanted):
            if name in self.parsed:
                continue
            raw = FILES.read(self.root, name)
            if pattern and not pattern.search(raw):
                continue
            self.parsed.add(name)
            for namespace, function, _ in definitions(strip(raw)):
                self.by_name.setdefault(function, set()).add((name, namespace))

    def defined(self, name):
        return self.by_name.get(name, set())


class Headers:
    """The headers a file includes, through the folder's own headers."""

    def __init__(self, root, program):
        self.root = root
        self.program = program
        self.cache = {}
        self.states = {}

    def resolve(self, including, include):
        for folder in [os.path.dirname(including)] + list(self.program.include_roots):
            candidate = os.path.normpath(os.path.join(folder, include)).replace(os.sep, "/")
            if FILES.has(self.root, candidate):
                return candidate
        return None

    def stripped(self, name):
        if name not in self.cache:
            raw = FILES.read(self.root, name)
            text = strip(raw)
            self.cache[name] = (raw, text, bodies(text))
        return self.cache[name]

    def state(self, header, name):
        """declares_only() of a header, kept."""
        key = (header, name)
        if key not in self.states:
            _, text, ranges = self.stripped(header)
            self.states[key] = declares_only(text, name, ranges)
        return self.states[key]

    def closure(self, name, text, depth=4):
        seen = []
        queue = [(name, text, 0)]
        visited = {name}
        while queue:
            current, raw, level = queue.pop(0)
            if level >= depth:
                continue
            for include in includes(raw):
                found = self.resolve(current, include)
                if not found or found in visited or not found.endswith(HEADER):
                    continue
                visited.add(found)
                seen.append(found)
                queue.append((found, self.stripped(found)[0], level + 1))
        return seen


def namespace_fits(qualifier, namespace):
    """Whether a call's qualifier (`test::`, `mitcad::spaces::`) names a
    definition's namespace (its end)."""
    if not qualifier:
        return True
    return len(qualifier) <= len(namespace) and list(namespace[len(namespace) - len(qualifier):]) == qualifier


def counted_calls(text, lines):
    """calls() on the lines that count (None: all), with their line."""
    starts = [0] + [match.end() for match in re.finditer(r"\n", text)]
    out = []
    for qualifier, call, at in calls(text):
        line = bisect.bisect_right(starts, at)
        if lines is None or line in lines:
            out.append((qualifier, call, at, line))
    return out


def check_file(program, sources, index, headers, name, raw, text, found):
    """The findings of one test source: (line, text). `found` are its
    counted_calls()."""
    targets = sources.programs_of(name)
    if not targets or not found:
        return []
    index.need(call for _, call, _, _ in found)
    closure = None
    out = []
    reported = set()
    for qualifier, call, at, line in found:
        defined = [(where, namespace) for where, namespace in index.defined(call)
                   if namespace_fits(qualifier, namespace)]
        if not defined or (call, tuple(qualifier)) in reported:
            continue
        if any(where == name for where, _ in defined):
            continue
        missing = [target for target in targets
                   if not any(sources.has(target, where) for where, _ in defined)]
        if not missing or declares_itself(text, call):
            continue
        if closure is None:
            closure = headers.closure(name, raw)
        # Declared by a header of the folder, not defined by any; a header
        # outside the folder (a linked library's) that declares the name
        # may be what the call means.
        states = [(header.startswith(program.local), headers.state(header, call)) for header in closure]
        if any(state == "defined" or (state and not local) for local, state in states):
            continue
        if not any(local and state == "declared" for local, state in states):
            continue
        reported.add((call, tuple(qualifier)))
        where = ", ".join(sorted({where for where, _ in defined}))
        shown = "::".join(qualifier + [call])
        out.append((line, f"{shown}() is defined in {where}, which {' and '.join(missing)} "
                    f"does not build: its link fails (add the .cpp to the test's registration in "
                    f"{program.registrations}, or test without the call)"))
    return out


def selected(selection, root, program, sources):
    """[(file, lines or None)] to check: a program's sources."""
    every = set()
    for target, paths in sources.targets.items():
        every.update(path for path in paths if path.endswith(SOURCE))

    def is_source(name):
        return name in every

    def is_registration(name):
        return fnmatch.fnmatch(name, program.registrations + "*.cmake")
    if selection.mode == "all":
        return [(name, None) for name in sorted(every)
                if FILES.has(root, name)]
    chosen = selection.files(lambda name: is_source(name) or is_registration(name))
    whole = set()
    for name in chosen:
        if is_registration(name):
            whole.update(path for path in sources.listed_by.get(name, ()) if path.endswith(SOURCE))
    out = []
    for name in sorted(whole):
        if FILES.has(root, name):
            out.append((name, None))
    for name in chosen:
        if is_source(name) and name not in whole:
            out.append((name, selection.lines(name)))
    return out


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    findings = []
    checked = 0
    for program in PROGRAMS:
        if not FILES.walk(root, program.local.rstrip("/"), SOURCE):
            continue
        sources = Sources(root, program)
        files = selected(selection, root, program, sources)
        if not files:
            continue
        index = Index(root, program)
        headers = Headers(root, program)
        read = []
        for name, lines in files:
            raw = FILES.read(root, name)
            text = strip(raw)
            read.append((name, raw, text, counted_calls(text, lines)))
        index.need(call for _, _, _, found in read for _, call, _, _ in found)
        for name, raw, text, found in read:
            checked += 1
            for line, message in check_file(program, sources, index, headers, name, raw, text, found):
                findings.append(f"{name}:{line}: {message}")
    if not checked:
        print(f"{CHECK}: the branch changes no source of test_app or of the geometry's test bundles")
        return 0
    return lclib.report(CHECK, findings, "a call the test's program cannot link")


if __name__ == "__main__":
    lclib.run(CHECK, main)
