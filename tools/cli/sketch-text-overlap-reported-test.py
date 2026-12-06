# SPDX-License-Identifier: MIT
"""Sketch Text in fonts whose letters overlap their own strokes, the case
of GitHub mitcad/Mitcad#1175 rebuilt with the real fonts (mitcad#3511, the
follow-up of mitcad#3465), with the real kernel.

The reporter gave three screenshots and no design: in one sketch, "Test"
in Roboto Black, "Roboto Black" in Roboto Black and "Arial Black" in Arial
Black, every letter extruded. Roboto Black draws letters as strokes that
overlap (a T's bar and stem, an R's stem, bowl and leg), and its T and t
showed seams, its e no body and its R extruded only its leg.

The font files: Roboto Black (the openly licensed Roboto 3, SIL Open Font
Licence) in `sketch-text-overlap/` under MITCAD_MITCAD_REPORTED, found by
its content id (the first 8 hex digits of its SHA-256); Arial Black, which
may not be passed on, where it is installed (MITCAD_ARIAL_BLACK, else the
usual Linux path); without it the Arial Black text is left out and said
so. Skipped without the folder or Roboto Black. Both are copied into the
work folder and given to `sketch.add_text` by their file names (the
texts store the files' outlines, so the saved design is the same on every
computer).

Each step is a `mitcad-cli run`:

1. Sketch1 (F1) on XY with the texts 10 mm high ("Test" at y = 30,
   "Arial Black" at y = 14, "Roboto Black" at y = 0, as the screenshots
   place them); `--query` writes the sketch's regions (`profiles` with
   their areas) to a file. Every letter is one region of ink (an
   i's dot one more) with its counters as holes and as regions of their
   own outside the outline set: T, s, t, l, c, k, r none; e, a, o, b, R,
   A one; B two. No two of the sketch's closed curves cross (the merged
   outlines touch nowhere inside a letter).
2. The same sketch made again with Extrude1 (F2): every region of ink,
   5 mm, a new body, ok, also after a Recompute All; its bodies' volume
   from `--query`; saved.
3. The same sketch made again with one Extrude per letter (F2 on), and
   one per piece of a letter of more than one (the i). Each letter's
   volume is its regions' area times 5 within LETTER_TOLERANCE: the area
   is measured on the loops' sampled points (`profiles`), which differs
   from the exact one by up to about 1.7 % on these curved letters
   (letters of straight lines alone agree exactly), while a counter
   filled or a piece left out changes it by that whole area (an i's dot
   20 % of the letter, an R's bowl most of it).
   Extrude1's volume is the letters' exactly (VOLUME_TOLERANCE, kernel
   volumes both), and an i's two pieces add up to it: nothing is lost
   when every letter is one Extrude.
4. The saved design opened again (its font paths are never read, its
   stored outlines are used) and recomputed: Extrude1's volume again.

The design of step 2 stays in the work folder as `rebuilt.mitcad` (the
ctest's: `sketch-text-overlap-reported/` in the build's `tools/cli`), the
file to keep beside the font in the private test files as
`sketch-text-overlap.mitcad`; with `--design <file>` it is also copied
there. The per-letter table (regions of ink, their area, counters) is
printed either way, for the design's journal.

  python3 sketch-text-overlap-reported-test.py --cli <mitcad-cli> --work <folder> [--design <out.mitcad>]
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

SKIP = "sketch text overlap reported: skipped"
FOLDER = "sketch-text-overlap"
ROBOTO_BLACK = "2b36f1b6"  # Roboto-Black.ttf of Roboto 3.016 (hinted, static)
ARIAL_BLACK_PATHS = ["/usr/share/fonts/truetype/msttcorefonts/ariblk.ttf",
                     "/usr/share/fonts/truetype/msttcorefonts/Arial_Black.ttf"]
HEIGHT = 10.0  # mm, the texts' size
DEPTH = 5.0  # mm, the Extrude's distance
# Relative, a letter's volume against its regions' area times DEPTH: the
# area is measured on the loops' sampled points, up to about 1.7 % from the
# exact one on these fonts' curves (the first bundle run: c 1.7 %, s 1.6 %,
# o 1.2 %; letters of straight lines exact); a counter filled or a piece
# left out changes it by that whole area (an i's dot 20 % of the letter, an
# R's bowl most of it).
LETTER_TOLERANCE = 3e-2
# Relative, kernel volumes against kernel volumes of the same solids.
VOLUME_TOLERANCE = 1e-6

# The counters each letter has (the holes of its region of ink).
COUNTERS = {"T": 0, "e": 1, "s": 0, "t": 0, "R": 1, "o": 1, "b": 1, "B": 2, "l": 0, "a": 1,
            "c": 0, "k": 0, "A": 1, "r": 0, "i": 0}
# The pieces of ink each letter has: an i's dot apart from its stem.
PIECES = {"i": 2}

SKETCH = "F1"
EXTRUDE = "F2"
KEY_CURVE = re.compile(r"t(\d+)\.g(\d+)\.c\d+")


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def content_id(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:8]


def find_fonts(work):
    """The font files copied into `work`: {family: file name}, or None after
    the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    roboto = next((os.path.join(folder, name) for name in sorted(os.listdir(folder))
                   if name.lower().endswith(".ttf") and content_id(os.path.join(folder, name)) == ROBOTO_BLACK),
                  None)
    if roboto is None:
        print(f"{SKIP} (no Roboto Black {ROBOTO_BLACK} in {folder})")
        return None
    os.makedirs(work, exist_ok=True)
    fonts = {"Roboto Black": "Roboto-Black.ttf"}
    shutil.copyfile(roboto, os.path.join(work, fonts["Roboto Black"]))
    given = os.environ.get("MITCAD_ARIAL_BLACK", "")
    arial = next((p for p in ([given] if given else []) + ARIAL_BLACK_PATHS if os.path.isfile(p)), None)
    if arial is None:
        print("note: Arial Black is not installed (MITCAD_ARIAL_BLACK, or "
              f"{ARIAL_BLACK_PATHS[0]}): its text is left out")
    else:
        fonts["Arial Black"] = "Arial-Black.ttf"
        shutil.copyfile(arial, os.path.join(work, fonts["Arial Black"]))
    return fonts


def run(cli, work, case, steps, design=None, save=None, query=None):
    """mitcad-cli run of `steps` in `work` (the fonts' names are relative to
    it); with `query` the query's answer."""
    script = os.path.join(work, f"{case}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    command = [cli, "run", script, "--json"]
    if design:
        command += ["--open", design]
    if save:
        command += ["--save", save]
    answer = None
    if query is not None:
        request = os.path.join(work, f"{case}-query.json")
        answer = os.path.join(work, f"{case}-answer.json")
        with open(request, "w", encoding="utf-8") as f:
            json.dump(query, f)
        command += ["--query", request, answer]
    done = subprocess.run(command, cwd=work, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    if answer is None:
        return None
    with open(answer, encoding="utf-8") as f:
        return json.load(f)


def texts(fonts):
    """The reported texts as (string, family, anchor), top to bottom."""
    listed = [("Test", "Roboto Black", [0.0, 30.0])]
    if "Arial Black" in fonts:
        listed.append(("Arial Black", "Arial Black", [0.0, 14.0]))
    listed.append(("Roboto Black", "Roboto Black", [0.0, 0.0]))
    return listed


def letters(profiles, listed):
    """Each text's letters with their regions: [(string, family, [(letter,
    ink regions, counter regions)])]. A region belongs to the text and the
    glyph its key's curves name; the glyphs with regions, in order, are the
    string's letters without its spaces."""
    by_text = {}
    for p in profiles:
        found = {(int(t), int(g)) for t, g in KEY_CURVE.findall(p["region"])}
        check(len(found) == 1, f"the region {p['region']} is not one letter's")
        text, glyph = found.pop()
        by_text.setdefault(text, {}).setdefault(glyph, []).append(p)
    check(len(by_text) == len(listed), f"{len(by_text)} texts have regions, {len(listed)} were added")
    table = []
    for (string, family, _), text in zip(listed, sorted(by_text)):
        glyphs = by_text[text]
        chars = [c for c in string if not c.isspace()]
        check(len(glyphs) == len(chars),
              f"{string} ({family}): {len(glyphs)} letters have regions, the string has {len(chars)}")
        rows = []
        for c, glyph in zip(chars, sorted(glyphs)):
            regions = glyphs[glyph]
            ink = [r for r in regions if r.get("outline") is True]
            counters = [r for r in regions if r.get("outline") is False]
            rows.append((c, ink, counters))
        table.append((string, family, rows))
    return table


def extrude_def(regions):
    """An Extrude of the regions, DEPTH, a new body."""
    return {"type": "extrude", "profiles": [{"sketch": SKETCH, "region": r["region"]} for r in regions],
            "extent": {"type": "distance", "distance": DEPTH}, "operation": "new_body"}


def by_letter(cli, work, sketch_steps, table):
    """Each letter extruded by itself (one Extrude per letter, F2 on), and
    each region of a letter of more than one: [(what, whole letter or not,
    built volume, regions' area times DEPTH)], printed in full."""
    steps = list(sketch_steps)
    rows = []
    for string, family, letters_of in table:
        for c, ink, _ in letters_of:
            rows.append((f"{string} ({family}) {c}", True, ink))
            steps.append({"cmd": "add_feature", "def": extrude_def(ink)})
            if len(ink) > 1:
                for k, region in enumerate(ink):
                    rows.append((f"{string} ({family}) {c} piece {k + 1}", False, [region]))
                    steps.append({"cmd": "add_feature", "def": extrude_def([region])})
    bodies = run(cli, work, "by-letter", steps, query={"query": "bodies", "properties": True})
    volumes = {}
    for body in bodies:
        feature = str(body.get("uid", "")).split(".")[0]
        volumes[feature] = volumes.get(feature, 0.0) + body.get("volume", 0.0)
    measured = []
    print("Each letter extruded by itself (built / regions' area times depth, mm3):")
    for k, (what, whole, regions) in enumerate(rows):
        expected = sum(r["area"] for r in regions) * DEPTH
        got = volumes.get(f"F{k + 2}", 0.0)
        print(f"  F{k + 2} {what}: {got:.3f} / {expected:.3f} ({100 * (got / expected - 1):+.2f} %)")
        measured.append((what, whole, got, expected))
    return measured


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--design", help="where the rebuilt design is copied to")
    options = parser.parse_args()
    cli = os.path.abspath(options.cli)
    work = os.path.abspath(options.work)
    fonts = find_fonts(work)
    if fonts is None:
        return 0
    listed = texts(fonts)

    # 1. The sketch and its regions.
    steps = [{"comment": "GitHub #1175 (mitcad#3511): the reported texts in their font files."},
             {"cmd": "sketch.create", "plane": "xy"}]
    for string, family, at in listed:
        steps.append({"cmd": "sketch.add_text", "sketch": SKETCH, "text": string, "at": at,
                      "height": HEIGHT, "font_file": fonts[family]})
    profiles = run(cli, work, "sketch", steps, query={"query": "profiles", "sketch": SKETCH, "measures": True})
    check(isinstance(profiles, list) and profiles, f"Sketch1 has no regions: {profiles}")
    crossing = [p["region"] for p in profiles if p.get("curves_cross")]
    check(not crossing, f"Sketch1's closed curves cross ({len(crossing)} regions): a letter's strokes were "
          "not merged")
    bounded = [p["region"] for p in profiles if p.get("face_bounded")]
    check(not bounded, f"Sketch1 has face-bounded regions: {bounded}")
    table = letters(profiles, listed)
    problems = []
    for string, family, rows in table:
        print(f"{string} ({family}):")
        for c, ink, counters in rows:
            pieces = PIECES.get(c, 1)
            holes = COUNTERS[c]
            area = sum(r["area"] for r in ink)
            print(f"  {c}: {len(ink)} of ink ({area:.3f} mm2), {len(counters)} counters")
            if len(ink) != pieces or len(counters) != holes:
                problems.append(f"{string} ({family}) {c}: {len(ink)} regions of ink and {len(counters)} "
                                f"counters, expected {pieces} and {holes}")
    check(not problems, "; ".join(problems))
    ink = [r for _, _, rows in table for _, regions, _ in rows for r in regions]
    print(f"ok   Sketch1: {len(ink)} regions of ink, each letter one (an i two) with its counters open, "
          "no closed curves crossing")

    # 2. Every letter extruded.
    sketch_steps = list(steps)
    status = [{"expect": {"feature": EXTRUDE, "status": "ok"}}]
    steps += [{"comment": "GitHub #1175 (mitcad#3511): every letter extruded 5 mm."},
              {"cmd": "add_feature", "def": extrude_def(ink)}] + status
    steps += [{"cmd": "recompute", "all": True}] + status
    rebuilt = os.path.join(work, "rebuilt.mitcad")
    bodies = run(cli, work, "extrude", steps, save=rebuilt, query={"query": "bodies", "properties": True})
    built = sum(b.get("volume", 0.0) for b in bodies)
    print(f"ok   Extrude1: ok, also recomputed, {built:.3f} mm3")

    # 3. Each letter by itself: its area, and Extrude1 the letters' sum.
    measured = by_letter(cli, work, sketch_steps, table)
    off = [f"{what}: {got:.3f} mm3 built, {expected:.3f} expected" for what, _, got, expected in measured
           if abs(got - expected) > LETTER_TOLERANCE * expected]
    check(not off, f"letters whose volume is not their regions' area times {DEPTH} mm (within "
          f"{100 * LETTER_TOLERANCE:g} %, the sampled area's error): " + "; ".join(off))
    letters_sum = sum(got for _, whole, got, _ in measured if whole)
    check(abs(built - letters_sum) <= VOLUME_TOLERANCE * letters_sum,
          f"Extrude1 of every letter has {built:.6f} mm3, the letters extruded one by one {letters_sum:.6f} mm3")
    for k, (what, whole, got, _) in enumerate(measured):
        if whole and k + 1 < len(measured) and not measured[k + 1][1]:
            pieces = 0.0
            for _, piece_whole, piece_got, _ in measured[k + 1:]:
                if piece_whole:
                    break
                pieces += piece_got
            check(abs(got - pieces) <= VOLUME_TOLERANCE * got,
                  f"{what}: {got:.6f} mm3 as one Extrude, its pieces one by one {pieces:.6f} mm3")
    print(f"ok   each letter in full with its counters open (its area times {DEPTH} mm within "
          f"{100 * LETTER_TOLERANCE:g} %), Extrude1 the letters' sum {letters_sum:.3f} mm3, an i its two pieces")

    # 4. Opened again: the stored outlines, not the files.
    expect = status + [{"expect": {"total_volume": built, "tolerance": VOLUME_TOLERANCE}}]
    steps = [{"comment": "GitHub #1175 (mitcad#3511): the saved design opened again."},
             {"cmd": "recompute", "all": True}] + expect
    run(cli, work, "reopened", steps, design=rebuilt)
    print("ok   the saved design opened again builds the same letters from its stored outlines")

    if options.design:
        check("Arial Black" in fonts, "--design needs Arial Black: the reported design has its text")
        os.makedirs(os.path.dirname(os.path.abspath(options.design)), exist_ok=True)
        shutil.copyfile(rebuilt, options.design)
        print(f"design: {options.design}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
