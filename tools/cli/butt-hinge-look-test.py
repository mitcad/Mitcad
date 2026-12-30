#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The butt hinge's preview in the parts library (mitcad#7928): made by
make-profile-library.py with the render worker from the shipped group
files, seen from the side of the countersinks. The picture is a PNG of
256 x 256 pixels, framed on the hinge, its light and dark parts far apart
(the knuckles, the pin and the countersinks show by them). It stays in the
test's folder for a person to look at. Skipped where no render worker is
found.

  python3 butt-hinge-look-test.py --cli <mitcad-cli> --worker <mitcad-render> --libraries <tools/libraries>
      --work <folder>
"""

import argparse
import os
import shutil
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--worker", required=True)
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    cli, worker = os.path.abspath(args.cli), os.path.abspath(args.worker)
    libraries, work = os.path.abspath(args.libraries), os.path.abspath(args.work)
    sys.path.insert(0, libraries)
    import library_previews as previews

    shutil.rmtree(work, ignore_errors=True)
    source = os.path.join(work, "no-source")
    os.makedirs(source)
    available, reason = previews.renderer_available(cli, worker)
    if not available:
        print(f"butt hinge look: skipped (no render worker: {reason})")
        return
    library = os.path.join(work, "library")
    done = subprocess.run([sys.executable, os.path.join(libraries, "make-profile-library.py"), "--cli", cli,
                           "--source", source, "--out", library, "--work", work, "--only", "hinge-butt",
                           "--render-worker", worker], capture_output=True, text=True, encoding="utf-8",
                          errors="replace", check=False)
    output = done.stdout + done.stderr
    print(output)
    if done.returncode != 0 or "left out" in output:
        sys.exit("butt hinge look: FAILED: the hinge was not made")
    picture = os.path.join(library, "previews", "hinge-butt.png")
    with open(picture, "rb") as f:
        data = f.read()
    shown = previews.content(data)
    if (shown["width"], shown["height"]) != (previews.PREVIEW_SIZE, previews.PREVIEW_SIZE):
        sys.exit(f"butt hinge look: FAILED: {shown['width']} x {shown['height']} pixels")
    problem = previews.framing_problem(data)
    if problem:
        sys.exit(f"butt hinge look: FAILED: {problem}")
    if shown["bright"] - shown["dark"] < 40:
        sys.exit(f"butt hinge look: FAILED: the picture is flat, its luma {shown['dark']:.0f} to {shown['bright']:.0f}")
    print(f"butt hinge look: passed; the picture to look at: {picture}")


if __name__ == "__main__":
    main()
