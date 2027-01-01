# SPDX-License-Identifier: MIT
"""A thin Pipe along a Projected Curve meshes on its surface (mitcad#8095,
GitHub mitcad/Mitcad#2142), through mitcad-cli on the real kernel.

The reporter's six commands: a pipe of 2.6 mm along a spline projected normal
to a cylinder's side. At the Medium preset its STL came pinched to 0.07 mm
from the curve where the pipe's radius is 1.3 mm, with 855 mm3 of the solid's
1 025; Low and High were right.

1. The STL at low, medium and high: every corner of a triangle, every edge's
   middle and every triangle's middle on the pipe's wall is as far from the
   curve as the pipe's radius, less at most the preset's deviation. (The
   corners alone lie on the surface in a pinched mesh too.) The mesh holds the
   solid's volume within 2 % at medium and high, and within 6 % at low, whose
   0.1 mm on so thin a pipe allows more (976 mm3 as reported, 4.8 % less).
2. The view's two tiers (mesh-compare): the pipe's wall is within the
   deviation the view has for a body of this size, and within its face bound.

  python3 pipe-projected-curve-mesh-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os
import struct
import subprocess
import sys
from bisect import bisect_left, bisect_right

import test_time_scale

TIMEOUT = test_time_scale.limit(120)
RADIUS = 1.3
# The preset's deviation (mm), and how much of the volume it may miss.
PRESETS = {"low": (0.1, 0.06), "medium": (0.03, 0.02), "high": (0.01, 0.02)}
# The curve's polyline is cut within 0.001 mm; the file has floats.
MARGIN = 0.005
# How near its ends (mm along the curve) a place is on the pipe's flat ends:
# they are square to the curve, up to 0.3 degrees from the first and the last
# piece of its polyline, 0.01 mm at the pipe's radius.
END = 0.02
# The view's deviation for a body 199 mm across: 0.01 mm times a power of the
# square root of 2, at most a thousandth of its size.
VIEW_DEVIATION = 0.16
VIEW_TRIANGLES = 20000

# The reporter's commands, as given.
REPORTED = [
    {"cmd": "add_feature", "name": "Wall", "def": {
        "type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 120, "height": 220,
        "operation": "new_body"}},
    {"cmd": "add_feature", "name": "Plane", "def": {
        "type": "construction_plane",
        "definition": {"type": "offset", "plane": "xz", "distance": 70}}},
    {"cmd": "sketch.create", "plane": "F2", "upright": True, "name": "Line"},
    {"cmd": "sketch.spline", "sketch": "F3", "points": [[-25, 8], [5, 60], [10, 120], [45, 190]]},
    {"cmd": "add_feature", "name": "Curve", "def": {
        "type": "intersection_curve", "first": {"sketch": "F3", "curves": ["c1"]},
        "second": {"geometry": [{"body": "F1.b0", "face": "F1:side0"}]}, "normal": True}},
    {"cmd": "add_feature", "name": "Rib", "def": {
        "type": "pipe", "path": {"feature": "F4"}, "section": "circular", "size": 2.6,
        "operation": "new_body"}},
]

failed = []


def check(condition, message):
    print(f"{'ok  ' if condition else 'FAIL'} {message}", flush=True)
    if not condition:
        failed.append(message)


def run(cli, folder, *arguments):
    """Runs mitcad-cli; the faces the mesher left off their surface, which
    its trace names with their triangles before and after, are printed."""
    done = subprocess.run([cli, *arguments], cwd=folder, capture_output=True, text=True,
                          encoding="utf-8", errors="replace", timeout=TIMEOUT,
                          env=dict(os.environ, MITCAD_MESH_TRACE="1"))
    if done.returncode != 0:
        sys.exit(f"FAIL: mitcad-cli {' '.join(arguments)}: exit {done.returncode}\n"
                 f"{done.stdout[-3000:]}\n{done.stderr[-3000:]}")
    for line in done.stderr.splitlines():
        if "split onto its surface" in line:
            print(line.strip(), flush=True)


def read_json(folder, name):
    with open(os.path.join(folder, name), encoding="utf-8") as file:
        return json.load(file)


def stl_triangles(path):
    with open(path, "rb") as file:
        data = file.read()
    count = struct.unpack_from("<I", data, 80)[0]
    if count == 0 or len(data) != 84 + 50 * count:
        sys.exit(f"FAIL: {path} is no binary STL file with triangles")
    triangles = []
    for i in range(count):
        v = struct.unpack_from("<12f", data, 84 + 50 * i)
        triangles.append((v[3:6], v[6:9], v[9:12]))
    return triangles


def volume_of(triangles):
    total = 0.0
    for a, b, c in triangles:
        total += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2])
                  + a[2] * (b[0] * c[1] - b[1] * c[0]))
    return total / 6.0


class Curve:
    """The projected curve, which rises along z from its start to its end."""

    def __init__(self, points):
        self.points = points
        self.heights = [p[2] for p in points]
        if any(b <= a for a, b in zip(self.heights, self.heights[1:])):
            sys.exit("FAIL: the curve does not rise all along: this test cannot measure from it")
        self.stations = [0.0]
        for a, b in zip(points, points[1:]):
            self.stations.append(self.stations[-1] + math.dist(a, b))

    def distance(self, p):
        """How far p is from the curve, and how far along the curve its
        nearest point is."""
        # The nearest point is within 1.5 mm of a point on the pipe.
        first = max(0, bisect_left(self.heights, p[2] - 1.5) - 1)
        last = min(len(self.points) - 1, bisect_right(self.heights, p[2] + 1.5))
        nearest = (math.inf, 0.0)
        for i in range(first, last):
            a, b = self.points[i], self.points[i + 1]
            d = [b[k] - a[k] for k in range(3)]
            t = sum((p[k] - a[k]) * d[k] for k in range(3)) / sum(x * x for x in d)
            t = min(1.0, max(0.0, t))
            nearest = min(nearest, (math.dist(p, [a[k] + t * d[k] for k in range(3)]),
                                    self.stations[i] + t * math.dist(a, b)))
        return nearest

    def at_end(self, station):
        """Whether a point there is on one of the pipe's flat ends."""
        return station <= END or station >= self.stations[-1] - END


def middle(*points):
    return tuple(sum(p[k] for p in points) / len(points) for k in range(3))


def check_export(folder, name, curve, volume):
    deviation, share = PRESETS[name]
    triangles = stl_triangles(os.path.join(folder, name + ".stl"))
    places = set()
    for a, b, c in triangles:
        places.update((a, b, c, middle(a, b, c)))
        # An edge once, whichever of its two triangles names it.
        places.update(middle(*sorted(edge)) for edge in ((a, b), (b, c), (c, a)))
    measured = [curve.distance(p) for p in places]
    wall = [(distance, station) for distance, station in measured if not curve.at_end(station)]
    least, station = min(wall)
    under = sum(distance < RADIUS - deviation - MARGIN for distance, _ in wall)
    most = max(distance for distance, _ in measured)
    held = volume_of(triangles)
    text = (f"{name}: {len(triangles)} triangles, {least:.4f} to {most:.4f} mm from the curve, "
            f"{held:.1f} mm3 of {volume:.1f}; nearest {station:.3f} mm along its {curve.stations[-1]:.3f}, "
            f"{under} of {len(wall)} places too near")
    check(least >= RADIUS - deviation - MARGIN and most <= RADIUS + deviation + MARGIN, text)
    check(abs(held - volume) <= share * volume, f"{name}: the volume within {share:.0%}")


def check_view(cli, folder):
    run(cli, folder, "mesh-compare", "tube.mitcad", "--a", "checked", "--b", "delabella",
        "--report", "view.json")
    report = read_json(folder, "view.json")
    columns = report["columns"]
    pipe = report["bodies"].index("F5.b0")
    walls = [face for face in (dict(zip(columns, row)) for row in report["faces"])
             if face["body"] == pipe and face["surface"] != "plane"]
    check(len(walls) > 0, f"the pipe has {len(walls)} faces round it")
    for side, tier in (("a", "final"), ("b", "preview")):
        for face in walls:
            off = face["deviation_" + side]
            count = face["triangles_" + side]
            check(face["triangulated_" + side] and off <= VIEW_DEVIATION + MARGIN
                  and count <= VIEW_TRIANGLES,
                  f"the view's {tier} tier: a {face['surface']} face {off:.4f} mm off in {count} triangles")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    given = parser.parse_args()
    folder = os.path.abspath(given.work)
    os.makedirs(folder, exist_ok=True)
    cli = os.path.abspath(given.cli)
    exports = [{"cmd": "export", "path": name + ".stl", "bodies": ["F5.b0"], "refinement": name}
               for name in PRESETS]
    curves_query = {"query": {"query": "feature_curves"}}
    for name in PRESETS:
        if os.path.exists(os.path.join(folder, name + ".stl")):
            os.remove(os.path.join(folder, name + ".stl"))
    with open(os.path.join(folder, "tube.json"), "w", encoding="utf-8") as file:
        json.dump(REPORTED + exports + [curves_query], file)
    run(cli, folder, "run", "tube.json", "--answers", "answers.json", "--save", "tube.mitcad", "--force")
    curves = read_json(folder, "answers.json")[-1]
    points = next(curve["points"] for curve in curves if curve["uid"] == "F4")
    length = sum(math.dist(a, b) for a, b in zip(points, points[1:]))
    # A round section square to its path: its area times the path's length.
    volume = math.pi * RADIUS ** 2 * length
    check(abs(volume - 1025) < 2, f"the pipe is the reported one: {length:.2f} mm long, {volume:.1f} mm3")
    if points[0][2] > points[-1][2]:
        points.reverse()
    curve = Curve(points)
    for name in PRESETS:
        check_export(folder, name, curve, volume)
    check_view(cli, folder)
    if failed:
        sys.exit(f"{len(failed)} checks failed")


if __name__ == "__main__":
    main()
