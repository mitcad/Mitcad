# SPDX-License-Identifier: MIT
"""A standard view of `mitcad-cli render` frames the part, not its
surfaces' control points (mitcad#4275).

The library's levelling castor came out as a speck in an empty tile: the
render fitted its iso view to OCCT's plain box of the bodies, which boxes a
face without a mesh by its surface's control points, and the supplier's
spline faces had control points half a metre from a castor 70 mm across.

1. The generator's check (library_previews.framing_problem, which
   make-profile-library.py runs on every rendered preview, a warning and
   with --strict an error) on pictures made here on the render's light
   gradient: a speck of a part with a stray noise pixel in a corner is
   framed wrongly; a compact part and a long thin one (a belt, a shaft)
   drawn as a fitted view draws them are not; an empty picture shows
   nothing.
2. With the render worker: tests/render_far_control_points.json, a body
   about 133 x 100 x 100 mm with faces on twisted spline surfaces whose
   control points lie a metre apart, rendered in the iso view as the
   generator renders previews: the part spans at least the share of the
   picture a fitted view gives any part (library_previews.FRAMED_EXTENT
   explains the 0.39), and the check finds nothing (0.86.0 drew it
   spanning 12 % of the picture). Skipped where no render worker renders.
3. Sheets that lie in the ground's plane (the .3dm test writer's three
   plane surfaces at z 0) are lit from above: the ground is a hair under
   the lowest bodies, in their plane it leaves them black (mitcad#1738).
4. An assembly with a part 26 000 km from the rest (mitcad#7852;
   mitcad_ipt::testassembly::far_assembly, three 10 mm cubes near each
   other): the front view frames the near cubes and shows them, and so does
   the right view, along the line to the far one.

    python3 render-framing-test.py --cli <mitcad-cli> [--worker <mitcad-render>]
        --libraries <tools/libraries> --script <render_far_control_points.json>
        --far <far.iam> --work <folder>
"""

import argparse
import os
import subprocess
import sys

# The least share of the picture's width or height that a part fitted in
# the iso view spans (library_previews.FRAMED_EXTENT).
FITTED = 0.39


def fail(message):
    sys.exit(f"render framing: FAILED: {message}")


def run(command, what):
    result = subprocess.run([str(c) for c in command], capture_output=True, text=True, encoding="utf-8",
                            errors="replace")
    output = result.stdout + result.stderr
    if result.returncode != 0:
        fail(f"{what} failed with exit status {result.returncode}:\n{output}")
    return output


def picture(previews, size, drawn):
    """A size x size PNG on a light gradient from top to bottom, with the
    pixels `drawn(x, y)` names in a mid grey."""
    rows = []
    for y in range(size):
        shade = 250 - (y * 24) // size
        row = bytearray()
        for x in range(size):
            row += bytes((128, 130, 134)) if drawn(x, y) else bytes((shade, shade, min(255, shade + 3)))
        rows.append(row)
    return previews.write_png(size, size, rows)


def check_pictures(previews):
    size = previews.PREVIEW_SIZE
    middle = size // 2

    def speck(x, y):
        # 24 x 18 pixels in the middle, and one noise pixel in a corner.
        return (abs(x - middle) < 12 and abs(y - middle) < 9) or (x, y) == (size - 1, size - 1)

    problem = previews.framing_problem(picture(previews, size, speck))
    print(f"a speck: {problem}")
    if not problem or "frames far more than the part" not in problem:
        fail(f"a speck in an empty picture was not found framed wrongly: {problem}")

    def compact(x, y):
        # A part 140 pixels across, as a fitted view of a compact part.
        return abs(x - middle) < 70 and abs(y - middle) < 60

    def thin(x, y):
        # A belt seen along its length: 200 pixels long, 2 high.
        return abs(x - middle) < 100 and middle <= y < middle + 2

    for drawn, what in ((compact, "a compact part"), (thin, "a long thin part")):
        problem = previews.framing_problem(picture(previews, size, drawn))
        print(f"{what}: {problem or 'framed'}")
        if problem:
            fail(f"{what} filling its picture was found framed wrongly: {problem}")
    problem = previews.framing_problem(picture(previews, size, lambda x, y: False))
    if not problem or "nothing" not in problem:
        fail(f"an empty picture was not found empty: {problem}")


def check_sheets(cli, worker, work, previews):
    """Sheets in the ground's plane, rendered from above, are lit."""
    model = os.path.join(work, "sheets.3dm")
    design = os.path.join(work, "sheets.mitcad")
    image = os.path.join(work, "sheets.png")
    run([cli, "import-3dm", "--write-test", model, "--case", "plane-surfaces"], "the sheets' file")
    run([cli, "import-3dm", model, "--save", design], "the sheets' import")
    run([cli, "render", design, "-o", image, "--view", "top", "--size", "160x100", "--samples", "8",
         "--no-denoise", "--device", "cpu", "--transparent", "--worker", worker], "the sheets' render")
    with open(image, "rb") as f:
        width, height, rows = previews.read_png(f.read())
    lumas = [0.299 * row[x] + 0.587 * row[x + 1] + 0.114 * row[x + 2]
             for row in rows for x in range(0, len(row), 4) if row[x + 3] >= 128]
    lit = sum(luma >= 128 for luma in lumas)
    dark = sum(luma < 64 for luma in lumas)
    print(f"sheets on the ground: {len(lumas)} pixels, {lit} lit, {dark} dark")
    # Three 20 mm squares 10 mm apart fill about a fifth of the view.
    if lit < 0.05 * width * height or dark > 0.02 * len(lumas):
        fail(f"sheets in the ground's plane are dark from above: {lit} of {len(lumas)} pixels lit, {dark} dark")


def check_far_part(cli, worker, work, previews, assembly):
    """The cubes near each other fill a standard view, whatever lies far away."""
    design = os.path.join(work, "far.mitcad")
    run([cli, "import-iam", assembly, "--save", design], "the far part's import")
    # The view is about 76 mm high. From the front two cubes are seen, 27 mm
    # wide and 30 mm high together; from the right all three, 60 mm wide. The
    # least pixels are more than one cube fewer gives.
    for view, width, height, share in (("front", 0.3, 0.33, 0.025), ("right", 0.7, 0.33, 0.042)):
        image = os.path.join(work, f"far-{view}.png")
        run([cli, "render", design, "-o", image, "--view", view, "--size", "200x200", "--samples", "4",
             "--device", "cpu", "--worker", worker], f"the {view} render")
        with open(image, "rb") as f:
            shown = previews.drawn_extent(f.read())
        print(f"far part, {view}: the near cubes span {shown['width_share']:.0%} x {shown['height_share']:.0%} "
              f"of the picture, on {shown['share']:.1%} of its pixels")
        if shown["width_share"] < width or shown["height_share"] < height or shown["share"] < share:
            fail(f"the {view} view of an assembly with a part far away does not show its near parts")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--worker", default="")
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--script", required=True, help="tests/render_far_control_points.json")
    parser.add_argument("--far", required=True, help="far.iam of test_exchange --write-iam")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    sys.path.insert(0, os.path.abspath(args.libraries))
    import library_previews as previews

    check_pictures(previews)

    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    worker = os.path.abspath(args.worker) if args.worker else ""
    available, reason = previews.renderer_available(args.cli, worker or None)
    if not worker or not os.path.isfile(worker) or not available:
        print(f"render framing: skipped (no render worker: {reason or worker or 'none given'})")
        return

    design = os.path.join(work, "far-control-points.mitcad")
    run([args.cli, "run", args.script, "--save", design], "the design")
    image = os.path.join(work, "far-control-points.png")
    size = previews.PREVIEW_SIZE
    # As make-profile-library.py's preview() renders a part.
    run([args.cli, "render", design, "-o", image, "--view", "iso", "--size", f"{size}x{size}", "--samples", "4",
         "--worker", worker], "the iso render")
    with open(image, "rb") as f:
        data = f.read()
    shown = previews.drawn_extent(data)
    extent = max(shown["width_share"], shown["height_share"])
    print(f"the part spans {shown['width_share']:.0%} of the picture's width and {shown['height_share']:.0%} of its "
          f"height, on {shown['share']:.1%} of its pixels")
    if extent < FITTED:
        fail(f"the iso view frames more than the part: it spans only {extent:.0%} of the picture, a fitted view "
             f"at least {FITTED:.0%}")
    problem = previews.framing_problem(data)
    if problem:
        fail(f"the generator's check finds the picture framed wrongly: {problem}")
    check_sheets(args.cli, worker, work, previews)
    check_far_part(args.cli, worker, work, previews, args.far)
    print("render framing: passed")


if __name__ == "__main__":
    main()
