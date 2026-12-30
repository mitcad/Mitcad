<!-- SPDX-License-Identifier: MIT -->
# Sources of the Gridfinity designs

Gridfinity is an open modular storage system by Zack Freedman. MitCad's
Gridfinity Bin, Gridfinity Baseplate, Gridfinity Drawer Baseplate,
Gridfinity Carry Case and Gridfinity Lidded Bin are MitCad's own designs,
built from ordinary features (lofts, extrusions, patterns, a table pattern)
of their parameters, options, rules and rows,
and licensed MIT as the rest of the library.

Their dimensions and the logic of how they fit together are taken from
gridfinity-rebuilt-openscad (MIT licence; Copyright (c) 2023 Kenneth
Hodson, and Arthur Moore and the other contributors;
https://github.com/kennetek/gridfinity-rebuilt-openscad), mainly
`src/core/standard.scad` and `src/core/gridfinity-baseplate.scad`. No code
of it is copied. The values are kept in each design's table
`Grid_Systems`, one row per grid system:

| Value | mm | In gridfinity-rebuilt-openscad |
|---|---|---|
| Pitch, height unit | 42, 7 | `GRID_DIMENSIONS_MM`, `fromGridfinityUnits` |
| Gap (a bin is 42 n less this) | 0.5 | `BASE_GAP_MM` |
| Foot profile from the bottom | 0.8 at 45°, 1.8 up, 2.15 at 45° | `BASE_PROFILE` |
| Foot and bin corner radius | 3.75 | `BASE_TOP_RADIUS` |
| Socket profile from the bottom | 0.7 at 45°, 1.8 up, 2.15 at 45° | `_BASEPLATE_PROFILE` |
| Baseplate corner radius, height | 4, 5 (0.35 open under the profile) | `BASEPLATE_OUTER_RADIUS`, `BASEPLATE_HEIGHT` |
| Stacking lip from its inner tip | 0.7 at 45°, 1.8 up, 1.9 at 45°; 1.2 support | `STACKING_LIP_LINE`, `STACKING_LIP_SUPPORT_HEIGHT` |
| Magnet hole | 6.5 x 2.4 | `MAGNET_HOLE_RADIUS`, `MAGNET_HOLE_DEPTH` |
| Holes from a cell's centre | 13 (8 from its side) | `d_hole_from_side` |
| Screw hole | 3 | `SCREW_HOLE_RADIUS` |
| Wall, divider | 0.95, 1.2 | `d_wall`, `d_div` |

MitCad's own choices: a screw hole 6 mm deep in a bin; a reduced lip's
flat top of 0.6 mm; a flat of 0.2 mm left on a baseplate's ridges (each
socket 0.1 mm inside its cell), so that two sockets never meet in an edge;
a magnet floor of 3.6 mm under a baseplate's sockets; a label shelf 12 mm
deep and 1.2 mm thick on a 45° support; a lip notch as the tongue two
neighbouring sockets leave between them, its top 1 mm below the lip's peak
and reaching 4 mm in; the wall thickness by formula from the height (0.95,
1.2 or 1.6 mm).

## The carry case

The Gridfinity Carry Case is MitCad's own design; it follows no case
generator. The case generators looked at for it were not usable under
MitCad's licence policy: gridfinity_extended_openscad (lids, hinged and
sliding) is GPL-3.0, and the carry boxes and toolboxes published as models
on printing sites carry no open-source licence or a non-commercial one.
Nothing of them is taken. Its grid is the Gridfinity Baseplate's with
holes (the socket profile and the magnet holes above, from the table
`Grid_Systems`), and the tallest bin it holds is worked out from the
height unit and the stacking lip of the same table.

MitCad's own choices for the case: 0.25 mm between the grid's edge and the
walls; a socket's 45° face going on 0.2 mm above the grid and then
straight up, so that the cut stays clear of the walls; 0.5 mm over the
tallest bin's lip under the lid; walls of 2.4 mm, a floor of 2 mm (3.6 mm
with magnet holes) and a corner radius of the wall and 4 mm; a lid 10 mm
deep with a top of 2 mm; a tongue of half the wall, 3 mm high, round the
rim, with 0.2 mm between it and the lid; hinge knuckles of 3.5 mm radius
(a 2 mm hole for a 1.75 mm filament as the pin) 0.4 mm off the wall and
apart, one lid knuckle per 50 mm of the back wall's straight part and one
more on the shell; snap latches 20 mm wide, a tab 1.6 mm thick 0.3 mm off
the wall with a window, over a catch 1 mm high with a 3 mm ramp, two of
them from four cells across; a handle 120 mm long at most, 28 mm high, its
grip 8 mm thick and 14 mm wide.

## The bin with a lid

The Gridfinity Lidded Bin (mitcad#7933) is MitCad's own design; no model,
picture or generator of a lidded bin was a source. Its feet, holes, floor,
walls and compartments are the Gridfinity Bin's, from the same functions of
`generate.py`, and the rim of its stackable lid is the stacking lip above,
all from the table `Grid_Systems`. Its hinge has the clearances of MitCad's
Printed Hinges (mitcad#7927), from the same guides. **Nobody has printed it
yet** (29.12.2026): how the hinge turns and how the latch feels shows only
in a print.

The guides and data sheets, each read on 29.12.2026:

| | Source | What was taken from it |
|---|---|---|
| Q | QIDI, *How to 3D print interlocking parts and assemblies*, <https://qidi3d.com/en-br/blogs/news/how-to-3d-print-interlocking-parts-and-assemblies> | with a 0.4 mm nozzle 0.30 to 0.40 mm a side for a joint printed in place; snap hooks at least 1.2 mm thick in PLA |
| S | Sovol, *FDM 3D printing tolerances and clearances*, <https://www.sovol3d.com/blogs/news/fdm-3d-printing-tolerances-clearances-how-to-design-parts-that-fit> | about 0.3 to 0.4 mm for moving pieces |
| K | Core77, *How to design snap fit components*, <https://www.core77.com/posts/65318/How-to-Design-Snap-Fit-Components> | 0.4 mm for sliding fits and pivots, 0.3 mm for a close snap fit; half the strain for an arm that bends across the layers |
| F | Fictiv, *How to design snap fit components*, <https://www.fictiv.com/articles/how-to-design-snap-fit-components> | the same, and the strain of an arm from its thickness, its length and how far it bends |
| E | Core Electronics, *Designing FDM 3D printed parts for manufacture*, <https://core-electronics.com.au/guides/designing-fdm-printed-parts-for-manufacture/> | supports beyond 45 degrees |
| L | Stanford lab64, *FDM rules of thumb*, <https://lab64.stanford.edu/hiddenoutdated-items/fdm-rules-of-thumb> | supports beyond 45 degrees from the vertical |
| A1 | UltiMaker PLA, technical data sheet 5.00, <https://um-support-files.ultimaker.com/materials/2.85mm/tds/PLA/Ultimaker-PLA-TDS-v5.00.pdf> | PLA pulled across its layers (Z) breaks at 2.0 ± 0.2 % |
| A2 | PolyLite PLA, technical data sheet, <https://wiki.polymaker.com/polymaker-products/more-about-our-products/documents/technical-data-sheets/pla/polylite-tm-pla.md> | the same, 1.8 ± 0.1 % |
| G1 | UltiMaker PETG, technical data sheet 1.00, <https://um-support-files.ultimaker.com/materials/2.85mm/tds/PETG/Ultimaker-PETG-TDS-v1.00.pdf> | PETG pulled across its layers breaks at 1.8 ± 0.8 % |
| G2 | PolyLite PETG, technical data sheet 5.2, <https://cdn.shopify.com/s/files/1/0789/2979/files/PolyLite_PETG_TDS_V5.2.pdf> | the same, 1.3 ± 0.2 % |

The hinge:

| Value | mm | From |
|---|---|---|
| Clearance round the pin and between knuckles, the option *Hinge clearance* | 0.4 (0.3 to 0.5) | the upper end of Q and S, K's value for pivots |
| Least wall round the pin's hole | 1.2 | Q's snap hook, three lines of 0.4 mm |
| Knuckle's radius | 3.5 | our own: the smallest, to 0.5 mm, that leaves that wall and a pin of at least 2 mm |
| Pin | 2.4 across | what the knuckle, the wall and the clearance leave, down to 0.05 mm of its radius; by formula, so that a larger clearance makes a thinner pin |
| Knuckles | two for each cell of the width on the bin, one more on the lid, 8 to 9.8 long | our own: the least room at one cell, where they are 8 mm long as the lid's at both sides |
| Opens to | 110 degrees, 20 past upright | our own: the lid's weight then lies behind the hinge, and it stays open. A corner of the lid's knuckles meets the bin 2 degrees farther on, so that it is stopped, not strained |

The latch, an arm of the front wall that stands on its root and bends inward:

| Value | mm | From |
|---|---|---|
| Thickness of the arm | 1.2 | Q's least for a snap hook |
| Width | 12 | our own: a thumb's, at a cell of 41.5 |
| Overlap of the catch over the lid's bar | 0.9 | our own: two lines of 0.4 mm and a little |
| Pushed in to let go | 1.1, stopped at 1.2 | the overlap and 0.2; a wall 1.2 mm thick behind it stops the thumb |
| Between the latch and the lid's bar | 0.3 before it, 0.2 under it | K's close fit; under it the lid's own gap over the rim, so that it does not rattle |
| Beside the latch | 0.5 | our own: wider than Q's, so that it never prints stuck |
| Length of the arm | up to 20 under the rim | our own, down to the floor of a low bin |
| Number | one, two from four cells of width | our own, as the carry case's |

**The arm's strain.** The arm bends across its layers, as the bin is printed
on its feet. A thumb pushes at a distance *a* from the root of an arm of the
length *L* and the thickness *t*; the catch at its end moves by *d*. The
strain at the root is 3 *t d* / (*a* (3 *L* - *a*)), F's formula with the
push and the catch at two places. With *d* as 1.2 mm, all that the wall
behind leaves, it is:

| Row | Strain |
|---|---|
| `1x1x4`, `2x1x4 Label` | 0.83 % |
| the rows of 6 units, and every higher bin | 0.70 % |
| the lowest bins that the rule *The latch needs height* lets through | up to 1.0 % |

The limit is 1.0 % for PLA and PETG alike: the least value of G1's sheet, less
its scatter (1.8 - 0.8), which is under G2's (1.3 - 0.2 = 1.1), A2's (1.7) and
A1's (1.8), and about half of the PLA's, as K and F ask for an arm that bends
across the layers. For PETG, whose sheets differ the most, it is the least
value measured and not half of it. The closed latch is not bent.

Other values of our own: a lid 3.2 mm thick, 0.2 mm over the rim (one layer);
the label's place 13 mm deep, for a 12 mm label tape, and 0.6 mm sunk (three
layers).

**How it is printed.** On its feet with the lid upright: the only position in
which neither the bin nor the lid needs supports (E, L). Laid open the lid
would hang behind the bin, over nothing. Every face of the lid that looks to
its back edge is therefore on a slant a hair steeper than 45 degrees: the
back corners, the pin and its hole (both pointed), the rim, the latch's bar
and the knuckles, on whose two edges, 0.4 mm over the bin, the lid starts.
Only the pin between two knuckles, the lid's edge between them and the latch's
bar go across a gap: bridges of 13 mm at the most.

- **A bin that stands closed in a design is printed closed.** MitCad sends the
  components as they stand and says nothing of it; the lid then lies 0.2 mm
  over the rim and sticks to it. The description, the help of *Shown* and the
  user guide say to choose *For Printing*.
- Its print bed is a direction (the design's down), not a face, so that it
  holds with every base; the lid has none of its own, so that both go as one
  piece when the whole component is picked. Picked as two bodies they would be
  sent apart, and an STL has a file for each: use 3MF.

No third-party Gridfinity models are in this repository or in the library.

## The scripts

`gridfinity-bin.json`, `gridfinity-baseplate.json`, `gridfinity-drawer.json`,
`gridfinity-case.json` and `gridfinity-lidded-bin.json` are written by `generate.py` (`python3 tools/libraries/gridfinity/generate.py
tools/libraries/gridfinity`); edit the generator, not the scripts.
