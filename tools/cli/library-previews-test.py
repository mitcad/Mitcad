# SPDX-License-Identifier: MIT
"""The library generators' render step (mitcad#526): three fasteners'
previews rendered in the studio of tools/libraries/library_previews.py,
a socket head cap screw (ISO 4762, black oxide, make-fastener-library.py),
an inch hex nut (zinc plated, the same generator) and a countersunk wood
screw (zinc plated steel, make-profile-library.py on the shipped
timber-fasteners.json): each a PNG of 256 x 256 pixels
within the library's 512 KB, not blank, its part's colours in the range
of its finish and reading as metal (the zinc plated screw a light
silvery grey with near-white highlights, the black oxide one a dark grey
whose darkest parts are not black, with visible highlights, the one
clearly darker than the other; neither flat); the zinc plated two stand out
from the nearly white background (mitcad#8140); the ISO screw's design
lists its cosmetic thread (`threads`), and its preview, which models the
thread, differs from a render of the plain shank; `library check` passes; a
second run keeps the pictures (nothing changed); and without a render
worker the generator draws the preview and says so, and a dark component
with nearly white highlights keeps the strong lights (made pictures).
Skipped (after these two) where no render worker is given or found.

    python3 library-previews-test.py --cli <mitcad-cli> [--worker <mitcad-render>]
        --libraries <tools/libraries> --work <folder>
"""

import argparse
import json
import os
import shutil
import subprocess
import sys


def fail(message):
    sys.exit(f"library previews: FAILED: {message}")


def run(command, what):
    result = subprocess.run([str(c) for c in command], capture_output=True, text=True, encoding="utf-8",
                            errors="replace")
    output = result.stdout + result.stderr
    if result.returncode != 0:
        fail(f"{what} failed with exit status {result.returncode}:\n{output}")
    print(output)
    return output


def expect(text, output, what):
    if text not in output:
        fail(f"{what}: no '{text}' in:\n{output}")


def check_picture(previews, path, what):
    """The picture's size and coverage; its data and what it shows
    (library_previews.content)."""
    with open(path, "rb") as f:
        data = f.read()
    if len(data) > previews.MAX_BYTES:
        fail(f"{what}: {len(data)} bytes, more than the library's {previews.MAX_BYTES}")
    shown = previews.content(data)
    width, height, share = shown["width"], shown["height"], shown["share"]
    print(f"{what}: {width} x {height}, {len(data)} bytes, the part on {share:.1%} of the pixels, "
          f"mean colour {[round(c) for c in shown['mean']]}, inside luma {shown['dark']:.0f} (5 %) to "
          f"{shown['bright']:.0f} (98 %)")
    if (width, height) != (previews.PREVIEW_SIZE, previews.PREVIEW_SIZE):
        fail(f"{what}: {width} x {height} pixels, not {previews.PREVIEW_SIZE} x {previews.PREVIEW_SIZE}")
    if not 0.04 <= share <= 0.9:
        fail(f"{what}: the part covers {share:.1%} of the picture (blank, or nothing but the part)")
    if len(shown["luma"]) < 200:
        fail(f"{what}: the part has only {len(shown['luma'])} pixels inside its edges")
    return data, shown


def check_stands_out(previews, data, what):
    """A light component's contrast against the background (mitcad#8140)."""
    median, faint = previews.standing(data)
    print(f"{what}: median contrast {median:.2f}:1 against the background, {faint:.1%} of its pixels under 1.3:1")
    if median < 2.0 or faint > 0.2:
        fail(f"{what} does not stand out from the background: median contrast {median:.2f}:1 (at least 2:1), "
             f"{faint:.1%} of its pixels under 1.3:1 (at most 20 %)")


def check_lights(previews, work):
    """Which lights a component gets (mitcad#8140), by made pictures in the
    place of the renders: a dark one with 25 % of nearly white pixels (the
    softboxes that a glossy metal mirrors) keeps the strong lights' picture,
    and a light one is rendered again in the soft lights."""
    folder = os.path.join(work, "lights")
    os.makedirs(folder)
    design = os.path.join(folder, "part.mitcad")
    with open(design, "wb") as f:
        f.write(b"a design")
    report = {"bodies": [{"uid": "F1.b0", "volume": 1000.0, "center": [5, 5, 5],
                          "bbox": {"min": [0, 0, 0], "max": [10, 10, 10]}}]}
    size = 100
    grey, strengths = [0, 0], []

    def made(command, timeout=600):
        """mitcad-cli's info, run and render without it."""
        if command[1] == "run":
            with open(command[2], encoding="utf-8") as f:
                strengths.extend(c["environment"]["strength"] for c in json.load(f)
                                 if c["cmd"] == "set_render_settings")
            shutil.copyfile(design, command[command.index("--save") + 1])
        elif command[1] == "render":
            level, white = grey
            rows = [bytes([255 if y < white else level]) * (3 * size) for y in range(size)]
            with open(command[command.index("-o") + 1], "wb") as f:
                f.write(previews.write_png(size, size, rows))
        return subprocess.CompletedProcess(command, 0, json.dumps(report), "")

    strong = previews.STUDIO["environment"]["strength"]
    soft = previews.STUDIO["light_component"]["strength"]
    real, previews.run = previews.run, made
    try:
        for level, white, wanted, what in (
                (90, 25, [strong], "a dark component with 25 % of nearly white pixels"),
                (158, 15, [strong], "a component of 2.5:1 with 15 % of nearly white pixels"),
                (158, 25, [strong, soft], "a component of 2.5:1 with 25 % of nearly white pixels"),
                (224, 0, [strong, soft], "a light component")):
            grey[:] = level, white
            strengths.clear()
            previews.render_preview("mitcad-cli", design, folder)
            if strengths != wanted:
                fail(f"{what} was rendered in lights of the strengths {strengths}, not {wanted}")
    finally:
        previews.run = real


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--worker", default="")
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    sys.path.insert(0, os.path.abspath(args.libraries))
    import library_previews as previews

    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    check_lights(previews, work)
    python = sys.executable
    fasteners = os.path.join(args.libraries, "make-fastener-library.py")
    profiles = os.path.join(args.libraries, "make-profile-library.py")
    socket = ["--standards", "iso4762", "--sizes", "M5"]

    # Without a render worker: the preview drawn from the dimensions.
    out = run([python, fasteners, "--cli", args.cli, "--out", os.path.join(work, "drawn"), "--work", work,
               "--render-worker", os.path.join(work, "no-such-worker")] + socket, "the generator without a worker")
    expect("warning: no render worker", out, "the generator without a worker")
    expect("preview iso4762: drawn (black_oxide)", out, "the generator without a worker")
    drawn = previews.content(previews.read_old(os.path.join(work, "drawn", "previews", "iso4762.png")))
    if (drawn["width"], drawn["height"]) != (256, 256) or drawn["share"] < 0.04:
        fail(f"the drawn preview: {drawn['width']} x {drawn['height']}, the part on {drawn['share']:.1%}")

    worker = os.path.abspath(args.worker) if args.worker else ""
    available, reason = previews.renderer_available(args.cli, worker or None)
    if not worker or not os.path.isfile(worker) or not available:
        print(f"library previews: skipped (no render worker: {reason or worker or 'none given'})")
        return

    # The socket head cap screw, black oxide.
    library = os.path.join(work, "fasteners")
    command = [python, fasteners, "--cli", args.cli, "--out", library, "--work", work,
               "--render-worker", worker, "--strict", "--standards", "iso4762,inch-hex-nut",
               "--sizes", "M5,1/4"]
    out = run(command, "the fastener generator")
    expect("preview iso4762: rendered (black_oxide)", out, "the fastener generator")
    picture = os.path.join(library, "previews", "iso4762.png")
    data, socket = check_picture(previews, picture, "ISO 4762 M5x16")
    print(f"ISO 4762 M5x16: median contrast {previews.standing(data)[0]:.2f}:1 against the background")
    # The inch hex nut, zinc plated: as reported, nearly white on nearly white.
    expect("preview inch-hex-nut: rendered (zinc_plated)", out, "the fastener generator")
    nut, _ = check_picture(previews, os.path.join(library, "previews", "inch-hex-nut.png"), "hex nut 1/4")
    check_stands_out(previews, nut, "the zinc plated nut")
    if not (previews.png_text(data) or "").startswith("studio"):
        fail("the rendered preview carries no key of its studio")
    out = run([args.cli, "library", "check", library], "the fastener library's check")
    # The screw is threaded: a cosmetic ISO metric thread the threads query
    # lists (its size the row's, mitcad#6716), and its preview shows the thread
    # modelled: it differs from a render of the plain shank.
    design = os.path.join(library, "screws", "iso4762.mitcad")
    check = os.path.join(work, "threads.json")
    with open(check, "w", encoding="utf-8") as f:
        f.write('[{"expect": {"query": {"query": "threads"}, '
                '"result": [{"standard": "custom", "major_diameter": 5, "pitch": 0.8, "modeled": false}]}}]\n')
    run([args.cli, "run", check, "--open", design], "the screw's threads")
    plain_scratch = os.path.join(work, "plain")
    os.makedirs(plain_scratch)
    plain, _ = previews.render_preview(args.cli, design, plain_scratch, worker, up=[0, 0, 1], force=True)
    _, _, threaded_rows = previews.read_png(data)
    _, _, plain_rows = previews.read_png(plain)
    changed = sum(1 for a, b in zip(threaded_rows, plain_rows) for x in range(0, len(a), 4)
                  if max(abs(a[x + c] - b[x + c]) for c in range(3)) > 30)
    print(f"ISO 4762 M5x16: {changed} pixels differ from the render without the thread")
    if changed < 0.01 * socket["share"] * previews.PREVIEW_SIZE ** 2:
        fail(f"the preview does not show the thread: {changed} pixels differ from the plain shank's")
    # Nothing changed: the picture is kept as it is.
    out = run(command, "the fastener generator again")
    expect("preview iso4762: kept", out, "the fastener generator again")
    if previews.read_old(picture) != data:
        fail("the kept preview changed")

    # The countersunk wood screw of the shipped group file, zinc plated.
    groups = os.path.join(work, "groups")
    os.makedirs(groups)
    shutil.copyfile(os.path.join(args.libraries, "profiles", "timber-fasteners.json"),
                    os.path.join(groups, "timber-fasteners.json"))
    source = os.path.join(work, "no-source")
    os.makedirs(source)
    wood = os.path.join(work, "wood")
    out = run([python, profiles, "--cli", args.cli, "--source", source, "--out", wood, "--groups", groups,
               "--only", "wood-screw", "--work", work, "--render-worker", worker, "--strict"],
              "the profile generator")
    expect("preview wood-screw: rendered (", out, "the profile generator")
    screw, zinc = check_picture(previews, os.path.join(wood, "previews", "wood-screw.png"), "wood screw 5x50")
    check_stands_out(previews, screw, "the zinc plated screw")

    # The finishes: both nearly neutral greys (no channel far from the
    # others) that read as metal: highlights well above their darkest
    # parts. Zinc plating a light silvery grey with near-white highlights;
    # black oxide a dark grey, its darkest parts not black, with visible
    # highlights; the one clearly darker than the other.
    luma = previews.luminance
    for shown, what in ((socket, "the black oxide screw"), (zinc, "the zinc plated screw")):
        colour = [round(c) for c in shown["mean"]]
        if max(colour) - min(colour) > 40:
            fail(f"{what}'s mean colour {colour} is no grey")
        if shown["bright"] - shown["dark"] < 60:
            fail(f"{what} is flat: its inside's luma from {shown['dark']:.0f} to {shown['bright']:.0f}")
    if not 130 <= luma(zinc["mean"]) <= 235 or zinc["bright"] < 200:
        fail(f"the zinc plated screw is no light silvery grey: mean luma {luma(zinc['mean']):.0f}, "
             f"highlights {zinc['bright']:.0f}")
    if not 35 <= luma(socket["mean"]) <= 125:
        fail(f"the black oxide screw is no dark grey: mean luma {luma(socket['mean']):.0f}")
    # The modelled thread's grooves are in deep shadow, so the darkest 5 %
    # may well be black; the mean and the highlights say it is dark grey.
    if socket["bright"] < 120:
        fail(f"the black oxide screw has no highlights: its brightest luma {socket['bright']:.0f}")
    if luma(socket["mean"]) + 40 > luma(zinc["mean"]):
        fail(f"the black oxide screw (mean luma {luma(socket['mean']):.0f}) is not darker than the zinc plated "
             f"one ({luma(zinc['mean']):.0f})")
    print("library previews: passed")


if __name__ == "__main__":
    main()
