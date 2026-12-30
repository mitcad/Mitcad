# SPDX-License-Identifier: MIT
"""What the light checks share (mitcad#5410): which files a branch changed
against its base, the lines it added, the arguments every check takes and
the form of a finding.

Every check reads a worktree's files, never builds and never runs the app.
It prints one line per finding, `<file>:<line>: <what is wrong>`, and exits
1 when it found something, 0 when not, 2 on a usage or setup error (a
missing file it needs, a base git does not know), 3 when it found nothing
that fails but warns (`file:line: warning: ...` lines). The files it reads:

- by default those the branch changed since the merge base of HEAD and
  `--base` (origin/dev; merge_base() below): committed, uncommitted and
  untracked;
- `--files F...`: those files (relative to the worktree), whole;
- `--all`: every file of its kind, whole (the proof that the tree as it is
  has no finding).
"""

import argparse
import concurrent.futures
import functools
import os
import re
import subprocess
import sys

USAGE_ERROR = 2
# The exit status of a check that found nothing that fails but warns
# (run-all prints it as WARN and does not count it as a failure).
WARNED = 3
# A check that read nothing (every part of it skipped): neither ok nor a finding.
NOTHING = 4
# How many files read_texts reads at once, and how many ahead of their use.
READERS = 16
READ_AHEAD = 256


class SetupError(Exception):
    """A check cannot run: a missing file it needs, git failing."""


def git(root, *args, check=True, errors=None):
    # Beside many others on one machine: two threads at most.
    result = subprocess.run(["git", "-c", "grep.threads=2", "-c", "pack.threads=2", "-C", root, *args],
                            capture_output=True, text=True, errors=errors)
    if check and result.returncode != 0:
        raise SetupError(f"git {' '.join(args)}: {result.stderr.strip()}")
    return result.stdout


# What a branch of another line (its --base names that line) can have merged.
SHARED = ("origin/dev", "origin/main")


def revision(root, name):
    """The commit a name stands for, "" when git knows none."""
    return git(root, "rev-parse", "-q", "--verify", name + "^{commit}", check=False).strip()


def nearest(root, bases):
    """The commit of `bases` the worktree is nearest to: of the merge bases
    of what it holds (HEAD, and while a merge is not committed yet what is
    being merged) the latest, and of two on different lines the one fewer
    files differ from."""
    heads = [head for head in ("HEAD", "MERGE_HEAD") if head == "HEAD" or revision(root, head)]
    found = []
    for base in bases:
        for head in heads:
            commit = git(root, "merge-base", head, base, check=base == bases[0] and head == "HEAD").strip()
            if commit and commit not in found:
                found.append(commit)
    if len(found) > 1:
        found = [commit for commit in found if not any(
            other != commit and git(root, "merge-base", commit, other, check=False).strip() == commit for other in found)]
    if len(found) == 1:
        return found[0]
    return min(found, key=lambda commit: git(root, "diff", "--name-only", "--no-renames", commit).count("\n"))


@functools.lru_cache(maxsize=None)
def cut_from(root, base):
    """The commit of `base` the worktree goes on from."""
    return nearest(root, (base,))


@functools.lru_cache(maxsize=None)
def merge_base(root, base):
    """The commit a worktree's change is counted from (README.md, "What a
    branch changed"): where it goes on from `base`, or, on a branch of
    another line than dev, from dev or main when it has merged them since.
    What dev and main have was checked there."""
    if base in SHARED:
        return cut_from(root, base)
    return nearest(root, (base, *(name for name in SHARED if revision(root, name))))


def changed_files(root, base):
    """The files (relative, `/`-separated) the branch changed since the
    merge base with `base`: committed, in the working tree, untracked; only
    those that still exist."""
    merge = merge_base(root, base)
    names = set()
    for args in (("diff", "--name-only", merge), ("ls-files", "--others", "--exclude-standard")):
        names.update(line for line in git(root, *args).splitlines() if line)
    return sorted(name for name in names if os.path.isfile(os.path.join(root, name)))


HUNK = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@")


def added_lines_of(root, base, names):
    """{name: added_lines()} of many files, git asked once."""
    tracked = set(git(root, "ls-files", "-z", "--", *names).split("\0"))
    out = {name: set() if name in tracked else added_lines(root, base, name) for name in names}
    at = None
    for line in git(root, "-c", "core.quotePath=false", "diff", "-U0", "--no-prefix", merge_base(root, base), "--",
                    *(name for name in names if name in tracked), errors="replace").split("\n") if tracked - {""} else ():
        if line.startswith("diff --git "):
            at = None
        elif at is None and line.startswith("+++ "):
            at = out.get(line[4:].rstrip("\t"))
            if at is None:              # a name git quotes, or a file taken away
                at = set()
        elif at is not None:
            match = HUNK.match(line)
            if match:
                start, count = int(match.group(1)), match.group(2)
                at.update(range(start, start + (int(count) if count is not None else 1)))
    for name in names:
        if name in tracked and any(c in name for c in '"\\\t\n'):
            out[name] = added_lines(root, base, name)
    return out


def added_lines(root, base, name):
    """The line numbers (from 1) a branch added or changed in a file since
    the merge base with `base`; every line of a file git does not track."""
    tracked = git(root, "ls-files", "--error-unmatch", "--", name, check=False).strip()
    if not tracked:
        lines = read_lines(root, name)
        if lines and lines[-1] == "":
            lines.pop()
        return set(range(1, len(lines) + 1))
    merge = merge_base(root, base)
    out = set()
    for line in git(root, "diff", "-U0", merge, "--", name).splitlines():
        match = HUNK.match(line)
        if match:
            start = int(match.group(1))
            count = int(match.group(2)) if match.group(2) is not None else 1
            out.update(range(start, start + count))
    return out


def read_text(root, name):
    with open(os.path.join(root, name), encoding="utf-8", errors="replace") as handle:
        return handle.read()


def read_texts(root, names, missing=False):
    """(name, text) of each file, in the order of `names`, read some at a time
    ahead of their use; with `missing` a file that cannot be read is left out
    instead of an error. On a machine that has the tree over the network each
    file read alone is a wait of its own. repo.light-checks-crate-reads waited
    12 to 35 s for 3 s of processor time so (mitcad#7610)."""
    def text_of(name):
        try:
            return read_text(root, name)
        except OSError:
            if missing:
                return None
            raise

    names = list(names)
    with concurrent.futures.ThreadPoolExecutor(READERS) as pool:
        # In runs, so that only a few hundred texts are held at once.
        for at in range(0, len(names), READ_AHEAD):
            some = names[at:at + READ_AHEAD]
            yield from ((name, text) for name, text in zip(some, pool.map(text_of, some)) if text is not None)


def read_lines(root, name):
    return read_text(root, name).split("\n")


def walk(root, folder, suffixes):
    """Every file under `root/folder` with one of the suffixes, relative to
    `root`, sorted."""
    out = []
    base = os.path.join(root, folder)
    for current, dirs, files in os.walk(base):
        dirs[:] = sorted(d for d in dirs if not d.startswith("."))
        for name in files:
            if name.endswith(suffixes):
                out.append(os.path.relpath(os.path.join(current, name), root).replace(os.sep, "/"))
    return sorted(out)


def parser(description):
    """The arguments every check takes."""
    made = argparse.ArgumentParser(description=description)
    made.add_argument("root", nargs="?", default=".", help="the worktree (default: the current folder)")
    made.add_argument("--base", default="origin/dev", help="the branch's base (default: origin/dev)")
    made.add_argument("--files", nargs="+", help="these files (relative to the worktree), whole")
    made.add_argument("--all", action="store_true", help="every file of the check's kind, whole")
    return made


class Selection:
    """Which files a check reads and which of their lines count."""

    def __init__(self, args):
        self.root = os.path.abspath(args.root)
        self.base = args.base
        self.mode = "all" if args.all else "files" if args.files else "changed"
        self.given = [name.replace(os.sep, "/") for name in (args.files or [])]
        self._changed = None
        self._asked = []
        self._lines = {}

    def files(self, accept, every=None):
        """The selected files that `accept(name)` takes; with --all,
        `every()` (default: none)."""
        if self.mode == "all":
            return sorted(name for name in (every() if every else []) if accept(name))
        if self.mode == "files":
            return [name for name in self.given if accept(name) and os.path.isfile(os.path.join(self.root, name))]
        if self._changed is None:
            self._changed = changed_files(self.root, self.base)
        self._asked = [name for name in self._changed if accept(name)]
        return list(self._asked)

    def lines(self, name):
        """The lines of a selected file that count: those the branch added,
        or every line with --files and --all."""
        if self.mode != "changed":
            return None
        if name not in self._lines:
            names = self._asked if name in self._asked else [name]
            for start in range(0, len(names), 500):
                self._lines.update(added_lines_of(self.root, self.base, names[start:start + 500]))
        return self._lines[name]


def report(check, findings, what, warnings=()):
    """Prints the findings (`file:line: text`), the warnings (`file:line:
    warning: text`) and a last line; the exit status: 1 with a finding,
    WARNED with warnings only, else 0."""
    for finding in findings:
        print(finding)
    for warning in warnings:
        print(warning)
    if findings:
        print(f"{check}: {len(findings)} finding(s): {what}"
              + (f"; {len(warnings)} warning(s)" if warnings else ""))
        return 1
    if warnings:
        print(f"{check}: {len(warnings)} warning(s), no finding: {what}")
        return WARNED
    print(f"{check}: ok")
    return 0


def run(check, main):
    """Runs a check's main, turning a setup error into exit 2."""
    try:
        sys.exit(main())
    except SetupError as error:
        print(f"{check}: {error}")
        sys.exit(USAGE_ERROR)
