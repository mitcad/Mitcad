<!-- SPDX-License-Identifier: MIT -->
# Frame Plate (mitcad#7286)

Frame Plate (`build.frame_plate`, `commands/BuildFramePlateCommand.cpp`), in
the Build tab's Connect group after Weld, makes the plates of a steel frame
([Frame plates](../../core/model-api/src/reference/build.md#frame-plates)).

- **Type** (`type`) comes first: Base Plate, End Plate, Splice Plate, Gusset.
  Each shows its own rows; the values stay when the type changes.
- **Ends**, for a splice **Joints**, for a gusset **Corners** (`places`): any
  number of picks near the places. While the panel is open the members' ends
  show `A` and `B`, those chosen `> A`. A pick on a member is kept as the end
  face of the end it was near, so a click near a chosen end leaves it out
  again; a gusset's pick stays where it was, since a corner may be anywhere
  along a member that runs through. One pick is enough for a gusset: the
  model takes the member's corner nearest to it.
- **A place that has its plate**, or the plate itself, picked on its own
  loads the plate's values, and OK changes it. Editing the plate's feature
  from the timeline opens the panel the same way and closes it with OK; else
  the panel stays for the next places (`repeats`).
- **Size By** (base, end): Overhang (one, or **Each Side on Its Own**) or
  Width and Depth. A splice plate has Width and Depth; 0 is the model's own.
- **Holes** with **Bolt Size** and **Fit**, or Custom with **Diameter**;
  **Edge Distance**; **Slots** with **Slot Length** and **Slot Direction**.
- **Bolts** (end, splice): Mount Component's bolts, washers and nuts
  (hexagon head ISO 4017 or socket head ISO 4762, no countersunk ones), with
  **Washer**, **Nut** and **Bolt Length** (0: from what it holds together).
  Hidden with a Custom diameter, which names no bolt. Fasteners and Swap
  Fastener change and remove them. Changing the plate makes them anew.
- **Level** (base): the design's up direction, or parallel to **Plane**.
- **The preview** draws the plates from the `build_frame_plates` query
  (outline, holes and thickness as a solid) with a line for each place:
  the member, the plate's size, its bolts, `(changes its plate)`. A refusal
  is said in the model's words with the member it is about painted. A
  warning about a hole paints the hole's place while the pointer is on it
  (the notice's `places`).
- OK runs `build_frame_plate`, one undo step. The plates are components of
  their own; they make no timeline group.

Logged for UI tests: `Inspect Frame Plate: <type>: <n> place(s): C1 a
120x120x10 x1, …; <n> problem(s)…; <n> warning(s)…` (with another member `C2
a with C1 …`, bolts `bolts M12x40`, a changed plate `(changed)`), `Inspect
Frame Plate: asks: Pick where the plates go.` before a pick, `Frame Plate: the
values of C5 (base) shown`, and after OK `Frame Plate: <n> plate(s) <type>: C5
Plate 120 x 120 x 10 on C1; <n> bolt part(s)` and `Frame Plate lists: 2 x Plate
120 x 120 x 10 (4 x 13.5 mm)`. The lists' window logs `Cut list plates: 2 x
Plate 120 x 120 x 10, 10.0 mm, <material>, holes 4 x 13.5 mm`; its table is named
Plates, and End Cap Plates while the design has end caps alone.

Tests: `tools/ui-build-frame-plate-test.sh` (Linux;
`tools/ui-windows-build-frame-plate-test.ps1`, ctest
`app.ui-windows-build-frame-plate`; `tools/ui-macos-build-frame-plate-test.sh`,
ctest `app.ui-macos-build-frame-plate`), the panel's rows and pictures in each
type, layout and theme `tools/ui-frame-plate-panel-looks-test.sh`; the model's
`core/model-tests/build-frames/src/frame_plate_tests.rs` and
`cli.build_frame_plates`.
