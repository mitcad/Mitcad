# 3D printing

The model API reference of print profiles, print plates, filaments, support and print regions and print checks. [README.md](README.md) lists every topic file.

## Support Regions: support_regions

A `support_regions` feature marks areas of a solid or mesh body as
**support enforcers** (the slicer adds supports there whatever its
overhang angle) or **support blockers** (it adds none there), written by
the 3MF export for a slicer as that slicer's per-triangle support
painting. The feature changes no geometry: the body stays as it is, a
solid stays a solid. Code: `core/model/src/features/support_regions.rs`
(the feature), `core/model-leaves/src/mesh_tools/support_marks.rs` (the marks
on a mesh's triangles, the outlines), `core/model/src/exchange/support_marks.rs`
(the export), `core/3mf/src/paint.rs` (the slicers' format); the panel in
[app/COMMANDS.md](../../../../app/COMMANDS.md) "Support Regions".

```json
{"cmd": "add_feature", "def": {"type": "support_regions", "body": "F2.b0",
  "regions": [
    {"state": "enforcer", "profiles": [{"sketch": "F30", "region": "r{c1}"}]},
    {"state": "enforcer", "faces": ["F5:split(...)#1"]},
    {"state": "blocker", "faces": ["F2:start(r{...})"]}]}}
```

| Field | Value |
|---|---|
| `body` | a solid or mesh body |
| `regions` | 1 to 100 regions, in order; a later region overrides an earlier one where they overlap |
| `regions[].state` | `enforcer` or `blocker` |
| `regions[].faces` | whole faces of the body by their names (they follow the design's changes as other features' faces do) |
| `regions[].profiles` | sketch profiles (`{"sketch", "region"}`, of a sketch of the body's own component; `r{t<n>}` a whole text's letters) projected along the sketch's normal onto the body |

A region needs faces, profiles or both; with both it takes what its
profiles cover of its faces (a sketch profile projected onto a face). A
profile covers the triangles of the body whose middles
lie inside it seen along the sketch's normal and that the sketch's plane
sees through it: nothing of the body lies between such a triangle and the
plane. That is the side of the body facing the plane when the plane lies
outside it (a circle sketched on or below the downward face of a part
printed upright marks that face's area under it, not the faces above it),
and the surfaces on both sides when the plane passes through the body. A
triangle on the plane is seen, and hides those behind it; one standing
across the plane is not seen.

**The build** meshes a solid as the 3MF export's Medium refinement does
(a mesh body's triangles as stored), finds the faces by their names (a
face renamed by a change is found as other features find it) and the
profiles in their sketches, and marks the triangles. It refuses in words
(the feature fails, the body as it was): a face that is not on the body
("the body has no such face", or why it is gone: "a face no longer exists
after Fillet2"), a profile that meets none of the body ("Region 1: a
sketch profile it marks meets none of the body where its sketch's plane
sees the body through it"; with faces, "none of its faces"), a region
that takes nothing, a body that is neither a solid nor a mesh body. The
definition itself is refused when it has no region, a region without
picks, or a profile of another component's sketch. The feature informs
"Marked 2 regions of the body for the slicer's supports".

**Shown in the view.** The build keeps the outlines of the marked areas
(each state's apart, the borders between a marked triangle and one not
marked alike) as the feature's inputs: `feature_inputs` answers them as
`edges` (polylines in the body's component's coordinates), which the
view draws while the feature is selected or hovered on the timeline
([Feature inputs](core.md#feature-inputs)). A preview of the
feature answers them as `support_outlines` (the same polylines; only for
a Support Regions feature), which its panel draws while it is open.

**The 3MF export** (`export` with `format` `3mf` and a `dialect`) meshes
each body as it does without marks (with each triangle's face, as for
faces coloured on their own) and marks that mesh's triangles by the
body's Support Regions features that are built and before the timeline
marker, in timeline order (a suppressed or rolled-back feature marks
nothing): the faces found by their names on the body as exported, the
profiles from their sketches as built. Each marked triangle is written
whole in its state:

| `dialect` | Attribute of the `<triangle>` | Enforcer | Blocker |
|---|---|---|---|
| `bambu_studio`, `orcaslicer`, `qidi_studio` | `paint_supports` | `4` | `8` |
| `prusaslicer` | `slic3rpe:custom_supports` (the model declares `xmlns:slic3rpe="http://schemas.slic3r.org/3mf/2017/06"`) | `4` | `8` |

A 3MF without a dialect, the `cura` dialect (Cura has no such painting),
OBJ and STL get no support marks; a body without marks is written without
them. Colours of faces coloured on their own stay the triangles' base
materials beside the support painting. A pick that is not there at the
export (a face a later feature took away) marks nothing, with the
export's warning "some faces or sketch profiles of support regions are
no longer on their bodies, so the slicer does not get their marks".

**The slicers' format** (`mitcad_3mf::paint`, shared with the colour
painting of faces coloured on their own: `paint_color`,
`slic3rpe:mmu_segmentation`). The value is the slicers' text for a
painted triangle: a stream of
bits for the triangle (2 bits of how many of its sides are split, 0 for
a whole triangle, then for a state below 3 its 2 bits, else `11` and 4
bits of the state less 3), four bits to a hexadecimal digit with the
first bit the lowest, each digit written before those of the bits before
it. A whole enforcer (state 1) is `4`, a blocker (state 2) `8`, filament
3 `0C`, filament 4 `1C` (`whole_triangle`, `whole_triangle_state`).
The states of the support painting are 0 for none, 1 for an enforcer and 2
for a blocker; PrusaSlicer 2.9.2 and Bambu Studio write the value in the
same way. A 3MF mesh carries any such painting as
`Mesh::triangle_paint` (`TrianglePaint`: the attribute and a value per
triangle, empty where it is not painted); `mitcad_3mf::write` writes it on
the painted triangles (refusing a wrong count of values, an attribute
twice, one of the triangle's own attributes or a prefix without its
namespace), `mitcad_3mf::read` and `read_for_import` read back the four
named above.

Tests: `core/model-tests/print/src/support_regions_4406_tests.rs` (a
circle split off a block's face by Split Face marked `enforcer` and
another face `blocker`: the Bambu family's `paint_supports` and
PrusaSlicer's `slic3rpe:custom_supports` on exactly those faces'
triangles, both read back by MitCad's 3MF reader; the body unchanged;
a plain 3MF, Cura, STL and OBJ without marks; the feature suppressed marks
nothing; a profile marks the bottom triangle under it and, its circle
made larger, both after the recompute; the preview's `support_outlines`;
a whole text's letters, followed as the text changes; the refusals),
`core/model-leaves/src/mesh_tools/support_marks.rs` (faces, a
later region, profiles above, below and through a box, a hole, faces
with profiles, the outlines), `core/model/src/features/support_regions.rs`
(the definition's checks and file form), `core/3mf/src/paint.rs` (the
encoding), `core/3mf/src/tests.rs`
(`triangle_paintings_are_written_on_their_triangles_and_read_back`).

## Printable Circle: sketch.printable_circle

`sketch.printable_circle` draws the profile of a hole printed lying down:
a circle with a pointed cap, so that the hole's top needs no support.

```json
{"cmd": "sketch.printable_circle", "sketch": "F1", "center": [0, 0],
 "diameter": 12, "cap_angle": "120 deg"}
```

- Fields: `sketch`; `center`, a point input (an existing point `"p3"` is
  the centre; `[x, y]` makes one, its coordinates may be expressions);
  `diameter` (a value: a number in mm, a parameter's name or an
  expression); `cap_angle` (a value: a number in radians, a text with a
  unit such as `"120 deg"`, a parameter's name or an expression; 90
  degrees when left out); `construction` (bool, default false: the
  outline is construction geometry; the axis is construction either way);
  `rotation` (a value: a number in radians, a text with a
  unit such as `"-90 deg"`, a parameter's name or an expression; left out,
  the tip points along the sketch's +Y): the tip's direction,
  counter-clockwise from the sketch's +Y, so `"90 deg"` points it along
  -X, `"-90 deg"` along +X and `"180 deg"` along -Y. All three points turn
  about the same centre; the cap angle and the diameter stay independent
  of it.
- It makes normal sketch entities that share their points: one major
  circular arc around the centre, counter-clockwise from the left tangent
  point round the bottom to the right one; two lines from the tip, each to
  one end of the arc; and a construction line from the centre to the tip.
  Constraints: each line `tangent` to the arc, the construction line
  `vertical` (the tip along the sketch's +Y). With a `rotation` the
  construction line is held in the chosen direction instead, by one
  constraint as before: `vertical` for 0° and 180°, `horizontal` for 90°
  and 270° (within 1e-9 rad, whole turns either way), and otherwise a
  driving `angle` dimension (`Sketch1 rotation`) from the sketch's y axis
  (made when the sketch lacks it) to the construction line, `reverse_a`
  and `reverse_b` false: the rotation's size within a half turn either
  way, 30° for both `"30 deg"` and `"-30 deg"`; the side of the y axis
  the tip is placed on is kept by the solve, so a new value turns the tip
  on that side. A plain number becomes the angle measured (`"30 deg"`
  stays as typed); a value that names parameters stays a formula of them
  (`tilt` stays `tilt`, `-tilt` becomes `-(-tilt)`, past a half turn
  `360 deg - (…)` or `(…) - 360 deg`), so they still drive the direction.
  The tangent points of two
  tangents from one tip are always mirror images about the line through
  the centre and the tip, so the shape stays symmetric without a
  `symmetric` constraint, which would be redundant.
- Dimensions, both driving, each its own parameter (`Sketch1 diameter`,
  `Sketch1 cap angle`): the arc's `diameter`, and the `angle` between the
  two lines with `reverse_a` and `reverse_b` false, the interior angle at
  the tip. With the centre placed, the shape has 2 degrees of freedom
  left (its position), as a dimensioned circle has.
- Refused in words before anything is added: a diameter that is not more
  than 0 mm (`the diameter must be more than 0 mm, got 0 mm`) and a cap
  angle that is not more than 0° and less than 180° (`the cap angle must
  be more than 0° and less than 180°, got 180°`).
- Result: the sketch edit's answer; `made` the arc, then the line to the
  arc's end (the right one, looking from the centre at the tip) and the
  line to its start (the left one); `dimensions` the diameter's, then the
  cap angle's, then the rotation's angle dimension when it has one. One
  undo step, `Add Printable Circle to Sketch1`, the y axis made for the
  rotation included. A rotation that is no angle (`"12 mm"`, an unknown
  name) is refused before anything is added.
- Code: `SketchEdit::printable_circle` in
  `core/sketch/src/printable_circle.rs`; `PrintableCircle` of
  `SketchCommand` in `core/model-api/src/sketch.rs`. Tests: the crate's
  own (`printable_circle.rs`: the points, the refusals) and
  `core/model-tests/sketch-curves/src/sketch_printable_circle_3791_tests.rs`
  (a Ø12 mm, 120° outline; the angle changed to 90° and the
  diameter changed; parameters, save and reopen; one undo and redo; the
  refusals; construction; an existing centre point; an upright sketch on
  XZ whose tip points up, its profile cutting a horizontal bore; the
  rotations 0°, 90°, -90°, 180° and oblique ones on three sketch planes,
  their holds, changed values, a held centre, a parameter, undo and the
  refusals of a rotation).

## Split for the print bed: split_for_bed

A `split_for_bed` feature cuts a body larger than the printer's bed into
pieces with connectors (`connector`: `pins`, `dovetail` or `none`). Its
fields, defaults, cuts and messages are in
[split-for-bed.md](../../../../docs/split-for-bed.md).

```json
{"type": "split_for_bed", "body": "F2.b0", "plane": "F4", "points": [{"sketch": "F5", "point": "p1"}], "connector": "pins"}
```

- **At a plane.** With `plane` (a plane reference) it cuts the body once
  at that plane, also when the body fits the bed, and puts a connector of
  `connector` at each of `points` (point references, projected onto the
  plane); `flip` turns the connectors' direction, the plane's normal,
  round. A point without material around its connector is left out with a
  warning that marks it (a `point` place), never moved. Fields, defaults
  and messages: [split-for-bed.md, By
  Plane](../../../../docs/split-for-bed.md#by-plane-mitcad3779).
- **The body's print orientation.** The split lays the body on the bed by
  its [print orientation](#a-bodys-print-orientation) before it works out
  the cuts (the automatic ones and a cut at a `plane`), the bed's height
  and the connectors, and turns the pieces back into the body's place. A
  body without one splits as it lies in the design (−Z down). Each piece
  and pin without an orientation of its own takes the body's as a
  direction (a face by its outward normal in the body before the split),
  so the plates and the 3D print export lay them so; the `bodies` query
  lists it, and one set on a piece replaces it. Setting or clearing the
  body's orientation splits again.
- Tests: `core/model-tests/print/src/split_for_bed_tests.rs` (a board
  standing on its end cut by the bed's height, its pieces and pins taking
  its direction down; a top face's pieces with its normal as their direction).

## Print Regions: print_regions

A `print_regions` feature paints areas of a solid or mesh body for
multicolour 3D printing, or splits the body into closed pieces printed on
their own. A feature added with `add_feature`; it makes new mesh bodies
of the body and leaves it as it was, hidden in the same undo step, as the
mesh edits do
([Mesh tools for reverse engineering](import-export.md#mesh-tools-for-reverse-engineering)).

```json
{"cmd": "add_feature", "def": {"type": "print_regions", "body": "F3.b0",
 "regions": [
   {"color": [0.86, 0.16, 0.16], "picks": [
     {"height": {"from": 3, "to": 7}},
     {"angle": {"seed": [5, 5, 10], "angle": 0.35}, "remove": true}]},
   {"color": [0.16, 0.36, 0.86], "picks": [
     {"lasso": {"normal": [0, 0, 1], "points": [[0, 0, 12], [5, 0, 12], [5, 10, 12]]}},
     {"brush": [[10, 5, 5], [10, 6, 5]]}]}],
 "radius": "2 mm", "split": false}}
```

- Fields: `body` (a solid or mesh body; another kind is refused in
  words); `regions`, 1 to 100, each a `color` (sRGB, each part 0 to 1)
  and its `picks` in order; `radius` (a value, mm: the brush strokes'
  radius, needed when a pick is a brush stroke); `split` (bool, default
  false).
- The body's triangles: a mesh body's as stored, a solid's as the 3MF
  export's Medium refinement meshes it (0.03 mm, 15 degrees), their
  shared corners joined.
- A pick is exactly one of: `height` (`from` below `to`, mm along the
  component's Z axis: the triangles whose middles lie between them, the
  mesh first cut at both heights so that the band's borders are flat);
  `angle` (`seed`, a point on the body in the component's coordinates,
  and `angle`, radians, above 0 and at most 180 degrees: the triangles
  reached from the one nearest the seed across edges whose triangles'
  normals differ by at most the angle); `lasso` (as [`mesh_remove`](import-export.md#remove-region-mesh_remove)'s: the
  triangles facing the viewer whose middles lie inside it); `brush`
  (points: the triangles whose middles lie within `radius` of one). With
  `remove: true` its triangles leave the region, else they join it.
- A later region paints over an earlier one where they overlap; the
  triangles no region takes are the rest. Merging two regions is joining
  their picks into one list. A region left with no triangles is refused
  (`Region 2 takes none of the body: pick more of the body for it, or
  remove it`), as are a seed that does not lie on the body and the checks'
  failures (`region 1: each pick is one of a height band, an angle
  growth, a lasso or a brush stroke`, `region 1: a height band's bottom
  must lie below its top`, `a brush stroke needs the brush's radius`).
- Colours (`split` false): one new mesh body, a face per region named
  `<feature>:import(<k + 1>)` for region k, and the rest's face
  `<feature>:import(0)`. Adding or editing the feature gives region k's
  face the appearance `Print color <r> <g> <b>` (its colour's sRGB bytes;
  one of the document of that name and colour is used again, else one is
  made) in the same undo step. The body is made from the body picked
  (`made_from`), whose look the rest shows. Info: `Colored 2 regions of
  the body`.
- Split (`split` true): the body's mesh must be closed. Each region, and
  the rest, is cut along its borders into its connected pieces; each
  border must lie in one plane (within 0.01 mm) and is closed by a flat
  cap, the borders in one plane capped together as a section is (an
  outline with holes), so that neighbouring pieces fit together. Each
  piece must come out closed, enclose a volume and not cross itself. The
  pieces are new closed mesh bodies: body k the first piece of region k
  (with the region's colour's appearance), then the regions' further
  pieces (made from their region's first piece, so that they show its
  colour), then the rest's pieces (made from the body picked). At most
  1000 pieces. Info: `Split the body into 3 closed pieces; the smallest
  holds 300 mm³`. The refusals, in words: `The body's mesh is open …;
  Repair Mesh can close it first`, `A region's border does not lie in one
  plane, so its piece cannot be closed with a flat cut; …`, `A region is
  a flat area with nothing inside it, so it makes no piece to print; …`,
  `A region's border touches itself, …`, `Closing a region's border would
  make a piece that crosses itself, …`.
- An edit sets the colours again: the appearances of the feature's bodies
  and its faces `<feature>:import(…)` are replaced (an appearance set on
  them by hand too), and those of the other mode's bodies taken away.
- Exports: 3MF writes a face's appearance colour on its triangles; a
  print project of the Bambu Studio family or PrusaSlicer (the body with
  a material) also paints them, each colour a filament slot of its own
  ([the slicers' painting](app-and-agents.md#face-colours-as-filament-painting));
  OBJ writes the faces with appearances of
  their own as materials of their own beside the body's, through the
  kernel and, split to the longest edge or on the print bed, as a mesh
  body of a face per colour; an OBJ file read gives the triangles of a
  material other than the body's as faces in their colours (face
  appearances, as STEP's face colours). A body without faces of their
  own colour is written with its own material alone.
- Code: `core/model/src/features/print_regions.rs` (the definition),
  `core/model-leaves/src/mesh_tools/print_regions.rs` (painting and the split),
  `core/model/src/document/print_region_looks.rs` (the appearances),
  `Document::obj_mesh_body` in `core/model/src/exchange.rs` and
  `geometry/io/src/obj.cpp` (OBJ colours).
- Tests: `core/model-leaves/src/mesh_tools/print_regions_tests.rs` (a box and a
  sloped solid: bands, angle growths, lassos, brushes, adding, taking out,
  painting over, merging, splits into closed pieces whose volumes add up,
  the refusals), `core/model/src/features/print_regions_tests.rs` (the
  mock kernel: colours as face appearances, an edit, a split's pieces in
  their colours, a solid meshed at Medium, the refusals),
  `core/model-tests/files-exchange/src/print_regions_3837_tests.rs` (3MF
  written and read back, OBJ face colours, a split's pieces, a body
  without regions unchanged) and `geometry/io/tests/test_io.cpp`
  (`test_obj`: a face of its own colour written to OBJ and read back).

## Slicer keys in print values

A plate's values (`edit_print_plate`'s `values`), a profile's and a
print setting's take MitCad's keys of the print settings. A slicer's own
key for the same setting is refused with the key to
write instead, from the key map's dialect keys (`core/print-keys`): with
`values: {"wall_generator": "arachne"}` the refusal says that
`wall_generator` is the Bambu Studio, OrcaSlicer and QIDI Studio key of
`perimeter_generator` (Wall generator), with the value in MitCad's form
where it converts (`"arachne"`). A slicer key that means different
settings in different slicers (`support_angle`: the support pattern's
angle in the Bambu Studio family, the support threshold in UltiMaker Cura)
names every candidate and picks none. A key of another set names that set.
A key that is no slicer's either is refused as an unknown key. Nothing is
stored under a slicer's key and no key is guessed: the value is written
again with the MitCad key. The [key map](#print-settings-key-map) lists
every key with each slicer's key.

## Printable bearings

A `printable_bearing` feature
(`core/model/src/features/printable_bearing.rs` the definition, its
section, placement and checks, `bearing_sizes.rs` the standard sizes,
`api/bearings.rs` the queries and the parts list's purchased rows) makes
a deep groove bearing that a 3D printer prints in one piece: an inner
race, an outer race and the rolling elements, each a body of its own,
with clearances between them so that nothing touches; or a variant that
takes bought 6 mm airsoft balls in a snap-in cage. It is a bearing to
print, not a bought one (bought bearings are library parts). The
application's Bearing panel makes them
([app/COMMANDS.md](../../../../app/COMMANDS-2.md#notes-on-particular-commands)).
Tests: `features::printable_bearing_tests`, `tools/cli/tests/bearings.json`
(`cli.bearings`).

```json
{"type": "printable_bearing", "element": "dumbbell", "size": "608", "plane": "xy", "center": [0, 0],
 "radial_clearance": 0.4, "axial_clearance": 0.4, "element_gap": 0.6, "chamfer": 0.4, "min_wall": 1.2,
 "operation": "new_component"}
{"type": "printable_bearing", "element": "airsoft", "bore": 15, "outside_diameter": 35, "width": 11,
 "flange": {"diameter": 39, "thickness": 1.5}, "plane": "xy", "operation": "new_body"}
{"type": "printable_bearing", "size": "608", "groove": {"body": "F6.b0", "face": "F8:side(c1)"},
 "offset": 2, "operation": "new_body"}
{"type": "printable_bearing", "seat": {"shaft": {"body": "F11.b0", "edge": "E{F11:end(r{c1})|F11:side(c1)}"},
 "offset": 5}, "fit_clearance": 0.5}
```

| Field | Value |
|---|---|
| `element` | `dumbbell` (the default): a waisted roller touching each raceway on two flanks, centring itself; `roller`: a cylinder with chamfered ends, line contact; `ball`: a printed ball (with conical caps, see below); `airsoft`: bought airsoft balls in a printed snap-in cage |
| `size` | a standard size: `60x`/`60xx`, `62x`/`62xx`, `63x`/`63xx`, `68x`/`68xx`, `69x`/`69xx`, `160xx`, `MR..` (miniature), `R..` (inch), `F..` and `MF..` (flanged; their flange comes with them). Case and spaces do not matter. Not with `bore`, `outside_diameter` and `width` |
| `bore`, `outside_diameter`, `width` | custom dimensions (mm), without `size` |
| `flange` | `diameter`, `thickness`: a flange on the outer race at the face on the plane (an F size's own without it) |
| `element_diameter` | the elements' largest diameter (an airsoft ball's, 5.95 mm without it); without it the largest that leaves the races made walls of `min_wall`, or of a sixth of the section (a quarter of the room with `groove`) when that is more |
| `element_count` | how many elements, at least 3; the most that fit without it |
| `radial_clearance` | the gap across the cylindrical faces between elements and races (0.4 mm) |
| `axial_clearance` | the gap along the axis at the flanks (0.4 mm); a flank's normal gap is `ca sin(a)`, 0.2828 mm at 45 degrees |
| `element_gap` | the least gap between neighbouring elements (0.6 mm; airsoft balls `2 radial_clearance + min_wall`, room for the cage's fingers) |
| `chamfer` | the races' 45-degree chamfers at the bore and the outside (0.4 mm) |
| `min_wall` | the thinnest wall a race, an element's waist or ends and a cage may have (1.2 mm) |
| `flank_angle` | the flanks' angle from the axis, 10 to 80 degrees (45 degrees): their overhang printed with the axis vertical |
| `plane`, `center`, `angle` | where the axis meets its plane (the plane's normal), in the plane's coordinates, the bearing running along the normal from the plane; `angle` turns the elements (element 1 on the plane's x axis without it). Not with `groove` |
| `groove`, `offset` | a cylindrical face of a body (`{"body": ..., "face": ...}`): the raceway is cut into it, the body becoming one race (a bore's body the outer race, a shaft's the inner race), `offset` from the face's low end along its axis (the middle of the face without it); `new_body` only: the bodies stay in the body's component. The groove runs `axial_clearance` past the bearing's faces (at the raceway's radius there), so the elements' ends keep that gap from its end walls where the body goes on past them. With a bore the inner race's `bore` (or a size's) is used, with a shaft the outer race's `outside_diameter` |
| `seat`, `fit_clearance` | on a shaft or in a hole (below): `{"shaft": {"body": ..., "edge": ...}, "offset": 5, "flip": false, "near": [x, y, z], "link": {...}}` as [Seats on shafts](holes-machine-elements.md#seats-on-shafts) takes it; `fit_clearance` (0.5 mm) for the size that fits. Not with `plane` or `groove` |
| `at` | the placement by picked geometry ([The `at` placement](holes-machine-elements.md#the-at-placement)), instead of `plane` and `center` |
| `operation` | `new_component` (the default: the component named after the size, `Bearing 608 (8x22x7)`, or its dimensions, `Bearing 10x30x9`) or `new_body` |

Values are parameters: numbers in mm (radians for angles; `element_count`
unitless) or names and expressions. `element_diameter`, `element_count`
and `element_gap` are automatic only when left out: a 0 is
refused with the reason (`must be greater than zero`, `at least 3`, `below
the 0.2 mm that a printer keeps open`), never taken as automatic; a
design could never store one.

- **The section.** `R` the distance from the axis, `z` along it from the
  face on the plane (the print bed: the bearing prints with its axis
  vertical) to the far face at the width `W`. The elements turn about
  axes parallel to the bearing's on the pitch circle (radius `Rp`); each
  race is bounded by one function `race(z)` of the distance from the
  pitch circle, the inner race at `Rp - race(z)`, the outer at
  `Rp + race(z)`, so the two mirror each other. With `t` the flanks'
  slope (`tan(flank_angle)`), `D` and `r` the elements' largest diameter
  and radius, `cr` and `ca` the clearances:
  - `dumbbell`: from face to face, a V waist `h = min(D/4, 0.8 t W/2)`
    deep in the middle; the races' V ridge reaches into the waist,
    `race(z) = min(r + cr, r - h + t ca + t |z - W/2|)`;
  - `roller`: from face to face, its ends chamfered by `k = min(D/4,
    t W/4)` at the flank angle; the races' lips over the chamfers,
    `race(z) = min(r + cr, r - k + t ca + t z, r - k + t ca + t (W - z))`;
  - `ball`: a sphere centred at `W/2` with conical caps tangent to it at
    the flank angle's latitude, cut by the faces: it stands on the bed and
    overhangs by the flank angle at most; `race(z) = max(cr, min(r + cr,
    r / cos(a) + t ca - t |z - W/2|))`: a flat `cr` from the equator and
    flanks along the caps;
  - `airsoft`: spheres (bought) in the same grooves, the lands `0.55 r`
    from the pitch circle instead of `cr`; the cage a ring above the
    balls to the far face with fingers between them down past their
    equators, its pockets spheres `r + cr` round the balls whose openings
    at the fingers' tips are 0.2 mm narrower than a ball (they snap in).
    The races print in place without balls: the balls go in by hand
    through the crescent with the inner race pushed against the outer
    one, then they are spread out and the cage, printed on its ring,
    snaps in from the far face.

  The races' edges at the bore and the outside have 45-degree chamfers;
  a flange lies on the outer race at the face on the plane.
- **Count.** The most elements that fit round the pitch circle with
  `element_gap` between the widest parts of neighbours; airsoft balls at
  most those that go into the crescent: where the groove bottoms' gap
  `2 (r + cr) - 2 land cos(phi)` holds a ball, an arc of
  `2 (pi - acos(cr / land))`, touching (one more than the arc over the
  angle between touching balls).
- **Checks** (an error, nothing resized): too many elements for the pitch
  circle (or fewer than 3), a wall of a race, an element or the cage
  below `min_wall`, a clearance or gap below 0.2 mm, an element not held
  (it must reach 0.2 mm past the ridge, the lips or the lands), an
  overhang steeper than 45 degrees printed with the axis vertical (a
  flank angle above 45 degrees), a printed ball below 3 mm (it sticks or
  rattles) or one that does not reach the bed (`D >= W sin(a)`), airsoft
  balls that do not fit the section (the walls, the cage's ring above
  them, its width, its fingers), a chamfer not smaller than the walls,
  a flange not larger than the outside or as thick as the width.
- **Faces:** the inner race's `side(c1…)` (its section's lines from the
  bore's lower chamfer round), the outer race's `side(c101…)`, the first
  element's `side(c201…)` and the others' `inst<k>(…)` (copies turned
  about the axis), an airsoft ball's `side0`, the cage's `side(c301…)`,
  the raceway cut into a body `side(c401…)`.
- **Bodies,** in order: the inner race (not with a groove in a shaft),
  the outer race (not with a groove in a bore), the elements from
  element 1 counter-clockwise, the cage.
- **Mount frames:** `bore` (on the axis at the face on the plane, z the
  axis), `face_a` (that face, z out of the bearing), `face_b` (the far
  face, z out of it), taken as `{"mount": "F3:mount(bore)"}` as a
  pulley's ([Mount frames](linked-designs.md#mount-frames)).
- **Printing:** the 3MF export writes the bodies as the parts of one
  object in their places, so a slicer prints the bearing in one piece;
  an STL file holds one body. The airsoft balls are bodies too, to see
  and check the bearing; leave them out of the print.
- **Parts list:** an airsoft bearing's balls are a purchased row of
  `parts_list` after the components' rows: `name` and `designation`
  `Airsoft ball 6 mm` (the bought diameter rounded), `quantity` the balls
  per bearing times the placements of the component they are in (its
  row's quantity; the root's once), `component` that component,
  `purchased` true, `features` the bearings; rows of the same designation
  in one component add up.
- **On a shaft or in a hole** (`seat`, [Seats on
  shafts](holes-machine-elements.md#seats-on-shafts)): a shaft's circular end edge or side face,
  or a hole's rim or wall, followed through its topological name. The
  bearing lies on the plane through the seat's origin normal to its axis
  and runs along the axis into the shaft or the hole: on a shaft
  `seat.offset` is how far from the shaft's end, in a hole how deep (0:
  flush with the face); `seat.flip` measures from the other end. Without
  `size` or custom dimensions the bearing takes the standard size whose
  bore fits the shaft (in a hole: whose outside diameter fits the hole)
  within `fit_clearance` (0.5 mm), the nearest, the table's order among
  sizes as near; none within it is an error (`no standard bearing's bore
  is within 0.5 mm of the 11 mm shaft: choose a size or give custom
  dimensions`). A size given is used as it is. Not with `plane`, `center`,
  `groove` or `offset`. A new component without a size is named `Bearing`
  (the panel gives the size it fitted, so its component is named after
  it).
- **Printed fits:** the Bearing panel offers `bearing_radial_clearance`,
  `bearing_axial_clearance`, `bearing_element_gap` and
  `bearing_fit_clearance` for the clearances ([Printed fit
  parameters](#printed-fit-parameters)).

| Query | Fields | Result |
|---|---|---|
| `bearing_values` | `uid` (a bearing feature) or `def` (a definition as `add_feature` takes it, without `type`; a [printed fit](#printed-fit-parameters) name the design does not have yet is read as its default) | `element`, `designation`, `bore`, `outside_diameter`, `width`, `flange`, `element_diameter`, `element_count`, `max_elements`, `pitch_diameter`, `radial_clearance`, `axial_clearance`, `element_gap`, `chamfer`, `min_wall`, `flank_angle`, `min_gap` (the least normal gap between an element and a race), `inner_wall`, `outer_wall` (null for a body's own race), `element_wall` (an element's thinnest), `hold` (how far an element reaches past its ridge, lips or lands), `max_overhang`, `raceway_depth`; a dumbbell's `waist_diameter`; airsoft `cage` (`ring`, `width`, `pocket_diameter`) and `purchased` (`designation`, `quantity`); with `groove` `groove` (`diameter`, `race`: `outer` or `inner`); with `seat` `seat` (as the `seat_frame` query gives it), `shaft_diameter` (the shaft's or the hole's) and `fits` (the designations within `fit_clearance`, the nearest first); `component_name` with `new_component`; `error` when the values make no printable bearing (then only `element` beside it). It changes nothing in the document |
| `bearing_sizes` | `fit` (`bore` for a shaft, `outside` for a hole) with `diameter` and `clearance` (0.5 mm), or neither; `series` (optional) | `sizes`: `designation`, `series`, `bore`, `outside_diameter`, `width`, `flange` (`diameter`, `thickness`, or null); with `fit` those within `clearance` of `diameter`, the nearest first |

The sizes are our own compilation of the standards' boundary dimensions:
ISO 15 for the metric series (the dimension series 18, 19, 00, 10, 02
and 03 of the deep groove type, and the miniature sizes under their
common MR designations), ISO 8443 for the flanges of the F and MF sizes,
ANSI/ABMA 12.2 for the inch R series (converted at 25.4 mm to the inch);
the widths are the open bearings'.

## Print analysis

Where bodies will print badly and what they will take, before they go to
a slicer: overhangs, walls thinner than the printer makes,
and an estimate of the filament, its mass and its cost. It is an analysis
only: no body, feature, timeline or export changes, and the bed face only
sets the analysis' print direction (no body moves; 3D Print's files stay
as they are). The work is done in Rust (`core/model-leaves/src/print_analysis.rs`,
the queries in `api/print.rs`) on what the kernel already gives: each
body's `Kernel::triangle_mesh_faces` (the 3MF export's mesh, the one a
slicer gets), `Kernel::physical_properties`, and for the walls
`Kernel::wall_measure` (the exact faces).

A print analysis is kept in the document as an [analysis](construction-measure.md#analyses) with
`"type": "print"` (default name `Print1`, `Print2`, …):

```json
{"type": "print", "bodies": ["F2.b0"], "bed_face": null,
 "overhang": {"enabled": true, "angle": 45},
 "thin_wall": {"enabled": true, "minimum": 0.8},
 "estimate": {"enabled": true, "material": null, "line_width": 0.4, "walls": 2,
              "layer_height": 0.2, "top_bottom_layers": 4, "infill": 0.15,
              "filament_diameter": 1.75, "price_per_kg": null}}
```

| Field | Value |
|---|---|
| `bodies` | body uids, at least one: solids and mesh bodies |
| `bed_face` | a planar face of one of the bodies ([face reference](core.md#references-to-geometry)) lying on the bed: its outward normal is the print direction (down). It follows the model by its topological name, as a section's plane does. `null` (the default): the design's −Z is down (or the direction of the one analysed body whose [print orientation](#a-bodys-print-orientation) is a direction) and each body lies on its lowest point |
| `overhang` | `enabled`, `angle` (degrees from the vertical, 0 to 90; 45 by default) |
| `thin_wall` | `enabled`, `minimum` (mm, greater than zero; 0.8 by default, two line widths) |
| `min_gap` | `enabled`, `gap` (mm, greater than zero; `null`, the default: the design's `print_in_place_gap`, else 0.3 mm): [Narrow print-in-place gaps](#narrow-print-in-place-gaps); `{"enabled": true, "gap": null}` by default |
| `estimate` | `enabled`, `material` (a material id or name, [Visibility and display](app-and-agents.md#visibility-and-display) lists them; `null`: each body's own material, PLA for a body without one), `line_width` (mm, 0.4), `walls` (a whole number, 2), `layer_height` (mm, 0.2), `top_bottom_layers` (a whole number, 4), `infill` (a fraction from 0 to 1, 0.15), `filament_diameter` (mm, 1.75), `price_per_kg` (a number in any currency, `null` for no cost) |

Fields left out take these defaults, also inside `overhang`, `thin_wall`
and `estimate`; other fields are refused, in commands and in design files.
`add_analysis` and `edit_analysis` refuse settings out of range, an
unknown material, a body that is not there at the marker and a bed face
that is not a planar face of one of the analysis' bodies. The `analyses`
query gives each print analysis its file form with `down` (the unit print
direction in design coordinates at the marker) or `error` (why a body or
the bed face is not there; the analysis stays and the application shows
it red with the reason). `enabled` is the application's: the queries
below are asked for the parts that are on. The application's panel fills
its Bed face with a body's print bed face when exactly one of the
analysed bodies has a usable one ([Print bed faces](#print-bed-faces));
the analysis keeps its own `bed_face`.

Three queries do the work; the application asks them with a definition's
settings. All take `bodies` (body uids; all bodies at the marker when
empty or left out). A body is analysed where it is shown in the design:
moved by its first shown occurrence (else its first one; a mirroring
placement keeps its triangles facing out), so triangles and points are in
design coordinates.

| Query | Fields | Result |
|---|---|---|
| `print_overhangs` | `bodies`, `down` ([x, y, z], any length) or `bed_face` (a face reference; not both; neither: the one analysed body's [print orientation](#a-bodys-print-orientation) when it is a direction, in design coordinates, else [0, 0, −1]), `angle` (45), `deviation` (mm; the 3MF export's 0.03 when left out) | `down` (unit), `angle`, `bodies`: [{`body`, `name`, `area` (mm²), `overhang_area` (mm²), `share` (0 to 1), `triangles`: [[x, y, z, x, y, z, x, y, z], …]}], `overhang_area`, `area` and `share` of all of them |
| `print_thickness` | `bodies`, `minimum` (0.8), `deviation`, `triangles` (true; false: the summary only), `max_triangles` (at most this many pieces per body) | `minimum`, `bodies`: [{`body`, `name`, `thinnest` (mm, or `null` when no ray met the other side: an open mesh), `at` (the point of the thinnest wall on the surface, or `null`), `to` (the point on its other side), `regions` (connected groups of the thin pieces), `thin_triangles` (how many pieces), `triangles` (where the walls are under the minimum, as above: a thin triangle of the mesh whole, or the thin pieces of one thin only in part; left out with `"triangles": false`), `truncated` (true when `max_triangles` left some out)}], `thinnest`, `at`, `regions`, `thin_triangles` (and `truncated`) of all of them. Over MCP `triangles` is false unless the query gives it |
| `print_estimate` | `bodies`, the `estimate` fields (`enabled` taken and ignored) | `volume`, `area` (mm³, mm²), `shell_volume`, `infill_volume`, `filament_volume` (mm³), `mass` (g), `length` (m of filament), `cost` (or `null` without a price), `material` (its name; the names of several, comma-separated), `material_id` (`null` for several), `density` (g/cm³; of several, the filament's mean), and `bodies`: the same per body with `body` and `name` |

- **Overhangs:** a triangle of the body's mesh whose outward normal is
  within `90° − angle` of straight down (`normal · down > sin(angle)`)
  overhangs; a face exactly at the angle prints. Triangles facing down
  with every corner within the mesh's deviation of the bed lie on the bed
  and do not overhang: the bed is the bed face's plane, or the body's
  lowest point along `down` without one. Curved faces are flagged where
  they are steep, not as a whole.
- **Thin walls:** from sample points on each triangle (its centroid; on a
  triangle longer than 2 mm the centroids of an even subdivision, up to 8
  per edge) a ray along the surface's inward normal to the first
  triangle of the same mesh where it leaves the material (a bounding
  volume hierarchy written in Rust); the triangle's wall is its shortest
  ray. The surface's normal at a sample is interpolated from the normals
  at the triangle's corners: there, the triangles that meet at the vertex
  and face within 40° of the triangle, their area normals added up (a
  triangle's own normal would miss the centre of a curved wall by the
  triangle's tilt); on a plane it is the plane's. A wall under `minimum`
  (by more than 0.000 001 mm) is thin; thin triangles that share a corner,
  and the two sides of one wall, are one region. The rays run on all cores.
- **Measured on the exact faces:** the mesh finds the places; the number is
  the body's own. Between planes, and on a mesh body, the mesh's ray is
  exact. Where a side is curved the ray is off by the mesh's roughness, and
  the kernel measures the wall again (`Kernel::wall_measure`): from the
  point of the exact face nearest to the sample, along that face's normal,
  to where the ray leaves the exact faces. It does so for each sample that
  the mesh cannot tell from `minimum` and for each that may be the
  thinnest; an uneven wall is then followed from its thinnest sample to
  the least distance between its two faces near by. So `thinnest` is the
  wall's own thickness (a tube of radii 20 and 17: 3 mm) whatever the
  `deviation`, `at` and `to` lie on the exact faces, and a wall exactly as
  thick as `minimum` is not marked. A wall that is thinnest on an edge of
  its face (a tapered rib's tip) is read at the sample nearest to it. A
  sample beside its face's boundary measures nothing. If the kernel finds
  no way out of a solid for a ray, the query answers `{"error": …}` and no
  number. The other samples, clearly over or under the minimum, keep the
  mesh's value, which only colours them.
- **Thin pieces:** what is answered and shown is where the
  wall is thin, not the whole triangle. A triangle whose samples are all
  thin is answered whole. A triangle thin at only some of its samples (a
  long triangle of a large planar face that reaches a thin rim) is
  subdivided 4 times more finely than its samples (at most 32 × 32
  pieces, 1024 more rays, the cancel request asked every 256 of them)
  and only the pieces whose centroid's wall is thin are answered; the
  finer samples include the coarse ones, so no wall a coarse sample
  finds is lost. Regions are the connected groups of these pieces: pieces
  that touch at a corner or along an edge, in one triangle or across the
  mesh's vertices and edges, and the two sides of one wall. A thin rim at
  the edge of a large face is then a band along the rim, and two rims
  that the face's triangles span are two regions.
- **Edges are not walls:** next to an edge whose faces meet
  at an acute angle (a split plane through a fillet, the rim of a hole
  through a curved wall), the ray along the normal leaves through the
  neighbouring face at once. A ray is left out when the face it leaves
  through meets its start across an edge of the body within one sample
  distance (2 mm) of the start: the planes of the two triangles meet
  within 2 mm of the sample (and within 8 mm of the exit), and the
  surfaces around the start and the exit, each across its smooth
  neighbours (normals within 40°), share a vertex. The two sides of a
  real thin wall, a fin or a lip, are parallel (within 1°) or do not
  meet there, so such walls are found next to edges too.
- **Estimate:** `volume` and `area` from `physical_properties`; shell =
  area × walls × line width (the top and bottom layers counted in it, at
  most the volume), infill = (volume − shell) × infill, filament = shell +
  infill, mass = filament × density, length = filament / (π × (diameter /
  2)²), cost = mass × price per kilogram. `layer_height` and
  `top_bottom_layers` are kept with the settings and do not enter these
  formulas.
- **Errors:** a body that is not there at the marker, a bed face that does
  not resolve to a planar face, or a mesh or volume the kernel cannot make
  answer `{"error": "..."}` with the reason; settings out of range,
  unknown fields and an unknown material are refused as other queries'
  inputs are.
- **Cancellation:** run inside a model job (`Document::attach_job`, the
  job's `RecomputeMonitor`, [Progress and
  cancellation](core.md#progress-and-cancellation)), `print_overhangs` and
  `print_thickness` check the job between bodies and the rays check it
  every 256 triangles; a canceled one is rejected with `the computation
  was canceled` and keeps nothing. Without a job (`mitcad-cli`) they run
  to the end.
- **Cache:** the meshes and results are kept in memory (the last 8 meshes
  and 32 results) by the body, its shape's version, its placement, the
  mesh tolerance and the settings, so showing an analysis again computes
  nothing; a body that changes is meshed again.

Tests: `print_analysis_tests` (the functions on meshes built in the test:
a box, a bridge, a T, a tilted box, a sphere against the analytic share, a
lying cylinder, a plate, a shelled box, a thin lip at the edge of a plate
and lips at both edges (thin pieces and regions), a uniformly thin plate
shown whole, the estimate of a 20 mm cube),
`api::print_tests` (the definition, the queries on the mock kernel, the
cache, cancellation, no change to bodies and the 3MF file),
`tools/cli/tests/analysis.json` (a box and a sphere on the OCCT kernel),
`cli.wall_thickness_exact` (tubes, a hollow ball, a cone, a bent pipe and a
bore off its middle, each its own wall within 0.000001 mm).

## Print settings key map

MitCad's keys of print settings, in three sets
(`core/print-keys/src/`): `Print Printer` (only what MitCad uses:
`bed_shape`, `bed_exclude_area`, `max_print_height`, `bed_type` (the bed
surface, [Bed surface and nozzle
variants](#bed-surface-and-nozzle-variants)),
`nozzle_diameter`, `filament_slots`, `printer_model`,
`printer_settings_id`), `Print Process`
and `Print Filament`. A key is PrusaSlicer's where PrusaSlicer has the
setting, else Bambu Studio's (else OrcaSlicer's); one that would carry a
vendor's name gets a neutral one. Each has a type, a unit, choices, a
plain name for the interface and, per slicer dialect (`bambu_studio`,
`orcaslicer`, `qidi_studio`, `prusaslicer`, `cura`), the slicer's key
and how a value converts (percentages, ratios written as percentages,
choices by meaning, percentages of another value resolved through their
basis, yes/no, settings split over two keys, Cura's bed by its sizes).
The module documentation names the slicers and the versions known, and
what the Bambu family's loader needs to take a 3MF's settings. A slicer's
own key given where MitCad's is wanted is refused with MitCad's key
([Slicer keys in print values](#slicer-keys-in-print-values)).

**Categories.** Every key has one place in the settings
form, the same in the material editor, the profile editor and Property
Sets: a *category* of its set (a tab) and a *group* in it (a headed
section), and is *advanced* or common. Advanced keys show only with
Advanced on, or when an item sets them. The order of the categories,
of the groups and of the keys in a group is the display order; the keys
come in that order (by set, category and group, common keys first in each
group), so that the application keeps no table of its own.

- Printer: `basic_information` (groups `printable_space`,
  `printer_presets`), `extruder` (`nozzle`).
- Process: `quality` (`layer_height`, `line_width`, `seam`, `precision`,
  `ironing`, `wall_generator`, `order_and_flow`, `bridges_and_overhangs`,
  `travel`), `strength` (`walls`, `top_and_bottom_shells`,
  `sparse_infill`, `infill_details`), `speed` (`first_layer`,
  `other_layers`, `overhangs`, `slow_down_by_height`, `travel_speed`,
  `acceleration`, `jerk`, `smoothing`), `support` (`support`, `raft`,
  `contact_and_interface`, `support_body`, `tree_supports`,
  `support_filament`, `support_ironing`), `others` (`bed_adhesion`,
  `prime_tower`, `filaments`, `interlocking`, `special_modes`,
  `fuzzy_skin`, `gcode_output`, `process_presets`).
- Filament: `filament` (`filament_basics`, `flow`, `nozzle_temperature`,
  `bed_temperature`, `chamber`, `volumetric_speed`, `scarf_seam`,
  `purge` ([Purge volumes](#purge-volumes)), `filament_presets`),
  `cooling` (`part_cooling_fan`,
  `slow_down_for_cooling`, `overhangs_and_bridges`, `auxiliary_fan`,
  `exhaust_fan`), `setting_overrides` (`retraction`,
  `toolchange_retraction`, `override_speed`), `advanced`
  (`filament_change`, `filament_prime_tower`, `loading_and_ramming`,
  `circle_compensation`).

Group ids are unique over the sets; their titles are not (`travel` and
`travel_speed` are both "Travel"). A choice's values are MitCad's (in
commands, files and properties), each with a plain name for the
interface (`inner_outer`, "Inner, then outer").

| Query | Fields | Result |
|---|---|---|
| `print_keys` | `set` (`printer`, `process` or `filament`; all when left out) | `keys` in display order: `key`, `set`, `name`, `kind` (`boolean`, `integer`, `number`, `percent`, `number_or_percent`, `text`, `color`, `choice`, `points`), `unit`, `category`, `group` (ids), `advanced`, `of` (a percentage's basis), `choices` (`{value, name}`), `per_dialect` (the value names a slicer's own preset: one per slicer), for a number (`integer`, `number`, `percent`, `number_or_percent`) `min` and `max` (the widest range the key's slicers take, in its unit, a `number_or_percent` key's for its numbers; each left out where there is no bound: an angle of a direction or a compensation has neither, a length only `min` 0), `dialects`: `{dialect, key, list}` (`list`: one value per filament or extruder), with that dialect's own `min` and `max` where it takes less (Bambu Studio's -1 for "automatic" is out of OrcaSlicer's range of Tree support walls, `min` 0 and `max` 2), for a `number_or_percent` key also `percent` (whether that dialect takes a percentage, a form of its own or the same as MitCad's; Bambu Studio's line widths do not); for `fill_pattern` `full_infill`: `{density, choices, stand_in, dialects}` ([100 % infill](#100--infill-and-its-patterns)); `layout`: per set asked for, `{set, categories}`, each category `{id, title, groups}` and each group `{id, title}`, in display order |

Tests: `print_keys::tests` (the table's consistency and conversions in
both directions between the dialects; every key in a group of its set's
category, no group empty, the rows in display order, every choice named,
the layout as the enums).

## Print profiles

Printer and process profiles, the print settings of components,
occurrences and bodies, the libraries of materials and profiles, and
slicers' files (`core/model-leaves/src/print_profile.rs`,
`document/print_settings.rs`, `print_library.rs`,
`document/print_library.rs`, `print_files/`, `document/print_import.rs`,
`api/print_profiles.rs`).

**Profiles.** The design keeps printer and process profiles: `id`,
`name`, `kind` (`printer` or `process`), `values` (keys of the `Print
Printer` or `Print Process` set of the [key map](#print-settings-key-map)
in their JSON form: numbers in the key's unit, a percentage as its
number, a number or a percentage of another value as `0.45` or `"110%"`,
choices by name, an outline as `[[x, y], ...]`; a key that names a
slicer's own preset, `printer_settings_id`, `print_settings_id`,
`printer_model`, as `{"<slicer id>": "<name>", ...}`), `slicer` (a
slicer's settings the map does not have, by slicer id: its keys as text,
written back only to that slicer), `raw` (a printer's whole block from a
Bambu-family project, by slicer id: not shown, not edited, written back
to that slicer only; the queries list only `raw_slicers`),
`user_presets` (the slicers' user presets it was imported from: not
shown, not edited, not in the queries; see [A user preset's system
preset](#a-user-presets-system-preset)), `based_on`,
`version` and `origin` (as a material's). A printer carries only what
MitCad uses: the bed (`bed_shape`, `bed_exclude_area`), the printable
height, the nozzle, the filament slots, the printer model and the
slicers' preset names; a profile is complete in the design. Values given
as text are read in the key's form (`"15%"` is 15). Values are MitCad's
keys ([Slicer keys in print values](#slicer-keys-in-print-values)).

| Command | Fields | Result |
|---|---|---|
| `create_print_profile` | `kind`, `id` (the name's when left out, `bench-printer`; else `printer1`, `process1`, ...), `name` (`Printer 1`, `Process 1`, then `Printer 2`, ... when left out: one pattern for every kind, never `New …`; a copy `<its source's name> (copy)`, `(copy 2)`, ...; free among the design's and the libraries' names), `values`, `slicer`, `based_on` (a design profile whose fields it starts from, by id, or a library's item `{library, id}`: Duplicate), `version`, `origin`, `project`, `choose` (true: the design, the root, chooses it in the same undo step). With `library` (`user` or `project`) it makes a library item instead, in the [library forms](#print-libraries) (not `version` or `origin`; `kind` needed when not based on a profile) | `id`; undo step `Create Profile Bench printer`. With `library`: `id`, `library`, `version` (1), `path`; the file's undo step. Refused: keys of another set, values not of their key, a name another profile of the kind has |
| `edit_print_profile` | `id`, and what changes: `name`, `values` (a key's `null` removes it), `slicer` (a key's `null` removes it), `version`, `origin`. With `library` it edits the library's item in the [library forms](#print-libraries) (`id` the library's; `kind` when the library has a printer and a process of the id; not `version` or `origin`) | undo step `Edit Printer Bench printer` (`Edit Process ...`) unless nothing changes; the kind and id cannot change. With `library`: `version` (the library's new one; the old one when nothing changed), `path`; one undo step for the file and the design's copies |
| `delete_print_profile` | `id`. With `library` it deletes the library's item in the [library forms](#print-libraries) (`library`, `project`, `id`, and `kind` when the library has a printer and a process of the id) | `owners`: the components, occurrences and bodies that chose it, and choose it no more; undo step `Delete Profile Bench printer`. With `library`: `path` (removed), `kept` (the design's copies that stay, its own unsaved items), `removed` (unused copies taken out); one undo step with the file |

### The Print property sets

On a component (`C0` the root: the design's), an occurrence or a body
([Properties](parameters.md#properties)):

- `Print Printer` and `Print Process` hold the profile chosen there
  (`profile`, of the own type `Print printer profile` or `Print process
  profile`, whose values are the design's profiles of the kind) and
  values set there under MitCad's keys, typed by the key: yes/no,
  integers, lengths in mm (`length`, shown in the design's units), areas
  and volumes, other numbers with their unit as a label (`°C`, `mm/s`,
  percentages `%`), a number or a percentage, text, colours and outlines
  as text, choices as an own type `Print <key>` with the choices as its
  values. `set_property` takes the key and a value of it (its `type` and
  `unit` are the key's); a key of another set, a value not of the key, a
  profile the design has not and a key kept per slicer are refused.
  The queries give each such property its plain `name` too. The profile
  choice is the undo step `Use Printer Bench printer` (`Use Process
  ...`); with `library` (`base`, `user`, `project`) and `project` the
  `profile` value is that library's item, copied in first (or the
  design's copy of it reused) in the same undo step.
- `Print Slicer (<slicer>)` (`Print Slicer (PrusaSlicer)`, or by the
  slicer's id) holds a slicer's own keys as text, written only to it.
- `Print Filament` is the material's (`edit_material`): `set_property`
  refuses it.
- An imported value has the source `3mf` ([Properties](parameters.md#properties):
  `edited` and `source_value` as for the other imports).

**Inheritance.** A body prints with the values of the root, then of the
components down the occurrence path that places it (each occurrence
after its component), then its own: the nearest wins. On a level a value
set there comes before the values of the profile chosen there, so that a
component that chooses a profile prints with that profile whatever the
root set, unless it sets a value itself. A [print plate](#print-plates)
is a level between the design's own values and the components'. The
filament is the body's material's ([Materials](app-and-agents.md#materials)):
its filament values (with the [variant](#a-filaments-variants)
its printer picks), its density as `filament_density` and the colour of
the [appearance](#a-filaments-colour-is-its-appearance) it prints with as
`filament_colour`; its own slicer keys follow those of the levels and
profiles. Without a path a body inherits from its own component and the
root. `property_sets` gives an occurrence only its component's values as
inherited.

`set_property` of `Print Process` answers with `warnings` when a body then
prints 100 % sparse infill in a pattern that does not work at it
([100 % infill](#100--infill-and-its-patterns)).

**A body's own values from the Make tab.** The Make tab's body card adds
and clears a body's own print values with the property commands; there
is no command of its own:

- **Add Print Value…** sets the chosen printer or process key on the
  body at the value the body prints with: `set_property` with the
  body's uid as `owner`, `set` `Print Process` (or `Print Printer`), the
  key and the `value` that `print_settings` gives for the body (its
  `values[].value`, as the profile or the nearer level holds it). One
  undo step, `Set perimeters`. A value typed on the card afterwards is
  another `set_property` (`Set perimeters` again). 100 % infill can bring
  the pattern with it, a second `set_property` before it in the same undo
  step ([100 % infill](#100--infill-and-its-patterns)).
- **Remove** is `remove_property` with the same `owner`, `set` and `key`:
  one undo step, `Remove perimeters`; the body prints with the value it
  inherits (an occurrence's, a component's or the profile's).
- These are the body-level properties of the `Print` property sets:
  `print_settings` gives them `from: property`, `level: body`,
  [`make_differences`](#bodies-that-differ-from-their-component) lists
  their plain names, and the 3MF exports write them as the body's own
  (PrusaSlicer's object `perimeters`, Bambu Studio's part `wall_loops`,
  Cura's `wall_line_count`). Test:
  `a_print_value_added_to_a_body_reaches_the_3mf_export`
  (`core/model-tests/print/src/print_files_tests.rs`, mock kernel).

| Query | Fields | Result |
|---|---|---|
| `print_profiles` | | the design's profiles: their fields (without `raw`), `raw_slicers`, `chosen_by` (the owners that chose each) |
| `print_settings` | `body` (uid or name) with `occurrence` (the path that places it), or `occurrence` (a path), or `component`; the root's when none is given; `plate` (a [print plate](#print-plates)'s id or name: the settings on that plate; left out, a body's or an occurrence's own plate) | `levels` (`owner`, `level`, `name`: nearest first), `plate` (`{id, name}` of the plate it prints on, null without plates), `printer` and `process`: `profile` (`id`, `name`, `owner`, `level`, `owner_name`: the nearest chosen) and `values`, `filament`: `material` (`id`, `name`), `appearance` (the one it prints with: its own, else that of the component whose default material it is made of, else the material's default), `variant` (`{"printer", "nozzle", "label", "match"}`, `label` "Bench X, 0.4 mm nozzle", `match` `exact` or `printer`; null: the base), `variants` (how many the material has) and `values`; each value `key`, `name`, `value`, `text`, `unit`, `from` (`property`: `owner`, `level`, `owner_name`; `profile`: `profile`, `profile_name`, `owner`, `level`, `owner_name`; `material`: `material`, `material_name`; `plate`: `plate`, `level` `plate`, `owner_name`), and `variant` (its label) for a value the variant gives; `slicer`: each slicer key's `slicer`, `key`, `value` and where it comes from |
| `build_volume` | | the root's printer: `printer` (`id`, `name`) or null, `bed` (its outline moved so that its middle is on the origin; null without one), `excluded`, `height`, `shift` (what the bed was moved by), `outside`: the shown bodies (a [reference wing](solid-features.md#wing-structure-ribs-and-spars) only when a plate has it) whose box is beyond the bed's outline or height, below the bed or over an excluded area: `body`, `occurrence` (uids `O1/O4`), `name`, `path_name`, `min`, `max`, `reasons` |

### Print libraries

Materials and profiles come from three libraries, one JSON
item file each (`docs/libraries.md`, "Materials and print profiles"):
the base library (MitCad's parts library `mitcad-parts`, its newest
version fetched on this computer, through the library resolver), the
user's (`print-library` in MitCad's data folder beside `libraries`,
`MITCAD_PRINT_LIBRARY_DIR`) and the project's (`print-library` in the
project's folder, given as `project`). The same kind and id in several:
the nearest wins (project, user, base); the others are listed as
shadowed. The design keeps complete copies of the items it uses, with
their `origin` (`{"library", "id", "version"}`, and `declined`: a library
version the design kept its own values over; an import's `3mf` and the
file's name), so that a library change never changes the design by
itself; a material's appearances (its default and the others of its
list, [A filament's colour is its
appearance](#a-filaments-colour-is-its-appearance)) come with it as design
appearances.

| Command | Fields | Result |
|---|---|---|
| `copy_from_print_library` | `library` (`base`, `user`, `project`; the nearest when left out), `kind` (`material`, `printer`, `process`), `id`, `project` | `id` in the design, `library`, `version`; a copy of the same item is replaced (an update), another of the same id keeps its id and the copy gets `<id>_1`; undo step `Copy Acme PETG from Library` |
| `update_from_print_library` | `kind`, `id` (the design's copy), `project` | `version` taken: the copy's fields become the library item's of its origin, its id stays; undo step `Update Draft from Library` |
| `decline_print_library_update` | `kind`, `id` (the design's copy), `project` | `version` declined ("Keep these"): the copy keeps its fields and its origin remembers the library's version as `declined`, so the change is not offered again until the library changes again; undo step `Keep Draft` |
| `save_to_print_library` | `library` (`user` or `project`), `kind`, `id` (also a built-in material), `project` | `path`, `version`: the next version of the item the copy was last saved as, else a new item (version 1) under the design's id, a free one (`bench-2`) when the library has another item of that id; a name another item of the library has gets a counter (`Bench 2`), which the design's copy takes too; the design's copy then names it as its origin. The file and the copy are one undo step (`Save Bench to Library`): undo takes the file back. The base library is not written |

| Query | Fields | Result |
|---|---|---|
| `print_library` | `project` | `items`: `library`, `kind`, `id`, `name`, `version`, `path`, `shadowed`, `in_design` (the design's copies of it), `item` (its fields; a material's `display_color`); `updates`: the design's copies whose library item was changed elsewhere (see `changed` below: `kind`, `id`, `name`, `library`, `library_id`, `version`, `newer`); `folders`; `problems` (files that could not be read) |

**Items where they live** (`document/library_items.rs`).
The user never handles a copy: choosing an item copies it in, and an
item is edited where it lives. An item has a *place*: `mitcad` (the
built-in materials and the base library; read-only), `user`, `project`,
or `design` (the design's own, in no library: made in the design,
imported, or its library item deleted). The app shows only two states:
built-in (read-only) or the user's own, saved in a library or not yet.

- **One list.** `library_items` gives one row per item of a kind the user
  can choose: the built-in materials the design does not replace (in
  their order, first), the nearest of each library item (shadowed ones
  are left out) and the design's items that are in no library (a design
  copy of a library item that another item shadows keeps that item's
  row), sorted by name. An item and the design's copy of it are one row,
  showing the copy's fields (what the design uses).
- **Made in a library.** `create_material` and `create_print_profile`
  with `library` (`user` or `project`) write a new item file (version 1)
  and change nothing in the design: from `based_on` (an item of the
  design, a built-in material, or a library's item `{library, id}`:
  Duplicate) or empty (a material of 1 g/cm³; a profile needs its
  `kind`). The name is `<name> (copy)` (then `(copy 2)`, ...)
  after the item it is based on, else `Material 1`,
  `Printer 1`, `Process 1` (then `… 2`), free among the
  libraries' and the design's names; the id is the name's (`acme-petg-copy`)
  when not given, free among the libraries' items. A material's
  appearance that is not one of MitCad's goes with it into the file. The
  file is an undo step of its own (`Create Material Material 1`): undo
  removes it. The print managers (`app/COMMANDS.md`) make them in the
  library the user chooses with these
  commands, on the open design's model or, with no design open, on an
  empty design of their own, so that the empty window does not change.
- **Edited in its library.** `edit_material` and `edit_print_profile`
  with `library` read that library's item, apply the change key by key
  on top of its newest version (so an older copy never overwrites newer
  keys) and write it as the next version. The design's copies of it take
  the same change; a copy that had the library's version is then at the
  new one, an older copy stays older. The file and the copies are one
  undo step (`Edit Material Acme PETG`, `Edit Process Draft`): undo and
  redo write the file back too, unless another design saved it in the
  meantime (then it stays as it is). An edit to the values the library's
  newest version has already (another design made them, this one kept its
  own) writes no file and keeps the version; the design's copies that
  differ take it all the same, as an undo step of its own. `version` and
  `origin` are the library's own and refused.
- **Changed elsewhere.** A row's `changed` is true when the library has
  a newer version than the design's copy (another design or a hand
  changed the item), the design did not decline that version, and its
  fields differ from the copy's. The app asks once: the changes are taken
  with `update_from_print_library`, the design's values kept with
  `decline_print_library_update` (asked again only when the library
  changes again). An edit made here keeps a declined change declined.
- **Changed in the design.** The row of a design's copy of a library
  item lists the settings in which the copy differs from that item as it
  is now: `changes`, in the key table's order, each `{"key", "value",
  "library"}` with the copy's and the library's value, null where one of
  them does not set it (`[]`: no differences). The library's current
  item counts, also when the design declined its newer version, so
  `changes` and `changed` are independent of each other. Values are
  compared as the key's values: 2 and 2.0 are the same. Only settings with
  a plain name count (`print_keys`): not a slicer's own keys, a printer's
  or a process's preset names per slicer, or a material's density and
  color. A filament's `filament_settings_id` is compared slicer by slicer,
  each difference an entry with its `slicer`. A row without a library item
  (made in the design, imported into it, its library item deleted) and a
  library's own row by place have no `changes`. To reset settings, give
  `edit_print_profile`'s `values` or `edit_material`'s `filament` their
  `library` values (null clears), all in one command and undo step; for
  `filament_settings_id` give the whole object with that slicer's entry
  replaced. Tests: `library_changes_7111_tests` (`core/model-tests/print`)
  and `library_changes::tests`.
- **Deleted from its library.** `delete_material` and
  `delete_print_profile` with `library` remove the item's file. A design
  copy that bodies or components use (a material) or an owner chose (a
  profile) stays as the design's own unsaved item (its `origin` goes);
  an unused copy goes. The file and the design are one undo step: undo
  brings the file back.
- **Chosen in one step.** `set_body_material`, `set_component_material`
  and `set_property` (the `profile` of `Print Printer` or `Print
  Process`) take `library` (`base`, `user`, `project`) beside the id, and
  `project`: the design's copy of that item is used, else the item is
  copied in, in the same undo step as the choice (named as the choice).
- The base library (`mitcad`) is read-only: a write there is refused.
  These commands and `library_items` read or write folders (class `file
  IO`).
- **Through MCP.** The live server runs `library_items`,
  `print_library`, the library forms above (`library` given as `base`,
  `user` or `project`, `based_on` as a library's item),
  `copy_from_print_library`, `update_from_print_library`,
  `decline_print_library_update` and `save_to_print_library`, and the
  user's list of suppliers' part numbers
  ([My Part Numbers](linked-designs.md#my-part-numbers)) only when the
  user allows it (Preferences › AI Assistants › Agents may use my print
  libraries); otherwise they are refused in words naming that preference.
  It fills in `project` with the open design's own project folder and
  refuses a call whose `project` names another folder (or names one for a
  design outside a project). `slicer_presets`, the print imports into a
  library and the headless server's calls stay refused (`docs/mcp.md`,
  "The print libraries").

The library forms of the material commands (those of the print profiles
are in their rows above):

| Library form | Fields | Result |
|---|---|---|
| `create_material` with `library` | `library` (`user` or `project`), `project`, `based_on` (an id, or `{library, id}`), `id`, `name`, the item's fields; not `version`, `origin` | `id`, `library`, `version` (1), `path`; the file's undo step |
| `edit_material` with `library` | `library`, `project`, `id` (the library's), the fields that change | `version` (the library's new one; the old one when nothing changed), `path`; one undo step for the file and the design's copies |
| `delete_material` with `library` | `library`, `project`, `id` | `path` (removed), `kept` (the design's copies that stay, its own unsaved items), `removed` (unused copies taken out); one undo step with the file |

| Query | Fields | Result |
|---|---|---|
| `library_items` | `kind` (`material`, `printer` or `process`), `project`, `by_place` (see *By place* below) | `items`, each row: `kind`, `id` (where it lives: the library's id, else the design's), `name`, `place` (`mitcad`, `user`, `project`, `design`), `library` (`base`, `user`, `project`; null for a built-in material and the design's own: give its id alone), `read_only` (the `mitcad` place), `in_design` (the design's copy's id, null when it has none; a built-in material's own id), `changed` (the library item was changed elsewhere: see above), `changes` (only with a copy of a library item: the settings in which it differs from that item, see *Changed in the design* above), `chosen` (a profile the design, the root, chose), `item` (its fields: the design copy's when it has one, else the library's; a profile's without `raw`); a material also `class` (`metal`, `plastic`, `fdm_plastic`, `resin`, `other`: `fdm_plastic` for a material with print settings, `filament` values, `slicer` keys or `variants`, whatever it stores; else the material's own; a material that stores no class is `metal` or `resin` when it is a built-in metal or resin or based on one, `plastic` when it is based on a built-in plastic, else `other`), `class_fixed` (true when print settings make it an FDM plastic: the Class cannot change) and `group`, its class's (`metals`, `plastics` (General Plastic), `fdm_plastics` with the filaments, `resins`, `wood`, `other`), `display_color`, `other_names` (only of a material made from a European grade of the bundled dataset, whose `reference` it keeps: the grade's number, older names and American counterpart, by which a search finds it), `appearances` (every appearance it offers, its default first), `bodies` and `components` (that use the design's copy); a library material row also `carried_appearances` (`id`, `name`, `base_color`, `display_color`: the appearances its file carries, so that they are named and coloured before the design has them); a profile also `chosen_by` (the owners that chose the design's copy), the design's chosen one `overrides` (the owners below the root that set values of its set, `{owner, name, keys, values}`); for `printer` and `process` also `print_overrides`, the same owners whatever the design chose (also with Slicer default, when no row is chosen; the export writes their values all the same); a printer row also `bare_name`, `name_nozzle`, `printer_names`, `variant_printer` and `nozzle`, a process row `bare_name`, `for_printer` and `printers` (below); `problems` (library files that could not be read) |

**The parts of a profile's name** (the 3D Print panel's Printer and
Process picker). A printer row of `library_items` also gives
`bare_name`, its name without the nozzle it ends with (`Acme X1 0.4
nozzle` and `Acme X1 (0.4 nozzle)` are `Acme X1`), and `name_nozzle`, the
diameter that nozzle says (null without one; `nozzle` stays the
profile's `nozzle_diameter`); a process row `bare_name`, its name before
its `@` (`0.20mm Standard @Acme X1C` is `0.20mm Standard`), and
`for_printer`, what follows the `@` (null without one). Names without
those parts give themselves as `bare_name`. A printer row's
`variant_printer` and `nozzle` are the printer and nozzle a material's
[variant](#a-filaments-variants) names for it.

**The printers of a process** (the Processes manager's groups by printer
and the process pickers' order, `app/COMMANDS.md`). A
process row of `library_items` also gives `printers`
(`[{"printer", "nozzle"}]`, empty: any printer), by the rule of the
filament presets ([A filament's variants](#a-filaments-variants), Import): the
printers of the process's `compatible_printers` (any slicer's kept text,
a JSON list or `"a";"b"`), else the printer its name's `@` part names
("0.20mm Standard @Bench X 0.6 nozzle" is Bench X with a 0.6 mm nozzle),
else none; each printer named without its nozzle. A printer row also
gives `printer_names`, the names it goes by (its printer model, its name
and its slicers' preset names, each also without the nozzle), which a
process's printers are matched against in any case and spacing. The
import of an installed slicer's presets (`import_slicer_presets`) keeps a
process's or filament's `compatible_printers` as the slicer has it, and
an empty list of a preset's own does not hide the list of the preset it
inherits from. Tests: `process_printers_tests` (`core/model-tests/print`)
and `print_profile::tests`.

**By place** (the Materials, Printers and Processes managers,
`app/COMMANDS.md`). `library_items` with `by_place: true` lists each item
where it lives and nowhere else, the managers' one list model:

- first every item of the kind the design has (`place` `design`, `library`
  null), a copy of a library item too: its `source` names that item
  (`library`, `place`, `id`, `name`) while the library has it, its
  `changed` says that the library item was changed elsewhere, and its
  `changes` lists the settings in which the copy differs from it; `chosen`,
  `chosen_by`, `bodies` and `components` are the design's as above;
- then each library item with its own fields, never its copy's: the
  project's (with `project`), the user's, then MitCad's (the built-in
  materials the design does not replace, in their order, then the base
  library's), each place by name. A shadowed item is listed too, with
  `shadowed: true`. A library row has no `in_design` and is never
  `chosen`; `copy` is the design's copy of it (null without one) and
  `copy_used` whether the design uses that copy.

The answer's `places` lists the places in that order: `design`, `project`
(only with a project), `user` and `mitcad`. Commands name a row as any
other: a library row by `library` and `id`, a design row by its `id`
alone, so that an edit of the design's copy leaves its library item as it
is, and an edit of the library item reaches the design's copies as
described above.

### Import from a slicer

`import_print_profile` reads a slicer's settings, never its geometry:

- a 3MF project: the Bambu Studio family's
  `Metadata/project_settings.config` (the member by the model's
  `Application`: `BambuStudio-`, `OrcaSlicer-`, `QIDIStudio-`; `dialect`
  when the file does not say), PrusaSlicer's `Metadata/Slic3r_PE.config`,
  or Cura's stacks under `Cura/` (the global and extruder stacks' instance
  containers the file carries, the nearest first, and the materials' own
  files for the type, maker, colour and density; values Cura works out
  by formulas are left out);
- a Bambu-family preset (`.json`) or exported bundle (a zip of presets),
  a PrusaSlicer configuration (`.ini`) or config bundle (its `print`,
  `filament` and `printer` sections, `inherits` within the bundle; the
  presets only others inherit from are left out).

Each gives a printer and a process profile (named after the presets) and
a material per filament: named after its preset, its density the
filament's (else the built-in of its type's), `based_on` the built-in of
its type, the rest its filament values. Every filament gets an
appearance, a plastic one in its colour: its
`filament_colour`, else the Bambu family's `default_filament_colour` (a
preset of that family keeps no `filament_colour`: the slicer takes it
from the project), else, when no colour is found anywhere, a neutral
light grey plastic (`#BFBFBF`) named for the material (`<name> color`).
The material's colour is its appearance's: the material
keeps no `filament_colour` of its own, and the export writes the
appearance's colour ([A filament's colour is its
appearance](#a-filaments-colour-is-its-appearance)). A colour with an
alpha (`#RRGGBBAA`, a translucent filament) gives the appearance the
opacity alpha/255 and is written back with it
([Translucent filament colours](#translucent-filament-colours)). A Bambu-family preset
file that `inherits` from
another is read with every value of the chain filled in, as an installed
slicer's presets are (below): from the slicer data folder the file lies
in, else from the installed slicers' system presets (those of the
dialect first); when none has its base, the values it inherits are
reported as left out. The report's `log` has a line per filament,
`Slicer import: <preset> inherits <chain>, color <#RRGGBB|#RRGGBBAA|none>` (the
chain the nearest first, `A > B`, a base not found as `C (missing)`,
`nothing` when it inherits nothing); the application writes them to its
log. Keys the map has become MitCad's values; other keys are
kept per slicer as text in the layer their name tells; a Bambu-family
project's printer block is also kept whole (`raw`) with the preset it
inherits from and the project's filament presets in its order, and so
is a Bambu-family printer preset's (its lists per extruder
and per nozzle variant keep their shape). A preset's bookkeeping is
neither read nor kept (see *A preset's metadata in a project* below).
Per-object settings, plates and height ranges do not target MitCad's
bodies: the report counts them as left out, but for the nozzles a Bambu
Studio plate assigns to its filaments by hand ([Nozzle assignments of
print plates](#nozzle-assignments-of-print-plates)). A user preset keeps
the system preset it is based on and what it sets itself ([A user preset's
system preset](#a-user-presets-system-preset)). The presets of one filament
merge into one material with
[variants](#a-filaments-variants), and a project's
purge table becomes [purge volumes](#purge-volumes) set by hand.

**An installed slicer's presets** (`print_files/installed.rs`,
`document/slicer_presets.rs`). The user
presets of the Bambu-family slicers installed (Bambu Studio, OrcaSlicer,
QIDI Studio), read straight from their data folders, never changed:
`%APPDATA%\<key>` on Windows, `~/Library/Application Support/<key>` on
macOS, `$XDG_CONFIG_HOME/<key>` (else `~/.config/<key>`) on Linux and a
Flatpak's `~/.var/app/<id>/config/<key>`, `<key>` `BambuStudio`,
`OrcaSlicer` or `QIDIStudio`; a slicer is installed when its folder has
`user/`, or `system/` and an app config (below) whose `models` enables a
printer. Its presets are
`user/<account>/{machine,process,filament}/*.json`
(`default` without an account). After them come the slicer's own
presets the user enabled there (`system`), read from
`system/<vendor>/{machine,process,filament}/` as the slicer's app config
`<key>.conf` says: the printers whose model and nozzle are in its
`models` (`{vendor, model, nozzle_diameter}`), the processes for one of
them (`compatible_printers`), and the filaments named in its `filaments`
(with a printer model's `default_materials` when none listed suits one
of its printers) that suit one of them, each kind by name in any case;
only presets meant to be chosen
(`instantiation` not `false`), never the bases, and none without an app
config. A preset's `inherits` is filled in from
the user's own presets of its account and the slicer's `system/` presets
(those of its vendor folder first), up the chain, the nearer value
winning; a base that is missing stays
named and the report says so (as for a preset file). The templates a
preset includes (`include`: a two-extruder printer's
machine G-code, a filament's values per nozzle variant) are filled in
too, found by name as the bases are, each preset of the chain with its
templates under its own values and over its base's, a later template's
over an earlier one's, a template's own templates and base under its
values; templates not found are reported as left out ("the values …
takes from its templates …"), never as a complete import, and templates
that include each other in a loop or nest deeper than 8 are the import's
error. Every key comes
through the chain, the filament's colour and temperatures as much as
the rest. A ticked preset
whose kind and name the target has (`same`) either overrides that item
(`same_name: override`: into a library its next version, as
`edit_print_profile` / `edit_material` with `library`; into the design
the design's item of that name; a filament's appearance with it) or comes in as a copy under the next
free name (`copy`, the default: `Fine 2`, `Fine 3`, ...); two of one name
in one import make the second a copy. New items get ids no library has
for their kind, version 1. Into the design the whole import is one undo
step `Import Presets of Bambu Studio`, the overrides with it; it chooses
nothing.

**Reviewed updates of a library's filaments.** `slicer_presets` with
`into: "user"` and `review_updates: true` gives each matching filament
preset an `update`: it names the destination material and lists its
variants with current and incoming settings in My library and any active
design copies. Passed as the preset's `review` with `same_name:
"update_print_settings"` to `import_slicer_presets` (the `printers`
filter chooses the variants), it updates those materials: an outdated
review is refused, the changed materials come back in `updated`, and
appearances, physical properties, other variants and settings absent from
the incoming preset stay. The library and the active design share one
undo step; an update with no differences leaves both untouched.

| Command | Fields | Result |
|---|---|---|
| `import_print_profile` | `path`, `dialect`, `into` (`design` the default, `user`, `project`), `project`, `choose` (into the design: the root chooses the printer and process read; true by default) | into the design (one undo step `Import Print Settings plate.3mf`): `printers`, `processes` (`id`, `name`), `materials` (`id`, `name`: a name the design already holds is numbered, `PLA (2)`, `PLA (3)`, ...; `colour`: its appearance's `#RRGGBB`, or `#RRGGBBAA` for one kept with its alpha; `source`: the file it came from), `chosen`, `nozzle_assignments` (a project whose plates assign nozzles by hand: [Nozzle assignments of print plates](#nozzle-assignments-of-print-plates)); into a library: `items` (`kind`, `id`, `name`, `version`, `path`); both `dialect` and `report`: `mapped`, `mapped_keys`, `kept`, `kept_keys`, `left_out`, `problems`, `log` |
| `import_slicer_presets` | `dialect` (`bambu_studio`, `orcaslicer`, `qidi_studio`), `folder` (the slicer's data folder, `slicer_presets`' `folder`), `presets` (`[{path, same_name, review}]`, `same_name` `copy`, `override` or `update_print_settings` with its `review`; may be empty with `merge_separate`), `into` (`design` the default, `user`, `project`), `project`, `printers` (`[{"printer", "nozzle"}]`, a nozzle null or left out for any: only the presets and variants of those printers and nozzles come in, a preset for any printer always; all when left out), `merge_separate` (merge the target's [materials kept apart](#a-filaments-variants) first, in the same undo step) | as `import_print_profile`'s (into the design `printers`, `processes`, `materials`, each `id` and `name`; into a library `items`), the overridden items among them, with `overridden` (`kind`, `id`, `name`; in a library `version`, `path`), `copied` (`kind`, `name`, `from`: the preset's name), `updated` (with `update_print_settings`), `merged` (`[{"id", "name", "from"}]`, `from` the ids merged; with `merge_separate`), `dialect`, `into`, `report` |

A 3MF project's settings into the design, and a filament preset of an
installed slicer, its path as the `slicer_presets` query lists it, for
one printer and nozzle:

```json
{"cmd": "import_print_profile", "path": "plates/plate.3mf", "into": "design"}
{"cmd": "import_slicer_presets", "dialect": "orcaslicer", "folder": "/slicer/data", "presets": [{"path": "/slicer/data/user/default/filament/Shop PLA.json", "same_name": "copy"}], "printers": [{"printer": "Bench X", "nozzle": 0.4}]}
```

| Query | Fields | Result |
|---|---|---|
| `slicer_presets` | `into` (`design` the default, `user`, `project`), `project`, `folders` (`[{dialect, path}]`: data folders to read instead of the installed slicers', for tests), `review_updates` (with `into: "user"`: each matching filament preset's `update`, above) | `slicers`: `dialect`, `name` (`Bambu Studio`), `folder`, `flatpak`, `printers` (those of its filament presets, in their order), `presets` (the user's, then the enabled system ones): `kind` (`printer`, `process`, `material` for a filament), `name`, `path`, `account` (null for a system preset), `inherits`, `system`, `vendor` (a system preset's vendor folder, else null), `same` (the target's item of its kind and name: `id`, `name`, `place` `design`, `user` or `project`; null when it has none; for a filament of several presets the item of the filament's name); a filament's preset also `filament` (its name before the `@`), `printers` (`[{"printer", "nozzle"}]` it is for: its own `compatible_printers`, else those of the enabled preset it inherits from, else its name's) and `update` (with `review_updates`); `merge`: the target's groups of materials kept apart (`[{"name", "items": [{"id", "name"}]}]`) |

**Headless MCP import.** `model_command` permits `import_print_profile` and
`import_slicer_presets` into the design only (`into` omitted or `design`).
`project` paths and library targets are refused. Source paths, including
`folder`, selected presets and every inherited preset, must stay inside the
configured workspace; relative paths start there. The live connection
takes them by the same rules from the folders for designs
(`docs/mcp.md`, "Folders for designs"), its counterpart of the workspace:
every source must lie in one of them with its links resolved, `..` is
refused, and a relative path starts in the first folder; with no folder
allowed, or a source outside them, the import is refused in words and
reads nothing. There it is one undo step labelled `(agent)`, and the root
chooses the printer and process read as Import from Slicer does. MCP reads neither installed slicer
folders nor print libraries. For inherited JSON use `import_slicer_presets`
with a copied data folder containing `user/<account>/` and/or `system/`;
`import_print_profile` can infer this folder when its preset lies in the
same layout. A standalone inherited JSON file or a missing base is refused.
All array sources are checked before any entry runs, under the command memory
guard. A whole call shares a limit of 4,096 file reads, 4,096 directory entries
and 64 MiB of input bytes plus expanded preset snapshots, including repeated
sources in an array. The package reader also bounds unpacked entries and
reads archives in memory without extracting files.

**A preset's metadata in a project** (`print_files/source.rs`,
`print_files/bambu.rs`). A Bambu-family
preset's bookkeeping (`name`, `version`, `from`, `type`,
`instantiation`, `setting_id`, `base_id`, `user_id`, `updated_time`,
`is_custom_defined`, `url`, `description`, `renamed_from`, `inherits`,
`include`) is one text of the preset's own to the family's loader, which
stops reading a project at an array there: the import neither reads nor
keeps it, and the export writes none of it. A design that keeps some of
it from an earlier import has it left out silently; but a kept `include`
says that the design was imported without its templates read, and the
export warns that the printer's start and end G-code and other template
values may be the base preset's until the printer and its materials are
imported again (`print_files::STALE_PRESET`). A filament preset's
`filament_id` is kept and written in the
project's form, `filament_ids` (an entry per filament slot). The
printers and processes a filament preset is for (`compatible_printers`,
`compatible_prints` and their conditions) are not a slot's setting and
are not written per slot. Every value of `project_settings.config` is a
text or a list of texts (numbers and yes/no as their text); a value of
another type is left out with a warning.

The printer's extruders, its nozzle variants and the filaments' slots
stay distinct lists: lists per extruder (`nozzle_diameter`,
`extruder_type`, `extruder_printable_area`, `extruder_printable_height`,
`default_nozzle_volume_type`, `nozzle_volume_type`,
`physical_extruder_map`, `extruder_variant_list`) and per nozzle variant
(`printer_extruder_id`, `printer_extruder_variant`, `nozzle_volume`,
`nozzle_flush_dataset`) keep the length the printer's block gives; a
key the map keeps as one value (the nozzle diameter) keeps the block's
entries while that value is unchanged, and one changed in MitCad is
written for every entry with a warning when the entries differed. A
printer that keeps one nozzle diameter beside lists of more extruders
(from an earlier import) gets the diameter for each, with a warning; a
printer without `nozzle_volume_type` gets its
`default_nozzle_volume_type`. Lists per extruder or per variant of
different lengths, a variant of an extruder the printer does not have
and a filament mapped to one (`filament_map`) are warnings, not fixed.
A material's kept key is written as an entry per slot: a key only some
slots' materials keep is left to the slicer for every slot, and a
slot's list of several values (a filament preset's values per nozzle
variant, `filament_extruder_variant`) gives the entry of the printer's
variant (its first extruder's type and nozzle volume type, `Direct Drive
Standard`), else the first; both are warnings. One key named as a
filament's is the project's instead: how the filaments are mapped to the
extruders (`filament_map_mode`, one text beside the list `filament_map`).
The import keeps it with the process, never with the materials, and a list
of one mode throughout (an older export's) as that mode; a list of
different modes is left out, which the report says. The export writes it
as one text: the design's or a profile's value (the first body's, else the
one the other bodies' processes agree on), else the one the materials
agree on (an older import copied it into each); materials with different
modes leave it out, with a warning. A material's own value has no effect
where the process has one. These are checks of the
file: whether the slicer slices it is a check in the slicer itself.
Tests: `slicer_project_form_tests` and `filament_map_mode_6656_tests`
(`core/model-tests/print`) and the `installed.rs` unit tests.

### Export to a slicer

`export` of a 3MF with `dialect` (`bambu_studio`,
`orcaslicer`, `qidi_studio`, `prusaslicer`, `cura`; [3MF](import-export.md#3mf)) writes
each body's effective settings (`print_settings` of its placements
written, a part per group that prints alike: below): the printer and
process values every part shares as the project's, the others per part,
a filament slot per distinct material and appearance in the order of
first use (more slots than the printer's filament slots is a warning).
The result adds `dialect`, `filaments` (each part's slot from 1) and
`warnings` (values a slicer does not take). A value out of
the range a dialect takes (Bambu Studio's -1 for "automatic" in
`raft_first_layer_expansion`, `tree_support_wall_count`, which OrcaSlicer
refuses; the key map's `range` of the dialect key) is left out of that
dialect's file, and the slicer keeps its default, with a warning. Whether
the file carries settings at all is decided by what is chosen ([Print
jobs: geometry only or a print project](#print-jobs-geometry-only-or-a-print-project)).
STL files carry no settings.

**No material, no printer.** A body without a material of
its own or of a component up its path prints as the print default, the
built-in `pla` (`PLA Plastic`, the material print analysis assumes), in
its own appearance where it has one, else PLA's: not as the design's
default steel, which only stands for its density. `body_material` of
such a body (`source` `default`) gives that print default as
`print_material` (`id`, `name`). With nothing chosen at all (no material,
printer, process or value) the export is geometry only and writes no
project settings. A
print project without a printer (no profile chosen and no slicer's
preset name kept) names a stand-in printer,
`Mitcad printer`, which the slicer does not know and slices nothing
with until a real printer is chosen there; the Bambu family's and
PrusaSlicer's exports then warn `no printer profile was imported: …;
import the printer's profile first (import_print_profile, or the
Printer row of Send to Slicer)`. That warning is the agents' text; the
result then also has `warning_messages`, every warning as the
application shows it, this one in plain words without the command
(`docs/ui-conventions.md`, "What a message says"). A Bambu-family
warning about the slicer's keys (keys that the bodies' processes keep
otherwise, which PrusaSlicer's export warns of too, keys kept by the materials
of only some slots, values per nozzle variant, values the project cannot
carry or of a type the loader does not read, the printer's lists per
extruder or per nozzle variant that disagree, one nozzle diameter for
several extruders) names its keys in `warnings` for agents
(`filament_dev_ams_drying_temperature, …: kept by the materials of only
some filament slots; …`, at most eight named, then `and <n> more`); its
`warning_messages` entry is the sentence without them, and the result
then also has `warning_keys`, beside `warning_messages` and of its
length: each warning's keys, all of them (`[]` for one about none). The
application shows them by the key table's plain names and counts the
rest, never a raw key (`print_files::KeyedWarning`).

**Filament values some materials set.** A slicer reads
every filament's value of a key from one list, an entry per filament: a
key no material of the written slots sets stays the slicer's, but one
that some set is written for every slot, so that each value reaches its
own filament (a PETG HF part's nozzle temperature beside a part of the
default material). A slot whose material does not set it takes the value
of MitCad's generic filament of its type (PLA, PETG, ABS, ASA, TPU, PA:
the base library's diameter, nozzle and bed temperatures and the first
layer's, and fan speed; a slot without a type is written as PLA), else
the first slot's that sets it, with a warning per slot (`PLA Plastic
(filament 2) sets no nozzle temperature, bed temperature: written as
generic PLA's`). The type, the colour, a preset's name and a filament's override
of the printer's extruder settings (`nil`) keep their own rules. The
result's `printed` gives each written part's `body`, `name` (the
part's), `material` (its id) and `own_values` (its material's filament
values the slicer has keys for and the printer and process values it
does not share with the other parts).

**A part per settings group.** A body's settings are
those of each placement written (of the `occurrences` picked, when some
are). A body whose placements all print alike (the same material,
values and slicers' own keys, wherever each comes from) is one part,
named after the body. One whose placements print otherwise (a material
or a value of an occurrence or of a component up their path) is one
part per group of placements that print alike, in the order of each
group's first placement: each part has its group's placements, its
filament slot (by its material, as any part's) and its own values, and
is named after the body and the group's occurrences, the first three
named (`Body2 (Box:2)`, `Body2 (Box:1, Box:3)`, `Body2 (Box:1, Box:3,
Box:4 and 2 more)`). The parts share the body's mesh; `bodies` and
`meshes` list the body once, `filaments` and `printed` each part.
On the print bed, the pieces and the build's objects take each
placement in its part, as they are put on the bed.

- **The Bambu Studio family**: `Metadata/project_settings.config` (JSON;
  lists per filament, each with exactly one entry per written filament
  slot wherever the value comes from: a list kept from an imported
  project of more filaments, such as `default_filament_colour` or
  `volumetric_speed_coefficients`, takes each slot's entry of the
  project's filament its material came from (by the material's
  `filament_self_index`, else its preset among the project's, which the
  printer block keeps), else the first; `flush_volumes_matrix` (n × n per
  extruder) and `flush_volumes_vector` (two per filament) take those
  filaments' rows and columns, else the slicers' defaults (280 between
  filaments, 0 to itself, 140), and a design's [purge
  volumes](#purge-volumes); `filament_self_index` numbers the slots
  from 1; the printer's and process's preset names, the
  slicer's names the profiles keep, else theirs; `inherits_group` and
  `different_settings_to_system` as the loader reads them, see the key
  map's documentation and [A user preset's system
  preset](#a-user-presets-system-preset); a printer block kept for this slicer first; a
  design that sets only the bed temperature writes it to every plate's
  key), `Metadata/model_settings.config` (the object with the
  [values the slicer reads from it](#object-values-in-a-slicers-project),
  each part's filament and values of its own) and the model's `Application`
  (`BambuStudio-02.00.00.00`, QIDI Studio `QIDIStudio-02.00.00.00`) and
  `BambuStudio:3mfVersion`; OrcaSlicer's geometry-only file names no
  slicer ([geometry
  only](#print-jobs-geometry-only-or-a-print-project)).
- **PrusaSlicer**: `Metadata/Slic3r_PE.config` (`; key = value`; the
  printer's values once per filament slot, so that it has as many
  extruders; lists as PrusaSlicer writes them: strings `;`-separated and
  quoted only where an entry needs it, numbers, yes/no and choices
  `,`-separated and unquoted, `uniform_cooling,uniform_cooling`, as
  PrusaSlicer refuses a quoted choice; `inherits_cummulative` (PrusaSlicer's
  spelling) names the presets the process, each filament and the printer
  inherit from: the process's and printer's PrusaSlicer preset names the
  profiles keep and each material's PrusaSlicer filament preset, for a
  user preset [its system preset](#a-user-presets-system-preset), empty
  where there is none, left out when all are) and
  `Metadata/Slic3r_PE_model.config` (PrusaSlicer makes each
  mesh object an object of its own: each its extruder, its own values and
  its one volume), and `slic3rpe:Version3mf` 1.
- **Cura**: each part's extruder and process values as its mesh object's
  `cura:` metadata (Cura's per-model settings; its platform adhesion from
  the brim, raft and skirt values). Cura's printer and global settings
  stay its own: a project of Cura's would name its installed machine,
  quality and material containers.

Tests: `print_profile::tests`, `print_profile_tests` (profiles, the
`Print` sets, inheritance, the build volume, the design file and the
comparison), `print_library::tests`, `print_library_tests` (the nearest
library, the design's copies and their updates, saving into a library,
the base library's items in this repository; `library_items`
rows and places, items made, duplicated, edited and deleted in a library,
the design's copy taking an edit, chosen in one undo step; a library
managed on an empty design; the rows by place), `print_files::tests`
(synthetic projects, presets and bundles of each dialect read with their
reports; exports of each dialect read back), `3mf.corpus` (real slicer
projects under `MITCAD_3MF_CORPUS`, checked against their index rows and
read back after an export; `docs/development.md`), `core.3mf`
(`settings_go_with_the_model_and_read_back`),
`tools/ui-print-settings-test.sh`,
`tools/ui-print-settings-properties-test.sh`.

## Purge volumes

How much the printer purges when it changes from one filament to another
(`core/model-leaves/src/print_purge.rs`, `document/purge_volumes.rs`,
`api/purge_volumes.rs`, `print_files/`): a table of the filament slots, a
row per filament changed from and a column per filament changed to, in
mm³, which the 3MF export writes for the slicers that keep one.

- **A material's values.** Two keys of the `Print Filament` set, MitCad's
  own (no slicer keeps them per filament; the [key map](#print-settings-key-map)'s
  group `purge` in the category `filament`): `purge_into` (purging into
  it, when the printer changes to it) and `purge_out` (purging out of it,
  when it changes from it), mm³, zero or more. A material that sets
  neither takes them from the colour it prints with (the colour of its
  appearance): by the colour's lightness
  `L` (CIE L*, 0 black to 1 white), into 70 + 140 · L and out of
  70 + 140 · (1 − L), whole mm³. Mid grey takes 140 each way, black 70
  into and 210 out, white 210 into and 70 out.
- **The multiplier.** `flush_multiplier` of the `Print Process` set
  (category `others`, group `filaments`; the Bambu family's key), 1 when
  unset; the design's is the first body's.
- **The computed table:** from one filament to another, out of the first
  plus into the second, times the multiplier, whole mm³; 0 from a
  filament to itself. Dark to light so takes more than light to dark
  (black to white 420, white to black 140).
- **Pairs set by hand** ("overrides"): the design keeps a volume for an
  ordered pair of materials (from, to), as it is: the multiplier does not
  apply to it. Resetting it gives the computed volume again.
- **The slots** are those the 3MF export makes: the bodies in their order
  (sheet and empty bodies are not printed), a slot per distinct material
  and appearance in the order of first use, each body's material and
  settings in each placement written (the shown ones, all when none is
  shown): a body whose placements print otherwise is in the slot of each
  of their materials. A material in two slots is named with its
  appearance (`PLA Basic (Black)`); between two colours of one material
  the volume is their colours', never one set by hand (the design's
  volumes are by material).
- **Export** (`export` with a `dialect`): the Bambu family (Bambu Studio,
  OrcaSlicer, QIDI Studio) gets `flush_volumes_matrix` (the table divided
  by the multiplier, which the slicer applies; one table per extruder),
  `flush_multiplier` (a list, one entry per extruder) and
  `flush_volumes_vector` (out, then in, per slot, unmultiplied). The
  extruders are as many as the printer's `nozzle_diameter` entries, or as
  the slicer's own preset of the printer has when it has more (a printer
  named only by its preset keeps one nozzle diameter, and the slicer
  loads the preset's extruders): the preset the
  project names (`printer_settings_id`, else the printer profile's name),
  the one its kept block inherits from, else one of its `printer_model`,
  looked up in that slicer's data folder (its user presets and system
  presets, with what they inherit); one extruder when none is found.
  PrusaSlicer, which has no multiplier, gets
  `wiping_volumes_matrix` (the table as it purges),
  `wiping_volumes_use_custom_matrix = 1` and `wiping_volumes_extruders`
  (out, then in, per slot, multiplied). Cura has no table, and its
  per-material prime volumes are extruder settings, which its export does
  not write: nothing.
- **Import** (`import_print_profile` into the design): a Bambu-family
  project's `flush_volumes_matrix` (its first extruder's table, times the
  first entry of its `flush_multiplier`) or a PrusaSlicer project's or configuration's
  `wiping_volumes_matrix` (unless `wiping_volumes_use_custom_matrix` is
  0) becomes the pairs set by hand of its materials, in the same undo
  step; a table of another size is left out (the report says so). None of
  these keys is kept as the slicer's text; the report counts them as
  read. The pairs follow the materials a filament's presets merge into.

| Command | Fields | Result |
|---|---|---|
| `set_purge_volumes` | `volumes`: `[{from, to, volume}]`, material ids (built-in or the design's) and mm³ (zero or more); a `volume` of null or left out resets the pair | undo step `Set Purge Volume PLA Plastic to ABS Plastic`, `Reset Purge Volume …`, or for several `Set Purge Volumes` (`Reset Purge Volumes` when all reset), which recomputes nothing; none when nothing changes. Refused: an unknown material, a material to itself, a negative volume, no pairs |

| Query | Fields | Result |
|---|---|---|
| `purge_volumes` | `bodies` (uids of the bodies printed, in order; the design's but a [reference wing](solid-features.md#wing-structure-ribs-and-spars) when left out) | `multiplier`; `slots`: `{material, name, color, appearance, purge_into, purge_out, bodies}` (the export's slots, above; the values used: the material's own or its colour's); `volumes[from][to]`: `{computed, volume, edited}` (`volume` the one used, `edited` set by hand) |
| `purge_defaults` | `color` (`#RRGGBB`; mid grey when left out) | `{purge_into, purge_out}`: what a material of that colour without its own values takes (the material editor's empty fields) |

The design file keeps the pairs set by hand as `"purge_volumes": [{"from",
"to", "volume"}]`, left out when there are none. Deleting a design
material (`delete_material`, or a library's delete that removes an unused
copy) takes its pairs away in the same undo step, so that a new material
that gets its id (the first free `custom{n}`) starts computed; undo brings
them back with the material. A design material that took a
built-in's place keeps them for the built-in of its id.

Tests: `print_purge::tests` (the colour rule, the multiplier, overrides in
the table, a project's table as pairs), `print_files::purge_tests` (the
computed table, a material's own values, pairs set, kept, reset, saved and
refused, the Bambu-family and PrusaSlicer exports, both imports),
`tools/ui-purge-volumes-test.sh` (3D Print's Purge volumes table).

## Print bed faces

A body keeps the face that lies on the print bed
(`core/model/src/document/print_bed.rs`): a planar face, stored with the
body's other attributes by its topological name as it was assigned, so
that it follows the body's edits as a face appearance does ([Appearances
of faces](app-and-agents.md#appearances-of-faces)) and applies to every occurrence of the
body. A body has one; setting another replaces it. It is one form of the
body's [print orientation](#a-bodys-print-orientation); the other is a
direction, which it replaces and which replaces it, and which everything
below takes as it takes a face.

| Command | Fields | Result |
|---|---|---|
| `set_print_bed_face` | `uid` (body), `face` (a topological name of a planar face of the body at the marker; null or left out takes the body's print orientation away, a face or a direction) | undo step `Set Print Bed Face of Body1` / `Clear Print Bed Face of Body1` unless nothing changes; it recomputes nothing but print-shaped and print-bridged holes ([hole](holes-machine-elements.md#hole) `print_shape` and `print_bridging`, whose roofs point away from the bed and whose recesses that open toward it are bridged) and [splits for the print bed](#split-for-the-print-bed-split_for_bed), which lay their bodies by it. A body that is not there or is no solid or mesh body (a surface body is not printed), a name that is no face name or names no face of the body, and a face that is not planar are refused |

- The `bodies` query gives a body's `print_bed_face`: `{"face"` (as
  assigned), `"faces"` (a name of each face it finds at the marker),
  `"error"}` (only when it cannot lie on the bed: `the print bed face is
  gone`, `the print bed face is not planar` when its surface is no plane,
  `a surface body is not printed` for a body that is no solid or mesh
  body (one that became a surface body, or a file that stored one; it can
  be cleared all the same), else why its plane is not found, such as
  a renamed face that two faces fit alike); left out without one. A face
  that is gone stays kept, for when it comes back (undo).
- The design file keeps it with the body: `"print_bed_face":
  "F2:end(r{c5})"` (left out without one; files without it have none).
  Copies rename the feature in the name; Paste New of a component copied
  as bodies names the face of the copy, and so does Discard History. The
  linked bodies of a component replaced by a link have the face's outward
  normal as a direction down. The comparison of versions lists
  it with the body.
- **Export on the bed:** `export` with `"on_bed": true` (3MF, STL and OBJ, in
  the design's coordinates; other formats and `coordinates: component`
  are refused) puts the bodies written on the print bed. They are one
  piece, as the 3MF file's one object:
  - with one body's bed face among them (a body printed alone, or a
    component in which one body has one), placed once or placed several
    times turned alike (normals within 1e-9: a component placed again and
    moved only, as the face applies to every occurrence), the piece turns
    so that the
    face's outward normal points straight down (−Z; the smallest turn, half
    a turn about X for a face up), its lowest point goes onto the bed (z =
    0) and the middle of its box over the plate's centre: the centre of
    the design's printer's `bed_shape` ([Print profiles](#print-profiles)),
    else of a 256 × 256 mm plate, (128, 128);
  - with the bed faces of several bodies, or of a body placed turned
    differently, the bodies stay as they are assembled (a 3MF file whose
    `occurrences` picks them puts each on its face instead, [Export by
    occurrences](import-export.md#export-by-occurrences); a face named in `bed_face`
    turns them onto it, [Print bed face chosen](#print-bed-face-chosen));
    with none, the automatic orientation's face, else as the design has
    them ([Centered, dropped and oriented on the
    bed](#centered-dropped-and-oriented-on-the-bed));
  - a bed face that is gone or not planar is reported, and its body is
    written as the design has it (−Z down), or by the automatic
    orientation, unless another body's face turns the piece;
  - the bed faces of bodies that are not printed (surface bodies, which
    3MF leaves out) count for nothing.

  The design does not move: a 3MF part's placements (its components), an
  STL file's vertices or an OBJ file's placements are moved after the design's placements, and
  the meshes are the kernel's. The result adds `bed`: `body`, `name` and
  `face` (null when nothing turned), `transform` (three rows `[a, b, c,
  t]` of what moved the bodies after their placements, null when nothing
  moved), `plate` ([x, y]), `kept` (the bodies kept as assembled) and
  `problems` (`body`, `name`, `reason`); and `warnings`, one per problem
  (`Body1: the print bed face is gone; printed as in the design`).

```json
{"cmd": "set_print_bed_face", "uid": "F2.b0", "face": "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"}
{"cmd": "export", "path": "print.3mf", "bodies": ["F2.b0"], "on_bed": true, "dialect": "bambu_studio"}
```

Print Analysis starts from the bed face as the export does
([Print analysis](#print-analysis)).

Classes: the model's. Tests: `api::print_bed_tests` (set, replaced,
cleared and refused, a surface body's face too; kept through an edit, a
sketch edit that renames the face, and in the design file; a box on its
top, on a tilted face, in a turned component and in a component placed
twice turned and centred on the default plate and the printer's; two bed
faces kept as assembled; a surface body's face counts for nothing; a face
that is not planar or gone reported; an STL file; the formats),
`tools/ui-print-bed-test.sh`.

## Print bed face chosen

A piece kept as assembled because two or more print bed faces apply to
it can be put on one of them: 3D Print asks the user which,
and the export turns the piece onto the face named. `export` with
`on_bed` (3MF, STL and OBJ) takes:

- `bed_face`: `{"body", "occurrence"}`, or a list of them, one per
  piece: the body (uid or name) and the occurrence of its placement
  (`O1/O4` or `Arm:1/Pin:2`; `""` or left out for the design itself).
  The piece that placement is in (the file's own object, or an object of
  [Export by occurrences](import-export.md#export-by-occurrences)) turns so that the
  face's outward normal at that placement points straight down, its
  lowest point on the bed and its middle over the plate's centre, as for
  a single bed face, whatever the automatic rule says; the bodies keep
  their places to each other. A body whose print orientation is a
  direction is named the same way, and its direction points down.
  `bed.body` and `bed.face` (or the object's)
  name it, `kept` is empty and `on_faces` counts the placements of that
  body turned alike. Refused: a body not written (`Body1 is not among the
  bodies written`), without a print bed face (`Body2 has no print bed
  face`) or with one that cannot lie on the bed (its reason), a placement
  not written (`Body1 is not written where Nuts:1 places it`), two faces
  in one piece (`the print bed faces of Body1 in Pair:1 and Body2 in
  Pair:1 are chosen for one piece; choose one`), and without `on_bed`.
- `plan`: true gives only how the bodies would lie, before anything is
  written: the result's `bed` as the export would give it (a 3MF piece's
  `transform` is its turn alone, without the move onto the bed), and no
  file is written or meshed (only the automatic orientation meshes the
  faces of a piece without a usable bed face, coarsely).
  Without `on_bed` it is refused.

The result's `bed`, and each of its `objects`, has `choices`: the faces a
piece kept as assembled for several bed faces could lie on, one per
placement (a body placed twice turned differently has two), each
`body`, `name`, `face` (as assigned; null for a direction), `occurrence`
(uids, as `bed_face` takes it) and `occurrence_name`; empty when the
piece turns onto a face or has none or one.

```json
{"cmd": "export", "path": "pair.3mf", "bodies": ["F2.b0", "F3.b0"], "on_bed": true, "plan": true, "whole": ["Pair:1"]}
→ {"bed": {"kept": ["F2.b0", "F3.b0"], "choices": [
     {"body": "F2.b0", "name": "Body1", "face": "F2:end(…)", "occurrence": "O1", "occurrence_name": "Pair:1"},
     {"body": "F3.b0", "name": "Body2", "face": "F3:side(…)", "occurrence": "O1", "occurrence_name": "Pair:1"}], …}, …}
{"cmd": "export", "path": "pair.3mf", "bodies": ["F2.b0", "F3.b0"], "on_bed": true, "whole": ["Pair:1"],
 "bed_face": {"body": "F3.b0", "occurrence": "Pair:1"}}
```

Tests: `api::print_bed_tests` (a component of two bodies, each with a
bed face: the plan lists both, a body placed three times turned
differently three, one face none; either face chosen puts the piece on
it at z = 0 with the bodies together, whole or not; the refusals),
`tools/ui-print-bed-question-test.sh` (3D Print asks, a click sends on
that face, Esc ends the question, Send as assembled).

## Centered, dropped and oriented on the bed

Send to Slicer puts every piece on the plate: a body without a print bed
face is written on the plate, not where the design has it. `export` with
`on_bed` (3MF, STL and OBJ) takes, each
`true` when left out and refused without `on_bed` (but `center` of a 3MF
with a `dialect`, below):

- `center`: the middle of each piece's box over the plate's center (the
  design's printer's `bed_shape`, else (128, 128)); false keeps its X and
  Y.
- `drop`: each piece's lowest point onto the bed (z = 0); false keeps its
  Z.
- `auto_orient`: a piece without a usable print bed face (none, or only
  faces that are gone or not planar, which are reported all the same) is
  turned onto the face the automatic orientation finds; false leaves it
  as the design has it (−Z down). A body's own print bed face, one chosen in
  `bed_face`, and the several faces of a piece kept as assembled
  ([Print bed face chosen](#print-bed-face-chosen)) always come first:
  the automatic face is computed again on every export and never stored.

A 3MF with a slicer's `dialect` but without `on_bed` is centred too: its
whole build moved alike in X and Y so that the box
of its bodies is over the plate's center, their arrangement and heights
as designed. A slicer's project keeps its objects where the file puts
them, in the bed's coordinates, and the design's origin is no place on
the bed: a box from the origin would lie at the bed's corner, its skirt or
brim outside the printable area, which Bambu Studio and QIDI Studio
refuse. `center: false` (allowed without `on_bed` only with a
`dialect`) keeps the design's X and Y; the print plates' files keep
their plates' places.

`center` and `drop` apply after the turn to every piece: turned onto a
face, oriented automatically, kept as assembled or as designed; the
bodies of a piece keep their places to each other. The 3MF objects of
[Export by occurrences](import-export.md#export-by-occurrences) are set side by side
along X only while `center` is on, [beyond their
brims](#spacing-beyond-the-brims). A piece neither turned nor moved has
no `transform`; with `plan` the transform is the turn alone (null for a
piece not turned).

**The automatic orientation** (`core/model-leaves/src/exchange/orient.rs`)
looks at the piece as a whole, its printed bodies' faces where its
placements put them (the kernel's `face_meshes` at the `low`
refinement):

- candidates are the named planar faces whose plane supports the piece's
  convex hull: every vertex lies on the plane or on its inner side, so
  the piece lies on it without going below; coplanar faces are one
  candidate, named by the largest; curved faces and a mesh body's
  triangles are none;
- each candidate is scored (smaller is better, each term without a unit):
  the overhang area after the turn (triangles facing down within 45° of
  straight down, those on the bed left out) over the whole area, weight
  1; minus the contact area with the bed over the whole area, weight
  0.5; plus the height after the turn over the box's diagonal, weight
  0.1;
- scores within 1e-9 are alike: the face whose normal is nearest to −Z
  in the design wins (a piece already lying well keeps its orientation),
  then the face listed first;
- no candidate: the piece stays as the design has it.

The result's `bed` (and each of its `objects`) adds `auto` (true when
the face is the automatic orientation's, not a print bed face; such a
face does not count in `on_faces`) and `occurrence` and
`occurrence_name` (the placement whose face lies on the bed, as in
`choices`; null without a face), and `bed` adds `center` and `drop` as
used. A problem's warning then drops `printed as in the design`.

```json
{"cmd": "export", "path": "print.3mf", "bodies": ["F2.b0"], "on_bed": true}
→ {"bed": {"body": "F2.b0", "name": "Body1", "face": "F2:start(…)", "auto": true,
           "occurrence": "", "occurrence_name": "", "center": true, "drop": true,
           "transform": [[1, 0, 0, 98], [0, 1, 0, 108], [0, 0, 1, 0]], "plate": [128, 128], …}, …}
{"cmd": "export", "path": "print.stl", "bodies": ["F2.b0"], "on_bed": true,
 "center": false, "drop": false, "auto_orient": false}
```

Tests: `api::print_bed_tests` (a body without a bed face far from the
origin written at z = 0 centered on the plate, as designed with both
off, dropped only with `center` off, in an STL file too; a standing
block laid on its largest face, the plan the same, standing without
`auto_orient`; a body's own face over the automatic one; a gone or
non-planar face oriented automatically; a piece kept as assembled
centered and dropped), `api::print_orient_tests` (a lying tube with a
square flange on the flange, not on a narrow side nor its end; a block
on its largest face; a cube on its bottom; no planar face, no
orientation), `tools/ui-print-bed-test.sh` (Send to Slicer's Bed Face filled,
a face picked stored, its highlight).

## A filament's variants

One filament is one material (`core/model-leaves/src/material.rs`,
`print_files/filaments.rs`, `document/material_variants.rs`). Its settings
for different printers and nozzles are the material's **variants**, not
separate materials: the user picks "this filament", and the right values
follow from the printer and nozzle in use.

- **Variants.** A [material](app-and-agents.md#materials) keeps its own filament values
  (its base) and `variants`: `[{"printer", "nozzle", "filament",
  "slicer"}]`, each holding only the filament values (and a slicer's own
  keys) that differ from the base. `printer` names the printer as its
  printer profiles do: a profile's printer model (`printer_model`), else
  its name without the nozzle ("Bench X 0.4 nozzle" is Bench X; "(0.4
  nozzle)", "0.4mm nozzle" too); `nozzle` is the diameter in mm, left out
  for any nozzle of the printer. One level: a variant inherits nothing
  but the base. A variant never sets `filament_colour`: a filament whose
  colours print differently is a material per colour, each with its
  colour. Two variants of one printer and nozzle are refused.
- **Resolution.** What a body prints with ([Print profiles](#print-profiles),
  `print_settings`, the export) takes the material's values with the
  variant its printer picks over them: the variant of the printer and its
  nozzle (`match` `exact`), else one of the printer for any nozzle, else
  the printer's of the nearest nozzle (`printer`), else none (the base).
  The printer profile's names (its printer model, its name and its
  slicers' preset names, each also without the nozzle) and its
  `nozzle_diameter` (else the nozzle its name says) are what is matched,
  in any case and spacing.
- **The nozzle.** A printer profile's `nozzle_diameter` (the key map's
  [printer key](#print-settings-key-map)) is its nozzle: read from the
  slicers' printer presets on import and edited as any of its values.
  `library_items` of printers gives each row's `variant_printer` and
  `nozzle`: the printer and nozzle a material's variant names for it.
- **Import.** `import_print_profile` and `import_slicer_presets` merge the
  presets of one filament into one material: the same name before its
  `@` (any case: "Shop PLA @Bench X", "Shop PLA @Bench Y 0.6 nozzle") and
  the same colour. A preset is for the printers it is compatible with
  (its slicer's `compatible_printers`), else for the printer its name's
  `@` part names ("@Bench X 0.6 nozzle", "@MK4 0.6"; a bare last number
  is a nozzle only when it has a decimal point and is 0.1 to 2 mm, so
  "@Ender 3" is the printer Ender 3), else for any. A
  preset for any printer is the base and the others its variants with
  the values that differ from it; without one the base is the values all
  of them share and each preset's other values its variants. A preset for
  several printers gives each a variant. Two presets for any printer, and
  a filament of one preset, stay as they were. The merged material is
  named as the filament; each variant keeps its preset's own
  `filament_settings_id`, so that a slicer finds its preset. A project's
  purge volumes follow its merged materials. `import_slicer_presets`'
  `printers` keeps only the presets and variants of the printers in use
  ([Import from a slicer](#import-from-a-slicer)).
- **Materials kept apart.** A design or library may hold one material
  per preset of a filament ("Shop PLA @Bench X" and "Shop PLA @Bench
  Y"); they load as they are, without variants. `slicer_presets`' `merge`
  lists the target's groups of them (two or more plastics of one filament
  and colour, one of them for a printer, that can be merged),
  `import_slicer_presets` with `merge_separate` merges them first in the
  same undo step, and `merge_materials` merges some by id.

| Command | Fields | Result |
|---|---|---|
| `merge_materials` | `ids` (two or more: the first takes the others), `library` (`user` or `project`: that library's items), `project` | `id` (the first's). In the design the first takes the merged values and the filament's name (unless another material shows it), the others go and the bodies and components that named them name it; one undo step `Merge Materials Shop PLA`. In a library the first item's file takes them (its next version) and the others' files go, one undo step; the design's copies of those that bodies use stay as the design's own. Refused for materials two of which are for any printer. A merged default appearance nothing has is kept (*A library's material* in [A filament's color is its appearance](#a-filaments-colour-is-its-appearance)): a material's own color made again, another id named in `warnings` |

The material commands take the variants:

| With variants | Fields | Result |
|---|---|---|
| `edit_material` | as in [Materials](app-and-agents.md#materials), and `variants` (every variant, in the place of those it has), `variant` (one: `{"printer", "nozzle", "filament"}` sets its values, a key with null removed, and makes it when the material has none of that printer and nozzle; `{"printer", "nozzle", "remove": true}` removes it), `slicer` (a slicer's own keys by slicer id, a key with null removed); also with `library` | as `edit_material` |
| `create_material` | as in [Materials](app-and-agents.md#materials), with `variants` and `slicer` too | as `create_material` |

| With variants | Fields | Result |
|---|---|---|
| `body_material` | as in [Materials](app-and-agents.md#materials) | also `variant` (as `print_settings`', null: the base) for a material with variants |

The design file and a library's item file keep a material's `variants`
when it has any; a material without them reads with its base alone.

Tests: `filament_variants_tests` (`core/model-tests/print`: the
resolution per printer and nozzle and for an unknown printer, three
presets of one filament for two printers imported as one material with
the shared values in its base, the same design exported with two
printers, a library's separate materials offered and merged, the
design's merged with its bodies following), `material::tests`,
`print_files::filaments::tests`; the application's in
`tools/ui-filament-variants-test.sh`.

## A filament's colour is its appearance

A filament gets its colour from its appearance
(`core/model-leaves/src/material.rs`, `document/materials.rs`,
`document/print_settings.rs`, `print_files/mod.rs`): filaments are matte,
glossy or translucent, so the appearance is the colour, and a colour
alone does not exist. A material offers several appearances, and a body
has a material and one of its appearances.

- **A material's appearances.** A [material](app-and-agents.md#materials) keeps its
  default `appearance` and `appearances`: the others it offers, in their
  order (PLA Basic: Bright Green, then Black, White, Translucent Blue).
  The `materials` query gives each material's `appearances`: every one it
  offers, its default first (the default alone without a list, none
  without an appearance). `create_material` and `edit_material` take
  `appearances`, every appearance it offers in order, in the place of its
  list: the default stays when it is among them, else the first is the
  default (none for an empty list); each must exist. `appearance` alone
  makes one of the list the default (the old default staying in the
  list), or replaces the default with another one; with
  `appearances` too, it is the default and the list keeps the others.
  `library_items` gives a material row's `appearances` too.
- **No colour of its own.** A material keeps no `filament_colour`: the
  export writes the colour of the appearance a body prints with, and a
  colour the material sets is never written. A `filament_colour` given to
  a material becomes an appearance of its list: when a design file
  loads, when a library's item or an import comes into the design, and
  when `create_material` or `edit_material` sets it. An appearance of its
  list of that colour is used, else a new plastic appearance of the
  design (`<name> color`, as an import's). Set by `create_material` or
  `edit_material` without an `appearance`, it becomes the default (the
  colour is what is to print; the old default stays in the list); with an
  `appearance` in the same command, and from a file, a library's item or
  an import, it is the default only when the material has none, so that a
  design keeps the look it showed. The key is then gone. A slicer import
  makes every filament's appearance itself
  ([Import from a slicer](#import-from-a-slicer)).
- **A body's appearance.** A body has a material and one of its
  appearances: `set_body_material` takes `appearance_id`, the appearance
  for the body (Material ▸ PLA Basic ▸ Black), in the place of
  `appearance` (`replace` or `keep`, refused together). Without it,
  `replace` (and the default unless the body's appearance was set by
  hand) keeps the body's appearance when the new material offers it, else
  gives the material's default. An appearance is set by hand when the
  material the body is made of does not offer it; `material_conflicts`
  lists the bodies whose appearance was set by hand and the new material
  does not offer.
- **A component's appearance.** `set_component_material` takes
  `appearance_id` too: the appearance of the component's default material
  that its bodies without one of their own print with (left out: the
  material's default; refused without a material). The design file keeps
  it in the component's `component_materials` entry (`appearance`). A
  file whose entry names an appearance neither the design nor the library
  has (edited by hand) opens all the same: that appearance is dropped, the
  component keeps its material and shows the material's appearance, and
  `load_warnings` says so (`component_materials[0]: there is no
  appearance no_such_look; the component shows its material's`). The
  `materials` query gives a material's `component_appearances`
  (`{"C2": "plastic_black"}`, only the components that chose one).
- **Outside the list.** An appearance a body gets outside the list of the
  design's material it is made of joins that list for the design, in the
  same undo step: `set_body_appearance` (the Appearance command; not an
  `expression`), `set_body_material` and `set_component_material` with an
  `appearance_id`. A built-in material cannot change in a design: its list
  stays, and the body's appearance counts as set by hand. The model's own
  `set_body_appearance` (imports) adds nothing.
- **What prints.** The appearance a body prints with is its own, else
  that of the component whose default material it is made of, else the
  material's default; `print_settings`' `filament` gives it as
  `appearance`, and its colour is the filament's `filament_colour`.
  The [export](#export-to-a-slicer) makes a filament slot per material and
  appearance in the order of first use: two bodies of one material in two
  colours are two slots with the same values (the material's and its
  variant's) and different colours, as the slicer's colour map and an
  automatic material system take them. The `purge_volumes` query makes
  the same slots ([Purge volumes](#purge-volumes)). The warning for more
  filaments than the printer has slots counts these slots.
- **Deleting an appearance** takes it out of the materials' lists and the
  components' choices too.

| Command | Fields | Result |
|---|---|---|
| [create_material, edit_material](app-and-agents.md#materials) | their entries: `appearances` | |
| [set_body_material](app-and-agents.md#materials) | its entry: `appearance_id` | |
| [set_component_material](app-and-agents.md#materials) | its entry: `appearance_id` | |
| [set_body_appearance](app-and-agents.md#appearances) | its entry | |

- **A library's material** (`print_library.rs`,
  `document/print_library.rs`, `document/library_items.rs`) keeps its
  whole list: its file carries every appearance of the list that is not
  the library's, the default's in `appearance` and the others
  in `appearances` (in the list's order; left out when there are none, so
  a material of one appearance is written with `appearance` alone).
  `save_to_print_library`,
  `create_material` and `edit_material` with a `library` carry them from
  the design (or from the item duplicated). Inserting the item into a
  design (`copy_from_print_library`, a `library` named by
  `set_body_material` or `set_component_material`,
  `update_from_print_library`, `create_material` based on it) brings the
  whole list: a carried appearance the design does not have is added; one
  the design has of the same id and look is used; one of the same id and
  another look comes under a free id (`translucent_blue_1`) in its place of
  the list, and counts as the same when a newer version is compared.
  Another of the list that is neither the library's nor carried nor the
  design's is left out. A *default* that is none of these (an item file
  without it, such as one a slicer import wrote) refuses
  only a change that names it (`appearance`): `edit_material` and
  `create_material` with a `library` (a rename, a density, print
  settings, a Duplicate of the item) and `merge_materials` go on. When
  it is the material's own color, `<id>_colour` of its id or of the one
  it was copied from (`based_on`), its `-` and `/` as `_`
  (`generic-tpu-bbl-a1m` → `generic_tpu_bbl_a1m_colour`), it is made
  again as an import makes it (the library's white plastic in the
  material's filament color: its own `filament_colour`, else a slicer's
  `default_filament_colour` it keeps, else the neutral gray `#BFBFBF`;
  named `<name> color`, an FDM plastic's look) and the file carries it
  afterwards (a design copy showing it gets it too); another id stays
  the default, carried by none, and the answer's `warnings` names it
  (`material generic-tpu: there is no appearance lost_look; kept as its
  default`). `library_items` gives a library material row's
  `carried_appearances` ([Print libraries](#print-libraries)).
- **Replace Appearance** (the application's question when a material is
  assigned, `app/COMMANDS.md`) asks only about a body whose appearance was
  set by hand and is not one the new material offers, as `replace` keeps
  one it offers.

A material without `appearances` offers its default alone, and one with
a `filament_colour` gets that colour as an appearance of its list; a
library file without `appearances` carries its default appearance alone.

Tests: `filament_appearance_tests` (`core/model-tests/print`: a material
of three appearances, two bodies in two of them exported as two slots of
the same values and the right colours read back from the 3MF; a design's
`filament_colour` loaded as an appearance of the list; the list
edited; a colour given at `create_material` the default and the purge
table's colours; the Appearance command and `appearance_id` growing the
list; a component's appearance printed; a material of three appearances
saved into a library and inserted into a new design with the same three,
`a_library_material_brings_its_whole_list_of_appearances`),
`material::tests`, `print_library::tests` (the item file's two fields);
the Replace Appearance condition in the application's unit test
`tests/material_menu.cpp`. A library material without its
own color: `library_own_colour_tests` (`core/model-tests/print`:
renamed, its density and a print setting changed, each carrying the color
made again; another missing default kept with a warning; a Duplicate; the
design's copy taking the edit), the Materials window's density in
`tools/ui-libraries-menu-test.sh` and its rename in
`tools/ui-library-material-own-colour-test.sh` and
`app.ui-windows-library-material-own-colour`.

## Print plates

`core/model/src/print_plates.rs`, `document/print_plates.rs`,
`exchange/plates.rs`, `api/print_plates.rs`: the design carries the plates
it prints on, so that the 3MF goes to the slicer laid out and ready to
print, with each plate's own settings.

- **A plate** has an `id` (`plate1`, the first free number; never another
  plate's while the design has it), a `name` (`Plate 1`; unique ignoring
  case), its `items` and its own `values`. A design has at most 36 plates.
  The file keeps them as `print_plates`
  (`[{"id", "name", "items": [{"body": "F1.b0", "count": 4}, {"occurrence":
  ["O1", "O4"]}], "values": {"spiral_vase": true}}]`, a count of 1 left
  out); an item whose body or occurrence is gone stays on its plate.
- **What goes on a plate:** a body (the body itself, printed `count` times,
  each copy a piece of its own at its first shown placement) or an
  occurrence by its path (its printed bodies as assembled, `count` copies,
  each a piece). An item is on one plate at most: putting it on another
  moves it. What no item names goes on the **first** plate: each shown
  placement of a printed body without a body item that no occurrence item
  takes, each a piece of its own (a body that no occurrence places when
  its light bulb and its component's Bodies folder show it). A body with
  no shown placement (hidden, or placed only in hidden occurrences) goes
  on **no** plate and is not exported: hiding a helper or
  reference body keeps it out of the plates' 3MF, as hiding does for the
  other exports. A body item keeps its rule (its first shown placement,
  else its first), so a hidden body put on a plate on purpose
  prints; an occurrence item prints its shown placements, all of them
  when none is shown. A wing that a wing structure stands in the place of
  prints only by a body item of its own. The `print_plates` query, `plate_layout`, the
  export and Send to Slicer's plates follow.
- **Layout:** automatic within each plate by the export's arranger ([Print
  bed faces](#print-bed-faces)): each piece on its print bed face (or by
  its [print orientation](#a-bodys-print-orientation)), else the
  automatic orientation's, dropped onto the bed, the pieces side by side
  along X, the row centred on the plate. With `center: false` the pieces
  keep their places in X and Y, but the copies of an item with a count
  are set apart all the same: each further copy beside the one
  before it along X, from the first copy's place. Neighbours lie apart by
  [the spacing beyond their brims](#spacing-beyond-the-brims), by the
  settings on their plate.
- **Plate settings:** process values of the key map (the `Print Process`
  set, not the keys kept per slicer), in its JSON form, as a profile keeps
  them. The plate is a level of the settings order: profile < plate <
  component < occurrence < body. Its values come after the design's own
  (the root's values and its profiles) and before every component's,
  occurrence's and body's, so a body's own value wins. A body prints
  on the plate of its own item, else of the outermost occurrence item of
  its placement, else the first plate (none without plates);
  `print_settings` gives a value from the plate as `{"from": "plate",
  "plate": "plate2", "level": "plate", "owner_name": "Vase"}` and names the
  plate (`"plate": {"id", "name"}`, null without one).

Commands, each one undo step that recomputes nothing (a plate by its id or
name):

```json
{"cmd": "add_print_plate", "name": "Vase"}          → {"id": "plate2", "name": "Vase"}   "Add Vase"
{"cmd": "edit_print_plate", "plate": "Vase", "name": "Vases",
 "values": {"spiral_vase": true, "layer_height": null}}        "Edit Vase"
{"cmd": "move_print_plate", "plate": "Vase", "index": 0}       "Move Vase"
{"cmd": "delete_print_plate", "plate": "Vase"}                 "Delete Vase"
{"cmd": "place_on_plate", "plate": "Vase",
 "items": [{"body": "Body1", "count": 4}, {"occurrence": "Arm:1"}]}   "Put 2 items on Vase"
{"cmd": "remove_from_plates", "items": [{"occurrence": "O1"}]} "Take Arm:1 off Vase"
```

`name` left out is `Plate <n>`. `edit_print_plate` renames (`Rename …`),
sets values and takes them away (a key's `null`); one value alone is `Set
Layer height of Vase` or `Clear Layer height of Vase`. A body is given by
uid or name (a printed body at the marker: a solid or a mesh body), an
occurrence by its path of uids or names; `count` is 1 to 999, left out the
count the item has (here or on the plate it leaves), else 1. What is on a
deleted plate goes on no plate (the first one's). Nothing changing is no
undo step. `nozzles` assigns the plate's filaments to nozzles ([Nozzle
assignments of print plates](#nozzle-assignments-of-print-plates)).

`remove_from_plates` takes items off: what it takes off goes back to the
first plate in its shown placements. A body or occurrence that is no
plate's item refuses the whole call (also when it names items too),
changing nothing and making no undo step, a line for each such target:

```text
Body2 is not placed on a plate by itself: what no plate names prints on the first plate; hide it to leave it out.
```

**Moves.** An item is on one plate at most, so putting it on a plate
takes it off another plate it is on. Its result lists each such item, in
the order of `items`, with the plate it left and the count it had there,
and says so in `warnings` (one line each):

```json
{"cmd": "place_on_plate", "plate": "two", "items": [{"body": "Body1"}]}
→ {"moved": [{"body": "F1.b0", "name": "Body1", "count": 2,
              "from": {"id": "plate1", "name": "one", "count": 2},
              "to": {"id": "plate2", "name": "two"}}],
   "warnings": ["Body1 moved from one to two (count 2)"]}      "Move Body1 from one to two"
```

- An item is `{"body": uid}` or `{"occurrence": "O1/O4"}` (its path of
  uids), with `name` (the body's, or the occurrence's path of names
  `Arm:1/Pin:2`) as `print_plates` lists items. `count` is its count on
  the plate after the move: the one given, else the one it had
  (`from.count`). A count given that replaces another says so: `Body1
  moved from two to one (count 3, was 2)`.
- A first placement, a change on the plate the item is on and a call that
  changes nothing move nothing: `{"moved": [], "warnings": []}`. In a batch
  only the items that left another plate are listed, each with its own
  `from`.
- One moved item names the move in the undo text (`Move Body1 from one to
  two`, `Move 3 of Body1 from two to one` with a count above 1); several
  items keep `Put 2 items on two`. Undo puts the items back on the plates
  they left with their counts; redo moves them again.
- Through MCP, `model_command`'s `result` is this result (the last
  command's in an array). `mitcad-cli run` prints a line for each moved
  item before its report (to stderr with `--json`): `Plates: Body1 moved
  from one to two (count 2)`.

Queries:

- `{"query": "print_plates"}` → `{"plates": [{"id", "name", "index",
  "items": [{"body" | "occurrence", "name", "count", "missing": true when
  gone}], "values": [{"key", "name", "value", "text"}], "pieces",
  "bodies": [{"body", "name", "occurrence", "occurrence_name"}]}],
  "unplaced": [{"body", "name", "occurrence", "occurrence_name"}]}`:
  `pieces` the objects the plate prints (the first plate's with the
  placements on no plate), `bodies` each placement it prints once, as
  the export makes them (a body item's first shown placement, an
  occurrence item's bodies by their paths, `occurrence` empty for a body
  not placed; `print_settings` of each gives the settings
  the export gives it), `unplaced` the placements on no plate. Nozzle
  assignments add `nozzles`, `filaments` and `printer_nozzles` ([Nozzle
  assignments of print plates](#nozzle-assignments-of-print-plates)).
- `{"query": "plate_layout", "plate": "Vase"}` → `{"plate", "name",
  "index", "bed": [[x, y], …], "shift": [x, y], "pieces", "bodies":
  [{"body", "name", "transforms": [[[a, b, c, t] × 3], …]}], "warnings"}`:
  how the plate's pieces lie, drawn beside the design (the bed's left edge
  a fifth of its width right of the shown bodies, its middle level with
  theirs; without shown bodies centred on the origin): the bed's outline
  and each body's placements there from its component's coordinates, the
  plate's coordinates (the printer's `bed_shape`, else 256 × 256 mm) moved
  by `shift`. Meshed coarsely.
- `print_settings` takes `"plate"` (id or name): the settings on that
  plate; left out, a body's or an occurrence's own plate.

Export (`export` of a 3MF; on the print bed, `on_bed` implied; no
`bodies`, `occurrence`, `occurrences`, `whole` or `bed_face` with it):

- `"plates": "one_file"`: every plate in the one file, for the slicers that
  keep several plates. The Bambu family (and no `dialect`) lays plates out
  on a grid of `ceil(sqrt(n))` columns (one more when the square root rounds
  down), each a plate's width and depth plus a fifth apart, rows towards
  −Y; each plate is a `<plate>` block of `model_settings.config` with
  `plater_id` (from 1), `plater_name`, `locked`, a `model_instance` per
  object on it (`object_id`, `instance_id` 0, `identify_id`) and the plate
  settings the family keeps per plate when the project does not set them
  for every part (`spiral_mode` `true`/`false`, `print_sequence` by its
  name), never as an object's override. PrusaSlicer 2.9 and later reads
  its beds from where the objects lie: the beds on its grid growing in
  rings from the first ((0, 0), (1, 0), (0, 1), (1, 1), (2, 0), …), a bed's
  size plus a gap of 3/10 of its diagonal (at most 100 mm) apart; it keeps
  `spiral_vase` and `complete_objects` for the whole project, so a part's
  own value of one is left out with a warning. Cura has one build plate:
  refused.
- `"plates": "file_per_plate"`: a file per plate beside the path,
  `<name> - <plate name>.3mf` (characters a file name cannot have become
  `_`; a name that gives the file of a plate before it, compared ignoring
  case, takes ` (2)`, ` (3)`, …: `A/B` and `A:B` write `<name> - A_B.3mf`
  and `<name> - A_B (2).3mf`), each plate a project of its
  own; an empty plate writes no file.
  For Cura and PrusaSlicer before 2.9.
- `"plate": "Vase"`: that plate alone, in the path.

Through MCP, `model_export` with `"format": "3mf"` takes these fields and
the other 3MF and print bed fields of `export` (`dialect`, `on_bed`,
`center`, `drop`, `auto_orient`, `bed_face`, `spacing`, `occurrence`,
`occurrences`, `whole`) and answers with this result
(`docs/mcp.md`): `{"name": "model_export", "arguments": {"path":
"kit.3mf", "format": "3mf", "plates": "one_file", "dialect":
"bambu_studio"}}`. Each file of `file_per_plate` must be a new file in
the folders the agent may write to, or an existing one there with
`"overwrite": true`, checked before any is written.
Without `bodies`, `plates` or `plate` (and no `occurrence`, `occurrences`
or `whole`), `model_export` writes the visible bodies only
([Export of the visible bodies](import-export.md#export-of-the-visible-bodies)):
a Print Regions body's hidden source stays out of the slicer's project;
`"bodies": []` writes every body.
The application's File › Export of a 3MF file sends the same fields
(`plates` or `plate`, `dialect`, `on_bed`, `center`, `drop`;
app/COMMANDS.md *Export and 3D Print*).

The result adds `"plates": [{"id", "name", "path" (null for an empty
plate of a file per plate), "bodies", "pieces", "origin" (where its bed
lies in a file of several plates), "bed" (as an export's `bed`),
"warnings"}]` and `"files"` (the paths written, each once); every body on a
plate takes that plate's settings. Items whose body or occurrence is gone
are left out with a warning. Each placement prints on one plate, its
body's: an occurrence item leaves out the bodies under it
that have an item of their own, or lie under an outer occurrence item, on
another plate, with a warning when that leaves it nothing; the
`print_plates` query's `pieces` and `plate_layout` count alike. A plate
may have [filament changes](#filament-changes-at-print-heights) of its
own, deleted with the plate.

Tests: `core/model-tests/print/src/print_plates_tests.rs` (mock kernel:
items with counts, the settings order, the file, a Bambu-family project of
two plates with the vase mode on its plate, PrusaSlicer's beds, a Cura
file per plate, a plate's layout) and the unit tests of
`core/model/src/print_plates.rs` (the slicers' grids). The moves:
`core/model-tests/print/src/plate_moves_tests.rs` (mock kernel), the ctest
`cli.plate_move` (`tools/cli/tests/plate_move.json`) and
`test_place_on_plate_reports_the_plate_an_item_left` in
`tools/cli/mcp-test.py`.

## Spacing beyond the brims

`core/model/src/exchange/bed.rs`, `first_layer_reach`: the
export's arranger sets the pieces it puts side by side on the bed
([Export by occurrences](import-export.md#export-by-occurrences), the pieces of a
[print plate](#print-plates) and its copies) far enough apart that a
slicer's brim does not join two neighbours (a G-code path conflict on the
first layer). Two neighbours, in a row along X and between rows along Y,
lie apart by the **spacing** plus how far each one's first layer reaches
past it by the settings it prints with (a plate's pieces by the plate's,
profile < plate < component < occurrence < body):

- its brim: `brim_width` plus `brim_separation` (the brim's gap from the
  piece), unless `brim_type` is `no_brim` or `inner_only`; `auto_brim`
  (and no `brim_type` at all) counts, as the slicer adds that brim to
  tall, narrow pieces;
- a skirt of its own (`skirt_per_object` on, `skirts` loops above 0):
  `skirt_distance` plus a nozzle's width (the printer's `nozzle_diameter`,
  else 0.4 mm) per loop;
- the further of the two; 0 without either. A piece of several bodies
  reaches as far as its furthest.

So two pieces with an 8 mm brim lie 8 + 5 + 8 = 21 mm apart, two without
one 5 mm. The rows are wrapped and centred with the brims counted, and
the warning that pieces do not fit on the bed gives their size with them
(`… (they take 300 x 40 mm with their brims): …`).

`export` with `on_bed` (implied by `plates` and `plate`) takes `spacing`:
the clearance in mm between two neighbours beyond their brims, 0 to 1000,
5 when left out, for slicer settings the export cannot see. Refused
without `on_bed` and outside its range.

```json
{"cmd": "export", "path": "kit.3mf", "plates": "one_file", "dialect": "bambu_studio", "spacing": 8}
```

Tests: `core/model-tests/print/src/print_plates_tests.rs` (mock kernel:
two pieces on a plate whose values have `brim_width` 8 written 21 mm
apart, 5 mm with `brim_type` `no_brim`; the copies of an item with a count
not centred as far apart; `spacing` 12 without a brim 12 mm apart; the
refusals).

## Narrow print-in-place gaps

Parts printed in place (a hinge and its pin, a captive part)
fuse when the gap between them is under about 0.3 mm. `interference` finds
bodies that overlap; `print_min_gap` finds those that lie too close where
they do not touch. It is an analysis only: no body, feature or export
changes. The logic is Rust (`print_analysis::gap_candidates`, `gap_kind`,
`face_gap`, the query in `api/print.rs`); the distances are the kernel's
exact ones (`Kernel::measure_between` of the two whole bodies, the same
minimum distance `measure` gives, and for bodies that touch
`Kernel::face_separations`, the same distance between pairs of their
faces).

| Query | Fields | Result |
|---|---|---|
| `print_min_gap` | `bodies` (body uids; empty or left out: the printed bodies at the marker, solids and mesh bodies), or `plate` (a [print plate](#print-plates) by id or name: the printed bodies that print on it; not both), `gap` (mm, greater than zero; left out: the design's user parameter `print_in_place_gap` when it is a length greater than zero, else 0.3 mm) | `gap`, `gap_from` (`query`, `parameter` or `default`), `bodies` (how many were checked), `pairs`: [{`a`, `b` (body uids), `names`, `distance` (mm), `on_a`, `on_b` (the closest points, design coordinates), `touches` (the bodies touch elsewhere: the gap is beside their contact)}], the closest first, `closest` (the smallest distance, `null` without pairs), `touching` (pairs that touch or overlap; their contact is `interference`'s), `unmeasured` (pairs that touch whose faces the kernel could not measure: a narrow gap beside their contact is not ruled out) |

- **Narrow:** a pair whose smallest distance is more than 0.000 001 mm and
  less than the gap by more than 0.000 001 mm. A pair at the gap or
  farther is not reported.
- **Touching pairs:** bodies that touch or overlap are
  counted in `touching`; a body inside the other's material is left at
  that. For the others the faces are measured pair by pair (only faces
  whose boxes lie within the gap of each other): a pair of faces that touch
  or cross is the contact and left out; any other pair narrow by the rule
  above whose faces face each other across air is a gap, and the smallest
  is reported with `touches: true`, its distance and closest points. Faces
  face each other when each one's outward normal at its closest point lies
  within 30° of the line to the other face. So a peg in its hole beside a
  face the bodies lie on together is found (the walls of the peg and the
  hole face each other), while a face that only meets the contact at its
  edge (the side of a block above the face it stands on, the top of a plate
  beside the peg at the hole's rim) is not a gap, and walls of bodies that
  overlap face away from each other and are not either. A face pair that
  touches anywhere is a contact as a whole: a peg leaning on one side of
  its hole has no gap reported on the other. A kernel that cannot measure
  the faces leaves the pair in `unmeasured`.
- **Where:** each body where it is shown in the design, as the other print
  queries place it (its first shown occurrence, else its first one), so a
  plate's occurrence item is measured as assembled. The 3MF export lays
  separate pieces of a plate apart; this query measures the bodies in place.
- **Cost:** only pairs whose boxes lie within the gap of each other are
  measured; their distances are kept by the two bodies' shapes and
  placements, so asking again, with another gap too, measures nothing
  again. A touching pair's faces are kept by the two bodies and the gap
  asked for. Run inside a model job, the query checks the cancel request
  between pairs (`the computation was canceled`).
- **Errors:** a body that is not there at the marker, or a distance the
  kernel cannot measure, answers `{"error": "..."}`; an unknown plate,
  `bodies` with `plate`, a gap that is not greater than zero and unknown
  fields are refused.
- **Print Analysis:** a print analysis' `min_gap` (`{"enabled": true, "gap":
  null}` by default, see [Print analysis](#print-analysis)) asks this query
  for its bodies when it has two or more. The application lists the pairs
  with their distances, draws each gap's closest points and a marker at the
  smallest one, and logs `narrow gaps under 0.3 mm: Body1-Body2 0.20 mm`.
  Without pairs it says no bodies are closer than the gap where they do
  not touch, or, when touching pairs were `unmeasured`, that none was
  found and how many touching pairs could not be checked (the log adds
  `(1 touching not checked)`).
- **Design review:** the rule `min-gap` ([Design review](app-and-agents.md#design-review))
  asks it for the checked bodies of each plate.
- **The gap's parameter:** `print_in_place_gap` is one of the [printed fit
  parameters](#printed-fit-parameters); the query reads it and creates
  nothing.

```json
{"query": "print_min_gap"}
{"query": "print_min_gap", "plate": "Hinge", "gap": 0.4}
→ {"gap": 0.4, "gap_from": "query", "bodies": 2, "closest": 0.2, "touching": 0, "unmeasured": 0,
   "pairs": [{"a": "F2.b0", "b": "F4.b0", "names": ["Pin", "Knuckle"], "distance": 0.2,
              "on_a": [20, 10, 10], "on_b": [20.2, 10, 10], "touches": false}]}
{"query": "print_min_gap", "bodies": ["F9.b0", "F11.b0"]}
→ {"gap": 0.3, "gap_from": "default", "bodies": 2, "closest": 0.1, "touching": 1, "unmeasured": 0,
   "pairs": [{"a": "F9.b0", "b": "F11.b0", "names": ["Plate", "Wheel"], "distance": 0.1,
              "on_a": [112.6, 10, -2.5], "on_b": [112.5, 10, -2.5], "touches": true}]}
```

The second is a wheel lying on a plate with its peg in the plate's hole,
0.1 mm wider all round: the bodies touch, and the gap is the peg's.

Tests: `print_analysis_tests` (the kinds of a gap, the pairs measured),
`core/model-tests/print/src/print_min_gap_tests.rs` (mock kernel: blocks
0.2 mm and 0.5 mm apart and touching ones, the gap from the query, the
parameter or the default, a plate's bodies, the distances kept,
cancellation, the analysis' settings, the `min-gap` rule),
`tools/cli/tests/print_min_gap.json` (the same blocks on the OCCT kernel),
`app/tests/print_analysis.cpp` and `tools/ui-print-gaps-test.sh`.

## Filament changes at print heights

`core/model/src/print_changes.rs`, `document/filament_changes.rs`,
`api/filament_changes.rs`, `print_files/layer_events.rs`: a schedule of
print heights and what happens there on a single extruder: a manual
**change** to another filament (a material with one of its appearances)
or a **pause** (for inserts, magnets, nuts). The design keeps it, the 3MF
export writes it into the slicer's project, and `model_render` and the
USDZ export can show it as print colours. The design's geometry is never
cut or changed for it.

- **Scope: a plate.** A manual change swaps the one filament loaded, so it
  changes the whole layer of every object on the plate. The design's own
  schedule (no `plate`) is that of an export of bodies and of every
  [print plate](#print-plates) without one of its own; a plate may have
  its own (`plate`), which is deleted with the plate. Below the first
  event every part on the plate must print with one filament (one
  material and appearance): a plate whose parts print with several is a
  conflict, which the export reports, writing none of that plate's
  events (several filaments at once are a multi-material print: give the
  bodies their materials).
- **Heights** are millimetres above the print bed (JSON numbers, whatever
  the design's length unit), the bed's Z after the export's turn (a print
  bed face, the automatic orientation) and drop, not the design's Z: in a
  3MF each object is measured from its own lowest point, where the slicer
  lays it; a plate's top is its tallest object's. An export that does not
  put the bodies on the bed (no `on_bed`) measures each object as it is
  written, from its lowest point, as a slicer that drops it onto the bed
  prints it. An event may be placed [at a plane or a
  face](#filament-changes-at-planes-and-faces) instead of a height.
- **Layers.** An event happens at a layer boundary: its height moves to
  the nearest top of a layer (the plate's process: `first_layer_height`,
  then `layer_height`, 0.2 mm each when unset; a tie upwards), never
  within the first layer, which always prints with the plate's own
  filament (the bodies' material and appearance). The slicer gets the top
  of the first layer printed after it (`print_z`), which it assigns to
  that very layer. Variable layer heights are not known to the design.
- **Left out, with a warning:** an event at or above the plate's top, the
  earlier of two events on one layer boundary, a change to a material the
  design does not have, every event of a plate in conflict.
- **Limits:** heights above 0 and at most 2000 mm, one event per height,
  at most 64 events per schedule; a change names a material (and
  optionally one of the design's appearances; the material's default
  when left out) and no message; a pause names no material and may carry
  a message of one line, at most 120 characters.

| Command | Fields | Result |
|---|---|---|
| `set_filament_changes` | `plate` (a print plate's id or name; the design's own schedule when left out); `changes`: the whole schedule, `[{height, kind, material, appearance, message}]` (or `at`, a plane or planar face, and `body` in place of `height`: [at planes and faces](#filament-changes-at-planes-and-faces)) (`kind` `change`, the default, or `pause`); `[]` takes it away (a plate then prints with the design's) | `{"changes"}`, the schedule as kept (events at heights first, upwards, then those at planes and faces in their order); undo step `Set Filament Changes`, `Set Filament Changes of Short`, or `Clear Filament Changes…`, which recomputes nothing; none when nothing changes. Refused: an unknown plate, material or appearance, a height out of range, two events at one height, a change without a material, a pause with one, a message on a change, and the refusals of events at planes and faces (below) |

| Query | Fields | Result |
|---|---|---|
| `filament_changes` | `plate` (id or name; the design's own schedule when left out), `trial` (one event as `set_filament_changes` takes it, not in the schedule: below) | `plate` (`{id, name}` or null), `inherited` (the plate takes the design's), `layer_height`, `first_layer_height` (the plate's process), `start` (the filament the plate starts with: its first body's `{material, appearance, name}`), `choices` (what a change can change to: each of the design's own materials in each appearance it offers, `{material, appearance, name, color}`; Send to Slicer's rows), `changes`: `[{height, kind, material, appearance, message, material_name, color, boundary, print_z, layer, source, place, at, body, places, left_out, warning, found_as, event}]` (`height` the height used: given, or worked out, null when left out; `boundary` the layer boundary it happens at, `print_z` what the slicer gets, `layer` that layer's number from 1; `source` `height`, `plane` or `face`; `place` where it is, in words: `10 mm`, `Plane3`, `a face of Body1`; `at`, `body` and a face's `places` for an event at a plane or face; `left_out` and its `warning` in words, `left_out` also for the earlier of two on one boundary; `found_as` a face an edit renamed, by the name it is found as; `event` the event as the schedule keeps it, to edit and set again; `error` for an unknown material), `notes`, `schedules`: `[{plate, name, events}]` of the whole design; with `trial` also `trial`: `{height, place, body, warning}` |
| `filament_change_preview` | `bodies` (uids; when left out every shown printed body, a [reference wing](solid-features.md#wing-structure-ribs-and-spars) only when a plate has it) | What Send to Slicer draws over the view while its Filament changes section is open: `bands` (`[{color: "#RRGGBB", triangles: [x, y, z, …]}]`, nine numbers per triangle, design mm: each shown placement cut at its plate's layer boundaries in the colours it prints with, as `print_colors`), `rings` (six numbers per segment: where each change's boundary crosses the placement), `notes` (events left out) |

**A trial event.** The `filament_changes` query's `trial` is one event
that is not in the schedule (Filament Change's plane or face picked,
before its OK): the result's `trial` is `{height, place, body, warning}`,
where it would be on the plate (`plate`; the design's schedule when left
out), measured as the schedule's own events are: `height` above the
print bed (null when it would be left out, then with its `warning` in
words), `place` in words and, at a plane or face, the `body` it is
measured from. Nothing changes. Test:
`a_trial_event_gives_its_height_without_changing_the_schedule`.

```json
{"query": "filament_changes", "trial": {"at": "F5", "kind": "pause"}}
→ {"changes": [...], "trial": {"height": 15.0, "place": "Plane1", "body": "F2.b0"}, ...}
```

**Export** (`export` of a 3MF with a `dialect`; the result's
`filament_changes` lists each event written: `{plate, height, print_z,
layer, kind, material, source, at, body}`, `plate` from 0 in the design's
plates' order):

- **PrusaSlicer** (`Metadata/Prusa_Slicer_custom_gcode_per_print_z.xml`,
  as PrusaSlicer 2.9.7 reads and writes it): a `custom_gcodes_per_print_z`
  element per bed (`bed_idx`; bed 0 always, the others with events), a
  `code` per event and the `mode`. A change is a colour change (`type`
  0, M600 from the printer profile) of the plate's extruder (`extruder` 1
  in a project of one filament) with the filament's `color`
  (`#RRGGBB`); a pause is
  `type` 1 with its message as `extra`. A colour change keeps the first
  filament's settings: a warning says so when the two differ in type or
  temperatures. The export writes a colour change and no second filament.
- **The Bambu family** (Bambu Studio, OrcaSlicer, QIDI Studio:
  `Metadata/custom_gcode_per_layer.xml`): `custom_gcodes_per_layer` with a `plate` per
  plate (`plate_info id` from 1), a `layer` per event (`top_z`) and the
  `mode`. Their G-code export leaves colour changes out, so a change is a
  filament change (`type` 2) to the filament's own slot (`extruder` from
  1), which the export adds to the project's filaments, with the slot's
  `color` (its alpha too, when it is kept with one), in
  `MultiAsSingle` mode; a pause is `type` 1. A change to the filament
  already printing changes nothing there: left out with a warning (a
  pause stops for a new spool).
  - *Prime tower off.* When every plate's parts print with one filament
    (the second filament slot is only the manual change's), the project's
    `enable_prime_tower` is written `0` (and named in the process's
    `different_settings_to_system`), with a warning when the design had
    turned it on. With it on, the slicers build a tower for every plate
    of two filaments at the project's `wipe_tower_x` / `wipe_tower_y`
    (per plate; their defaults are a corner of their own printers' beds,
    and the export does not know the tower's depth, which they compute
    from the purge volumes): on a printer of another bed it falls
    outside the printable area, and Bambu Studio and QIDI Studio stop
    with -104 ("G-code outside of the printable area"). A manual change
    needs no tower: the printer purges the old filament in its own
    filament-change G-code, and the tower's other layers would only
    print waste. A project with a plate whose parts print with several
    filaments keeps the slicer's tower.
  - *Filament count.* The slicers count a project's filaments by its
    `filament_diameter` list (its number of entries), and with one entry they
    take a filament change as a colour change, whose G-code their export
    leaves out: a real OrcaSlicer run wrote no change. So a
    project of several filament slots always has `filament_diameter`
    with an entry per slot (1.75, their default, where no slot sets it).
    With two, a `MultiAsSingle` change becomes a tool change of that
    layer, which runs the
    printer's `change_filament_gcode` and writes `T<n>`.
  - *Filament change G-code.* For such manual changes (the prime tower
    off) on a printer without a `change_filament_gcode` of its own, the
    export writes `{if previous_extruder > -1}{if previous_extruder !=
    next_extruder}M600{endif}{endif}`, with a warning: M600 (Marlin's
    filament change, PrusaSlicer's default colour change) at each change,
    not at the print's first filament, for which the slicers run the same
    G-code with `previous_extruder` -1. The
    slicers write the tool change `T<n>` all the same, which a printer of
    one extruder ignores or reports. A printer's own G-code stays. The
    M600 is written only where the change G-code that counts is the
    file's (the rule of the relative extrusion reset below): the
    printer names no system preset of the export's own slicer (no preset
    name, or only a name another member of the family has), or its
    printer block (one kept from an imported project included) lists
    `change_filament_gcode` in `different_settings_to_system`. A printer
    that names a preset of the export's own slicer and does not list it
    keeps the key to that preset (for a printer of several extruders or
    a filament changer, its own tool change): it is not written or
    listed, and there is no warning.
  - *Relative extrusion.* Every Bambu-family export (with changes or
    without): with `use_relative_e_distances` on (the slicers' default
    when the printer does not say) and no line resetting E (`G92 E0`) in
    `before_layer_change_gcode` or `layer_change_gcode`, the export adds
    `G92 E0` as the last line of `before_layer_change_gcode` (where the
    family's own printer profiles keep it), writes
    `use_relative_e_distances` `1` when the printer did not say, and
    names both in the printer's `different_settings_to_system`.
    OrcaSlicer refuses a project with relative E and no reset at each
    layer. Relative E stays, as the prime tower
    needs it; a printer with relative E off is left as it is. This is
    done only where the layer G-code that counts is the file's: the
    printer names no system preset of the export's
    own slicer (no preset name, or only a name another member of the
    family has, which this slicer may lack and then uses its built-in
    defaults), or its printer block (one kept from an imported project
    included) lists `before_layer_change_gcode` or `layer_change_gcode`
    in `different_settings_to_system`. A printer that names a preset of
    the export's own slicer and does not list either keeps both keys and
    `use_relative_e_distances` to that preset: none of them is written
    or listed by this step, so the slicer does not report modified
    G-code the design never set.
- **Cura** keeps no such events in a project (they are post-processing
  scripts of the machine's settings): nothing is written, and a warning
  names each event's layer and height to add in Cura (Extensions, Post
  Processing: Filament Change or Pause at Height).
- **Without a dialect** nothing is written, with a warning.

The slicer emits its printer profile's own filament change and pause
code; the export writes printer G-code only for the Bambu family's
manual changes on a printer without filament change G-code of its own or
of its own slicer's preset (M600, above) and the `G92 E0` of relative extrusion.

**Print colours** (opt in): `model_render`'s `print_colors: true` and the
`export` of a USDZ with `print_colors: true` draw each placement in the
colours of the filaments it prints with by height, in place of the
appearances: the schedule of the plate the body prints on (the design's
without plates), its own filament below the first change, measured along
its print direction (away from its print bed face, else +Z) from its own
lowest point, its triangles cut at the layer boundaries of the changes
(edges drawn there). Both use the same cuts; USDZ writes the first band as
the mesh's material and each other band as a subset `PrintColor_<n>` with
a material `print color rrggbb`. Pauses change no colour. Other formats
refuse `print_colors`.

The design file keeps the schedules as `"filament_changes": [{"plate",
"changes": [...]}]` (`plate` left out for the design's own; an event's
`at` and `body` with it), left out when there are none.

```json
{"cmd": "set_filament_changes", "changes": [
  {"height": 10, "material": "pla_two", "appearance": "blue_pla"},
  {"height": 4, "kind": "pause", "message": "Insert the magnets"}]}
{"query": "filament_changes"}
→ {"plate": null, "inherited": false, "layer_height": 0.2, "first_layer_height": 0.2,
   "changes": [{"height": 4.0, "kind": "pause", "message": "Insert the magnets",
                "boundary": 4.0, "print_z": 4.2, "layer": 21, ...},
               {"height": 10.0, "kind": "change", "material": "pla_two",
                "appearance": "blue_pla", "material_name": "PLA Two", "color": "#0000FF",
                "boundary": 10.0, "print_z": 10.2, "layer": 51, ...}], ...}
```

Tests: `print_changes` (validation, layer rounding, the events placed,
the triangles cut into bands), `core/model-tests/print/src/filament_change_tests.rs`
(mock kernel: the two-colour box edited, undone, redone, saved and
reopened; each slicer's file read back; a rotated print bed; two bodies
sharing a plate and a conflict; a plate's own schedule; `model_render`'s
and USDZ's print colours).

### Filament changes at planes and faces

An event's place is either a `height` (as above) or `at` a
plane: a construction plane (`"F5"`), an origin plane (`"xy"`, `"xz"`,
`"yz"`) or a planar face of a body (`{"body": "F2.b0", "face": "F2:end(…)"}`),
by the model's usual [references](core.md#references-to-geometry) (a face found again after
edits, as other references are). Its height is worked out whenever it is
asked for, so it follows the model: a change at the top of a base stays
there when the base gets thicker, at a construction plane when its offset
changes.

- **Measured from a body**: along the print direction (the bed's normal
  after the export's turn) from the lowest point of the body it is measured
  from to the plane. That body is the face's own for a face; for a plane
  the one the event names (`body`), else the plate's first body (a print
  plate's first item; the design's first printed body as the design places
  them for the design's own schedule, in an export the first body written
  on the plate). In an export each object is measured from its own lowest
  point, as the slicer lays it on the bed; the query and the print colours
  measure the body's first shown placement in the design, turned by its
  print orientation (else as designed). A construction plane of the body's
  own component, or of the root, is taken where that component and the
  body's placement put it.
- **Left out, with a warning in words** (the plate's warnings, the
  query's `warning`, the export's `warnings`), never moved: a plane or face
  that is not level in the print orientation (*the filament change at
  Plane3 is not level in the print orientation, so it is left out*: after
  the automatic orientation picked another bed face, for example), one that
  is gone or not flat, one at or below the bottom of its body, a
  plane of another component than the body (but the root's), a body not
  printed on the plate.
- **Several objects on a plate**: the change is the plate's, written once
  at the height of the body it is measured from, on that layer for every
  object. When another object of the plate stood at another level in the
  design (an export on the bed lays each piece on the bed itself), the
  export says so once per plate: *Plate 1: the filament changes at planes
  and faces are measured from Body1, and other objects of the plate stand
  at other levels: each change happens on the same layer for all of them*.
- **Auto Fix**: a face an edit renamed is found again under its new name
  (as a feature's reference is), and the query's row says so
  (`found_as`); [`auto_fix`](core.md#auto-fix) of every feature (no `features`)
  writes the names found into the schedules, in its one undo step
  (`Auto Fix Filament Changes` when no feature changes), counted in its
  result's `filament_faces` and message (`the face of a filament change
  found again`).
- **Whole sentences**: each warning and refusal is one sentence for each
  kind of event (a change, a pause) and place (a height, a plane by its
  name, a face of a body), so that each translates whole
  (`docs/translations.md`); the place is never a phrase put into another
  sentence.
- **Validation**: an event has a `height` or an `at`, not both; `body`
  only with `at` (a face's own body for a face); `at` must be a plane or a
  planar face at the timeline marker when it is set, and a named body a
  solid or mesh body; one event per plane or face (and body). Events at
  heights come first, upwards, then those at planes and faces in their
  order.
- **Texts** name planes by their names in the timeline and the browser
  (`Plane3`, an origin plane `XY`) and faces by their bodies (`a face of
  Body1`), never by topological names or coordinates; a face's `places`
  give agents and the hover the face.

```json
{"cmd": "set_filament_changes", "changes": [
  {"at": "F5", "material": "pla_two", "appearance": "blue_pla"},
  {"at": {"body": "F2.b0", "face": "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"},
   "kind": "pause", "message": "Insert the nuts"}]}
{"query": "filament_changes"}
→ {"changes": [{"height": 12.0, "source": "plane", "at": "F5", "body": "F2.b0",
                "place": "Plane1", "boundary": 12.0, "print_z": 12.2, "layer": 61, ...},
               {"height": 40.0, "source": "face", "place": "a face of Body1",
                "places": [{"kind": "face", "body": "F2.b0", "name": "F2:end(…)"}],
                "left_out": true, ...}], ...}
```

Tests: `core/model-tests/print/src/filament_change_tests.rs` (mock kernel:
a change at a construction plane follows its offset, one at a face follows
the body's growth, a plane not level in the print orientation is left out
with its warning, two bodies at different levels warn once, save and
reopen keep the references; the Bambu-family and PrusaSlicer events carry
the plane's height and move with it); `print_changes` (the references'
validation, the ring's segments).

## Print jobs: geometry only or a print project

A slicer's 3MF (`export` with `dialect`) is delivered in one
of two ways, decided by what is chosen, not by a switch:

- **Geometry only** (`"delivery": "geometry"` in the result): nothing is
  chosen (every body's material None, which a body has when neither it
  nor a component up its path has one; no printer or process profile; no
  print value set on the design, a component, an occurrence, a body or a
  plate; no slicer key of the design's; no filament change at a print
  height). The file carries the geometry, the placements, the core 3MF
  colours and each part's filament slot, slot 1 (MitCad keeps no slot
  number of a body's own), in the Bambu family's
  `Metadata/model_settings.config` (with the print plates and their
  objects when the plates are sent) or PrusaSlicer's
  `Metadata/Slic3r_PE_model.config`, and no project settings: no
  `project_settings.config` or `Slic3r_PE.config`, no stand-in printer,
  process or filament, no machine G-code. The receiver keeps its own
  printer, process and filaments. Cura's parts carry `cura:extruder_nr`
  0 and nothing else. OrcaSlicer's file names MitCad as its `Application`
  instead of the Bambu family's and has the metadata `orca_published` `1`
  (a 3MF that brings no settings on purpose), as OrcaSlicer announces a
  file of the family without settings as one of an older version. Bambu
  Studio and QIDI Studio say so of every 3MF without settings, whatever
  it names.
- **Print project** (`"delivery": "project"`): anything chosen sends the
  printer, process and materials chosen with their overrides, as
  [Export to a slicer](#export-to-a-slicer) describes. A project names
  every filament it uses: the
  slicer's project format has one list of filaments for the whole
  project and a slot number per object, so it cannot leave one body to
  the slicer's own filament while it sends materials for the others.

`export`'s `print_materials` is the print job's material per body (uid or
name): a material id, or `null` for "None (slicer's own)". A body not
listed prints with the design's material. A map with some bodies `null`
and others not is refused in plain words (`The slicer's project format
cannot leave one body to the slicer's own filament while it sends
materials for the others. …`). The job's choice changes nothing in the
design.

The **`print_job`** query answers what a job sends, before Send:

| query | fields | answer |
|---|---|---|
| `print_job` | `bodies` (uid or name, in the list's order), `dialect` (the slicer), optional `materials` (the job's choices so far per body: a material id or `null`; bodies not listed take the design's material, their own or their component's, else `null`; unless every body is listed, a mixed list is made sendable: the bodies without a material take the first body's, so that the list shows what is sent), optional `choose` (`{"body", "material"}`: a choice in the list; without `body` it is Set to all), optional `occurrences` (per body the occurrences picked, as the export takes them; else those shown), optional `plates` (`true`: the design's print plates are sent, not `bodies`, below) | `delivery`, `status`, `bodies`, `common`, `printer`, `process`, `notes`, `left_out`, `settings_notice`, `capabilities`, and `refused` for a refused choice (below) |

The rules of `choose`: Set to all gives every body the material (or
`null`: the way back to geometry only). A material chosen for one body
while every body is `null` goes to every body; with materials chosen,
only that body changes. One body set to `null` while another carries a
material is refused: the answer's `refused` says why in words (no names
or ids) and the materials stay as they were.

The answer: `delivery` (`geometry` or `project`), `status` (`receiver`:
geometry only, the receiver's own settings; `complete`: a printer, a
process and every material chosen; `partial`: some parts come from the
receiver's defaults, or the destination leaves chosen settings out),
`bodies` (`body`, `name`, `material`, `material_name`), `common`
(`{"material", "mixed"}`: the job-level value, the material every body
has or `mixed`), `printer` and `process` (`{"chosen", "name"}`), `notes`
(in words, what comes from the receiver's defaults: no printer, a printer
with only MitCad's own settings, no process), `left_out` (in words, the
chosen settings the destination does not take), `settings_notice` and
`capabilities` (`project`, `printer`, `materials`, `sends`, `note`).

`settings_notice` is true for geometry only to Bambu Studio and QIDI
Studio: they say themselves, whenever they open a 3MF without settings,
that they load only its geometry, and nothing in the file prevents it.
Tell the user that this is expected. It is false for every other slicer
and for a print project.

The delivery is by the export's rule on the settings the export reads
(`Document::job_settings`): each body at the occurrences it is sent at,
and the design's filament changes and pauses, which make a project too.
With `plates` it is that of an export of the plates: every body the
plates print, with its plate's own values and filament changes; its
material is the design's unless `materials` gives it one (`null` for
every body the plates print after None and Set to all), and `bodies`,
`common` and `choose` stay about the bodies listed. One case differs: a
filament change above the top of the print is left out only when the
export has made the meshes, so that a file with nothing else chosen is
then geometry only.

```json
[{"query": "print_job", "bodies": ["Body1", "Body2"], "dialect": "bambu_studio"},
 {"query": "print_job", "bodies": ["Body1", "Body2"], "dialect": "bambu_studio",
  "choose": {"body": "Body1", "material": "pla"}}]
```

The export then takes the list as `"print_materials": {"Body1": "pla",
"Body2": "pla"}`.

**UltiMaker Cura** gets no project stacks: `capabilities` are `sends`
`["geometry", "extruder_slots", "process_values"]` with `printer` and
`materials` false and a `note` that Cura uses the printer and materials
chosen in Cura. Each body's slot is its object's `cura:extruder_nr`
(0-based) and its process values its per-model settings. A chosen
printer, materials, or process values Cura has no per-model setting for
are listed in `left_out` and in the export's `warnings`.

Tests: `core/model/src/print_files/delivery.rs` (the list's rules, the
status, Cura's capabilities), `core/model-tests/print/src/print_send_tests.rs`
(geometry only for every slicer, what OrcaSlicer's file names as its
writer, a job's material making a project with the stand-in printer's
warning, the mixed job refused, the `print_job` query's rules, Cura's
subset, a plate sent as geometry, the query's delivery the same as the
export's for bodies, occurrences and plates),
`tools/ui-print-send-material-test.sh` (what the panel says of the
slicer's notice).

## Print service check

A component library may say that its components, or some of them, are
not for print services: their authors do not allow their parts to be
printed as a service. The manifest's `non_printable` says it, on the
library (every component) or on a component (over the library's, also
`false` to allow one component of a non-printable library); it is set by
hand only, never inferred ([docs/libraries.md](../../../../docs/libraries.md),
"Not for print services"). Everything is printable by default.

- **The design keeps it.** A part inserted from such a library (linked or
  a copy) records `"non_printable": true` in its `library` record
  ([Library parts](linked-designs.md#library-parts)), and so does a BUILD source's record
  in `library_sources`; a printable part's record leaves it out. It is
  copied when the part is inserted or updated (`update_library_parts`,
  another version or row takes the flag of that version), so that it
  holds when the design opens without the library, and it goes with the
  part when the part's design is copied out (an unlinked copy, Save
  Component as Design of a component that holds it), as the licence does.
  The `library_parts` query's `library` and `library_show`'s components
  (`non_printable`, the component's else the library's) give it.
- **It belongs to the component, not the design.** The bodies of such a
  component and of every occurrence of it, also nested in a subassembly
  and also a BUILD part made of such a source, are not for print
  services; the design, its own bodies and the other components stay
  printable. A design is never non-printable as a whole.
- **It stops only print services.** The user's own export and Send to
  Slicer are not affected. MitCad has no print service upload; one
  must ask `print_service_check` and send only the printable bodies: the
  non-printable parts' bodies are left out (the upload is refused when
  only such bodies were chosen), and the user is told in words which
  parts were left out (the answer's `message`;
  [docs/print-service.md](../../../../docs/print-service.md)).
- **The component's properties** show the read-only row `Library/Print
  service` = `Not for print services` for such a part (nothing for a
  printable one); Insert from Library and the Build tab's pickers say
  "Not for print services" in a component's details.

| Query | Result |
|---|---|
| `print_service_check` | Optional `bodies` (uids) and `components` (uids or names, or `{"component", "occurrence"}`, as the `properties` query takes them: a component's bodies with its sub-components'); every body of the design when both are left out. Answers `printable` and `not_printable` (body uids), `bodies` (one per body: `body`, `name`, `component` and `component_name` (none for the root's), `printable`, and `places`, one per occurrence path that places it: `path` (`O1/O4`, none for the root's), `path_name`, `printable`, and for a place that is not printable `component`, `component_name` and `library` of the part that forbids it and its `message`), `parts` (each non-printable part's placement once: `component`, `component_name`, `occurrence` (its path by names), `library`, `designation`, `license`, `message`), `components` (those asked for) and `message` |

A body is not printable at a place when its own component, or a component
its occurrence path passes through, is a non-printable library part, or
when a placed part of a non-printable source made it; a body counts as
`not_printable` when any of its places is. The messages name the part,
where it is placed and its library, without ids: `Square pin (TP 1
M4x16) at Bracket:1/TP 1 M4x16:1 from the library test-pins: not for
print services`; the answer's `message` says how many bodies may go:
`All 3 bodies may be sent to a print service.`, `1 body of 3 is not for
print services and is left out: ... . The other 2 may be sent to a print
service.`, or, when none may go, `The body may not be sent to a print
service: ...` and `None of the 2 bodies may be sent to a print service:
...`.

Code: `core/model/src/document/print_service.rs`
(`Document::non_printable_record`, `Document::print_service_block`),
`core/model-api/src/print_service.rs` (the query), the manifest's field
in `core/vcs/src/library/manifest.rs` (`Manifest::non_printable_of`).
Tests: `core.model.links`
(`core/model-tests/links/src/print_service_tests.rs`: the record kept
when saved and opened without the library, a copy and a component saved
as a design keeping it, an update taking a version's flag, the query per
body with a nested occurrence, a chosen body and component, the
properties row), `core.model.build-frames`
(`core/model-tests/build-frames/src/print_service_build_tests.rs`: a BUILD
part of a non-printable source left out, its source's record kept without
the library) and `core.vcs` (`core/vcs/src/tests/library_print.rs`:
the library's flag, a component's override both ways, a malformed flag
refused).

## A body's print orientation

`core/model/src/document/print_bed.rs`: how a body lies on
the print bed is a body property its design carries, a library design's
included. It is either the body's [print bed face](#print-bed-faces)
(a planar face by its topological name, which follows the body's edits)
or a **direction** in the body's own coordinates (the component's
coordinates its shape is modelled in) that points down onto the bed. A
direction needs no face: where the design's options (its parameters,
configuration rows or options of a library design) change the body's
faces, it stays the same side down. A body has one or the other; neither
is none, and then the export orients the body itself ([the automatic
orientation](#centered-dropped-and-oriented-on-the-bed)).

| Command | Fields | Result |
|---|---|---|
| `set_print_orientation` | `uid` (body), `face` (a planar face of the body at the marker by its topological name) or `down` ([x, y, z], any length; not both); neither takes the orientation away | `print_orientation` as the `bodies` query gives it (null when taken away); undo step `Set Print Orientation of Body1` / `Clear Print Orientation of Body1` unless nothing changes; it recomputes what `set_print_bed_face` recomputes: print-shaped and print-bridged holes and splits for the print bed |

```json
{"cmd": "set_print_orientation", "uid": "F2.b0", "down": [0, 0, 1]}
→ {"print_orientation": {"down": [0.0, 0.0, 1.0]}}
{"cmd": "set_print_orientation", "uid": "F2.b0", "face": "F2:end(r{c1})"}
{"cmd": "set_print_orientation", "uid": "F2.b0"}
```

- **Refused**: a body that is not there or is no solid or mesh body (`Body2
  is no solid or mesh body: it is not printed`), a direction without a
  length (`the direction down onto the print bed must have a length`),
  both fields (`give the print orientation either as a face or as a
  direction down`), and a face as `set_print_bed_face` refuses it.
- **One orientation**: a face replaces a direction and a direction a
  face; `set_print_bed_face` sets the face the same way, and its null
  takes either away. The direction is kept as a unit vector.
- **It follows the body**: a face as every face reference does, and a
  direction where a Move/Copy, an Align or a body transfer turns the body,
  so that the same side is down ([Directions of a moved
  body](solid-features.md#directions-of-a-moved-body)).
  `down` is the direction on the body as it lies at the marker; a
  print-shaped hole and a split for the print bed take it as it is on the
  body before them. The pieces of a split take their body's direction, and
  a piece that is moved then takes its own turn.
- **The `bodies` query** gives `print_orientation`: `{"face", "faces"}`
  for a face (beside `print_bed_face`), or `{"down": [x, y, z]}`
  for a direction, with `"error"` when it cannot be used (the face's
  reasons; `a surface body is not printed` for a direction too); left out
  without one.
- **The design file** keeps a direction with the body as `"print_down":
  [x, y, z]` (left out without one), as the body lay before the features
  that move it; a file with a direction without a
  length, or with both `print_down` and `print_bed_face`, is not read.
  The comparison of versions lists it with the body.
- **Where it is used**: wherever a print bed face lays a body on the bed,
  a direction does the same: the export `on_bed` (3MF, STL and OBJ; a
  piece turns so that the direction where its placement puts it points
  straight down, its lowest point on the bed; `bed.face` and an object's
  or choice's `face` are null for a direction, `body` names it), [Export
  by occurrences](import-export.md#export-by-occurrences), [Print bed face
  chosen](#print-bed-face-chosen) (`bed_face` names the body
  and its placement, whichever it has), the [print plates](#print-plates)
  and `plate_layout`, print-shaped and print-bridged holes (away from the
  bed is against the direction), [splits for the print
  bed](#split-for-the-print-bed-split_for_bed), filament changes, the
  design review's `no-bed-face` and overhang checks, Save As Mesh's
  on-the-bed choice and Print Analysis' render overlay (`model_render`).
  Print Analysis takes it
  when it is given no bed face: `print_overhangs` without `down` and
  `bed_face`, and a kept print analysis whose `bed_face` is null, print
  along the direction (in design coordinates, where the body is analysed
  from) when the one analysed body with a usable print orientation has a
  direction, else along the design's −Z; a face is the
  analysis' own `bed_face`, which the application fills in from it.
- **Inserted designs**: a copy keeps its bodies' orientations (a face
  named after the copy's feature). A linked design (a file or a library
  part, also with options) gives each linked body its source body's
  orientation as a direction in the linked body's coordinates (a face by
  its outward normal there, as the linked body's faces are named anew),
  when the linked body has none of its own: one set on it in the holding
  design stays when the link is read again. A design linked as its one
  component gives them in that component's coordinates, also where its root
  turns the component; a link with its sketches made before that took the
  direction as the root has it, and takes the right one when its file is
  next read. A component replaced by a link to the design it is saved as
  ([Saving a component as a
  design](linked-designs.md#saving-a-component-as-a-design)) keeps its
  bodies' orientations as directions (a face by its outward normal), each
  turned as the body is placed in the component, so that the same side
  stays down; reading the link again leaves them so. A face renamed since
  it was assigned counts as long as the body finds it; one that is gone or
  not planar gives no direction, in either link. A piece or pin of a [Split
  for the print bed](#split-for-the-print-bed-split_for_bed) without an
  orientation of its own brings the one it takes from the split body, into
  either link.
- **Bodies frozen into a saved component** ([Saving a component as a
  design](linked-designs.md#saving-a-component-as-a-design)) keep the side
  they have down: a print bed face by the copy's name of it, else as a
  direction, and so a Split's piece the orientation it takes.
- **Pasted bodies** ([`copy_bodies`](solid-features.md#copy_bodies)) keep
  their orientations: a face as the same face, a direction turned with the
  shape.

The application: the Make tab's body card shows and sets it (**On the
bed**, **Lay Flat**, [app/COMMANDS.md](../../../../app/COMMANDS.md)); the
Browser's tooltip of a body with a direction says *Printed with a chosen
side down*. MCP: `set_print_orientation` and the 3D printing guide.

Tests: `core/model-tests/print/src/print_orientation_tests.rs` (a
direction set, replaced by a face and back, cleared, saved and read back,
refused; a 3MF export laying a block upside down, on its side and on a
face; a parameter of the design changed keeps the orientation, face and
direction, and the export lays the new shape so; a print plate's layout;
Print Analysis' direction), `core/model-tests/links/src/inserted_print_orientation_tests.rs`
(a linked design brings a direction and a face as directions, one set
here stays; a copy keeps both; a turned body's direction, and a face renamed
by a sketch edit, when their component is replaced by a link; the pieces of
a Split for the print bed in both links; a component made from a body, saved
as a design),
`core/model-tests/analysis/src/thread_joint_placed_7255_tests.rs` (a linked
design's one component turned in its root) and `app/tests/print_analysis.cpp` (the
overhang query without a direction).

## Printed fit parameters

The Thread, Gear, Pulley, Bearing, Hole and Split for Print Bed panels
offer ordinary user parameters for different printed fits. Their names,
defaults, fields and comments come from one table in
`core/model-leaves/src/print_fits.rs`:

| Parameter | Panel field | Default |
|---|---|---|
| `thread_radial_clearance` | modelled thread `radial_clearance` | 0.1 mm |
| `thread_flank_clearance` | modelled thread `flank_clearance` | 0.1 mm, at most what each thread's pitch takes (see the thread's `flank_clearance`) |
| `shaft_bore_clearance` | seated gear or pulley `bore_clearance` | 0.2 mm |
| `gear_backlash` | gear `backlash` | 0.2 mm |
| `bearing_radial_clearance` | printable bearing `radial_clearance` | 0.4 mm |
| `bearing_axial_clearance` | printable bearing `axial_clearance` | 0.4 mm |
| `bearing_element_gap` | printable bearing `element_gap` | 0.6 mm |
| `bearing_fit_clearance` | printable bearing `fit_clearance` | 0.5 mm |
| `press_fit_interference` | press-fit hole `press_fit.interference` | 0.1 mm |
| `print_in_place_gap` | none: Print Analysis' narrow gap reads it ([Narrow print-in-place gaps](#narrow-print-in-place-gaps)) | 0.3 mm |
| `hole_roof_sag` | flat-roofed hole `roof_sag` | 0.4 mm |
| `connector_clearance` | split for the print bed `clearance` ([Split for the print bed](#split-for-the-print-bed-split_for_bed)) | 0.15 mm |

An explicit feature-field expression referencing one of these names
creates the missing user parameter with its default, unit and a comment
describing the fit and the printer quality that affects it. Creation and
`add_feature` or `edit_feature` share one undo step: undo removes both,
redo restores both, and a rejected command leaves neither behind.
Previews use a private definition-state copy; canceling a panel adds no
parameters. An applied feature with a geometry error keeps the parameters
its definition uses, like other applied features.

An existing parameter always wins: its value, unit and comment stay as
they are. Features bind parameter IDs, so renaming keeps their references;
the next explicit use of the old default name creates a new parameter.
Deleting an in-use parameter is refused as for any other user parameter.

Omitted fields keep their JSON API defaults. Numeric definitions,
files and imports acquire no fit parameters merely by opening or
recomputing. Plain Hole has no clearance field of a fit; its Press Fit
offers `press_fit_interference` in Interference, and its Flat Roof print
shape `hole_roof_sag` in Roof Sag.

| Query | Fields | Result |
|---|---|---|
| `printed_fit_parameters` | | the table above as an array, one entry per parameter: `name`, `field`, `features`, `value` (millimetres), `unit` and `comment`. It changes nothing in the document |

```json
{"query": "printed_fit_parameters"}
```

The panel's `evaluate` query can pass `"printed_fits":true` to evaluate
not-yet-created fit names against a temporary parameter copy. Without
that opt-in, unknown names remain errors. Definition-based `gear_values`,
`pulley_values` and `bearing_values` also understand these prospective
defaults; none of these queries changes the document.

Tests: `print_fits::tests`, the shared `tools/ui-scripts/printed-fits.mitcad-ui`
workflow and `app.ui-macos-native-print-fits`.

## Bodies that differ from their component

`core/model-api/src/body_notes.rs`: the Make tab marks the
Browser rows of the bodies whose material or print settings differ from
their component's.

| Query | Fields | Result |
|---|---|---|
| `make_differences` | | the bodies that differ, each `{body, name, material, print}`: `material` the name of the body's own material when it is not the one its components give it in one of its placements (the nearest component's default up the occurrence path, else the root's, else the built-in default, as `body_material` takes it), null when it has none of its own or the same; `print` what the body itself sets of its print settings, in its property sets' order: a printer or process value by its plain name (`Walls`), a profile choice as `Printer profile` or `Process profile`, a slicer's own key with the slicer's name (`Print Filament` is the material's and is not listed). A body with neither is left out; a design without such bodies gives `[]` |

```json
{"query": "make_differences"}
→ [{"body": "F2.b0", "name": "Body1", "material": "ABS",
    "print": ["Walls", "Process profile", "gcode_comments (PrusaSlicer)"]}]
```

The values a body sets are those of [A body's own values from the Make
tab](#print-profiles). Test:
`the_bodies_whose_material_or_print_settings_differ_are_listed`
(`core/model-tests/analysis/src/body_note_tests.rs`).

## Bed surface and nozzle variants

`core/model/src/print_files/bambu.rs`: what a print project
of the Bambu Studio family needs beyond the presets it names, for a
printer of two extruders whose presets keep values per nozzle variant
(the slicer refused to slice a project without them).

- **The bed surface** is the printer's `bed_type` (Bed surface, in the
  Printable space group): `cool`, `engineering`, `high_temperature`,
  `textured` or `adhesive_cool` ("Cool plate" … "Adhesive cool plate"),
  each the surface whose plate temperatures a filament keeps
  (`cool_plate_temp` … `adhesive_cool_plate_temp`). It is the project's
  `curr_bed_type` (`Cool Plate`, `Engineering Plate`, `High Temp Plate`,
  `Textured PEI Plate`, `Supertack Plate`; QIDI Studio has no adhesive
  cool plate) and comes back on import; it is no preset's setting, so no
  entry of `different_settings_to_system` names it and no part's settings
  carry it. Parts on different surfaces give the first part's, with a
  warning (the project has one). A printer that sets none gets the first
  of the textured, high temperature, engineering, adhesive cool and cool
  plate on which every filament has a temperature above 0 in the first
  layer and the others: the slicers' own default is the cool plate, on
  which many materials keep 0 (they do not print there). A surface on
  which a filament keeps 0, or filaments with no surface they all print
  on, are warnings with the temperatures' keys (then nothing is
  written), and a surface the slicer does not have is the conversion's
  warning (the slicer keeps its own).
- **The filaments' entries:** Bambu Studio's projects get
  `filament_self_index` (the slots numbered from 1, one entry per slot as
  every list across filaments has), by which the slicer finds each
  filament's values per nozzle variant beside
  `filament_extruder_variant`; OrcaSlicer and QIDI Studio only when the
  design kept it.
- **The process's values per nozzle variant:** a process whose preset
  keeps `print_extruder_id` and `print_extruder_variant` of more than one
  entry has its speeds and accelerations (the process keys the export
  writes as lists) written once per variant: the design keeps one value
  of each. The purge multiplier stays a list per extruder. A list of
  another length, or variant lists of different lengths, is a warning
  with its keys.

```json
{"cmd": "edit_print_profile", "id": "duo", "values": {"bed_type": "adhesive_cool"}}
{"cmd": "export", "path": "kit.3mf", "plates": "one_file", "dialect": "bambu_studio"}
```

Tests: `a_two_extruder_project_names_its_bed_surface_filaments_and_variants`
(`core/model-tests/print/src/slicer_project_form_tests.rs`),
`the_bed_surface_is_the_bambu_family_s_bed_type` (`print_keys::tests`) and
`cli.h2d_project_settings_reported` (the reported four-plate design, when
the test files are there).

## Infill Zones: infill_zones

An `infill_zones` feature gives zones of a solid or mesh body infill
densities of their own, for the slicer. The feature changes no geometry:
the body stays as it is. A print strength study's
[`use_simulation_infill`](simulation.md#simulation-an-optimized-infill)
makes it, a 3MF import of a slicer's modifier volumes makes it, and it can
be written with `add_feature` and `edit_feature`. Code:
`core/model/src/features/infill_zones.rs` (the feature),
`core/model/src/document/infill_zones.rs` (which zones count),
`core/model/src/print_files/infill_zones.rs` (the export),
`core/3mf/src/modifiers.rs` (the slicers' formats).

```json
{"cmd": "add_feature", "def": {"type": "infill_zones", "body": "F2.b0",
  "zones": [{"density": 40, "share": 0.25,
             "vertices": [[0, 0, 0], [10, 0, 0], [0, 10, 0], [0, 0, 10]],
             "triangles": [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]}]}}
```

| Field | Value |
|---|---|
| `body` | a solid or mesh body |
| `zones` | 1 to 20 zones, in order: where two overlap the later one counts |
| `zones[].density` | the infill density, 0 to 100 % |
| `zones[].share` | its part of the infill's volume, 0 to 1, for the estimate; left out, worked out from the zones' volumes |
| `zones[].vertices`, `zones[].triangles` | a closed mesh facing outwards, mm in the body's component's coordinates |

It is refused in words: no zone or too many, a density or share out of
range, a mesh that is not closed or faces inwards ("zone 2: its mesh is not
closed"), a body that is neither a solid nor a mesh body.

**Which zones count.** The body's last Infill Zones feature that is built,
not suppressed and before the timeline marker. Outside its zones the
body's own `fill_density` stays. The zones go with the body and its plate;
they stay where they were made when a later feature changes the body.
`print_settings` of the body gives them as `infill_zones`
(`{feature, name, zones: [{density, share}], mean}`), and `print_estimate`
counts them and gives the same per body.

**Shown in the view.** The build keeps contour lines of the zones as the
feature's inputs (`feature_inputs`, `edges`), of every zone but the first
when there are several (the first is most often the whole part); a preview
gives them as `support_outlines`. The timeline's entry has `infill_zones`
(`{body, densities}`).

**The 3MF export** with a `dialect` writes each zone as the slicer's
modifier volume, which sets the density alone:

| `dialect` | The zone | Its density |
|---|---|---|
| `prusaslicer` | a `<volume>` of the object with `volume_type` `ParameterModifier` in `Metadata/Slic3r_PE_model.config` | `fill_density` |
| `bambu_studio`, `orcaslicer`, `qidi_studio` | a mesh object of its own, a `<part subtype="modifier_part">` in `Metadata/model_settings.config` | `sparse_infill_density` |
| `cura` | a mesh object with `cura:infill_mesh`, its place in the order in `cura:infill_mesh_order`, no walls, top or bottom of its own | `cura:infill_sparse_density` |

The keys are those the slicers take (the formats are described in
`core/3mf/src/modifiers.rs`). A 3MF without a dialect is written without
the zones and says so in the export's `warnings`; STL and OBJ have none.

**Read back.** A 3MF import takes modifier volumes that set an infill
density out of the bodies and makes them Infill Zones of the body they
belong to, in the import's undo step; zones the feature refuses (a mesh
that is not closed) are left out with a warning.

Limits: in the Bambu family's slicers and in Cura a modifier also changes
another part it overlaps in the same object, and a zone may reach a voxel
outside its body; a modifier volume without an infill density is read as
before.

Tests: `core/model-tests/print/src/infill_zones_6068_tests.rs` (every
dialect written and read back, import, estimate, print settings),
`core/3mf/src/tests.rs`, `ui-simulate-optimize-infill`.

## Bodies sent as one part

`export` with `"merge": true` (3MF and STL; Send to Slicer's Merge into
One Part) writes the bodies as one part: a 3MF file's bodies are one
object of one part with one mesh, an STL file's one mesh. The solid
bodies, each at every placement written, are joined as Combine's Join
joins them (the kernel's union, within the design's join tolerance when
it has one, or the widest that a copied component of the bodies
[keeps](solid-features.md#join-tolerance-of-imported-designs)); bodies that do not touch stay apart in the mesh, still one
part. The join is the export's alone: the design's bodies and their
shapes stay as they are. Mesh bodies, surface bodies and solids the union
cannot take go into the part as they are (a body the union of all fails
on is left out of it one at a time), each with a warning
`<body> goes into the one part as it is, not joined: <why>`. On the print
bed the part is one piece: it lies on a print bed face as an occurrence
sent whole does (a piece with several faces lists its `choices`, and
`bed_face` chooses one), else by the automatic orientation, and
`center` and `drop` apply to it. Colours stay as shown: a joined face
takes its body's face colour, else its body's, and a triangle whose
colour is not the part's carries its own. With a `dialect`, the part
prints with one material: bodies whose print settings (with
`print_materials`) name different materials are refused, and the part
takes the first body's settings. The support marks of a joined body are
not written, nor with `print_textures` its print appearance
([Print appearances](#print-appearances)): the union's faces are smooth (a
warning says so); a body that goes in as it is keeps its relief. The
[infill zones](#infill-zones-infill_zones) of every body in the part are
written as the part's, where the design places them. Not with `whole`, nor
with `plates` or `plate` (print plates keep their own pieces).

The result's `merged` says what was done: `name` (the part's, the file's
name), `joined` and `joined_names` (the bodies in the union), `apart`
(`{body, name, reason}` of each body that went in as it is), `triangles`
and `volume` (mm³, 3MF) of the part. `bodies` and a 3MF file's `meshes`
still list each body written.

```json
{"cmd": "export", "path": "Design.3mf", "format": "3mf", "bodies": ["F2.b0", "F4.b0", "F6.b0"],
 "on_bed": true, "merge": true, "dialect": "bambu_studio"}
```

Tests: `bodies_sent_as_one_part_are_one_object_of_one_part_and_the_design_stays`,
`a_mesh_body_and_solids_the_union_cannot_take_go_in_as_they_are` and
`one_part_prints_with_one_material_and_only_3mf_and_stl_take_it`
(`core/model-tests/print/src/merge_one_part_5564_tests.rs`).

## A print project's nozzle type

`core/model/src/print_files/bambu.rs` (`preset_printer_values`): a Bambu
Studio print project's `nozzle_type`. The slicer
lays the file's keys over its built-in defaults, whose nozzle type is
undefined (a nozzle of hardness 0); a key the file leaves out is not
always filled from the printer's installed preset (the slicer's command
line left it at the default), and a filament whose `required_nozzle_HRC`
is above 0 is then reported on every plate as harder than the nozzle.
Bambu Studio up to 02.08.03 reads the key; from 02.08.04.57 on it is an
obsolete key the loader drops, and its printer presets do not have it. The
key stays written when the design's printer or the preset has it.

- A printer that keeps `nozzle_type` (in its kept block, `raw`, or its
  Bambu Studio keys, `slicer`) writes its own.
- A printer that does not (one imported from a preset that did not have
  it) gets the value of Bambu Studio's own preset of the printer, found
  among the installed slicers' data folders as for its extruders
  (`printer_settings_id`, else the profile's name, the kept block's
  preset or its base, else its `printer_model`;
  `installed::printer_preset_values`), as the preset gives it (an entry
  per nozzle variant). It is the preset's value, so the printer's entry of
  `different_settings_to_system` does not name it. The keys taken this
  way are `print_files::PRESET_PRINTER_KEYS`.
- Neither, and a filament needs a harder nozzle than 0: a warning with the
  key `nozzle_type` ("the printer's settings do not say its nozzle type,
  …: import the printer from the slicer again"), only when no installed
  preset of the printer is found. A preset found without the key is a
  slicer version that does not read it: no key and no warning.

OrcaSlicer and QIDI Studio projects are not changed.

Tests: `a_two_extruder_project_gets_its_nozzle_type_from_the_slicers_preset`
(`core/model-tests/print/src/slicer_project_form_tests.rs`),
`a_printers_preset_values_are_read_through_its_bases`
(`print_files::installed::tests`); the written project's printer, nozzle
rows, plate and filaments of the reported four-plate design without the
slicer: `cli.h2d_project_settings_reported`. Whether the slicer then slices
that design is a diagnosis script run by hand where Bambu Studio is
installed, not a ctest (`tools/cli/h2d-project-slice-reported-test.py`: a
fresh export sliced by the slicer's command line, up to 45 minutes; it
compares the slicer's own records with the export: each plate's bed
surface, objects and their places, filaments and nozzles).

What a project leaves to the slicer, for Bambu Studio 02.09.02.65 (as of
23.12.2026, not yet confirmed by a run). An imported project's own
`filament_map` (a list) and `filament_map_mode` (one text) are kept and
written back:

- `filament_map` (an extruder per filament, from 1), `filament_volume_map`
  (each filament's nozzle volume type, by number) and
  `filament_nozzle_map`: the slicer fills in a missing list, and in its
  automatic modes it chooses each filament's extruder and nozzle itself.
  A plate's own lists go before them ([Nozzle assignments of print
  plates](#nozzle-assignments-of-print-plates)).
- `filament_map_mode` (`Auto For Flush`, `Auto For Match`, `Manual`,
  `Nozzle Manual` or `Default`): `Auto For Flush` when missing, so no
  extruder is claimed that the design does not name.
- `extruder_ams_count` (a text per extruder, `<slots>#<units>` joined by
  `|`, as `1#0|4#1`): the command line writes its own in the automatic
  modes on a printer of two extruders.
- A plate's own bed surface (`bed_type` in `model_settings.config`, named
  as `curr_bed_type` names it): a plate without one takes the project's,
  and MitCad has one per project.

`filament_self_index` is not left out: without it the slicer takes one
entry, 1, finds no nozzle values for the second filament and reports that
on every plate.

## Print appearances

A body's print appearance brings the height images of its
faces' appearances ([Texture map sets](app-and-agents.md#texture-map-sets),
`displacement`) into the 3D print as relief. It is an attribute of the
body, kept as its print orientation is: saved with the design, undone in
one step, no feature of the timeline and nothing recomputed. The relief is
made on the exported mesh only, when an export asks for it with
`print_textures`; volumes, drawings and every other export are as without
it.

| Command | Fields | Result |
|---|---|---|
| `set_print_appearance` | `uid` (a solid body), `setting` (below; null or left out takes the body's own away) | `print_appearance` as the `bodies` query gives it; one undo step unless nothing changes |

`setting`:

| Field | Value |
|---|---|
| `depth` | mm, 0 to 20: how high the image's brightest place stands above the face; its darkest place lies on the face. 0: no relief |
| `detail` | mm, 0.05 to 10, default 0.4: the longest side of the grid of triangles on faces with relief |
| `scope` | `all_but` (default: every face of the body but `faces`, so faces a later edit makes too) or `only` (`faces` alone) |
| `faces` | topological names of faces, followed through later edits as a face's appearance is; default none |
| `exclude` | the kinds of faces that stay smooth; default the first five below |

| Kind | The faces |
|---|---|
| `holes` | of Hole features, but not a face that is a plain one of the body too; and every hollow cylinder or cone that goes half way round its axis or more, whatever made it |
| `threads` | of modeled threads, and faces with a cosmetic one, outside threads too, and the copies of such a face that the `threads` query lists; also those that a pattern or mirror of a cosmetic Thread feature alone puts it on ([A thread patterned alone](holes-machine-elements.md#a-thread-patterned-alone)), what the thread made of them, and what a pattern or mirror makes by repeating a Thread feature, modeled or cosmetic, with the feature of its face or alone (thread faces, end chamfers, undercuts, cones); the copies of all these with the body; and the crests of a modeled thread that lie on the face it is cut into, along the thread only (below). A flat face only when nothing but threads made it: not a plate's top, a hole's floor or a gear's side that the thread ends flush with |
| `machine_elements` | of gears, pulleys, bearings, shaft splines and shaft grooves; not a flat face that is a plain one of the body too |
| `fits_and_joints` | of snap fits, lips and grooves, finger joints, mortises and tenons, T-nut slots and wood joints; not a face that is a plain one of the body too |
| `print_bed_face` | the body lies on as the export lays it on the bed |
| `fillets_and_chamfers` | of fillets and chamfers, and what a pattern or mirror makes by repeating a Fillet or Chamfer feature on its copies; not a face that is a plain one of the body too |
| `emboss` | of embosses; not a face that is a plain one of the body too |

```json
{"cmd": "set_print_appearance", "uid": "F1.b0", "setting": {"depth": 0.4, "faces": ["F1:top"]}}
{"cmd": "set_print_appearance", "uid": "F1.b0"}
{"query": "print_appearance", "body": "F1.b0", "setting": {"depth": 0.4, "detail": 1}, "mesh": 50000}
{"cmd": "export", "path": "plate.3mf", "bodies": ["F1.b0"], "print_textures": true}
```

- **Which faces have relief** is decided when the relief is made, by the
  features that made a face (through patterns, mirrors and splits) and its
  geometry, so a hole added after the setting stays smooth. Only planes
  and cylinders have relief; the others stay smooth whatever is excluded.
- **A modeled thread's crests** may be the face the thread is cut into
  itself (an M10x1.5 without a class on a 10 mm shaft), one face with the
  plain part of the shaft where the thread goes along some of it. With
  `threads` excluded such a face is smooth from one end of the thread's
  grooves to the other and has relief on the rest. It counts among `relief`
  and among `kinds`' `threads`; its triangles in `mesh` are in the groups
  `smooth` and `relief`. A face that is crests only is `left_out`.
- **Threads in sheets.** A cosmetic thread on a hole of a sheet, or of a
  mirrored or patterned copy of it, counts on that hole's wall and on the
  copies made of that body after the thread, not on the same hole of the other,
  by whichever of the wall's names ([`sheet_state`](sheet-metal.md#sheet_state)'s
  `cut_walls`) it was put on and whether or not a later sheet feature built
  either again. So it does in the design a component is saved as.
- **Flush faces.** Where a feature's own face lies flush with a face of the
  body the two are one face, with the names of both features, and it has
  relief or none as a whole. It is then the body's face: a thread along a
  whole boss ends in the plate's top, a lip along a rim's outer edge goes on
  from the outer walls, a gear may be as thick as the plate it is joined to,
  and the plate's top, the walls and the plate's sides keep their relief. A
  plain face is one that no feature of the kinds in the table made. Two
  exceptions: a round face stays of `threads` or `machine_elements` whatever
  shares it, as the roots of a thread or of a gear's teeth may run on into a
  shaft of the same diameter, and relief there would keep the parts from
  fitting; and a face that features of several kinds share, without a plain
  one, is of each of these kinds (a flat one of `threads` only as the table
  says). Where a joint's mating face is flush with the body's (a tenon as
  thick as its board), leave that face out by `faces`.
- **The relief** stands outwards from the modeled face. A plane takes the
  image where the rendered view shows it; a cylinder is unrolled round its
  axis, the repeat of a full one adjusted to a whole number round it. The
  image's own darkest to brightest value is stretched over the depth, so
  the relief is as high as `depth` says whatever the image's contrast; an
  image of one brightness gives none. Points on an edge between a face with
  relief and a smooth one stay where they are to the last digit, and the
  body stays closed.
- **`bodies`** lists `print_appearance` for a body with relief: the
  setting's fields and `own` (false for one it takes from the body it was
  made from or its linked source). A pattern's copy takes its source's, on
  the same faces, a copy of a sheet that a sheet feature built again too; a
  linked design's body and a library part's bring theirs, until one is set
  here.
- **`print_appearance`** (query) says what a setting does, before or after
  it is set: `body`; optional `setting` (in place of the body's own),
  `appearance` (an id: the picked faces asked about in another
  appearance), `design_folder` (for images beside the design), `mesh`
  (the most triangles of the mesh wanted; none without it) and `check`
  (default false; true: the relief is also made at the setting's `detail`,
  as an export with `print_textures` makes it, and refused in the same
  words when it is open, crosses itself or has too many triangles). It
  answers
  `body`, `name`, `on`, `setting`, the numbers of faces `faces`, `picked`,
  `relief`, `left_out` (excluded), `curved` (neither plane nor cylinder),
  `no_image` and `flat`, `kinds` (picked faces of each kind, excluded or
  not), `without_image` and `flat_images`
  (`[{"appearance", "name"}]`, an empty id for a face without one),
  `amounts` (`[{"appearance", "name", "amount"}]`, the images' own depths,
  mm), `triangles` (about how many the export writes) and with `mesh`
  `mesh`: `detail` (the one used, coarser than asked when the mesh would
  be larger), `placements` (twelve numbers each, three rows of a matrix
  with its translation last) and `groups` (`state`: `relief`, `smooth` or
  `not_picked`, `color`, and `positions`, nine numbers a triangle in the
  body's coordinates).
- **`export`** with `"print_textures": true` (3MF and STL; another format
  refuses it) writes the relief, with plates, print projects, colors and
  support regions too. A body without a print appearance, and every export
  without the field, is written byte for byte as before. A body that
  `merge` joins with others is written smooth, with a warning
  ([Bodies sent as one part](#bodies-sent-as-one-part)). Warnings name the
  bodies whose appearance has no height image or a flat one. An image file
  beside the design is found by `design_folder`; MCP's `model_export`
  refuses a design that needs one, as its other exports of external images
  do. More than 8 million triangles on a body, and a relief that is open
  or crosses itself, are refused with the body's name in words; nothing is
  written then.
- **Images** are PNG or JPEG (baseline and progressive), decoded in the
  core, at most 2^26 pixels.

Code: `core/model/src/document/print_appearance.rs` (the setting),
`core/model/src/exchange/print_textures.rs` (the faces and heights),
`core/model-leaves/src/mesh_tools/relief.rs` (the mesh),
`core/model-leaves/src/mesh_tools/thread_crests.rs` (a modeled thread's crests),
`core/model-api/src/print_appearances.rs`. Tests:
`core/model-tests/print/src/print_appearance_6169_tests.rs`,
`core/model-tests/print/src/print_placed_threads_6744_tests.rs` (a thread
patterned alone),
`core/model-tests/print/src/print_repeated_threads_6746_tests.rs` (a thread
repeated with its boss or hole),
`core/model-tests/print/src/print_repeated_roundings_6749_tests.rs` (a fillet
and a chamfer repeated),
`core/model-tests/print/src/print_flush_faces_6871_tests.rs` (faces flush with
the body's),
`core/model-tests/links/src/inserted_print_appearance_6169_tests.rs`
(copies, saving, links), the unit tests beside the code and
`cli.print_appearance` (the kernel's bodies: each kind alone, smooth faces
to the last bit, the files byte for byte), `cli.print_repeated_threads`
(the copies of a threaded boss and hole), `cli.sheet_cut_wall_names` (a thread
on a hole of a sheet and of its copy), `cli.print_exclude_copies` (the
copies of a rounded boss, a modeled thread's crests) and
`cli.print_flush_faces` (a thread, a lip and a gear flush with the body's
faces).

## Translucent filament colours

A slicer of the Bambu family keeps a translucent filament's colour with an
alpha, `#RRGGBBAA`. The [import](#import-from-a-slicer) keeps it on the
filament's appearance:

- **Import.** `filament_colour` (else `default_filament_colour`)
  `#F5DBAB80` gives the appearance the colour `#F5DBAB`, the `opacity`
  128/255 and `filament_rgba` true
  ([Appearance parameters](app-and-agents.md#appearance-parameters)); the
  rendered view shows the body translucent, `00` invisible. `#F5DBABFF` is
  opaque with `filament_rgba` true, `#F5DBAB` opaque without it. A
  `filament_colour` a material is given or loads with, and a library
  material's own colour made again, are read the same.
- **Export.** `filament_colour` is the appearance's `display_color`; with
  `filament_rgba` its `opacity` follows as the alpha byte, `FF` and `00`
  too. An unchanged filament is written as it was read. After an edit of
  the appearance the colour and opacity it then has are written, in the
  form it has: `filament_rgba` changes only when a command sets it, so an
  appearance without it stays `#RRGGBB` whatever its opacity. The slots of
  one preset come in with appearances of one name; `edit_appearance`
  changes one of them as long as its name stays.
- **Different filaments.** One colour in two alphas, or with and without
  one, is two filaments: the import keeps them as two materials, a
  material's list as two appearances, and the export as two slots, for
  bodies, for
  [faces coloured on their own](app-and-agents.md#face-colours-as-filament-painting)
  and for bodies sent as one part (`merge`). A face in its body's colour
  and another alpha is painted on its own slot, its triangles' core colour
  `#RRGGBB` as every geometry colour.
- **Slicers.** `bambu_studio`, `orcaslicer` and `qidi_studio` get the
  alpha, also as the `color` of a filament change at a print height.
  `prusaslicer` gets `#RRGGBB`, and faces that differ from their body in
  the alpha alone are not painted there; `cura` keeps no filament colours.
- Export, `model_export` and Send to Slicer write the same.

```json
{"cmd": "edit_appearance", "id": "acme_pla_translucent_colour", "opacity": 0.25}
```

Code: `Appearance::filament_colour` and `filament_alpha`
(`core/model-base/src/appearance.rs`), `print_files::filament_appearance`
and `keeps_alpha`, `FacePrint` (`core/model/src/exchange.rs`). Tests:
`slicer_colour_tests`, `filament_appearance_tests`,
`library_own_colour_tests`, `filament_change_tests`,
`painted_faces_tests`, `merge_one_part_5564_tests`
(`core/model-tests/print`), app.unit `filament_alpha_look`.

## Nozzle assignments of print plates

`core/model/src/print_nozzles.rs`, `document/print_nozzles.rs`,
`print_files/bambu.rs`: on a printer of several nozzles, the nozzle each
filament of a [print plate](#print-plates) prints with, chosen by hand (so
that a nozzle stays free, say). Without assignments the slicer chooses, by
the project's own mode.

- **Whose:** a plate's own, or, while the design has no print plates, those
  of the one build that an export of bodies makes. The first plate added
  takes over the build's; the last plate deleted gives its own back.
- **An assignment** is `{"material", "appearance", "nozzle", "volume"}`:
  the material by id (or name in a command); `appearance` (an id) only when
  it is for that one, left out for every appearance of the material without
  one of its own; `nozzle` from 1 to 16; `volume`, the nozzle's volume type
  by the slicer's number (0 standard, the default, 1 high flow, 2 hybrid, 3
  TPU high flow; at most 15). They name filaments, not slots: an export
  numbers its filament slots by the bodies, and both lists follow.
- **Set** with `edit_print_plate`'s `nozzles`, the whole list; `null` or
  `[]` clears it, and the project's own mode decides again. `plate` is left
  out only for the build of a design without plates, with `nozzles` alone.
  One undo step, `Set Nozzle Assignments of Vase` or `Clear Nozzle
  Assignments of Vase` (without `of` for the build). Refused: an unknown
  material or appearance, a filament listed twice, a number out of range.
- **Kept** in the design file as `"nozzle_assignments": [{"plate",
  "filaments": [assignment]}]` (`plate` left out for the build). A material
  deleted from the design takes its assignments along; one merged into
  another gives them to it.

```json
{"cmd": "edit_print_plate", "plate": "Vase", "nozzles": [{"material": "pla-white", "nozzle": 1}, {"material": "pla-red", "nozzle": 2, "volume": 1}]}
{"cmd": "edit_print_plate", "plate": "Vase", "nozzles": null}
{"cmd": "edit_print_plate", "nozzles": [{"material": "pla-white", "nozzle": 1}]}
```

The `print_plates` query gives a plate's `nozzles` (each assignment with the
material's `name`, which a command does not take; the field is absent
without any), the build's beside `plates`, and `printer_nozzles` when the
design's printer has more than one. With `"filaments": true` each plate (the
answer itself without plates) also lists the filaments it prints with, in
the order of their first use, then the assigned ones nothing there prints
with: `{"assignment", "name", "color", "nozzle", "volume", "printed"}`,
`nozzle` and `volume` null without an assignment, `assignment` the fields
that name the filament in one.

**Import.** `import_print_profile` of a Bambu Studio project reads each
plate of `Metadata/model_settings.config` whose `filament_map_mode` is
`Manual`: `filament_maps` (a nozzle per filament of the project) and
`filament_volume_maps`; a number out of range is taken as the slicer takes
it (nozzle 1, volume type 0). Into the design, with `choose`, plates that
all assign alike go to the build, or to the design's one plate, in the
import's undo step: `"nozzle_assignments": {"plate": id or null,
"nozzles"}`. Plates that differ, a design of several plates and `choose`
false change nothing and answer `{"choose": [{"number", "name",
"nozzles"}], "message"}`, each `nozzles` ready to set on a plate once it is
chosen; the application asks for it. Into a library only the
report's `left_out` names them.

**Export.** For Bambu Studio a plate with assignments has
`filament_map_mode` `Manual`, `filament_maps` and `filament_volume_maps` in
its `<plate>` block, an entry per filament slot of the file; the project's
own `filament_map_mode` stays, as one text. The build of a design without
plates gets one `<plate>` with these and its objects
(`model_instance`); without assignments it has none, as before. An export
of bodies from a design with plates takes the assignments of the plates
they print on when those are alike. Warnings:

- a filament printed without a nozzle beside others that have one: sent to
  nozzle 1;
- assignments of other filaments than the bodies print with: not sent;
- a nozzle the printer does not have;
- bodies on plates that assign differently, sent without their plates: not
  sent;
- another slicer: not sent, only a Bambu Studio project keeps them.

Tests: `core/model-tests/print/src/nozzle_assignments_6676_tests.rs` (mock
kernel), the unit tests of `core/model/src/print_nozzles.rs`,
`test_nozzle_assignments_of_plates_are_kept_and_edited` in
`tools/cli/mcp-test.py`, and the UI test `tools/ui-plate-nozzles-test.sh`.
Whether the slicer then prints with these nozzles is a run by hand where Bambu
Studio is installed, not a ctest: `tools/cli/plate-nozzles-slice-test.py`. No
such run has been made yet.

What the slicer does with them, for Bambu Studio 02.09.02.65 (as of
25.12.2026, not yet confirmed by a run): slicing
every plate from the command line (`--slice 0`), it puts a plate's own mode
and both lists over the project's, so a plate's `Manual` holds in a project
whose own mode is `Auto For Flush`. The sliced file's
`Metadata/slice_info.config` gives each filament a `group_id`, the slicer's
own number of a nozzle from 0, and each `<nozzle>` there names a number's
extruder (`id`, and `extruder_id` from 1). On a printer with one nozzle per
extruder a filament assigned by hand gets its nozzle's number less one, so
`group_id` 0 for nozzle 1.

## A user preset's system preset

A slicer lays a project's process, filaments and printer over its **system**
presets: for each block the project names the system preset it is based on
and, in the Bambu Studio family, the keys that differ from it; every other
key takes the system preset's value. A preset of the user's own is no system
preset. Named as its own base, the slicer shows it as modified, and saving
it there lost what it inherited.

**Import.** A profile or material made of a user preset keeps in
`user_presets`, by slicer id and the preset's name:

| Field | Meaning |
|---|---|
| `inherits` | the system preset it is based on, past the user presets between; left out when it names none or the import did not find it |
| `own` | the slicer's keys the preset sets itself, those of the user presets between too |
| `values`, `slicer` | the values and the slicer's own keys it came in with: what the design's are compared with |

A user preset is one under the slicer's `user/` folder, a file elsewhere
whose `from` is not `system`, or that inherits and has no `instantiation`; a
section of a PrusaSlicer config bundle the user exported (without
`[vendor]`) that has an `inherits`; and a PrusaSlicer preset's own `.ini`,
which is read as its one layer, named after its file unless it says its
name. PrusaSlicer's keep `inherits` alone. Imports over an existing item
(`same_name: override`) and merges of a filament's presets carry them. The
queries do not list them. Designs and library files from before have none
and load as they are: import the preset again to keep its system preset.

**Export.** An entry counts while the item still names that preset for the
slicer (`printer_settings_id`, `print_settings_id`,
`filament_settings_id`); the names written stay the user preset's.

- `inherits_group` (PrusaSlicer's `inherits_cummulative`) names the system
  preset, or nothing when it is not known, never the user preset itself.
- `different_settings_to_system` lists the preset's own keys and those
  written with another value than the preset came in with, the slicer's own
  keys too. The colour and the density an import gives a filament whose
  preset has none are not changes.
- Every key written is listed when the system preset is not known, and when
  another member of the family lends the preset's name: its system preset of
  that name may hold other values.
- A user printer preset with a known system preset counts as a preset of the
  slicer's own for the relative extrusion reset and the filament change
  G-code ([Filament changes at print
  heights](#filament-changes-at-print-heights)); without one the file's
  G-code counts.

A system preset chosen or typed directly is its own base and lists every key
written, and a printer read from a 3MF project keeps the base and the keys
of that project.

Tests: `core/model-tests/print/src/user_preset_parent_6767_tests.rs` (mock
kernel) and the unit tests of `core/model-leaves/src/print_files/user_preset.rs`
and `installed.rs`.

### Object values in a slicer's project

The Bambu Studio family reads some process values from an object of the
3MF project alone, for all its parts, and drops them on a part without a
message. `export` with `bambu_studio`, `orcaslicer` or
`qidi_studio` writes a value that the file's parts do not all share where
its slicer reads it, in `Metadata/model_settings.config`:

- **On the `<object>`**, once: the supports, brim, raft, layer height,
  line width, seam position, wall generator and the family's other keys of
  an object (`Dialect::per_object`, `core/print-keys/src/scope.rs`, a list
  per slicer). In OrcaSlicer also the accelerations and jerks, which Bambu
  Studio and QIDI Studio keep once for the whole project.
- **In the project**, `project_settings.config`, and on no object or
  part: the values the slicer keeps once for the whole project
  (`Dialect::per_project`, in the same file, a list per slicer): the first
  layer's height, line width and speeds, the travel speed, the resolution,
  the skirt, the prime tower and others, and in Bambu Studio and QIDI
  Studio every acceleration and jerk.
- **On the `<part>`**: every other value (`wall_loops`, `wall_sequence`,
  most speeds).

A value every part of the file shares is the project's, in
`project_settings.config`, and on no object. An object is a print plate's
item (each copy one of its own), a piece on the print bed, or the whole
file when it has one object.

Bodies of one object (an occurrence's, or every body of a file with one
object) that print with different values of such a key, or of which only
some have one, cannot keep them: the object gets none, and the slicer uses
the project's value or its default. The bodies stay one object, and their
other values and the other objects are written. A warning names the
objects, with the keys in `warnings` and `warning_keys` and the same in
words in `warning_messages`: `brim_type: the bodies of Kit print with
different values, and the slicer keeps one value for a whole object: …`.
Objects with the same keys share one warning.

Bodies of one file that differ in a value of the whole project, or of which
only some have one, cannot keep it either: the project gets the first
body's, whose process it names too, and none when the first body has none,
so that the slicer uses its own. One warning has all such keys:
`outer_wall_acceleration: the bodies print with different values, and the
slicer keeps one value for the whole project: …`. Bodies on separate plates
keep their values with `"plates": "file_per_plate"`. The bed surface, and a
plate's `spiral_mode` and `print_sequence`, have rules of their own. The
names of the presets (`print_settings_id`) are the project's alone, without
a warning.

Tests: `core/model-tests/print/src/print_object_settings_7492_tests.rs`
(mock kernel), `cli.slicer_object_settings_reported`, and the UI tests
`tools/ui-export-plates-test.sh` and `tools/ui-body-process-send-test.sh`.
What the slicer then prints is a run by hand where OrcaSlicer is installed,
not a ctest: `tools/cli/object-settings-slice-test.py`. No such run has
been made yet.

## 100 % infill and its patterns

At 100 % the sparse infill is solid, and a slicer lays it only in a pattern
it can also lay a top surface in: `rectilinear`, `alignedrectilinear`,
`concentric`, `hilbertcurve`, `archimedeanchords` and `octagramspiral`.
With another it asks to change the pattern or refuses the print. The rule
holds for every `dialect` but `cura`. It is in one place,
`core/print-keys/src/full_infill.rs`, and `print_keys` gives it with
`fill_pattern`:

```json
"full_infill": {"density": "fill_density",
                "choices": ["rectilinear", "alignedrectilinear", "concentric",
                            "hilbertcurve", "archimedeanchords", "octagramspiral"],
                "stand_in": "rectilinear",
                "dialects": ["bambu_studio", "orcaslicer", "qidi_studio", "prusaslicer"]}
```

- **Nothing is changed by itself.** `set_property`, `edit_print_profile`
  and the rest set what they are given, and a design that has such a pair
  keeps it. (The application's fields set `stand_in` with 100 %, in one
  undo step.)
- **`set_property`** of `fill_density`, `fill_pattern` or `profile` in
  `Print Process` answers with `warnings` when bodies that take one of the
  two from that owner then print 100 % in a pattern that does not work, or
  in none that is set: one line per case, the bodies' names first. The
  slicer is the design's: the one its printer is a preset of, else Bambu
  Studio.
- **The 3MF export** with a `dialect` held to the rule, so also Send to
  Slicer, gives the same in its `warnings`, for the bodies it writes.
- An [Infill Zone](#infill-zones-infill_zones) of 100 % prints in its
  body's pattern and is warned of the same way.

```json
{"cmd": "set_property", "owner": "F1.b0", "set": "Print Process", "key": "fill_density", "value": 100}
```

```json
{"warnings": ["Body1: the sparse infill pattern Gyroid does not work at 100 % infill, and the slicer may refuse the print: choose Rectilinear or another pattern that works at 100 %, or set a lower density"]}
```

Tests: `full_infill_takes_the_top_surface_patterns` (`print_keys::tests`)
and `full_infill_in_a_pattern_that_does_not_work_is_said_with_the_body`
(`core/model-tests/print/src/full_infill_7719_tests.rs`, mock kernel).

### Slicer keys of several processes

A profile or a level may keep a slicer's own keys, which MitCad has no
setting for (`slicer`, by the slicer's id). A 3MF of `export` for Bambu
Studio, OrcaSlicer, QIDI Studio or PrusaSlicer has them once, in the
project's settings, as the first body has them. They are not written on
an object or a part: MitCad does not know from where the slicer reads
such a key, and a slicer drops one in the wrong place without a message.

When another body of the file has such a key with another value, or has
one that the first body has not, one warning has all those keys, in
`warnings` and `warning_keys`: `acme_seam_style: the bodies' print
settings keep different values that MitCad has no setting for, and the
project gets one of each for all its bodies: …`. Bodies are compared, not
filament slots, so two bodies of one material count too. A body without a
key that the first has is no reason for a warning: it loses no value of its
own. Nor are the printers and processes that a preset is for
(`compatible_printers` and the like). The mapping of the filaments to the
extruders (`filament_map_mode`) that the first body does not have is the
others', when they agree. Bodies on separate plates keep their
values with `"plates": "file_per_plate"`.

Test: `a_second_process_s_kept_keys_are_in_one_warning` in
`core/model-tests/print/src/print_object_settings_7492_tests.rs` (mock
kernel).
