#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A library component's preview from a picture of the 3D view (mitcad#5577).

Usage: view_preview.py <view.png> <library folder> <component id>

The picture is what Publish to Library takes with "With an image of the
view as its preview": since mitcad#5612 the bodies alone, fitted in a
square, on a transparent background (OcctViewer::libraryPreview, the test
driver's save-library-preview). Its transparent part is laid over the
library tiles' background (library_previews.BACKGROUND, as a studio
picture's is), and the picture is cut to its middle square (a picture of
the whole view is not square) and averaged down to the library's preview
size (library_previews.PREVIEW_SIZE), written as previews/<id>.png in the
library folder; the component's entry in mitcad-library.json names it as
its preview, as `mitcad-cli library add --preview` would. Used by
tools/ui-gridfinity-review-look.sh, whose review library has no render
worker for the studio pictures: its Insert from Library tiles show these
thumbnails, and the placeholder for the one design left without.
"""

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import library_previews as previews  # noqa: E402

MANIFEST = "mitcad-library.json"


def over_background(rows, background=previews.BACKGROUND):
    """Rows of RGBA bytes (straight alpha) laid over the background: rows of
    RGBA bytes, opaque."""
    out = []
    for row in rows:
        line = bytearray(row)
        for at in range(0, len(line), 4):
            a = line[at + 3] / 255.0
            if a < 1.0:
                for c in range(3):
                    line[at + c] = int(round(line[at + c] * a + background[c] * (1.0 - a)))
                line[at + 3] = 255
        out.append(bytes(line))
    return out


def square(width, height, rows, size):
    """The middle square of an RGBA image, averaged down to size x size:
    rows of RGB bytes."""
    side = min(width, height)
    step = side / size
    columns = previews._weights((width - side) / 2, step, size, width)
    lines = previews._weights((height - side) / 2, step, size, height)
    out = []
    for taps in lines:
        acc = [0.0] * (3 * size)
        for y, wy in taps:
            row = rows[min(max(y, 0), height - 1)]
            for i, column in enumerate(columns):
                for x, wx in column:
                    at = 4 * min(max(x, 0), width - 1)
                    w = wy * wx
                    acc[3 * i] += w * row[at]
                    acc[3 * i + 1] += w * row[at + 1]
                    acc[3 * i + 2] += w * row[at + 2]
        out.append(bytes(max(0, min(255, int(round(v)))) for v in acc))
    return out


def main(argv):
    if len(argv) != 4:
        sys.exit("usage: view_preview.py <view.png> <library folder> <component id>")
    view, library, component = argv[1:]
    with open(view, "rb") as f:
        width, height, rows = previews.read_png(f.read())
    size = previews.PREVIEW_SIZE
    path = f"previews/{component}.png"
    target = os.path.join(library, *path.split("/"))
    os.makedirs(os.path.dirname(target), exist_ok=True)
    with open(target, "wb") as f:
        f.write(previews.write_png(size, size, square(width, height, over_background(rows), size)))
    manifest_path = os.path.join(library, MANIFEST)
    with open(manifest_path, encoding="utf-8") as f:
        manifest = json.load(f)
    entry = next((c for c in manifest.get("components") or [] if c.get("id") == component), None)
    if entry is None:
        sys.exit(f"{manifest_path} has no component {component}")
    entry["preview"] = path
    with open(manifest_path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(manifest, f, indent=2, ensure_ascii=False)
        f.write("\n")
    print(f"preview {component}: {path}, {size} x {size}, from a {width} x {height} view")


if __name__ == "__main__":
    main(sys.argv)
