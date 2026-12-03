<!-- SPDX-License-Identifier: MIT -->
# Sources of the Gridfinity designs

Gridfinity is an open modular storage system by Zack Freedman. MitCad's
Gridfinity Bin, Gridfinity Baseplate, Gridfinity Drawer Baseplate and
Gridfinity Carry Case are MitCad's own designs, built from ordinary features (lofts, extrusions,
patterns, a table pattern) of their parameters, options, rules and rows,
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

No third-party Gridfinity models are in this repository or in the library.

## The scripts

`gridfinity-bin.json`, `gridfinity-baseplate.json`, `gridfinity-drawer.json`
and `gridfinity-case.json` are written by `generate.py` (`python3 tools/libraries/gridfinity/generate.py
tools/libraries/gridfinity`); edit the generator, not the scripts.
