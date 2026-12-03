# mitcad-pcb

Printed circuit boards from `.kicad_pcb` files (mitcad#2648), for the
linked board import (`insert_board`, `core/model-api/src/commands.md`,
"Circuit boards from .kicad_pcb files"). No geometry kernel and no other
crate of MitCad's (only `serde_json`, for the board editor's settings): the
model builds the board's design from what this reads
(`core/model/src/document/board_design.rs`).

| Module | What it holds |
|---|---|
| `sexpr` | The S-expressions the file is written in: lists, bare words, quoted texts with their escapes; nesting is capped. |
| `geom` | Plane geometry in millimetres, y up: lines, arcs (from three points or the older centre and angle), circles and Bézier curves; closed loops; areas with holes; the outlines of pads, tracks, slots and drawn lines; curves joined into loops and loops nested into areas. |
| `board` | The board read: its version, thickness, outline curves, footprints, vias, tracks, zone fills and drawn copper and silkscreen items; which holes a choice drills; each side's copper and silkscreen. |
| `models` | Where a footprint's 3D model is: its path's variables put in, relative to the board's folder, a STEP file beside a VRML one taken instead of it. |
| `editor_settings` | The path variables the board editor keeps in its common settings (`kicad_common.json`), of every version on the computer, the newest first (mitcad#3110). |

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
  The file writes a fill with holes as one outline in which each hole is
  joined to the rest by a cut of no width (an edge run once each way);
  `unbridged_areas` leaves those pairs of edges out and makes the rest
  the fill's outer loop and its holes (mitcad#3009). A cut drawn back
  through a corner on it (where another hole's cut joins it), which its
  way out does not have, is matched piece by piece: the outline's lines
  are first cut at the outline's corners that lie on them (within 2 nm).
- **Silkscreen** (each side): its drawn items.
- **Strokes** of drawn items: a line's, an arc's and a circle's band
  with round ends; a cubic Bézier curve's (`gr_curve`, `fp_curve`), and
  an arc's wider than twice its radius, as the board program strokes
  them: bands with round ends along the curve's points, the straight
  pieces between them within `STROKE_TOLERANCE` (5 µm) of it
  (mitcad#2847).
- **Texts** (`texts`, mitcad#2847) of the outer copper and silkscreen
  layers: the board's (`gr_text`) and the footprints' (`fp_text`, a
  property shown on the layer), not hidden ones, each a `BoardText`:
  its characters, layer, anchor, angle, size (the capitals' height and
  the letters' width), bold, italic, font (`face`; none for the board
  program's own font), justification, mirror and line spacing. The
  variables are put in: a footprint's `${REFERENCE}`, `${VALUE}`,
  `${FOOTPRINT_NAME}`, `${FOOTPRINT_LIBRARY}` and its properties by
  name; the board's title block (`${TITLE}`, `${ISSUE_DATE}`,
  `${REVISION}`, `${COMPANY}`, `${COMMENT1}` …) and its own properties.
  A variable the file does not give (the project's) stays as written
  (`BoardText::names_variable`). Knockout texts and text boxes are
  noted by their layers (`knockout_texts`, `text_boxes`), not read.

## Texts

`text_areas` lays a text's letters out from a font's outlines
(`TextGlyphs`: one outline per character, in units of the font's size,
and its capitals' height), which the caller gets from a font (the model
from the kernel's `font_glyphs`), so the crate needs no font of its own:

- the capitals are the text's height high (the board program's size is
  its capitals' height), stretched along the line by its width against
  its height;
- lines break at `\n`, `LINE_PITCH` (1.62) heights times the text's line
  spacing apart;
- horizontally each line begins at the anchor (`left`), ends there
  (`right`) or has its middle there; vertically the first line's
  capitals' top is at the anchor (`top`), the last line's baseline
  (`bottom`) or the block's middle;
- a mirrored text runs the other way along its line about its anchor (a
  text read from the board's other side); then it turns by its angle
  about the anchor;
- each letter is an area with its counters as holes.

The file's angle of a footprint's text is its angle on the board (the
footprint's included, as a pad's), and the board program keeps a
footprint's text upright: an angle above 90° or down to -90° turns by a
half turn, unless the text is `unlocked`.

## A side's outlines for its thin body

`copper` and `silkscreen` make the corners of different outlines that lie
within `CORNER_SNAP` (1e-4 mm) of each other one point (mitcad#3006):
where two tracks meet in a bend, their bands' corners are computed some
1e-7 mm apart (from a track's direction, from an arc's centre fitted
through three of the file's points), which the geometry kernel's union
got wrong. A corner moves only where both its curves can end at the other
point: lines and Bézier curves, an arc whose circle passes through it (a
straight band's corner moves along the round end both bands share, onto
the arc band's corner, which also ends the arc's sides and stays).

`layer_parts` takes the holes drilled out of a side's outlines: a hole
that lies wholly inside an outline (its edge at least 1e-3 mm from the
outline's curves) becomes a hole of it, a hole whose edge crosses or
nears the outline's is listed in `cut_by` (the model cuts it out of that
outline's sweep alone), and an outline wholly inside a hole is left out.
Each part has a `probe`: a point inside what is left of it, the deepest of
the middles of lines across it, by which the model checks that its body
holds the outline.

## 3D models

`find_model` puts in `${NAME}` and `$(NAME)`: `KIPRJMOD` is the board's
folder; another name the environment's value (a blank one counts as not
set); a 3D library variable (`KICAD8_3DMODEL_DIR`, `KISYS3DMOD`, …) that
is not set the folders the library is installed in on the usual systems,
tried in this order (mitcad#3007): on Windows the installation of the
version the variable names (`C:/Program Files/KiCad/8.0/…`), the Linux,
Flatpak and macOS folders, every installation in `C:/Program Files/KiCad`
(its subfolders named by a version, found with `subfolders`, so a version
newer than this code still counts), the newest first, as the program
reads an older variable as its current library, and the oldest programs'
folder. A path beginning with a drive (`C:/`) is whole on every system. A
relative path is relative to the board's folder. A STEP or IGES file is
read; for a VRML file
(`.wrl`, which has no solids) a STEP file of the same name beside it is
taken instead, as the 3D library ships both; another kind, a missing file
and a variable that is not set are said in words by the model, and a box
of the footprint's courtyard stands for the model.

### Values of variables besides the environment's (mitcad#3110)

`find_model_in` takes a `ModelSearch`: the environment, `PathVariables`
(MitCad's own folders for variables, `mapped`, and the board editor's
common settings, `settings`), whether a file is there and a folder's
subfolders. A variable's values are tried in this order:

1. `KIPRJMOD`: the board's folder.
2. The environment's value, when set and not blank: that value alone, as
   the board editor takes an environment variable over its own settings.
3. MitCad's folder for the name (the application's preference, set in the
   model with `set_board_model_folders`).
4. The board editor's common settings' value.
5. For a 3D library variable, the installed libraries' folders as above;
   for a third-party variable (`KICAD<n>_3RD_PARTY`, `KICAD_3RD_PARTY`),
   the folders the program's add-on manager installs into by default: in
   `$XDG_DATA_HOME/kicad` (else `~/.local/share/kicad`), the Flatpak data
   folder and `~/Documents/KiCad` (Windows and macOS), the `3rdparty`
   folder of the version the name gives first, then of every version found
   there, the newest first.

Every value of 3 to 5 is a candidate, so a model the first folder does
not have is looked for in the next (a library variable pointed at another
folder still finds the installed library's models). A value that names
other variables (`${KIPRJMOD}/lib/3d`, `${HOME}/kicad/3p`) takes theirs,
up to 8 deep; a value that names itself, or a variable without a value,
counts as none. A name with no value at all is `ModelFile::Unset`.
`find_model` is `find_model_in` with no values of 3 and 4.

`editor_variables` reads the board editor's common settings
(`kicad_common.json`): its `environment`'s `vars`, the names with a text
that is not blank. The settings folders are, in this order,
`KICAD_CONFIG_HOME`, `$XDG_CONFIG_HOME/kicad` (else `~/.config/kicad`),
the Flatpak one (`~/.var/app/org.kicad.KiCad/config/kicad`), the macOS one
(`~/Library/Preferences/kicad`) and the Windows one (`%APPDATA%\kicad`);
in each, every subfolder named by a version (`9.0`, `10.0`, `9.99`). A
name takes the value of the newest version's file that gives it (of one
version, the first folder's). A file that is missing, cannot be read, is
larger than 1 MB or is not such settings is passed over, so the other
values stay. The model reads them each time a board's models are found
(Insert Board, Update Link, opening, the links' change check), with the
same environment, so all of them find the same files.

## The sample board

`testdata/sample.kicad_pcb` (`SAMPLE_BOARD`) was written for the tests,
no third-party design: a 50 × 30 mm board with one rounded corner and a
round cutout, two resistors on the top (one turned 90°), a two-pin header
turned 90° on the bottom, two mounting holes (one without copper), a via,
a track, a silkscreen line, a silkscreen Bézier curve and texts, its
place origin at the board's lower left corner. The model's tests
(`core.model`, `core.model.links`) and the UI tests
(`tools/ui-board-import-test.sh` and its Windows and macOS wrappers) read
it too.

## The conventions board

`testdata/conventions.kicad_pcb` (`CONVENTIONS_BOARD`, mitcad#2847) was
written for the tests in the form the board editor writes (version 8),
no third-party design, each placement convention of the file visible in
it, with a test of its own (`src/tests.rs`, and the model's
`board_design.rs` for the components and models):

| Convention | On the board | Test |
|---|---|---|
| A pad's angle is its angle on the board, the footprint's included | a footprint turned 30°, its pad turned 45° more (75 in the file) | `a_pad_s_angle_is_its_angle_on_the_board` |
| A bottom footprint is written turned over; its component turns over 180° about x | a footprint on the bottom turned 30°, its pad off its centre | `a_bottom_footprint_s_pad_is_where_the_file_puts_it`, `a_bottom_component_s_own_coordinates_land_on_its_pads` |
| A 3D model turns by the negatives of its rotations, x first, then y, then z, after its offset | the bottom footprint's model, offset (1, 2, 3), rotated (90, 0, 90) | `a_model_turns_by_the_negatives_of_its_rotations_x_first` |
| The older (version 5) arc's angle runs clockwise as the board is seen | a version 5 board's quarter disc | `an_older_arc_s_angle_runs_clockwise_as_the_board_is_seen` |
| A footprint's text angle is on the board and kept upright | a footprint text at 210° drawn at 30° | `texts_keep_upright_take_their_variables_and_count_what_is_not_drawn` |

The conventions were checked against the file format as the board editor
writes it and its 3D viewer places models; no third-party board is read.

`testdata/arc_joint.kicad_pcb` (`ARC_JOINT_BOARD`): a synthetic board
written for MitCad (MIT, mitcad#3143) of three 0.2 mm tracks on the top
copper (a 4 mm straight track, an arc track of radius 0.8 mm bending it
by 60° and a 2.5 mm straight track after it) in an 8 × 5 mm outline. As
its points give them, the bands' corners at the two joints lie some
1e-7 mm apart, the case in which the kernel's fuse lost a whole track
(mitcad#3006); the ctest `core.board_layers.arc_joint` builds its copper
with the real kernel (1.4990 mm², all three tracks).

All test boards here are written for MitCad; no file in this folder
carries a third-party board's content. A board a report came with stays
out of the repository.

Tests: `cargo test -p mitcad-pcb` (ctest `core.pcb`); the values of
variables of mitcad#3110 in `src/variables_tests.rs`.
