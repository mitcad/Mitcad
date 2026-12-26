# SPDX-License-Identifier: MIT
"""Delete Face of several parts of a reporter's combined body, in any order
(mitcad#6436; the design of mitcad#5367, never committed), with the real
kernel.

The design is `v5` (0274fbc8) of shell-combined-joint-reported-test.py: a
plate 2 thick with a loft on it, a half ball and a cylinder joined onto the
loft's circle. Beside the ball the body keeps two crescent slivers of that
circle's flat face, 0.1 mm wide, and a strip of the ball. They and the
plate's eight sides border the loft's one spline side.

Each part can be deleted alone. Deleted together in the ticket's orders, each
order in an opening of its own (1.5 s), they give one valid body, of the same
volume, each face in one piece. Before port patch 6436 the orders that end
with the plate's sides were refused, and the one that begins with them gave a
body some 30 mm3 smaller.

Skipped when the folder or the design is not there.

  python3 delete-faces-any-order-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse

from reported_designs import check, find_design, run

FOLDER = "cloud-2038"
DESIGN = "0274fbc8"
SKIP = "delete faces any order reported: skipped"

BODY = "F30.b0"
DELETE = "F900"  # the Delete Face's uid (the design's own end below F120)
SLIVERS = ["F99:end(r{c2})#0", "F99:end(r{c2})#1"]
STRIP = ["F92:side(c2[c7,c7])#1"]
SIDE = "F30:side("  # the plate's sides
SIDES = 8

# The body without the parts: the OCCT lab's, which is the body and what
# each part adds or takes when deleted alone.
VOLUME = 64703.880
VOLUME_WITHIN = 0.01  # mm3
SAME_VOLUME = 1e-3  # mm3, between the orders
FACES = 5  # the loft's side, the plate's bottom, the ball, the cylinder and its end


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    design = find_design(args.work, FOLDER, SKIP, ids=(DESIGN,))
    if design is None:
        return

    _, faces = run(args.cli, args.work, "faces", design, [], query={"query": "faces", "body": BODY})
    names = [name for face in faces for name in face.get("names") or []]
    sides = [name for name in names if name.startswith(SIDE)]
    check(len(sides) == SIDES, f"{len(sides)} sides of the plate, not {SIDES}: {names}")
    for name in SLIVERS + STRIP:
        check(name in names, f"no face {name}: {names}")

    orders = {
        "slivers, strip, sides": SLIVERS + STRIP + sides,
        "strip, sides": STRIP + sides,
        "sides, slivers, strip": sides + SLIVERS + STRIP,
        "strip, slivers, sides": STRIP + SLIVERS + sides,
    }
    volumes = {}
    failures = []
    for order, chosen in orders.items():
        case = order.replace(", ", "-")
        _, (feature, checked, bodies, left) = run(
            args.cli, args.work, case, design,
            [{"cmd": "add_feature", "uid": DELETE, "def": {"type": "delete_face", "body": BODY, "faces": chosen}}],
            query=[{"query": "feature", "uid": DELETE},
                   {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                   {"query": "bodies", "volumes": True},
                   {"query": "faces", "body": BODY}])
        if feature.get("status") != "ok":
            failures.append(f"{order}: {feature.get('error') or feature}")
            continue
        results = checked.get("bodies") or []
        if not results or results[0].get("kind") != "solid" or not results[0].get("valid"):
            failures.append(f"{order}: not one valid solid: {checked}")
        volume = next((b.get("volume") for b in bodies if b.get("uid") == BODY), None)
        if volume is None:
            failures.append(f"{order}: no volume of the body")
            continue
        volumes[order] = volume
        print(f"   {order}: volume {volume:.4f}, {len(left)} faces")
        if abs(volume - VOLUME) > VOLUME_WITHIN:
            failures.append(f"{order}: volume {volume:.4f}, not {VOLUME}")
        kept = FACES + len([name for name in SLIVERS if name not in chosen])
        if len(left) != kept:
            failures.append(f"{order}: {len(left)} faces, not {kept}")
    # (The slivers add 0.0001 mm3: the order that leaves them has the same
    # volume.)
    if volumes and max(volumes.values()) - min(volumes.values()) > SAME_VOLUME:
        failures.append(f"the orders give different bodies: {volumes}")
    check(not failures, "\n".join(failures))
    print(f"ok   {len(orders)} orders, one body")


if __name__ == "__main__":
    main()
