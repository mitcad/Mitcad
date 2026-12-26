#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The CAM commands stay in the crate above the model, and the model does not use it (mitcad#6409).

core/model-cam holds the document's CAM commands so that a change in one
does not compile core/model again. Two things would undo that:

- a CAM command written in core/model: a file `document/cam*`, or an
  `impl` of the document in `cam/` (what the design file keeps of CAM);
- a path from core/model to core/model-cam in the manifests, of its
  dependencies or of its own tests (`[dev-dependencies]`).

  model-layers.py [ROOT] [--base REF] [--files F...] [--all]

Reads the changed files of core/model's CAM, and every manifest of core/
when one of them changed. Run with `python3 -I`.
"""

import os
import posixpath
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "model-layers"
MODEL = "core/model"
ABOVE = "core/model-cam"
COMMANDS = re.compile(r"core/model/src/document/cam(?:\.rs|/.+\.rs|_\w+\.rs)$")
STORED = re.compile(r"core/model/src/cam/.+\.rs$")
DOCUMENT = re.compile(r"^impl\b[^{;]*\bDocument\s*<", re.MULTILINE)
SECTION = re.compile(r"^\[([^\]]+)\]", re.MULTILINE)
PATH = re.compile(r'\bpath\s*=\s*"([^"]+)"')
WORKSPACE = re.compile(r"^([\w-]+)\s*(?:\.workspace\s*=\s*true|=\s*\{[^}]*\bworkspace\s*=\s*true)", re.MULTILINE)


def is_manifest(name):
    return name.startswith("core/") and name.endswith("/Cargo.toml")


def dependencies(root, folder, shared, tests):
    """[(folder, line)] of the crates of the repository a crate's manifest
    names, with those of its own tests when `tests`."""
    text = lclib.read_text(root, folder + "/Cargo.toml")
    out = []
    marks = [(m.start(), m.group(1)) for m in SECTION.finditer(text)] + [(len(text), "")]
    for (start, section), (end, _) in zip(marks, marks[1:]):
        kind = section.split(".")[-1] if section.startswith("target.") else section.split(".")[0]
        if kind not in ("dependencies", "build-dependencies") and not (tests and kind == "dev-dependencies"):
            continue
        body = text[start:end]
        found = [(m.start(), posixpath.normpath(posixpath.join(folder, m.group(1)))) for m in PATH.finditer(body)]
        found += [(m.start(), shared[m.group(1)]) for m in WORKSPACE.finditer(body) if m.group(1) in shared]
        out += [(to, text.count("\n", 0, start + at) + 1) for at, to in found]
    return out


def way_up(root):
    """The manifest and line that lead from core/model to the crate above it, or None."""
    text = lclib.read_text(root, "core/Cargo.toml")
    shared = {m.group(1): posixpath.normpath(posixpath.join("core", m.group(2))) for m in
              re.finditer(r'^([\w-]+)\s*=\s*\{[^}]*\bpath\s*=\s*"([^"]+)"', text, re.MULTILINE)}
    seen, todo = {MODEL}, [MODEL]
    while todo:
        folder = todo.pop()
        for to, line in dependencies(root, folder, shared, folder == MODEL):
            if to == ABOVE:
                return folder + "/Cargo.toml", line
            if to not in seen and os.path.isfile(os.path.join(root, to, "Cargo.toml")):
                seen.add(to)
                todo.append(to)
    return None


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root

    def every():
        return lclib.walk(root, "core", (".rs", "Cargo.toml"))

    chosen = selection.files(
        lambda name: bool(COMMANDS.match(name) or STORED.match(name)) or is_manifest(name), every)
    if not os.path.isfile(os.path.join(root, ABOVE, "Cargo.toml")):
        print(f"{CHECK}: no {ABOVE} in this tree")
        return 0
    findings = []
    for name in chosen:
        if COMMANDS.match(name):
            findings.append(f"{name}:1: a CAM command belongs in {ABOVE}/src/document/cam/, as a method of the "
                            "file's extension trait (docs/development.md, code conventions)")
        elif STORED.match(name):
            text = lclib.read_text(root, name)
            findings += [f"{name}:{text.count(chr(10), 0, m.start()) + 1}: a method of the document: CAM's commands "
                         f"belong in {ABOVE}/src/document/cam/, only what the design file keeps stays here"
                         for m in DOCUMENT.finditer(text)]
    if any(is_manifest(name) for name in chosen):
        up = way_up(root)
        if up:
            findings.append(f"{up[0]}:{up[1]}: a dependency of {MODEL} (or of its tests) that leads to {ABOVE}: a "
                            "change in a CAM command would compile the model again")
    return lclib.report(CHECK, findings, "CAM commands in the model, or a way from the model up to them")


if __name__ == "__main__":
    lclib.run(CHECK, main)
