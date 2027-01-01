# SPDX-License-Identifier: MIT
"""Extrude of Sketch Text whose letters' curves double back at a corner and
cross again a hair beyond it (mitcad#8065, GitHub mitcad/Mitcad#2132), with
the real kernel. Kept as the font draws them such contours cross themselves,
and Extrude failed with "the profile produced an invalid shape".

1. Always: a text with outlines of its own, fifteen synthetic letters, each a
   parabola and its mirror image, sheared, that meet at a corner and cross
   again 0.031 to 0.158 thousandths of an em beyond it: four blocks with the
   curves as a notch, four spikes between them, four blocks standing on a
   spike so flat that the loop between corner and crossing is a speck of ink,
   and three with a crotch in which such a speck hangs. One Extrude of the
   whole text, 10 mm: fifteen valid bodies of the volume worked out from the
   curves, also recomputed and opened again.
2. With the reporter's font (its archive in `github-2132/` under
   MITCAD_MITCAD_REPORTED, found by its content id; its licence is for
   personal use, so neither it nor its outlines are in the source): "The Marx
   Pour", the same on three lines as the reporter's picture shows it, and the
   alphabet in both cases. Every letter of a text extruded together, 10 mm, a
   new body; each letter by itself has its regions' area times 10 mm
   (`by_letter` of sketch-text-overlap-reported-test.py), e, a, P and o have
   openings, no region is a speck, and the letters add up to the text, which
   recomputes and opens again with the same volume. Without the font this part is left out and
   said so.

  python3 sketch-text-corner-crossings-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import importlib.util
import os
import string
import sys
import zipfile

FOLDER = "github-2132"
ARCHIVE = "7a99ae6a"  # the reporter's archive
FONT = "reported.otf"  # its font's name in the work folder
FAMILY = "the reported font"
DEPTH = 10.0  # mm, the reported Distance
HEIGHT = 10.0  # mm, the texts' size
OPEN = "eaPo"  # letters with an opening
# Less than any drawn part of a letter 10 mm high: a square unit of a font of
# 1,000 to the em (mm2).
SPECK = 1e-4

# The synthetic corner, em: where it is, how high the curves rise from it,
# half the width between their far ends, their shear.
CORNER = (0.3, 0.3)
RISE = 0.4
FLAT = 0.005  # their height in the flat spike
# The crotch: its depth, and where its curves cross again and how soon they bend.
DEEP = 0.3
CROTCHES = [(0.01, 0.45), (0.02, 0.45), (0.02, 0.475)]
HALF = 0.1
SHEAR = 0.3
SECOND = [3.1e-5, 1.08e-4, 1.35e-4, 1.58e-4]  # from the corner to where they cross


def load(name):
    """A test of this folder as a module, for its helpers."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), name + ".py")
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def fail(message):
    """A failure on one line, its start and its end: a report may show no more."""
    text = " | ".join(line.strip() for line in message.splitlines() if line.strip())
    print("FAIL: " + (text if len(text) <= 2000 else text[:300] + " ... " + text[-1700:]))
    sys.exit(1)


overlap = load("sketch-text-overlap-reported-test")
overlap.DEPTH = DEPTH
overlap.fail = fail
check = overlap.check
STATUS = {"expect": {"feature": overlap.EXTRUDE, "status": "ok"}}


def from_corner(side, second, rise=RISE):
    """One of the curves from the corner, a cubic, `rise` high; with `side` 1
    it ends on the left."""
    tau = second / rise
    q = [(0.0, 0.0), (side * HALF * tau / 2, rise / 2), (side * HALF * (tau - 1), rise)]

    def mix(a, b, f):
        return (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)

    cubic = [q[0], mix(q[0], q[1], 2 / 3), mix(q[1], q[2], 1 / 3), q[2]]
    return [[CORNER[0] + x + SHEAR * y, CORNER[1] + y] for x, y in cubic]


def synthetic_letter(notch, second):
    """A letter's contour, counter-clockwise, and the area it fills (em2)."""
    left, right = from_corner(1, second), from_corner(-1, second)
    tau = second / RISE
    between = 2 * HALF * RISE * (1 / 3 - tau / 2 + tau ** 3 / 6)
    if not notch:
        return [right, [right[3], left[3]], left[::-1]], between
    top = CORNER[1] + RISE
    contour = [[[0.05, 0.0], [0.55, 0.0]], [[0.55, 0.0], [0.55, top]], [[0.55, top], right[3]],
               right[::-1], left, [left[3], [0.05, top]], [[0.05, top], [0.05, 0.0]]]
    return contour, 0.5 * top - between

def flat_spike_letter(second):
    """A block standing on a flat spike, counter-clockwise, and the area it
    fills without the speck beyond the spike's point (em2)."""
    left, right = from_corner(1, second, FLAT), from_corner(-1, second, FLAT)
    tau = second / FLAT
    (x0, y0), x1, top = left[3], right[3][0], left[3][1] + 0.6
    contour = [right, [right[3], [x1, top]], [[x1, top], [x0, top]], [[x0, top], [x0, y0]], left[::-1]]
    return contour, 2 * HALF * FLAT * (1 / 3 - tau / 2 + tau ** 3 / 6) + 0.6 * (x1 - x0)

def crotch_letter(tau, bend):
    """A block with a crotch below, its curves x = side HALF (tau t - t2),
    y = rise t - DEEP t2 from the corner, counter-clockwise, and the area it
    fills without the speck in the crotch (em2)."""
    rise = DEEP * tau / bend

    def curve(side):
        q1, q2 = (side * HALF * tau / 2, rise / 2), (side * HALF * (tau - 1), rise - DEEP)
        cubic = [(0.0, 0.0), tuple(2 * a / 3 for a in q1),
                 tuple(2 * a / 3 + b / 3 for a, b in zip(q1, q2)), q2]
        return [[CORNER[0] + x, CORNER[1] + y] for x, y in cubic]

    def to(t):
        return 2 * DEEP * (t ** 4 / 4 - tau * t ** 3 / 3) - rise * (t ** 3 / 3 - tau * t ** 2 / 2)

    left, right = curve(1), curve(-1)
    (x0, y0), x1, top = left[3], right[3][0], 0.7
    contour = [left[::-1], right, [right[3], [x1, top]], [[x1, top], [x0, top]], [[x0, top], [x0, y0]]]
    return contour, (x1 - x0) * (top - y0) - 2 * HALF * (to(1.0) - to(tau))


def whole_again(cli, work, case, design, volume):
    """The saved design opened again and recomputed has the volume."""
    overlap.run(cli, work, case, [{"cmd": "recompute", "all": True}, STATUS,
                                  {"expect": {"total_volume": volume,
                                              "tolerance": overlap.VOLUME_TOLERANCE}}], design=design)


def synthetic(cli, work):
    letters = [synthetic_letter(notch, second) for notch in (True, False) for second in SECOND]
    letters += [flat_spike_letter(second) for second in SECOND]
    letters += [crotch_letter(tau, bend) for tau, bend in CROTCHES]
    content = string.ascii_lowercase[:len(letters)]
    family = "Synthetic Corners"
    text = {"id": "t1", "text": content, "at": [0, 0], "height": HEIGHT, "font": family,
            "glyphs": {"text": content, "font": family, "as_drawn": True,
                       "glyphs": [{"advance": 0.7, "contours": [contour]} for contour, _ in letters]}}
    volume = sum(area for _, area in letters) * HEIGHT ** 2 * DEPTH
    expected = {"expect": {"feature": overlap.EXTRUDE, "status": "ok", "bodies": len(letters),
                           "total_volume": volume, "tolerance": overlap.VOLUME_TOLERANCE}}
    design = os.path.join(work, "synthetic.mitcad")
    overlap.run(cli, work, "synthetic", [
        {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "texts": [text]}},
        {"cmd": "add_feature", "def": overlap.extrude_def([{"region": "r{t1}"}])},
        expected, {"cmd": "recompute", "all": True}, expected], save=design)
    whole_again(cli, work, "synthetic-again", design, volume)
    print(f"ok   {len(letters)} synthetic letters, {volume:.3f} mm3, also recomputed and opened again")


def find_font(work):
    """The reporter's font copied into the work folder; False without it."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"note: MITCAD_MITCAD_REPORTED/{FOLDER} is not there: the reported font is left out")
        return False
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (name.lower().endswith(".zip") and os.path.isfile(path)):
            continue
        with open(path, "rb") as f:
            if hashlib.sha256(f.read()).hexdigest()[:8] != ARCHIVE:
                continue
        # Only the font is read out: nothing is unpacked by the names the
        # archive gives.
        with zipfile.ZipFile(path) as archive:
            fonts = [m for m in sorted(archive.namelist())
                     if m.lower().endswith(".otf") and not m.startswith("__MACOSX")]
            check(fonts, f"the archive {ARCHIVE} holds no font")
            regular = [m for m in fonts if "regular" in m.lower()] or fonts
            with open(os.path.join(work, FONT), "wb") as f:
                f.write(archive.read(regular[0]))
        return True
    print(f"note: no archive {ARCHIVE} in {folder}: the reported font is left out")
    return False


def reported_text(cli, work, case, content):
    """One text in the reported font: its letters together and one by one."""
    sketch = [{"cmd": "sketch.create", "plane": "xy"},
              {"cmd": "sketch.add_text", "sketch": overlap.SKETCH, "text": content, "at": [0, 0],
               "height": HEIGHT, "font_file": FONT}]
    profiles = overlap.run(cli, work, f"{case}-sketch", sketch,
                           query={"query": "profiles", "sketch": overlap.SKETCH, "measures": True})
    table = overlap.letters(profiles, [(content, FAMILY, [0, 0])])
    letters = table[0][2]
    closed = [c for c, ink, counters in letters if not ink or (c in OPEN and not counters)]
    check(not closed, f"{case}: letters without ink or without their opening: {closed}")
    specks = [f"{c}: {r['region']} {r['area']} mm2, box {r.get('box')}, with {len(ink)} of ink and "
              f"{len(counters)} openings" for c, ink, counters in letters for r in ink + counters
              if r["area"] < SPECK]
    check(not specks, f"{case}: regions too small to be drawn: " + "; ".join(specks))
    ink = [r for _, regions, _ in letters for r in regions]
    # One by one first: a letter that does not extrude is named.
    measured = overlap.by_letter(cli, work, sketch, table)
    off = [f"{what}: {got:.4f} mm3 built, {expected:.4f} expected" for what, _, got, expected in measured
           if abs(got - expected) > overlap.LETTER_TOLERANCE * expected]
    check(not off, f"{case}: letters whose volume is not their area times {DEPTH} mm: " + "; ".join(off))
    design = os.path.join(work, f"{case}.mitcad")
    bodies = overlap.run(cli, work, f"{case}-extrude",
                         sketch + [{"cmd": "add_feature", "def": overlap.extrude_def(ink)}, STATUS,
                                   {"cmd": "recompute", "all": True}, STATUS],
                         save=design, query={"query": "bodies", "properties": True})
    built = sum(b.get("volume", 0.0) for b in bodies)
    alone = sum(got for _, whole, got, _ in measured if whole)
    check(abs(built - alone) <= overlap.VOLUME_TOLERANCE * alone,
          f"{case}: {built:.6f} mm3 together, the letters one by one {alone:.6f} mm3")
    whole_again(cli, work, f"{case}-again", design, built)
    print(f"ok   {case}: {len(letters)} letters, {built:.3f} mm3, also recomputed and opened again")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    synthetic(cli, work)
    if find_font(work):
        reported_text(cli, work, "phrase", "The Marx Pour")
        reported_text(cli, work, "three-lines", "The\nMarx\nPour")
        reported_text(cli, work, "capitals", string.ascii_uppercase)
        reported_text(cli, work, "small-letters", string.ascii_lowercase)
    return 0


if __name__ == "__main__":
    sys.exit(main())
