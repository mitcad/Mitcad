# SPDX-License-Identifier: MIT
"""Which files of a tree have a word, read once (mitcad#6777).

The slip checks ask where a name is used or defined. A search of git's a
question reads the whole tree each time, on every core; this reads every
file once and answers from what it found. An index is kept for the next
run, of any worktree, in ~/.cache/mitcad/light-checks (or the folder
MITCAD_LIGHT_CACHE names, `none` for no keeping): one file a language, by
git's names of the files' texts, so that a run reads only the files whose
text no run has read yet, and adds them. It is written over, never taken
away; what cannot be read or written is made anew.

Words are those of the raw text, comments too: whoever asks looks at the
lines (Tree.grep). Three kinds of names stand beside them:

  @m:name   a Rust file has an item or member of that name (members())
  @h:name   a line of a C++ file that starts at its first column names a
            function: a free function's definition or declaration
  @d:name   one of these lines that may define a function other files can
            call: not static or inline, no declaration, not in a namespace
            without a name (as clang-format closes one)
  @c:name   a C++ file defines a class, struct, union or enum
  @path     a Rust file has a #[path] or an include!
"""

import array
import marshal
import os
import re
import sys

WORD = re.compile(r"\w+")
RUST = (".rs",)
CPP = (".cpp", ".cc", ".cxx", ".c", ".mm", ".hpp", ".h", ".hh", ".hxx", ".inc", ".ipp")
KINDS = {"rust": RUST, "cpp": CPP}
VERSION = [6, sys.version_info[0], sys.version_info[1], marshal.version]
# This many files a run had to read are added to the kept index; one that
# holds more versions of files than so many trees is made anew.
ADDED = 100
TREES = 3
# A smaller tree (a test's) is read each time.
SMALL = 1000

MEMBER_LINE = re.compile(
    r'^([ \t]*)(?:pub(?:\([^)\n]*\))? +|unsafe +|async +|default +|const +(?=fn|unsafe|async)|extern +"[^"\n]*" +)*'
    r"(impl|trait|fn|type|const|static)\b[ \t]*(?:(?:r#)?(\w+))?[^\n]*", re.M)
HEAD_LINE = re.compile(r"^(?!return\b|else\b|using\b)[A-Za-z_~:][^\n]*\(", re.M)
NAMED = re.compile(r"(\w+)[ \t]*\(")
OWN = re.compile(r"[^(<]*?[\s*&>]((?:\w+::)*)(\w+)[ \t]*\(")
UNNAMED = re.compile(r"^namespace[ \t]*\{.*?^\}[ \t]*//[ \t]*namespace[ \t]*$", re.M | re.S)
CLASS = re.compile(r"\b(?:class|struct|union|enum(?:[ \t]+(?:class|struct))?)[ \t]+(?:\w+[ \t]+)?(\w+)(?=[^;()\n]*(?:\{|$))", re.M)


def read_rust(text):
    """(the words of a file, its members)"""
    words = set(WORD.findall(text))
    out, holder, indent, number, at = [], None, 0, 1, 0
    for match in MEMBER_LINE.finditer(text):
        number += text.count("\n", at, match.start())
        at = match.start()
        depth, line = len(match.group(1)), match.group(0)
        if holder is not None and depth <= indent:
            holder = None
        if match.group(2) in ("impl", "trait"):
            holder, indent = line, depth
            continue
        out.append((match.group(3), number, holder, line))
    words.update("@m:" + name for name, _, _, _ in out if name)
    if "#[path" in text or "cfg_attr(" in text or "include!(" in text:
        words.add("@path")
    return words, out


def read_cpp(text):
    words = set(WORD.findall(text))
    hidden = [match.span() for match in UNNAMED.finditer(text)]
    for match in HEAD_LINE.finditer(text):
        line = match.group(0)
        names = NAMED.findall(line)
        words.update("@h:" + name for name in names)
        if line.startswith(("static ", "inline ", "constexpr ")) or any(start < match.start() < end for start, end in hidden):
            continue
        if text[match.end():text.find("\n", match.end()) + 1 or len(text)].rstrip().endswith(";"):
            continue
        own = OWN.match(line)
        if own and own.group(1)[:1].isupper():
            continue                    # a class's member
        if own or "<" in line:
            words.update("@d:" + name for name in ([own.group(2)] if own else names))
    words.update("@c:" + name for name in CLASS.findall(text))
    return words, None


READERS = {"rust": read_rust, "cpp": read_cpp}


class Kept:
    """The index of files by path and text: several texts of a path, as the
    trees read so far had them."""

    def __init__(self, files, words, members):
        self.files, self.words, self.members = files, words, members

    def ids(self, word):
        packed = self.words.get(word)
        return array.array("I", packed) if packed else ()


KEPT = {}


def folder():
    given = os.environ.get("MITCAD_LIGHT_CACHE")
    if given:
        return None if given == "none" else given
    base = os.environ.get("XDG_CACHE_HOME") or os.path.join(os.path.expanduser("~"), ".cache")
    return os.path.join(base, "mitcad", "light-checks")


def load(kind):
    if kind not in KEPT:
        KEPT[kind] = None
        where = folder()
        try:
            with open(os.path.join(where or "", kind + ".index"), "rb") as handle:
                version, files, words, members = marshal.load(handle)
            if version == VERSION and where:
                KEPT[kind] = Kept(files, words, members)
        except (OSError, ValueError, EOFError, TypeError):
            pass
    return KEPT[kind]


def store(kind, kept):
    where = folder()
    if not where:
        return
    target = os.path.join(where, kind + ".index")
    try:
        os.makedirs(where, exist_ok=True)
        with open(f"{target}.{os.getpid()}", "wb") as handle:
            marshal.dump((VERSION, kept.files, kept.words, kept.members), handle)
        os.replace(f"{target}.{os.getpid()}", target)
    except OSError:
        pass                            # the next run reads the tree itself


def add(kept, found):
    """A kept index with the files [(path, key, words, members)] too."""
    files, members = list(kept.files), list(kept.members)
    more = {}
    for path, key, held, own in found:
        for word in held:
            if word in more:
                more[word].append(len(files))
            else:
                more[word] = array.array("I", (len(files),))
        files.append((path, key))
        members.append(own)
    words = dict(kept.words)
    for word, ids in more.items():
        words[word] = words.get(word, b"") + ids.tobytes()
    return Kept(files, words, members)


class Index:
    """One tree's: the kept index, and beside it the files it has not."""

    def __init__(self, tree, kind):
        self.tree, self.kind = tree, kind
        mine = {name: key for name, key in tree.files.items() if name.endswith(KINDS[kind])}
        kept = load(kind) or Kept([], {}, [])
        if len(kept.files) > TREES * max(len(mine), SMALL):
            kept = Kept([], {}, [])
        differ = self.compare(kept, mine)
        self.own = {}                   # path -> (words, members)
        for name, text in tree.each(sorted(differ)):
            self.own[name] = READERS[kind](text)
        named = [name for name in self.own if not mine[name].startswith("disk:")]
        if len(mine) > SMALL and len(named) >= ADDED:
            kept = KEPT[kind] = add(kept, [(name, mine[name], *self.own.pop(name)) for name in named])
            store(kind, kept)
            self.compare(kept, mine)
        self.kept = kept

    def compare(self, kept, mine):
        """The files of the tree that the kept index has not as they are."""
        self.valid = [mine.get(name) == key for name, key in kept.files]
        same = {name for (name, _), valid in zip(kept.files, self.valid) if valid}
        return [name for name in mine if name not in same]

    def files_with(self, words):
        """{path: [those of the words it has]}"""
        out = {}
        for word in words:
            for number in self.kept.ids(word):
                if self.valid[number]:
                    out.setdefault(self.kept.files[number][0], []).append(word)
        wanted = set(words)
        for path, (held, _) in self.own.items():
            found = wanted & held
            if found:
                out.setdefault(path, []).extend(sorted(found))
        return out

    def named(self, mark):
        """{name: number of files} of the names with a mark (`@c:`)."""
        out = {}
        for word, packed in self.kept.words.items():
            if word.startswith(mark):
                count = sum(self.valid[number] for number in array.array("I", packed))
                if count:
                    out[word[len(mark):]] = count
        for held, _ in self.own.values():
            for word in held:
                if word.startswith(mark):
                    out[word[len(mark):]] = out.get(word[len(mark):], 0) + 1
        return out

    def members(self, name):
        """[(path, line, its impl's or trait's line, its own line)] of a
        Rust name's items and members."""
        out = []
        for number in self.kept.ids("@m:" + name):
            if self.valid[number]:
                path = self.kept.files[number][0]
                out += [(path, line, holder, text) for made, line, holder, text in self.kept.members[number] if made == name]
        for path, (held, members) in self.own.items():
            if "@m:" + name in held:
                out += [(path, line, holder, text) for made, line, holder, text in members if made == name]
        return sorted(out, key=lambda entry: entry[:2])
