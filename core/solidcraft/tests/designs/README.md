# Test designs of the `.solidcraft` import

Small SolidCraft designs written by hand for the reader's and the import's
tests (mitcad#450). None was saved by SolidCraft and none is a third-party
model; SolidCraft itself is not built or run for them. Each follows the
file format as SolidCraft's source defines it (`crates/doc/src/document.rs`,
`format.rs`, `crates/sketch/src/model.rs`, at the commit named in
`third_party/solidcraft/README.md`), and the values the tests expect
(timeline, parameters, constraint counts, body count, volume, bounding box)
are worked out from those definitions by hand, as the comments of the tests
show. The files are named `*.solidcraft.json`: plain JSON designs, which
SolidCraft reads as it reads `.solidcraft` files.

Real designs are never committed; the corpus tests read them from the
folders of `MITCAD_SOLIDCRAFT_CORPUS` (a path list, like `PATH`).

| File | What it holds |
|---|---|
| `box-fillet-hole.solidcraft.json` | Format 27: user parameters, a dimensioned rectangle, an extrude by a parameter, a fillet picked by a point on its edge, a circle cut through |
| `motion-links.solidcraft.json` | Format 27: six components placed by occurrences, five joints and three motion links between them: a rack and pinion sized by the pinion's picked round face, a gear pair, a cam on a sketch's circle with a knife follower (mitcad#466) |
| `emboss.solidcraft.json` | Format 27: a rectangle wrapped onto a rod's side and raised, another sunk (deboss), a square raised from the sketch plane on its end (mitcad#458) |
| `equation-curves.solidcraft.json` | Format 57 (mitcad#2237): three equation curves of format 44 on their fit splines: an explicit parabola `y = x^2/a` by a unitless parameter, a closed parametric circle by a length parameter on a periodic spline, and a construction curve whose variable is a length (`variable_unit` `range`, its points on its formulas), which keeps its formulas with the variable a length (mitcad#2264). No expected values: the import's unit test checks the records |
| `format-1.solidcraft.json` | Format 1: bare body colours, an unflipped joint, a component without an occurrence, the old XZ plane, a fillet's stored edge name; exercises every upgrade step that rewrites a design |
| `fillet-sweep-pattern-options.solidcraft.json` | Format 27 (mitcad#464): a fillet whose radius is a cubic B-spline along its edge, a sweep with an end scale given by a user parameter, a sweep between two guide rails, a body patterned along a chain of two sketch lines turning with it |
| `sweep-rail-plane.solidcraft.json` | Format 27 (mitcad#469): a circle swept along a line guided by an arc that bulges away from it, the rail's point where it crosses the plane square to the path |
| `sheet-contour-perforate.solidcraft.json` | Format 27: a sheet rule, a contour flange along two sketch lines by a parameter width, a square perforation field over it (mitcad#461) |
| `sheet-convert.solidcraft.json` | Format 27: a plate and an extruded L of thin walls converted to sheet metal, without and with a bend edge, their thickness taken from the bodies (mitcad#461) |
| `thin-extrude.solidcraft.json` | Format 27: thin extrudes along an open chain of lines (outside), an arc (centred) and a closed outline of lines (two sides), mitcad#463 |
| `bounding-solid.solidcraft.json` | Format 27: two boxes and three bounding solids: around both by a margin parameter, around one without a margin and without a body name, and around every body (mitcad#460) |
| `boundary-fill.solidcraft.json` | Format 27: two overlapping cubes, the cell in both as a new body and the cells in each alone as new bodies with the tools removed; a bar crossed by a wall, the bar's cell outside the wall (two blocks) cut from a plate, the feature's participants, with the tools removed (mitcad#457) |
| `mesh-convert.solidcraft.json` | Format 27: a mesh import of a plate with a 16-cornered round hole, converted to planes and a cylinder within the tolerance parameter `tol` (mitcad#462); `mesh-convert.tol005.expected.json` the same with `tol` 0.05 mm, the hole staying planes |
| `patch-stitch-thicken.solidcraft.json` | Format 27: five sketch squares patched into surfaces and stitched into an open box, its opening patched by edge picks and stitched on into a solid; a sheet thickened to one side, symmetrically and joined to a body by a negative thickness (mitcad#456) |
| `surface-sweeps.solidcraft.json` | Format 27: a surface extrude of a rectangle profile and an open L of sketch lines by a parameter, a surface revolve of a line a full turn about Z, a surface sweep of a line along a sketch line, a ruled surface loft between two lines (mitcad#455) |
| `surface-offset-ruled-extend.solidcraft.json` | Format 27: a box's top face offset into a surface by a parameter, a ruled strip continuing the top past its four edges (mitred), surface walls extended past their free top edges by the parameter (mitcad#455) |
| `surface-trim-unstitch.solidcraft.json` | Format 27: a box's top unstitched into a surface of its own, surface walls trimmed by a plane at a parameter height keeping their upper half and turned inside out, a plate's top face untrimmed into a surface without its hole (mitcad#455) |
| `plastic.solidcraft.json` | Format 27: a shelled case with a groove along its rim's outer edge (its clearance from the rule assigned to the body, a design rule of its own with `Thickness` in its expressions) and a lip inside; a plate with a boss (ribs, a hole), a round rest taking the active library rule's draft and a snap fit (mitcad#459) |
| `body-transfer.solidcraft.json` | Format 27: two components, one turned; a root body transferred into a component and joined there, a component's body transferred into the root and moved there (mitcad#465) |
| `surface-blend-boundary.solidcraft.json` | Format 27: two sets of surface walls 5 apart blended along a side (G1 and G2), a square of sketch lines filled as a boundary loop and spanned as a network two by two, the network faired, a wall matched to the bottom edge of a longer strip (mitcad#455) |
| `format-28-released.solidcraft.json` | Format 28 as released (no `format_pending`): a rectangle extruded on two sides with `direction: negative`, which a released format 28 already has and keeps (mitcad#1331) |
| `format-50-holes-threads.solidcraft.json` | Format 50 (mitcad#1331): a plate with a tapped hole (a cosmetic left-hand thread over part of the wall) patterned about an origin given by a parameter, the pattern's seed named by its feature id; a counterbored hole with a drill point; a joined pin with a cosmetic left-hand two-start thread started from its top end |
| `format-50-sheet-flange.solidcraft.json` | Format 50 (mitcad#1331): a sheet with an edge flange at `material_outside`, its height measured from the inner virtual sharp |
| `format-57-holes-threads-revolve.solidcraft.json` | Format 57 (mitcad#1994): a rectangle extruded on two sides with entered distances -2 and 6 (format 51's sides: from 6 to 2 below the sketch), two pins joined on it and threaded by one cosmetic thread feature on both faces (`additional_faces`, `target_bodies`), a tapped hole with a thread class, a counterbored hole; a ring revolved about a fixed axis whose origin is a parameter, a collar revolved about a line of another sketch, a cube placed by its center |
| `format-63-hem-slanted-fillet-bounding.solidcraft.json` | Format 63, SolidCraft 0.45.0's (mitcad#2153): a sheet under a rule with a `hem_gap` and a material, a hem with a gap of its own and one taking the rule's; a block with its top back edge bevelled and a peg extruded From Object on the slanted bevel; a cube whose two top edges are rounded at radii of their own (`edge_radii`); a bounding solid with a margin for each side, and one whose six margins are the same. No expected values: the reader's and the import's unit tests check what it reads and maps |
| `format-64-newer.solidcraft.json` | Format 64, newer than the import's (mitcad#1994): a block by a parameter, a feature of a kind the import does not know, a lid after it; a section and a parameter the reader cannot read |
| `frame-members.solidcraft.json` | Format 58 (mitcad#2157): a round tube along two 3D lines that meet (a pipe each), a rectangular tube without radii turned 30 degrees along a 3D line whose length is a parameter's dimension (`frame-members.rail150.expected.json`: that parameter changed), a sketch's square with a hole mirrored up a vertical 3D line, a bar with its top middle on a sketch line |
| `frame-end-caps.solidcraft.json` | Format 58 (mitcad#2243): a round tube along a 3D line capped outward at its end (a disc past the end), a bar along a sketch line capped inward with its corners chamfered (the bar cut back by the plate's thickness) |
| `join-to-body-apart.solidcraft.json` | Format 39 (mitcad#1603): a cube and two squares sketched above it, each extruded with Join down to the cube's top, which a design before format 40 keeps apart: one without targets, one with the cube as its only target; each comes in as a body of its own |
| `cell-grid.solidcraft.json` | Format 57 (mitcad#2238): a 100 x 60 plate extruded from a rectangle and a cell grid of whole hexagons (size a user parameter, web 2) cut 4 deep into it from the same rectangle |
| `format-50-cone.solidcraft.json` | Format 50 (mitcad#2239): a full cone on XY, a frustum along X sized by the parameter `r` with a negative height, a block and a frustum cut into it from its top face along -Z |
| `conic.solidcraft.json` | Format 27 (mitcad#2236): a line and a conic of Rho 0.7 between the same two points, its shoulder above the line's middle, extruded 5 mm. No expected values: the import's unit test checks the conic and its Rho |
| `format-74-primitive-participants.solidcraft.json` | Format 74, newer than the import's (mitcad#2875): two blocks apart (Base, and Lid by the parameter `lid_t`); a box cut naming Base and a cylinder cut naming Lid through both, a box join naming Lid overlapping both; a sketch on the Lid's top whose only curves are a text's outlines (a square letter with a square counter), cut 1 into the Lid with every profile, which leaves the counter standing |
