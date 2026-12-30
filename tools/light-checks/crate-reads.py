#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What a crate's tests open outside core/ is declared in their registration (mitcad#6474).

A scoped check runs a crate's test when its fingerprint changed
(tools/ctest-fingerprints.py): the crates it depends on, the files they
embed with include_str!, and what its registration declares. A file opened
at run time through CARGO_MANIFEST_DIR is in none of the first two, so a
change of that file alone skips the test it breaks, unless
mitcad_cargo_test (core/CMakeLists.txt) names it after READS.

  crate-reads.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed .rs files of the workspace's crates, whole, or every
one with --all or when the branch changed core/CMakeLists.txt. The paths: the
literals joined to env!("CARGO_MANIFEST_DIR") (`.join("../../app/x")`, one
after the other) or after it in a format!. A path to the repository's root
stands for the files of the root that the source names in a `.join("…")`.
Not seen: a path put together another way. Paths in core/, in the crate
itself and in build/ need no declaration. Run with `python3 -I`.
"""

import fnmatch
import os
import posixpath
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "crate-reads"
REGISTRATIONS = "core/CMakeLists.txt"
# Sources whose reads another light check covers on every branch, with why.
COVERED = {
    # Every text file of the repository, for links into the API reference:
    # the whole tree would have to be declared.
    "core/mcp/src/reference_files_tests.rs": "reference-lint.py's links",
}
# A string (kept) or a comment (blanked).
RUST = re.compile(r'"(?:[^"\\]|\\.)*"|\'"\'|//[^\n]*|/\*.*?\*/', re.DOTALL)
CMAKE_COMMENT = re.compile(r"#[^\n]*")
MANIFEST = re.compile(r'env!\(\s*"CARGO_MANIFEST_DIR"\s*\)')
JOINED = re.compile(r'[\s)]*\.join\(\s*"([^"]*)"')
FORMATTED = re.compile(r'format!\(\s*"\{\}([^"]*)"\s*,\s*$')
# Not on a tuple's field: a fixture's own folder (`f.0.join("CMakeLists.txt")`).
ANY_JOIN = re.compile(r'(?<!\.\d)\.join\(\s*"([^"]+)"')
CALL = re.compile(r"\bmitcad_cargo_test\(([^()]*)\)")
LOOP = re.compile(r"\bforeach\(\s*(\w+)\s+([^()]*)\)(.*?)\bendforeach\(", re.DOTALL)
KEYWORDS = {"RELEASE", "PARTS", "READS"}


def crates(root):
    """{folder: package name} of the workspace's members."""
    text = lclib.read_text(root, "core/Cargo.toml")
    members = re.search(r"^members\s*=\s*\[(.*?)\]", text, re.DOTALL | re.MULTILINE)
    out = {}
    folders = [posixpath.normpath(posixpath.join("core", member))
               for member in re.findall(r'"([^"]+)"', members.group(1) if members else "")]
    for path, manifest in lclib.read_texts(root, [folder + "/Cargo.toml" for folder in folders], missing=True):
        folder = posixpath.dirname(path)
        name = re.search(r'^name\s*=\s*"([^"]+)"', manifest, re.MULTILINE)
        if name:
            out[folder] = name.group(1)
    return out


def declared(root):
    """{package: [what its registration names after READS]}."""
    text = CMAKE_COMMENT.sub("", lclib.read_text(root, REGISTRATIONS))
    calls = CALL.findall(text)
    for name, items, body in LOOP.findall(text):
        mark = "${%s}" % name
        calls += [call.replace(mark, item) for call in CALL.findall(body) if mark in call
                  for item in items.split()]
    out = {}
    for call in calls:
        words = call.split()
        if len(words) < 2:
            continue
        reads, keyword = out.setdefault(words[1], []), ""
        for word in words[2:]:
            if word in KEYWORDS:
                keyword = word
            elif keyword == "READS":
                reads.append(word.strip('"'))
    return out


def paths(text, folder):
    """[(line, path)] of what the source reaches from the crate's folder,
    relative to the repository's root ("." for the root itself), and the
    source without its comments."""
    code = RUST.sub(lambda match: match.group() if match.group()[0] in "\"'"
                    else re.sub(r"[^\n]", " ", match.group()), text)
    out = []
    for match in MANIFEST.finditer(code):
        path = folder
        before = FORMATTED.search(code, max(0, match.start() - 400), match.start())
        if before:
            # Up to the folder before a value filled in.
            fixed = before.group(1)
            path += fixed if "{" not in fixed else fixed[:fixed.index("{")].rpartition("/")[0]
        at = match.end()
        while joined := JOINED.match(code, at):
            path, at = posixpath.join(path, joined.group(1)), joined.end()
        out.append((code.count("\n", 0, match.start()) + 1, posixpath.normpath(path)))
    return out, code


def inside(path, folder):
    return path == folder or path.startswith(folder + "/")


def covers(entry, path):
    """Whether a declared entry stands for the path (a folder of Markdown
    documents for its `*.md`)."""
    if "*" in entry:
        return fnmatch.fnmatch(path, entry) or path == posixpath.dirname(entry)
    return path == entry or (inside(path, entry) and not path.endswith(".md"))


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    members = crates(root)
    reads = declared(root)

    def crate_of(name):
        return max((folder for folder in members if inside(name, folder)), key=len, default=None)

    def rust(name):
        return name.endswith(".rs") and crate_of(name) is not None

    def every():
        found = {name for folder in sorted({folder.split("/")[0] for folder in members})
                 for name in lclib.walk(root, folder, (".rs",))}
        return [name for name in found if not name.startswith("core/target/")]

    if selection.mode == "changed" and selection.files(lambda name: name == REGISTRATIONS):
        files = sorted(name for name in every() if rust(name))
    else:
        files = selection.files(rust, every)
    findings = []
    for name, text in lclib.read_texts(root, [name for name in files if name not in COVERED]):
        if "CARGO_MANIFEST_DIR" not in text:
            continue
        folder = crate_of(name)
        package = members[folder]
        # A crate without a ctest has no selection to get wrong.
        if package not in reads:
            continue
        found, code = paths(text, folder)
        opened = []
        for line, path in found:
            if path != ".":
                opened.append((line, path))
                continue
            named = [(code.count("\n", 0, match.start()) + 1, posixpath.normpath(match.group(1)))
                     for match in ANY_JOIN.finditer(code)]
            opened += [(at, target) for at, target in named
                       if not target.startswith("..") and os.path.exists(os.path.join(root, target))]
        for line, path in sorted(set(opened)):
            if path.startswith("..") or any(inside(path, own) for own in ("core", "build", folder)):
                continue
            if not any(covers(entry, path) for entry in reads[package]):
                findings.append(f"{name}:{line}: the tests of {package} open {path}, which their registration does not "
                                f"declare, so a check skips them when only it changed: add it after READS of their "
                                f"mitcad_cargo_test in {REGISTRATIONS}")
    return lclib.report(CHECK, findings, "files outside core/ that a crate's tests open undeclared")


if __name__ == "__main__":
    lclib.run(CHECK, main)
