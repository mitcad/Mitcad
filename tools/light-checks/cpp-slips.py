#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""C++ slips that stop a build, found by reading (mitcad#6777).

  cpp-slips.py [ROOT] [--base REF] [--checks LETTERS]
  cpp-slips.py [ROOT] --merged [--head REV] [--base REF] [--checks LETTERS]

C  two values of one name in one block of a function
D  a member of a class declared twice, a function defined twice in a file or
   in two sources of one program, a class in two headers that one file
   includes
E  a call with a number of arguments that the function took before the
   change; a function that is gone; a variable whose declaration is gone
F  a function or class of ours, or an OCCT class, used without its header; a
   class declared ahead in another namespace than its own; an include that
   leads nowhere
G  a test's call of a helper that its program does not build: test-links.py's
   rule, read whole and on either side of a merge
R  a function beside a namespace of its name: a helper of a namespace without
   a name, called outside it, or one of the same namespace
S  `detail::f()` where f stands in the namespace around detail only
T  a macro given more arguments than it takes, as a comma inside braces parts
   them: CHECK(list == QJsonArray{a, b})
U  a raw string literal longer than MSVC takes; a warning shortly before
V  a call of a function of the same file with a number of arguments that no
   function of its name takes
W  a source of test_app that reaches the Rust bridge's headers, which that
   program does not have on its include path
X  a class of ours used in app/ where no included file has its name

Compiles nothing: cppmap.py reads what files declare, and what it cannot
follow is not told. README.md, "The slip checks", has what each finds, its
numbers on the bundles and which are switched on. Run with `python3 -I`.
"""

import collections
import fnmatch
import importlib.util
import os
import posixpath
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import cppmap  # noqa: E402
import lclib  # noqa: E402
import slipslib  # noqa: E402
import treelib  # noqa: E402
from cppmap import HEADERS, KEYWORDS, SOURCES  # noqa: E402
from rustmap import OPENING  # noqa: E402
from slipslib import Finding  # noqa: E402

CHECK = "cpp-slips"
CPP = SOURCES + HEADERS


def changed(sides, suffixes=CPP):
    return [name for name in sides.changed if name.endswith(suffixes) and "third_party/" not in name]


def old_files(sides, before):
    return [name for name in changed(sides) if before.tree.key(name)] + \
        [name for name in sides.gone if name.endswith(CPP)]


# ------------------------------------------------- C: one name, one block

NO_TYPE = KEYWORDS - set("auto bool char const constexpr double float int long short signed static unsigned volatile thread_local mutable".split())
START = re.compile(r"\s*(?:(?:static|const|constexpr|thread_local|mutable|volatile|inline)\s+)*")
TYPE = re.compile(r"(?:(?:unsigned|signed|long|short)\s+)*(?:::\s*)?[A-Za-z_]\w*(?:\s*::\s*\w+)*\s*")
DECLARED = re.compile(r"(?:const\b)?[\s*&]*([A-Za-z_]\w*)\s*(?=[=;({\[]|\Z)")
BINDING = re.compile(r"\s*(?:const\s+)?auto\s*[&\s]*\[([^\]]*)\]")
HEADED = re.compile(r"\s*(if(?:\s+constexpr)?|for|while|switch|catch)\s*\(")
SKIPPED = re.compile(r"\s*(?:else|do|try)\b|\s*case\b[^:;{}]*(?:::[^:;{}]*)*:(?!:)|\s*default\s*:|\s*[A-Za-z_]\w*\s*:(?!:)")


def declared(text, start, end):
    """[(name, index)] a statement declares."""
    bound = BINDING.match(text, start, end)
    if bound:
        return [(match.group(0), bound.start(1) + match.start()) for match in re.finditer(r"\w+", bound.group(1))]
    k = START.match(text, start, end).end()
    typed = TYPE.match(text, k, end)
    if not typed:
        return []
    word = re.match(r"(?:::\s*)?(\w+)", typed.group(0)).group(1)
    if word in NO_TYPE:
        return []
    k = typed.end()
    if text[k:k + 1] == "<":
        after = cppmap.angle(text, k, end)
        if after == k + 1:
            return []
        k = after
        more = re.compile(r"(?:\s*::\s*\w+)+").match(text, k, end)
        k = more.end() if more else k
    elif re.fullmatch(r"\w+\s*", typed.group(0)) and text[k:k + 1] in "=;({[":
        return []                   # an assignment or a call: one word alone
    found = DECLARED.match(text, k, end)
    if not found or found.group(1) in KEYWORDS:
        return []
    if text[found.end():found.end() + 2] == "==":
        return []
    return [(found.group(1), found.start(1))]


def statements(text, start, end, pair):
    """[(start, end)] of a block's statements at its own depth; what stands
    under an if or a for without braces is left out."""
    k = start
    while k < end:
        while k < end and text[k] in " \t\r\n;}":
            k += 1
        if k >= end:
            return
        headed = HEADED.match(text, k, end)
        if headed:
            k = pair.get(headed.end() - 1, end) + 1
            while k < end and text[k].isspace():
                k += 1
            if text[k:k + 1] == "{":
                k = pair.get(k, end) + 1
            elif not HEADED.match(text, k, end):
                k = finish(text, k, end, pair)
            continue
        skipped = SKIPPED.match(text, k, end)
        if skipped:
            k = skipped.end()
            if skipped.group(0).strip() == "else" and not re.compile(r"\s*(?:\{|if\b)").match(text, k, end):
                k = finish(text, k, end, pair)
            continue
        if text[k] == "{":
            k = pair.get(k, end) + 1
            continue
        stop = finish(text, k, end, pair)
        yield k, stop
        k = stop + 1


def finish(text, k, end, pair):
    """The index of a statement's `;`."""
    while k < end and text[k] != ";":
        k = pair.get(k, end) + 1 if text[k] in OPENING else k + 1
    return k


def one_block(world, files, want):
    out = []
    for path in files:
        file = world.file(path)
        if file is None:
            continue
        text, pair = file.text, file.pair
        classes = {body[0] for _, _, _, body in file.classes}
        for function in file.functions:
            if not function.body:
                continue
            start, end = function.body
            if not want(path, file.line(function.start), file.line(end), ()):
                continue
            opens = [start] + [match.start() for match in re.compile(r"\{").finditer(text, start + 1, end)]
            for open_ in opens:
                if open_ in classes or re.search(r"\b(?:struct|class|union|enum|switch)\b[^;{}()]*\Z", text[max(0, open_ - 200):open_]):
                    continue
                close = pair.get(open_, end)
                if text.find(";", open_, close) < 0 or \
                        not want(path, file.line(open_), file.line(close), ()):
                    continue
                seen = {}
                if open_ == start:
                    for part in function.parameters():
                        named = re.match(r".*[\w>*&]\s*[\s*&](\w+)\s*(?:=.*)?\Z", part, re.S)
                        if named and named.group(1) not in KEYWORDS:
                            seen[named.group(1)] = function.open
                for a, b in statements(text, open_ + 1, close, pair):
                    for name, at in declared(text, a, b):
                        if name == "_" or file.conditional(at):
                            continue
                        if name in seen:
                            what = "a parameter" if seen[name] == function.open else f"line {file.line(seen[name])}"
                            out.append(Finding([(path, file.line(at)), (path, file.line(seen[name]))],
                                               f"{function.name}() has a second {name} in one block (the first: {what})",
                                               (path, function.name, name)))
                        seen.setdefault(name, at)
    return out


def check_c(after, before, sides):
    return slipslib.new(one_block, after, before, sides, changed(sides))


# ------------------------------------------------------ D: defined twice

# Sources of which a build takes one.
ONE_OF = re.compile(r"(?i)platform/|mac|win|linux|stub|x11|wayland|metal|vulkan|cef|web|null|dummy|/main\.|fuzz|bench|tools/")


def program(path):
    """The program a source belongs to, as far as its folder tells it."""
    if ONE_OF.search(path) or not path.endswith(".cpp"):
        return None
    if path.startswith("app/tests/"):
        return "app/tests" if path.count("/") == 2 else None
    if path.startswith("app/"):
        return "app"
    if path.startswith("geometry/src/"):
        return "geometry/src"
    return None


def members_twice(world, files, want):
    out, fresh = [], {}
    for path in files:
        file = world.file(path)
        if file is None:
            continue
        for (owner, name), places in file.members.items():
            places = [at for at in places if not file.conditional(at)]
            if len(places) > 1 and any(want(path, file.line(at), file.line(at), ()) for at in places):
                out.append(Finding([(path, file.line(places[1])), (path, file.line(places[0]))],
                                   f"{owner[0]} has {name} twice (first at line {file.line(places[0])})",
                                   (path, owner[0], name)))
        seen = {}
        for function in file.functions:
            if function.cfg or function.template or function.name.startswith("operator") and not function.owner:
                continue
            kind = "member" if function.owner else "body" if function.body else None
            if kind is None:
                continue
            key = (kind, function.owner, function.space, function.name, function.signature())
            first = seen.setdefault(key, function)
            if first is not function and any(want(path, f.line(), f.line(), ()) for f in (first, function)):
                holder = function.owner[0] + "::" if function.owner else ""
                out.append(Finding([(path, function.line()), (path, first.line())],
                                   f"{holder}{function.name}() is {'declared' if function.owner else 'defined'} twice "
                                   f"(first at line {first.line()})", (path, holder, function.name, function.signature())))
        # In another source of the same program.
        for function in file.functions if program(path) else ():
            if in_program(function) and want(path, function.line(), function.line(), ()):
                fresh.setdefault(function.name, []).append((path, function))
    names = sorted(fresh)
    if names:
        for other in sorted(world.tree.files_with(["@d:" + name for name in names], (".cpp",))):
            mine = program(other)
            for function in world.file(other).functions if mine else ():
                for path, own in fresh.get(function.name, ()):
                    if path != other and program(path) == mine and in_program(function) and own.space == function.space \
                            and own.signature()[0] == function.signature()[0]:
                        out.append(Finding([(path, own.line()), (other, function.line())],
                                           f"{function.name}() is also defined in {other}:{function.line()}: one program has both",
                                           (tuple(sorted((path, other))), function.name)))
    return out


def class_twice(world, files, want):
    """A class two headers define in one namespace, where one file includes
    both: each is right alone."""
    homes, out = collections.defaultdict(dict), []
    index = world.tree.index(CPP)
    names = [name for name, count in index.named("@c:").items() if count > 1]
    for path, held in world.tree.files_with(["@c:" + name for name in names], HEADERS).items():
        for name in held if not path.startswith("third_party/") else ():
            homes[name[3:]][path] = None
    chosen = set(files)
    seen = [set(world.closure(path)[0]) for path in files if world.tree.key(path)]
    for name, paths in sorted(homes.items()):
        if len(paths) < 2 or len(paths) > 12 or \
                not (chosen & set(paths) or any(sum(path in sees_ for path in paths) > 1 for sees_ in seen)):
            continue
        made = []
        for path in sorted(paths):
            file = world.file(path)
            for space, other, start, body in file.classes:
                if other == name and not file.conditional(start) and "<" not in file.text[start:body[0]] \
                        and not any(b[0] < start < b[1] for _, _, _, b in file.classes) and holder(file, start, None) is None:
                    made.append((path, space, start))
        for k, (path, space, start) in enumerate(made):
            for path2, space2, start2 in made[:k]:
                if path == path2 or space != space2:
                    continue
                both = world.includers(path) & world.includers(path2)
                if not both or not (chosen & ({path, path2} | both)):
                    continue
                file, first = world.file(path), world.file(path2)
                sees = sorted(both, key=lambda x: (x not in chosen, x.count("/"), x))[0]
                out.append(Finding([(path, file.line(start)), (path2, first.line(start2))],
                                   f"{name} is defined here and in {path2}:{first.line(start2)}, and {sees} includes both",
                                   ("class", name, path, path2)))
    return out


def in_program(function):
    """Whether a function is defined for the whole program."""
    return bool(function.owner is None and function.body and not function.local and not function.cfg
                and not function.template and function.name != "main")


def check_d(after, before, sides):
    return slipslib.new(members_twice, after, before, sides, changed(sides)) + (
        slipslib.new(class_twice, after, before, sides, changed(sides)) if any(name.endswith(CPP) for name in sides.changed) else [])


# --------------------------------------------------------- E: changed calls

# Names other libraries' functions have too.
COMMON = set("""add append apply at back begin bind blockSignals cancel clear click clone close commit connect contains copy
count create cursor data deleteLater disconnect done draw emit empty enable end erase event exec execute exists fill filter find finish first
focus front get grab hide indexOf init insert install invoke isEmpty isNull isValid item items join key keys last left length
load lock log mid move moveTo name next node normalize notify open paint parent parse perform pop pos push push_back query read
rect refresh release remove render replace reserve reset resize restore right rotate rows run save scale select send set
setChecked setData setEnabled setIcon setItem setModel setName setObjectName setPos setRange setSelected setSize setState
setStyleSheet setText setTitle setToolTip setValue setVisible show size sort split start state status stop string swap take
tap text toString top toInt toDouble translate trigger type unlock update url value values view visible wait width write x y z
height angle axis center direction distance normal origin point points range transform check test curve edge face shape""".split())


def arguments(file, open_):
    close = file.pair.get(open_)
    if close is None:
        return None
    return len(cppmap.comma(file.text, open_ + 1, close, file.pair))


def declarations(world, paths):
    """{a function's name: {(its class or namespace's last, arity)}}."""
    out = {}
    for path in paths:
        file = world.file(path)
        for function in file.functions if file else ():
            holder = function.owner[0] if function.owner else (function.space or ("",))[-1]
            out.setdefault(function.name, set()).add((holder, function.arity()))
    return out


def fits(count, ranges):
    return any(low <= count and (high is None or count <= high) for low, high in ranges)


def check_e(after, before, sides):
    out = []
    olds = old_files(sides, before)
    was, now = declarations(before, olds), declarations(after, changed(sides))
    moved = {}
    for name, held in was.items():
        if name in KEYWORDS or name in COMMON or name.startswith(("operator", "~")) or len(name) < 4 or held <= now.get(name, set()):
            continue
        moved[name] = held
    where = collections.defaultdict(set)
    for path, held in after.tree.grep(r"\b%s\s*\(", moved, CPP, True).items() if moved else ():
        for name in held:
            where[name].add(path)
    for name, held in sorted(moved.items()):
        if len(where[name]) > 150:
            continue
        value = re.compile(r"\b%s\s*(?:=(?!=)|\{)|[\]>&*\w]\s+[&*]*%s\s*[,;)]|#\s*define\s+%s\b" % (name, name, name))
        # Only a line with nothing but a type before the name can declare it.
        head = re.compile(r"^[^\n;=(]*\b%s\s*\(" % name, re.M)
        made = {path: [function for function in after.file(path).functions if function.name == name]
                if head.search(after.tree.read(path)) else [] for path in where[name]}
        anywhere = any(made.values())
        for path in sorted(where[name]):
            if value.search(after.tree.read(path)):
                continue                        # a value of that name is called
            ours = set(after.closure(path)[0])
            seen = [function for other in ours & set(made) for function in made[other]]
            if anywhere and not seen:
                continue
            every = [function.arity() for function in seen]
            dropped = [arity for _, arity in held if arity not in every]
            if not dropped:
                continue
            file = after.file(path)
            own = {function.open for function in made[path]}
            for match in re.finditer(r"(?<![\w~])%s\s*\(" % name, file.text):
                if match.end() - 1 in own or declares(file, match):
                    continue
                count = arguments(file, match.end() - 1)
                if count is None:
                    continue
                line = file.line(match.start())
                if not every:
                    if after.tree.files_with(("@m:" + name,), (".rs",)) or after.tree.grep(r"\bdefine\s+%s\b", (name,), HEADERS):
                        break                   # the bridge has it
                    out.append(Finding([(path, line)], f"{name}() is called, and nothing of ours declares it any more", (path, name)))
                elif not fits(count, every) and fits(count, dropped):
                    if any(held_value(after.file(other), name) for other in sorted(ours)):
                        break                   # a class's std::function, say
                    first = seen[0]
                    takes = " or ".join(sorted({f"{low}" if low == high else f"{low} to {'any' if high is None else high}"
                                                for low, high in every}))
                    out.append(Finding([(path, line), (first.file.path, first.line())],
                                       f"{name}() is given {count}, as it took before, but takes {takes} "
                                       f"({first.file.path}:{first.line()})", (path, name, count)))
    return out + lost_values(after, before, sides)


def held_value(file, name):
    """Whether a file declares a value of that name."""
    return any(member == name for _, member in file.members)


def declares(file, match):
    """Whether `name(` is a declaration that the reader did not take for one."""
    before = file.text[max(0, match.start() - 80):match.start()]
    return bool(re.search(r"(?:^|[;{}]|\n)\s*(?:virtual |static |inline |const )*(?!return\b|else\b|throw\b|new\b|case\b)[\w:<>]+[\s*&]+(?:\w+::)*\Z", before))


USED = re.compile(r"(?<![\w.:~])(?<!->)\w+(?!\s*::)\b")


def lost_values(after, before, sides):
    """A variable whose declaration a function lost and that it still uses."""
    out = []
    for path in changed(sides):
        if not before.tree.key(path):
            continue
        file, was = after.file(path), before.file(path)

        def by_name(source):
            made, count = {}, collections.Counter()
            for function in source.functions:
                if function.body:
                    key = (function.space, function.name)
                    made[key + (count[key],)] = function
                    count[key] += 1
            return made
        old = by_name(was)
        for key, function in by_name(file).items():
            if key not in old:
                continue
            first = old[key]
            text = file.text[function.start:function.body[1]]
            before_ = was.text[first.start:first.body[1]]
            if text == before_:
                continue
            names = set()
            for open_ in [first.body[0]] + [m.start() for m in re.compile(r"\{").finditer(was.text, first.body[0] + 1, first.body[1])]:
                close = was.pair.get(open_, first.body[1])
                for a, b in statements(was.text, open_ + 1, close, was.pair):
                    names.update(name for name, _ in declared(was.text, a, b))
            words = set(re.findall(r"\w+", text))
            for name in sorted(names & words):
                uses = [use for use in (USED.match(text, at) for at in treelib.places(text, name)) if use]
                if not uses or any(is_declared(text, use) for use in uses):
                    continue
                if known_outside(after, path, file, function, name):
                    continue
                at = function.start + uses[0].start()
                out.append(Finding([(path, file.line(at)), (path, function.line())],
                                   f"{function.name}() uses {name}, whose declaration it has no more", (path, function.name, name)))
    return out


def is_declared(text, use):
    start = max(text.rfind(char, 0, use.start()) for char in ";{}") + 1
    if re.match(r"\s*(?:for\s*\(\s*)?(?!return\b|throw\b|delete\b|case\b|else\b)(?:const\s+|static\s+|unsigned\s+)*[\w:]+(?:<[^;]*?>)?[\s&*]+\w+\s*"
                r"(?:[=\[({][^;]*)?,[^;]*\Z", text[start:use.start()]) and re.search(r",\s*[&*]*\s*\Z", text[start:use.start()]):
        return True                 # `int a = 1, b;`
    if re.search(r"\(\s*[*&]\s*(?:const\s+)?\Z", text[start:use.start()]):
        return True                 # `int (*name[])()`
    before, after = text[max(0, use.start() - 160):use.start()], text[use.end():use.end() + 200]
    word = re.search(r"([\w>\]]+)\s*[&*]*\s*\Z", before)
    if re.search(r"[&*]\s*\Z", before) and re.search(r"[\w>]\s*[&*]+\s*\Z", before) and re.match(r"\s*[,)=;:({\[]", after):
        return True
    if word and before[word.end(1):].strip() == "" and before[word.end(1):] and \
            word.group(1).split(">")[-1] not in ("return", "else", "case", "throw", "delete", "co_return", "in", "goto", "not", "and", "or", "new"):
        return True
    return bool(re.search(r"\[[^\[\]();]*\Z", before) and re.match(r"[^\[\]();]*\]\s*[=:]", after)) or \
        bool(re.search(r"\[[^\[\]();]*\Z", before) and re.match(r"\s*=", after))


def family(files, name):
    """The names of a class and of the classes it is made from."""
    out, waiting = set(), [name]
    while waiting:
        current = waiting.pop()
        if current in out:
            continue
        out.add(current)
        for file in files:
            for _, made, start, body in file.classes:
                if made == current:
                    above = re.search(r"(?<!:):(?!:)(.*)", file.text[start:body[0]], re.S)
                    waiting += re.findall(r"(\w+)\s*(?:<[^{}]*>)?\s*(?:,|\Z)", above.group(1).strip()) if above else []
    return out


def known_outside(world, path, file, function, name):
    """Whether something outside the function may declare the name: its
    class or one above it, a namespace, a macro."""
    if any(other.name == name for other in file.functions):
        return True
    sources = [world.file(other) for other in world.closure(path)[0]]
    sources = [source for source in sources if source and name in source.words()]
    if not sources:
        return False
    kin = family([world.file(other) for other in world.closure(path)[0]], function.space[-1]) if function.space else set()
    pattern = re.compile(r"[\w>*&\]]\s*[\s*&]%s\s*(?:[=;({\[]|\Z)|\b%s\s*[,}=]" % (name, name))
    for source in sources:
        if re.search(r"#\s*define\s+%s\b" % name, source.raw) or any(
                member == name and owner[0] in kin for owner, member in source.members) or any(
                other.name == name and (other.owner is None or other.owner[0] in kin) for other in source.functions):
            return True
        for match in pattern.finditer(source.text):
            if source is file and function.start <= match.start() < function.body[1] or holder(source, match.start(), None):
                continue
            around = [made for _, made, start, body in source.classes if body[0] < match.start() < body[1]]
            if not around or around[-1] in kin:
                return True
    return False


def holder(file, at, but):
    """The function whose body or parameters an index is in."""
    for function in file.functions:
        if function is not but and function.start <= at < (function.body[1] if function.body else file.pair.get(function.open, function.open)):
            return function
    return None


# ------------------------------------------------------- F: a missing header

def usable(path):
    return path.endswith(SOURCES) and not path.startswith(("third_party/", "tools/"))


QUALIFIED = re.compile(r"(?<![\w.~])(?<!->)((?:\w+\s*::\s*)*)([A-Za-z_]\w*)\s*\(")


def without_header(world, files, want):
    out = []
    wanted, spots, having = {}, {}, {}
    for path in files:
        file = world.file(path)
        if file is None or not usable(path):
            continue
        ours, theirs, unknown = world.closure(path)
        own = {function.name for function in file.functions} | {name for _, name, _, _ in file.classes}
        known = set(ours[1:])
        for match in slipslib.matches(QUALIFIED, file.text, want.spans(path, file.text)):
            name = match.group(2)
            if name in KEYWORDS or name in own or len(name) < 4 or (path, name) in spots or name.startswith("Q_") or name.isupper() \
                    or re.match(r"q[A-Z]", name):       # qHash(): Qt has its own beside ours
                continue
            if makes(file.text, match.start()):
                continue                        # `Type name(…);`
            if name not in having:
                having[name] = world.tree.files_with((name,), CPP)
            if any(name in world.file(other).words() for other in having[name] if other in known):
                spots[(path, name)] = None
                continue
            spots[(path, name)] = (match, file)
            wanted.setdefault(name, set()).add(path)
        kernel_classes(world, file, theirs, unknown, want, out)
        halves(world, file, ours, want, out)
    names = sorted(wanted)
    makers = {}
    if names:
        part = set(names)
        for path in sorted(world.tree.files_with(["@h:" + name for name in names], HEADERS)):
            if path.startswith("third_party/"):
                continue
            for function in world.file(path).functions:
                if function.owner is None and function.name in part:
                    makers.setdefault(function.name, []).append(function)
    for name, paths in wanted.items():
        made = makers.get(name)
        if not made:
            continue
        for path in paths:
            match, file = spots[(path, name)]
            asked = re.findall(r"\w+", match.group(1))
            fit = [function for function in made if not asked or
                   list(function.space[len(function.space) - len(asked):]) == asked]
            if not fit or re.search(r"\b%s\s*(?:=(?!=)|\{)|[\]>&*\w]\s+[&*]*%s\s*[,;)]" % (name, name), file.text):
                continue
            if any(makes(file.text, at) for at in treelib.places(file.text, name)):
                continue                        # `Array<double> name(1, 5);`, called below
            if not asked and not near(file, match.start(), fit):
                continue
            function = fit[0]
            out.append(Finding([(path, file.line(match.start())), (function.file.path, function.line())],
                               f"{'::'.join(asked + [name])}() is called without {function.file.path}, which declares it",
                               (path, "function", name)))
    return out


def makes(text, at):
    """Whether a type stands before the name at an index."""
    before = text[max(0, at - 40):at]
    return bool(re.search(r"[\w>&*]\s+[&*]*\Z", before)) and \
        not re.search(r"\b(?:return|else|case|throw|co_return|and|or|not|do)\s+\Z|[&*=]\s+[&*]*\Z", before)


def near(file, at, made):
    """Whether an unqualified call stands where one of the functions is
    seen: in its namespace, or opened by a `using`."""
    spaces_ = {space for function in file.functions if function.body and function.start <= at < function.body[1]
               for space in function.space}
    return any(not function.space or function.space[-1] in spaces_ | file.usings() for function in made)


TAKES = re.compile(r"(?:BRepBuilderAPI_Make(?:Face|Wire|Solid|Shell)|\bAdd(?:Wire|Edge)?)\s*\(\s*\Z")


def kernel_classes(world, file, theirs, unknown, want, out):
    """An OCCT class used whole without its header."""
    if unknown:
        return
    table, text, path = cppmap.kernel(), file.text, file.path
    ours, _, _ = world.closure(path)
    told = set()

    def tell(at, name, why):
        if name in told or name in theirs or name not in table or not want(path, file.line(at), file.line(at), (name,)):
            return
        if any(name in {n for _, n, _, _ in world.file(other).classes} for other in ours):
            return
        told.add(name)
        out.append(Finding([(path, file.line(at))], f"{why} without <{name}.hxx>", (path, "class", name)))
    for match in re.finditer(r"(?<![\w:.])([A-Z][A-Za-z0-9]*_\w+|TopoDS|TopExp|TopTools|BRep|BRepTools|BRepLib|BRepGProp|ElCLib|ElSLib)"
                             r"(?=\s*(?:::|\(|\{|\s\w+\s*(?:[;({=]|\Z)))", text):
        name = match.group(1)
        if name in theirs or name not in table:
            continue
        before = text[max(0, match.start() - 12):match.start()]
        if re.search(r"\b(?:class|struct|enum)\s+\Z", before) or name.isupper():
            continue
        tell(match.start(), name, f"{name} is used")
    for match in re.finditer(r"\b([A-Z][A-Za-z0-9]*_\w+)\s*\(", text):
        row = table.get(match.group(1))
        if not row or not row[1]:
            continue
        close = file.pair.get(match.end() - 1)
        called = re.compile(r"\s*\.\s*(\w+)\s*\(\s*\)").match(text, close + 1) if close else None
        if called and called.group(1) in row[1]:
            given = row[1][called.group(1)]
            # A reference to it alone is no use: a wire given to a face's maker.
            if given.startswith("TopoDS_") and TAKES.search(text, max(0, match.start() - 60), match.start()):
                continue
            tell(match.start(), given, f"{match.group(1)}'s {called.group(1)}() gives a {given}, used here")


def halves(world, file, ours, want, out):
    """A class of ours used whole where only `class X;` is seen."""
    whole, ahead, members = set(), {}, {}
    for other in ours:
        source = world.file(other)
        whole |= {name for _, name, _, _ in source.classes}
        for _, name, at, _ in source.forwards:
            ahead.setdefault(name, (other, at))
        for name, held in source.holders().items():
            members.setdefault(name, set()).update(held)
    # `m_activity` of two classes may point to two others: which one the
    # text means is not told.
    owners = collections.Counter(member for held in members.values() for member in held)
    words = file.words()
    members = {name: {member for member in held & words if owners[member] == 1} for name, held in members.items()}
    half = [name for name in ahead if name not in whole and (name in words or members.get(name))]
    if not half:
        return
    homes = world.defined(half)
    text, path = file.text, file.path
    for name in half:
        if not homes[name] or any(home.endswith(SOURCES) for home, _ in homes[name]):
            continue
        used = re.search(r"(?<![\w:])%s\s*::\s*\w|\bnew\s+(?:\w+::)*%s\b|(?<![\w:<*&])%s\s*\(" % (name, name, name), text)
        if not used:
            holders = {match.group(1) for match in re.finditer(
                r"\b%s\s*(?:const\s*)?[*&]+\s*(?:const\s+)?(\w+)\s*[;,)={]" % name, text)} if name in words else set()
            holders = (holders | members.get(name, set())) - KEYWORDS
            if holders:
                used = re.search(r"(?<![\w.>])(?:%s)\s*->\s*\w" % "|".join(sorted(holders)), text)
        if not used:
            continue
        line = file.line(used.start())
        out.append(Finding([(path, line), (homes[name][0][0], 1)],
                           f"{name} is used, but only declared here: {homes[name][0][0]} is not included",
                           (path, "half", name)))


def ahead_elsewhere(world, files, want):
    """`class X;` in another namespace than the class's own."""
    out, asked = [], {}
    for path in files:
        file = world.file(path)
        if file is None:
            continue
        for space, name, at, owner in file.forwards:
            if owner is None and space and want(path, file.line(at), file.line(at), ()) and not file.conditional(at):
                asked.setdefault(name, []).append((path, space, at))
    if not asked:
        return out
    homes = world.defined(sorted(asked))
    for name, places in asked.items():
        for path, space, at in places:
            if any(other == space for _, other in homes[name]) or not homes[name]:
                continue
            home, other = homes[name][0]
            if home.endswith(SOURCES):
                continue
            out.append(Finding([(path, world.file(path).line(at)), (home, 1)],
                               f"class {name} is declared in {'::'.join(space)}, but {home} has it in "
                               f"{'::'.join(other) or 'no namespace'}", (path, "ahead", name)))
    return out


def include_nowhere(world, before, files, want):
    """A quoted include that nothing answers from the file's folder."""
    out = []
    roots = {}

    def roots_of(folder):
        """The folders that the sources of a folder, or of those above it,
        reach by their build's include folders, as the older side shows."""
        if folder not in roots:
            found = set()
            top = folder.split("/")[0] + "/"
            for path in before.tree.files:
                if posixpath.dirname(path) != folder or not path.endswith(CPP):
                    continue
                for _, quoted, _ in before.file(path).includes:
                    if quoted and not before.tree.key(posixpath.normpath(posixpath.join(folder, quoted))):
                        found |= {other[:-len(quoted)] for other in before.resolve(path, quoted) if other.endswith("/" + quoted)}
            roots[folder] = found | {top, top + "include/"}
        return roots[folder]
    for path in files:
        file = world.file(path)
        if file is None or path.startswith(("third_party/", "tools/")):
            continue
        for at, quoted, _ in file.includes:
            line = file.line(at)
            if not quoted or not want(path, line, line, ()) or file.conditional(at):
                continue
            folder = posixpath.dirname(path)
            if world.tree.key(posixpath.normpath(posixpath.join(folder, quoted))):
                continue
            made = [other for other in world.resolve(path, quoted) if other.endswith("/" + quoted.lstrip("./"))]
            if any(other[:-len(quoted)] in roots_of(folder) for other in made):
                continue
            # A library's public headers, which others of the program include so.
            if "/" in quoted and any(other[:-len(quoted)].endswith("include/") for other in made) and any(
                    user.startswith(folder.split("/")[0] + "/") for user in
                    before.tree.grep(r'#\s*include\s*"%s/', (quoted.split("/")[0],), CPP)):
                continue
            if not made and before.tree.grep(r'#\s*include\s*["<][^">]*\b%s\.\w+[">]', (re.findall(r"\w+", posixpath.basename(quoted))[0],), CPP):
                continue                        # a build writes it
            if not made and "/" in quoted:
                continue                        # another library's
            where = f"it is {made[0]}" if made else "no file has that name"
            out.append(Finding([(path, line)], f'#include "{quoted}" leads nowhere from here: {where}', (path, "include", quoted)))
    return out


def check_f(after, before, sides):
    files = changed(sides)
    return slipslib.new(without_header, after, before, sides, files) \
        + slipslib.new(ahead_elsewhere, after, before, sides, files) \
        + slipslib.new(lambda world, paths, want: include_nowhere(world, before, paths, want), after, before, sides, files)


# ------------------------------------------------ G: a helper not linked

class TreeFiles:
    """A tree's files for test-links.py."""

    def __init__(self, tree):
        self.tree = tree
        self.folders = {}

    def read(self, _, name):
        return self.tree.read(name) or ""

    def has(self, _, name):
        return self.tree.key(name) is not None

    def walk(self, _, folder, suffixes):
        key = (folder, suffixes)
        if key not in self.folders:
            self.folders[key] = sorted(name for name in self.tree.files if name.startswith(folder + "/") and name.endswith(suffixes))
        return self.folders[key]

    def defining(self, _, files, names):
        """Those of the files that may define a free function of a name:
        its line starts at the first column, as clang-format has it."""
        found = self.tree.files_with(["@d:" + name for name in names], (".cpp",)) if names else {}
        return [name for name in files if name in found]

    def matching(self, _, pattern):
        return sorted(name for name in self.tree.files if fnmatch.fnmatch(name, pattern) and name.count("/") == pattern.count("/"))


def linked():
    """test-links.py as a module."""
    if not LINKS:
        spec = importlib.util.spec_from_file_location("test_links", os.path.join(os.path.dirname(os.path.abspath(__file__)), "test-links.py"))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        LINKS.append(module)
    return LINKS[0]


LINKS = []


def not_linked(tree, files):
    """What test-links.py finds in some of a tree's sources, whole; all of
    a program's when `files` is None."""
    links, out = linked(), []
    links.FILES = TreeFiles(tree)
    for program_ in links.PROGRAMS:
        if not links.FILES.walk("", program_.local.rstrip("/"), links.SOURCE):
            continue
        sources = links.Sources("", program_)
        every = {path for paths in sources.targets.values() for path in paths if path.endswith(links.SOURCE)}
        chosen = {path for path in files if path in every}
        for path in files:
            chosen |= {source for source in sources.listed_by.get(path, ()) if source.endswith(links.SOURCE)}
        index, headers = links.Index("", program_), links.Headers("", program_)
        read = []
        for path in sorted(chosen):
            if tree.key(path):
                raw = tree.read(path)
                text = links.strip(raw)
                read.append((path, raw, text, links.counted_calls(text, None)))
        # Not those a source declares itself (each test's `check`): never told.
        called = {(path, call) for path, _, _, found in read for _, call, _, _ in found}
        own = tree.files_with({"@h:" + call for _, call in called}, CPP) if called else {}
        index.need({call for path, call in called if "@h:" + call not in own.get(path, ())})
        for path, raw, text, found in read:
            for line, message in links.check_file(program_, sources, index, headers, path, raw, text, found):
                out.append(Finding([(path, line)], message, (path, message)))
    return out


def check_g(after, before, sides):
    files = [name for name in sides.changed if name.endswith(CPP + (".cmake", "CMakeLists.txt"))]
    found = not_linked(after.tree, files)
    if not found:
        return []
    old = {finding.key for finding in not_linked(before.tree, sorted({f.places[0][0] for f in found}))}
    return [finding for finding in found if finding.key not in old]


# ------------------------------------- R: a function beside a namespace

def beside_namespace(world, files, want):
    """A function in a namespace that has a namespace of the function's name
    too. In one namespace the two are an error where they stand; a helper
    of a namespace without a name is one where it is called outside that."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None:
            continue
        helpers = {}
        for function in file.functions:
            if function.owner is None and not function.cfg:
                helpers.setdefault(function.name, []).append(function)
        ours = world.closure(path)[0]
        homes = collections.defaultdict(list)
        for other in ours:
            for name in helpers.keys() & world.glance(other).spaces:
                homes[name].append(other)
        for name, headers in sorted(homes.items()):
            for function in helpers[name]:
                space, hidden = file.around(function.open)
                if function.space != space:
                    continue                    # `cmd::run()`, defined from outside
                path_ = space + (name,)
                home = next((other for other in headers if any(made[:len(path_)] == path_ for made, _, _ in world.file(other).namespaces)), None)
                if home is None or not world.reaches(path, home):
                    continue
                at = called_outside(world, file, ours, name, space) if hidden else function.open
                if at is None:
                    continue
                line = world.file(home).line(next(body[0] for made, body, _ in world.file(home).namespaces if made[:len(path_)] == path_))
                what = f"calls {name}(), which may be the helper at line {function.line()} or the" if hidden else f"{name}() stands beside the"
                out.append(Finding([(path, file.line(at)), (home, line)],
                                   f"{what} namespace {'::'.join(path_)} ({home}:{line}): give the function a name of its own",
                                   (path, "beside", name)))
                break
    return out


def called_outside(world, file, ours, name, space):
    """The first call of a hidden helper from its namespace's open part."""
    for match in re.finditer(r"(?<![\w.:~])(?<!->)%s\s*\(" % name, file.text):
        if file.around(match.start()) != (space, False) or file.conditional(match.start()):
            continue
        function = holder(file, match.start(), None)
        if function is None or not function.body or function.open == match.end() - 1:
            continue
        before = file.text[function.start:match.start()]
        if re.search(r"[\w>*&\]]\s*[\s*&]%s\s*[=;{,)\[:]|\[[^\]]*\b%s\b[^\]]*\]\s*[=:]" % (name, name), before):
            continue                            # a value of the function's own
        class_ = function.owner[0] if function.owner else function.space[-1] if len(function.space) > len(space) else None
        if class_:
            sources = [world.file(other) for other in ours]
            kin = family(sources, class_)
            if any(member == name and owner[0] in kin for source in sources for owner, member in source.members) or any(
                    other.name == name and (other.owner[0] if other.owner else (other.space or ("",))[-1]) in kin
                    for source in sources for other in source.functions):
                continue                        # the class's own
        return match.start()
    return None


def check_r(after, before, sides):
    files = changed(sides)
    fresh = collections.defaultdict(set)        # a namespace's name: the headers that brought it
    for path in files:
        for name in after.glance(path).spaces - (before.glance(path).spaces if before.tree.key(path) else set()):
            fresh[name].add(path)
    more = after.tree.files_with(["@h:" + name for name in fresh], CPP) if fresh else {}
    known = set(files)
    files = files + sorted(path for path, held in more.items() if path not in known and "third_party/" not in path and any(
        not fresh[mark[3:]].isdisjoint(after.closure(path)[0]) for mark in held))
    return slipslib.new(beside_namespace, after, before, sides, files)


# ----------------------------------- S: sought in the wrong namespace

# From its `::` on, which a search finds quickly; what stands before is read then.
SPACED = re.compile(r"::\s*([A-Za-z_]\w*)\s*\(")
SPACES = re.compile(r"(?<![\w.~>])(?:\w+\s*::\s*)*\w+\s*\Z")


def wrong_space(world, files, want):
    """`detail::f()` where detail has no f and a namespace around it has."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None:
            continue
        ours = world.closure(path)[0]
        spaces_ = set().union(*(world.glance(other).spaces for other in ours))
        told = set()
        for match in slipslib.matches(SPACED, file.text, want.spans(path, file.text)):
            name, line = match.group(1), file.text.rfind("\n", 0, match.start()) + 1
            before = SPACES.search(file.text, line, match.start())
            asked = tuple(re.findall(r"\w+", before.group(0))) if before else ()
            if not asked or (asked, name) in told or asked[-1] not in spaces_ or asked[0] not in spaces_ or name in KEYWORDS:
                continue
            if makes(file.text, before.start()):
                continue                        # a definition
            told.add((asked, name))
            found = outer_only(world, path, file, ours, before.start(), asked, name)
            if found:
                home, line, space, inner = found
                out.append(Finding([(path, file.line(match.start())), (home, line)],
                                   f"{'::'.join(asked + (name,))}() is called, but {name}() stands in "
                                   f"{'::'.join(space) or 'no namespace'} ({home}:{line}), not in {'::'.join(inner)}",
                                   (path, "space", asked, name)))
    return out


def outer_only(world, path, file, ours, at, asked, name):
    """(file, line, its namespace, the one named) of a function that a
    qualified call does not reach, None when the text does not tell so."""
    if any(asked[0] in world.glance(other).aliases for other in ours):
        return None
    having = world.tree.files_with((name,), CPP)
    having = [other for other in ours if other in having]
    if any(name in world.glance(other).macros for other in having):
        return None
    made = [function for other in having for function in world.file(other).functions if function.name == name and function.owner is None]
    if not made or any(function.space[k:k + len(asked)] == asked for function in made for k in range(len(function.space))):
        return None                             # nearly every call ends here
    # The files that have the namespaces named.
    mine = [world.file(other) for other in ours if not world.glance(other).spaces.isdisjoint(asked)]
    known = {made[:k] for source in mine for made, _, _ in source.namespaces for k in range(1, len(made) + 1)}
    if any(made == asked[0] or made == asked[-1] for source in mine for _, made, _, _ in source.classes):
        return None
    if file.text[:at].rstrip().endswith("::"):
        bases = [()]
    else:
        stands, _ = file.around(at)
        bases = [stands[:k] for k in range(len(stands), -1, -1)]
        bases += [tuple(opened.split("::")) for opened in re.findall(r"\busing\s+namespace\s+(\w+(?:::\w+)*)\s*;", file.text)]
    base = next((base for base in bases if base + asked[:1] in known), None)
    if base is None or base + asked not in known:
        return None
    inner = base + asked
    outer = next((function for function in made if function.space == inner[:len(function.space)]), None)
    if outer is None or any(function.space[:len(inner)] == inner for function in made):
        return None
    for source in mine:                         # what may bring the name into it
        for made, body, _ in source.namespaces:
            if made[:len(inner)] == inner and re.search(
                    r"\busing\s+(?:namespace\b|[^;]*\b%s\b)|\b(?:struct|class|enum)\s+%s\b|[\w>*&\]]\s*[\s*&]%s\s*[={;]" % (name, name, name),
                    source.text[body[0]:body[1]]):
                return None
    if any((quoted or angled).endswith(".rs.h") for other in ours for _, quoted, angled in world.includes(other)) and \
            world.tree.files_with(("@m:" + name,), (".rs",)):
        return None                             # the bridge may have it
    return outer.file.path, outer.line(), outer.space, inner


def free_functions(world, paths):
    """{(its namespace, a free function's name)}"""
    return {(function.space, function.name) for path in paths for function in world.file(path).functions if function.owner is None}


def check_s(after, before, sides):
    files = changed(sides)
    left = free_functions(before, old_files(sides, before)) - free_functions(after, files)
    left = {name for space, name in left if len(space) > 1 and name not in KEYWORDS}
    users = after.tree.grep(r"::\s*%s\s*\(", left, CPP) if left else {}
    users = sorted(path for path in users if "third_party/" not in path)
    found = slipslib.new(wrong_space, after, before, sides, files)
    told = {finding.key for finding in found}
    return found + [finding for finding in slipslib.new(wrong_space, after, before, sides, users, left) if finding.key not in told]


# ---------------------------------------- T: a macro given too many

PARTS = re.compile(r"[(),]")


def macro_arguments(text, open_):
    """(how many arguments the preprocessor sees, the index of the closing
    parenthesis): only parentheses keep a comma, not braces, < > or [ ]."""
    depth, count = 0, 1
    for match in PARTS.finditer(text, open_):
        char = match.group(0)
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
            if not depth:
                return count, match.start()
        elif depth == 1:
            count += 1
    return 0, len(text)


def parted_arguments(world, files, want):
    out = []
    for path in files:
        file = world.file(path)
        if file is None:
            continue
        own, takes = world.glance(path).macros, collections.defaultdict(list)
        for name, made in own.items():
            takes[name] = [count for _, count in made]
        for other in world.closure(path)[0][1:]:
            for name, made in world.glance(other).macros.items():
                if name not in own:
                    takes[name] += [count for _, count in made]
        names = {name: max(counts) for name, counts in takes.items() if None not in counts and max(counts) and name in file.words()}
        if not names:
            continue
        for match in re.finditer(r"\b(%s)\s*\(" % "|".join(sorted(names)), file.text):
            name = match.group(1)
            count, close = macro_arguments(file.text, match.end() - 1)
            if count <= names[name] or own.get(name) and match.start() < own[name][0][0]:
                continue
            since = max((at for at, _ in own.get(name, ()) if at < match.start()), default=0)
            if re.compile(r"^[ \t]*#[ \t]*undef[ \t]+%s\b" % name, re.M).search(file.raw, since, match.start()) or \
                    re.compile(r"^[ \t]*#", re.M).search(file.raw, match.end(), close):
                continue
            given = re.sub(r"\s+", " ", file.raw[match.end():close])
            plural = "" if names[name] == 1 else "s"
            out.append(Finding([(path, file.line(match.start()))],
                               f"{name} takes {names[name]} argument{plural} and is given {count}: only parentheses keep a comma together "
                               "for a macro, braces do not; put them round the value with the comma", (path, "macro", name, given)))
    return out


def check_t(after, before, sides):
    return slipslib.new(parted_arguments, after, before, sides, changed(sides))


# ------------------------------------------------ U: a raw string too long

# MSVC's limit of one literal before it joins it to the next (C2026), in
# bytes; a wide one counts two a character. From WARN on it is a warning.
LONGEST, WARN = 16380, 16000
RAW = re.compile(r'R"([^(\s"\\]{0,16})\(')


def long_strings(world, files, want):
    out = []
    for path in files:
        raw = world.tree.read(path) if world.tree.key(path) else None
        if raw is None or len(raw) < WARN // 4 or 'R"' not in raw:
            continue
        for match in RAW.finditer(raw):
            text = raw[match.end():raw.find(f'){match.group(1)}"', match.end())]
            if len(text) < WARN // 4:
                continue
            wide = raw[match.start() - 1:match.start()] in ("u", "U", "L")
            size = len(text.encode("utf-16-le" if wide else "utf-8", "replace"))
            if size < WARN or not any(piece.start() == match.start() for piece in cppmap.STRIP.finditer(raw)):
                continue                        # short, or in a comment
            line = raw.count("\n", 0, match.start()) + 1
            over = size > LONGEST
            told = f"a raw string literal of {size} bytes: MSVC takes at most {LONGEST}; " + (
                "part it into two literals side by side" if over else "part it before it grows on")
            out.append(Finding([(path, line)], told, (path, "raw", over, text[:80]), not over))
    return out


def check_u(after, before, sides):
    return slipslib.new(long_strings, after, before, sides, changed(sides))


# ------------------------------- V: a call that no longer fits in its file

CALL = re.compile(r"(?<![\w.:~])(?<!->)([A-Za-z_]\w*)\s*\(")


def altered(after, before, path):
    """The names of a file's functions that took other numbers of
    arguments on the older side, or were not there; None for a new file."""
    if not before.tree.key(path):
        return None
    was, now = (collections.defaultdict(set), collections.defaultdict(set))
    for world, held in ((before, was), (after, now)):
        for function in world.file(path).functions:
            held[function.name].add(function.arity())
    return {name for name, arities in now.items() if arities != was.get(name)}


def calls(file, added, names):
    """The calls that a change can have broken: those of some names, and
    those in the statements of the lines it added; every one of a new file."""
    text = file.text
    if added is None or names is None:
        yield from CALL.finditer(text)
        return
    for name in sorted(names & file.words()):
        for at in treelib.places(text, name):
            match = CALL.match(text, at)
            if match:
                yield match
    end = 0
    for number in sorted(added):
        start, stop = file.span(number)
        if stop <= end:
            continue
        start = max(end, start - 2000, *(text.rfind(char, 0, start) + 1 for char in ";{}"))
        end = stop
        for match in CALL.finditer(text, start, stop):
            if match.group(1) not in names:
                yield match


def misfits(world, files, want, looked=lambda file: CALL.finditer(file.text)):
    """A call of a free function of the same file with a number of
    arguments that no function of the name takes, there or in what the file
    includes."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None:
            continue
        made, opens = collections.defaultdict(list), set()
        for function in file.functions:
            opens.add(function.open)
            made[function.name].append(function)
        free = {name for name, held in made.items() if name not in KEYWORDS and all(f.owner is None for f in held)
                and not any(f.cfg for f in held)}
        fit = {}
        for match in looked(file):
            name = match.group(1)
            if name not in free or match.end() - 1 in opens or name in fit and fit[name] is None:
                continue
            count = arguments(file, match.end() - 1)
            if name not in fit:
                fit[name] = [function.arity() for function in made[name]]
            if count is None or fits(count, fit[name]):
                continue
            if declares(file, match) or makes(file.text, match.start()) or file.conditional(match.start()) or \
                    (name in COMMON or name == "tr") and holder(file, match.start(), None):
                continue                        # tr() in a class of Qt's is the class's
            seen = every_of(world, path, file, name)
            fit[name] = seen
            if seen is None or fits(count, seen):
                continue
            first = made[name][0]
            takes = " or ".join(sorted({f"{low}" if low == high else f"{low} to {'any' if high is None else high}" for low, high in seen}))
            out.append(Finding([(path, file.line(match.start())), (path, first.line())],
                               f"{name}() is given {count}, but takes {takes} (line {first.line()})", (path, name, count)))
    return out


def is_value(text, name):
    """Whether a text declares or sets a value of a name anywhere."""
    for at in treelib.places(text, name):
        before, after = text[max(0, at - 80):at], text[at + len(name):at + len(name) + 80].lstrip()
        if re.match(r"=(?!=)|\{", after) or \
                after[:1] in (",", ";", ")") and re.search(r"[\]>&*\w]\s+[&*]*\Z|[\]>\w]\s*[&*]+\s*\Z", before) or \
                re.search(r"\[[^\]\n]*\Z", before) and re.match(r"[^\]\n]*\]\s*[=:]", after):
            return True
    return False


def every_of(world, path, file, name):
    """The arities of all functions of a name that a file sees; None when
    something else may be called by it: a value, a class, a macro."""
    if is_value(file.text, name):
        return None
    out = []
    for other in world.closure(path)[0]:
        source = world.file(other)
        if name not in source.words():
            continue
        if name in world.glance(other).macros or held_value(source, name) or any(made == name for _, made, _, _ in source.classes) or \
                re.search(r"#\s*define\s+%s\b" % name, source.raw) or re.search(r"\busing\b[^;]*\b%s\s*;" % name, source.text):
            return None
        out += [function.arity() for function in source.functions if function.name == name]
    return out


def check_v(after, before, sides):
    def read(world, files, want):
        if world is before:
            return misfits(world, files, want)
        return misfits(world, files, want, lambda file: calls(file, sides.lines(file.path)[0], altered(after, before, file.path)))
    return slipslib.new(read, after, before, sides, changed(sides))


# ------------------------------------- W: the bridge's headers in test_app

UNIT_LISTS = ("app/CMakeLists.txt", "app/tests/unit/")
UNIT_SOURCES = re.compile(r"\b(?:qt_add_executable|add_executable|target_sources)\s*\(\s*test_app\b([^()]*)\)")


def unit_lists(tree):
    return [path for path in tree.files if path == UNIT_LISTS[0] or path.startswith(UNIT_LISTS[1]) and path.endswith(".cmake")]


def unit_sources(tree, lists):
    """The sources that some CMake files give test_app."""
    out = set()
    for path in lists:
        text = re.sub(r"#[^\n]*", "", tree.read(path) or "")
        for match in UNIT_SOURCES.finditer(text):
            out.update("app/" + word for word in match.group(1).split() if word.endswith(SOURCES) and "$" not in word)
    return {posixpath.normpath(path) for path in out}


def bridge_chain(world, path, made):
    """[(file, index of the include it goes on by)] from a file to a header
    of the bridge, None when it reaches none. test_app looks beside the file
    and in app/; an include under an #if is not followed."""
    if path in made:
        return made[path]
    made[path] = None                           # a circle
    for at, quoted, angled in world.includes(path):
        name = quoted or angled
        bridge = name == "rust/cxx.h" or name.endswith(".rs.h")
        if bridge:
            chain = []
        else:
            beside = posixpath.normpath(posixpath.join(posixpath.dirname(path), name))
            other = next((other for other in (beside, posixpath.normpath("app/" + name)) if world.tree.key(other)), None)
            chain = bridge_chain(world, other, made) if other else None
        if chain is not None and not world.file(path).conditional(at):
            made[path] = [(path, at)] + chain
            break
    return made[path]


def reaches_bridge(world, files, want):
    """`files`: sources of test_app; what brought the slip may be a header
    or a list, so every place counts."""
    out, made = [], {}
    for path in files:
        chain = bridge_chain(world, path, made) if world.tree.key(path) else None
        if not chain:
            continue
        last, at = chain[-1]
        name = next(quoted or angled for start, quoted, angled in world.includes(last) if start == at)
        way = " > ".join([other[4:] if other.startswith("app/") else other for other, _ in chain[1:]] + [name])
        out.append(Finding([(path, world.file(path).line(chain[0][1])), (last, world.file(last).line(at))],
                           f"test_app has no bridge, and this source of it reaches {way}", (path, "bridge")))
    return out


def check_w(after, before, sides):
    """Only a file with a new include, or a source new to the program, can
    have opened a way to the bridge."""
    lists = [path for path in unit_lists(after.tree) if after.tree.key(path) != before.tree.key(path)]
    listed = unit_sources(after.tree, lists)
    made, ways = {}, []
    for path in changed(sides):
        if path.startswith("app/") and {row[1:] for row in after.includes(path)} - {row[1:] for row in before.includes(path)} \
                and bridge_chain(after, path, made):
            ways.append(path)
    if ways:
        listed |= unit_sources(after.tree, unit_lists(after.tree)) & set().union(*(after.includers(path) for path in ways))
    if not listed:
        return []
    was = unit_sources(before.tree, unit_lists(before.tree))
    found = reaches_bridge(after, sorted(listed), slipslib.everything)
    old = {finding.key for finding in reaches_bridge(before, sorted({f.places[0][0] for f in found} & was), slipslib.everything)} if found else ()
    return [finding for finding in found if finding.key not in old]


# ------------------------------------------ X: a class without its header

CLASS_NAME = re.compile(r"(?<![\w:.>])([A-Z][a-z]\w{3,})(?=\s*(?:::\s*\w|[&*]|\s\w+\s*[;({=,)]|>))")


def without_class(world, files, want):
    """A class of ours that a file of app/ names while nothing it includes
    has the name at all. Where only `class X;` is seen, F tells."""
    spots = {}
    for path in files:
        file = world.file(path)
        if file is None or not path.startswith("app/"):
            continue
        own = {name for _, name, _, _ in file.classes} | {name for _, name, _, _ in file.forwards}
        for match in slipslib.matches(CLASS_NAME, file.text, want.spans(path, file.text)):
            name, at = match.group(1), match.start()
            if name not in own and (path, name) not in spots and not file.conditional(at) and \
                    want(path, file.line(at), file.line(at), (name,)):
                spots[(path, name)] = at
    if not spots:
        return []
    ours = world.tree.files_with(sorted({"@c:" + name for _, name in spots}), HEADERS + SOURCES)
    ours = {mark[3:] for held in ours.values() for mark in held}
    having = collections.defaultdict(set)
    for path, held in world.tree.files_with(sorted(ours), CPP + (".inc", ".ipp")).items() if ours else ():
        for name in held:
            having[name].add(path)
    out = []
    for (path, name), at in spots.items():
        if name not in ours:
            continue
        included = world.closure(path)[0][1:]
        if any(name in world.file(other).words() for other in having[name].intersection(included)):
            continue
        homes = world.defined([name])[name]
        if not homes or any(not whole_class(world, home, name) for home, _ in homes):
            continue
        # The bridge's own headers bring classes of core/ along.
        if any(not home.startswith("app/") for home, _ in homes) and any(
                (quoted or angled).endswith(".rs.h") for other in [path] + included for _, quoted, angled in world.includes(other)):
            continue
        file = world.file(path)
        if re.search(r"\b(?:class|struct|enum|using|typedef|typename|namespace)\s+(?:class\s+)?%s\b|#\s*define\s+%s\b" % (name, name), file.raw):
            continue
        out.append(Finding([(path, file.line(at)), (homes[0][0], 1)],
                           f"{name} is used without {homes[0][0]}, which defines it", (path, "class", name)))
    return out


def whole_class(world, home, name):
    """Whether a header of the app or of its libraries defines a class
    outside every other: a nested one is seen without its name's header."""
    if not home.startswith(("app/", "geometry/", "core/")) or home.endswith(SOURCES):
        return False
    file = world.file(home)
    return not re.search(r"\w::%s\b" % name, file.text) and not any(
        body[0] < start < body[1] for _, _, _, body in file.classes for _, other, start, _ in file.classes if other == name)


def check_x(after, before, sides):
    return slipslib.new(without_class, after, before, sides, changed(sides))


CHECKS = {
    "C": ("one name for two values of a block", check_c),
    "D": ("definitions twice", check_d),
    "E": ("calls in the old way", check_e),
    "F": ("names without their header", check_f),
    "G": ("test helpers that are not linked", check_g),
    "R": ("a function beside a namespace of its name", check_r),
    "S": ("a function sought in the wrong namespace", check_s),
    "T": ("macros given too many arguments", check_t),
    "U": ("raw strings too long for MSVC", check_u),
    "V": ("calls in a file that no longer fit", check_v),
    "W": ("the bridge's headers in test_app", check_w),
    "X": ("classes without their header", check_x),
}
# (on a branch, on a merged tree): README.md has the numbers.
ENABLED = {letter: (True, True) for letter in CHECKS}


def worlds(sides):
    return cppmap.World(sides.after), cppmap.World(sides.before)


if __name__ == "__main__":
    lclib.run(CHECK, lambda: slipslib.main(CHECK, CHECKS, ENABLED, __doc__.split("\n")[0], worlds))
