<!-- SPDX-License-Identifier: MIT -->
# Split for the print bed (mitcad#2691)

`split_for_bed` (`features/split_for_bed.rs`, `document/bed_split.rs`)
cuts a body larger than the printer's bed into pieces that fit it, joined
by connectors of MitCad's own design (a long shelf, a sign, a tray). The
body is removed; pieces and pins become bodies of the feature.

```json
{"type": "split_for_bed", "body": "F2.b0", "connector": "pins", "count": 2, "clearance": "connector_clearance"}
```

| Field | Default | Meaning |
|---|---|---|
| `body` | (required) | the body to split |
| `bed_x`, `bed_y`, `bed_z` | the printer's | the bed's size and the highest print; left out, the design's printer's (`build_volume`: its bed's box, `max_print_height`), else 256 × 256 mm and no limit; `bed_x` and `bed_y` together |
| `margin` | 5 mm | kept free on each side of the bed |
| `cuts` | automatic | `{"x": [...], "y": [...], "z": [...]}`: cut distances from the body's lowest side along the axes of the body as it lies on the bed (below); given, nothing is cut automatically |
| `connector` | `pins` | `pins` (holes and a printed pin), `dovetail` (a tenon in a socket) or `none` |
| `count`, `size`, `length` | from the cut face | connectors per shared face (1 to 20); a pin's diameter or a dovetail's depth; a pin's length |
| `clearance` | 0.15 mm | the fit on each side; the panel offers `connector_clearance` |

**How the body lies (mitcad#2942).** The body is first laid on the bed
by its print orientation (`set_print_orientation`, reference/printing.md "A body's
print orientation"): its direction down, or its print bed face's outward
normal in the body before the split, turned straight down about the axis
square to both (half a turn about X for straight up), as the 3D print
export turns it. A body without one lies as the design has it (−Z down)
and splits as before. The cuts, the bed's height, the pieces' sizes in
the information and the connectors are worked out as the body lies; the
pieces and pins are then turned back into the body's place in the design
(`Split as the body lies on the bed by its print orientation.`). Each
piece and pin without a print orientation of its own takes the body's as
a direction down (the face's normal for a face), so print plates and the
3D print export lay them as the split did; the `bodies` query lists it as
its `print_orientation`, and one set on a piece replaces it. A linked
design's pieces and pins, and those of a component replaced by a link,
bring it too (mitcad#7674). A print bed face not found as a planar face
before the split warns (`the body's print bed face is not found as a
planar face before the split: the body is split as it lies in the
design`). Changing the body's orientation splits again.

Automatic cuts split the box of the body as it lies into equal pieces, as
few as fit the bed less the margin; each piece may lie turned 90°, and
the bed's Z is cut only above `bed_z`. A dovetail's depth is taken
from the room. A body that fits stays whole (`The body fits the bed as it
is: nothing to split.`); a piece of given cuts still too large warns.
Each pair of pieces that meet gets `count` connectors spread along the
longer side of the shared face (face `t` × `u`), moved where the body has
no material around them, else left out with a warning. Pins: size 0.4 `t`
(3 to 8 mm; a face under 5 mm fails), length 3 × size, one per 50 mm of
`u` (2 to 8), holes `clearance` wider and deeper. Dovetail: a tenon of
the lower piece through the body along `t`, 1.2 × size wide, flaring
15°, in a socket `clearance` larger; one per 60 mm of `u`, size `u` / 4
`count` (4 to 12 mm).

Bodies `<F>.b0`, … in box order, named `<body> piece 1`, …; pins
`<F>.b1000`, … named `<body> pin 1`, …. Pieces of one split alike up to a
rigid motion (`rigid_copies`), and its pins, print as copies of the first
on the first plate when no plate item names them: `print_plates` lists it
once in `unplaced` with `count` and `copies` (the bodies it stands for).
The printer's bed is read as a parameter is: changing the printer splits
again. Its information is in sentences with no-break spaces inside each
size (mitcad#2691): `4 pieces, 200 × 150 × 20 mm each, within 246 × 246
mm (the bed less the margin).`, `Pieces 1, 2 are alike: a print plate
prints 2 copies of piece 1.`, and without a printer `No printer chosen: using
a 256 × 256 mm bed.`; a piece of given cuts too
large warns `piece 2 is 250 × 120 mm: larger than 210 × 210 mm, the bed
less the margin`. Failures are in words (`a cut along X at 450 mm lies outside the
body: it is 400 mm long along X`, `pins 500 mm long reach through piece
1, 200 mm long along X: make them shorter`). Tests:
`core/model-tests/print/src/split_for_bed_tests.rs`.

## By Plane (mitcad#3779)

With `plane` (any plane reference: an origin or construction plane, a
planar face or a fixed plane, oblique too) the body is cut once at that
plane, as Split Body's plane cuts it, also when it fits the bed; the bed
is not read and nothing is cut to fit it. The plane is where the user
says in the design, so the body is not laid by its print orientation for
the cut; its pieces and pins still take the body's orientation as their
direction down, as above (mitcad#2942). `points` (point references, at
most 20) put a connector at each point, projected onto the plane along its
normal; `flip` turns the connectors' direction (the plane's normal) round.

```json
{"type": "split_for_bed", "body": "F2.b0", "plane": {"origin": [100, 0, 50], "normal": [1, 0, 1]},
 "points": [{"point": [100, 30, 50]}, {"sketch": "F3", "point": "p2"}], "connector": "dovetail", "flip": true}
```

| Field | Default | Meaning |
|---|---|---|
| `plane` | (none: Fit to Bed) | the plane the body is cut at; not with `cuts` |
| `points` | none | a connector at each point; none: the pieces are only cut |
| `flip` | false | the connectors point against the plane's normal |
| `connector` | `pins` | as above; `none` makes no connectors |
| `size`, `length` | 5 mm pins, 6 mm deep dovetails | a pin's diameter or a dovetail's depth; a pin's length, 3 × size |
| `clearance` | 0.15 mm | as above |

The pieces are numbered along the direction: piece 1 behind the plane,
piece 2 in front (a body the plane meets more than once has more pieces).
A pin lies across the cut along the direction, half in each piece, in a
hole `clearance` wider and deeper; a dovetail's tenon grows from the piece
behind into a socket of the piece in front and runs through the body
along the plane, square to the line the points spread along (so that two
never share a slot; with one point, the way the body is narrower). A
connector needs its
material inside the body on both sides of the plane; one that does not
have it is left out, never moved, with the warning `connector 2 has too
little material around it on one side of the plane, so it is left out:
move its point within the cut face or make the connectors smaller`, which
marks the point (a `point` place). Information: `2 pieces cut at the
plane, joined by 2 pins.`, without points `… not joined: pick points on
the plane for the connectors.` Refused: `points` or `flip` without
`plane`, `plane` with `cuts` or `count`, a plane that does not cross the
body (`the splitting plane does not cross the body: choose a plane through
it`). The pieces and pins are named and counted on print plates as above.
Tests: `core/model-tests/print/src/split_for_bed_tests.rs` (mock kernel),
`core/tests/test_plane_print_split.cpp` (the real kernel, an oblique
plane).
