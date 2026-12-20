#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The stripes' directions next to the long joint of the two Pine plates of
the reported design (mitcad#2624, GitHub mitcad/Mitcad#663), measured in a
picture of the 3D view's framebuffer (the TestDriver's screenshot-view),
for the UI tests that run tools/ui-scripts/wood-grain-reported.mitcad-ui
(tools/ui-macos-wood-grain-reported-test.sh and
tools/ui-windows-wood-grain-reported-test.ps1, mitcad#3775). The same
measurement as tools/ui-wood-grain-reported-test.sh's `joint` on Linux,
which reads a screen dump instead.

Usage: ui-wood-grain-joint.py measure <log> <picture.png> [joint column]
       ui-wood-grain-joint.py expect <json> <minimum> <factor> <margin>
       ui-wood-grain-joint.py same <json> <json>
       ui-wood-grain-joint.py field <json> <name>

measure: the places come from the app's log, from the lines logged before
the script's step that took the picture ("TestDriver: line <n>:
screenshot-view .../<picture.png>"): the view's place and size in the
window ("View area x y w h"), and each plate's middle ("Body F3.b0 in O1
at x,y", Body1, x 0..40 mm; "Body F4.b0 in O1 at x,y", Body2, x 40..70
mm; both y 0..200 mm; window coordinates, logical pixels). The picture's
width over the view's gives the device pixel ratio. Prints JSON: the
joint's column in the picture (the darkest column near where it should
be: the bodies' edges drawn along it; or the one given, for the rendered
view, which draws no edges), the scale (picture pixels per mm), and in
windows 30 mm long along the joint (y 10..190 mm) the direction of the
stripes (the structure tensor of the pixels, smoothed over 5 x 5) in a
strip 10 mm wide on each side, 4 px from the joint ("near"), and in a
strip as far again from it on the same body ("far"):
  across   the mean difference (degrees) between the two near strips
  within   the mean difference between a body's near and far strips (the
           same distance apart), of both bodies
  contrast the luminance's spread in the near strips (texture drawn)
or {"error": ...} when the places are not found or not side by side.

expect: prints "ok across <a> degrees, within <w>" and exits 0 when the
directions differ across the joint by at least <minimum> degrees,
<factor> times and <margin> degrees more than within a body; else prints
why and exits 1. same: exits 0 when two measurements found the same
joint column and their across and within agree within 0.3 degrees.
field: prints one value of a measurement. A <json> given as @<file> is read
from the file (the Windows test, mitcad#3775: Windows PowerShell passes
no double quotes inside a native program's argument).

Only the standard library is used.
"""
import importlib.util
import json
import math
import os
import re
import sys


def load_stats():
    here = os.path.dirname(os.path.abspath(__file__))
    spec = importlib.util.spec_from_file_location("stats", os.path.join(here, "ui-image-stats.py"))
    stats = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(stats)
    return stats


def places(log_path, picture):
    """The view area and both plates' middles logged before the step that
    took the picture: (view x, y, w, h), (x, y), (x, y); or a reason."""
    shot = re.compile(r"TestDriver: line \d+: screenshot-view .*" + re.escape(os.path.basename(picture)))
    area = re.compile(r"^View area (-?\d+) (-?\d+) (\d+) (\d+)")
    body = {"F3.b0": re.compile(r"^Body F3\.b0 in O1 at (-?\d+),(-?\d+)"),
            "F4.b0": re.compile(r"^Body F4\.b0 in O1 at (-?\d+),(-?\d+)")}
    view, at = None, {}
    with open(log_path, encoding="utf-8", errors="replace") as stream:
        for line in stream:
            if shot.search(line):
                break
            match = area.match(line)
            if match:
                view = tuple(int(v) for v in match.groups())
            for uid, pattern in body.items():
                match = pattern.match(line)
                if match:
                    at[uid] = (int(match.group(1)), int(match.group(2)))
        else:
            return "the log has no step that took %s" % os.path.basename(picture)
    if view is None:
        return "no \"View area\" logged before %s" % os.path.basename(picture)
    for uid in ("F3.b0", "F4.b0"):
        if uid not in at:
            return "no place logged for %s in O1 before %s" % (uid, os.path.basename(picture))
    return view, at["F3.b0"], at["F4.b0"]


def measure(log_path, path, given):
    stats = load_stats()
    found = places(log_path, path)
    if isinstance(found, str):
        return {"error": found}
    view, b1, b2 = found
    width, height, bpp, data = stats.read_png(path)
    if view[2] <= 0:
        return {"error": "the view has no width: %s" % (view,)}
    ratio = float(width) / view[2]
    # The plates' middles in the picture's pixels.
    c1 = ((b1[0] - view[0]) * ratio, (b1[1] - view[1]) * ratio)
    c2 = ((b2[0] - view[0]) * ratio, (b2[1] - view[1]) * ratio)
    scale = abs(c2[0] - c1[0]) / 35.0
    if not 1.0 <= scale <= 30.0 or abs(c2[1] - c1[1]) > 2 * scale:
        return {"error": "the bodies are not side by side in the view: %s %s" % (c1, c2)}
    side = 1 if c2[0] > c1[0] else -1  # Body1 to Body2 in the picture
    middle = (c1[1] + c2[1]) / 2.0
    top = int(round(middle - 90.0 * scale)) - 2
    rows_needed = int(round(180.0 * scale)) + 4
    predicted = int(round(c1[0] + side * 20.0 * scale))
    reach = int(math.ceil(30.0 * scale)) + 12
    left = predicted - reach
    if left < 0 or top < 0 or left + 2 * reach + 1 > width or top + rows_needed > height:
        return {"error": "the joint's strips do not fit in the picture (%dx%d): left %d top %d" %
                (width, height, left, top)}
    lum = []
    for y in range(top, top + rows_needed):
        line = data[y]
        row = []
        for x in range(left, left + 2 * reach + 1):
            r, g, b = line[x * bpp], line[x * bpp + 1], line[x * bpp + 2]
            row.append(0.2126 * r + 0.7152 * g + 0.0722 * b)
        lum.append(row)
    if given:
        joint = int(given)
    else:
        # The edges along the joint: the darkest column near it.
        def column_mean(x):
            return sum(row[x - left] for row in lum) / len(lum)
        joint = min(range(predicted - 8, predicted + 9), key=column_mean)
    skip = 4
    strip_width = int(round(10.0 * scale))
    window = int(round(30.0 * scale))

    def strip(direction, start):
        """Columns start..start+width px from the joint towards direction,
        in increasing x."""
        xs = sorted(joint + direction * (start + k) for k in range(strip_width))
        return [[row[x - left] for x in xs] for row in lum]

    def smoothed(pic):
        """The mean of each 5 x 5 square (the picture 4 px smaller)."""
        h, w = len(pic), len(pic[0])
        across = [[sum(row[x:x + 5]) / 5.0 for x in range(w - 4)] for row in pic]
        return [[sum(across[y + k][x] for k in range(5)) / 5.0 for x in range(w - 4)] for y in range(h - 4)]

    def directions(pic):
        """The stripes' direction (radians) in each window along the joint."""
        pic = smoothed(pic)
        out = []
        for start in range(0, len(pic) - window + 1, window):
            xx = yy = xy = 0.0
            for y in range(max(start, 1), min(start + window, len(pic) - 1)):
                row, up, down = pic[y], pic[y - 1], pic[y + 1]
                for x in range(1, len(row) - 1):
                    gx = (row[x + 1] - row[x - 1]) / 2.0
                    gy = (down[x] - up[x]) / 2.0
                    xx += gx * gx
                    yy += gy * gy
                    xy += gx * gy
            out.append(0.5 * math.atan2(2.0 * xy, xx - yy))
        return out

    def spread(pic):
        values = [v for row in pic for v in row]
        mean = sum(values) / len(values)
        return math.sqrt(sum((v - mean) ** 2 for v in values) / len(values))

    def mean_difference(a, b):
        return math.degrees(sum(abs(p - q) for p, q in zip(a, b)) / len(a)) if a else 0.0

    near1, far1 = strip(-side, skip), strip(-side, 3 * skip + strip_width)
    near2, far2 = strip(side, skip), strip(side, 3 * skip + strip_width)
    d_near1, d_far1 = directions(near1), directions(far1)
    d_near2, d_far2 = directions(near2), directions(far2)
    return {
        "joint": joint, "scale": round(scale, 3), "ratio": round(ratio, 3), "windows": len(d_near1),
        "across": round(mean_difference(d_near1, d_near2), 2),
        "within": round((mean_difference(d_near1, d_far1) + mean_difference(d_near2, d_far2)) / 2.0, 2),
        "contrast": round(min(spread(near1), spread(near2)), 2),
    }


def expect(d, minimum, factor, margin):
    if "error" in d:
        return False, d["error"]
    if d["windows"] < 4 or d["contrast"] < 2.0:
        return False, "the plates or their texture are not found in the view: %s" % json.dumps(d)
    if d["across"] < minimum or d["across"] < factor * d["within"] or d["across"] < d["within"] + margin:
        return False, "the grain continues across the joint: %s" % json.dumps(d)
    return True, "ok across %s degrees, within %s" % (d["across"], d["within"])


def load(text):
    """A measurement given as JSON, or as @<file> holding it."""
    if text.startswith("@"):
        with open(text[1:], encoding="utf-8-sig") as stream:
            return json.load(stream)
    return json.loads(text)


def main():
    args = sys.argv[1:]
    if len(args) in (3, 4) and args[0] == "measure":
        print(json.dumps(measure(args[1], args[2], args[3] if len(args) == 4 else "")))
        return 0
    if len(args) == 5 and args[0] == "expect":
        ok, words = expect(load(args[1]), *(float(v) for v in args[2:5]))
        print(words)
        return 0 if ok else 1
    if len(args) == 3 and args[0] == "same":
        a, b = load(args[1]), load(args[2])
        if "error" in a or "error" in b:
            return 1
        same = a.get("joint") == b.get("joint") and all(abs(a[k] - b[k]) <= 0.3 for k in ("across", "within"))
        return 0 if same else 1
    if len(args) == 3 and args[0] == "field":
        print(load(args[1]).get(args[2], ""))
        return 0
    sys.stderr.write(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main())
