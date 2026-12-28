# SPDX-License-Identifier: MIT
"""What the C++ sources of a tree declare and define, read from the text
(mitcad#6777). A library of cpp-slips.py.

Comments, strings and preprocessor lines are blanked first. Namespaces and
classes are read statement by statement; a function's body only when a check
asks for it. What stands between #if and #endif is marked, as only one
branch of it is built. The kernel's headers come from occt-headers.tsv
(occt-table.py writes it), so no build folder is needed.
"""

import bisect
import os
import posixpath
import re

import treeindex
import treelib
from rustmap import OPENING, brackets, spaces

HERE = os.path.dirname(os.path.abspath(__file__))
CPP = treeindex.CPP
SOURCES = (".cpp", ".mm", ".cc", ".cxx")
HEADERS = (".hpp", ".h", ".hh", ".hxx")
STRIP = re.compile(r'//(?:\\\n|[^\n])*|/\*.*?\*/|R"(?P<mark>[^(\s]{0,16})\(.*?\)(?P=mark)"|"(?:\\.|[^"\\\n])*"'
                   r"|(?<![\w'])'(?:\\.|[^'\\\n]){1,8}'|^[ \t]*#(?:\\\n|[^\n])*", re.S | re.M)
KEYWORDS = set("""alignas alignof and asm auto bool break case catch char class co_await co_return co_yield const
const_cast consteval constexpr constinit continue decltype default delete do double dynamic_cast else enum explicit export
extern false final float for friend goto if inline int long mutable namespace new noexcept not nullptr operator or override
private protected public register reinterpret_cast requires return short signed sizeof static static_assert static_cast
struct switch template this throw true try typedef typeid typename union unsigned using virtual void volatile while xor
emit slots signals""".split())


def blank(raw):
    def wipe(match):
        piece = match.group(0)
        out = spaces(piece)
        quote = {'"': '"', "R": '"', "'": "'"}.get(piece[0])    # it stays: `f('x')` has an argument
        return quote + out[1:-1] + quote if quote and len(piece) > 1 else out
    return STRIP.sub(wipe, raw)


INCLUDE = re.compile(r'^[ \t]*#[ \t]*(?:include|import)[ \t]*(?:"([^"\n]+)"|<([^>\n]+)>)', re.M)
CONDITION = re.compile(r"^[ \t]*#[ \t]*(if|ifdef|ifndef|endif)\b[ \t]*([^\n]*)", re.M)
NAMESPACE = re.compile(r"(?:inline\s+)?namespace\s*(?:\[\[[^\]]*\]\]\s*)?([\w:\s]*)\Z")
TYPE_HEAD = re.compile(r"(?:typedef\s+)?(class|struct|union|enum(?:\s+(?:class|struct))?)\s+(?:alignas\s*\([^)]*\)\s*|\[\[[^\]]*\]\]\s*"
                       r"|[A-Z][A-Z0-9_]+(?:\([^)]*\))?\s+(?=\w))*((?:\w+\s*::\s*)*\w+)?\s*(<.*>)?\s*(?:final\s*)?(?::(?!:).*)?\Z", re.S)
FORWARD = re.compile(r"(?:enum\s+(?:class\s+|struct\s+)?|class\s+|struct\s+)(\w+)\s*(?::\s*[\w:\s]+)?\Z")
LABEL = re.compile(r"\s*(?:(?:public|private|protected)(?:\s+(?:slots|Q_SLOTS))?|signals|Q_SIGNALS)\s*:(?!:)")
MACRO_LINE = re.compile(r"\s*(?:Q_(?:OBJECT|GADGET|NAMESPACE|INTERFACES|PROPERTY|ENUM|FLAG|DECLARE\w*|DISABLE\w*)|DEFINE_STANDARD\w*"
                        r"|IMPLEMENT_STANDARD\w*|OCCT_\w+|Standard_EXPORT)\b[ \t]*(\()?")
TEMPLATE = re.compile(r"\s*template\s*<")
OBJECTIVE = re.compile(r"@(?:(?:interface|implementation|protocol)\b[^;\n]*\n.*?@end\b|end\b|(?:class|protocol|import)\b[^;]*;)", re.S)
NAME = re.compile(r"((?:~?\w+\s*(?:<[^<>;{}]*>)?\s*::\s*)*)(~?\w+|operator\s*(?:\(\s*\)|\[\s*\]|[^\s\w(]+|[\w:]+[\s*&]*))\s*\Z")


def angle(text, at, end, pair=None):
    """The index after the > that closes the < at `at`; `at` + 1 when none.
    With `pair`, what stands in other brackets is passed over whole."""
    depth, k = 0, at
    while k < end:
        char = text[k]
        if pair is not None and char in OPENING:
            k = pair.get(k, end)
        elif char == "<":
            depth += 1
        elif char == ">" and text[k - 1] != "-":
            depth -= 1
            if not depth:
                return k + 1
        elif char in ";{}":
            break
        k += 1
    return at + 1


HOLDER = re.compile(r"\b(?:(\w+)\s*(?:const\s*)?\*\s*(?:__\w+\s+)?|(?:QPointer|unique_ptr|shared_ptr)\s*<\s*(?:\w+\s*::\s*)*(\w+)\s*>\s*)(m_\w+)\s*[;={]")


class Function:
    __slots__ = ("name", "owner", "space", "start", "open", "body", "local", "cfg", "file", "head", "template", "tail", "takes")

    def __init__(self, name, owner, space, start, open_, body, local, cfg, file, head, template, tail):
        self.name, self.owner, self.space, self.start, self.open = name, owner, space, start, open_
        self.body, self.local, self.cfg, self.file, self.head = body, local, cfg, file, head
        self.template, self.tail, self.takes = template, tail, None

    def line(self):
        return self.file.line(self.open)

    def parameters(self):
        """[the text of each parameter]"""
        text = self.file.text
        out = [text[a:b].strip() for a, b in comma(text, self.open + 1, self.file.pair.get(self.open, self.open), self.file.pair)]
        return [] if out == ["void"] else out

    def arity(self):
        """(fewest, most) arguments; most is None for any number."""
        if self.takes is None:
            parts = self.parameters()
            self.takes = (0, None) if any("..." in part for part in parts) else (
                sum(1 for part in parts if not re.search(r"(?<![=<>!])=(?!=)", part)), len(parts))
        return self.takes

    def signature(self):
        """The parameters' types without their names, and const."""
        out = []
        for part in self.parameters():
            part = re.sub(r"\s*(?<![=<>!])=(?!=).*", "", part, flags=re.S)
            named = re.match(r"(.*[\w>*&\]]\s*[\s*&])(\w+)\s*(\[[^\]]*\])?\Z", part, re.S)
            if named and not re.fullmatch(r"\s*(?:const|unsigned|signed|long|short|volatile|struct|class|typename|\s)+", named.group(1)) \
                    and named.group(2) not in KEYWORDS:
                part = named.group(1) + (named.group(3) or "")
            part = re.sub(r"\s+", " ", part).strip()
            part = re.sub(r"\s*([&*<>,:])\s*", r"\1", part)
            if not re.search(r"[&*]$", part):
                part = re.sub(r"^const ", "", part)
            out.append(part)
        return tuple(out), bool(re.search(r"\bconst\b", self.tail)), "&&" in self.tail


def comma(text, start, end, pair):
    """[(start, end)] of the parts between commas, < > counted in pairs
    where they close."""
    out, first, k = [], start, start
    while k < end:
        char = text[k]
        if char in OPENING:
            k = pair.get(k, k) + 1
            continue
        if char == "<" and k and (text[k - 1].isalnum() or text[k - 1] == "_"):
            after = angle(text, k, end)
            if after > k + 1:
                k = after
                continue
        if char == ",":
            out.append((first, k))
            first = k + 1
        k += 1
    if text[first:end].strip():
        out.append((first, end))
    return out


class File:
    def __init__(self, path, raw):
        self.path, self.raw = path, raw
        self.text = blank(raw)
        self.pair = brackets(self.text)
        self.includes = [(match.start(), match.group(1), match.group(2)) for match in INCLUDE.finditer(raw)]
        self.conditions = self.read_conditions()
        self.classes = []       # (space, name, start, body)
        self.forwards = []      # (space, name, start)
        self.namespaces = []    # (its path, body, whether it has a name)
        self.functions = []
        self.members = {}       # (a class's body's start, name) -> [index]
        self._words = None
        self._starts = None
        self._usings = None
        self._holders = None
        self.scan(0, len(self.text), (), None, False)

    def line(self, at):
        if self._starts is None:
            self._starts = [match.start() for match in re.finditer("\n", self.raw)]
        return bisect.bisect_left(self._starts, at) + 1

    def span(self, number):
        """(start, end) of a line by its number."""
        self.line(0)
        starts = self._starts
        return starts[number - 2] + 1 if number > 1 else 0, starts[number - 1] if number <= len(starts) else len(self.raw)

    def words(self):
        if self._words is None:
            self._words = frozenset(re.findall(r"[A-Za-z_]\w*", self.text)) | \
                frozenset(re.findall(r"#[ \t]*define[ \t]+(\w+)", self.raw))
        return self._words

    def read_conditions(self):
        """The spans between #if and #endif, but an include guard."""
        out, stack = [], []
        for match in CONDITION.finditer(self.raw):
            if match.group(1) != "endif":
                guard = match.group(1) == "ifndef" and re.search(r"_(?:H|HPP|HXX|H_|HPP_)\s*$", match.group(2))
                stack.append((match.start(), bool(guard)))
            elif stack:
                start, guard = stack.pop()
                if not guard:
                    out.append((start, match.start()))
        return out

    def conditional(self, at):
        return any(start < at < end for start, end in self.conditions)

    def scan(self, i, end, space, owner, local):
        text, pair = self.text, self.pair
        gap = re.compile(r"[\s;}]*")
        while True:
            i = gap.match(text, i, end).end()
            label = LABEL.match(text, i, end)
            if label:
                i = label.end()
                continue
            foreign = OBJECTIVE.match(text, i, end) if text[i:i + 1] == "@" else None
            if foreign:
                i = foreign.end()
                continue
            macro = MACRO_LINE.match(text, i, end)
            if macro:
                i = pair.get(macro.end() - 1, end) + 1 if macro.group(1) else macro.end()
                continue
            if i >= end:
                return
            begin, template = i, False
            while TEMPLATE.match(text, i, end):
                template = True
                i = angle(text, TEMPLATE.match(text, i, end).end() - 1, end)
            k, paren, equals, colon = i, None, False, False
            while k < end:
                char = text[k]
                if char == "(":
                    if paren is None and not equals:
                        paren = k
                    k = pair.get(k, end) + 1
                    continue
                if char == "[":
                    k = pair.get(k, end) + 1
                    continue
                if char == "<" and paren is None and not equals and text[k - 1:k].isalnum() and not text.startswith("operator", max(i, k - 8)):
                    k = angle(text, k, end, pair)       # std::function<void(int)>
                    continue
                if char == "=" and text[k + 1:k + 2] != "=" and text[k - 1] not in "=<>!" and "operator" not in text[max(i, k - 12):k]:
                    equals = True
                elif char == ":" and paren is not None and text[k + 1:k + 2] != ":" and text[k - 1] != ":":
                    colon = True
                elif char == ";":
                    break
                elif char == "{":
                    before = text[i:k].rstrip()
                    if equals or colon and re.search(r"[\w>]\Z", before) and not re.search(r"\b(?:const|override|noexcept|final)\Z", before):
                        k = pair.get(k, end) + 1
                        continue
                    break
                k += 1
            if k >= end:
                return
            head = text[i:k].strip()
            if text[k] == ";":
                self.statement(begin, i, k, head, paren, equals, space, owner, local, template)
                i = k + 1
                continue
            close = pair.get(k, end)
            named = NAMESPACE.match(head)
            if named:
                inner = tuple(re.findall(r"\w+", named.group(1)))
                self.namespaces.append((space + inner, (k, close), bool(inner)))
                self.scan(k + 1, close, space + inner, owner, local or not inner)
                i = close + 1
                continue
            if re.match(r'extern\s*"[^"]*"\s*\Z', head):
                self.scan(k + 1, close, space, owner, local)
                i = close + 1
                continue
            made = TYPE_HEAD.match(head) if paren is None or re.match(r"\s*(?:class|struct)\b[^(]*\balignas", head) else None
            if made:
                if made.group(2):
                    name = re.findall(r"\w+", made.group(2))
                    self.classes.append((space + tuple(name[:-1]), name[-1], begin, (k, close)))
                    if not made.group(1).startswith("enum"):
                        self.scan(k + 1, close, space, (name[-1], k), local)
                i = text.find(";", close, end)
                if i < 0:
                    return
                i += 1
                continue
            if paren is None:
                # `int x{3};`: a value.
                stop = text.find(";", close, end)
                self.value(i, k, owner)
                i = (stop if stop >= 0 else close) + 1
                continue
            self.function(begin, i, paren, (k, close), space, owner, local, template)
            i = close + 1

    def statement(self, begin, i, k, head, paren, equals, space, owner, local, template):
        if re.match(r"(?:friend|using|typedef|static_assert)\b", head):
            return
        forward = FORWARD.match(head)
        if forward:
            self.forwards.append((space, forward.group(1), i, owner))
            return
        if paren is not None and not (equals and "=" in self.text[i:paren]):
            if self.function(begin, i, paren, None, space, owner, local, template):
                return
        self.value(i, k, owner)

    def value(self, i, k, owner):
        """A data member of a class: the first name of its declaration,
        which ends at the first comma or = outside every bracket."""
        if owner is None:
            return
        text, end = self.text, i
        while end < k and text[end] not in ",=":
            if text[end] in OPENING:
                end = self.pair.get(end, k) + 1
            elif text[end] == "<":
                end = angle(text, end, k, self.pair)
            else:
                end += 1
        named = re.match(r".*[\w>*&\]]\s*[\s*&](\w+)\s*(?:\[[^\]]*\]\s*)*(?::\s*\w+\s*)?\Z", text[i:min(end, k)], re.S)
        if named and named.group(1) not in KEYWORDS:
            self.members.setdefault((owner, named.group(1)), []).append(i + named.start(1))

    def function(self, begin, i, paren, body, space, owner, local, template):
        head = self.text[i:paren]
        named = NAME.search(head)
        if not named or "\\" in head or "@" in head:     # a macro's line, Objective-C's @property(…)
            return False
        name = re.sub(r"\s+", "", named.group(2))
        before = head[:named.start()].strip()
        if name in KEYWORDS or before.endswith((".", "->", "=", ",")) or re.search(r"\b(?:return|new|throw|else)\Z", before):
            return False
        qualifier = tuple(re.findall(r"~?\w+", re.sub(r"<[^<>]*>", "", named.group(1))))
        if not before and not (owner and name.lstrip("~") == owner[0]) and not (qualifier and qualifier[-1] == name.lstrip("~")) \
                and not name.startswith("operator"):
            return False            # a macro's call
        words = set(re.findall(r"\w+", before))
        close = self.pair.get(paren, paren)
        stop = body[0] if body else self.text.find(";", close)
        tail = re.sub(r":(?!:).*", "", self.text[close + 1:stop], flags=re.S)
        hidden = local or (owner is None and "static" in words) or bool({"inline", "constexpr", "consteval"} & words)
        self.functions.append(Function(name, owner, space + qualifier, begin, paren, body, hidden, self.conditional(paren), self,
                                       before, template, tail))
        return True

    def around(self, at):
        """(the namespace an index stands in, whether one without a name is
        among those around it)."""
        space, hidden, inmost = (), False, -1
        for path, body, named in self.namespaces:
            if body[0] < at < body[1]:
                hidden = hidden or not named
                if body[0] > inmost:
                    space, inmost = path, body[0]
        return space, hidden

    def holders(self):
        """{a class's name: {the members that point to one}}."""
        if self._holders is None:
            self._holders = {}
            for match in HOLDER.finditer(self.text):
                self._holders.setdefault(match.group(1) or match.group(2), set()).add(match.group(3))
        return self._holders

    def usings(self):
        """The namespaces the file opens with `using namespace`."""
        if self._usings is None:
            self._usings = {match.group(1).split("::")[-1] for match in
                            re.finditer(r"\busing\s+namespace\s+([\w:]+)", self.text)}
        return self._usings


# ---------------------------------------------------------------- headers

GLANCE = re.compile(r"^[ \t]*(?:(?:inline[ \t]+)?namespace[ \t]+(\w[\w: \t]*?)[ \t]*(=|\{|$)|#[ \t]*define[ \t]+(\w+)\(([^)]*)\))", re.M)


class Glance:
    """What a header's lines tell without a parse: the names of its
    namespaces, those that stand for another, and its macros that take
    arguments: {name: [the index, how many; None for any number]}."""

    __slots__ = ("spaces", "aliases", "macros")

    def __init__(self, raw):
        self.spaces, self.aliases, self.macros = set(), set(), {}
        for match in GLANCE.finditer(raw):
            path, end, macro, takes = match.groups()
            if macro:
                named = [part for part in takes.replace("\\\n", " ").split(",") if part.strip()]
                self.macros.setdefault(macro, []).append((match.start(), None if "..." in takes else len(named)))
            elif end == "=":
                self.aliases.add(path)
            else:
                self.spaces.update(re.findall(r"\w+", path))


def kernel():
    """{an OCCT header without .hxx: (its includes, {a function that gives
    a class it does not include: that class})}."""
    def make():
        out = {}
        path = os.path.join(HERE, "occt-headers.tsv")
        if os.path.exists(path):
            with open(path, encoding="utf-8") as handle:
                for line in handle:
                    if line.startswith("#") or not line.strip():
                        continue
                    name, includes, gives = (line.rstrip("\n").split("\t") + ["", ""])[:3]
                    out[name] = (includes.split(), dict(pair.split(":") for pair in gives.split()))
        return out
    return treelib.keep("kernel", 0, make)


class World:
    """The C++ files of one tree."""

    def __init__(self, tree):
        self.tree = tree
        self._endings = None
        self._closures = {}
        self._whole = {}
        self._includers = {}

    def file(self, path):
        key = self.tree.key(path) if path else None
        if key is None:
            return None
        return treelib.keep("cpp", (path, key), lambda: File(path, self.tree.read(path)))

    def endings(self):
        """{a file's name: [paths]} of the headers and included sources."""
        if self._endings is None:
            self._endings = {}
            for path in self.tree.files:
                if path.endswith(HEADERS + SOURCES + (".inc", ".ipp")):
                    self._endings.setdefault(posixpath.basename(path), []).append(path)
        return self._endings

    def resolve(self, path, include):
        """The files an include of ours may be: the one beside, else all
        that end with its name."""
        beside = posixpath.normpath(posixpath.join(posixpath.dirname(path), include))
        if self.tree.key(beside):
            return [beside]
        while include.startswith("../"):
            include = include[3:]
        return [other for other in self.endings().get(posixpath.basename(include), ())
                if other == include or other.endswith("/" + include)]

    def closure(self, path):
        """(the files of ours a file includes, itself first; the OCCT
        headers; whether an OCCT header is not in the table)."""
        if path in self._closures:
            return self._closures[path]
        table = kernel()
        ours, theirs, unknown, queue = [path], set(), False, [path]
        known = {path}
        while queue:
            current = queue.pop()
            for _, quoted, angled in self.includes(current):
                name = quoted or angled
                if name.endswith((".hxx", ".lxx", ".gxx")) and "/" not in name:
                    theirs.add(name.rsplit(".", 1)[0] if name.endswith(".hxx") else name)
                    continue
                for other in self.resolve(current, name):
                    if other not in known:
                        known.add(other)
                        ours.append(other)
                        queue.append(other)
        waiting = list(theirs)
        while waiting:
            name = waiting.pop()
            if name not in table:
                unknown = unknown or name in theirs
                continue
            for other in table[name][0]:
                if other not in theirs:
                    theirs.add(other)
                    waiting.append(other)
        self._closures[path] = (ours, theirs, unknown)
        return self._closures[path]

    def includes(self, path):
        """[(index, quoted, angled)] of a file, which need not be parsed."""
        key = self.tree.key(path)
        if key is None:
            return []
        return treelib.keep("includes", key, lambda: [
            (match.start(), match.group(1), match.group(2)) for match in INCLUDE.finditer(self.tree.read(path))])

    def glance(self, path):
        key = self.tree.key(path)
        return treelib.keep("glance", key, lambda: Glance(self.tree.read(path) or ""))

    def reaches(self, path, header):
        """Whether a file includes a header by includes that each lead to
        one file only."""
        known, waiting = {path}, [path]
        while waiting and header not in known:
            current = waiting.pop()
            for _, quoted, angled in self.includes(current):
                made = self.resolve(current, quoted or angled)
                if len(made) == 1 and made[0] not in known:
                    known.add(made[0])
                    waiting.append(made[0])
        return header in known

    def includers(self, path):
        """The files that include a header, itself and through others too."""
        found, waiting = {path}, [path]
        while waiting:
            header = waiting.pop()
            if header not in self._includers:
                stem = re.findall(r"\w+", posixpath.basename(header))[0]
                self._includers[header] = [
                    source for source in self.tree.files_with((stem,), CPP) if source != header and any(
                        quoted and posixpath.basename(quoted) == posixpath.basename(header) and header in self.resolve(source, quoted)
                        for _, quoted, _ in self.includes(source))]
            for other in self._includers[header]:
                if other not in found:
                    found.add(other)
                    waiting.append(other)
        return found

    def defined(self, names):
        """{a class's name: [(path, namespace)]} of the classes our headers
        and sources define, for some names."""
        wanted = [name for name in names if name not in self._whole]
        for start in range(0, len(wanted), 200):
            part = wanted[start:start + 200]
            for path in sorted(self.tree.files_with(["@c:" + name for name in part], HEADERS + SOURCES)):
                for space, name, _, _ in self.file(path).classes:
                    if name in part:
                        self._whole.setdefault(name, []).append((path, space))
            for name in part:
                self._whole.setdefault(name, [])
        return {name: self._whole[name] for name in names}
