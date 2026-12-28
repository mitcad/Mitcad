# SPDX-License-Identifier: MIT
"""A tree of files as git has it, or as a worktree has it, for the slip
checks (mitcad#6777): both sides of a change are read the same way, without
a checkout. Files are read when asked for; a text that two trees share is
read, and with `keep()` parsed, once. Where a name is used, an index of the
tree's words says (treeindex.py): git searches nothing.
"""

import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import treeindex  # noqa: E402

KEPT = {}


def keep(kind, key, make):
    """make() once for a text's key (a blob's name)."""
    at = (kind, key)
    if at not in KEPT:
        KEPT[at] = make()
    return KEPT[at]


class Blobs:
    """One `git cat-file --batch` for all the texts of a repository."""

    made = {}

    @classmethod
    def of(cls, root):
        if root not in cls.made:
            cls.made[root] = cls(root)
        return cls.made[root]

    def __init__(self, root):
        self.process = subprocess.Popen(["git", "-C", root, "cat-file", "--batch"],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def read(self, name):
        self.process.stdin.write(name.encode() + b"\n")
        self.process.stdin.flush()
        head = self.process.stdout.readline().split()
        if len(head) != 3:
            return None
        data = self.process.stdout.read(int(head[2]))
        self.process.stdout.read(1)
        return data.decode("utf-8", "replace")

    def read_many(self, names):
        """The texts of some blobs, asked for together."""
        self.process.stdin.write("".join(name + "\n" for name in names).encode())
        self.process.stdin.flush()
        out = []
        for _ in names:
            size = int(self.process.stdout.readline().split()[2])
            out.append(self.process.stdout.read(size).decode("utf-8", "replace"))
            self.process.stdout.read(1)
        return out


class Tree:
    """The files of a commit (`rev`), or of the worktree (None)."""

    def __init__(self, root, rev=None):
        self.root = root
        self.rev = rev
        self.files = {}         # path -> its text's key
        self.texts = {}
        self.indexes = {}
        if rev is not None:
            for line in lclib.git(root, "ls-tree", "-r", "-z", rev).split("\0"):
                head, _, name = line.partition("\t")
                if head.split()[1:2] == ["blob"]:
                    self.files[name] = head.split()[2]
            return
        if not os.path.exists(os.path.join(root, ".git")):
            self.walk()
            return
        for line in lclib.git(root, "ls-files", "-s", "-z").split("\0"):
            head, _, name = line.partition("\t")
            if name:
                self.files[name] = head.split()[1]
        for args in (("diff", "--name-only", "-z"), ("ls-files", "--others", "--exclude-standard", "-z")):
            for name in lclib.git(root, *args).split("\0"):
                if not name:
                    continue
                path = os.path.join(root, name)
                if os.path.isfile(path):
                    stat = os.stat(path)
                    self.files[name] = f"disk:{path}:{stat.st_mtime_ns}:{stat.st_size}"
                else:
                    self.files.pop(name, None)

    def walk(self):
        """The files of a source tree without git (a release's build has only
        the files), without its build folders."""
        for folder, folders, names in os.walk(self.root):
            top = folder == self.root
            folders[:] = sorted(name for name in folders if name != "target" and not (top and name == "build"))
            for name in names:
                path = os.path.join(folder, name)
                if os.path.isfile(path):
                    stat = os.stat(path)
                    relative = os.path.relpath(path, self.root).replace(os.sep, "/")
                    self.files[relative] = f"disk:{path}:{stat.st_mtime_ns}:{stat.st_size}"

    def key(self, name):
        return self.files.get(name)

    def read(self, name):
        """The file's text; None when the tree has no such file."""
        key = self.files.get(name)
        if key is None:
            return None
        if name not in self.texts:
            self.texts[name] = (self.read_disk(name) if self.rev is None
                                else Blobs.of(self.root).read(key))
        return self.texts[name]

    def changed(self, other):
        """The files of this tree whose text `other` has not under their name."""
        return sorted(name for name, key in self.files.items() if other.files.get(name) != key)

    def gone(self, other):
        """The files `other` has and this tree has not."""
        return sorted(set(other.files) - set(self.files))

    def each(self, names):
        """(name, text) of files, none of them kept: for a whole tree's."""
        blobs = [name for name in names if self.rev is not None and not self.files[name].startswith("disk:")]
        if self.rev is None:
            for name in names:
                yield name, self.texts[name] if name in self.texts else self.read_disk(name)
            return
        for start in range(0, len(blobs), 200):
            part = blobs[start:start + 200]
            yield from zip(part, Blobs.of(self.root).read_many([self.files[name] for name in part]))

    def read_disk(self, name):
        try:
            return lclib.read_text(self.root, name)
        except OSError:                 # gone since git listed it, or a link
            return ""

    def index(self, suffixes):
        """The word index (treeindex.py) of the language of some suffixes."""
        kind = "rust" if suffixes[0] == ".rs" else "cpp"
        if kind not in self.indexes:
            self.indexes[kind] = treeindex.Index(self, kind)
        return self.indexes[kind]

    def files_with(self, words, suffixes):
        """{path: [the words]} of the files that hold some words."""
        return {path: held for path, held in self.index(suffixes).files_with(words).items() if path.endswith(suffixes)}

    def grep(self, pattern, words, suffixes, every=False):
        """{path: [the words]} of the files with a line where one of the
        words stands as the pattern (with %s for them) says; the first
        such word of each file, or `every` one."""
        out, made = {}, {}
        for path, held in self.files_with(words, suffixes).items():
            text = self.read(path)
            found = []
            for word in held:
                if word not in made:
                    made[word] = re.compile(pattern.replace("%s", re.escape(word)), re.M)
                if any(made[word].search(text, *line_of(text, at, True)) for at in places(text, word)):
                    found.append(word)
                    if not every:
                        break
            if found:
                out[path] = found
        return out

    def scan(self, pattern, suffixes):
        """The files of a few suffixes that a pattern matches, all read."""
        look = re.compile(pattern, re.M)
        return sorted(name for name in self.files if name.endswith(suffixes) and look.search(self.read(name)))


def places(text, word):
    """The indexes of a whole word in a text: a plain search, for thousands
    of words quicker than an expression of them all."""
    at, long = text.find(word), len(word)
    while at >= 0:
        if not (at and (text[at - 1].isalnum() or text[at - 1] == "_")) and \
                not (text[at + long:at + long + 1].isalnum() or text[at + long:at + long + 1] == "_"):
            yield at
        at = text.find(word, at + long)


def word_before(text, at, start=0):
    """(where it starts, the word) that ends before an index, spaces
    between them or not; the word is empty where there is none after
    `start`. A search for what follows a name, and then this, takes a small
    part of the time of an expression that begins with the name, which is
    tried at every word of a text."""
    while at > start and text[at - 1].isspace():
        at -= 1
    first = at
    while first > start and (text[first - 1].isalnum() or text[first - 1] == "_"):
        first -= 1
    return first, text[first:at]


def line_of(text, at, bare=False):
    """(start, end) of the line of an index, with its line end unless
    `bare`."""
    end = text.find("\n", at)
    return text.rfind("\n", 0, at) + 1, len(text) if end < 0 else end + (not bare)


def line_at(text, at):
    return text.count("\n", 0, at) + 1
