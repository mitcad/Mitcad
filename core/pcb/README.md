# mitcad-pcb

Printed circuit boards from `.kicad_pcb` files (mitcad#2648), for the
linked board import (`insert_board`, `core/model-api/src/commands.md`,
"Circuit boards from .kicad_pcb files"). No geometry kernel and no other
crate: the model builds the board's design from what this reads
(`core/model/src/document/board_design.rs`).

| Module | What it holds |
|---|---|
| `sexpr` | The S-expressions the file is written in: lists, bare words, quoted texts with their escapes; nesting is capped. |
| `geom` | Plane geometry in millimetres, y up: lines, arcs (from three points or the older centre and angle), circles and Bézier curves; closed loops; areas with holes; the outlines of pads, tracks, slots and drawn lines; curves joined into loops and loops nested into areas. |
| `board` | The board read: its version, thickness, outline curves, footprints, vias, tracks, zone fills and drawn copper and silkscreen items; which holes a choice drills; each side's copper and silkscreen. |
| `models` | Where a footprint's 3D model is: its path's variables put in, relative to the board's folder, a STEP file beside a VRML one taken instead of it. |

## Coordinates

The file's y points down; everything read here has y up, so a board looks
as it does from its top. The board's place origin (`aux_axis_origin`, the
origin of its drill and placement files) is the origin when the file sets
one, else the file's own.

A footprint's placement is its position and its rotation (degrees,
counter-clockwise as the board is seen from the top) and its side. A
footprint on the bottom is written turned over already in the file; its
component is turned over by its placement (180° about the x axis, as the
board turns over), so the footprint's own coordinates (its courtyard, the
box made of it) keep the file's y on the bottom and its negation on the
top: the same coordinates either way for the same footprint.

A pad's rotation in the file is its rotation on the board, the
footprint's included. Its outline (circle, rectangle, oval, rounded and
chamfered rectangle, trapezoid, a custom pad's anchor and primitives) and
its hole (round, or a slot along its longer side, with its offset) turn
with it.

A 3D model is placed in its footprint by its offset (mm), its rotations
and its scale: turned by the negatives of its rotations, x first, then y,
then z, as the file means them (`core/model`'s `model_transform`).

## What is read

- **Outline:** the outline layer's (`Edge.Cuts`) lines, arcs, circles,
  rectangles, polygons and curves, the board's and its footprints',
  joined end to end (within 1 µm) into loops. A loop inside an odd number
  of others is a cutout; one that does not close is counted and left out.
- **Thickness:** `general`'s, else 1.6 mm.
- **Holes:** every pad's drill and every via's (`HoleChoice::All`); only
  those of pads without copper and of mounting hole footprints (a name
  beginning with `MountingHole`); or none. A hole within a
  larger one at the same place is left out. `separate_holes` puts them
  in groups in which none overlaps another, so that each group is one
  sketch whose circles and slots are regions of their own.
- **Footprints:** the library id, the reference and value (as `fp_text`
  before version 8, as properties since), the other properties with a
  value (not the schematic's sheet names or `ki_` keys), the attributes,
  the 3D models (hidden ones too, marked), the courtyard's curves and the
  pads' extent. A footprint is a part of the bill of materials unless it
  is a board-only one or left out of the list (`is_part`).
- **Copper** (each outer side): the pads on it (`*.Cu` too), the vias
  that reach it, its tracks (lines and arcs as bands with round ends),
  its drawn items (lines as bands, filled shapes) and its zone fills.
- **Silkscreen** (each side): its drawn items; texts are counted
  (`silk_texts`), not drawn.

## 3D models

`find_model` puts in `${NAME}` and `$(NAME)`: `KIPRJMOD` is the board's
folder; another name the environment's value; a 3D library variable
(`KICAD8_3DMODEL_DIR`, `KISYS3DMOD`, …) that is not set the folders the
library is installed in on the usual systems. A relative path is relative
to the board's folder. A STEP or IGES file is read; for a VRML file
(`.wrl`, which has no solids) a STEP file of the same name beside it is
taken instead, as the 3D library ships both; another kind, a missing file
and a variable that is not set are said in words by the model, and a box
of the footprint's courtyard stands for the model.

## The sample board

`testdata/sample.kicad_pcb` (`SAMPLE_BOARD`) was written for the tests,
no third-party design: a 50 × 30 mm board with one rounded corner and a
round cutout, two resistors on the top (one turned 90°), a two-pin header
turned 90° on the bottom, two mounting holes (one without copper), a via,
a track, a silkscreen line and texts, its place origin at the board's
lower left corner. The model's tests (`core.model`, `core.model.links`)
and the UI tests (`tools/ui-board-import-test.sh` and its Windows and
macOS wrappers) read it too.

Tests: `cargo test -p mitcad-pcb` (ctest `core.pcb`).
