# SPDX-License-Identifier: MIT
"""The previews of designs made of components (mitcad#5111): each cylinder
of tools/libraries/pneumatic-cylinders (a root holding the occurrences
Barrel, grounded, and Rod on a slider) staged for its picture as
library_previews.render_preview stages it, its rod driven half out by the
entry's `preview` commands. The camera is fitted to the bodies where their
occurrences place them (the driven rod's tip, not its tip at rest); the
turn to the entry's `up` succeeds (before, a move of the components'
bodies from the root failed and the cylinder stood on end, cut off by a
camera fitted to it lying); after the turn the cylinder lies: its axis
horizontal, its cross-section's direction `up` vertical, and the view's
target is the middle of what is staged, so that nothing is cut off. Each
cylinder's threads are found to be modelled for the picture, and the round
cylinder's are (mitcad#6716). No
render worker is needed: the staged design is checked, not its picture.

    python3 pneumatic-cylinders-preview-test.py --cli <mitcad-cli> --libraries <tools/libraries> --work <folder>
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

TOLERANCE = 0.01  # mm
ROUND = "iso6432-cylinder"


def fail(message):
    sys.exit(f"pneumatic cylinder previews: FAILED: {message}")


def run(command, what, cwd=None):
    result = subprocess.run([str(c) for c in command], capture_output=True, text=True, encoding="utf-8",
                            errors="replace", cwd=cwd)
    if result.returncode != 0:
        fail(f"{what} failed with exit status {result.returncode}:\n{(result.stdout + result.stderr)[-3000:]}")
    return result.stdout


def bounds(previews, bodies):
    low, high, _ = previews._bounds(bodies)
    return low, high


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    libraries = os.path.abspath(args.libraries)
    sys.path.insert(0, libraries)
    import library_previews as previews
    import script_designs

    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = os.path.abspath(args.cli) if os.path.exists(args.cli) else args.cli
    folder = os.path.join(libraries, "pneumatic-cylinders")
    with open(os.path.join(folder, "designs.json"), encoding="utf-8") as f:
        spec = json.load(f)
    cylinders = [c for c in spec["components"] if c["category"] == "pneumatic-cylinders"]
    if len(cylinders) != 3:
        fail(f"{len(cylinders)} cylinders in designs.json, not 3")
    for entry in cylinders:
        cid, up = entry["id"], entry["preview"]["up"]
        design = os.path.join(work, f"{cid}.mitcad")
        run([cli, "run", os.path.join(folder, entry["script"]), "--save", design], f"the script of {cid}", cwd=work)
        picture = script_designs.picture_design(cli, design, entry, work)
        report = previews.design_report(cli, picture)
        names = {i.get("component_name") for i in report.get("instances") or [] if i.get("path")}
        if not {"Barrel", "Rod"} <= names:
            fail(f"{cid}: the occurrences placed are {sorted(names)}, not Barrel and Rod")

        # The camera is fitted to the placed bodies: the rod driven half
        # out reaches further than the rod's own coordinates say.
        placed = previews.placed_bodies(report)
        if not placed or {b.get("occurrence") for b in placed} != {"Barrel:1", "Rod:1"}:
            fail(f"{cid}: the placed bodies are {[b.get('occurrence') or b.get('uid') for b in placed]}")
        low, high = bounds(previews, placed)
        _, own_high = bounds(previews, report["bodies"])
        if high[2] < own_high[2] + 1.0:
            fail(f"{cid}: the placed bodies reach z {high[2]:.3f}, no further than the rod at rest "
                 f"({own_high[2]:.3f}): the rod is not driven out, or the bounds are not the placed ones")
        length = high[2] - low[2]
        across = [high[i] - low[i] for i in range(2)]

        # The turn and the camera, staged as render_preview stages them.
        move, view, _ = previews.studio_view(placed, up)
        if move is None:
            fail(f"{cid}: no turn to up {up}")
        commands = previews.turn_commands(report, move)
        kinds = [c["def"]["type"] for c in commands]
        if kinds != ["move_occurrence"]:
            fail(f"{cid}: the turn is {kinds}, not one move of the occurrences")
        # Its threads (mitcad#6716): the port size of the row, the rod's end
        # and the mounting threads. Modelled in the smallest cylinder here.
        with open(os.path.join(folder, entry["script"]), encoding="utf-8") as f:
            threads = previews.thread_commands(json.load(f))
        modelled, names, missing = previews.modelling(report, threads)
        if missing or "Rod end thread" not in names or len(names) < 3:
            fail(f"{cid}: the threads for the picture are {sorted(names)}, missing {missing}")
        if cid == ROUND:
            commands = modelled + commands
        commands.append(dict(view, cmd="add_named_view", name="Preview", replace=True))
        script = os.path.join(work, f"{cid}-studio.json")
        with open(script, "w", encoding="utf-8", newline="\n") as f:
            json.dump(commands, f, indent=1)
        staged = os.path.join(work, f"{cid}-staged.mitcad")
        run([cli, "run", script, "--open", picture, "--save", staged], f"the studio of {cid}")
        after = previews.design_report(cli, staged)
        failed = previews.failed_features(after, names)
        if failed:
            fail(f"{cid}: its threads could not be modelled: {failed}")
        timeline = after.get("timeline") or {}
        features = timeline.get("features") if isinstance(timeline, dict) else timeline
        turns = [f for f in features or [] if str(f.get("name", "")).startswith("Preview turn")]
        if len(turns) != 1 or turns[0].get("status") == "error" or turns[0].get("error"):
            fail(f"{cid}: the turn failed: {json.dumps(turns)[:800]}")

        # Lying: the axis horizontal, the direction `up` of the
        # cross-section vertical, every body moved with it.
        staged_placed = previews.placed_bodies(after)
        if len(staged_placed) != len(placed):
            fail(f"{cid}: {len(staged_placed)} placed bodies after the turn, not {len(placed)}")
        low2, high2 = bounds(previews, staged_placed)
        extents = [high2[i] - low2[i] for i in range(3)]
        vertical = across[[abs(c) for c in up].index(max(abs(c) for c in up))]
        print(f"{cid}: length {length:.3f}, across {across[0]:.3f} x {across[1]:.3f}; "
              f"after the turn {extents[0]:.3f} x {extents[1]:.3f} x {extents[2]:.3f}")
        if abs(extents[2] - vertical) > TOLERANCE:
            fail(f"{cid}: {extents[2]:.3f} mm high after the turn, not its {vertical:.3f} across: it does not lie")
        if abs(max(extents[0], extents[1]) - length) > TOLERANCE:
            fail(f"{cid}: {max(extents[0], extents[1]):.3f} mm long after the turn, not its {length:.3f}")
        # The camera looks at the middle of what is staged, and is the one
        # the staged design would get without a turn.
        middle = [(low2[i] + high2[i]) / 2 for i in range(3)]
        if max(abs(view["target"][i] - middle[i]) for i in range(3)) > TOLERANCE:
            fail(f"{cid}: the camera looks at {view['target']}, not at the middle {middle} of the staged design")
        again, view2, _ = previews.studio_view(staged_placed, [0, 0, 1])
        if again is not None or abs(view2["height"] - view["height"]) > TOLERANCE:
            fail(f"{cid}: the staged design is framed {view2['height']:.3f} high, the camera "
                 f"{view['height']:.3f}")
    print("pneumatic cylinder previews: passed")


if __name__ == "__main__":
    main()
