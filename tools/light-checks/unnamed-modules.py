#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A .rs file under a crate's src/ that no module names (mitcad#6796).

Cargo compiles the files that `mod` lines lead to from a crate's roots. A
file without its line is silently left out: its code is dead, and tests in
it never run although they look like tests that pass.

  unnamed-modules.py [ROOT] [--base REF] [--files F...] [--all]

The crates of the changed .rs files and Cargo.toml files (every crate with
--all), whole: a line taken out of lib.rs leaves a file the branch did not
touch. From the roots of each (src/lib.rs, src/main.rs, src/bin, build.rs,
tests, examples, benches and the paths Cargo.toml gives) it follows `mod
name;`, also inside `mod outer { ... }`, `#[path = "..."]` and
`include!("....rs")`. A line under a `#[cfg(...)]` counts whatever its
condition. Run with `python3 -I`.
"""

import os
import posixpath
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import kept  # noqa: E402
import lclib  # noqa: E402

CHECK = "unnamed-modules"
# A file without one of these leads to no other. Nine of ten files have none;
# which, a run keeps for the next one by git's name of the text (kept.py).
LEADS = re.compile(r"(?<![A-Za-z0-9_])mod[ \t\r\f\v]+(?:r#)?[A-Za-z0-9_]+[ \t\r\f\v]*;|include!")
COMMENT = re.compile(r"""//[^\n]*|/\*|(?<![A-Za-z0-9_])b?r(?P<hashes>\#*)"|"(?:[^"\\]|\\.)*\""""
                     r"""|'(?:\\[^\n']+|\\'|[^\\'\n])'""", re.DOTALL)
PLAIN = re.compile(r'"[\w./-]*"')
NESTED = re.compile(r"/\*|\*/")
STEP = re.compile(r"""(?P<attributes>(?:\#\[(?:"(?:[^"\\]|\\.)*"|[^\]"])*\]\s*)*)"""
                  r"""(?:\bpub\s*(?:\([^)]*\)\s*)?)?\bmod\s+(?:r\#)?(?P<name>\w+)\s*(?P<end>[;{])"""
                  r"""|\binclude!\s*[(\[{]\s*"(?P<include>[^"]+\.rs)"|[{}]""")
PATH = re.compile(r'\bpath\s*=\s*"([^"]+)"')
PACKAGE = re.compile(r"^\s*\[package\]", re.MULTILINE)
# A target's file or the build script (a dependency's path is a folder).
TARGET = re.compile(r'^\s*(?:path|build)\s*=\s*"([^"]+\.rs)"', re.MULTILINE)
TARGET_FOLDERS = ("src/bin", "tests", "examples", "benches")


def code(text):
    """The source without its comments; of its strings only those that read
    as a path stay, so that none holds a brace or a `mod`."""
    out, last, at = [], 0, 0
    while match := COMMENT.search(text, at):
        start, at = match.span()
        found = match.group()
        if found == "/*":
            depth = 1
            while depth:
                nested = NESTED.search(text, at)
                if not nested:
                    at = len(text)
                    break
                depth += 1 if nested.group() == "/*" else -1
                at = nested.end()
        elif match.group("hashes") is not None:
            close = '"' + match.group("hashes")
            end = text.find(close, at)
            at = len(text) if end < 0 else end + len(close)
        elif PLAIN.fullmatch(found):
            continue
        out.append(text[last:start])
        out.append(" " if found[0] == "/" else '""')
        last = at
    out.append(text[last:])
    return "".join(out)


def leads(text):
    """[(the inline modules round it, name, path or None)] of the `mod
    name;` lines, and the files it includes."""
    modules, includes, inline = [], [], []
    for match in STEP.finditer(code(text)):
        if match.group("include"):
            includes.append(match.group("include"))
        elif match.group("name"):
            given = PATH.search(match.group("attributes"))
            given = given.group(1) if given else None
            if match.group("end") == ";":
                modules.append((tuple(name for name in inline if name), match.group("name"), given))
            else:
                # An inline module's #[path] names its folder.
                inline.append(given or match.group("name"))
        elif match.group() == "{":
            inline.append(None)
        elif inline:
            inline.pop()
    return modules, includes


class Crates:
    def __init__(self, root):
        self.root = root
        names = lclib.git(root, "ls-files", "-z", "--cached", "--others", "--exclude-standard",
                          "--", "*.rs", "*Cargo.toml").split("\0")
        self.blobs, self.leading = kept.blobs(root), kept.Kept("rust-leads", [os.path.abspath(__file__)])
        # Git has just looked at the files of `blobs`: they are there.
        self.files = {name for name in names
                      if name and (name in self.blobs or os.path.isfile(os.path.join(root, name)))}
        self.manifests = {}
        for name in self.files:
            if posixpath.basename(name) != "Cargo.toml":
                continue
            text = lclib.read_text(root, name)
            if PACKAGE.search(text):
                self.manifests[posixpath.dirname(name)] = text
        self.of = {}
        for name in self.files:
            folder = self.crate(name)
            if folder is not None:
                self.of.setdefault(folder, []).append(name)

    def leads(self, name):
        """Whether a file may lead to another."""
        def look():
            return bool(LEADS.search(lclib.read_text(self.root, name)))
        return self.leading.of(self.blobs[name], look) if name in self.blobs else look()

    def crate(self, name):
        """The folder of the crate a file belongs to, or None."""
        folder = posixpath.dirname(name)
        while folder not in self.manifests:
            if not folder:
                return None
            folder = posixpath.dirname(folder)
        return folder

    def roots(self, folder):
        """The files cargo starts from."""
        found = {"src/lib.rs", "src/main.rs", "build.rs", *TARGET.findall(self.manifests[folder])}
        out = {posixpath.normpath(posixpath.join(folder, path)) for path in found}
        for name in self.of.get(folder, []):
            own = posixpath.relpath(name, folder or ".")
            for place in TARGET_FOLDERS:
                rest = own[len(place) + 1:] if own.startswith(place + "/") else ""
                if rest and ("/" not in rest or re.fullmatch(r"[^/]+/main\.rs", rest)):
                    out.add(name)
        return out & self.files

    def reached(self, folder):
        """The files the crate's modules lead to, its roots with them."""
        # A file named by #[path] looks for its modules beside itself, as a
        # root and a mod.rs do; any other in the folder of its own name.
        waiting = [(name, True) for name in self.roots(folder)]
        seen, read = set(), {}
        while waiting:
            at = waiting.pop()
            if at in seen:
                continue
            seen.add(at)
            name, beside = at
            if not name.endswith(".rs") or not self.leads(name):
                continue
            if name not in read:
                read[name] = leads(lclib.read_text(self.root, name))
            modules, includes = read[name]
            here = posixpath.dirname(name)
            below = here if beside or posixpath.basename(name) == "mod.rs" else name[:-len(".rs")]
            for inline, module, given in modules:
                inner = posixpath.join(below, *inline)
                if given:
                    paths = [(posixpath.join(inner if inline else here, given), True)]
                else:
                    paths = [(posixpath.join(inner, module + ".rs"), False),
                             (posixpath.join(inner, module, "mod.rs"), True)]
                waiting += [(posixpath.normpath(path), own) for path, own in paths
                            if posixpath.normpath(path) in self.files]
            waiting += [(path, True) for path in (posixpath.normpath(posixpath.join(here, given)) for given in includes)
                        if path in self.files]
        return {name for name, _ in seen}


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    crates = Crates(selection.root)
    if selection.mode == "all":
        folders = set(crates.manifests)
    else:
        changed = selection.files(lambda name: name.endswith(".rs") or posixpath.basename(name) == "Cargo.toml")
        folders = {crates.crate(name) for name in changed} - {None}
    # A file may be named from another crate of those read, by its #[path].
    reached = set()
    for folder in folders:
        reached |= crates.reached(folder)
    crates.leading.save()
    findings = []
    for folder in sorted(folders):
        source = posixpath.join(folder, "src") + "/"
        findings += [f"{name}:1: no module of its crate names this file, so cargo never compiles it and no test in it "
                     f"runs: add its `mod` line, or take the file away"
                     for name in sorted(crates.of.get(folder, []))
                     if name.startswith(source) and name.endswith(".rs") and name not in reached]
    return lclib.report(CHECK, findings, "Rust files that no module names")


if __name__ == "__main__":
    lclib.run(CHECK, main)
