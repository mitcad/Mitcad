# SPDX-License-Identifier: MIT
"""What a check found in a file, kept for the next run by the file's text.

A check that must read the whole tree gives the same answer for every file
whose text is the same. That answer is kept in a file of the light checks'
folder (treeindex.folder(): ~/.cache/mitcad/light-checks, MITCAD_LIGHT_CACHE)
under git's name of the text, so that a run reads and works through only the
files no run has seen yet. An answer belongs to the program that gave it:
`sources`, the files of that program, are part of what is kept, and another
version starts anew. What cannot be read or written, or is not as it was
written (its sha1 stands first), is made anew.

  Kept(kind, sources)     .of(key, make): the answer for a text; .save()
  blobs(root)             {path: git's name of its text} of the tracked files
                          that are as the index has them, none of them read
  key(text)               git's name of a text already read
"""

import hashlib
import marshal
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import treeindex  # noqa: E402

# A kept file with more answers than so many runs need is cut to this run's.
TREES = 4
# So few new answers are not worth a write.
ADDED = 20


def key(text):
    data = text.encode("utf-8", "surrogatepass") if isinstance(text, str) else text
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


def blobs(root):
    out = {}
    for line in lclib.git(root, "ls-files", "-s", "-z").split("\0"):
        head, _, name = line.partition("\t")
        fields = head.split()
        if name and fields[0] in ("100644", "100755") and fields[2] == "0":
            out[name] = fields[1]
    for name in lclib.git(root, "diff", "--name-only", "-z").split("\0"):
        out.pop(name, None)
    return out


class Kept:
    def __init__(self, kind, sources):
        digest = hashlib.sha1()
        for path in sources:
            with open(path, "rb") as handle:
                digest.update(handle.read() + b"\0")
        self.version = [digest.hexdigest(), sys.version_info[0], sys.version_info[1], marshal.version]
        where = treeindex.folder()
        self.path = os.path.join(where, kind + ".kept") if where else None
        self.old, self.used, self.new = {}, {}, 0
        try:
            with open(self.path or "", "rb") as handle:
                told, data = handle.read(20), handle.read()
            # marshal takes a damaged length for true, and would ask for that much memory.
            if hashlib.sha1(data).digest() == told:
                version, answers = marshal.loads(data)
                if version == self.version:
                    self.old = answers
        except (OSError, ValueError, EOFError, TypeError):
            pass

    def of(self, name, make):
        if name in self.used:
            return self.used[name]
        if name in self.old:
            answer = self.old[name]
        else:
            answer = make()
            self.new += 1
        self.used[name] = answer
        return answer

    def save(self):
        if not self.path or self.new < ADDED:
            return
        answers = self.used if len(self.old) > TREES * max(len(self.used), 1000) else {**self.old, **self.used}
        mine = f"{self.path}.{os.getpid()}"
        try:
            os.makedirs(os.path.dirname(self.path), exist_ok=True)
            with open(mine, "wb") as handle:
                data = marshal.dumps((self.version, answers))
                handle.write(hashlib.sha1(data).digest() + data)
            os.replace(mine, self.path)
        except OSError:
            pass                        # the next run makes them itself
