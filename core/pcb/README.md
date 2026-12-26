# mitcad-pcb

Printed circuit boards from `.kicad_pcb` files (mitcad#2648), for the
linked board import (`insert_board`, `core/model-api/src/reference/manufacturing.md`,
"Circuit boards"). No geometry kernel and no other
crate of MitCad's (only `serde_json`, for the board editor's settings, and
`ruzstd`, for the fonts a board embeds): the
model builds the board's design from what this reads
(`core/model/src/document/board_design.rs`).

| Module | What it holds |
|---|---|
| `sexpr` | The S-expressions the file is written in: lists, bare words, quoted texts with their escapes; nesting is capped. |
| `geom` | Plane geometry in millimetres, y up: lines, arcs (from three points or the older centre and angle), circles and Bézier curves; closed loops; areas with holes; the outlines of pads, tracks, slots and drawn lines; curves joined into loops and loops nested into areas. |
| `board` | The board read: its version, thickness, outline curves, footprints, vias, tracks, zone fills and drawn copper, silkscreen and solder mask items; which holes a choice drills; each side's copper, silkscreen and solder mask artwork. |
| `embedded` | The fonts the board file embeds (`embedded_files`): their bytes decoded from Base64 and Zstandard (mitcad#3192). |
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
  the 3D models (hidden ones too, marked), the courtyard's curves, the
  fabrication and silkscreen outlines' curves (filled shapes left out),
  the pads' centres and their extent: each pad's shape and hole as its
  size and rotation make them (mitcad#3193). A footprint is a part of the
  bill of materials unless it is a board-only one or left out of the list
  (`is_part`); one left out of the list that is not board-only is
  `is_bom_excluded`. One that draws on the layers read (`artwork`: the
  outline, the outer copper, silkscreen or solder mask, its shown texts
  too) and has no pads, no 3D model and no courtyard is only artwork
  (`is_artwork`, mitcad#3192: a logo on the solder mask); the model makes
  a component of a part that is not only artwork (`is_component`), and
  never of a footprint that is only artwork.
- **Stand-in outlines** (mitcad#3193): `Footprint::stand_in_outlines`
  gives, in the order the model tries them, the courtyard, the
  fabrication outline and the silkscreen outline, each when its curves
  close into loops that do not cross themselves (`Loop::is_simple`; of
  them the loops inside no other that hold the footprint's origin or a
  pad's centre), and the rectangle of the pads' extent.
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
- **Solder mask artwork** (`mask`, each side; mitcad#3192): the items
  drawn on `F.Mask` or `B.Mask`, the board's and its footprints', and zone
  fills there: openings in the mask drawn as artwork (a logo). The pads'
  own openings (a pad's layers naming the mask) are not in it.
- **Strokes** of drawn items: a line's, an arc's and a circle's band
  with round ends; a cubic Bézier curve's (`gr_curve`, `fp_curve`), and
  an arc's wider than twice its radius, as the board program strokes
  them: bands with round ends along the curve's points, the straight
  pieces between them within `STROKE_TOLERANCE` (5 µm) of it
  (mitcad#2847).
- **Texts** (`texts`, mitcad#2847) of the outer copper, silkscreen and
  solder mask (mitcad#3192) layers: the board's (`gr_text`) and the footprints' (`fp_text`, a
  property shown on the layer), not hidden ones, each a `BoardText`:
  its characters, layer, anchor, angle, size (height and width, the
  file writing the height first), pen (`thickness`; else an eighth of
  the width, a fifth when bold), bold, italic, font (`face`; none for
  the board program's own font), justification, mirror, line spacing
  and whether it is a knockout text (`knockout` after its layer;
  mitcad#3141). The variables are put in: a footprint's `${REFERENCE}`,
  `${VALUE}`, `${FOOTPRINT_NAME}`, `${FOOTPRINT_LIBRARY}` and its
  properties by name; then the board's own properties, its title block
  (`${TITLE}`, `${ISSUE_DATE}`, `${REVISION}`, `${COMPANY}`,
  `${COMMENT1}` …) and the project file's text variables
  (`parse_board_with`; the caller reads `text_variables` of the
  `<board>.kicad_pro` beside it, mitcad#3141), in that order, as the
  board program tries them (its title block's revision before the
  project's of the same name). A variable none of them gives stays as
  written (`BoardText::names_variable`).
- **Text boxes** (`text_boxes`, mitcad#3141; `gr_text_box`,
  `fp_text_box`) of those layers, each a `TextBox`: its corners
  (`start` and `end`, or the four `pts` of a turned box, whose `angle`
  its text has), its text (a `BoardText` anchored inside it by its
  justification, its margins (`margins` left, top, right, bottom; when
  the file has none half the border's width and three quarters of the
  height) in from the box's sides less half the border's width, all in
  the text's own frame, the anchor's side swapped when it is mirrored),
  its border's width when it shows one (`border yes` and a stroke wider
  than 0) and its column (the box's width along the text less the side
  margins of a level text, the top and bottom ones of a turned text, as
  the board program takes them).

- **Embedded fonts** (`embedded_fonts`, mitcad#3192): the `font` files
  of the board's `embedded_files` and of its footprints', each its name and
  its bytes (`EmbeddedFont`). The board program writes a file's bytes
  compressed with Zstandard and in Base64, in lines between two bars
  (`(data |KLUv/…|)`); `data` is None when they do not decode (not
  Base64, no Zstandard frame, empty or larger than `MAX_EMBEDDED_FONT`,
  64 MiB). Whether the bytes are a font is the model's to find (its font
  reader); the file's checksum is not checked.

## Texts

`text_areas` lays a text's letters out from a font's outlines
(`TextGlyphs`: one outline per character, in units of the font's em,
and its capitals' height), which the caller gets from a font (the model
from the kernel's `font_glyphs`), so the crate needs no font of its own.
The layout is the board program's own, measured in its drawing of texts
of one, two and three lines by justification, line spacing, pen and
font (mitcad#3141; the tests `the_layout_is_the_board_program_s_drawing`
and the knockout and text box tests hold its numbers):

- in the board program's own font (no `face`; MitCad draws it in the
  kernel's default font) a capital's strokes are the height high and the
  pen rounds them, so the capitals are drawn as high as the height and
  the pen together, from half the pen below the font's baseline, which
  lies 1/21 of the height below the layout's (and 0.052 pens above
  it); in a font the file names its em is `OUTLINE_EM` (1.4) heights
  high, its baseline the layout's; the letters are stretched along the
  line by the width against the height;
- lines break at `\n`, `STROKE_LINE_PITCH` (1.68 × 0.9583 = 1.6099)
  heights apart in the board program's own font, `LINE_PITCH` (1.68) in
  a named one, times the text's line spacing;
- the block of `n` lines is `FIRST_LINE_HEIGHT` (1.17) heights plus
  `n - 1` pitches high, its top a height above the first baseline:
  vertically its top is at the anchor (`top`), its bottom (`bottom`; the
  last baseline 0.17 heights above the anchor) or its middle;
  horizontally each line begins at the anchor (`left`), ends there
  (`right`) or has its middle there; in its own font the board program
  begins a left line 1/1.52 pens after the anchor and ends a right one
  as far before it;
- a mirrored text runs the other way along its line about its anchor (a
  text read from the board's other side); then it turns by its angle
  about the anchor;
- each letter is an area with its counters as holes; a single-line
  font's (`TextGlyphs::strokes`) its strokes, each drawn once as wide as
  the text's pen (`thickness`). The model reads the bundled one itself.

`knockout` makes a knockout text's box: the box around its letters' ink
in the text's own frame, wider on each side by half the pen or a ninth of
the height, whichever is more, turned with the text, its letters to be
cut out of it (`Knockout`; `knockout_parts` gives its part for the thin
body, `LayerPart::knocked_out`). `text_box_areas` draws a text box: its
text with its lines broken to fit its column (`wrapped`: at spaces, a
word going to the next line when the line with it would run past the
column less the pen, a longer word kept whole, as the board program
breaks them; its own font being wider, its lines may break elsewhere),
and its border as bands with round ends along the box's sides.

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
and a variable that is not set are said in words by the model, and a
stand-in of the footprint's outline stands for the model (unless the
stand-ins are off; mitcad#3193).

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
written for the tests, no third-party design, each placement convention
of the file visible in it, with a test of its own (`src/tests.rs`, and the
model's `board_design.rs` for the components and models). It is the file
as the board program (the Linux package of its version 9.0) saved it
unchanged (mitcad#3141): its reader loaded the hand-written version 8
board and its writer saved it, in its version 9 form (`20241229`, a
rotated courtyard rectangle as a polygon, each item with its uuid). Its
project file `testdata/conventions.kicad_pro` (`CONVENTIONS_PROJECT`)
gives the variable a text of the board names (`PROJECT_ONLY`) and a
`REVISION` that the title block's comes before; the board also holds a
knockout text and a text box, each with a test of its outline
(`the_project_file_s_variables_are_put_in_after_the_board_s`,
`a_knockout_text_is_a_box_with_its_letters_cut_out`,
`a_text_box_wraps_its_text_inside_its_margins_with_its_border`):

| Convention | On the board | Test |
|---|---|---|
| A pad's angle is its angle on the board, the footprint's included | a footprint turned 30°, its pad turned 45° more (75 in the file) | `a_pad_s_angle_is_its_angle_on_the_board` |
| A bottom footprint is written turned over; its component turns over 180° about x | a footprint on the bottom turned 30°, its pad off its centre | `a_bottom_footprint_s_pad_is_where_the_file_puts_it`, `a_bottom_component_s_own_coordinates_land_on_its_pads` |
| A 3D model turns by the negatives of its rotations, x first, then y, then z, after its offset | the bottom footprint's model, offset (1, 2, 3), rotated (90, 0, 90) | `a_model_turns_by_the_negatives_of_its_rotations_x_first` |
| The older (version 5) arc's angle runs clockwise as the board is seen | a version 5 board's quarter disc | `an_older_arc_s_angle_runs_clockwise_as_the_board_is_seen` |
| A footprint's text angle is on the board and kept upright | a footprint text at 210° drawn at 30° | `texts_keep_upright_and_take_their_variables` |

The conventions were checked against the file format as the board program
writes it and its 3D viewer places models, and the texts' layout against
its own drawing of them (mitcad#3141); no third-party board is read.

`testdata/arc_joint.kicad_pcb` (`ARC_JOINT_BOARD`): a synthetic board
written for MitCad (MIT, mitcad#3143) of three 0.2 mm tracks on the top
copper (a 4 mm straight track, an arc track of radius 0.8 mm bending it
by 60° and a 2.5 mm straight track after it) in an 8 × 5 mm outline. As
its points give them, the bands' corners at the two joints lie some
1e-7 mm apart, the case in which the kernel's fuse lost a whole track
(mitcad#3006); the ctest `core.board_layers.arc_joint` builds its copper
with the real kernel (1.4990 mm², all three tracks).

## The markings board

`testdata/markings.kicad_pcb` (`MARKINGS_BOARD`, mitcad#3192) was written
by hand for the tests, no third-party design, in the version 9 form: a
40 × 20 mm board with a text on each side's silkscreen (`MARK` on the
top, `BACK` mirrored on the bottom), a filled square and a text (`OPEN`)
on the top's solder mask, two footprints that are only artwork on the
bottom's mask, made as the board program's logo footprints are (a part of
the bill of materials, no pads, model or courtyard, their references
hidden): a ring with a mirrored `C` in it, and a filled square; and a
resistor with pads, a courtyard, its reference shown, its value hidden
on the silkscreen and a 3D model that is not there. Tests: this crate's
`src/markings_tests.rs` (the mask's artwork without the pads' openings,
the texts shown and hidden, the footprints that are only artwork), the
model's `board_design.rs` and the link tests
(`core/model-tests/links/src/board_link_tests.rs`: the mask's bodies and
looks, no logo components, the resistor's box, on Update Link and
reopening).

## The fonts board

`testdata/fonts.kicad_pcb` (`FONTS_BOARD`, mitcad#3192) was written by
`testdata/make_fonts_board.py` (Python 3.14, for `compression.zstd`), no
third-party design: three texts on the top's silkscreen, `BEAM` in a font
the file embeds, `HEM` in `Mock Sans` (the test kernel's installed font)
and `MAB` in a font no computer has. The embedded font is made by the
script, written for MitCad's tests (MIT, no third-party outlines): `MitCad
Embedded Test`, a TrueType font of 1000 units to the em with straight
edged capitals A, B, E, H and M 650 units high and 600 wide, and a space;
the file embeds it as the board program does (Zstandard level 15, Base64
in lines of 76 characters between two bars). Tests: this crate's
`an_embedded_font_is_read_back_from_its_data` (its 1232 bytes, a damaged
copy, a footprint's) and the model's
`a_text_s_font_embedded_in_the_board_comes_before_the_computer_s` (the
embedded font's letters laid out, the installed and the missing font,
the lines said).

## The stand-ins board

`testdata/stand_ins.kicad_pcb` (`STAND_INS_BOARD`, mitcad#3193) was
written for the tests, no third-party design: footprints without a model
whose stand-ins come from each outline (U1 an L-shaped courtyard, U2 only
a fabrication outline, U3 only a silkscreen rectangle beside an open
circle and a filled triangle as pin marks, U4 a courtyard that crosses
itself and a fabrication outline), a 4 × 1.5 mm slot turned with its
footprint by 30° (H1) and one turned 90° on its own (H2), a part with a
model (R1), a capacitor on the bottom left out of the bill of materials
with a model (C1), one left out without a model that can be read (C2)
and a board-only logo with a model (G1). Read by `src/stand_in_tests.rs`,
the model's `board_design.rs` tests and
`core/model-tests/links/src/board_stand_ins_3193_tests.rs`.

All test boards here are written for MitCad; no file in this folder
carries a third-party board's content. A board a report came with stays
out of the repository.

The reporter's larger board of mitcad#3006 (a demo board without its zone
fills, CC BY-NC-SA) is in the private test files only: the ctest
`core.board_layers.reported_board` (mitcad#3142,
`core/tests/board-layers-reported-board-test.cmake`) unpacks it from
`MITCAD_MITCAD_REPORTED` and inserts it with all holes, the copper and
the silkscreen with the real kernel: no layer message, the top copper
190.557 mm² and the bottom 138.700 mm² (its outlines united, about
197.04 and 145.18 mm², less its 87 via holes through both sides,
6.480 mm²; it has no text on copper), a point in the middle of each
of its 273 pads with copper and four towards its corners in the copper
body of its side, and white silkscreen; it prints the insert's time.
Skipped without the private test files. Each of its 180 arc tracks meets
straight tracks at both ends, whose corners `snap_corners` makes one
point; it has no joint between two arc tracks. Since mitcad#3192 the same
ctest checks its markings: its four logo footprints (only artwork on the
bottom's solder mask) make no components, each side's mask artwork is one
gold body (a point on the first logo's ring in the bottom's), and its
title's letters lie in the bottom's silkscreen body.

Tests: `cargo test -p mitcad-pcb` (ctest `core.pcb`); the values of
variables of mitcad#3110 in `src/variables_tests.rs`.
