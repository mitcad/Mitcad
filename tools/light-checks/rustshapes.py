# SPDX-License-Identifier: MIT
"""Rust read in the shape it had before a change elsewhere (mitcad#6881): the
checks M, N and O of rust-slips.py.

M  a field read at the place it had before it moved into another struct
   (`output.measured`, now `output.extras.measured`)
N  a tuple whose number of values changed, taken apart or made in its old
   form (`|(on, threaded)|` over a `Vec<(Body, Face, Feature)>`)
O  a `#[path]` line without its `mod`, or whose file is not there

M and N compare declarations over a longer way than a branch's own change:
on a branch also those that the target (--base) has changed since the branch
was cut, on a merged tree those since the oldest of its branches was cut. A
branch that reads the old shape compiles alone and stops the bundle.

The declarations come from expressions over the raw text, which is laid out
by cargo fmt: a struct's fields a line each, its closing brace on a line of
its own.
"""

import posixpath
import re

import rustmap
import treelib
from rustmap import split
from slipslib import Finding

RUST = (".rs",)
VIS = r"(?:pub(?:\([^)\n]*\))?[ ]+)?"
STRUCT = re.compile(r"struct (\w+)[^;({]*\{[ \t]*\n")
BEFORE_STRUCT = re.compile(r"[ \t]*%s" % VIS)
FIELD = re.compile(r"^[ \t]+%s(?:r#)?(\w+):[ \n]" % VIS, re.M)
NO_CODE = re.compile(r"^[ \t]*(?://[^\n]*|#\[[^\n]*\])\n", re.M)
# A return type that is a tuple or holds one: to its first value.
RETURNS = re.compile(r"->\s*(?=(?:[\w:]+\s*<\s*|&\s*(?:'\w+\s+)?(?:mut\s+)?|\[)*\((?!\)))")
TO_BODY = re.compile(r"(?:[^{;w]|w(?!here\b))*")
FUNCTION = re.compile(r"\bfn (\w+)")
# A type that holds one value, or many, of the type in its brackets.
ONE = ("Option", "Result", "Box", "Arc", "Rc", "Cow")
MANY = ("Vec", "VecDeque", "HashSet", "BTreeSet", "IndexSet", "BinaryHeap", "SmallVec")


# -------------------------------------------------- what is declared

def structs(text):
    """[(struct, {field: its type})] of a source."""
    out = []
    for match in STRUCT.finditer(text):
        line = text.rfind("\n", 0, match.start()) + 1
        if not BEFORE_STRUCT.fullmatch(text, line, match.start()):
            continue
        indent = re.compile(r"[ \t]*").match(text, line).group(0)
        end = text.find("\n" + indent + "}", match.end() - 1)
        body = NO_CODE.sub("", text[match.end():end + 1])
        found = list(FIELD.finditer(body))
        ends = [other.start() for other in found[1:]] + [len(body)]
        out.append((match.group(1), {field.group(1): re.sub(r"\s+", " ", body[field.end():stop]).strip().rstrip(",")
                                     for field, stop in zip(found, ends)}))
    return out


def returned(text):
    """[(function, its return type)] of those that give a tuple, or
    something that holds one."""
    out = []
    for match in RETURNS.finditer(text):
        start = text.rfind("fn ", 0, match.start())
        named = FUNCTION.match(text, start) if start >= 0 else None
        head = text[named.end():match.start()] if named else ""
        # Its own type, not that of a function it takes.
        if head.rstrip().endswith(")") and head.count("(") == head.count(")") and \
                head.count("<") == head.count(">") - head.count("->"):
            type_ = TO_BODY.match(text, match.end()).group(0)
            out.append((named.group(1), re.sub(r"\s+", " ", type_).strip().rstrip(",")))
    return out


def tuple_of(type_):
    """(whether there are many, the number of values) of the tuple that a
    type holds; None for another type."""
    many = False
    while True:
        type_ = re.sub(r"^(?:&\s*(?:'\w+\s+)?(?:mut\s+)?|\w+::(?=\w))+", "", type_.strip())
        held = re.match(r"(\w+)\s*<", type_)
        if held and held.group(1) in ONE + MANY and type_.endswith(">"):
            many = many or held.group(1) in MANY
            inside = type_[held.end():-1]
            type_ = inside[slice(*split(inside, 0, len(inside), rustmap.brackets(inside))[0])] if inside.strip() else ""
        elif type_.startswith("[") and type_.endswith("]"):
            many, type_ = True, type_[1:-1].split(";")[0]
        else:
            break
    pair = rustmap.brackets(type_)
    if not type_.startswith("(") or pair.get(0) != len(type_) - 1:
        return None
    count = len(split(type_, 1, len(type_) - 1, pair))
    return (many, count) if count > 1 else None


class Shapes:
    """The structs and the tuples that functions return in one tree's texts
    that another tree has not."""

    def __init__(self, tree, other):
        theirs = set(other.files.values())
        names = [name for name, key in tree.files.items() if name.endswith(".rs") and key not in theirs
                 and "third_party/" not in name]
        self.fields, self.gives = {}, {}
        for _, text in tree.each(names):
            for struct, fields in structs(text):
                self.fields.setdefault(struct, []).append(fields)
            for name, type_ in returned(text):
                shape = tuple_of(type_)
                if shape:
                    self.gives.setdefault(name, set()).add(shape)


class Shift:
    """What changed from one tree to a newer one. `own`: whether the change
    is the branch's or the bundle's own, so that each of its places counts,
    and not only the lines it brought."""

    def __init__(self, old, new):
        self.new = new
        was, now = Shapes(old, new), Shapes(new, old)
        self.moved = {}                 # field -> [(struct, via, the new struct)]
        self.counts = {}                # field or function -> (whether a function, (many, count) before)
        for struct, made in was.fields.items():
            later = now.fields.get(struct)
            if not later:
                continue
            for name in set().union(*made):
                if any(name in fields for fields in later):
                    continue
                for other, others in now.fields.items():
                    if not any(name in fields for fields in others) or \
                            any(name in fields for fields in was.fields.get(other, ())):
                        continue
                    via = sorted({field for fields in later for field, type_ in fields.items()
                                  if re.search(r"\b%s\b" % other, type_)})
                    if via:
                        self.moved.setdefault(name, []).append((struct, via, other))
            for fields in made:
                for name, type_ in fields.items():
                    before = tuple_of(type_) if "(" in type_ else None
                    after = {tuple_of(more[name]) for more in later if name in more} if before else set()
                    if before and after and None not in after and before not in after:
                        self.counts[name] = (False, before)
        for name, shapes in was.gives.items():
            after = now.gives.get(name)
            if after and not shapes & after and len(shapes) == 1:
                self.counts.setdefault(name, (True, next(iter(shapes))))


def shifts(sides):
    """[(Shift, whether it is the change's own)]."""
    if not hasattr(sides, "shifts_"):
        sides.shifts_ = [(Shift(old, new), own) for old, new, own in sides.ways()]
    return sides.shifts_


# ------------------------------------------------ the places that read it

def parsed(tree, path):
    return treelib.keep("rust", (path, tree.key(path)), lambda: rustmap.File(path, tree.read(path)))


def declared(tree, name):
    """[(struct, {field: type})] of every struct of a tree with a field of
    the name."""
    out = []
    for path in tree.files_with((name,), RUST):
        if name + ":" in tree.read(path):
            out += [(struct, fields) for struct, fields in structs(tree.read(path)) if name in fields]
    return out


def around(file, at):
    """The innermost function around an index."""
    best = None
    for item in file.functions():
        if item.body and item.body[0] < at < item.body[1] and (best is None or item.body[0] > best.body[0]):
            best = item
    return best


def counts(sides, path, line, every, own):
    """Whether a line can be a slip: one the change brought, or any
    (`every`) when the declaration is the change's own. When it is the
    target's (not `own`), a line that the branch only moved from a file it
    took away is none: the merge brings the target's text of it."""
    if every:
        return True
    added, _ = sides.lines(path)
    if added is not None and line not in added:
        return False
    if own:
        return True
    if not hasattr(sides, "taken_away_"):
        sides.taken_away_ = {text.strip() for name in sides.gone if name.endswith(".rs")
                             for text in sides.before.read(name).split("\n")}
    lines = treelib.keep("lines", (path, sides.after.key(path)), lambda: sides.after.read(path).split("\n"))
    return 0 < line <= len(lines) and lines[line - 1].strip() not in sides.taken_away_


def readers(sides, names):
    """(a name, whether every line can be a slip) -> the files to read: the
    changed ones, or all that have the name."""
    held = {}
    for path, found in sides.after.files_with(names, RUST).items():
        for name in found:
            held.setdefault(name, []).append(path)
    changed = set(sides.changed)
    return lambda name, every: sorted(path for path in held.get(name, ()) if every or path in changed)


# What stands before `.field`: the names to its value, and the value's own.
VALUE = re.compile(r"(?<![\w.])((?:\w+\s*\.\s*)*)(\w+)\s*\.\s*$")


def reads(sides, path, name, every, own):
    """The indexes where a name is read as a field, on the lines that
    count."""
    raw, out = sides.after.read(path), []
    for at in treelib.places(raw, name):
        before = raw[max(0, at - 200):at]
        if before.rstrip()[-1:] == "." and counts(sides, path, treelib.line_at(raw, at), every, own) and \
                not re.compile(r"\s*\(").match(raw, at + len(name)):
            out.append(at)
    return out


def moved_reads(sides):
    """M."""
    out, told = [], set()
    for shift, own in shifts(sides):
        every = readers(sides, shift.moved)
        for name in sorted(shift.moved):
            had, others = before_has(sides, shift, name), None
            for path in every(name, own and not had):
                spots = [at for at in reads(sides, path, name, own and not had, own)
                         if may_be_old(sides.after.read(path), at, shift.moved[name], shift.new)]
                file = parsed(sides.after, path) if spots else None
                for at in spots:
                    # A comment's or a string's word is blank here.
                    match = VALUE.search(file.text[max(0, at - 200):at])
                    line = file.line(at)
                    if not match or not file.text.startswith(name, at) or (path, line, name) in told or \
                            any(start <= at < end for start, end in file.macros):
                        continue
                    item = around(file, at)
                    if item is None:
                        continue
                    if others is None:          # the target has not the branch's own structs
                        late = {struct for struct, _, _ in shift.moved[name]}
                        others = declared(shift.new, name) + [(struct, fields) for struct, fields in
                                                              (declared(sides.after, name) if shift.new is not sides.after else ())
                                                              if struct not in late]
                    got = old_place(file, item, match, name, shift.moved[name], others, shift.new)
                    if got:
                        via, new = got
                        told.add((path, line, name))
                        out.append(Finding([(path, line)],
                                           f"{match.group(2)}.{name}: {name} has moved to {new}, read it as "
                                           f"{match.group(2)}.{via}.{name}", (path, "moved", name)))
    return out


MEMBER = re.compile(r"\s*\.\s*(\w+)")


def may_be_old(raw, at, moves, tree):
    """Whether old_place() can tell a read, asked of the raw text: most
    files that have the name need not be parsed."""
    match = VALUE.search(raw[max(0, at - 200):at])
    if not match:
        return True                             # a comment stands between
    value = match.group(2)
    for struct, vias, _ in moves:
        if value in vias:
            return False
        if struct in raw:
            return True
        held = set().union(*(fields for _, fields in struct_named(tree, struct)))
        if value != "self" and any(member and member.group(1) in held for member in (
                MEMBER.match(raw, spot + len(value)) for spot in treelib.places(raw, value))):
            return True
    return False


def before_has(sides, shift, name):
    """Whether the older side has a field at its new place already."""
    key = (id(shift), name)
    if not hasattr(sides, "had_"):
        sides.had_ = {}
    if key not in sides.had_:
        held = declared(sides.before, name)
        sides.had_[key] = all(any(struct == new for struct, _ in held) and not any(other == struct for other, _ in held)
                              for struct, _, new in shift.moved[name])
    return sides.had_[key]


def old_place(file, item, match, name, moves, others, tree):
    """(via, new struct) when the value read is the struct that had
    the field: by its impl, or by the other fields the function reads of
    the same value, which no struct has that has the field now."""
    value = match.group(2)
    chain = re.escape(value) if not match.group(1) else r"\s*\.\s*".join(
        re.escape(word) for word in re.findall(r"\w+", match.group(1)) + [value])
    for struct, vias, new in moves:
        if value in vias:
            return None                         # x.extras.measured: the new place
        if any(other == struct for other, _ in others):
            continue                            # another struct of its name has the field
        if value == "self" and not match.group(1):
            impl = item.owner
            if impl is not None and impl.type and impl.type[-1] == struct:
                return vias[0], new
            continue
        body = file.text[item.start:item.body[1]]
        used = set(re.findall(r"(?<![\w.])%s\s*\.\s*(\w+)\b(?!\s*(?:::\s*<[^>]*>\s*)?\()" % chain, body)) - {name}
        held = set().union(*(fields for other, fields in struct_named(tree, struct)))
        typed = re.search(r"(?<![\w.])%s\s*:\s*&?\s*(?:'\w+\s+)?(?:mut\s+)?(?:\w+::)*([A-Z]\w*)" % re.escape(value), body) \
            if not match.group(1) else None
        if typed:
            if typed.group(1) == struct:
                return vias[0], new
            continue
        if used and used <= held and not any(used <= set(fields) for _, fields in others):
            return vias[0], new
    return None


def struct_named(tree, name):
    key = ("struct", id(tree), name)
    return treelib.keep("struct named", key, lambda: [
        (struct, fields) for path in tree.files_with((name,), RUST) if re.search(r"\bstruct %s\b" % name, tree.read(path))
        for struct, fields in structs(tree.read(path)) if struct == name])


# ------------------------------------------------------ N: tuples' counts

STEP = re.compile(r"\s*\.\s*(\w+)\s*(?:::\s*<[^()]*?>\s*)?\(")
# What gives the same values on, and what takes a closure over one of them.
SAME = {"iter", "iter_mut", "into_iter", "rev", "copied", "cloned", "take", "skip", "step_by", "as_ref", "as_mut", "as_deref",
        "as_slice", "peekable", "fuse", "chain", "unwrap", "expect", "unwrap_or_default", "clone", "to_vec", "borrow", "drain"}
KEEPS = {"filter", "skip_while", "take_while", "inspect", "retain", "is_some_and"}
TAKES = KEEPS | {"any", "all", "map", "for_each", "find", "position", "filter_map", "flat_map", "find_map", "partition",
                 "try_for_each", "map_while", "max_by_key", "min_by_key", "sort_by_key", "and_then", "rposition"}
GIVES = {"push", "push_back", "push_front"}
CLOSURE = re.compile(r"\s*(?:move\s+)?\|\s*(?:&\s*(?:mut\s+)?)*\(")


def values_in(file, open_):
    """How many values a tuple between brackets has; None with a `..`."""
    close = file.pair.get(open_)
    if close is None:
        return None
    listed = [file.text[a:b].strip() for a, b in split(file.text, open_ + 1, close, file.pair, angles=False)]
    return None if any(part.startswith("..") for part in listed) or len(listed) < 2 else len(listed)


def taken_apart(file, start, end, many):
    """[(index, number of values)] of the tuples that the value written from
    `start` to `end` is taken apart into, or given."""
    text, out, k = file.text, [], end
    while text[k:k + 1] == "?":
        k += 1
    while many or STEP.match(text, k):
        step = STEP.match(text, k)
        if not step:
            break
        name, open_ = step.group(1), step.end() - 1
        close = file.pair.get(open_, open_)
        if name in GIVES and many:
            inner = re.compile(r"\s*\(").match(text, open_ + 1)
            if inner and re.fullmatch(r"\s*,?\s*", text[file.pair.get(inner.end() - 1, close) + 1:close]):
                out.append((inner.end() - 1, values_in(file, inner.end() - 1)))
            return out
        if name in TAKES:
            closure = CLOSURE.match(text, open_ + 1)
            if closure:
                out.append((closure.end() - 1, values_in(file, closure.end() - 1)))
            if name not in KEEPS:
                return out
        elif name not in SAME:
            return out
        k = close + 1
        while text[k:k + 1] == "?":
            k += 1
    # `for (a, b) in value {`, `let (a, b) = value;`, `if let Some((a, b)) = value {`
    line = text[max(0, start - 300):start]
    head = re.search(r"\bfor\s+&?\s*(\([^{};]*)\bin\s+(?:&\s*(?:mut\s+)?)?$", line) if many else \
        re.search(r"\blet\s+(?:(?:Some|Ok)\s*\(\s*)?(\([^{};=]*)=\s*(?:&\s*)?$", line)
    if head and re.compile(r"\s*(?:\{|;|else\b|&&)").match(text, k):
        at = start - len(line) + head.start(1)
        close = file.pair.get(at, 0)
        if re.fullmatch(r"\)?\s*(?::[^=]*)?", text[close + 1:start - len(line) + head.end(1)]):
            out.append((at, values_in(file, at)))
    return out


def old_tuples(sides):
    """N."""
    out, told = [], set()
    for shift, own in shifts(sides):
        every = readers(sides, shift.counts)
        for name in sorted(shift.counts):
            function, (many, was) = shift.counts[name]
            now = held_now(shift.new, name, function)
            if now is None or now == was:
                continue
            had = held_now(sides.before, name, function) == now
            look = re.compile((r"(?<![\w$])((?:\w+\s*(?:\.|::)\s*)*)%s\s*\(" if function else
                               r"(?<![\w.$])((?:\w+\s*(?:\(\s*\)\s*)?\.\s*)+)%s\b(?!\s*\()") % re.escape(name))
            for path in every(name, own and not had):
                if not any(counts(sides, path, treelib.line_at(sides.after.read(path), at) + more, own and not had, own)
                           for at in treelib.places(sides.after.read(path), name) for more in range(-3, 8)):
                    continue                    # a chain's closure stands a few lines on
                file = parsed(sides.after, path)
                for match in look.finditer(file.text):
                    if re.search(r"\bfn\s+$", file.text[max(0, match.start() - 8):match.start()]) or \
                            any(start <= match.start() < end for start, end in file.macros):
                        continue
                    end = file.pair.get(match.end() - 1, match.end()) + 1 if function else match.end()
                    for at, count in taken_apart(file, match.start(), end, many):
                        line = file.line(at)
                        if count != was or (path, at) in told or not counts(sides, path, line, own and not had, own):
                            continue
                        told.add((path, at))
                        out.append(Finding([(path, line)],
                                           f"{name}{'()' if function else ''} gives {now} values together now, not {was}: "
                                           f"this has {was}", (path, "tuple", name, was)))
    return out


def held_now(tree, name, function):
    """The number of values in the tuple that a field or function of a name
    holds in a tree; None when those of the name differ."""
    if function:
        found = set()
        for path in tree.files_with((name,), RUST):
            text = tree.read(path)
            if len(re.findall(r"\bfn %s\b" % name, text)) != len([1 for made, _ in returned(text) if made == name]):
                return None                     # one of the name gives something else
            found |= {tuple_of(type_) for made, type_ in returned(text) if made == name}
    else:
        types = [fields[name] for _, fields in declared(tree, name)]
        if any("Map" in type_ for type_ in types):
            return None                         # (key, value) is no tuple of ours
        found = {tuple_of(type_) for type_ in types if "(" in type_}
    return next(iter(found))[1] if len(found) == 1 and None not in found else None


# ------------------------------------------------------------- O: #[path]

PATH_LINE = re.compile(r"#\s*\[\s*(?:cfg_attr\s*\([^\]]*?,\s*)?path\s*=")


def path_lines(world, files, want):
    """O."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None or "#[" not in file.raw or not PATH_LINE.search(file.text) or world.place(path) is None:
            continue
        for match in PATH_LINE.finditer(file.text):
            line = file.line(match.start())
            if any(start <= match.start() < end for start, end in file.macros) or not want(path, line, line, ("path",)):
                continue
            after, _ = file.attributes(match.start(), len(file.text))
            follows = re.compile(r"\s*(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+(\w+)\s*[;{]").match(file.text, after)
            if not follows:
                out.append(Finding([(path, line)], "a #[path] line without the `mod` it belongs to: take it away, or put its "
                                                   "`mod` back", (path, "path", "stray", line_text(file, line))))
        for inner, part in file.parts.items():
            for item in part.items:
                if item.kind != "mod" or item.body or item.macro or not re.search(r"\bpath\s*=\s*\"", item.attrs):
                    continue
                target = world.child_file(path, inner, item)
                if target and world.tree.key(target) is None and not posixpath.isabs(target) and "$" not in target:
                    out.append(Finding([(path, item.line())], f"mod {item.name}: its #[path] leads to {target}, which is not "
                                                              "there", (path, "path", item.name)))
    return out


def line_text(file, line):
    return file.raw.split("\n")[line - 1].strip()


def path_files(change, sides):
    """The files that a change can have left with such a line: those it
    changed, and those that name a file it took away."""
    gone = {posixpath.basename(name) for name in change.gone}
    named = {path for path in sides.after.files_with(("@path",), RUST)
             if any(name in sides.after.read(path) for name in gone)} if gone else set()
    return sorted(set(change.changed) | named)
