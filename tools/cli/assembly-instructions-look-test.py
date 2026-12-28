# SPDX-License-Identifier: MIT
"""Pictures of assembly instructions (mitcad#7285), of the cabinet of
assembly_instructions_design.py: the cover, the parts page, a step's page
and four steps on a page, each in color and in black and white:

  <work>/cover.png, parts.png, step.png, four-steps.png and the same with
  -grey

In black and white what a step adds is told from what is in place: on the
step's page the shelf's faces are clearly darker than the light ones of
the sides beside it.

  python3 assembly-instructions-look-test.py --cli <mitcad-cli> --generator <make-fastener-library.py>
                                             --pdftoppm <pdftoppm> --work <folder>
"""

import argparse
import os
import sys

from assembly_instructions_design import Work, cabinet, check

DPI = 100


def grey_shares(path):
    """The share of the page that is dark (a shaded face of what a step
    adds; its lines are too thin to count) and light (a face in place), of
    a binary PGM file."""
    with open(path, "rb") as f:
        data = f.read()
    magic, width, height, _ = data.split(maxsplit=4)[:4]
    assert magic == b"P5"
    pixels = data[-int(width) * int(height):]
    counts = [0] * 256
    for value in pixels:
        counts[value] += 1
    return sum(counts[40:200]) / len(pixels), sum(counts[215:252]) / len(pixels)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--pdftoppm", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = Work(args.cli, args.generator, args.work)
    design, _ = work.run("look", [
        *cabinet(work.library),
        {"cmd": "add_assembly_instructions", "explode": "Explode1", "name": "Pages"},
        {"cmd": "add_assembly_instructions", "explode": "Explode1", "name": "Four", "steps_per_page": 4,
         "cover": False, "parts_page": False},
    ])
    pages, _ = work.pdf(design, "Pages", "pages.pdf")
    four, _ = work.pdf(design, "Four", "four.pdf")
    # Step 2 lays the shelf between the sides.
    for name, pdf, page in [("cover", pages, 1), ("parts", pages, 2), ("step", pages, 4), ("four-steps", four, 1)]:
        for grey in (False, True):
            out = work.path(name + ("-grey" if grey else ""))
            command = [args.pdftoppm, "-r", str(DPI), "-f", str(page), "-l", str(page), "-singlefile", "-png"]
            work.execute(os.path.basename(out) + ".png", command + (["-gray"] if grey else []) + [pdf, out])
            check(os.path.getsize(out + ".png") > 2000, f"{os.path.basename(out)}.png has a picture")
    out = work.path("step-measured")
    work.execute("the step in black and white",
                 [args.pdftoppm, "-r", str(DPI), "-f", "4", "-l", "4", "-singlefile", "-gray", pages, out])
    dark, light = grey_shares(out + ".pgm")
    check(dark > 0.005, f"what the step adds is dark in black and white ({dark:.1%} of the page)")
    check(light > 0.005, f"what is in place is light in black and white ({light:.1%} of the page)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
