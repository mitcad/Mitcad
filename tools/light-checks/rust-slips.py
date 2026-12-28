#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Rust slips that stop a build, found by reading (mitcad#6777).

  rust-slips.py [ROOT] [--base REF] [--checks LETTERS]
  rust-slips.py [ROOT] --merged [--head REV] [--base REF] [--checks LETTERS]

A  an import or a path of ours, or one from an imported module, that leads
   nowhere, or to a name that is not shown there; a re-export of a name that
   is less public than it; a function or field that shows a type to those
   who cannot see it; a method called where it is not shown
B  a struct's literal or pattern without `..` that lacks one of its fields,
   or names one it has not; the same of an enum's variant
C  a merged tree only: one `let` name brought by two branches into one
   function; a value that hides the function the same block calls, or the
   list it then writes to
D  a function, type or constant defined twice in a module, a method twice
   for a type, a name imported twice
E  a call with another number of arguments than the function takes; a
   variant or a method that is gone; a variable whose declaration is gone;
   `&f(x)?` for a `&T` where f gives an Arc<T>
F  a type or function used without its `use`
I  `Eq` or `Hash` derived on a type that holds an f32 or f64
J  a match without a wildcard that lacks a variant
L  a number's own method on a number whose type nothing names yet
M  a field read at the place it had before it moved into another struct
N  a tuple whose number of values changed, taken apart or made as it was
O  a `#[path]` line without its `mod`, or whose file is not there
Y  a document's `command()`, `query()` or `preview()` without the trait that
   has it, `use mitcad_model_api::DocumentApi`

Compiles nothing: rustmap.py reads the items and follows the paths, and what
it cannot follow is not told. README.md, "The slip checks", has what each
finds, its numbers on the bundles and which are switched on. Run with
`python3 -I`.
"""

import bisect
import collections
import functools
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import rustmap  # noqa: E402
import rustshapes  # noqa: E402
import slipslib  # noqa: E402
import treelib  # noqa: E402
from rustmap import Item, OPENING, split  # noqa: E402
from slipslib import Finding  # noqa: E402

CHECK = "rust-slips"
RUST = (".rs",)

# Methods of the standard library and of the crates we use, whose calls say
# nothing of our own function of the same name.
KNOWN = set("""new default from into try_from try_into clone clone_from iter iter_mut into_iter from_iter map get get_mut
insert remove push pop push_str push_front push_back pop_front pop_back len is_empty contains contains_key extend entry
keys values values_mut into_keys into_values first last sort sort_by sort_by_key sort_unstable sort_unstable_by dedup
dedup_by dedup_by_key retain join split splitn rsplit split_once rsplit_once split_whitespace split_at trim trim_start
trim_end trim_matches strip_prefix strip_suffix parse to_string to_owned as_str as_ref as_mut unwrap expect ok err
and_then or_else unwrap_or unwrap_or_default unwrap_or_else filter filter_map find_map flat_map any all find position fold
sum product min max min_by max_by min_by_key max_by_key rev zip chain enumerate take take_while skip skip_while step_by
collect cloned copied eq ne lt le gt ge cmp partial_cmp hash fmt drop next next_back peek peekable write read flush lock
is_some is_none is_ok is_err is_some_and is_none_or is_ok_and replace swap append clear truncate drain starts_with
ends_with chars bytes lines abs sqrt sin cos tan asin acos atan atan2 sinh cosh tanh exp ln log log2 log10 powi powf cbrt
round floor ceil trunc fract mul_add rem_euclid div_euclid to_bits from_bits to_le_bytes from_le_bytes to_be_bytes
from_be_bytes to_ne_bytes from_ne_bytes deref deref_mut index index_mut add sub mul div rem neg not add_assign sub_assign
bitand bitor bitxor shl shr is_finite is_nan is_infinite is_sign_negative is_sign_positive clamp hypot recip to_degrees
to_radians total_cmp send recv try_recv spawn finish path as_slice as_mut_slice windows chunks chunks_exact as_chunks
into_inner borrow borrow_mut read_to_end read_to_string read_exact write_all is_dir is_file exists concat repeat
copy_from_slice clone_from_slice swap_remove split_off last_mut first_mut to_vec to_lowercase to_uppercase as_bytes
as_deref as_deref_mut or_insert or_default or_insert_with and_modify or signum fill set take_if get_or_insert_with
get_or_init store load fetch_add fetch_sub compare_exchange inspect then then_some map_or map_or_else map_err ok_or
ok_or_else transpose flatten unzip partition reduce last nth count cycle scan extend_from_slice resize with_capacity
reserve shrink_to_fit capacity binary_search binary_search_by binary_search_by_key partition_point rotate_left
rotate_right reverse contains_point range range_mut difference intersection union is_subset is_superset symmetric_difference
wrapping_add wrapping_sub wrapping_mul checked_add checked_sub checked_mul checked_div saturating_add saturating_sub
saturating_mul overflowing_add leading_zeros trailing_zeros count_ones pow rem_euclid is_power_of_two next_power_of_two
is_alphabetic is_alphanumeric is_ascii_digit is_numeric is_whitespace is_ascii eq_ignore_ascii_case as_object as_array
as_f64 as_u64 as_i64 as_bool as_object_mut as_array_mut is_null is_object is_array is_string is_number pointer
serialize deserialize from_str from_slice from_reader from_value to_value to_writer to_vec_pretty to_string_pretty
file_name file_stem extension parent display components with_extension with_file_name canonicalize metadata join
as_ptr as_mut_ptr wait notify_one notify_all elapsed as_secs as_secs_f64 as_millis duration_since status output arg args
env spawn stdout stdin stderr current_dir id kill try_wait seek seek_relative type_id source description cause
to_str to_string_lossy into_string into_boxed_slice into_boxed_str into_bytes into_vec leak downcast downcast_ref
downcast_mut as_any as_any_mut upgrade downgrade ptr_eq strong_count make_mut get_unchecked escape_debug char_indices
rfind rposition matches match_indices find_all captures is_match select_nth_unstable is_sorted sort_floats new_in lock_owned
into_group_map is_char_boundary swap_with_slice align_to row column rows columns transpose slice dot norm cross kind name
key value width height size length try_from_fn from_fn from_utf8 from_utf8_lossy from_raw_parts MAX MIN EPSILON PI INFINITY
and or xor into_error NEG_INFINITY NAN BITS is_positive is_negative midpoint abs_diff isqrt ilog2 ilog10 max_value min_value""".split())
KEYWORDS = set("""as async await box break const continue crate dyn else enum extern false fn for if impl in let loop
macro match mod move mut pub ref return self Self static struct super trait true type union unsafe use where while yield
try""".split())

PATH = re.compile(r"(?<![\w.:$'#])((?:r#)?[A-Za-z_]\w*(?:\s*::\s*(?:r#)?[A-Za-z_]\w*)*)")
# A path that starts at the crate, at one of ours, or at a module: `crate::a::B`, `filaments::Entry`.
OURS = re.compile(r"(?<![\w.:$'])((?:r#)?[a-z_]\w*+(?:\s*+::\s*+(?:r#)?[A-Za-z_]\w*+)+)")
BEFORE_TYPE = re.compile(r"(?:\b(?:struct|enum|union|trait|impl|for|dyn|mod|as|type|where|fn)|->|[>+]|->\s*&(?:\s*'\w+)?(?:\s*mut)?)\s*$")


@functools.lru_cache(maxsize=None)
def names(path):
    return tuple(part.strip().removeprefix("r#") for part in path.split("::"))


def in_macro(file, at):
    return any(start <= at < end for start, end in file.macros)


def shown(path):
    return "::".join(path)


# ------------------------------------------------------- what a change took

def module_names(world, path, private=False):
    """{(name, module in the file): visibility} of a file; its own imports
    too with `private`."""
    file = world.file(path)
    if file is None:
        return {}
    out = {}
    for inner, part in file.parts.items():
        for item in part.items:
            out[(item.name, inner)] = item.vis
        for use in part.uses:
            if use.alias != "*" and (use.vis or private):
                out.setdefault((use.alias, inner), use.vis)
    return out


class Change:
    """What the change did to the Rust items, once for all the checks."""

    def __init__(self, after, before, sides):
        self.after, self.before = after, before
        self.changed = [name for name in sides.changed if name.endswith(".rs")]
        self.gone = [name for name in sides.gone if name.endswith(".rs")]
        self.old = [name for name in self.changed if before.tree.key(name)] + self.gone
        self._users = {}
        self._index = {}

    def names_of(self, world, paths, what):
        """{name: what(file) says of it, over some files}."""
        out = {}
        for path in paths:
            for name, value in what(world, path):
                out.setdefault(name, set()).add(value)
        return out

    def altered(self, kind, what):
        """The names of which the older side's files say something that the
        newer ones do not."""
        if kind not in self._index:
            old, now = self.names_of(self.before, self.old, what), self.names_of(self.after, self.changed, what)
            self._index[kind] = {name for name, values in old.items() if not values <= now.get(name, set())
                                 or (kind == "shapes" and values != now[name])}
        return self._index[kind]

    def taken(self, private=False):
        """The module-level names of the older side that a module has no
        more, or shows less."""
        def what(world, path):
            placed = world.place(path)
            for (name, inner), vis in module_names(world, path, private).items():
                where = (placed[0].root, placed[1] + inner) if placed else path
                yield name, (where, vis)
                if vis == "pub":
                    yield name, (where, "pub(crate)")
        return self.altered("taken" + "+" * private, what) - {"tests"}

    def shapes(self):
        """The structs and enums whose fields or variants changed."""
        return self.altered("shapes", lambda world, path: shapes(world.file(path)).items())

    def users(self, pattern, words):
        """The files with a line where one of the words stands as the
        pattern (with %s for them) says."""
        key = (pattern, frozenset(words))
        if key not in self._users:
            self._users[key] = set(self.after.tree.grep(pattern, words, RUST))
        return self._users[key]

    def index(self, world):
        """{function, constant or type name: [(file, line, the words of its
        impl's or trait's line, its own line)]}, of the whole tree."""
        if id(world) not in self._index:
            self._index[id(world)] = Members(world)
        return self._index[id(world)]


class Members:
    """A tree's items and members by name: [(file, line, the words of its
    impl's or trait's line, its own line)]."""

    def __init__(self, world):
        self.index, self.found = world.tree.index(RUST), {}

    def get(self, name, default=None):
        if name not in self.found:
            self.found[name] = self.index.members(name)
        return self.found[name] or default

    def __getitem__(self, name):
        return self.get(name) or []


def shapes(file):
    """{a struct's, or enum's `Enum::Variant`, name: its fields}, and an
    enum's name: its variants."""
    out = {}
    if file is None:
        return out
    for part in file.parts.values():
        for item in part.items:
            if item.kind == "struct":
                fields = rustmap.struct_fields(item)
                if fields:
                    out[item.name] = frozenset(fields.names)
            elif item.kind == "enum":
                out[item.name] = frozenset(
                    (v.name, frozenset(v.fields.names) if v.fields else None) for v in rustmap.variants(item))
    return out


# ---------------------------------------------------------------- A: paths

RAW_USE = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?\s+)?use\s+([^;]+);", re.M)
RAW_MOD = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*\{", re.M)


def paths_with(raw, words):
    """The paths of a text, as OURS has them, with one of the words after
    a `::`."""
    out = set()
    for match in AFTER_COLONS.finditer(raw):
        if match.group(1) in words:
            before = BEFORE_COLONS.search(raw[max(0, match.start() - 120):match.start()])
            path = OURS.match(raw, match.start() - len(before.group(0))) if before else None
            if path:
                out.add(path.group(1))
    return out


AFTER_COLONS = re.compile(r"::\s*(?:r#)?(\w+)")
BEFORE_COLONS = re.compile(r"(?<![\w#])(?:r#)?\w++(?:\s*+::\s*+(?:r#)?\w++)*+\s*+\Z")


def all_lead(world, path, words):
    """Whether every import and path of a file with one of the words leads
    somewhere, seen from one of the file's modules: read without its items,
    so a True is sure enough and a False is looked at whole."""
    placed, raw = world.place(path), world.tree.read(path)
    if placed is None:
        return True
    crate, module = placed
    uses = [made for match in RAW_USE.finditer(raw) for made in rustmap.use_tree(re.sub(r"//[^\n]*", "", match.group(1)))]
    seen, held = {leaf for leaf, _ in uses}, {}
    for leaf, alias in uses:
        held.setdefault(alias, set()).add(leaf)
    for written in paths_with(raw, words):
        leaf = names(written)
        # From an imported module: the import and the rest are one path.
        seen |= {leaf} if from_ours(leaf) or leaf[0] not in held else {first + leaf[1:] for first in held[leaf[0]]}
    inner = [()] + [(name,) for name in RAW_MOD.findall(raw)]
    return all(from_root(world, crate, leaf) or any(world.follow(leaf, crate, module + part) for part in inner)
               for leaf in seen if not words.isdisjoint(leaf))


def from_ours(leaf):
    """Whether a path starts at the crate or at a crate of ours, and not at
    a module that is imported or stands beside it."""
    return leaf[0] in ("crate", "super", "self") or leaf[0].startswith("mitcad")


def from_root(world, crate, leaf):
    """Whether a path leads somewhere as the crate's root sees it, and so
    from each of its modules: once a path, for all the files that have it."""
    if leaf[0] != "crate" and leaf[0] not in crate.deps:
        return False
    key = ("root", id(crate), leaf)
    if key not in world.memo:
        world.memo[key] = bool(world.follow(leaf, crate, ()))
    return world.memo[key]


def nowhere(world, files, want):
    out = []
    for path in files:
        file, placed = world.file(path), world.place(path)
        if file is None or placed is None:
            continue
        crate, module = placed

        def wanted(start, end, words):
            first = file.line(start)
            return want(path, first, file.line(end), words)

        def tell(at, segments, found):
            line = file.line(at)
            name = segments[min(found.at, len(segments) - 1)]
            if found.hidden:
                made, _ = found.hidden
                out.append(Finding([(path, line), (made.file.path, made.line())],
                                   f"{shown(segments)}: {name} is not shown here ({made.vis or 'private'} in "
                                   f"{made.file.path}:{made.line()})", (path, "hidden", segments)))
            # A vendored crate's tests, never built here: its manifest leaves out the crates they need.
            elif found.at or from_ours(segments) or not path.startswith("third_party/"):
                out.append(Finding([(path, line)], f"{shown(segments)} leads nowhere: no {name} there",
                                   (path, "nowhere", segments)))
        for inner, part in file.parts.items():
            for use in part.uses:
                if use.cfg or not wanted(use.start, use.end, use.path):
                    continue
                found = world.follow(use.path, crate, module + inner)
                if not found:
                    at = file.text.find(use.path[-1], use.start, use.end)
                    tell(at if at >= 0 else use.start, use.path, found)
                elif found.items and use.vis and use.alias != "*" and not found.external and not found.modules:
                    lower(world, crate, module + inner, use, found, out, path)
        for start, _, name, use in file.locals():
            if use is not None and wanted(use.start, use.end, use.path):
                found = world.resolve(file, use.start, use.path)
                if not found:
                    tell(use.start, use.path, found)
        imports = None
        for match in slipslib.matches(OURS, file.text, want.spans(path, file.text)):
            segments = names(match.group(1))
            if segments[0] in rustmap.STANDARD or segments[0] in rustmap.PRELUDE and not from_ours(segments) or \
                    in_macro(file, match.start()) or not wanted(match.start(), match.end(), segments):
                continue
            found = world.resolve(file, match.start(), segments)
            if not found and not from_ours(segments):
                # Its first name is no module that the text shows (a macro's, a crate's), or it is in a list of a use.
                if not found.at or file.text[match.end():match.end() + 1] == "!":
                    continue
                if imports is None:
                    imports = sorted({(use.start, use.end) for part in file.parts.values() for use in part.uses}
                                     | {(use.start, use.end) for _, _, _, use in file.locals() if use is not None})
                if any(start <= match.start() < end for start, end in imports):
                    continue
            if not found:
                line_start = file.text.rfind("\n", 0, match.start()) + 1
                if re.match(r"\s*(?:pub(?:\([^)]*\))?\s+)?use\b", file.text[line_start:match.start()]):
                    continue                                # told above, as a use
                tell(match.start(), segments, found)
    return out


def lower(world, crate, module, use, found, out, path):
    """A re-export that shows a name further than the name reaches."""
    if use.vis != "pub":
        return
    target = world.follow(use.path[:-1], crate, module) if len(use.path) > 1 else None
    if not target or not target.modules:
        return
    reaches = []
    for owner, inner in target.modules:
        got, _ = world.lookup(owner, inner, use.path[-1], (crate, module))
        reaches += [scope for scope, what in got if isinstance(what, Item)]
    if reaches and all(scope is not None for scope in reaches):
        item = found.items[0]
        line = use.line()
        out.append(Finding([(path, line), (item.file.path, item.line())],
                           f"pub use of {use.path[-1]}, which is not public where {shown(use.path[:-1])} has it",
                           (path, "lower", use.path)))


def check_a(after, before, sides):
    change = changes(after, before, sides)
    taken = change.taken()
    held = after.tree.files_with(taken, RUST)
    files = sorted(set(change.changed) | {path for path in change.users(IN_PATH, taken) - set(change.changed)
                                          if not all_lead(after, path, set(held[path]))})
    kept = change.altered("members", lambda world, path: (
        (item.name, (world.place(path)[0].root, item.vis)) for item in (world.file(path).functions() if world.place(path) else ())
        if item.owner is not None and not item.owner.trait)) - KNOWN
    kept = {name for name in kept if may_hide(change.index(after).get(name))}
    callers = sorted(set(change.changed) | change.users(r"\.\s*%s\s*(::<.*>)?\(", kept))
    return slipslib.new(nowhere, after, before, sides, files, taken) \
        + slipslib.new(lambda world, paths, want: not_shown(world, paths, change.index(world), want),
                       after, before, sides, callers, kept) \
        + slipslib.new(shy, after, before, sides, change.changed, taken)


# A name after `::`, or in a line of a use list.
IN_PATH = r"(::\s*|^[\s{}\w:,*]*[{,\s])%s\b"


def may_hide(entries):
    """Whether not_shown() can tell a method of a name at all: every one is
    a type's own, and none is plain `pub`."""
    return bool(entries) and len(entries) <= 12 and all(
        re.match(r"\s*(?:unsafe +)?impl\b(?!.*\bfor\b)", around or "") and re.search(r"\bfn\b", text)
        and not re.match(r"\s*pub\s+(?!\()", text) for _, _, around, text in entries)


def not_shown(world, files, index, want):
    """A method called where no method of its name is shown: every one is
    another crate's own, or another module's; or none of the type that the
    value is written to be."""
    out = []
    for path in files:
        file, placed = world.file(path), world.place(path)
        if file is None or placed is None:
            continue
        for match in slipslib.matches(METHOD, file.text, want.spans(path, file.text)):
            name, line = match.group(1), file.line(match.start(1))
            entries = index.get(name)
            if not entries or name in KNOWN or not want(path, line, line, (name,)) or in_macro(file, match.start()):
                continue
            viewer = (placed[0], placed[1] + file.module_at(match.start()))
            hidden = None
            for where, number, around, text in entries if len(entries) <= 12 else ():
                if not OWN_IMPL.match(around or "") or not re.search(r"\bfn\b", text):
                    hidden = None           # a trait's, or a function: not told
                    break
                home = world.place(where)
                vis = re.match(r"\s*(pub(?:\([^)]*\))?)?", text).group(1) or ""
                near = home and home[0].folder in {viewer[0].folder, *viewer[0].deps.values()}
                # Of a crate this one does not know: another type's method.
                if not near or world.sees(world.scope(vis, home[0], home[1] + home_module(world, where, number)), *viewer):
                    hidden = None
                    break
                hidden = hidden or (where, number, vis)
            if hidden and may_be_field(file, name):
                continue
            hidden = hidden or hidden_of_type(world, index, file, match.start(), name, viewer)
            if hidden:
                where, number, vis = hidden
                out.append(Finding([(path, line), (where, number)],
                                   f".{name}() is not shown here ({vis or 'private'} in {where}:{number})", (path, "method", name)))
    return out


def home_module(world, path, number):
    key = ("lines", path)
    if key not in world.memo:
        world.memo[key] = {item.line(): item.module for item in reversed(list(world.file(path).functions()))}
    return world.memo[key].get(number, ())


# ------------------------------------------- the type of a value, as written

# A type here is an Item, or (its text, the file, an index where it is written).
HOLDERS = ("Arc", "Rc", "Box")
WRITTEN = re.compile(r"((?:\w+\s*::\s*)*\w+)\s*(?:<(.*)>)?\s*", re.S)
REFERENCE = re.compile(r"\s*(?:&\s*(?:'\w+\s*)?(?:mut\b\s*)?)*")


def first_argument(text):
    """The first type between a type's angle brackets."""
    parts = split(text, 0, len(text), rustmap.brackets(text))
    return text[parts[0][0]:parts[0][1]] if parts else ""


def item_of(world, given_):
    """The struct, enum or union a type is, through references, an Arc and
    aliases; None when the text does not tell."""
    if given_ is None or isinstance(given_, Item):
        return given_
    text, file, at = given_
    for _ in range(6):
        match = WRITTEN.fullmatch(text, REFERENCE.match(text).end())
        if not match:
            return None
        segments = names(match.group(1))
        if segments[-1] in HOLDERS and match.group(2) and world.resolve(file, at, segments).external:
            text = first_argument(match.group(2))
            continue
        made = typed(world, file, at, segments)
        if not made or len(made) != 1 or made[0][1] or made[0][0].kind not in ("struct", "enum", "union") or \
                segments[0] in file.generics:
            return None
        return made[0][0]
    return None


def inside(world, given_):
    """What a `?` or an unwrap() gives of a Result or an Option."""
    if given_ is None or isinstance(given_, Item):
        return None
    text, file, at = given_
    match = WRITTEN.fullmatch(text, REFERENCE.match(text).end())
    if not match or not match.group(2) or names(match.group(1))[-1] not in ("Result", "Option"):
        return None
    found = world.resolve(file, at, names(match.group(1)))
    if not found.external and not all(item.kind == "type" for item in found.items):
        return None
    return first_argument(match.group(2)), file, at


def parameter_list(item):
    """(start, end) of what is between the parentheses after a function's
    name; None for one that is async or cannot be read."""
    text = item.file.text
    named = re.compile(r"\bfn\s+(?:r#)?\w+\s*").search(text, item.start, item.head)
    if not named or re.search(r"\basync\b", text[item.start:named.start()]):
        return None
    open_ = named.end()
    if text[open_:open_ + 1] == "<":
        depth, open_ = 1, open_ + 1
        while depth and open_ < item.head:
            depth += {"<": 1, ">": 0 if text[open_ - 1] == "-" else -1}.get(text[open_], 0)
            open_ += 1
    open_ = text.find("(", open_, item.head)
    return (open_ + 1, item.file.pair[open_]) if open_ >= 0 else None


GIVEN_BACK = re.compile(r"\s*->\s*(.*?)\s*(?:\bwhere\b.*)?", re.S)


def result_of(item):
    """The type a function gives, as written."""
    listed = parameter_list(item)
    match = GIVEN_BACK.fullmatch(item.file.text, listed[1] + 1, item.head) if listed else None
    return (match.group(1), item.file, item.start) if match else None


def methods_of(world, index, owner, name):
    """The members `name` of just this type; None when a trait may give it."""
    made = members_of(world, index, owner.name, name)
    if made is None or any(item.macro or item.kind != "fn" or item.owner.trait for item in made):
        return None
    return [item for item in made if any(x is owner for x in world.resolve(item.file, item.owner.start, item.owner.type).items)]


def closers(file):
    """{a closing bracket: its opening one}."""
    if id(file) not in CLOSERS:
        CLOSERS[id(file)] = {close: open_ for open_, close in file.pair.items()}
    return CLOSERS[id(file)]


CLOSERS = {}


def function_at(file, at):
    """The function whose body an index is in."""
    if id(file) not in BODIES:
        BODIES[id(file)] = sorted(((item.body[0], item.body[1], item) for item in file.functions() if item.body), key=lambda x: x[0])
    bodies = BODIES[id(file)]
    k = bisect.bisect_left(bodies, at, key=lambda x: x[0]) - 1
    return bodies[k][2] if k >= 0 and at < bodies[k][1] else None


BODIES = {}


LET_BEFORE = re.compile(r"(?<![\w.])let\s+(?:mut\s+)?$")


class Values:
    """The types of a function's values, read from what is written: a
    parameter's or a `let`'s type, a field's, what a function of ours gives.
    What needs more than that is None."""

    kept = {}

    @classmethod
    def of(cls, world, index, item):
        key = (id(world), id(item))
        if key not in cls.kept:
            cls.kept[key] = cls(world, index, item)
        return cls.kept[key]

    def __init__(self, world, index, item):
        self.world, self.index, self.item, self.file = world, index, item, item.file
        self.spots, self.known = {}, {}         # a name -> where it stands; a `let` -> its type

    def ends(self, end, depth=0):
        """(the type, where it starts) of the names and calls joined by
        dots that end at an index; None when it is another expression."""
        text = self.file.text
        while end and text[end - 1].isspace():
            end -= 1
        if depth > 8 or not end:
            return None
        if text[end - 1] == "?":
            got = self.ends(end - 1, depth + 1)
            return got and (inside(self.world, got[0]), got[1])
        called = text[end - 1] in ")}"
        stop = closers(self.file).get(end - 1) if called else end
        if stop is None:
            return None
        name = re.search(r"(?:\w+\s*::\s*)*[A-Za-z_]\w*\s*$", text[max(0, stop - 160):stop])
        if not name:
            return None
        start, segments = stop - len(name.group(0)), names(name.group(0))
        before = text[max(0, start - 40):start].rstrip()
        if before.endswith((":", "'", "$", "#")):
            return None
        if text[end - 1] == "}":
            return self.made(segments, start) if segments[-1][:1].isupper() else None
        if before.endswith(".") and not before.endswith("..") and len(segments) == 1:
            got = self.ends(start - (len(text[max(0, start - 40):start]) - len(before)) - 1, depth + 1)
            return got and (self.member(got[0], segments[0], called), got[1])
        if segments == ("self",):
            impl = enclosing(self.file, start)
            if called or impl is None or impl.item is not None or not impl.type or \
                    re.search(r"\b(?:impl|trait)\b", text[self.item.body[0]:start]):
                return None
            return ("::".join(impl.type), self.file, impl.start), start
        if segments[0] in KEYWORDS and segments[0] not in OWN:
            return None
        if not called:
            return (self.variable(segments[0], start, depth + 1), start) if len(segments) == 1 else None
        return self.made(segments, start) or self.called(segments, start)

    def made(self, segments, at):
        """A struct's or variant's literal, or a constructor's call."""
        if not segments[-1][:1].isupper():
            return None
        found = typed(self.world, self.file, at, segments)
        if not found or len(found) != 1:
            return None
        item, rest = found[0]
        whole = not rest or len(rest) == 1 and any(v.name == rest[0] for v in rustmap.variants(item))
        return (item, at) if whole and item.kind in ("struct", "enum") else None

    def called(self, segments, at):
        """What a function called through a path gives."""
        found = self.world.resolve(self.file, at, segments) if segments[0] != "Self" else None
        if found is not None and (found.external or found.modules):
            return None
        if found is not None and not found.rest:
            made = found.items if all(item.kind == "fn" for item in found.items) else ()
        else:
            held = typed(self.world, self.file, at, segments)
            if not held or len(held) != 1 or len(held[0][1]) != 1:
                return None
            made = methods_of(self.world, self.index, held[0][0], held[0][1][0]) or ()
        if len(made) != 1 or len(segments) == 1 and any(
                LET_BEFORE.search(self.file.text, max(0, spot - 40), spot) or self.may_bind(spot, spot + len(segments[0]))
                for spot in self.places(segments[0])):          # a closure of that name
            return None
        return result_of(made[0]), at

    def member(self, given_, name, called):
        """The type of `.name` or `.name(…)` of a value."""
        if called and name in ("unwrap", "expect"):
            return inside(self.world, given_)
        owner = item_of(self.world, given_)
        if owner is None or called and name == "clone":
            return owner
        if called:
            made = methods_of(self.world, self.index, owner, name) or ()
            return result_of(made[0]) if len(made) == 1 else None
        fields = rustmap.struct_fields(owner)
        if fields is None or name not in fields.names or name in fields.optional:
            return None
        return fields.types[fields.names.index(name)], owner.file, owner.start

    def variable(self, name, at, depth):
        """The type of a name used at an index: of the last `let` or
        parameter of that name that reaches it. None when a pattern or a
        closure may have bound it since."""
        item, text = self.item, self.file.text
        spots = self.places(name)
        for k in range(bisect.bisect_left(spots, at) - 1, -1, -1):
            first, end = spots[k], spots[k] + len(name)
            if first < item.body[0]:
                return self.parameter(name)
            if not LET_BEFORE.search(text, max(0, first - 40), first):
                if self.may_bind(first, end):
                    return None
                continue
            if first not in self.known:
                self.known[first] = self.bound_by(first, end, depth)
            ends, blocks, given_ = self.known[first]
            # Not the one whose block has ended, or whose own value this is.
            if ends < at < blocks:
                return given_
        return None

    def places(self, name):
        """Where a name that is no member stands in the function."""
        if name not in self.spots:
            start, text = self.item.start, self.file.text
            self.spots[name] = [start + at for at in treelib.places(text[start:self.item.body[1]], name) if text[start + at - 1] != "."]
        return self.spots[name]

    def bound_by(self, first, end, depth):
        """(where it ends, where its block does, the type) of a `let name`."""
        file, item, text = self.file, self.item, self.file.text
        blocks, k = block(file, first, item)[1], end
        while k < item.body[1] and text[k] not in "=;":
            k = file.pair.get(k, k) + 1 if text[k] in OPENING else k + 1
        stop = k
        while stop < item.body[1] and text[stop] != ";":
            stop = file.pair.get(stop, stop) + 1 if text[stop] in OPENING else stop + 1
        written, given_ = text[end:k].strip(), None
        if re.search(r"(?:\bif|\bwhile|&&)\s+let\s+(?:mut\s+)?$", text[max(0, first - 40):first]):
            pass
        elif written:
            if written[0] == ":" and not re.search(r"\b_\b", written):
                given_ = written[1:].strip(), file, first
        elif text[k] == "=":
            got = self.ends(stop, depth + 1)
            given_ = got[0] if got and got[1] == REFERENCE.match(text, k + 1).end() else None
        return stop, blocks, given_

    def parameter(self, name):
        listed, text = parameter_list(self.item), self.file.text
        for a, b in split(text, *listed, self.file.pair) if listed else ():
            match = re.compile(r"\s*(?:mut\s+)?%s\s*:(?!:)" % re.escape(name)).match(text, a, b)
            if match:
                return text[match.end():b].strip(), self.file, self.item.start
        return None

    def may_bind(self, first, end):
        """Whether a name stands where a pattern, a closure's parameter or
        a loop would bind it anew, and not surely in an expression."""
        text = self.file.text
        after = re.compile(r"\s*(=>|in\b|if\b|@|:(?!:)|[|,)}\]])").match(text, end)
        if not after:
            return False
        if after.group(1) in ("=>", "in", "if", "@", ":"):
            return True
        before = re.search(r"(?:([|,({\[&])|\b(mut|ref|for|box))\s*$", text[max(0, first - 20):first])
        if not before:
            return False
        # An argument of a call binds nothing; what else a list holds may.
        k = first - 1
        while k > self.item.body[0]:
            if text[k] == "|":
                return True
            if text[k] in OPENING:
                break
            k = closers(self.file).get(k, k) - 1 if text[k] in rustmap.CLOSING else k - 1
        caller = re.search(r"([a-z_]\w*|[!>])\s*$", text[max(0, k - 80):k])
        return text[k] == "{" or not caller or caller.group(1) in KEYWORDS or \
            text[k] == "[" and caller.group(1) != "!" or text[k] == "(" and bool(re.search(r"[A-Z]\w*\s*$", text[max(0, k - 80):k]))


def hidden_of_type(world, index, file, at, name, viewer):
    """The method of a call at its dot, when the text tells the type of the
    value it is called on, and every method of that name of just that type
    is not shown to the viewer; None otherwise."""
    hidden = hiders(world, index, name, file.path, viewer[0])
    item = function_at(file, at) if hidden else None
    if item is None:
        return None
    impl = enclosing(file, at) if file.text.endswith("self", at - 4, at) else None
    if impl is not None and impl.type and impl.type[-1] not in hidden:
        return None                             # self.name(): most of them
    got = Values.of(world, index, item).ends(at)
    owner = item_of(world, got[0]) if got else None
    if owner is None or owner.name not in hidden:
        return None
    made = methods_of(world, index, owner, name)
    if not made or any(owner.name in (around or "") for _, _, around, _ in index.get("deref", ())):
        return None
    for item in made:
        home = world.place(item.file.path)
        if not home or world.sees(world.scope(item.vis, home[0], home[1] + item.module), *viewer):
            return None
    return made[0].file.path, made[0].line(), made[0].vis


def hiders(world, index, name, path, crate):
    """The words of the impls that have a method of a name which a file may
    not see, told from the paths alone: asked before the types of the
    values, as most names have none."""
    key = ("hiders", path, name)
    if key not in world.memo:
        world.memo[key] = found = set()
        for where, _, around, text in index.get(name, ()):
            vis = re.match(r"\s*(pub(?:\([^)]*\))?)?", text).group(1) or ""
            own = crate.kind == "lib" and where.startswith(crate.folder + "/")
            if vis != "pub" and where != path and not (own and vis == "pub(crate)") and OWN_IMPL.match(around or "") \
                    and re.search(r"\bfn\b", text):
                found.update(slipslib.WORD.findall(around))
    return world.memo[key]


OWN_IMPL = re.compile(r"\s*(?:unsafe +)?impl\b(?!.*\bfor\b)")


def reach(world, crate, module, vis, item=None):
    """How far an item of a module is seen: () for the whole crate, the
    path of the module that sees it, or None for everywhere: its own
    visibility, narrowed by that of every module above it, unless the
    crate's root shows the `item` to all."""
    def path(vis, module):
        scope = world.scope(vis, crate, module)
        return None if scope is None else scope[1]
    seen = path(vis, module)
    for depth in range(1, len(module) + 1):
        above = crate.module(module[:depth - 1])
        made = above.names.get(module[depth - 1], ()) if above else ()
        mods = [item for item in made if isinstance(item, Item) and item.kind == "mod"]
        scopes = [path(item.vis, module[:depth - 1]) for item in mods] or [module[:depth - 1]]
        widest = min(scopes, key=lambda x: -1 if x is None else len(x))
        if widest is not None and (seen is None or len(widest) > len(seen)):
            seen = widest
    if seen is not None and vis == "pub" and item is not None and any(
            made is item for _, made in world.lookup(crate, (), item.name, OUTSIDE)[0]):
        return None
    return seen


OUTSIDE = (object(), ())            # another crate, which sees what is `pub`


def shown_by(world, crate, item):
    """How other crates get a type: "" by its name, else what gives it to
    them, a function or a field, also through an alias or another type; None
    when nothing does. Read as rustc's "reachable": a type that is `pub`
    in a private module is seen as far as what hands it out."""
    key = ("shown by", id(crate), item.file.path, item.start)
    if key in world.memo:
        return world.memo[key]
    seen, way = {}, []

    def ask(item):
        mark = ("shown by", id(crate), item.file.path, item.start)
        if mark in world.memo:
            return world.memo[mark]
        if mark in seen or len(way) > 12:
            return None
        seen[mark] = True
        home = world.place(item.file.path)
        if home is None or home[0] is not crate or item.vis != "pub" and item.kind != "type":
            return None
        if reach(world, crate, home[1] + item.module, item.vis, item) is None:
            world.memo[mark] = ""
            return ""
        way.append(item)
        got = next((name for name in givers(item) if name is not None), None)
        way.pop()
        if got is not None:
            world.memo[mark] = got
        return got

    def givers(item):
        for path in sorted(world.tree.files_with((item.name,), RUST)):
            home = world.place(path)
            if home is None or home[0] is not crate:
                continue
            file = world.file(path)
            for at in treelib.places(file.text, item.name):
                held = interface(file, at)
                if held is None or held is item or in_macro(file, at):
                    continue
                start = at - len(re.search(r"(?:\w+\s*::\s*)*$", file.text[max(0, at - 200):at]).group(0))
                if not any(made is item for made in world.resolve(file, start, names(file.text[start:at + len(item.name)])).items):
                    continue
                if held.owner is not None:                          # a method
                    of = [made for made in world.resolve(file, held.owner.start, held.owner.type).items
                          if made.kind in ("struct", "enum", "union")]
                    if len(of) == 1 and ask(of[0]) is not None:
                        yield f"{of[0].name}::{held.name}()"
                elif held.kind in ("fn", "const", "static"):
                    if reach(world, crate, home[1] + held.module, held.vis, held) is None:
                        yield held.name + "()" * (held.kind == "fn")
                else:
                    got = ask(held)
                    yield got if got is None else got or held.name
    got = ask(item)
    if got is None:                     # so none of those asked is shown
        world.memo.update((mark, None) for mark in seen if mark not in world.memo)
    return got


def interface(file, at):
    """The item whose interface an index is in, as one who sees the item
    sees it: a `pub` function's or method's parameters and result, a `pub`
    field, a variant, an alias; None for a body or what is not `pub`."""
    if id(file) not in INTERFACES:
        spans = []
        for item in (x for part in file.parts.values() for x in part.items):
            if item.macro or item.cfg or item.kind not in ("fn", "const", "static", "type", "struct", "enum", "union", "trait"):
                continue
            if item.kind == "struct" and not item.body:
                open_ = file.text.find("(", item.start, item.head)
                fields = [(open_ + 1, file.pair.get(open_, item.head))] if open_ >= 0 else []
            elif item.kind in ("struct", "union"):
                fields = [(item.body[0] + 1, item.body[1])] if item.body else []
            else:
                if item.kind == "trait" or item.vis != "pub" and item.kind in ("fn", "const", "static"):
                    continue            # a trait's functions below
                spans.append((item.start, item.body[1] if item.kind == "enum" and item.body else item.head, item))
                continue
            for start, end in fields:
                spans += [(a, b, item) for a, b in split(file.text, start, end, file.pair)
                          if re.match(r"pub\b(?!\s*\()", file.text[file.attributes(a, b)[0]:b].lstrip())]
        for impl in file.impls:
            if impl.item is not None and not impl.item.cfg and not impl.macro:
                spans += [(member.start, member.head, impl.item) for member in impl.members]
            elif impl.item is None and not impl.trait and impl.type and not impl.cfg and not impl.macro:
                spans += [(member.start, member.head, member) for member in impl.members
                          if member.kind == "fn" and member.vis == "pub" and not member.cfg]
        INTERFACES[id(file)] = spans
    return next((item for start, end, item in INTERFACES[id(file)] if start <= at < end), None)


INTERFACES = {}


def shy(world, files, want):
    """A function or field that shows a type which is seen less far than
    it: who sees the one cannot use what it gives."""
    out, later, done = [], [], set()

    def follow(item, seen, of):
        """Others get this one now: its own fields are looked at too."""
        crate, module = world.place(item.file.path)
        if item.macro or item.cfg or id(item) in done or item.vis != "pub" and item.kind != "type" \
                or reach(world, crate, module + item.module, item.vis, item) is None \
                or seen is not None and (of is None or shown_by(world, crate, of) is None):
            return
        done.add(id(item))
        if item.kind == "struct":
            later.append(item)
        elif item.kind == "type":               # what it stands for; the alias itself shows nothing
            for match in PATH.finditer(item.file.text, item.start, item.head):
                for made in world.resolve(item.file, match.start(), names(match.group(1))).items:
                    if made is not item and made.kind in ("struct", "type") and world.place(made.file.path)[0] is crate:
                        follow(made, None, None)

    def look(owner, file, start, end, seen, of=None, by=None):
        """The types of file.text[start:end], which `owner` shows as far as
        `seen`, and to other crates when they get its type, `of`. A type
        counts when its line does, or line `by`, where the owner's own
        visibility stands; without a `by`, always."""
        path = file.path
        crate = world.place(path)[0]
        for match in PATH.finditer(file.text, start, end):
            segments = names(match.group(1))
            line = file.line(match.start())
            if not segments[-1][:1].isupper() or segments[0] in file.generics or segments[0] == "Self" \
                    or not (by is None or want(path, line, line, (segments[-1],)) or want(path, by, by, ())) \
                    or re.compile(r"\s*(?:<[^<>]*>)?\s*=").match(file.text, match.end()):    # Iterator<Item = …>
                continue
            found = world.resolve(file, match.start(), segments)
            if found.external or found.rest or found.modules:
                continue
            kept = [item for item in found.items if item.kind in ("struct", "enum", "union", "trait", "type")]
            home = world.place(kept[0].file.path) if kept else None
            if not home or home[0] is not crate:
                continue
            if any(item.vis == "pub" or item.kind == "type" or item.macro or world.in_extern(item) or item.file.module_at(item.start)
                   for item in kept):
                if len(kept) == 1:
                    follow(kept[0], seen, of)
                continue
            item = kept[0]
            scope = world.scope(item.vis, *home)
            if scope is None:
                continue
            how = ""
            if seen is not None and seen[:len(scope[1])] == scope[1]:
                given = shown_by(world, crate, of) if of is not None else None
                if given is None:
                    continue
                how = f"; other crates get the {of.name} from {given}" if given else ""
            out.append(Finding([(path, line), (item.file.path, item.line())],
                               f"{owner} shows {item.name}, which is {item.vis or 'private'} and seen less far "
                               f"({item.file.path}:{item.line()}){how}", (path, owner, item.name)))

    def fields(item, by):
        file = item.file
        crate, module = world.place(file.path)
        for a, b in split(file.text, item.body[0] + 1, item.body[1], file.pair) if item.body else ():
            i, _ = file.attributes(a, b)
            field = re.compile(r"\s*(pub(?:\s*\([^)]*\))?)\s+(\w+)\s*:").match(file.text, i, b)
            if field:
                open_ = field.group(1) == "pub"
                seen = narrower(reach(world, crate, module + item.module, item.vis, item),
                                None if open_ else reach(world, crate, module + item.module, field.group(1)))
                look(f"{item.name}'s {field.group(2)}", file, field.end(), b, seen, item if open_ else None, by)
    for path in files:
        file, placed = world.file(path), world.place(path)
        if file is None or placed is None or placed[0].kind != "lib":
            continue
        crate, module = placed
        for inner, part in file.parts.items():
            for item in part.items:
                if item.macro or item.cfg:
                    continue
                if item.kind == "fn":
                    look(item.name + "()", file, item.start, item.head, reach(world, crate, module + inner, item.vis, item), None, item.line())
                elif item.kind == "struct":
                    fields(item, item.line())
        for impl in file.impls:
            if impl.trait or not impl.type or impl.macro:
                continue
            owner = [item for item in world.resolve(file, impl.start, impl.type).items if item.kind in ("struct", "enum", "union")]
            home = world.place(owner[0].file.path) if len(owner) == 1 else None
            if not home or home[0] is not crate:
                continue
            type_seen = reach(world, crate, home[1] + owner[0].module, owner[0].vis, owner[0])
            for item in impl.members:
                if item.kind == "fn" and item.vis and not item.cfg:
                    # A method is seen where its type is, whatever module its impl is in.
                    scope = world.scope(item.vis, crate, module + file.module_at(item.start))
                    look(f"{impl.type[-1]}::{item.name}()", file, item.start, item.head,
                         narrower(type_seen, None if scope is None else scope[1]), owner[0] if item.vis == "pub" else None, item.line())
    while later:
        fields(later.pop(), None)
    return out


def narrower(one, other):
    if one is None or other is None:
        return other if one is None else one
    return one if len(one) >= len(other) else other


# --------------------------------------------------------------- B: fields

GIVEN = re.compile(r"\s*(?:ref\s+|mut\s+)*(?:r#)?(\w+)\s*(?::(?!:)|$)")
LITERAL = re.compile(r"(?<![\w.:$'#])((?:(?:r#)?[A-Za-z_]\w*\s*::\s*)*[A-Z]\w*)\s*(?:::\s*<[^<>{};()]*>\s*)?\{")


def given(file, open_):
    """(the fields between an expression's or pattern's braces, whether it
    has a `..`); None when it is no list of fields."""
    found, rest = [], False
    close = file.pair.get(open_, open_)
    for a, b in split(file.text, open_ + 1, close, file.pair, angles=False):
        i, attrs = file.attributes(a, b)
        part = file.text[i:b]
        if part.lstrip().startswith(".."):
            rest = True
            continue
        match = GIVEN.match(part)
        if not match or rustmap.CFG.search(attrs):
            return None
        found.append(match.group(1))
    return found, rest


def aliased(world, item, depth=0):
    """The item a plain type alias stands for."""
    if item.kind != "type" or depth > 3:
        return item
    text = item.file.text[item.head:item.file.text.find(";", item.head)]
    match = re.match(r"[^=]*=\s*((?:\w+\s*::\s*)*\w+)\s*(?:<.*>)?\s*$", item.file.text[item.start:item.head] + text, re.S)
    if not match:
        return None
    found = world.resolve(item.file, item.start, names(match.group(1)))
    if found.external or len(found.items) != 1 or found.rest:
        return None
    return aliased(world, found.items[0], depth + 1)


def enclosing(file, at):
    """The innermost impl around an index."""
    best = None
    for impl in file.impls:
        if impl.body[0] < at < impl.body[1] and (best is None or impl.body[0] > best.body[0]):
            best = impl
    return best


def typed(world, file, at, path):
    """[(item, the names after it)] of a path to a type, through `Self` and
    aliases; None when it cannot be told."""
    if path[0] == "Self":
        impl = enclosing(file, at)
        if impl is None or not impl.type or impl.item:
            return None
        found = world.resolve(file, impl.start, impl.type)
        rest = path[1:]
    else:
        found = world.resolve(file, at, path)
        rest = found.rest
    if found.external or found.modules or not found.items:
        return None
    out = []
    for item in found.items:
        item = aliased(world, item)
        if item is None or item.macro:
            return None
        out.append((item, rest))
    return out


def shape_of(item, rest):
    """Fields of a struct or of an enum's variant; None for another."""
    if not rest:
        return rustmap.struct_fields(item)
    if len(rest) == 1:
        for variant in rustmap.variants(item):
            if variant.name == rest[0]:
                return variant.fields
    return None


def misfits(world, files, want):
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None:
            continue
        for match in LITERAL.finditer(file.text):
            at = match.start()
            if at in file.variant_spots():
                continue
            first = file.line(at)
            if not want(path, first, file.line(file.pair.get(match.end() - 1, at)),
                        re.findall(r"\w+", match.group(1)) + ["Self"] * ("Self" in match.group(1))):
                continue
            before = file.text[max(0, at - 60):at].rstrip()
            if in_macro(file, at) or BEFORE_TYPE.search(before) and not before.endswith("=>"):
                continue
            if before.endswith(":") and not inside_literal(file, at):
                continue
            got = given(file, match.end() - 1)
            if got is None:
                continue
            fields, rest = got
            segments = names(re.sub(r"\s+", "", match.group(1)))
            if len(segments) == 1 and segments[0] in file.generics:
                continue
            made = typed(world, file, at, segments)
            if not made:
                continue
            shapes_ = [(item, shape_of(item, after)) for item, after in made]
            if any(shape is None for _, shape in shapes_):
                continue
            missing = extra = None
            for item, shape in shapes_:
                lacks = [] if rest else [n for n in shape.names if n not in fields and n not in shape.optional]
                more = [n for n in fields if n not in shape.names]
                if not lacks and not more:
                    break
                missing, extra, owner = lacks, more, item
            else:
                what = " and ".join(text for text in (
                    f"without its {', '.join(missing)}" if missing else "",
                    f"with {', '.join(extra)}, which it has not" if extra else "") if text)
                out.append(Finding([(path, file.line(at)), (owner.file.path, owner.line())],
                                   f"{shown(segments)} {what} ({owner.file.path}:{owner.line()})",
                                   (path, segments, tuple(missing), tuple(extra))))
    return out


def inside_literal(file, at):
    """Whether `name: Type {` stands in a literal's braces, not in a
    signature: the bracket around it is a brace after a type's name."""
    text = file.text
    depth, k = 0, at - 1
    while k >= 0:
        char = text[k]
        if char in ")]}":
            depth += 1
        elif char in OPENING:
            if not depth:
                return char == "{" and bool(re.search(r"\w\s*$", text[max(0, k - 80):k])) \
                    and not re.search(r"\b(?:struct|enum|union|trait|impl|else|unsafe|loop)\b[^;{}]*$", text[max(0, k - 200):k])
            depth -= 1
        elif char == ";" and not depth:
            return False
        k -= 1
    return False


def check_b(after, before, sides):
    change = changes(after, before, sides)
    shaped = change.shapes()
    files = sorted(set(change.changed) | change.users(BUILT, shaped))
    return slipslib.new(misfits, after, before, sides, files, shaped | {"Self"})


BUILT = r"\b%s(\s*::\s*\w+)?\s*(::\s*<[^{}();]*>)?\s*\{"


# ------------------------------------------------------ C: one name, twice

LET = re.compile(r"\blet\s+(?:mut\s+)?([a-z_]\w*)\s*(?=[:=;])")


def functions(file):
    """{(impl's type, name, how many before of that name): item}."""
    out, count = {}, collections.Counter()
    if file is None:
        return out
    for item in sorted(file.functions(), key=lambda item: item.start):
        owner = shown(item.owner.type or ()) if item.owner else shown(item.module)
        out[(owner, item.name, count[(owner, item.name)])] = item
        count[(owner, item.name)] += 1
    return out


def lets(item):
    """{name: [index]} of a function's `let name`."""
    out = {}
    if item is not None and item.body:
        for match in LET.finditer(item.file.text, *item.body):
            out.setdefault(match.group(1), []).append(match.start())
    return out


def block(file, at, item):
    """The innermost braces around an index of a function."""
    best = item.body
    for match in re.compile(r"\{").finditer(file.text, item.body[0], at):
        close = file.pair.get(match.start(), 0)
        if close > at:
            best = (match.start(), close)
    return best


# What is written of a type: its text, the file and index its names are read
# from, and the heads (`fn f<F: Fn(u8)>(…)`) that may bound its parameters.
Written = collections.namedtuple("Written", "text file at heads")
FN_POINTER = re.compile(r"(?:for\s*<[^<>]*>\s*)?(?:unsafe\s+)?(?:extern\s*(?:\"[^\"]*\"\s*)?)?fn\s*\(")
FN_TRAIT = r"(?:for\s*<[^<>]*>\s*)?(?:\w+\s*::\s*)*(?:Async)?Fn(?:Mut|Once)?\s*\("
FN_OBJECT = re.compile(r"(?:dyn|impl)\s+(?:[^(]*\+\s*)?" + FN_TRAIT)
TYPE_PATH = re.compile(r"(?:::\s*)?((?:\w+\s*::\s*)*\w+)\s*(?:(?:::\s*)?<(.*)>)?", re.S)
BOUND_PATH = re.compile(r"((?:\w+\s*::\s*)*\w+)\s*(?:::\s*<[^(){}]*>\s*)?([({])")
VALUE_PATH = re.compile(r"((?:\w+\s*::\s*)*\w+)\s*(?:::\s*<[^(){}]*>\s*)?")
STEP = re.compile(r"\.\s*(\w+)\s*(?:::\s*<[^(){}]*>\s*)?")
BINDS = re.compile(r"\blet\s+|\bfor\s+(?!<)|(?:(?<=[(,={;>])|\bmove|\breturn)\s*\|(?=[^|;{}]+\|)")
POINTERS = {"Box", "Rc", "Arc"}
LISTS = {"Vec", "VecDeque", "HashSet", "BTreeSet"}
MAPS = {"HashMap", "BTreeMap"}
# Methods that give what they are called on, as far as its type is written
# here; one of a list's; and what an Option or a Result holds.
SAME = set("""as_ref as_mut as_deref as_deref_mut clone cloned copied to_owned to_vec as_slice take filter iter iter_mut
into_iter rev skip skip_while take_while by_ref borrow borrow_mut or or_else inspect await""".split())
ONE_OF = set("next next_back first last first_mut last_mut pop pop_front pop_back get get_mut nth find".split())
INSIDE = set("unwrap expect unwrap_or unwrap_or_default unwrap_or_else".split())


def bare(text):
    """A type's text without its references and parentheses."""
    while True:
        text = text.strip()
        reference = re.match(r"&\s*(?:'\w+\s*)?(?:mut\b)?", text)
        if reference:
            text = text[reference.end():]
        elif text.startswith("(") and rustmap.brackets(text)[0] == len(text) - 1 and len(listed(text)) == 1 \
                and not text[:-1].rstrip().endswith(","):
            text = text[1:-1]
        else:
            return text


def listed(text, start=1, end=-1):
    """The parts between a type's outer brackets."""
    return [text[a:b].strip() for a, b in split(text, start, len(text) + end, rustmap.brackets(text))]


def type_path(text):
    """(the names, [the arguments but lifetimes]) of a type's path."""
    match = TYPE_PATH.fullmatch(text)
    if not match:
        return None
    given_ = match.group(2) or ""
    return names(match.group(1)), [part for part in listed(given_, 0, 0) if not part.startswith("'")]


def top(file, at, end, stops):
    """The first index of a pattern outside brackets, or `end`."""
    look = re.compile(stops)
    while at < end:
        if look.match(file.text, at, end):
            return at
        at = file.pair.get(at, at) + 1 if file.text[at] in OPENING else at + 1
    return end


def let_parts(file, at, stop):
    """(the pattern's end, the `=` or `;` after it) of a `let` whose
    pattern starts at an index: between the two is its type, if any."""
    k, typed_ = at, None
    while k < stop and file.text[k] not in "=;":
        if file.text[k] == ":" and file.text[k + 1] != ":" and file.text[k - 1] != ":":
            typed_ = typed_ or k
        k = file.pair.get(k, k) + 1 if file.text[k] in OPENING else k + 1
    return typed_ or k, k


def let_scope(file, item, start, equals):
    """(the value's end, the braces its names are known in, whether an
    `if let`) of a `let` at an index."""
    outer = block(file, start, item)
    waits = re.search(r"\b(?:if|while|&&)\s+$|&&\s*$", file.text[max(0, start - 12):start])
    end = top(file, equals, outer[1], r"[;{]" if waits else ";")
    return end, (end, file.pair.get(end, end)) if waits else outer, bool(waits)


def binding(name):
    """Where a pattern binds a name, and names no field, path or call."""
    return re.compile(r"(?<![\w:.])%s\b(?!\s*(?:::|[({:!]))" % name)


def heads_of(item):
    """What is written of a function's or type's parameters."""
    out = (item.file.text[item.start:item.head],)
    return out + (item.file.text[item.owner.start:item.owner.body[0]],) if item.owner else out


class Bound:
    """What is written of the type of a name that a pattern binds, to tell a
    value that is a function and is bound to be called from one that hides
    a function (mitcad#6863). Each step gives the types it may be, none
    when the text does not say."""

    def __init__(self, world):
        self.world = world

    # -- types ------------------------------------------------------------

    def forms(self, written, depth=0):
        """A type without references, then what its Box, Rc or Arc holds
        and its alias stands for."""
        written = written._replace(text=bare(written.text))
        yield written
        path = type_path(written.text)
        if path is None or depth > 6:
            return
        inner = [written._replace(text=path[1][0])] if path[0][-1] in POINTERS and path[1] else self.alias(written, path[0])
        for one in inner:
            yield from self.forms(one, depth + 1)

    def alias(self, written, path):
        file, starts = written.file, []
        if len(path) == 1:
            starts = [(file, start, end) for start, end, name, use in file.locals()
                      if name == path[0] and use is None and start < written.at < end]
        if not starts:
            found = self.world.resolve(file, written.at, path)
            starts = [(item.file, item.start, len(item.file.text)) for item in found.items
                      if item.kind == "type" and not found.rest]
        out = []
        for where, start, end in starts:
            made = re.compile(r"\btype\s+(?:r#)?%s\s*(?:<[^=;]*>)?\s*=" % path[-1]).search(where.text, start, end)
            if made:
                out.append(Written(where.text[made.end():top(where, made.end(), end, ";")], where, start, ()))
        return out

    def called(self, written, around):
        """Whether a value of a type is called like a function."""
        for form in self.forms(written):
            if FN_POINTER.match(form.text) or FN_OBJECT.match(form.text):
                return True
            if re.fullmatch(r"[A-Z]\w*", form.text):
                bounds = re.compile(r"\b%s\s*:\s*(?:[^,(){}]*\+\s*)?%s" % (form.text, FN_TRAIT))
                if any(bounds.search(head) for head in form.heads + around):
                    return True
        return False

    def argument(self, types, wrappers, k=0):
        """The k-th argument of the Option, Result, … among some types."""
        out = []
        for written in types:
            for form in self.forms(written):
                path = type_path(form.text)
                if path and path[0][-1] in wrappers and len(path[1]) > k:
                    out.append(form._replace(text=path[1][k]))
        return out

    def element(self, types):
        out = self.argument(types, LISTS) + self.argument(types, MAPS, 1)
        for written in types:
            out += [form._replace(text=re.split(r";[^;]*$", form.text[1:-1])[0]) for form in self.forms(written)
                    if form.text.startswith("[")]
        return out

    def of_tuple(self, types, k, count, rest):
        out = []
        for written in types:
            for form in self.forms(written):
                if form.text.startswith("("):
                    out += [form._replace(text=text) for text in nth_of(listed(form.text), k, count, rest)]
        return out

    def shapes(self, file, at, path):
        """[(the fields' names or None, their types)] of the struct or
        variant that a path names."""
        out = []
        for item, rest in typed(self.world, file, at, path) or ():
            fields, types = None, []
            if item.kind == "enum" and len(rest) == 1:
                for variant in rustmap.variants(item):
                    if variant.name == rest[0]:
                        fields, types = variant.fields and variant.fields.names, variant.types
            elif item.kind in ("struct", "union") and not rest:
                named = rustmap.struct_fields(item)
                fields, types = (named.names, named.types) if named else (None, tuple_types(item))
            out.append((fields, [Written(text, item.file, item.start, heads_of(item)) for text in types]))
        return out

    # -- patterns ---------------------------------------------------------

    def of_pattern(self, file, start, end, types, name):
        """The types of a name in a pattern whose value has some types."""
        text = file.text
        start = re.compile(r"(?:\s|&|\||\bmut\b|\bref\b)*").match(text, start, end).end()
        end = start + len(text[start:end].rstrip())
        look = binding(name)
        if not look.search(text, start, end):
            return []
        bar = top(file, start, end, r"\|")
        if bar < end:
            return self.of_pattern(file, start, bar, types, name) + self.of_pattern(file, bar + 1, end, types, name)
        whole = re.compile(r"(\w+)\s*@").match(text, start, end)
        if whole:
            return types if whole.group(1) == name else self.of_pattern(file, whole.end(), end, types, name)
        if text[start:end] == name:
            return types
        path = BOUND_PATH.match(text, start, end)
        open_ = path.end() - 1 if path else start
        if text[open_] not in OPENING:
            return []
        parts = split(text, open_ + 1, file.pair.get(open_, end), file.pair)
        k = next((k for k, (a, b) in enumerate(parts) if look.search(text, a, b)), None)
        if k is None:
            return []
        a, b = parts[k]
        rest = next((k for k, (x, y) in enumerate(parts) if text[x:y].strip() == ".."), None)
        if path is None and text[open_] == "[":
            inner = self.element(types)
        elif path is None and len(parts) == 1 and not text[open_:end - 1].rstrip().endswith(","):
            inner = types
        elif path is None:
            inner = self.of_tuple(types, k, len(parts), rest)
        elif path.group(2) == "{":
            field = GIVEN.match(text, file.attributes(a, b)[0], b)
            if not field:
                return []
            a = field.end() if text[field.end() - 1] == ":" else field.start(1)
            inner = [types_[fields.index(field.group(1))] for fields, types_ in self.shapes(file, start, names(path.group(1)))
                     if fields and field.group(1) in fields]
        elif names(path.group(1))[-1] in ("Some", "Ok", "Err"):
            last = names(path.group(1))[-1]
            inner = self.argument(types, {"Option"} if last == "Some" else {"Result"}, int(last == "Err"))
        else:
            inner = [one for fields, types_ in self.shapes(file, start, names(path.group(1))) if fields is None
                     for one in nth_of(types_, k, len(parts), rest)]
        return self.of_pattern(file, a, b, inner, name)

    # -- values -----------------------------------------------------------

    def of_value(self, file, item, start, end, depth=0):
        """The types of an expression: a name, and the fields, calls and
        `?` after it."""
        text = file.text
        start = re.compile(r"(?:\s|&|\*|\bmut\b)*").match(text, start, end).end()
        end = start + len(text[start:end].rstrip())
        if start >= end or depth > 6:
            return []
        if text[start] == "(":
            k = file.pair.get(start, end)
            types, k = self.of_value(file, item, start + 1, k, depth + 1), k + 1
        else:
            path = VALUE_PATH.match(text, start, end)
            if not path:
                return []
            k = path.end()
            if text[k:k + 1] == "(" and k < end:
                types, k = self.given_by(file, start, names(path.group(1))), file.pair.get(k, end) + 1
            else:
                types = self.of_name(file, item, start, names(path.group(1)), depth)
        while k < end:
            step = STEP.match(text, k, end)
            if text[k].isspace():
                k += 1
            elif text[k] == "?":
                types, k = self.argument(types, {"Option", "Result"}), k + 1
            elif text[k] == "[":
                types, k = self.element(types), file.pair.get(k, end) + 1
            elif step and text[step.end():step.end() + 1] == "(" and step.end() < end:
                types, k = self.of_method(file, types, step.group(1)), file.pair.get(step.end(), end) + 1
            elif step:
                types, k = types if step.group(1) == "await" else self.of_field(file, types, step.group(1)), step.end()
            else:
                return []
        return types

    def of_name(self, file, item, at, path, depth):
        if path == ("self",):
            return [Written("Self", file, item.start, heads_of(item))]
        if len(path) == 1:
            local = self.of_local(file, item, at, path[0], depth)
            if local is not None:
                return local
        found = self.world.resolve(file, at, path) if path[0] != "Self" else None
        made = found.items if found and not found.rest else [
            member for holder, rest in typed(self.world, file, at, path) or () if len(rest) == 1
            for member in own_members(holder, file, rest[0])]
        out = []
        for one in made:
            text = one.file.text
            if one.kind == "fn":
                out.append(Written("fn()", one.file, one.start, ()))
            elif one.kind in ("const", "static"):
                colon = text.find(":", one.start, one.head)
                if colon > 0:
                    out.append(Written(text[colon + 1:top(one.file, colon, one.head, "=")], one.file, one.start, heads_of(one)))
        return out

    def of_local(self, file, item, at, name, depth):
        """The types of a function's own name at an index; None when the
        function binds none of that name before it."""
        text, look, heads = file.text, binding(name), heads_of(item)
        for bind in reversed(list(BINDS.finditer(text, item.body[0], at))):
            start, word = bind.end(), bind.group(0).strip()
            if word == "let":
                pattern, equals = let_parts(file, start, item.body[1])
                if not look.search(text, start, pattern):
                    continue
                end, scope, waits = let_scope(file, item, bind.start(), equals)
                if not end < at < scope[1]:
                    continue
                types = self.of_let(file, item, pattern, equals, end, waits, depth + 1)
                return self.of_pattern(file, start, pattern, types, name)
            if word == "for":
                pattern = top(file, start, item.body[1], r"\bin\b")
                end = top(file, pattern, item.body[1], r"\{")
                if not look.search(text, start, pattern) or not end < at < file.pair.get(end, end):
                    continue
                types = self.element(self.of_value(file, item, pattern + 2, end, depth + 1))
                return self.of_pattern(file, start, pattern, types, name)
            close = text.find("|", start)
            if close > at or not block(file, bind.start(), item)[1] > at:
                continue
            for a, b in split(text, start, close, file.pair):
                colon = top(file, a, b, r"(?<!:):(?!:)")
                if look.search(text, a, colon):
                    return self.of_pattern(file, a, colon, [Written(text[colon + 1:b], file, a, heads)] if colon < b else [], name)
        open_ = parameters_open(item)
        for a, b in split(text, open_ + 1, file.pair.get(open_, open_), file.pair) if open_ else ():
            colon = top(file, a, b, r"(?<!:):(?!:)")
            if colon < b and look.search(text, a, colon):
                return self.of_pattern(file, a, colon, [Written(text[colon + 1:b], file, item.start, heads)], name)
        return None

    def of_let(self, file, item, pattern, equals, end, waits, depth=0):
        """The types of a `let`'s value: as written, or read from it."""
        if pattern < equals:
            return [Written(file.text[pattern + 1:equals], file, equals, heads_of(item))]
        first = re.compile(r"(?:\s|&)*").match(file.text, equals + 1, end).end()
        return self.of_value(file, item, first, top(file, first, end, "&&" if waits else r"\belse\b"), depth)

    def of_field(self, file, types, name):
        out = []
        if name.isdigit():
            out = self.of_tuple(types, int(name), 0, None)
        for written in types:
            for form in self.forms(written):
                path = type_path(form.text)
                for fields, held_ in self.shapes(form.file, form.at, path[0]) if path else ():
                    if fields and name in fields:
                        out.append(held_[fields.index(name)])
                    elif fields is None and name.isdigit():
                        out += held_[int(name):int(name) + 1]
        if out or name.isdigit():
            return out
        # Whose field it is the text does not say: every struct's of that name.
        for near in self.near(file, r"\b%s\s*:(?!:)", name):
            for item in (item for part in near.parts.values() for item in part.items):
                fields = rustmap.struct_fields(item)
                if fields and name in fields.names:
                    out.append(Written(fields.types[fields.names.index(name)], near, item.start, heads_of(item)))
        return out

    def near(self, file, pattern, name):
        """The files of a file's crate and of those it needs, with a line
        where a name stands as a pattern says."""
        crate = self.world.place(file.path)[0]
        crates = [crate] + [self.world.libraries.get(folder) for folder in crate.deps.values()]
        for path in sorted(self.world.tree.grep(pattern, (name,), RUST)):
            placed = self.world.place(path)
            if placed and any(placed[0] is one for one in crates):
                yield self.world.file(path)

    def given_by(self, file, at, path):
        """What a function that a path names gives."""
        found = self.world.resolve(file, at, path) if path[0] != "Self" else None
        if found and not found.rest:
            return [one for item in found.items if item.kind == "fn" for one in result(item)]
        return [one for holder, rest in typed(self.world, file, at, path) or () if len(rest) == 1
                for item in own_members(holder, file, rest[0]) if item.kind == "fn" for one in result(item)]

    def of_method(self, file, types, name):
        """What `.name(…)` gives: a method of the type's own, else the
        standard library's, else every method of ours of that name."""
        out = []
        for written in types:
            for form in self.forms(written):
                path = type_path(form.text)
                for holder, rest in (typed(self.world, form.file, form.at, path[0]) or ()) if path else ():
                    out += [one for item in own_members(holder, file, name) if item.kind == "fn" and not rest for one in result(item)]
        if out:
            return out
        if name in SAME:
            return types
        if name in ONE_OF:
            return [one._replace(text=f"Option<{one.text}>") for one in self.element(types)]
        if name in ("values", "values_mut", "into_values"):
            return [one._replace(text=f"[{one.text}]") for one in self.argument(types, MAPS, 1)]
        if name == "remove":
            return self.argument(types, LISTS) + [one._replace(text=f"Option<{one.text}>") for one in self.argument(types, MAPS, 1)]
        if name in INSIDE:
            return self.argument(types, {"Option", "Result"})
        if name in ("ok", "ok_or", "ok_or_else"):
            into = "Option<%s>" if name == "ok" else "Result<%s, ()>"
            return [one._replace(text=into % one.text) for one in self.argument(types, {"Option", "Result"})]
        if name in KNOWN:
            return []
        return [one for near in self.near(file, r"\bfn\s+%s\b", name) for impl in near.impls for item in impl.members
                if item.name == name and item.kind == "fn" for one in result(item)]

    def is_function(self, file, item, start, name):
        """Whether the value that a `let` at an index binds to a name is
        itself a function."""
        begin = re.compile(r"let\s+").match(file.text, start).end()
        pattern, equals = let_parts(file, begin, item.body[1])
        end, _, waits = let_scope(file, item, start, equals)
        types = self.of_let(file, item, pattern, equals, end, waits)
        return any(self.called(one, heads_of(item)) for one in self.of_pattern(file, begin, pattern, types, name))


def nth_of(parts, k, count, rest):
    """[the k-th of some parts], for a pattern of `count` with a `..` at
    `rest`."""
    if rest is not None and k > rest:
        k += len(parts) - count
    return parts[k:k + 1] if k >= 0 else []


def own_members(holder, file, name):
    """The members of a type of ours, from its own file and one that uses it."""
    return [item for where in ([file] if file is holder.file else [holder.file, file]) for impl in where.impls
            if impl.type and impl.type[-1] == holder.name for item in impl.members if item.name == name]


def after_name(item, word):
    """The index after an item's name and its <...>."""
    text = item.file.text
    named = re.compile(r"\b%s\s+(?:r#)?\w+\s*" % word).search(text, item.start, item.head)
    if not named:
        return None
    k = named.end()
    if text[k:k + 1] == "<":
        depth, k = 1, k + 1
        while k < item.head and depth:
            depth += {"<": 1, ">": 0 if text[k - 1] == "-" else -1}.get(text[k], 0)
            k += 1
    return re.compile(r"\s*").match(text, k).end()


def parameters_open(item):
    """The index of the `(` of a function's parameters."""
    k = after_name(item, "fn")
    return k if k is not None and item.file.text[k:k + 1] == "(" else None


def tuple_types(item):
    """[the type's text] of a tuple struct."""
    k = after_name(item, "struct")
    if k is None or item.file.text[k:k + 1] != "(":
        return []
    shown_ = re.compile(r"\s*(?:pub\b(?:\s*\(\s*(?:crate|super|self|in\b[^)]*)\s*\))?)?\s*")
    return [item.file.text[shown_.match(item.file.text, item.file.attributes(a, b)[0], b).end():b].strip()
            for a, b in split(item.file.text, k + 1, item.file.pair.get(k, k), item.file.pair)]


def result(item):
    """[the type] a function gives."""
    open_ = parameters_open(item)
    text = item.file.text
    arrow = re.compile(r"\s*->").match(text, item.file.pair.get(open_, item.head) + 1, item.head) if open_ else None
    if not arrow:
        return []
    return [Written(re.split(r"\bwhere\b", text[arrow.end():item.head])[0], item.file, item.start, heads_of(item))]


def hides(world, files, want):
    """A value of a function that hides the module's function of its name,
    which the same block calls; not one that is a function itself."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None:
            continue
        for item in file.functions():
            if not item.body:
                continue
            first = file.line(item.start)
            if not want(path, first, file.line(item.body[1]), ()):
                continue
            for match in re.compile(r"\blet\s+").finditer(file.text, *item.body):
                stop, k = let_parts(file, match.end(), item.body[1])
                pattern = file.text[match.end():stop]
                if file.text[k] != "=":
                    continue
                if not re.search(r"[({\[]", pattern) or in_macro(file, match.start()):
                    continue
                end, outer, _ = let_scope(file, item, match.start(), k)
                for bound in re.finditer(r"(?<![\w:.])([a-z_]\w*)\b(?!\s*(?:::|[({:!]))", pattern):
                    name = bound.group(1)
                    if name in KEYWORDS or len(name) < 2 and name == "_":
                        continue
                    call = re.compile(r"(?<![\w.:])%s\s*\(" % name).search(file.text, max(end, match.end()), outer[1])
                    if not call or re.search(r"\bfn\s+$", file.text[max(0, call.start() - 8):call.start()]):
                        continue
                    placed = world.place(path)
                    found = world.follow((name,), placed[0], placed[1] + item.module)
                    made = [x for x in found.items if x.kind == "fn"]
                    if not made or re.search(r"\blet\s+(?:mut\s+)?%s\b" % name, file.text[end:call.start()]) \
                            or Bound(world).is_function(file, item, match.start(), name):
                        continue
                    out.append(Finding([(path, file.line(match.start())),
                                        (path, file.line(call.start()))],
                                       f"{name} is a value here and hides the function {name}() that line "
                                       f"{file.line(call.start())} calls", (path, item.name, name)))
    return out


GROWS = re.compile(r"\blet\s+mut\s+(\w+)\s*(?::[^=;]*?\b(?:Vec|String|VecDeque|HashMap|HashSet|BTreeMap|BTreeSet)\b[^=;]*)?=\s*"
                   r"(?:(?:\w+::)*(?:Vec|String|VecDeque|HashMap|HashSet|BTreeMap|BTreeSet)\s*::|vec!)")
WRITES = r"\.\s*(?:push|push_str|push_back|push_front|extend|extend_from_slice|insert|append|clear|truncate|retain)\s*\("
GROWN = r"(?<![\w.:])%s\s*" + WRITES
# What may give a list to write into, whose binding needs no `mut`.
GIVES_MUT = re.compile(r"mut\b|_mut\s*\(|\bentry\s*\(|or_(?:default|insert)|\block\s*\(|\bborrow|\bRefCell|\bMutex|\bCell\b")


def hidden_lists(world, files, want):
    """A value that hides the list which the same block then writes to."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None:
            continue
        for item in functions(file).values():
            if not item.body or not want(path, file.line(item.start), file.line(item.body[1]), ()):
                continue
            for grows in GROWS.finditer(file.text, *item.body):
                name = grows.group(1)
                outer = block(file, grows.start(), item)
                for bound_ in re.compile(r"\blet\s+(mut\s+)?%s\s*(?::[^=;]*)?=(?!=)" % name).finditer(file.text, grows.end(), outer[1]):
                    end = after_let(file, bound_.start(), outer[1])
                    given_ = file.text[bound_.start():end]
                    if bound_.group(1) or GIVES_MUT.search(given_) or in_macro(file, bound_.start()) \
                            or re.search(r"\b(?:if|while)\s+$|&&\s*$", file.text[max(0, bound_.start() - 12):bound_.start()]):
                        continue
                    inner = block(file, bound_.start(), item)
                    wrote = re.compile(GROWN % name).search(file.text, end, inner[1])
                    if not wrote or re.search(r"\blet\s+(?:mut\s+)?%s\b" % name, file.text[end:wrote.start()]) \
                            or re.search(r"\|[^|;{}]*\b%s\b[^|;{}]*\|" % name, file.text[end:wrote.start()]):
                        continue
                    out.append(Finding([(path, file.line(bound_.start())), (path, file.line(wrote.start()))],
                                       f"{name} hides the list {name} of line {file.line(grows.start())}, which line "
                                       f"{file.line(wrote.start())} means to write to", (path, item.name, name, "list")))
                    break
    return out


def after_let(file, at, stop):
    """The index of a statement's `;`."""
    while at < stop and file.text[at] != ";":
        at = file.pair.get(at, at) + 1 if file.text[at] in OPENING else at + 1
    return at


def check_c(after, before, sides):
    change = changes(after, before, sides)
    out = slipslib.new(hides, after, before, sides, change.changed) \
        + slipslib.new(hidden_lists, after, before, sides, change.changed)
    if not sides.merged:
        return out
    line = slipslib.merges(sides.root, sides.base, sides.head)
    for path in change.changed:
        if not before.tree.key(path):
            continue
        old = functions(before.file(path))
        file = after.file(path)
        for key, item in functions(file).items():
            if key not in old:
                continue
            was, now = lets(old[key]), lets(item)
            for name, places in now.items():
                if len(places) < 2 or len(places) <= len(was.get(name, ())) or name.startswith("_"):
                    continue
                numbers = [file.line(at) for at in places]
                lines = file.raw.split("\n")
                by = [slipslib.brought(sides.root, line, path, lines[n - 1]) for n in numbers]
                blocks = [block(file, at, item) for at in places]
                for k in range(1, len(places)):
                    # The second must be able to hide the first.
                    if by[k] == by[0] or not by[k] or not by[0] or not blocks[0][0] <= blocks[k][0] < blocks[0][1]:
                        continue
                    # To hide a value is no fault, nor is one made from it
                    # (`let own = more(own);`); a line of the first one's
                    # branch that reads the other's is.
                    end = after_let(file, places[k], blocks[k][1])
                    read = re.compile(r"(?<![\w.:'])%s\b(?!\s*:(?!:))" % name)
                    if len(read.findall(file.text, places[k], end)) > 1:
                        continue
                    uses = read.finditer(file.text, end, blocks[k][1])
                    reads = {file.line(use.start()) for use in uses}
                    if any(slipslib.brought(sides.root, line, path, lines[n - 1]) == by[0] for n in sorted(reads)):
                        out.append(Finding([(path, numbers[k]), (path, numbers[0])],
                                           f"{item.name}() has two values named {name}, from two branches (line "
                                           f"{numbers[0]})", (path, item.name, name)))
                        break
    return out


# ----------------------------------------------------- D: defined twice

SPACE = {"struct": "type", "enum": "type", "union": "type", "trait": "type", "type": "type", "mod": "type",
         "fn": "value", "const": "value", "static": "value", "macro": "macro"}


def same_args(one, two):
    """Whether two inherent impls of one type can be for the same type."""
    def general(impl):
        return all(word in impl.generics or word.startswith("'") for word in re.findall(r"'?\w+", impl.args))
    return one.args == two.args or general(one) or general(two)


def twice(world, files, index, want):
    out, done = [], set()

    def tell(name, one, two, what):
        out.append(Finding([(two.file.path, two.line()), (one.file.path, one.line())],
                           f"{what} (first in {one.file.path}:{one.line()})", (name, what)))
    for path in files:
        file, placed = world.file(path), world.place(path)
        if file is None or placed is None:
            continue
        crate, base = placed
        for inner, part in file.parts.items():
            module = crate.module(base + inner)
            if module is None or world.is_bridge(crate, module.path):
                continue
            above = crate.module(module.path[:-1]) if module.path else None
            files_of = {source for source, _ in above.children.get(module.path[-1], ())} if above else ()
            key = (id(crate), module.path, path if len(files_of) > 1 else None)
            if key in done:
                continue
            done.add(key)
            for name, made in module.names.items():
                if len(files_of) > 1:
                    # A file each under a cfg of its own: another module each.
                    made = [item for item in made if item.file is file]
                spaces = {}
                for item in made:
                    if item.cfg or (isinstance(item, Item) and item.macro):
                        continue
                    if isinstance(item, Item):
                        space = SPACE.get(item.kind)
                    else:
                        found = world.follow(item.path, crate, module.path)
                        kinds = {SPACE.get(x.kind) for x in found.items} if not found.rest else set()
                        if found.modules:
                            kinds.add("type")
                        if len(kinds) != 1 or found.external:
                            space = ("path", item.path)
                        else:
                            space = kinds.pop()
                    if space in spaces and not (spaces[space].file is item.file and spaces[space].start == item.start
                                                and isinstance(item, Item)):
                        tell((crate.name, module.path, name), spaces[space], item,
                             f"{name} is {'imported' if not isinstance(item, Item) and not isinstance(spaces[space], Item) else 'defined'}"
                             " twice in one module")
                    spaces.setdefault(space, item)
        for impl in file.impls:
            if impl.trait or not impl.type or impl.macro or impl.cfg:
                continue
            for member in impl.members:
                if member.kind not in ("fn", "const") or member.cfg or \
                        not want(path, member.line(), member.line(), ()):
                    continue
                others = [entry for entry in index.get(member.name, ()) if entry[2] and "impl" in entry[2]
                          and re.search(r"\b%s\b" % impl.type[-1], entry[2]) and (entry[0], entry[1]) != (path, member.line())]
                for where, _, _, _ in others[:20]:
                    other = world.file(where)
                    for impl2 in other.impls:
                        if impl2.trait or impl2.type is None or impl2.type[-1] != impl.type[-1] or impl2.cfg or impl2.macro:
                            continue
                        for member2 in impl2.members:
                            if member2.name != member.name or member2.kind != member.kind or member2.cfg or \
                                    (where, member2.start) == (path, member.start) or not same_args(impl, impl2):
                                continue
                            placed2 = world.place(where)
                            if placed2 is None or placed2[0] is not crate:
                                continue
                            one = world.resolve(file, impl.start, impl.type)
                            two = world.resolve(other, impl2.start, impl2.type)
                            if one.external or two.external or not one.items or \
                                    {id(x) for x in one.items} != {id(x) for x in two.items}:
                                continue
                            first, second = sorted((member, member2), key=lambda x: (x.file.path, x.start))
                            tell((crate.name, impl.type[-1], member.name), first, second,
                                 f"{impl.type[-1]}::{member.name} is defined twice")
        for part in file.parts.values():
            for item in part.items:
                fields = rustmap.struct_fields(item) if not item.macro else None
                listed = fields.names if fields else [v.name for v in rustmap.variants(item) if not v.cfg] \
                    if item.kind == "enum" and not item.macro else []
                for name, count in collections.Counter(listed).items():
                    if count > 1 and not (fields and name in fields.optional):
                        out.append(Finding([(path, item.line())], f"{item.name} has {name} twice", (path, item.name, name)))
    return out


def check_d(after, before, sides):
    change = changes(after, before, sides)
    return slipslib.new(lambda world, files, want: twice(world, files, change.index(world), want), after, before, sides, change.changed)


# --------------------------------------------------------- E: changed calls

def arguments(file, open_):
    close = file.pair.get(open_)
    if close is None:
        return None
    if "$" in file.text[open_:close]:
        return None
    parts = split(file.text, open_ + 1, close, file.pair, angles=False)
    return sum(1 for a, b in parts if not rustmap.CFG.search(file.attributes(a, b)[1]))


def members_of(world, index, type_, name):
    """[Item] of the members `name` of a type of that name; None when a
    trait or a macro may give it."""
    key = ("members", type_, name)
    if key not in world.memo:
        world.memo[key] = read_members(world, index, type_, name)
    return world.memo[key]


def read_members(world, index, type_, name):
    out = []
    for path, _, holder, _ in index.get(name, ()):
        if holder is None or type_ not in holder and " trait " not in " " + holder and " for " not in holder:
            continue
        if re.match(r"\s*(?:pub(?:\([^)]*\))? +|unsafe +)*trait\b", holder):
            return None
        if not re.search(r"\b%s\b" % re.escape(type_), holder):
            if re.match(r"\s*(?:unsafe +)?impl\s*<.*\bfor\s+\w\b", holder):
                return None
            continue
        for impl in world.file(path).impls:
            if impl.type and impl.type[-1] == type_:
                out += [item for item in impl.members if item.name == name]
    return out


OWN = ("crate", "self", "super", "Self")
TAIL = re.compile(r"\s*(?:::\s*<)?")
NO_CALL = re.compile(r"(?:\bfn|\bmod|\buse|#\s*\[|::)\s*\Z")


def calls(world, files, index, want):
    """Calls through a path: the number of arguments, and names that a type
    has not."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None:
            continue
        for match in slipslib.matches(PATH, file.text, want.spans(path, file.text)):
            end = match.end()
            if file.text[end:end + 1] not in ("(", ":", " ", "\n") and "::" not in match.group(1):
                continue                        # a value: most of them
            segments = names(match.group(1))
            if segments[0] in rustmap.STANDARD or segments[0] in KEYWORDS and segments[0] not in OWN or \
                    len(segments) == 1 and segments[0][:1].isupper():
                continue
            tail = TAIL.match(file.text, end)
            turbofish = tail.group(0).strip()
            if turbofish:
                depth, k = 1, tail.end()
                while k < len(file.text) and depth:
                    depth += {"<": 1, ">": 0 if file.text[k - 1] == "-" else -1}.get(file.text[k], 0)
                    k += 1
                end = k
            called = file.text[end:end + 1] == "("
            if (len(segments) == 1 and not called) or in_macro(file, match.start()):
                continue
            first = file.line(match.start())
            if not want(path, first, file.line(file.pair.get(end, end)) if called else first, segments):
                continue
            if file.text[max(0, match.start() - 12):match.start()].rstrip().endswith(("fn", "mod", "use", "[", "::")) and \
                    NO_CALL.search(file.text, max(0, match.start() - 12), match.start()):
                continue
            if len(segments) == 1:
                if bound(file, segments[0]):
                    continue
                found = world.resolve(file, match.start(), segments)
                made = [item for item in found.items if item.kind == "fn"]
                if found.external or len(made) != len(found.items) or not made:
                    continue
                count_fits(file, path, match.start(), end, segments, made, out)
                continue
            if segments[0] == "Self" and enclosing(file, match.start()) is not None \
                    and enclosing(file, match.start()).item is not None:
                continue
            found = None if segments[0] == "Self" else world.resolve(file, match.start(), segments)
            if found is None or found.rest:
                made = typed(world, file, match.start(), segments)
            else:
                made = [item for item in found.items if item.kind == "fn"]
                if called and made and not found.external and len(made) == len(found.items):
                    count_fits(file, path, match.start(), end, segments, made, out)
                continue
            if not made or any(not rest for _, rest in made):
                continue
            item, rest = made[0]
            if len(made) > 1 or len(rest) != 1 or item.kind not in ("struct", "enum") or item.macro:
                continue
            name = rest[0]
            if item.kind == "enum" and any(v.name == name for v in rustmap.variants(item)):
                continue
            entries = index.get(name)
            if name in KNOWN and not entries:
                continue
            made = members_of(world, index, item.name, name)
            if made is None:
                continue
            if not made:
                if name in KNOWN or has_macro_impl(item):
                    continue
                out.append(Finding([(path, file.line(match.start())), (item.file.path, item.line())],
                                   f"{item.name} has no {name} ({item.file.path}:{item.line()})", (path, item.name, name)))
                continue
            functions_ = [x for x in made if x.kind == "fn"]
            if called and functions_ and len(functions_) == len(made):
                count_fits(file, path, match.start(), end, segments, functions_, out)
    return out


def has_macro_impl(item):
    """Whether a macro may give the type members."""
    return any(word in item.attrs for word in ("clap", "Parser", "cxx", "bitflags", "wasm")) or \
        any(impl.macro and impl.type and impl.type[-1] == item.name for impl in item.file.impls)


def without_uses(file):
    """The text without the imports, whose lists look like patterns."""
    if id(file) not in PLAIN_TEXT:
        PLAIN_TEXT[id(file)] = re.sub(r"\buse\s+[^;]+;", ";", file.text)
    return PLAIN_TEXT[id(file)]


PLAIN_TEXT = {}


def bound(file, name):
    """Whether a name is a value of the function around: a parameter, a
    `let` or a closure's."""
    key = (id(file), name)
    if key not in BOUND:
        BOUND[key] = bool(re.search(r"(?:\b(?:let|mut|ref|for)\s+(?:mut\s+)?|[|(,{\[&]\s*(?:mut\s+)?)%s\s*(?:[|,:)=}\]]|\bin\b)(?!:)"
                                    % re.escape(name), without_uses(file)))
    return BOUND[key]


BOUND = {}


def count_fits(file, path, at, open_, segments, made, out):
    given_ = arguments(file, open_)
    wanted = [rustmap.parameters(item) for item in made]
    if given_ is None or any(x is None for x in wanted) or any(item.macro for item in made):
        return
    takes = {count + own for own, count in wanted}
    if given_ in takes:
        return
    item = made[0]
    out.append(Finding([(path, file.line(at)), (item.file.path, item.line())],
                       f"{shown(segments)}() is given {given_}, but takes {' or '.join(str(n) for n in sorted(takes))} "
                       f"({item.file.path}:{item.line()})", (path, segments, given_)))


METHOD = re.compile(r"\.\s*(\w+)\s*(?:::\s*<[^()]*?>\s*)?\(")


def method_counts(world, paths):
    """{method: {how many arguments}} of some files' functions."""
    out = {}
    for path in paths:
        file = world.file(path)
        for item in file.functions() if file else ():
            wanted = rustmap.parameters(item)
            if wanted and wanted[0] and item.owner is not None:
                out.setdefault(item.name, set()).add(wanted[1])
    return out


HELD = re.compile(r"[(,]\s*&\s*(?!mut\b|&)(?=[A-Za-z_][\w:.]*\s*[(.])")
GIVES_HELD = re.compile(r"->\s*(?:\w+::)*(?:Result|Option)\s*<\s*(?:\w+::)*(Arc|Rc|Box)\s*<\s*(?!dyn\b)(?:\w+::)*(\w+)\b")
UNSIZED = {"str", "dyn", "Path", "OsStr", "CStr"}


def held_wrong(world, files, index, want):
    """`&f(x)?` for a `&T` where f gives an Arc<T>: through a `?` the
    compiler does not take the Arc's inside."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None:
            continue
        for match in slipslib.matches(HELD, file.text, want.spans(path, file.text)):
            # The chain of names and calls, to its last call and the `?` after it.
            k, name, method = match.end(), None, False
            while True:
                step = re.compile(r"\s*(\.|::)?\s*(\w+)\s*").match(file.text, k)
                if not step:
                    break
                k, name, method = step.end(), step.group(2), step.group(1) == "."
                if file.text[k:k + 1] == "(":
                    k = file.pair.get(k, k) + 1
                    if not re.compile(r"\s*(?:\.|::)").match(file.text, k):
                        break
                    name = None
                elif file.text[k:k + 1] not in (".", ":"):
                    name = None
                    break
            if name is None or not re.compile(r"\s*\?\s*[,)]").match(file.text, k) or in_macro(file, match.start()):
                continue
            made = [entry for entry in index.get(name, ()) if re.search(r"\bfn\b", entry[3]) and (entry[2] is not None) == method]
            gives = {held_by(world, entry) for entry in made}
            if len(gives) != 1 or None in gives or not made:
                continue
            wrapper, inner = gives.pop()
            taker = taken_as(world, file, index, match.start(), k)
            if taker is None or taker[0] != inner or inner in UNSIZED:
                continue
            line = file.line(match.end())
            if not want(path, line, line, (name,)):
                continue
            out.append(Finding([(path, line), (made[0][0], made[0][1])],
                               f"&{name}(…)? is a &{wrapper}<{inner}>, but {taker[1]}() takes a &{inner}: hold it in a value "
                               f"first ({made[0][0]}:{made[0][1]})", (path, name, "held")))
    return out


def item_at(world, path, line):
    file = world.file(path)
    return next((item for item in file.functions() if item.line() == line), None) if file else None


def head_line(item):
    return re.sub(r"\s+", " ", item.file.text[item.start:item.head])


def held_by(world, entry):
    """(Arc, T) of a function that gives a Result<Arc<T>, …>."""
    item = item_at(world, entry[0], entry[1])
    got = GIVES_HELD.search(head_line(item)) if item else None
    return (got.group(1), got.group(2)) if got else None


def taken_as(world, file, index, at, inside):
    """(T, the function's name) of the `&T` that the call around an
    argument takes in its place."""
    opens = [k for k in range(at, max(0, at - 3000), -1) if file.text[k] == "(" and file.pair.get(k, 0) >= inside]
    if not opens:
        return None
    open_ = opens[0]
    named = re.search(r"((?:\w+\s*::\s*)*)(\.\s*)?(\w+)\s*$", file.text[max(0, open_ - 160):open_])
    if not named:
        return None
    place = next((k for k, (a, b) in enumerate(split(file.text, open_ + 1, file.pair[open_], file.pair, angles=False))
                  if a <= inside <= b), None)
    name = named.group(3)
    if named.group(2):
        made = [item_at(world, entry[0], entry[1]) for entry in index.get(name, ()) if entry[2] is not None and re.search(r"\bfn\b", entry[3])]
        if name in KNOWN:
            return None
    else:
        segments = tuple(re.findall(r"\w+", named.group(1))) + (name,)
        found = world.resolve(file, open_ - len(name), segments)
        made = [item for item in found.items if item.kind == "fn"] if not found.external and not found.rest else []
    types = set()
    for item in made:
        listed = parameter_types(item) if item else None
        if listed is None or place is None or place >= len(listed):
            return None
        types.add(listed[place])
    if len(types) != 1:
        return None
    asked = re.fullmatch(r"&\s*(?:'\w+\s+)?(?:\w+::)*([A-Z]\w*)\s*(?:<.*>)?", types.pop(), re.S)
    generic = any(asked and re.search(r"<[^()]*\b%s\b" % asked.group(1), head_line(item).split("(")[0]) for item in made)
    return (asked.group(1), name) if asked and not generic else None


def parameter_types(item):
    """[the text of each parameter's type] but self's."""
    text = item.file.text
    open_ = re.compile(r"\bfn\s+(?:r#)?\w+\s*(?:<[^()]*>)?\s*\(").search(text, item.start, item.head)
    if not open_:
        return None
    out = []
    for a, b in split(text, open_.end(), item.file.pair.get(open_.end() - 1, open_.end()), item.file.pair):
        part = text[a:b].strip()
        if re.match(r"(?:&\s*(?:'\w+\s+)?)?(?:mut\s+)?self\b", part):
            continue
        out.append(re.sub(r"\s+", " ", part.split(":", 1)[1]).strip() if ":" in part else "")
    return out


def check_e(after, before, sides):
    change = changes(after, before, sides)
    index = change.index(after)
    out = []

    # Through a path: the changed files, and who calls what changed.
    altered = change.altered("calls", lambda world, path: (
        (item.name, (shown(item.owner.type or ()) if item.owner else "", rustmap.parameters(item)))
        for item in (world.file(path).functions() if world.file(path) else ()))) | change.shapes()
    altered = {name for name in altered if name not in KNOWN}
    files = sorted(set(change.changed) | change.users(CALLED, altered))
    out += slipslib.new(lambda world, paths, want: calls(world, paths, change.index(world), want),
                        after, before, sides, files, altered)

    # `.name(…)`: a method whose number of arguments changed, or that is gone.
    was, now = method_counts(before, change.old), method_counts(after, change.changed)
    moved = {}
    for name, counts in was.items():
        if name in KNOWN or counts <= now.get(name, set()):
            continue
        every = set()
        entries = index.get(name, ())
        if len(entries) > 60:
            continue
        unsure = False
        for path in {entry[0] for entry in entries}:
            for item in after.file(path).functions():
                if item.name == name:
                    wanted = rustmap.parameters(item)
                    if wanted is None or item.macro:
                        unsure = True
                    elif wanted[0]:
                        every.add(wanted[1])
        dropped = counts - every
        if dropped and not unsure:
            moved[name] = (dropped, every)
    for path in sorted(change.users(r"\.\s*%s\s*(::<.*>)?\(", moved)):
        file = after.file(path)
        if file is None or after.place(path) is None:
            continue
        for match in METHOD.finditer(file.text):
            name = match.group(1)
            if name not in moved or in_macro(file, match.start()):
                continue
            dropped, every = moved[name]
            given_ = arguments(file, match.end() - 1)
            if given_ is None or given_ not in dropped:
                continue
            line = file.line(match.start(1))
            if every:
                where = index[name][0]
                out.append(Finding([(path, line), (where[0], where[1])],
                                   f".{name}() is given {given_}, as it took before, but takes "
                                   f"{' or '.join(str(n) for n in sorted(every))} ({where[0]}:{where[1]})"))
            elif not may_be_field(file, name):
                gone = change.index(before)[name][0]
                out.append(Finding([(path, line), (path, line)],
                                   f".{name}(): no method of this name is left (it was in {gone[0]})"))
    out += lost_values(change)
    # Who gives an Arc now: `&f(x)?` where a `&T` is taken.
    gives = change.altered("gives", lambda world, path: (
        (item.name, bool(GIVES_HELD.search(head_line(item)))) for item in (world.file(path).functions() if world.file(path) else ())))
    callers = sorted(set(change.changed) | change.users(r"&[\w:. ]*\b%s\s*\(", {name for name in gives if name not in KNOWN}))
    out += slipslib.new(lambda world, paths, want: held_wrong(world, paths, change.index(world), want),
                        after, before, sides, callers, gives)
    return out


def may_be_field(file, name):
    return bool(re.search(r"\b%s\s*:" % name, file.text))


# A name that is called, or a type before `::`.
CALLED = r"\b%s\s*(::|\()"


def lost_values(change):
    """A variable whose declaration a function lost and that it still uses."""
    out = []
    for path in change.old:
        file, was = change.after.file(path), change.before.file(path)
        if file is None or change.after.place(path) is None:
            continue
        old = functions(was)
        for key, item in functions(file).items():
            if key not in old or not item.body or not old[key].body:
                continue
            before_, now = old[key], item
            text = re.sub(r"\bfn\s+\w+", lambda m: " " * len(m.group(0)), file.text[now.start:now.body[1]], count=1)
            if was.text[before_.start:before_.body[1]] == file.text[now.start:now.body[1]]:
                continue
            declared = {m.group(1) for m in LET.finditer(was.text, before_.start, before_.body[1])}
            for name in sorted(declared):
                if name == "_" or name in KNOWN and len(name) < 2:
                    continue
                uses = list(re.finditer(r"(?<![\w.:'$#])%s\b(?!\s*(?:::|!))" % name, text))
                if not uses or any(binds(text, use) for use in uses):
                    continue
                real = [use for use in uses if not re.match(r"\s*:(?!:)", text[use.end():])]
                if not real:
                    continue
                if change.after.resolve(file, now.start + real[0].start(), (name,)):
                    continue
                if in_macro(file, now.start):
                    continue
                at = now.start + real[0].start()
                out.append(Finding([(path, file.line(at)), (path, now.line())],
                                   f"{now.name}() uses {name}, whose declaration it has no more"))
    return out


def binds(text, use):
    """Whether an occurrence of a name may be its declaration: in a `let`,
    a `for`, a closure's or function's parameters, a pattern."""
    start, end = use.span()
    before, after = text[max(0, start - 400):start], text[end:end + 400]
    if re.search(r"\b(?:let|mut|ref|for)\s+$", before) or re.search(r"\blet\b[^=;]*$", before) \
            or re.search(r"\bfor\b[^{;]*$", before) and re.match(r"[^{;]*\bin\b", after):
        return True
    if re.match(r"[^;{=]*=>", after) and re.search(r"[{,}|(\[&]\s*$", before):
        return True
    if re.search(r"\|[^|;{}]*$", before) and re.match(r"[^|;{}]*\|", after):
        return True
    if re.match(r"\s*:(?!:)", after) and re.search(r"[(,|]\s*(?:mut\s+)?$", before):
        return True
    return bool(re.match(r"\s*@", after))


# ------------------------------------------------------- F: a missing use

TYPE_NAME = re.compile(r"(?<![\w.:$'#\"])([A-Z]\w*)\b(?!\s*!)")


CALL_NAME = re.compile(r"(?<![\w.:$'#\"!])([a-z_]\w*)\s*\(")


def unknown_names(world, files, want):
    out = []
    for path in files:
        file, placed = world.file(path), world.place(path)
        if file is None or placed is None:
            continue
        spots = []
        for item in (x for part in file.parts.values() for x in part.items):
            if item.macro and item.body:
                spots.append(item.body)
        points = file.variant_spots()
        spans = spots
        file.nested_generics()
        seen = set()
        for match in slipslib.matches(TYPE_NAME, file.text, want.spans(path, file.text)):
            name, at = match.group(1), match.start()
            if name in file.generics or name in rustmap.PRELUDE:
                continue
            place = (name, file.module_at(at))
            if place in seen or not want(path, file.line(at), file.line(at), (name,)):
                continue
            if world.resolve(file, at, (name,)):
                seen.add(place)
                continue
            if at in points or no_code(file, at, spans) or \
                    re.search(r"\brepr\s*\([^)]*$", file.text[max(0, at - 40):at]):
                continue
            before = file.text[max(0, at - 30):at]
            if re.search(r"\b(?:struct|enum|union|trait|type|const|static|as|use)\s+(?:mut\s+)?$", before):
                continue
            if re.match(r"\s*(?:<[^<>]*>)?\s*(?:=(?![=>])|:(?!:))", file.text[match.end():match.end() + 60]) and \
                    re.search(r"[<,]\s*$", before):
                continue                                    # Iterator<Item = …>
            if re.search(r"\buse\s+[^;]*$", file.text[max(file.text.rfind(";", 0, at), at - 2000, 0):at]):
                continue
            seen.add(place)
            out.append(Finding([(path, file.line(at))], f"{name} is not known here: no `use` of it", (path, "unknown", name)))
        for match in slipslib.matches(CALL_NAME, file.text, want.spans(path, file.text)):
            name, at = match.group(1), match.start()
            if name in KEYWORDS or name in rustmap.PRELUDE:
                continue
            place = (name, file.module_at(at))
            if place in seen or not want(path, file.line(at), file.line(at), (name,)):
                continue
            if world.resolve(file, at, (name,)):
                seen.add(place)
                continue
            if re.search(r"\bfn\s+$|#\s*!?\[[^\]]*$", file.text[max(0, at - 200):at]) or in_attribute(file, at) \
                    or no_code(file, at, spans):
                continue
            seen.add(place)
            if bound(file, name) or name in file.generics:
                continue
            out.append(Finding([(path, file.line(at))], f"{name}() is not known here: no `use` of it", (path, "unknown", name)))
    return out


def no_code(file, at, spans):
    """Whether an index is in a macro's definition or in the call of one
    whose words are not Rust's own."""
    return in_macro(file, at) or any(a < at < b for a, b in spans) or in_other_macro(file, at)


def in_attribute(file, at):
    text = file.text
    start = text.rfind("#", max(0, at - 600), at)
    while start >= 0:
        open_ = re.compile(r"#\s*!?\s*\[").match(text, start)
        if open_ and file.pair.get(open_.end() - 1, 0) > at:
            return True
        start = text.rfind("#", max(0, at - 600), start)
    return False


PLAIN = set("""assert assert_eq assert_ne debug_assert debug_assert_eq format print println eprint eprintln write writeln
panic vec json matches unreachable todo dbg concat""".split())


MACRO_OPENS = re.compile(r"!\s*(?:\w+\s*)?[({\[]")


def in_other_macro(file, at):
    """Whether an index is in the call of a macro whose words are not
    Rust's own (a table's rows)."""
    if file.calls is None:
        file.calls = []
        for match in MACRO_OPENS.finditer(file.text):
            start, name = treelib.word_before(file.text, match.start())
            if name and name not in PLAIN and file.text[start - 1:start] != "$":
                file.calls.append((match.end() - 1, file.pair.get(match.end() - 1, 0)))
    return any(start < at < end for start, end in file.calls)


GLOB = re.compile(r"\b(?:super|crate)::(?:\w+::)*(?:\*|\{[^\n]*\*)")


def check_f(after, before, sides):
    change = changes(after, before, sides)
    taken = change.taken(True)
    # The modules below a changed one see its names through `super::*`.
    below = {(path[:-3] if os.path.basename(path) not in ("mod.rs", "lib.rs", "main.rs") else os.path.dirname(path)) + "/"
             for path in change.old}
    near = {path for path in after.tree.files_with(taken, RUST) if any(path.startswith(folder) for folder in below)
            and GLOB.search(after.tree.read(path))} if taken else set()
    return slipslib.new(unknown_names, after, before, sides, sorted(set(change.changed) | near), taken)


# ----------------------------------------------------- I: Eq over a number

def derived(item):
    out = set()
    for match in re.finditer(r"derive\s*\(([^)]*)\)", item.attrs):
        out |= {word.strip().split("::")[-1] for word in match.group(1).split(",")}
    return out


def without_functions(text):
    """A type's text without function pointers and PhantomData, whose
    numbers do not count."""
    text = re.sub(r"\bPhantomData\s*<[^>]*>", " ", text)
    return re.sub(r"\b(?:fn|Fn|FnMut|FnOnce)\s*\([^)]*\)(?:\s*->\s*[\w:<>&' ]+)?", " ", text)


def held(item):
    """[a field's or variant's type text]"""
    if item.kind == "enum":
        return [text for variant in rustmap.variants(item) for text in variant.types]
    if item.kind != "struct":
        return []
    fields = rustmap.struct_fields(item)
    if fields:
        return fields.types
    text = item.file.text
    open_ = text.find("(", item.start, item.head)
    if open_ < 0:
        return []
    return [text[a:b] for a, b in split(text, open_ + 1, item.file.pair.get(open_, open_), item.file.pair)]


def number_in(world, item, trait, seen=()):
    """The way to a float a type holds without `trait`: [names]; None."""
    if item in seen or len(seen) > 6:
        return None
    for text in held(item):
        text = without_functions(text)
        number = re.search(r"(?<![\w:])(f64|f32)\b", text)
        if number:
            return [item.name, number.group(1)]
        for match in PATH.finditer(text):
            segments = names(match.group(1))
            if not segments[-1][:1].isupper() or segments[0] in item.file.generics:
                continue
            found = world.resolve(item.file, item.start, segments)
            if found.external or found.rest or len(found.items) != 1:
                continue
            inner = found.items[0]
            if inner.macro or inner.kind == "trait":
                continue
            if inner.kind == "type":
                end = inner.file.text.find(";", inner.head)
                body = without_functions(inner.file.text[inner.head:end])
                if re.search(r"(?<![\w:])(f64|f32)\b", body):
                    return [item.name, inner.name, "f64"]
                continue
            if inner.kind not in ("struct", "enum") or trait in derived(inner) or by_hand(world, inner, trait):
                continue
            way = number_in(world, inner, trait, seen + (item,))
            if way:
                return [item.name] + way
    return None


def by_hand(world, item, trait):
    key = ("by hand", trait)
    if key not in world.memo:
        look = re.compile(r"^.*\bimpl\b.*\b%s\b.*\bfor\b.*$" % trait, re.M)
        world.memo[key] = [line for path in world.tree.files_with((trait,), RUST) for line in look.findall(world.tree.read(path))]
    return any(re.search(r"\bfor\s+(?:\w+::)*%s\b" % item.name, line) for line in world.memo[key])


def floats(world, files, want):
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None:
            continue
        for part in file.parts.values():
            for item in part.items:
                if item.kind not in ("struct", "enum") or item.macro:
                    continue
                for trait in ("Eq", "Hash"):
                    if trait not in derived(item):
                        continue
                    way = number_in(world, item, trait)
                    if way:
                        out.append(Finding([(path, item.line())],
                                           f"{item.name} derives {trait}, but holds a number that has none "
                                           f"({' > '.join(way)})", (path, item.name, trait)))
                        break
    return out


# A type in a field or a variant.
FIELD_OF = r"^\s+(pub(\([a-z]*\))? +)?\w+(: |\().*\b%s\b"


def check_i(after, before, sides):
    change = changes(after, before, sides)
    files = sorted(set(change.changed) | change.users(FIELD_OF, change.shapes()))
    return slipslib.new(floats, after, before, sides, files)


# ----------------------------------------------------- J: a match's arms

def arms(file, open_):
    """[(pattern's start, its end, whether it has a guard)] of a match."""
    text, close = file.text, file.pair.get(open_, open_)
    out, i = [], open_ + 1
    while i < close:
        i, _ = file.attributes(i, close)
        start = re.compile(r"[\s,]*\|?\s*").match(text, i, close).end()
        if start >= close:
            break
        k = start
        while k < close and text[k:k + 2] != "=>":
            k = file.pair.get(k, k) + 1 if text[k] in OPENING else k + 1
        if k >= close:
            return None
        guard = re.search(r"\sif\b", text[start:k])
        out.append((start, start + guard.start() if guard else k, bool(guard)))
        k += 2
        while k < close and text[k].isspace():
            k += 1
        if k < close and text[k] == "{":
            i = file.pair.get(k, close) + 1
            rest = re.compile(r"\s*([.?])").match(text, i, close)
            if not rest:
                continue
            k = i
        while k < close and text[k] != ",":
            if text[k] in OPENING:
                k = file.pair.get(k, k) + 1
            elif text[k] == "|":
                shut = re.compile(r"\|[^|;]*\|").match(text, k, close)
                k = shut.end() if shut and re.search(r"(?:[=>(,{;&\[]|\b(?:move|return|else|mut))\s*$",
                                                     text[max(0, k - 80):k]) else k + 1
            elif text[k:k + 3] == "::<":
                depth, k = 1, k + 3
                while k < close and depth:
                    depth += {"<": 1, ">": 0 if text[k - 1] == "-" else -1}.get(text[k], 0)
                    k += 1
            else:
                k += 1
        i = k + 1
    return out


def alternatives(file, start, end):
    """The patterns of `a | b`."""
    text, out, first, k = file.text, [], start, start
    while k < end:
        if text[k] in OPENING:
            k = file.pair.get(k, k) + 1
            continue
        if text[k] == "|":
            out.append((first, k))
            first = k + 1
        k += 1
    return out + [(first, end)]


ENUMS = re.compile(r"\b([A-Z]\w*)\s*::")
WRAPPED = re.compile(r"\s*&?\s*(Some|Ok|Err)\s*\(")
HEAD = re.compile(r"\s*(?:&\s*)?(?:ref\s+)?(?:mut\s+)?((?:(?:r#)?\w+\s*::\s*)*(?:r#)?\w+)\s*(?:::\s*<[^<>]*>\s*)?([({]?)")


def without_variant(world, files, want):
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None:
            continue
        for match in re.finditer(r"(?<![\w.])match\b", file.text):
            if in_macro(file, match.start()):
                continue
            k = match.end()
            while k < len(file.text) and file.text[k] not in "{;":
                k = file.pair.get(k, k) + 1 if file.text[k] in "([" else k + 1
            if k >= len(file.text) or file.text[k] != "{":
                continue
            first = file.line(match.start())
            if not want(path, first, file.line(file.pair.get(k, k)),
                        ENUMS.findall(file.text, k, file.pair.get(k, k))):
                continue
            made = arms(file, k)
            if not made:
                continue
            groups, whole = {}, False       # wrapper -> [(item, variant)] or None (a pattern that takes the rest)
            for start, end, guard in made:
                for a, b in alternatives(file, start, end):
                    wrapper, wrapped = "", WRAPPED.match(file.text, a, b)
                    inner = [(a, b)]
                    if wrapped:
                        wrapper = wrapped.group(1)
                        close = file.pair.get(wrapped.end() - 1, b)
                        inner = alternatives(file, wrapped.end(), close)
                    for x, y in inner:
                        group = groups.setdefault(wrapper, [])
                        head = HEAD.match(file.text, x, y)
                        if not head or (not head.group(2) and file.text[head.end():y].strip()):
                            if not guard:
                                groups[wrapper] = None if group is None else group + [None]
                            continue
                        segments = names(re.sub(r"\s+", "", head.group(1)))
                        if len(segments) == 1 and (not segments[0][:1].isupper() or segments[0] == "None"):
                            if segments[0] != "None" and not guard:
                                groups[wrapper] = (group or []) + [None]
                                whole = whole or not wrapper
                            continue
                        got = typed(world, file, match.start(), segments)
                        if not got or len(got) != 1 or got[0][0].kind != "enum" or len(got[0][1]) != 1:
                            groups[wrapper] = (group or []) + [None]
                            continue
                        groups[wrapper] = (group or []) + [(got[0][0], got[0][1][0])]
            if whole:
                continue
            for wrapper, group in groups.items():
                if not group or None in group:
                    continue
                item = group[0][0]
                if any(other is not item for other, _ in group):
                    continue
                have = {name for _, name in group}
                every = [variant for variant in rustmap.variants(item) if not variant.cfg]
                missing = [variant.name for variant in every if variant.name not in have]
                if not missing or not have <= {variant.name for variant in rustmap.variants(item)}:
                    continue
                out.append(Finding([(path, file.line(match.start())),
                                    (item.file.path, treeline(item, missing[0]))],
                                   f"this match over {item.name} has no arm for {', '.join(missing)} "
                                   f"({item.file.path}:{item.line()})", (path, item.name, tuple(missing))))
    return out


def treeline(item, name):
    for variant in rustmap.variants(item):
        if variant.name == name:
            return item.file.line(variant.at)
    return item.line()


def check_j(after, before, sides):
    change = changes(after, before, sides)
    shaped = change.shapes()
    files = sorted(set(change.changed) | change.users(r"\b%s\s*::", shaped))
    return slipslib.new(without_variant, after, before, sides, files, shaped | {"Self"})


# ------------------------------------------ L: a number without a type

NUMBER = r"(?:\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][-+]?\d+)?)(?![\w.])"
UNTYPED = re.compile(r"\blet\s+(?:mut\s+)?(?:(\w+)\s*=\s*(?:-?\s*(%s)\s*;|if\b[^{};]*\{\s*(%s)\s*\}\s*else\s*\{\s*%s\s*\}\s*;)"
                     r"|\(([\w\s,]+)\)\s*=\s*\(([^();]*)\)\s*;)" % (NUMBER, NUMBER, NUMBER))
SUM = re.compile(r"[\s\w.+\-*/%()]*")
# The numbers' own methods: a trait's (max of an integer, to_string) are
# found without the type.
OF_BOTH = """abs signum rem_euclid div_euclid to_be_bytes to_le_bytes to_ne_bytes""".split()
OF_FLOATS = set(OF_BOTH + """sqrt cbrt powi powf exp exp2 exp_m1 ln ln_1p log log2 log10 sin cos tan asin acos atan atan2 sin_cos sinh
cosh tanh hypot floor ceil round trunc fract mul_add recip to_degrees to_radians max min clamp copysign is_nan is_finite is_infinite
is_sign_negative is_sign_positive is_normal total_cmp to_bits next_up next_down midpoint""".split())
OF_INTEGERS = set(OF_BOTH + """pow checked_add checked_sub checked_mul checked_div checked_rem checked_neg checked_pow checked_shl
checked_shr saturating_add saturating_sub saturating_mul saturating_pow wrapping_add wrapping_sub wrapping_mul wrapping_neg wrapping_pow
overflowing_add overflowing_sub overflowing_mul isqrt ilog ilog2 ilog10 abs_diff leading_zeros trailing_zeros count_ones count_zeros
rotate_left rotate_right swap_bytes is_positive is_negative is_power_of_two next_power_of_two div_ceil next_multiple_of""".split())
OWN_METHOD = re.compile(r"\.\s*(%s)\s*\(" % "|".join(sorted(OF_FLOATS | OF_INTEGERS)))


def untyped(world, files, want):
    """A number's own method on a number whose type nothing has named yet."""
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None:
            continue
        for item in functions(file).values():
            if not item.body or not want(path, file.line(item.start), file.line(item.body[1]), ()):
                continue
            free = []               # (name, whether a float, the let's end, its block's end)
            for made in UNTYPED.finditer(file.text, *item.body):
                end = block(file, made.start(), item)[1]
                if made.group(1):
                    free.append((made.group(1), "." in (made.group(2) or made.group(3)), made.end(), end))
                    continue
                names_ = [x.strip() for x in made.group(4).split(",")]
                values = [x.strip() for x in made.group(5).split(",")]
                for name, value in zip(names_, values) if len(names_) == len(values) else ():
                    if re.fullmatch(r"(?:mut\s+)?\w+", name) and re.fullmatch(NUMBER, value):
                        free.append((name.split()[-1], "." in value, made.end(), end))
            if not free:
                continue
            for call in OWN_METHOD.finditer(file.text, *item.body):
                got = without_type(file, item, call.start(), free)
                if got is None or call.group(1) not in (OF_FLOATS if got[1] else OF_INTEGERS) or in_macro(file, call.start()):
                    continue
                line = file.line(call.start())
                out.append(Finding([(path, line), (path, file.line(got[2]))],
                                   f".{call.group(1)}() is called on {got[0]}, a number whose type nothing names yet: write it at "
                                   f"its `let` (line {file.line(got[2])})", (path, item.name, call.group(1), got[0])))
    return out


def without_type(file, item, at, free):
    """(the receiver, whether a float, its `let`) of a method at an index
    whose receiver is made of numbers without a type alone."""
    text = file.text
    if text[at - 1] == ")":
        open_ = next((k for k in range(at - 2, max(item.body[0], at - 200), -1)
                      if text[k] == "(" and file.pair.get(k) == at - 1), None)
        if open_ is None or re.search(r"[\w!>]\s*$", text[max(0, open_ - 3):open_]):
            return None
        receiver, start = text[open_ + 1:at - 1], open_
    else:
        named = re.search(r"(?<![\w.:)\]])[a-z_]\w*$", text[max(0, at - 60):at])
        if not named:
            return None
        receiver, start = named.group(0), at - len(named.group(0))
    if not SUM.fullmatch(receiver) or re.search(r"\bas\b|\d_?[iuf]\d", receiver):
        return None
    float_, first, words = "." in receiver, None, re.findall(r"(?<![\w.])[A-Za-z_]\w*", receiver)
    if not words or re.search(r"\w\s*\(|\.\s*[A-Za-z_]", receiver):
        return None
    for word in words:
        held_ = [x for x in free if x[0] == word and x[2] <= start < x[3]]
        if not held_:
            return None
        _, number, end, _ = held_[-1]
        # A cast names no type, nor does what the call itself is given to.
        between = re.sub(r"(?<![\w.])%s\s+as\s+\w+|(?<![\w.])%s\s*=\s*$" % (word, word), "", text[end:start])
        if re.search(r"(?<![\w.])%s\b(?!\s*:(?!:))" % word, between):
            return None             # a use that may give it one
        float_, first = float_ or number, min(first or end, end)
    return receiver.strip(), float_, first - 1


def check_l(after, before, sides):
    change = changes(after, before, sides)
    return slipslib.new(untyped, after, before, sides, change.changed)


# --------------------------------- M, N, O: an older shape (rustshapes.py)

def check_o(after, before, sides):
    files = rustshapes.path_files(changes(after, before, sides), sides)
    return slipslib.new(rustshapes.path_lines, after, before, sides, files, {"path"})


# ------------------------------------------ Y: a method without its trait

TRAIT = "DocumentApi"
ASKED = re.compile(r"\.\s*(command|query|preview)\s*\(")
A_DOCUMENT = r"%s\s*:\s*&?\s*(?:'\w+\s+)?(?:mut\s+)?(?:\w+\s*::\s*)*Document\s*<|let\s+(?:mut\s+)?%s\s*(?::[^=;]*)?=\s*(?:\w+::)*Document(?:::<[^;=]*?>)?::"


def asked(text, spans):
    """[(the index of the name, the name, the method)] of the calls of the
    trait's methods on a name."""
    for start, end in spans:
        for match in ASKED.finditer(text, start, end):
            at, name = treelib.word_before(text, match.start(), start)
            if name:
                yield at, name, match.group(1)


def without_trait(world, files, want):
    out = []
    for path in files:
        file = world.file(path)
        if file is None or world.place(path) is None or "Document" not in file.text or \
                re.search(r"\b%s\s+as\s+_\b" % TRAIT, file.text):
            continue
        # A change that took the `use` away leaves the calls as they are.
        lost = isinstance(want, slipslib.Want) and TRAIT in want.sides.lines(path)[1]
        seen = set()
        for at, name, method in asked(file.text, [(0, len(file.text))] if lost else want.spans(path, file.text)):
            place = (name, file.module_at(at))
            if place in seen or not want(path, file.line(at), file.line(at), (method, TRAIT)):
                continue
            seen.add(place)
            # The imports first: they are kept, and most calls end there.
            if world.resolve(file, at, (TRAIT,)) or not is_document(file, at, name) or no_code(file, at, ()) or \
                    any(impl.trait and impl.trait[-1] == TRAIT for impl in file.impls) or not of_trait(world, file, at, method):
                continue
            out.append(Finding([(path, file.line(at))], f"{name}.{method}() without `use mitcad_model_api::{TRAIT}`, whose method it is",
                               (path, "trait", name)))
    return out


def is_document(file, at, name):
    """Whether the nearest declaration of a name before an index writes a
    Document, or takes what a function of the file gives as one."""
    near = [match.start() for match in re.finditer(r"\b%s\s*:(?!:)|\blet\s+(?:mut\s+)?%s\b" % (name, name), file.text[:at])]
    if not near:
        return False
    if re.compile(A_DOCUMENT % (name, name)).match(file.text, near[-1]):
        return True
    made = re.compile(r"let\s+(?:mut\s+)?%s\s*=\s*(\w+)\s*\(" % name).match(file.text, near[-1])
    return bool(made and re.search(r"\bfn\s+%s\b[^{;]*->\s*(?:\w+\s*::\s*)*Document\s*<" % made.group(1), file.text))


def of_trait(world, file, at, method):
    """Whether the trait has the method, and the Document meant here is the
    model's, which has a kernel's type and no such method of its own: other
    crates have a Document too."""
    meant = world.resolve(file, at, ("Document",))
    if meant and not any(re.search(r"\bDocument\s*<", item.file.text[item.start:item.start + 200]) for item in meant.items):
        return False
    key = ("of the trait", method)      # the same for every call of the tree
    if key not in world.memo:
        holders = [holder or "" for _, _, holder, _ in world.tree.index(RUST).members(method)]
        world.memo[key] = any(re.search(r"\btrait\s+%s\b" % TRAIT, holder) for holder in holders) and not any(
            re.match(r"\s*(?:unsafe\s+)?impl\b(?!.*\bfor\b).*\bDocument\s*<", holder) for holder in holders)
    return world.memo[key]


def check_y(after, before, sides):
    return slipslib.new(without_trait, after, before, sides, changes(after, before, sides).changed)


# -------------------------------------------------------------------- all

CHANGES = {}


def changes(after, before, sides):
    if id(sides) not in CHANGES:
        CHANGES.clear()
        CHANGES[id(sides)] = Change(after, before, sides)
    return CHANGES[id(sides)]


CHECKS = {
    "A": ("paths that lead nowhere", check_a),
    "B": ("literals and patterns against their struct", check_b),
    "C": ("one name for two things", check_c),
    "D": ("definitions twice", check_d),
    "E": ("calls in the old way", check_e),
    "F": ("names without their use", check_f),
    "I": ("Eq or Hash over a number", check_i),
    "J": ("matches without a variant", check_j),
    "L": ("methods on a number without a type", check_l),
    "M": ("fields read where they were", lambda after, before, sides: rustshapes.moved_reads(sides)),
    "N": ("tuples in their old form", lambda after, before, sides: rustshapes.old_tuples(sides)),
    "O": ("path lines without their module", check_o),
    "Y": ("a document's calls without their trait", check_y),
}
# (on a branch, on a merged tree): README.md has the numbers.
ENABLED = {letter: (True, True) for letter in CHECKS}


def worlds(sides):
    return rustmap.World(sides.after), rustmap.World(sides.before)


if __name__ == "__main__":
    lclib.run(CHECK, lambda: slipslib.main(CHECK, CHECKS, ENABLED, __doc__.split("\n")[0], worlds))
