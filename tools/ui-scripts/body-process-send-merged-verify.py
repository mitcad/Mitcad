#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks the 3MF that Send to Slicer last wrote in
tools/ui-scripts/body-process-send-merged.mitcad-ui: the three bodies of
tools/ui-scripts/body-process-send-merged.json sent with Merge into One
Part (mitcad#5564), one part: one mesh in the package's models and one
build item, the mesh with triangles.

Usage: body-process-send-merged-verify.py <file.3mf>
"""
import re
import sys
import zipfile


def fail(message):
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def main():
    if len(sys.argv) != 2:
        fail("usage: body-process-send-merged-verify.py <file.3mf>")
    meshes = 0
    triangles = 0
    items = None
    with zipfile.ZipFile(sys.argv[1]) as package:
        for name in package.namelist():
            if not name.endswith(".model"):
                continue
            xml = package.read(name).decode("utf-8")
            meshes += len(re.findall(r"<mesh[\s>]", xml))
            triangles += len(re.findall(r"<triangle\s", xml))
            if name == "3D/3dmodel.model":
                items = len(re.findall(r"<item\s", xml))
    if items is None:
        fail("no 3D/3dmodel.model in the package")
    if meshes != 1:
        fail(f"{meshes} meshes in the package, not 1: the bodies are not one part")
    if items != 1:
        fail(f"{items} build items, not 1: the bodies are not one object")
    if triangles == 0:
        fail("the part's mesh has no triangles")
    print(f"ok   one object of one part, one mesh of {triangles} triangles")


if __name__ == "__main__":
    main()
