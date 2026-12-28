#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Draws the print patterns' icons, app/icons/print-pattern-*.svg (mitcad#7112).

One icon per pattern of the print settings' pattern choices
(core/print-keys/src/table.rs: infill, surfaces, ironing, support), each a
small square filled with the pattern's lines as seen from above. The lines
are computed here from how the pattern runs; nothing is copied or traced from
another program's icons.

The square is 14 x 14 cells; a cell is one pixel of the icon at its size in
rows (16), so a straight line at n + 0.5 is sharp there and at 32. Lines have
the icon family's weight (1.3 of the 24 grid) in the outline's colour; a line
of another layer, or one not printed yet, is in the muted colour. The colours
are the icons' roles (app/framework/Icons.cpp).

The results are committed; run this after changing a drawing or adding a
pattern (its value, "_" written "-", is the icon's name after print-pattern-).

Usage: tools/make-pattern-icons.py [--check]
  --check  writes nothing; fails when a committed icon differs
"""

import math
import sys
from pathlib import Path

ICONS = Path(__file__).resolve().parent.parent / "app" / "icons"
SIDE = 14.0  # the square, in cells
CELL = 1.5  # a cell in the icon's 24 grid
WEIGHT = 1.3
# Lines end where their round caps touch the square's edge.
EDGE = WEIGHT / CELL / 2
OUTLINE = "#2b3a4a"
MUTED = "#9aa3ad"
SURFACE = "#dbe7f7"
MIDDLE = SIDE / 2
# The middle of a figure with a level or upright line through it: a pixel's
# centre, for the square's own middle lies between two pixels.
AXIS = MIDDLE - 0.5


def clip_segment(a, b, low, high):
    """The part of a segment inside the square low..high, or None."""
    start, end = 0.0, 1.0
    for axis in (0, 1):
        delta = b[axis] - a[axis]
        for sign, bound in ((-1, -low), (1, high)):
            toward = sign * delta
            room = bound - sign * a[axis]
            if abs(toward) < 1e-12:
                if room < -1e-9:
                    return None
            elif toward > 0:
                end = min(end, room / toward)
            else:
                start = max(start, room / toward)
    if end - start < 1e-9:
        return None

    def at(t):
        return (a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]))

    return at(start), at(end)


def clip(line, low=EDGE, high=SIDE - EDGE):
    """A polyline's parts inside the square."""
    parts = []
    for a, b in zip(line, line[1:]):
        kept = clip_segment(a, b, low, high)
        if kept is None:
            continue
        if parts and math.dist(parts[-1][-1], kept[0]) < 1e-6:
            parts[-1].append(kept[1])
        else:
            parts.append(list(kept))
    return parts


def clip_all(lines):
    return [part for one in lines for part in clip(one)]


def simplified(line, tolerance=0.02):
    """A polyline without the points its neighbours already describe."""
    if len(line) < 3:
        return line
    (ax, ay), (bx, by) = line[0], line[-1]
    length = math.hypot(bx - ax, by - ay)
    farthest, index = 0.0, 0
    for i, (x, y) in enumerate(line[1:-1], 1):
        away = (
            abs((bx - ax) * (y - ay) - (by - ay) * (x - ax)) / length
            if length > 1e-9
            else math.hypot(x - ax, y - ay)
        )
        if away > farthest:
            farthest, index = away, i
    if farthest <= tolerance:
        return [line[0], line[-1]]
    return simplified(line[: index + 1], tolerance)[:-1] + simplified(line[index:], tolerance)


def family(angle, offsets, middle=(MIDDLE, MIDDLE), reach=40.0):
    """Parallel lines at an angle (degrees), each offset from the middle."""
    along = (math.cos(math.radians(angle)), math.sin(math.radians(angle)))
    across = (-along[1], along[0])
    lines = []
    for offset in offsets:
        x, y = middle[0] + offset * across[0], middle[1] + offset * across[1]
        lines.append(
            [
                (x - reach * along[0], y - reach * along[1]),
                (x + reach * along[0], y + reach * along[1]),
            ]
        )
    return lines


def level_curves(value, steps=140, low=0.0, high=SIDE):
    """The curves value(x, y) = 0 inside the square, joined to polylines."""
    size = (high - low) / steps
    grid = [
        [value(low + i * size, low + j * size) or 1e-9 for j in range(steps + 1)]
        for i in range(steps + 1)
    ]

    def crossing(p, q):
        """The curve's point on the grid edge p-q, by the edge."""
        a, b = grid[p[0]][p[1]], grid[q[0]][q[1]]
        t = a / (a - b)
        return (
            low + (p[0] + t * (q[0] - p[0])) * size,
            low + (p[1] + t * (q[1] - p[1])) * size,
        )

    points, links = {}, {}
    for i in range(steps):
        for j in range(steps):
            corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
            cut = []
            for k in range(4):
                p, q = sorted((corners[k], corners[(k + 1) % 4]))
                if (grid[p[0]][p[1]] > 0) != (grid[q[0]][q[1]] > 0):
                    points[p, q] = crossing(p, q)
                    cut.append((p, q))
            for a, b in zip(cut[::2], cut[1::2]):
                links.setdefault(a, []).append(b)
                links.setdefault(b, []).append(a)
    curves = []
    # The open curves from their ends first, then the closed ones.
    for start in sorted(links, key=lambda edge: (len(links[edge]), edge)):
        while links[start]:
            curve = [points[start]]
            at = start
            while links[at]:
                after = links[at].pop()
                links[after].remove(at)
                at = after
                curve.append(points[at])
            curves.append(curve)
    return curves


def closed(points):
    return [*points, points[0]]


def ring(sides, radius, turn=0.0, middle=(MIDDLE, MIDDLE)):
    """A regular polygon's outline, a corner at the angle `turn`."""
    return closed(
        [
            (
                middle[0] + radius * math.cos(math.radians(turn + 360 * k / sides)),
                middle[1] + radius * math.sin(math.radians(turn + 360 * k / sides)),
            )
            for k in range(sides)
        ]
    )


def square(inset):
    far = SIDE - inset
    return closed([(inset, inset), (far, inset), (far, far), (inset, far)])


def level(y, x1=EDGE, x2=SIDE - EDGE):
    return [(x1, y), (x2, y)]


def upright(x, y1=EDGE, y2=SIDE - EDGE):
    return [(x, y1), (x, y2)]


def concentric():
    return [square(0.5), square(3.5), square(6.5)], []


def spiral_inset():
    """The walls' inset wound inwards in one line."""
    outer = [(0.5, 0.5), (13.5, 0.5), (13.5, 13.5), (0.5, 13.5), (0.5, 4.5)]
    return [outer + [(9.5, 4.5), (9.5, 9.5), (4.5, 9.5)]], []


def slanted(offsets, up=True):
    """Lines at 45 degrees, each offset sideways from the middle."""
    return family(-45 if up else 45, [offset / math.sqrt(2) for offset in offsets])


def rectilinear():
    """The layers' two directions, each on its side of the diagonal."""
    lines = []
    for k in (2, 6, 10):
        # Along the diagonal below it, square to it above it.
        lines.append([(14.0 - EDGE, k + EDGE), (k + EDGE, 14.0 - EDGE)])
    for k in (-8, -4, 0, 4, 8):
        end = (14.0 - k) / 2 - 1.0
        lines.append([(end - 20, end + k - 20), (end, end + k)])
    return lines, []


def aligned_rectilinear():
    return [upright(x) for x in (2.5, 5.5, 8.5, 11.5)], []


def grid():
    at = (2.5, 6.5, 10.5)
    return [upright(x) for x in at] + [level(y) for y in at], []


def rectilinear_grid():
    return [upright(x) for x in (2.5, 5.5, 8.5, 11.5)] + [level(y) for y in (3.5, 10.5)], []


def rectilinear_interlaced():
    """Lines of both directions, over and under each other in turn."""
    at = (1.5, 5.5, 8.5, 12.5)
    lines = []
    for i, x in enumerate(at):
        breaks = [y for j, y in enumerate(at) if (i + j) % 2]
        y = EDGE
        for stop in breaks:
            lines.append(upright(x, y, stop - 1.5))
            y = stop + 1.5
        lines.append(upright(x, y))
    for j, y in enumerate(at):
        breaks = [x for i, x in enumerate(at) if not (i + j) % 2]
        x = EDGE
        for stop in breaks:
            lines.append(level(y, x, stop - 1.5))
            x = stop + 1.5
        lines.append(level(y, x))
    return [line for line in lines if math.dist(*line) > 0.5 and line[0] <= line[1]], []


def line():
    """Every other line tilted, none joined."""
    straight = [upright(x) for x in (0.5, 6.5, 12.5)]
    return straight + [[(x + 1.5, EDGE), (x - 1.5, SIDE - EDGE)] for x in (3.5, 9.5)], []


def serpentine(at, low, high, first_low=True):
    """Upright lines joined in turn at their ends."""
    points = []
    for k, x in enumerate(at):
        ends = [(x, low), (x, high)]
        points += ends if (k % 2 == 0) == first_low else ends[::-1]
    return points


def zigzag():
    return [serpentine((0.5, 3.5, 6.5, 9.5, 12.5), 0.5, 13.5) + [(SIDE, 13.5)]], []


def crosszag():
    """The zigzag, and the layer below's moved by half a step."""
    return [serpentine((1.5, 5.5, 9.5, 13.5), 0.5, 13.5)], [upright(x) for x in (3.5, 7.5, 11.5)]


def lockedzag():
    """The skin's dense lines at the walls locked into the skeleton's."""
    lines = [level(y) for y in (2.5, 6.5, 10.5)]
    for y in (0.5, 4.5, 8.5, 12.5):
        lines += [level(y, EDGE, 4.0), level(y, 10.0, SIDE - EDGE)]
    return lines, []


def monotonic():
    """Slanted lines joined at the edge in one order: the last one to come."""
    line = [(10.5, 0.5), (13.5, 3.5), (13.5, 8.5), (5.5, 0.5), (0.5, 0.5), (13.5, 13.5), (8.5, 13.5), (0.5, 5.5)]
    return [line], [[(0.5, 10.5), (3.5, 13.5)]]


def monotonic_line():
    return [level(y, 0.5, 13.5) for y in (0.5, 3.5, 6.5)], [level(y, 0.5, 13.5) for y in (9.5, 12.5)]


def monotonic_lines():
    lines = slanted((-10, -5, 0, 5, 10))
    return lines[:3], lines[3:]


def global_monotonic_line():
    lines = [level(y, a, b) for y in (0.5, 3.5, 6.5, 9.5, 12.5) for a, b in ((0.5, 4.5), (9.5, 13.5))]
    return lines[:6], lines[6:]


HEIGHT = math.sqrt(3) / 2


def three_ways(pitch, shift, middle=(MIDDLE, MIDDLE)):
    """Lines of three directions. With no shift they meet in common points
    (triangles), at half a pitch in pairs (hexagons and triangles)."""
    offsets = [k * pitch + shift for k in range(-4, 5)]
    return [one for angle in (0, 120, 240) for one in family(angle, offsets, middle)]


def triangles():
    return three_ways(6.0, 0.0, (AXIS, AXIS)), []


def stars():
    """Three families that meet in pairs: hexagons and triangles."""
    return three_ways(7.0, 3.5), []


def zigzags(low, high, middle=AXIS):
    """A row of equal triangles between two levels."""
    half = (high - low) / HEIGHT / 2
    points = [(middle + k * half, low if k % 2 == 0 else high) for k in range(-9, 10)]
    return [points, level(low), level(high)]


def cubic():
    """A layer through cubes on their corners: lines of three directions that
    do not share their points, so large triangles and small ones."""
    small, pitch = 4.0, 10.0
    tip = 0.5 + small
    lines = [level(0.5), level(0.5 + pitch)]
    for k in (-1, 0, 1):
        apex = (AXIS + k * pitch / HEIGHT, tip)
        lines += family(60, [0], apex) + family(-60, [0], apex)
    return lines, []


def adaptive_cubic():
    """Triangles of half the size at the walls, one large one between them."""
    top, low, middle = 0.5, 12.5, 6.5
    half = (low - top) / HEIGHT / 2
    lines = [level(top), level(low), [(AXIS - half, low), (AXIS, top), (AXIS + half, low)]]
    for side in (-1, 1):
        wall = AXIS + side * half
        lines.append([(wall, middle), (AXIS + side * half / 2, middle), (wall, top)])
    return lines, []


def support_cubic():
    """Small triangles under the top, large ones below."""
    return zigzags(0.5, 4.5) + zigzags(4.5, 13.5), []


def quarter_cubic():
    """A layer through tetrahedra and truncated ones: large triangles with
    small ones set in them."""
    top, low = 0.5, 12.5
    half = (low - top) / HEIGHT / 2
    large = closed([(AXIS - half, low), (AXIS, top), (AXIS + half, low)])
    middle = (top + low) / 2
    small = closed([(AXIS - half / 2, middle), (AXIS + half / 2, middle), (AXIS, low)])
    return [large, small], []


def honeycomb():
    side = 3.0 / HEIGHT
    lines = []
    for i in range(-3, 4):
        for j in range(-3, 4):
            x = AXIS + side * 2 * HEIGHT * (i + (j % 2) / 2)
            y = MIDDLE + 1.5 * side * j
            corners = ring(6, side, 30, (x, y))
            lines += [corners[k : k + 2] for k in (0, 1, 2)]
    return lines, []


def honeycomb_3d():
    """A layer of truncated octahedra: octagons, squares between them."""
    width = 8.0
    lines = []
    for x in (AXIS - width, AXIS, AXIS + width):
        for y in (AXIS - width, AXIS, AXIS + width):
            lines.append(ring(8, width / 2 / math.cos(math.pi / 8), 22.5, (x, y)))
    return lines, []


def lateral_honeycomb():
    """Upright walls that meet in this layer and part in the next."""
    return [upright(x) for x in (3.5, 10.5)], [upright(x) for x in (1.5, 5.5, 8.5, 12.5)]


def lateral_lattice():
    return [upright(x) for x in (2.5, 4.5, 9.5, 11.5)], []


def lattice_2d():
    return slanted((-12, -9, -2, 1, 8, 11)), []


def lightning():
    tree = [
        [(0.5, 13.5), (4.5, 9.5), (4.5, 5.5), (8.0, 2.0), (8.0, 0.5)],
        [(4.5, 9.5), (9.0, 9.5), (13.5, 5.0)],
        [(9.0, 9.5), (12.0, 12.5), (12.0, 13.5)],
        [(4.5, 5.5), (1.0, 2.0)],
    ]
    return tree, []


def crosshatch():
    """The layers of one direction cut back over those of the other."""
    lines = [upright(x, EDGE, 5.5) for x in (0.5, 3.5, 6.5, 9.5, 12.5)]
    return lines + [level(y) for y in (7.5, 10.5, 13.5)], []


def gyroid():
    scale, z = 2 * math.pi / 10.0, math.pi / 2.6

    def value(x, y):
        x, y = (x - MIDDLE) * scale, (y - MIDDLE) * scale
        return math.sin(x) * math.cos(y) + math.sin(y) * math.cos(z) + math.sin(z) * math.cos(x)

    return level_curves(value), []


def tpms_d():
    scale, z = 2 * math.pi / 14.0, math.pi / 8

    def value(x, y):
        x, y = (x - MIDDLE) * scale, (y - MIDDLE) * scale
        return math.cos(x) * math.cos(y) * math.cos(z) - math.sin(x) * math.sin(y) * math.sin(z)

    return level_curves(value), []


def tpms_fk():
    scale, z = 2 * math.pi / 17.0, math.pi / 8

    def value(x, y):
        x, y = (x - MIDDLE) * scale, (y - MIDDLE) * scale
        return (
            math.cos(2 * x) * math.sin(y) * math.cos(z)
            + math.cos(x) * math.cos(2 * y) * math.sin(z)
            + math.sin(x) * math.cos(y) * math.cos(2 * z)
        )

    return level_curves(value), []


def hilbert():
    """The curve of 4 x 4 points."""

    def point(index, order=4):
        x = y = 0
        size = 1
        while size < order:
            right = 1 & (index // 2)
            up = 1 & (index ^ right)
            if not up:
                if right:
                    x, y = size - 1 - x, size - 1 - y
                x, y = y, x
            x, y = x + size * right, y + size * up
            index //= 4
            size *= 2
        return x, y

    at = (1.5, 5.5, 8.5, 12.5)
    return [[(at[x], at[y]) for x, y in map(point, range(16))]], []


def spiral(pitch, reach, chords):
    """An Archimedean spiral from the middle, in chords per turn."""
    count = int(reach / pitch * chords)
    return [
        (
            MIDDLE + pitch * k / chords * math.cos(2 * math.pi * k / chords),
            MIDDLE + pitch * k / chords * math.sin(2 * math.pi * k / chords),
        )
        for k in range(count + 1)
    ]


def archimedean_chords():
    return [spiral(4.0, 11.0, 4)], []


def archimedean_spiral():
    return [spiral(3.0, 6.5, 72)], []


def octagram_spiral():
    """Eight-pointed stars wound outwards."""
    line = []
    pitch, count = 5.0, 16
    for k in range(count * 2 + 1):
        radius = pitch * (0.25 + k / count) * (1.0 if k % 2 else 0.68)
        angle = 2 * math.pi * k / count
        line.append((MIDDLE + radius * math.cos(angle), MIDDLE + radius * math.sin(angle)))
    return [line], []


def hollow():
    return [square(0.5)], []


# The value as the key table names it ("_" written "-"): its drawing and
# what it shows.
PATTERNS = {
    "concentric": (concentric, "the walls' outline, inset again and again"),
    "rectilinear": (rectilinear, "parallel lines, the next layer's the other way: a layer on each side"),
    "grid": (grid, "lines of both directions in one layer"),
    "line": (line, "separate lines, every other one tilted"),
    "cubic": (cubic, "a layer through cubes on their corners: large and small triangles"),
    "triangles": (triangles, "lines of three directions through common points"),
    "stars": (stars, "lines of three directions: hexagons and triangles"),
    "gyroid": (gyroid, "a layer of the gyroid"),
    "honeycomb": (honeycomb, "hexagons"),
    "adaptivecubic": (adaptive_cubic, "a layer of cubes, small at the walls and large in the middle"),
    "monotonic": (monotonic, "slanted lines joined in one order, the last one to come"),
    "monotonicline": (monotonic_line, "separate lines in one order, the last ones to come"),
    "alignedrectilinear": (aligned_rectilinear, "parallel lines, the same in every layer"),
    "3dhoneycomb": (honeycomb_3d, "a layer of truncated octahedra: octagons and squares"),
    "hilbertcurve": (hilbert, "the Hilbert curve"),
    "archimedeanchords": (archimedean_chords, "a spiral of straight chords across the whole square"),
    "octagramspiral": (octagram_spiral, "a spiral of eight-pointed stars"),
    "supportcubic": (support_cubic, "cubes, small ones under the top and large ones below"),
    "lightning": (lightning, "branches growing from the walls"),
    "crosshatch": (crosshatch, "the layers of one direction beside those of the other"),
    "zigzag": (zigzag, "one line back and forth"),
    "crosszag": (crosszag, "one line back and forth, the layer below's moved"),
    "lockedzag": (lockedzag, "dense lines at the walls locked into sparse ones"),
    "2dlattice": (lattice_2d, "slanted walls: lines in pairs"),
    "ironingarchimedeanspiral": (archimedean_spiral, "a round spiral"),
    "globalmonotonicline": (global_monotonic_line, "separate lines in one order over several parts"),
    "quartercubic": (quarter_cubic, "a layer of tetrahedra: small triangles in a large one"),
    "lateral-honeycomb": (lateral_honeycomb, "a honeycomb on its side: walls together, the next layer's apart"),
    "lateral-lattice": (lateral_lattice, "a lattice on its side: lines in pairs"),
    "tpmsd": (tpms_d, "a layer of the Schwarz D surface"),
    "tpmsfk": (tpms_fk, "a layer of the Fischer-Koch S surface"),
    "spiralinset": (spiral_inset, "the walls' outline wound inwards in one line"),
    "monotoniclines": (monotonic_lines, "separate slanted lines in one order, the last ones to come"),
    "rectilinear-interlaced": (rectilinear_interlaced, "lines of both directions, interlaced"),
    "rectilinear-grid": (rectilinear_grid, "lines of both directions, one way closer"),
    "hollow": (hollow, "the outline alone"),
}


def number(cells):
    """A coordinate in the icon's 24 grid."""
    text = f"{CELL + CELL * cells:.2f}".rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


def path(lines):
    parts = []
    for one in clip_all(lines):
        points = simplified(one)
        parts.append(
            "M"
            + " ".join(f"{number(x)} {number(y)}" for x, y in points[:1])
            + " L"
            + " ".join(f"{number(x)} {number(y)}" for x, y in points[1:])
        )
    return " ".join(parts)


def drawing(name):
    draw, shows = PATTERNS[name]
    front, back = draw()
    rows = [
        "<!-- SPDX-License-Identifier: MIT -->",
        "<!-- MitCad icon: 24 x 24, written by tools/make-pattern-icons.py. -->",
        f"<!-- A print pattern from above (mitcad#7112): {shows}. -->",
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" '
        f'stroke="{OUTLINE}" stroke-width="{WEIGHT}" stroke-linejoin="round" stroke-linecap="round">',
        f'  <rect x="1.5" y="1.5" width="21" height="21" rx="1.5" fill="{SURFACE}" stroke="none"/>',
    ]
    if back:
        rows.append(f'  <path d="{path(back)}" stroke="{MUTED}"/>')
    rows.append(f'  <path d="{path(front)}"/>')
    rows.append("</svg>")
    return "\n".join(rows) + "\n"


def main():
    check = sys.argv[1:] == ["--check"]
    if sys.argv[1:] and not check:
        raise SystemExit(__doc__)
    differs = []
    for name in PATTERNS:
        file = ICONS / f"print-pattern-{name}.svg"
        text = drawing(name)
        if not check:
            file.write_text(text, encoding="utf-8", newline="\n")
        elif not file.is_file() or file.read_text(encoding="utf-8") != text:
            differs.append(file.name)
    if differs:
        raise SystemExit("differs from its drawing: " + ", ".join(differs))
    print(f"{'Checked' if check else 'Wrote'} {len(PATTERNS)} icons in app/icons")


if __name__ == "__main__":
    main()
