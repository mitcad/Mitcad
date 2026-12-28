#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The UI tests' fingerprints, all in one pass, for tools/check-all.sh.

The scoped check skips a UI test whose fingerprint is one it passed with
(docs/development.md, "UI tests by what changed"). The check script's
`ui_fingerprint` makes one test's, with find, sort and md5sum started anew for
each test over the same files: minutes for all of them on a busy machine. This
helper makes every test's, byte for byte the same, listing each folder and
digesting each file once.

    ui-fingerprints.py --root . --base D --common D --layout D --occt D --cli D
        --smoke NAME... --library FILE... --driver FILE --driver-all FILE...
        [--deps ui-test-deps.tsv] --names NAME...

prints `name TAB fingerprint` for each name. The digests are those the script
has already: of the build files (base), of what the application is built from
(common; empty: the smoke set is left out), of the window's layout, of the
OCCT port's modelling patches and of mitcad-cli. --deps is the table of
tools/ui-test-deps.py; without it the whole library and driver count, as in
the script. A test whose fingerprint this helper cannot make the same way (a
path that md5sum would escape or that is not ASCII, a file that does not read)
is left out and named on standard error; the script makes that one itself.

What the bytes depend on, as `ui_fingerprint`, `ui_declared` and
`step_order_files_digest` (tools/check-step-order.sh) have it:

- the files below each declared path, printed as `find PATH -type f` prints
  them, so that a file below two declared paths is there twice; no links, no
  Markdown, nothing below a __pycache__; a missing path gives nothing;
- for a test that runs another's Docked passes ("# check-all docked pass
  of:", `ui_docked_base`) what that one declares, and that one's script;
- in the order of `sort -z` in the check's own locale: the sort program
  itself orders all paths once, and a test's own keep that order;
- a patch by its part from its first "diff ", "--- " or "Index: " line on.

tools/test_ui_fingerprints.py compares both ways (the ctest
repo.ui-fingerprints), and each check compares some of its tests.
"""

import argparse
import hashlib
import os
import re
import stat
import subprocess
import sys

SOURCES = re.compile(rb"^# check-all sources: *(.*)$", re.M)
DOCKED_PASS_OF = re.compile(rb"^# check-all docked pass of: *([A-Za-z0-9_-]*)", re.M)
PATCH_BODY = re.compile(rb"^(?:diff |--- |Index: )", re.M)
# What md5sum escapes in a name, and what grep and sort may read by the locale.
ODD_NAME = re.compile(rb"[^\x20-\x5b\x5d-\x7e]")


class Unlike(Exception):
    """A test whose fingerprint has to come from the script itself."""


class Tree:
    """The files below the root, each folder listed and each file digested once."""

    def __init__(self):
        self.folders, self.digests, self.listed = {}, {}, {}

    def folder(self, path):
        """[(name, is a folder)] of a folder's own files and folders."""
        if path not in self.folders:
            entries = []
            try:
                with os.scandir(path) as it:
                    for entry in it:
                        if entry.is_dir(follow_symlinks=False):
                            entries.append((entry.name, True))
                        elif entry.is_file(follow_symlinks=False):
                            entries.append((entry.name, False))
            except OSError as e:
                raise Unlike("%s: %s" % (os.fsdecode(path), e.strerror)) from e
            self.folders[path] = entries
        return self.folders[path]

    def below(self, path):
        """The files `find PATH -type f` prints, as it prints them, without
        those a fingerprint leaves out."""
        if path not in self.listed:
            found = []
            try:
                mode = os.lstat(path).st_mode
            except OSError:
                mode = 0
            if stat.S_ISREG(mode):
                found.append(path)
            elif stat.S_ISDIR(mode):
                todo = [path]
                while todo:
                    at = todo.pop()
                    for name, is_folder in self.folder(at):
                        full = at + (b"" if at.endswith(b"/") else b"/") + name
                        (todo if is_folder else found).append(full)
            self.listed[path] = [p for p in found if b"/__pycache__/" not in p and not p.endswith(b".md")]
        return self.listed[path]

    def digest(self, path):
        if path not in self.digests:
            if ODD_NAME.search(path):
                raise Unlike("the name of %r" % path)
            try:
                with open(path, "rb") as f:
                    data = f.read()
            except OSError as e:
                raise Unlike("%s: %s" % (os.fsdecode(path), e.strerror)) from e
            if path.endswith(b".patch"):
                m = PATCH_BODY.search(data)
                data = data[m.start():] if m else b""
            self.digests[path] = hashlib.md5(data).hexdigest().encode()
        return self.digests[path]


def read_deps(path):
    """{name: (library digest, [driver files])} of tools/ui-test-deps.py's table."""
    deps = {}
    with open(path, "rb") as f:
        for line in f.read().splitlines():
            name, digest, files = line.split(b"\t")
            if not (name and digest and files):
                raise ValueError("a line of %s has an empty field: %r" % (path, line))
            deps[name] = (digest, files.split())
    return deps


def declared(script):
    """The paths a test's "# check-all sources:" lines declare, with
    core/geom2d for a declared part of the sketch (`ui_declared`: a declaring
    line that ends the file without a line break has no blank after it there,
    so that core/geom2d joins its last path). A Docked run's twin has those of
    the test it runs, and that test's script."""
    with open(script, "rb") as f:
        text = f.read()
    twin = DOCKED_PASS_OF.search(text)
    if twin and twin.group(1):
        base = b"tools/ui-" + twin.group(1) + b"-test.sh"
        return declared(base) + [base]
    text = b"".join(m.group(1) + (b" " if m.end() < len(m.string) else b"") for m in SOURCES.finditer(text))
    if b" core/sketch" in b" " + text:
        text += b"core/geom2d "
    return [word for word in re.split(rb"[ \t\n]+", text) if word]


class Plan:
    def __init__(self, args):
        self.args = args
        self.tree = Tree()
        self.smoke = {os.fsencode(name) for name in args.smoke}
        self.library = [os.fsencode(path) for path in args.library]
        self.driver = os.fsencode(args.driver)
        self.driver_all = [os.fsencode(path) for path in args.driver_all]
        self.deps = read_deps(args.deps) if args.deps else {}

    def parts(self, name):
        """The digests' lines of a test's fingerprint and its files."""
        args = self.args
        script = b"tools/ui-" + name + b"-test.sh"
        try:
            paths = declared(script)
        except OSError as e:
            raise Unlike("%s: %s" % (os.fsdecode(script), e.strerror)) from e
        library, driver = self.deps.get(name, (b"", self.driver_all))
        smoke = name in self.smoke
        if smoke and not args.common:
            raise Unlike("no digest of what the application is built from")
        lines = [args.base, "layout " + args.layout]
        if smoke:
            lines.append("smoke " + args.common)
        if smoke or any(p == b"geometry" or p.startswith(b"geometry/") for p in paths):
            lines.append("occt " + args.occt)
        if b"tools/cli" in paths:
            lines.append("cli " + args.cli)
        head = "".join(line + "\n" for line in lines).encode()
        wanted = [script]
        if library:
            head += b"library " + library + b"\n"
        else:
            wanted += self.library
        for path in paths:
            if path == self.driver:
                wanted += driver
            elif path != b"tools/cli":
                wanted.append(path)
        return head, [file for path in wanted for file in self.tree.below(path)]


def order(paths):
    """{path: its place} by the system's `sort -z` in this locale, the one the
    script's own digest uses."""
    done = subprocess.run(["sort", "-z"], input=b"".join(path + b"\0" for path in paths), stdout=subprocess.PIPE,
                          check=True)
    return {path: place for place, path in enumerate(done.stdout.split(b"\0")[:-1])}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--root", required=True)
    for digest in ("base", "common", "layout", "occt", "cli"):
        ap.add_argument("--" + digest, required=True)
    ap.add_argument("--driver", required=True)
    ap.add_argument("--deps")
    for names in ("smoke", "library", "driver-all", "names"):
        ap.add_argument("--" + names, nargs="*", default=[])
    args = ap.parse_args()
    if args.deps:
        args.deps = os.path.abspath(args.deps)
    os.chdir(args.root)
    plan = Plan(args)
    tests, unlike = {}, []
    for name in args.names:
        try:
            tests[name] = plan.parts(os.fsencode(name))
        except Unlike as e:
            unlike.append((name, e))
    places = order({path for _, files in tests.values() for path in files})
    out = []
    for name, (head, files) in tests.items():
        try:
            digest = hashlib.md5(head)
            for path in sorted(files, key=places.__getitem__):
                digest.update(plan.tree.digest(path) + b"  " + path + b"\n")
            out.append("%s\t%s\n" % (name, digest.hexdigest()))
        except Unlike as e:
            unlike.append((name, e))
    sys.stdout.write("".join(out))
    for name, why in unlike:
        print("ui-%s: left to the check script: %s" % (name, why), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
