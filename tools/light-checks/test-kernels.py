#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""No kernel of a test's own beside the mock kernel (mitcad#6630).

The model, its api and the import are generic over the geometry kernel, so
each kernel type a test program makes a document with compiles them once
more, minutes and gigabytes in every check. The tests share the instances
compiled for the mock kernel (core/model-tests/README.md); what a test
needs of a kernel is a setting of the mock kernel (core/model-testkit).

  test-kernels.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed .rs files under core/, whole, or every one with
--all. A finding: an `impl Kernel for` outside core/ffi-kernel (the OCCT kernel)
and core/model-testkit that LISTED does not name, and an entry of LISTED
whose file has no such kernel any more. Not seen: the trait under another
name (`use Kernel as K`). Run with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "test-kernels"
# Where kernels are made.
HOMES = ("core/ffi-kernel/", "core/model-testkit/")
# Small kernels of one function's tests, which make no document, so nothing
# of the model, the api or the replay is compiled for them.
LISTED = {
    "core/import-replay/src/features.rs": {"Lines"},
    "core/import-replay/src/geometric.rs": {"Faces"},
    "core/import-replay/src/ops.rs": {"Cylinders", "Cones", "Rounds"},
    "core/import-replay/src/refs.rs": {"Planes", "Cuts"},
}
# A string, a character or a comment, all blanked (lines kept).
BLANK = re.compile(r'\bb?r(#*)".*?"\1|"(?:[^"\\]|\\.)*"|\'(?:[^\'\\\n]|\\.)\'|//[^\n]*|/\*.*?\*/', re.DOTALL)
# Quick, for the many files without one.
MENTIONED = re.compile(r"\bKernel\s+for\b")
KERNEL = re.compile(r"\bimpl\b[^{};]*?\bKernel\s+for\s+&?\s*(?:mut\s+)?(?:\w+\s*::\s*)*(\w+)")


def kernels(text):
    """[(line, type)] of the types a source implements `Kernel` for."""
    if not MENTIONED.search(text):
        return []
    code = BLANK.sub(lambda match: re.sub(r"[^\n]", " ", match.group()), text)
    return [(code.count("\n", 0, match.start()) + 1, match.group(1)) for match in KERNEL.finditer(code)]


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root

    def read(name):
        return name.startswith("core/") and name.endswith(".rs") and not name.startswith(HOMES + ("core/target/",))

    findings = []
    for name in selection.files(read, lambda: lclib.walk(root, "core", (".rs",))):
        found = kernels(lclib.read_text(root, name))
        listed = LISTED.get(name, set())
        findings += [f"{name}:{line}: {kernel} is a kernel of its own: every document made with it compiles the model "
                     f"and its api once more; give the mock kernel (core/model-testkit) a setting, off by default, "
                     f"instead (core/model-tests/README.md)"
                     for line, kernel in found if kernel not in listed]
        findings += [f"{name}:1: no `impl Kernel for {kernel}` here any more: take it out of LISTED in "
                     f"tools/light-checks/{CHECK}.py" for kernel in sorted(listed - {kernel for _, kernel in found})]
    return lclib.report(CHECK, findings, "geometry kernels of a test's own")


if __name__ == "__main__":
    lclib.run(CHECK, main)
