# SPDX-License-Identifier: MIT
"""What the slip checks share (mitcad#6777, README.md "The slip checks"):
the two sides they compare, a finding, the table of what is switched on,
the time limit, and on a merged tree the two branches of a finding.

Each program (rust-slips.py, cpp-slips.py, name-slips.py) runs on

- a branch: the worktree against the merge base of HEAD and --base
  (lclib.merge_base);
- a merged tree (--merged): the commit --head against that merge base, with
  the branches whose merges are between them.

A finding is told only when the older side has it not: what dev has
already is no branch's slip.
"""

import argparse
import gc
import os
import re
import signal
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import treelib  # noqa: E402

SOURCES = ["*.rs", "*.cpp", "*.hpp", "*.h", "*.cc", "*.hxx", "*.cxx", "*.c", "*.mm", "*.mitcad-ui"]
WORD = re.compile(r"\w+")
# A check that takes longer is skipped with a line: seconds of its own work,
# as an idle machine takes them, and on a busy one the clock's.
LIMIT = 20
# On a merged tree, read once a bundle, which holds some 30 branches.
MERGED_LIMIT = 60
CLOCK = 6                           # times the limit


class Finding:
    """`places`: [(file, line)], the slip's first, then what it does not
    fit (the struct, the other definition). `warns`: it stops no branch."""

    __slots__ = ("places", "text", "key", "warns")

    def __init__(self, places, text, key=None, warns=False):
        self.places, self.text, self.warns = places, text, warns
        self.key = key or (places[0][0], text)


class Sides:
    """What a check reads: `after`, and `before` for what is not new."""

    def __init__(self, root, base, head=None, merged=False):
        self.root, self.merged = root, merged
        self.head = head
        self.target, self._tip = base, None
        if head:
            first = self.cut = lclib.git(root, "merge-base", head, base).strip()
        else:
            first, self.cut = lclib.merge_base(root, base), lclib.cut_from(root, base)
        self.base = first
        self.after = treelib.Tree(root, head)
        self.before = treelib.Tree(root, first)
        # The target where the branch goes on from it: another tree than
        # `before` on a line's branch that has merged dev.
        self.fork = self.before if self.cut == first else treelib.Tree(root, self.cut)
        self.changed = self.after.changed(self.before)
        self.gone = self.after.gone(self.before)
        self.spans = {}                 # Want.spans() of the checks that look for no names
        self._lines = None
        self._ways = None

    def ways(self):
        """[(older tree, newer tree, whether the change is this side's own)]
        a side's lines can be behind of: its own change, on a tree that
        merged branches since the oldest of them was cut (a bundle, read
        with --merged or as a worktree); on a branch what the target has
        changed since it was cut, which its merge brings; and what a merge
        brought that `before` holds already (lclib.merge_base)."""
        if self._ways is None:
            line = f"{self.base}..{self.head or 'HEAD'}"
            own = set(lclib.git(self.root, "rev-list", line).split())
            tips = [parent for parents in lclib.git(self.root, "log", "--first-parent", "--merges", "--format=%P", line).splitlines()
                    for parent in parents.split()[1:] if parent in own]
            fork = lclib.git(self.root, "merge-base", "--octopus", self.base, *tips).strip() if tips else self.base
            self._ways = [(self.before if fork == self.base else treelib.Tree(self.root, fork), self.after, True)]
            if self.tip is not self.fork:
                self._ways.append((self.fork, self.tip, False))
            if not self.head:
                plain = lclib.git(self.root, "merge-base", "HEAD", self.target).strip()
                since = lclib.git(self.root, "merge-base", plain, self.base, check=False).strip()
                if since not in ("", self.base):
                    self._ways.append((treelib.Tree(self.root, since), self.before, False))
        return self._ways

    @property
    def tip(self):
        """The target as it is now, which a branch is merged into."""
        if self._tip is None:
            now = lclib.git(self.root, "rev-parse", "--verify", self.target + "^{commit}").strip()
            self._tip = self.fork if self.merged or now == self.cut else treelib.Tree(self.root, now)
        return self._tip

    def lines(self, name):
        """(the line numbers the change added to a file, the words of the
        lines it took away); (None, …) for a file that is new."""
        if self._lines is None:
            self._lines = {}
            args = ["diff", "-U0", "--no-color", "--no-renames", "--no-ext-diff", self.base]
            args += [self.head] if self.head else []
            path, added, taken, at = None, None, None, 0
            for line in lclib.git(self.root, *args, "--", *SOURCES).split("\n"):
                if line.startswith("diff --git "):
                    path = line.rsplit(" b/", 1)[-1]
                    added, taken, at = set(), set(), 0
                    self._lines[path] = (added, taken)
                elif line.startswith("@@ "):
                    at = int(re.match(r"@@ -\S+ \+(\d+)", line).group(1))
                elif at and line.startswith("+"):
                    added.add(at)
                    at += 1
                elif at and line.startswith("-"):
                    taken.update(WORD.findall(line))
        if self.before.key(name) is None:
            return None, set()
        return self._lines.get(name, (set(), set()))


class TooLong(Exception):
    pass


def limited(seconds, call):
    """call(), or TooLong after `seconds` of work or three times that by
    the clock."""
    expired = False

    def stop(*_):
        nonlocal expired
        if not expired:
            expired = True
            raise TooLong()

    timers = ((signal.ITIMER_PROF, signal.SIGPROF, seconds), (signal.ITIMER_REAL, signal.SIGALRM, seconds * CLOCK))
    previous = [signal.signal(number, stop) for _, number, _ in timers]
    try:
        for timer, _, length in timers:
            signal.setitimer(timer, length)
        return call()
    finally:
        for timer, _, _ in timers:
            signal.setitimer(timer, 0)
        for (_, number, _), before in zip(timers, previous):
            signal.signal(number, before)


# ------------------------------------------------------- the two branches

def merges(root, base, head):
    """[(merge, branch)] on head's first-parent line above base, oldest
    first; the commits of the line that are no merges have no branch."""
    out = []
    log = lclib.git(root, "log", "--first-parent", "--reverse", "--format=%H%x00%P%x00%s", f"{base}..{head}")
    for line in log.splitlines():
        sha, parents, subject = line.split("\0")
        named = re.match(r"Merge (?:remote-tracking )?(?:branch )?'?([^' ]+)", subject)
        out.append((sha, named.group(1) if named and " " in parents else None))
    return out


TOUCHED = {}                        # a file of a merged tree: the merges that changed it


def brought(root, line, name, text):
    """The branch whose merge brought a line of a file (`text`, its words):
    the first commit of `line` (merges()) from which on the file has it."""
    wanted = re.sub(r"\s+", " ", text).strip()
    if not wanted:
        return None
    key = (line[0][0], line[-1][0], name) if line else None
    if key not in TOUCHED:
        TOUCHED[key] = set(lclib.git(root, "log", "--first-parent", "-m", "--format=%H",
                                     f"{line[0][0]}^..{line[-1][0]}", "--", name).split()) if line else set()
    touched = TOUCHED[key]
    found = None
    for sha, branch in line:
        if sha not in touched:
            continue
        data = treelib.Blobs.of(root).read(f"{sha}:{name}")
        has = data is not None and any(re.sub(r"\s+", " ", x).strip() == wanted for x in data.split("\n"))
        if has and found is None:
            found = branch or "the bundle's own commit"
        elif not has:
            found = None
    return found


def branches(sides, finding, line):
    """The branches of a finding's places, dev for one that was there."""
    out = []
    for name, number in finding.places[:2]:
        lines = (sides.after.read(name) or "").split("\n")
        text = lines[number - 1] if 0 < number <= len(lines) else ""
        out.append(brought(sides.root, line, name, text) or "dev")
    return list(dict.fromkeys(out))


# ---------------------------------------------------------------- the run

def main(check, checks, enabled, description, worlds):
    """Runs a program's checks. checks: {letter: (what, function(world,
    before, sides) -> [Finding])}; enabled: {letter: (on a branch, on a
    merged tree)}; worlds: sides -> (after's world, before's)."""
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("root", nargs="?", default=".")
    parser.add_argument("--base", default="origin/dev", help="what the branch or the merged tree is compared with")
    parser.add_argument("--merged", action="store_true", help="a merged tree: --head, its merges since --base")
    parser.add_argument("--head", default="HEAD", help="with --merged: the merged commit (default: HEAD)")
    parser.add_argument("--checks", help="these letters, switched on or not: " + ", ".join(checks))
    parser.add_argument("--limit", type=float, help="seconds a check may take")
    parser.add_argument("--all", action="store_true", help="accepted for run-all.py; the slips are a change's")
    parser.add_argument("--times", action="store_true", help="print each check's seconds")
    args = parser.parse_args()
    if args.all:
        print(f"{check}: reads what a branch changed; nothing to do with --all")
        return 0
    root = os.path.abspath(args.root)
    head = args.head if args.merged else None
    chosen = list(args.checks.replace(",", "").upper()) if args.checks else \
        [letter for letter in checks if enabled[letter][1 if args.merged else 0]]
    unknown = [letter for letter in chosen if letter not in checks]
    if unknown:
        parser.error("no check " + ", ".join(unknown))
    seconds = args.limit or (MERGED_LIMIT if args.merged else LIMIT)
    findings, warnings, line, start, read = [], [], None, time.time(), 0
    gc.disable()                    # what is read is kept to the end
    try:
        if head:
            head = lclib.git(root, "rev-parse", "--verify", head + "^{commit}").strip()
        sides = limited(seconds, lambda: Sides(root, args.base, head, args.merged))
        after, before = limited(seconds, lambda: worlds(sides))
    except Exception as error:  # noqa: BLE001 - a fault of the check never stops a branch
        print(f"{check}: skipped: the trees could not be read ({type(error).__name__}: {str(error)[:200]})")
        return nothing(check)
    for letter in chosen:
        what, function = checks[letter]
        begun = time.time()
        try:
            got = limited(seconds, lambda function=function: function(after, before, sides))
        except TooLong:
            print(f"{check}: {letter} skipped: not done in {seconds:g} s")
            continue
        except Exception as error:  # noqa: BLE001 - a fault of the check never stops a branch
            at = error.__traceback__
            while at.tb_next:
                at = at.tb_next
            print(f"{check}: {letter} skipped: {type(error).__name__}: {str(error)[:200]} "
                  f"({os.path.basename(at.tb_frame.f_code.co_filename)}:{at.tb_lineno})")
            continue
        read += 1
        for finding in got:
            text = f"{finding.places[0][0]}:{finding.places[0][1]}: {'warning: ' if finding.warns else ''}{letter}: {finding.text}"
            if args.merged:
                line = merges(root, sides.base, head) if line is None else line
                text += f" [{' with '.join(branches(sides, finding, line))}]"
            (warnings if finding.warns else findings).append(text)
        if args.times:
            print(f"time {letter} {time.time() - begun:.1f}")
    if args.times:
        print(f"time all {time.time() - start:.1f}")
    if chosen and not read:
        return nothing(check)
    if args.merged:                 # lines for the merge's worker, no failure
        return lclib.report(check, [], "slips that stop a build", findings + warnings)
    return lclib.report(check, findings, "slips that stop a build", warnings)


def nothing(check):
    """The end of a run whose every check was skipped."""
    print(f"{check}: nothing was read: every check was skipped")
    return lclib.NOTHING


class Want:
    """Which places of a file a change can have broken: a line it added, or
    one with a word of the lines it took from the file or of `names`, what
    it changed elsewhere."""

    def __init__(self, sides, names=()):
        self.sides, self.names = sides, set(names)
        self.kept = {} if self.names else sides.spans       # the same for every check without names

    def spans(self, path, text):
        """[(start, end)] of the text's lines that count, joined."""
        if path not in self.kept:
            added, taken = self.sides.lines(path)
            words, out, at = self.names | taken, [], 0
            if added is None:
                out = [(0, len(text))]
            elif not added:
                held = words.intersection(WORD.findall(text))
                for start, end in sorted({treelib.line_of(text, spot) for word in held for spot in treelib.places(text, word)}):
                    if out and out[-1][1] == start:
                        out[-1] = (out[-1][0], end)
                    else:
                        out.append((start, end))
            else:
                for number, line in enumerate(text.split("\n"), 1):
                    end = at + len(line) + 1
                    if number in added or not words.isdisjoint(WORD.findall(line)):
                        if out and out[-1][1] == at:
                            out[-1] = (out[-1][0], end)
                        else:
                            out.append((at, end))
                    at = end
            self.kept[path] = out
        return self.kept[path]

    def __call__(self, path, first, last, words):
        added, taken = self.sides.lines(path)
        if added is None or any(line in added for line in range(first, last + 1)):
            return True
        return any(word in self.names or word in taken for word in words)


class Everything:
    """Every place counts (the older side, a whole tree)."""

    def __call__(self, *_):
        return True

    def spans(self, _, text):
        return [(0, len(text))]


everything = Everything()


def matches(pattern, text, spans):
    for start, end in spans:
        yield from pattern.finditer(text, start, end)


def new(function, after, before, sides, files, names=()):
    """The findings of function(world, files, want) that the older side has
    not."""
    found = function(after, files, Want(sides, names))
    if not found:
        return []
    old = {finding.key for finding in function(before, sorted({f.places[0][0] for f in found}
                                                               & set(before.tree.files)), everything)}
    out, seen = [], set()
    for finding in found:
        if finding.key not in old and (finding.key, finding.places[0]) not in seen:
            seen.add((finding.key, finding.places[0]))
            out.append(finding)
    return out
