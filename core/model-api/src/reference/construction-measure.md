# Construction geometry, measuring and analyses

The model API reference of construction planes, axes and points, measuring, Check Geometry and analyses. [README.md](README.md) lists every topic file.

Each command, query and feature type of this topic has one entry here:

- features: [construction_plane, construction_axis, construction_point](#construction_plane-construction_axis-construction_point),
  [coordinate_system](#coordinate_system), [measured_parameter](#measured_parameter);
- sets: [Construction sets](#construction-sets), [Selection sets](#selection-sets);
- datums: [datums, datum](#datum-queries-datums-and-datum);
- measuring: [Measure](#measure), [Measurement objects](#measurement-objects),
  [Physical Properties](#physical-properties), [Center of Mass](#center-of-mass);
- analyses: [Analyses](#analyses) (the commands that keep them and the
  `analyses` query), [Section Analysis](#section-analysis),
  [Draft analysis](#draft-analysis), [Minimum radius analysis](#minimum-radius-analysis),
  [Minimum distance](#minimum-distance), [Surface quality analyses](#surface-quality-analyses),
  [Accessibility analysis](#accessibility-analysis), [Thickness analysis](#thickness-analysis),
  [Symmetry Check](#symmetry-check), [Curvature comb](#curvature-comb),
  [Interference](#interference), [Surface type analysis](#surface-type-analysis),
  [Tolerance stack](#tolerance-stack),
  [Manufacturing check](#manufacturing-check);
- checks that keep nothing: [Continuity analysis](#continuity-analysis),
  [Check geometry](#check-geometry), [Comparison of bodies by their surfaces](#comparison-of-bodies-by-their-surfaces).

## Feature definitions

### construction_plane, construction_axis, construction_point

```json
{"type": "construction_plane", "definition": {"type": "offset", "plane": "xy", "distance": 10}}
```

An axis where two planes meet, here the origin planes XY and XZ (the X
axis):

```json
{"type": "construction_axis", "definition": {"type": "two_planes", "plane1": "xy", "plane2": "xz"}}
```

Named `Plane1`, `Axis1`, `Point1`; they make no bodies. Their result is a
datum, which follows parameter edits and is cached like a body. The
`preview` of a construction feature adds its `datum` (the `datum` query's
form). Inputs that do not fit (parallel lines, collinear points, lines that
pass each other) fail the feature with a message.

| Feature | `definition.type` | Fields | Result |
|---|---|---|---|
| plane | `offset` | `plane`, `distance` | the plane moved along its normal |
| plane | `angle` | `line`, `angle`, `plane` | through the line, the plane turned about the line (right-handed) |
| plane | `tangent` | `face` (cylinder or cone), `angle`, `plane`, `offset` (optional) | touching the face where the plane's normal, turned about the axis, leaves it; `offset` (mm, slot `definition.offset`; missing is 0) moves it along its normal: positive away from the face, negative into it |
| plane | `midplane` | `plane1`, `plane2` | halfway (parallel: the first's normal) or the bisector with normal n1 - n2 |
| plane | `two_edges` | `line1`, `line2` | lines in one plane; normal d1 × d2 |
| plane | `three_points` | `point1`, `point2`, `point3` | normal (p2 - p1) × (p3 - p1), x along p2 - p1 |
| plane | `edge_and_point` | `line`, `point` | normal d × (p - o) |
| plane | `tangent_at_point` | `face` (a face, or a plane: an origin plane, a construction plane or a fixed plane, which stands for a planar face), `point`, `offset` (optional) | tangent where the face is nearest to the point; `offset` as for `tangent`, along the face's outward normal (on a plane: that plane through the point's projection onto it, its normal the plane's normal, and `offset` along that normal) |
| plane | `along_path` | `path`, `distance`, `physical` | normal to the path at a fraction (slot `definition.fraction`, unitless) or with `physical` at a length in mm (slot `definition.distance`); the path as [Paths](#paths) says; a corner takes the tangent of the curve before it |
| plane | `lying_along_path` | `path`, `distance`, `physical` | through the path's point there, its `x_axis` the path's tangent, square to the plane the path turns in ([Plane Lying Along Path and Plane Normal to Line](#plane-lying-along-path-and-plane-normal-to-line)) |
| plane | `normal_at_point` | `path`, `point` | normal to the path where it is nearest to the point |
| plane | `normal_to_line` | `line`, `point` | through the point, its normal along the line's direction ([Plane Lying Along Path and Plane Normal to Line](#plane-lying-along-path-and-plane-normal-to-line)) |
| plane | `fixed` | `origin`, `x_axis`, `y_axis` (numbers) | a non-parametric plane (`setByPlane` in .f3d designs, the importer's fallback) |
| plane | `offset_through_point` | `plane`, `point` | parallel to the plane through the point (the plane's frame moved along its normal) |
| plane | `flange_wall` | `origin`, `x_axis`, `y_axis` (numbers) | the wall of the sheet-metal flange whose profile sketch lies on it, worked out again at every recompute ("A flange's profile sketch"); the numbers until a flange names such a sketch |
| plane | `perpendicular_at_point` | `face` (a face or a plane, as for `tangent_at_point`; on a plane: through the point's projection onto it, containing its normal), `point`, `angle` (optional), `reference` (optional) | square to the face where it is nearest to the point: through that face point, containing the face's outward normal there (its `y_axis`), its `x_axis` along the reference direction projected onto the face's tangent plane at the point and turned about the normal by `angle` (radians, right-handed; slot `definition.angle`, missing is 0); the normal is x × y. `reference` is an axis, a straight or circular edge, a sketch line or a face of revolution (its line's direction) or a plane or planar face (its normal); without one, the first of the origin axes X, Y, Z that is not along the normal. A reference along the normal is refused. Planar, cylindrical, conical, spherical, toroidal and free-form faces |
| axis | `circular_face` | `face` (cylinder, cone, torus) | its axis (along its largest component) |
| axis | `perpendicular_at_point` | `face` (a face or a plane, as for `normal_to_face_at_point`), `point` | the face normal at the face point nearest to the point (on a plane: through the point's projection onto it, along its normal) |
| axis | `normal_to_face_at_point` | `face` (a face, or a plane: an origin plane, a construction plane or a fixed plane, which stands for a planar face), `point` | through the point, along that normal |
| axis | `two_planes` | `plane1`, `plane2` | their intersection, along n1 × n2 |
| axis | `two_points` | `point1`, `point2` | from the first to the second |
| axis | `edge` | `edge` (a line) | along the edge |
| axis | `parallel_through_point` | `line` (an origin or construction axis, a straight edge, a sketch line, a fixed axis), `point` | through the point, along the line's direction; a point on the line gives the same axis as `edge` |
| axis | `fixed` | `origin`, `direction` | a non-parametric axis |
| point | `point` | `point` | a vertex or another point |
| point | `two_edges` | `line1`, `line2` | where the lines (extended) meet |
| point | `three_planes` | `plane1`, `plane2`, `plane3` | their common point |
| point | `center` | `entity` (circle edge, sphere or torus face) | its centre |
| point | `edge_and_plane` | `line`, `plane` | where the line meets the plane |
| point | `along_path` | `path`, `distance`, `physical` | as the plane along a path |
| point | `average` | `points` (two or more) | the mean of the points ([Point at the Average of Points](#point-at-the-average-of-points)) |
| point | `body_center` | `body` | a body's volume centroid ([Point at Body Center of Mass](#point-at-body-center-of-mass)) |
| point | `fixed` | `point` | a non-parametric point |
| point | `face_offset` | `at` (a placement's face form) or `face` with `near`, `offset` | a base on a plane or a face moved `offset` along the normal there ([Points offset from a face and at coordinates](#points-offset-from-a-face-and-at-coordinates)) |
| point | `coordinates` | `frame`, `x`, `y`, `z` | along the axes of the component's origin or a frame ([Points offset from a face and at coordinates](#points-offset-from-a-face-and-at-coordinates)) |

A plane's frame (`x_axis`, `y_axis`) is what a sketch on it uses: offsets
and angles move the reference frame; other planes take the model X axis
projected onto them (Y when X is along the normal).

#### Geometry of other components

A construction plane, axis or point may take the faces, edges, vertices
and bodies its definition names from bodies of other components: `"links":
{"F2.b0": {"source": "O1", "target": ""}}` (an `OccurrenceLink` per body,
as an extrusion's `object_links`, [Geometry of other
components](sketch-projections.md#geometry-of-other-components)) reads the body in its
component and moves it into the datum's coordinates by the occurrences'
placements at the datum's point of the timeline, so that a midplane
between faces of two components, an axis through an edge of another
component, a point at its vertex, an axis or point on its face lie where
the design places them and follow when they move. Without a link another
component's body is out of reach and the feature fails. The application's
Construct commands send a link for each face, edge or vertex picked in an
occurrence of another component than the one the datum is made in (the
active one, or an edited datum's own), with `target` the occurrence the
view shows that component at, so the other component does not have to be
activated.

A construction plane, axis or point of another component is made in
that component's coordinates, so without a link a construction feature
that names one in its definition (`"plane": "F5"`) is refused, as any
feature using another component's sketch or construction geometry (F6:
"Plane1 is in Motor; a feature of Frame cannot use it"). `"datum_links":
{"F5": {"source": "O1", "target": "O2"}}` (an `OccurrenceLink` per datum
feature) lets it through and moves the datum into the plane's, axis's or
point's coordinates by the placements, as `links` moves a body, so that an
offset plane from another component's plane or an axis through its axis
lies where the design shows it and follows when its occurrence moves. A
link whose source occurrence shows another component than the datum's is
refused ("Plane1 is in Motor, not in Frame, where the link O2 leads"; at
recompute, after later edits, the feature fails). The application's
Construct commands send a link for each construction datum of another
component than the one the new datum is made in.

A sketch of another component named in the definition (a sketch line,
point or path, `{"sketch": "F3", "curve": "c1"}`) is likewise made in
its own component's coordinates and refused without a link (F6).
`datum_links` takes a link keyed by the sketch too (`"datum_links":
{"F3": {"source": "O1", "target": "O2"}}`): it lets the sketch through,
and the sketch's frame is moved by the placements, its curves and points
with it, so an axis along another component's sketch line, a point at its
sketch point or a plane along its sketch curve lies where the design shows
that sketch. A link whose source shows another component than the
sketch's is refused as for a datum. The Construct commands send a link
for each sketch of another component.

A derived part's own mount frame (`{"mount": "F7:mount(end_b)"}`) is in
the coordinates of the part's component, and `datum_links` takes a link
keyed by the part (`"datum_links": {"F7": {"source": "O1", "target":
"O2"}}`): the frame is moved by the placements, so a plane, axis or point
on it lies where the design shows the frame and follows when the part's
occurrence moves. When a feature is made, edited or moved to another
component, such a frame of another component is refused without a link
("the mount frame is in another component and has no link to where the
design shows it: pick the frame again"), and so is a link whose source
shows another component than the part's ("the link of the mount frame
leads to another component than the one with the frame: pick the frame
again"; at recompute the feature fails). A design saved with an unlinked
one opens, the frame read as if the two components were placed alike,
until the feature is edited. A joint origin of another component, linked by
its own uid, gives the same plane, line and point.

`datum_links` follow reparenting, copies and moves as `links` do, and count
as references for the design policy.

#### How the references read edges and faces

An edge is a line where it runs straight, whatever curve the kernel
stores it as: a B-spline or Bezier edge whose poles lie within 1e-6 mm of
the segment between its ends is a line to `line`, `line1`, `line2` and
`edge` (the kernel's `edge_geometry`), as a planar spline face is a plane
to `plane`. The straight edges and planar walls of a sheet body with a
bend (a Fold, a Convert to Sheet Metal with bends) are such splines, so
datums on them work as on a solid's and follow the sheet when it changes
(`tools/cli/tests/sheet_datums.json`: each datum on a converted plate, a
converted channel and a folded sheet, within 1e-6 mm, after the plate's
length and the fold's angle change too).

Every reference that takes a plane reads a flat face alike, whatever
surface the kernel stores: a face within 1e-6 mm of a plane is that plane
(its normal out of the material) as Mirror's `plane`, a construction
feature's plane, a sketch plane (with the face's edges as the sketch's
references), Split Body's and Split Face's `tool` (extended along its
plane), Draft's fixed plane, Align's `plane`, an extrusion's `start` or
`to_object` face, a hole's end face and the faces whose middle
`Kernel::face_plane` gives (holes and joints on a face) (`face_geometry`,
and `detail::reference_plane` in `geometry/src/face_select.cpp`). A face
that is not flat (a bend's surfaces, the side of a bend whose boundary is
not square to the bend line) is refused: `face … is not planar (bspline)`.
`tools/cli/tests/sheet_face_planes.json` mirrors a block about the flat
faces of a converted plate, a converted channel and a folded sheet (its
B-spline walls among them), splits, aligns, sketches and extrudes on a
wall, and checks that the images follow the sheets when the channel's
height and the fold's angle change, within 1e-6 mm.

A face is round where it is round, whatever surface the kernel stores it
as: a face whose stored surface (an extrusion of a circle, a revolution, a
B-spline or Bezier surface) lies within 1e-6 mm of a cylinder, cone,
sphere or torus all over the face is that one to every reference that
reads a face's surface through `Kernel::face_geometry` (Axis Through
Cylinder/Cone/Torus' `face`, a point's `center` on a sphere or torus,
joint and mount frames, section picks, helix and coordinate system
references) and to `Kernel::face_cylinder` (Bearing, thread fits, hole
callouts); an edge within 1e-6 mm of a circle is that circle to
`Kernel::edge_geometry` (a point's `center`, joint frames on a circular
edge). The walls of holes in a sheet body with a bend are such B-spline
cylinders and their rims B-spline circles once a sheet feature (a Hole, a
Flange) has rebuilt the body, also where the hole was cut by Sketch +
Extrude Cut. The recognition is OCCT's (`GeomConvert_SurfToAnaSurf`,
`GeomConvert_CurveToAnaCurve`), checked again over the face or edge
(`geometry::analytic_surface` and `geometry::is_circular` in
`geometry/src/datum.cpp`). The `faces` and `edges` queries read such items
the same way ([Faces and edges with
geometry](core.md#faces-and-edges-with-geometry)); `Kernel::face_geometries`
and `Kernel::edge_geometries`, which the imports and sheet features read
large bodies with in one pass, give them their stored type.
`tools/cli/tests/round_faces_recognised.json` takes the walls of a cut and
a Hole in a plate and in a sheet's flange as axes, the flange wall's rim
as a centre point, and a cut wall in each as a Cylindrical joint's origin.

#### Paths

The `path` of `along_path` (plane and point), `lying_along_path` and
`normal_at_point` is one of:

- edges of a body (`{"body": "F2.b0", "edges": [...]}`); also free edges
  picked by their `openings` (the rim an Unstitch or a deleted face
  leaves, a trimmed surface's cut edge): such a path is joined end to end
  as a sweep's path of edges is and measured along its pieces as an
  Intersection Curve's is (a fraction, a length, or the point nearest to
  another). References resolved at the
  timeline marker outside a recompute (`DocResolver`) have no free edges:
  there such a path says that the open edges are not available;
- a sketch curve (`{"sketch", "curve"}`), or `{"sketch": "F1", "curves":
  ["c1", "c2"]}`, two or more curves of a sketch joined end to end,
  running from the free end of the first listed curve (the first curve's
  own direction round a closed chain). The curves may be lines, arcs,
  circles, ellipses, elliptical arcs and splines (control-point and
  fit-point ones); lines, arcs and circles alone are measured exactly,
  a path with ellipses or splines along them as a 3D sketch's path is
  (`sketch_spline_run`, `core/model/src/features/geom_ref.rs`);
- a fixed line; a 3D sketch's route or an Intersection Curve.

Fractions and lengths beyond a path's ends continue straight along the
end tangent.

Free edges on paths are tested by
`core/model-tests/features-profile/src/free_edge_axis_tests.rs` (a
construction point and plane along a free edge); the app's side:
`app/COMMANDS-2.md`, "Free edges as axes and along paths".

#### Plane Lying Along Path and Plane Normal to Line

- **Plane Lying Along Path**: `{"type": "lying_along_path", "path":
  <path>, "distance": <fraction>}` (with `"physical": true` the distance
  is a length in mm), the slots as `along_path`'s. The plane goes through
  the path's point there, its `x_axis` the path's tangent, and stands
  square to the plane the path turns in, facing out of the way the path
  turns in all: the path's directions are read at 16 even steps along it
  (a step that turns a right angle or more is halved), the turns between
  neighbouring ones, each counted the same way round as the widest, give
  the path's plane, and their sum which way it turns (on a loop out of
  the loop; an open path that turns as much each way faces out of its
  first bend). On a path of a body's edges, a face beside the edge at the
  point whose outward normal lies within 60 degrees of that normal decides
  the side instead: the plane faces out of the material, on a hole's rim
  too. It is worked out again on every recompute, so it follows the path.
  A straight path is refused ("a straight path turns in no plane for the
  plane to lie in"), and so is a point where the path runs square to its
  plane. The path is any path `along_path` takes.
- **Plane Normal to Line**: `{"type": "normal_to_line", "line": <line>,
  "point": <point>}`: through the point, its normal along the line's
  direction, with the default x axis. The line is an axis reference: a
  construction or origin axis, a straight edge or sketch line, a circular
  edge or a face of revolution (its axis), a fixed axis.

```json
{"type": "construction_plane", "definition": {"type": "lying_along_path",
 "path": {"body": "F2.b0", "edges": ["E{F2:end(r{c1})|F2:side(c1)}"]},
 "distance": 0.25}}
{"type": "construction_plane", "definition": {"type": "normal_to_line",
 "line": "F4", "point": {"point": [3, 4, 6]}}}
```

The `.solidcraft` import maps SolidCraft's plane lying along its path and
its plane square to a construction axis, a round face's or a round edge's
axis (formats 80 and 64) onto them (`core/import-solidcraft/docs/solidcraft.md`);
the Construct menu has no tool for them.

Code: `PlaneDefinition::LyingAlongPath`, `PlaneDefinition::NormalToLine`,
`lying_along`, `path_directions`
(`core/model/src/features/construction/plane.rs`), `sketch_spline_run`
(`core/model/src/features/geom_ref.rs`).
Test: `a_plane_lying_along_a_path_faces_out_of_its_turn`
(`core/model-tests/features-construction/src/construction_tests.rs`).

#### Point at the Average of Points

A `construction_point` may stand at the average (the centroid) of two or
more points: `{"type": "construction_point", "definition": {"type":
"average", "points": [<point>, <point>, …]}}`. Each point is a point
reference as the other definitions take one: a vertex, a construction
point, the origin point, a sketch point, a circular edge (its centre), a
straight one (its middle) or a fixed point. The point is the mean of their
positions, whatever their order, found again on every recompute, so it
follows them as they move. Fewer than two points are refused ("a point at
the average of points needs two or more points"), and a point listed twice
is refused as for the other definitions.

```json
{"type": "construction_point", "definition": {"type": "average",
 "points": [{"sketch": "F1", "point": "p2"}, "origin", "F4"]}}
```

The `.solidcraft` import maps SolidCraft's point at the average of points
(format 67) onto it (`core/import-solidcraft/docs/solidcraft.md`); the
Construct menu has no tool for it.

Code: `PointDefinition::Average`
(`core/model/src/features/construction/point.rs`).
Test: `a_point_at_the_average_of_points_follows_them`
(`core/model-tests/features-construction/src/construction_tests.rs`).

#### Point at Body Center of Mass

A `construction_point` may stand at the center of mass of one body:
`{"type": "construction_point", "definition": {"type": "body_center",
"body": {"body": "<body>"}}}`. The point is the body's volume centroid as
the kernel measures it (`Kernel::mass_properties`' `center`), at uniform
density: the body's material is not used, so the point is the same with
and without one. It is found again on every recompute, so it follows
upstream edits of the body and Moves before it. A body of another
component is read through the point's `links`, as a face of another
component is ([Geometry of other components](#geometry-of-other-components)):
`"links": {"<body>": {"source": "<occurrence>"}}`, and the point follows
that occurrence's placement. The point is a point like the others:
`sketch.project` takes it (`{"datum": "<uid>"}`) and the planes and axes
through points take it.

```json
{"type": "construction_point", "definition": {"type": "body_center", "body": {"body": "F1.b0"}}}
{"type": "construction_point", "definition": {"type": "body_center", "body": {"body": "F2.b0"}},
 "links": {"F2.b0": {"source": "O1"}}}
```

- `body` is a body reference (`Want::Body`, `core/model/src/features/geom_ref.rs`);
  anything else is refused before the feature is added (`origin is not a
  solid body`, `Point1 (F4) is a construction point, not a solid body`);
  whether the body is a solid is known when the point is evaluated.
- When it is evaluated, a surface body, a mesh body or a body without
  volume makes the point fail: `a point at a body's center of mass needs a
  solid body; the body picked is a surface body` (`… a mesh body`, `… has
  no volume`). A body gone at the point's place in the timeline marks it
  failed as for the other point forms.

Code: `PointDefinition::BodyCenter` and `body_center`
(`core/model/src/features/construction/point.rs`); the UI command is
`construct.point_body_center` (`app/COMMANDS.md`).
Tests: `core/model-tests/features-construction/src/body_center_4148_tests.rs`
(the mock kernel: at the box's center and Physical Properties' center of
mass, the same with a material, following an upstream edit, a Move and
its component's occurrence, saved and reopened, undo and redo, projected
into a sketch, an axis and a plane through it, a surface body and a body
gone upstream) and the real kernel's `cli.point_body_center`
(`tools/cli/tests/point_body_center.json`: a box, a revolved triangle
and an L-shaped plate of another component within 1e-6 mm of their
centers of mass, the plate's following its occurrence and an upstream
edit, a surface body refused).

#### Points offset from a face and at coordinates

Two definitions of `construction_point` give the points a cable or a pipe
is routed through. Both are construction points as the others are: Flex
items attach nodes to them (`on`), Hole and the parts placed by a pick
take them as points, and a 3D sketch links its points to them (below).

**`face_offset`** (Construct › Point Offset from Plane or Face): a base
point on an origin plane, a construction plane or a face, moved `offset`
(mm, either sign; `definition.offset`) along the normal there.

- On a plane or a planar face the base is `at`, a placement's face form
  ([Placement by picked geometry](holes-machine-elements.md#placement-by-picked-geometry)): `face`
  at `offset1` and `offset2` (`definition.at.offset1`, `…offset2`) from
  the lines `edge1` and `edge2`, on an origin plane from its own axes;
  `near` gives the lines' sides on a plane. The base is where a hole's
  By Pick of the same `at` puts the hole (the `place_frame` query's
  `origin`), the normal its `axis`; `flip` turns the normal round, `align`
  turns nothing on a point, and `at` takes no `offset` of its own (the
  point's `offset` is the distance from the plane).
- On a curved face (or any face or plane) `face` with `near`, the point
  picked in the feature's component's coordinates: the base is the face's
  point nearest to `near` and the normal the face's outward normal there
  (`Kernel::face_point_normal`; a plane stands for its whole plane, as
  everywhere). The base follows the face as long as `near` finds it.
- Exactly one of `at` and `face` with `near`: anything else is refused, as
  is an `at` that is not a point on a plane or a planar face.

```json
{"type": "construction_point", "definition": {"type": "face_offset", "offset": 5,
  "at": {"face": {"body": "F1.b0", "face": "F1:top"},
         "edge1": {"body": "F1.b0", "edge": "E{F1:side0|F1:top}"}, "offset1": 10,
         "edge2": {"body": "F1.b0", "edge": "E{F1:side3|F1:top}"}, "offset2": 15}}}
{"type": "construction_point", "definition": {"type": "face_offset", "offset": -10,
  "face": {"body": "F1.b0", "face": "F1:side(c2)"}, "near": [60, 20, 40]}}
```

**`coordinates`** (Construct › Points from Coordinates): `x`, `y` and `z`
(mm; `definition.x`, `…y`, `…z`) from the origin of `frame` along its axes.
`frame` is `"origin"`, the component's own origin and axes, or a frame of a
plane datum: a Coordinate System, a joint origin, an origin or construction
plane, a planar face (its origin, its x and y axes, its normal as z). An
axis or anything else is refused. Each point is a feature of its own with
its own `frame` and values; the panel's OK adds its rows as one undo step
(`merge_undo`). Reorient Design turns the values of points in the
component's own frame with its axes, as a Move's X, Y and Z.

```json
{"type": "construction_point", "definition": {"type": "coordinates", "frame": "origin",
  "x": 10, "y": -5, "z": 0}}
{"type": "construction_point", "definition": {"type": "coordinates", "frame": "F4",
  "x": "run_x", "y": 0, "z": 7.5}}
```

A 3D sketch's point linked to a construction point (the source
`{"datum": "F7"}`): [Sources of linked
references](sketch-3d.md#sources-of-linked-references). Converted to a
planar sketch, it becomes the projection of the point ([Construction
planes, axes and points as sketch
references](#construction-planes-axes-and-points-as-sketch-references)).

Code: `PointDefinition::FaceOffset` and `PointDefinition::Coordinates`
(`core/model/src/features/construction/point.rs`), `SpatialSource::Datum`
(`core/sketch/src/spatial.rs`, `source_geometry` in
`core/model/src/features/spatial_sketch.rs`), the commands
`pointOffset` and `pointsFromCoordinates`
(`app/commands/ConstructCommands.cpp`), the 3D sketch's linked-point snap
(`Sketch3dController::addPickedCandidates`).
Tests: `core/model-tests/features-construction/src/point_offset_tests.rs`
(the base on XY, an offset plane and a block's top against the
`place_frame` of the same placement with offsets 0, 5 and -5, Flip; a
taller block, the offset and a distance edited; a sphere face along its
normal at the pick; refusals; rows in the component's frame and in a
Coordinate System turned a quarter, the frame and a value edited, saved and
opened again, one undo for the batch; refused frames; a Flex item routed
through both kinds; a 3D sketch line linked to both, its Pipe made again
when they move), `core/sketch/src/spatial_tests.rs`
(`linked_sources_round_trip_and_keep_their_kind`) and
`app/tests/sketch3d_model.cpp` (the source in words).

#### Path limits in the preview

The preview of a `construction_plane` of type `along_path` and of a
`construction_point` of type `along_path` (`add_feature` and
`edit_feature`) reports, beside its `datum`, where its path begins and
ends and where the datum stands on it, for the panel's markers at
Distance 0 and 1 and its Distance handle (an arrow for a point) that drags
the datum along the path:

```json
"datum": {"type": "point", "point": [25, 0, 0]},
"path_limits": {"start": [0, 0, 0], "end": [60, 40, 0], "length": 100, "closed": false,
                "at": 25, "tangent": [1, 0, 0]}
```

- `start`, `end`: the path's points at the fractions 0 and 1 (with
  `physical`, at the lengths 0 and `length`), through the same path
  evaluation as the datum (`EvalContext::path_point`): the chain's order,
  `reversed` (its stored direction), the occurrences the path is linked
  from; in the datum's coordinates, as `datum.origin` is.
- `length`: the path's length in mm, as its fractions measure it
  (`resolve_path_length`, `core/model/src/features/geom_ref.rs`): the sum of
  a sketch chain's pieces, a 3D sketch's route or an Intersection Curve
  measured along it; for a path of body edges how far the fraction 2 lies
  past the fraction 1 along the end tangent, as the kernel's chain goes on
  straight past its end.
- `closed`: the two points one, within the join tolerance of where they
  lie (`join_tolerance_of`): a closed sketch chain, a circle, a closed
  route.
- `at`: how far along the path the datum stands, in mm from its start:
  the `distance` times `length`, or with `physical` the `distance` itself.
  The value the preview was made with, so that the handle starts from the
  place the preview shows (not from a value typed since).
- `tangent`: the path's unit tangent there, the way the distance grows,
  in the datum's coordinates (for a plane its normal before `flip`; with
  `flip` the `datum`'s normal points against it).

Left out for the other construction planes and points and for coordinate
systems, and when the limits cannot be told (the datum is made all the
same). Not kept in the result store (construction features are not
storable). Nothing in the saved definition changes.

Code: `PathLimits`, `path_limits` and `PathLimits::standing_at`
(`core/model/src/features/construction/plane.rs`),
`ConstructionPointDef::evaluate`
(`core/model/src/features/construction/point.rs`),
`Extras::path_limits`, `Document::preview_path_limits`
(`core/model/src/document/datums.rs`), `checked_preview`
(`core/model-api/src/lib.rs`). Tests: `core.model-tests.api`
(`plane_along_path_limits_3529_tests.rs`: a sketch chain listed both ways
and reversed, one curve, a fixed line, a circle, a sketch on XZ, an edit's
preview, other planes without; `plane_along_path_handle_3895_tests.rs`: a
chain's first edge and past its corner, Physical Distance, Reverse Normal
turning the normal and not the tangent, a reversed path, an edit's
preview; `point_along_path_handle_4639_tests.rs`: a chain's first line and
past its corner, Physical Distance, a reversed path, an edit's preview
with the definition's keys unchanged, a point from coordinates and a
coordinate system without limits). The panel:
[app/COMMANDS.md, Drag handles of construction points and Coordinate System](../../../../app/COMMANDS.md#drag-handles-of-construction-points-and-coordinate-system-mitcad4639).

#### Display size and Keep Screen Size

How large the application draws a construction plane or axis is its
display size ([Display size of planes and
axes](app-and-agents.md#display-size-of-planes-and-axes),
`set_datum_display_size`); where it is drawn without one is the `drawn`
of the [datum queries](#datum-queries-datums-and-datum). The size can be
given with the feature, in the same undo step, and a plane or axis can be
drawn at a size on the screen instead of in millimetres.

| Command | Fields | Result |
|---|---|---|
| `set_datum_screen_size` | `uid` (a construction plane or axis), `on` (true: drawn at a size on the screen; false: in millimetres) | undo step `Keep Screen Size Plane1` / `Model Size Plane1` unless nothing changes; nothing recomputed |
| `set_datum_display_offset` | `uid` (a construction plane), `offset` (`[x, y]`, mm along the plane's `x_axis` and `y_axis` from the middle of where it is fitted, each at most 1 000 000 either way; null, left out or `[0, 0]`: back there) | undo step `Move Plane1` unless nothing changes; nothing recomputed; another feature is refused (`Axis1 has no display position: …`) |

- A **display size** is one number (a plane's square's side, an axis's
  length) or, for a plane only, `[width, height]` along the `x_axis` and
  `y_axis` of its `drawn` `rect`. `[40, 40]` is kept as `40`. The type is
  `DisplaySize` (`features/construction/drawn.rs`).
- A plane's **shift** (`display_offset`) moves the drawn rectangle within
  the plane. It counts from the fitted middle, so the drawing keeps its
  distance when what the plane is made from moves. An edit that turns the
  plane's normal round (`flip`) turns the shift's y with the `y_axis`, so
  that the drawing stays where it is.
- `add_feature` and `edit_feature` take `display_offset` and `screen_size`
  as they take `display_size` below, in the same undo step: for a new
  feature left out is none and off, an edit keeps what is left out, and a
  null `display_offset` clears it. `screen_size` true on another feature
  type is refused (`only construction planes and axes keep a screen size`).
- `add_feature` takes `display_size` (mm; a `construction_plane` or
  `construction_axis` only, greater than 0 and at most 1 000 000; left
  out or null: none): the feature and its display size in one undo step
  (the add's label). `edit_feature` takes it too (mm, as above; null
  clears it; left out keeps it as it is): the edit and the size in one
  undo step (the edit's label; `Resize Plane1` when the definition stays
  as it was).
- A `display_size` on another feature type is refused before anything is
  added (`only construction planes and axes have a display size`), so is
  one out of range (`the display size of the plane must be greater than 0
  and at most 1000000 mm, got 0`); an edit refuses them before it changes
  the feature. Code: `DisplayOptions` (`core/model-api/src/lib.rs`),
  `Document::check_datum_display_size`, `check_datum_display_offset`
  (`document/browser.rs`).
- A preview (`preview` of `add_feature` or `edit_feature`) takes the same
  `display_size`: its `datum` `drawn` is at that size (`source`
  `display_size`); null draws it fitted, left out an edited feature's own
  size (`Document::preview_drawn`). `display_offset` likewise;
  `screen_size` is taken and changes nothing in `drawn`.
- The `feature` query lists a construction plane's or axis's
  `display_size` and `display_offset` (left out when none) and
  `"screen_size": true` (left out
  when off): an edit panel reads them while the timeline is rolled back.
  The `datums` and `datum` queries list `"screen_size": true` too.
- `set_datum_screen_size` changes only the drawing: the datum, what
  sketches and features use, and its `display_size` (the size it is drawn
  at when the switch goes off again) stay as they are; the `drawn` extent
  is still the size in millimetres. It is off for every feature until
  set. The design file keeps it on the feature (`"screen_size": true`,
  left out when off; another value is refused, one on another feature type
  reads without it), a copy of the feature keeps it, deleting the feature
  forgets it, a design comparison lists it as a `screen_size` change and
  an exported script sets it with `set_datum_screen_size`. Code:
  `Document::set_datum_screen_size`, `DocState::datum_screen_sizes`.
- How the application draws it: [app/COMMANDS.md](../../../../app/COMMANDS.md),
  "Display Size and Keep Screen Size of construction planes and axes".

Tests: `core/model-tests/api/src/datum_size_panel_4634_tests.rs` (a
plane added at 5 m and an axis at 30 m with undo, redo and the file; sizes
and types refused with nothing added; an edit setting, keeping, clearing
the size and the size alone, one step each; the preview at the pending
size; Keep Screen Size on a plane and an axis with undo, the file, off
again with the size kept, a point refused, deletion);
`tools/ui-construction-display-size-test.sh`.

#### Construction planes, axes and points as sketch references

`sketch.project` takes a construction plane, axis or point, or an origin
datum, as its `source`: `{"datum": "F5"}`, `{"datum": "z"}`, `{"datum":
"origin"}`. No `body`. The feature is a construction plane, axis or point
(or a joint origin or coordinate system, whose datum is a plane) before
the sketch in the timeline, in the sketch's component, or in another
component through `occurrence` (and `context`), as other geometry is
projected. What it adds (`crate::sketch::datum_project::datum_curves`):

| Source | Project (`section` false) | Intersect (`section` true) |
|---|---|---|
| point | a projected point where it falls on the plane along the sketch's normal | refused: `a construction point does not cross the sketch's plane: use Project to place it on the plane` |
| axis | a guide line along its direction in the plane, 100 mm long (`GUIDE_LENGTH`), its middle where the axis's origin falls on the plane; a point there when the axis is normal to the plane | the point where it crosses the plane; refused when it is parallel to the plane (`… is parallel to the sketch's plane, so it does not cross it`) or lies in it (`… lies in the sketch's plane, so there is no single point …`) |
| plane | refused: `a construction plane is not projected: use Intersect for the line where it crosses the sketch's plane` | a guide line along the line where the planes cross, 100 mm long, its middle at the point of that line nearest the plane's origin; refused for a parallel plane (`the construction plane is parallel to the sketch's plane, so they do not cross in a line`) and for the sketch's own plane (`the construction plane lies on the sketch's plane, so there is no single line where they cross`) |

Guide lines are construction geometry whatever `construction` says: they
bound no profile. They and the points are projected entities like any
other (fixed, `reference`), so dimensions and constraints use them. Other
refusals, in words with the names in the detail: a feature that is no
construction plane, axis or point, one after the sketch, one of another
component picked without its occurrence.

Linked (`linked`), the sketch keeps a projection whose `source` is
`{"datum": "F5"}` (in text and messages `F5/datum`, `xy/datum`,
`ProjectionSource::Datum`) and `section` as given; each evaluation makes
the curves again from the datum as it then is (`features::sketch::
linked_datum`, reading the construction feature for the recompute cache),
so that they follow edits to the construction feature and its
parameters, also after saving and opening again. A datum that then gives
nothing (a plane turned parallel to the sketch) leaves the projection's
last geometry, as a lost source does. Unlinked, the curves stay where
they were made. A 3D sketch made from such a sketch does not keep the
projection linked.

Code: `core/sketch/src/datum_project.rs`, `ProjectionSource::Datum`
(`core/sketch/src/lib.rs`), `core/model-commands/src/document/datum_projections.rs`
(`Document::project_datum`), `core/model/src/features/sketch.rs`
(`source_curves`, `linked_datum`). Tests: the unit tests in
`datum_project.rs` and `core/model-tests/sketch-refs/src/datum_references_3238_tests.rs`.

#### Construction planes moved into a component placed differently

`move_to_component` with an existing `destination` ([Choosing an
existing or new destination](assemblies.md#choosing-an-existing-or-new-destination)) also
takes construction planes when the destination is placed differently from
the source: the plane is made again in the destination's coordinates and
keeps its place and orientation in the design, its definition (an Offset
Plane's distance, a plane through points or lines) and its parameters. Its
origin datums (`"xy"`, `"x"`, `"origin"`, …) and fixed planes, axes and
points become fixed ones where they were (`{"origin", "normal",
"x_axis"}`, `{"origin", "direction"}`, `{"point"}`), a fixed plane's frame
is moved along; construction features, faces, edges and sketches it is
made from go with it (the move's dependency plan) or, held by other
components, are read through its links. A sketch on such a plane moves
with it and keeps its frame on the plane.

What each definition keeps:

- `offset`, `offset_through_point`, `angle`, `midplane`, `two_edges`,
  `three_points`, `edge_and_point`, `fixed`: the place, the normal and the
  axes in the plane, so sketches and planes made on it may go along;
- `tangent_at_point`, `along_path`, `normal_at_point`, and the planes above
  made from a planar face: the place and the normal; the axes in the plane
  follow the destination's (as when the plane is made there), so the move
  is refused while a feature uses the plane ("its axes in the plane follow
  the component's, and Sketch3 is made on them");
- refused with the reason: `tangent` (it turns about a curved face's axis,
  whose sense the component's axes set), `perpendicular_at_point`,
  `flange_wall`, a plane along a fixed path, one that takes a line from a
  face's axis or is made on a mount frame.

The refusal is the picker's `reason` for that destination (the Browser's
drag shows it before the release) and the command's error, ending with
"choose Create New or a destination with the same placement". After the
recompute and before the move is kept, every moved plane is compared with
where it was in the design (its place and normal, and its axes when
something is made on it): a plane that would turn (a circular edge read
as its line, whose sense follows the axes) refuses the move, which changes
nothing. Coincident placements change no definition. Construction axes and
points are refused for differing placements.

Code: `document/move_destination.rs` (`check_plane_rebase`,
`rebase_planes`, `same_plane`), `features/construction/plane.rs`
(`rebase_kind`, `rebase`). Tests:
`core/model-tests/assembly/src/move_planes_3413_tests.rs`.

### coordinate_system

`coordinate_system` is construction geometry: a frame with its origin at
a point and its axes along edges, axes or faces, for sketches, joints,
Align and exports. It is named `CoordinateSystem1`, `CoordinateSystem2`,
...

```json
{"type": "coordinate_system",
 "origin": {"body": "F2.b0", "vertex": "V{F2:end(r{…})|F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"},
 "z_axis": {"body": "F2.b0", "edge": "E{F2:end(r{…})|F2:side(c1[c4,c2])}"},
 "x_axis": {"body": "F2.b0", "edge": "E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"},
 "flip_z": false, "flip_x": false, "offset": "0 mm", "angle": "0 deg"}
```

| Field | Takes | Default |
|---|---|---|
| `origin` | a point ([geometric references](#construction_plane-construction_axis-construction_point)): a vertex, a construction point, the origin point, a sketch point, a circular edge (its center) or a straight one (its middle), a circle or an arc of a 2D or 3D sketch (its center) | required |
| `z_axis` | a direction: an edge (straight, or a circle's axis), an origin or construction axis, a sketch line, a circle or an arc of a 2D or 3D sketch (its axis), a curve feature's straight curve (`{"feature": "F4"}`, [References to geometry](core.md#references-to-geometry)), a plane's normal (an origin or construction plane, a planar face, another coordinate system: its Z), a cylinder's, cone's or torus's axis, or a point (a vertex, a construction point, the origin point, a sketch point, a fixed point: the direction from `origin` to it) | the component's Z |
| `x_axis` | a direction as `z_axis`, turned square to Z (projected onto the plane normal to it) | the component's X so turned (its Y when X is along Z) |
| `y_axis` | a direction as `z_axis`, given instead of `z_axis` or `x_axis`: with `x_axis` and without `z_axis`, Y is turned square to X and Z follows as X × Y; with `z_axis` (or the component's Z) and without `x_axis`, Y is turned square to Z and X follows as Y × Z | none |
| `flip_z`, `flip_x`, `flip_y` | turn that axis round and the axis that follows with it (Y with Z and X, Z with X and Y, X with Z and Y), so the frame stays right-handed | false |
| `offset` | along Z, mm (a value or expression) | 0 |
| `angle` | about Z (turns X and Y), after the flips | 0 |

```json
{"type": "coordinate_system", "origin": "F1", "x_axis": "F2", "y_axis": {"feature": "F5"}}
```

- **Directions.** A straight edge points away from the origin: from its
  end nearer the origin to the other one, so that edges picked at a
  corner run into the body. A point gives the direction from the origin
  to it. Any other reference keeps its own direction (a face's outward
  normal, an axis's direction, a circle's axis, a curve from its start to
  its end).
- **Its datum** is a plane with the frame (as a joint origin's): the
  `datum` and `datums` queries give `type` `plane`, `origin`, `x_axis`,
  `y_axis` and `normal` (Z). So everything that takes a plane with its
  frame takes it: a sketch on it (`sketch.create` with `"plane": "F5"`:
  the sketch's x and y along the frame's X and Y, also with `upright`, and
  its YZ and XZ planes as own frames: [An upright sketch
  frame](sketch-geometry.md#an-upright-sketch-frame)), a joint's or joint
  origin's geometry (the frame itself), Align's plane, and another
  coordinate system's `z_axis` (its Z).
- It follows its references through the timeline (topological names as
  elsewhere): an edit or a parameter that moves the corner or turns the
  edges moves the frame. The references are geometry of the feature's own
  component, in its coordinates.
- It makes no body; it has a light bulb as construction geometry has
  (`set_feature_visible`; View › Show's construction hides it with the
  rest), and its datum is not kept in the result store. It has no path
  limits and no `drawn` extent.
- **Refusals**: a body for an axis (`… is not an axis, an edge or a face
  with an axis`); something not a point for the origin; the same
  reference for two axes (`… is selected twice`); all three axes (`a
  frame takes two of its Z, X and Y axes: leave one of them out`); a flip
  of the axis that follows (`Z follows from the X and Y axes: flip X or Y
  instead`, and the same for Y and X); a feature that makes no curve as
  `{"feature"}`. Evaluation fails for an X axis along Z (`the X axis is
  along the Z axis: pick an X axis across it`), a Y axis along X or Z,
  a point at the origin as an axis (`the vertex is at the frame's origin:
  it gives no direction, pick a point away from it`), a curve that is not
  one straight line, and a face neither planar nor round about an axis.
- Tests: `core/model-tests/features-construction/src/coordinate_system_tests.rs`,
  `core/model-tests/features-curves/src/frame_picks_5478_tests.rs`
  (curve features, points, sketch circles and the Y axis), the ctest
  `cli.frame_picks` (the same with the geometry kernel, a circular edge's
  frame, and the reporter's design when it is there).
- Move/Copy takes a coordinate system whole as a frame to move from or
  to ([Coordinate System to Coordinate System; moved feature
  curves](solid-features.md#coordinate-system-to-coordinate-system)).

#### Exports in a frame

`export`'s `coordinates` takes `{"frame": <coordinate system>}` (its uid or
name, [Feature names are not
unique](core.md#feature-names-are-not-unique)): the bodies are
written where the design shows them, taken into the frame: a point at
the frame's origin is written at (0, 0, 0), one along its X at (d, 0, 0).

```json
{"cmd": "export", "path": "for-cam.step", "coordinates": {"frame": "CoordinateSystem1"}}
```

- STEP, IGES, BRep and OBJ: each placement the kernel writes
  (`ExportBody::placements`, [Coordinates and placements of
  exports](import-export.md#coordinates-and-placements-of-exports)) is the design's
  placement followed by the move into the frame, so a body of the root is
  a placed instance of its part in a STEP file, as a moved component's
  body is; the geometry itself is not changed. STL and 3MF place their
  meshes the same way.
- A coordinate system of a component is taken where the component's
  first occurrence places it (where the view shows it).
- Refused: a feature that is no coordinate system (`Sketch1 is not a
  coordinate system`), a name no feature has (`there is no coordinate
  system Nowhere`), one without a frame at the marker (rolled back,
  suppressed or failed: `CoordinateSystem1 has no frame at the timeline
  marker`), a USDZ file (`a USDZ file keeps the design's coordinates`),
  and the bodies on the print bed (`on_bed`, `plates`, `plan`: `bodies
  are put on the print bed from the design's coordinates, not in a
  coordinate system`).
- `mitcad-cli export … --coordinates <coordinate system>` sends it.

Tests: `core.model.features-construction` (`coordinate_system_tests.rs`: the
frame at a corner with its axes along edges, flips, offset and angle, a
face's and an origin plane's normal, the component's axes, following a
parameter, a sketch on it, the refusals; STL, STEP, IGES, OBJ and BRep
exports in it with the mock kernel), `cli.export_coordinate_system`
(`tools/cli/tests/coordinate_system.json`: the block written to STEP,
IGES and STL in a frame at its corner and read back with the corner at
the origin and its edges along X and Z within 1e-6 mm), the UI test
`tools/ui-coordinate-system-test.sh`.

### measured_parameter

A timeline feature that keeps one value of what Measure measures in a
read-only parameter of its own (kind `reference`), set at its place in the
timeline, so that the features after it use the value by name and it
follows when the measured geometry changes. As a bound length's value,
the value belongs to a place in the timeline, not to the marker as an
annotation's dimension does. The application's Make Parameter… in Measure
adds it (app/COMMANDS.md, "Make Parameter from Measure").

```json
{"cmd": "add_feature", "def": {"type": "measured_parameter",
  "parameter": "total_length1 = 389.149 mm", "value": "total_length",
  "picks": [{"geometry": {"body": "F2.b0", "edge": "E{F2:end(r{…})|F2:side(c1[c4,c2])}"}},
            {"geometry": {"body": "F4.b0", "edge": "E{…}"}, "occurrence": "O1"}]}}
```

- **`parameter`**: the feature's own parameter. A new one is given as
  `name = value` (or a plain value, which names it `d<n>`); the value is
  only its start, the recompute sets the measured one. Edits name it
  (`"total_length1"`, as the `feature` query's `def` gives it); another
  parameter is refused (`parameter: a measured parameter sets a parameter
  of its own; …`), and a new value for it is refused as for any
  reference. Its unit is the document's length unit, its square or cube
  for an area or a volume, its angle unit for an angle; an edit to a value
  of another kind (an area instead of a length) gives it the unit of the
  new kind.
- **`value`**: `length` (one edge), `total_length` (the edges' lengths
  added), `area` (one face, or a body's surface area), `total_area` (the
  faces' areas added), `volume` (one body), `diameter` and `radius` (a
  round edge or face), and between `picks` and `second`: `distance`
  (across two parallel planes, planar faces or construction planes;
  between anything else the closest distance, as Measure's main
  Distance), `minimum_distance`, `angle` (of two planes' normals, 0 to
  π; of two lines or axes, or a line and a plane, the acute one; kept in
  radians as every angle of the model, shown in the angle unit), and
  Measure's Main Distance's other two ([Measure with
  axes](#measure-with-axes)): `axis_distance` (an axis on one side at
  least: a cylindrical, conical or toroidal face, a circle or an arc, a
  construction or origin axis; its distance from the other side's axis,
  straight edge, point or parallel plane, the `measure` query's
  `axis_distance`) and `maximum_distance` (two cylindrical faces or
  circular edges with parallel axes: their farthest points across the
  axes, the query's `max_distance`, only where both points lie on the
  picks). Of one face or several (Measure's rows of Selection 1's
  faces): `boundary_length` (their boundary: the edges that
  bound one face of the picks alone, an edge two picked faces share, a
  bend's tangent line between them and a seam left out), `outer_boundary`
  (its outer loop: the longest of the loops on the faces' outer wires)
  and `inner_boundary` (the other loops, the holes', added); faces of
  several bodies or placements each body placement's boundary, added. Of
  one face (Measure's Total boundary length, Outer and Inner
  of the face) the same three as the `measure` query gives them for it
  ([Boundary lengths of a face](#boundary-lengths-of-a-face):
  `boundary_length`, `outer_boundary_length`, `inner_boundary_length`; on
  a curved face the rims that run all the way round are outer); a face
  without holes is all outer, its `inner_boundary` 0. Of one point:
  `x`, `y` and `z`, the X, Y or Z of a vertex, a
  construction point or the origin in the feature's component's
  coordinates (the design's for the root), signed, the `measure` query's
  `point`. Between `picks` and `second`: `dx`, `dy` and
  `dz`, the second point's X, Y or Z minus the first's, of the points the
  distance is measured between, as Measure's Δx, Δy and Δz: by default the
  `measure` query's `main_points` (across two parallel planes their gap's
  points, else the closest ones); with **`along`** `"axis_distance"` the
  axis distance's points (`axis_points`), with `"maximum_distance"` the
  farthest points (`max_points`), as Measure's Main Distance chose them.
  `along` is refused on any other value (`along: … is measured without the
  points of a distance; …`). Of
  one sheet-metal body ([A sheet body's Flat Pattern
  boundary](#a-sheet-bodys-flat-pattern-boundary)): `flat_total`,
  `flat_outer` and `flat_inner`, its Flat Pattern's boundary length, outer
  and inner, the `measure` query's `boundary_length`,
  `outer_boundary_length` and `inner_boundary_length`. Every one of these
  is a length. Of a wing, with `wing` in place of picks, the values under [A
  wing's values](#a-wings-values).
- **`wing`**: the Wing or the Wing Structure whose value is kept, a feature
  before this one in the same component; only for a wing's values, which take
  no `picks`, `second` or `along`.
- **`picks`** (Measure's Selection 1) and **`second`** (Selection 2, only
  for `distance`, `minimum_distance`, `angle`, `axis_distance`,
  `maximum_distance`, `dx`, `dy` and `dz`): each `{"geometry",
  "occurrence"}`, the geometry a face, an edge, a vertex, a body, a
  construction plane, axis or point or an origin datum ([References to
  geometry](core.md#references-to-geometry)), the occurrence path from the
  feature's component to the component it is of (empty: the feature's
  own), placed through the placements at this point of the timeline. A
  sketch curve or point, a fixed plane or a mount frame is refused, so is
  a pick twice, a second pick where the value takes none, and several
  picks for a value of one pick (`length`, `area`, `volume`, `diameter`,
  `radius`, the `flat_` ones, `x`, `y`, `z`); a pick other than a face for a boundary of
  faces (`the body has no boundary length: pick faces`), other than a
  body for a Flat Pattern's (`the face has no Flat Pattern outer boundary
  length: pick a sheet-metal body`), and other than a vertex, a
  construction point or the origin for a coordinate (`the face has no X
  coordinate: pick a vertex, a construction point or the origin`).
- **Measuring.** As the `measure` query measures (the kernel's `measure`
  and `measure_between`): a pick's sizes on its body's own shape when a
  rigid motion places it, two picks in one frame. A face or edge a sketch
  change renamed is found as other features find theirs. The axis
  distance and the maximum distance are worked out as the `measure` query
  works them out (`mitcad_model::measure_axes`: the same axes, points and
  checks), each pick placed in the feature's coordinates. A pick whose
  body is gone, or that does not give the value (`the face has no
  length`; `the picks have no axis distance: …`, `the picks have no
  maximum distance: …`), fails the feature; the parameter keeps its last
  value and the features that use it keep using that value, as a bound
  length's. A boundary of faces is worked out from the kernel's
  `face_set_edges` (the faces' edges, the faces each lies between, its
  vertices, its length and whether it lies on a face's outer wire), the
  edges joined into loops where they share a vertex, as Measure's rows
  work it out. A Flat Pattern's boundary is the body's sheet at this point
  of the timeline developed with the settings a new Flat Pattern item
  gets (the blank's sizes are the same with any fixed panel, x axis or
  side), its loops measured as the Flat Pattern DXF cuts them; a body that
  is no sheet there (`the body is not a sheet-metal body at this point of
  the timeline: …`) or whose Flat Pattern cannot be developed (`the Flat
  Pattern of the body cannot be developed: <the Flat Pattern's reason>`)
  fails the feature and the parameter keeps its last value.
- **Order.** The value is known only after the feature: a feature before
  it that uses the name, directly or through other parameters'
  expressions, is refused with the parameter, the feature and the user
  named (`total_length1 is what MeasuredParameter1 measures: Extrude1,
  before MeasuredParameter1 in the timeline, cannot use it (through
  parameter d3); only features after MeasuredParameter1 can`), as for
  driven dimensions. Renaming and Where Used… work as for every parameter.
- **Assemblies.** Its picks' occurrence paths follow the operations that
  change occurrences (Replace Component, moving features between
  components, copies of occurrences), as a bound length's. Added while a
  sub-component is active, the feature is in that component's timeline
  and its paths lead from there: none for the component's own bodies,
  `"O2"` for a body of the component its occurrence O2 places in it; a
  path from the root (`"O1/O2"`, as the view picks it) leads nowhere from
  the sub-component and fails the feature (`… is placed in Root, not in
  …`). The application makes Measure's paths relative before it adds the
  feature (app/COMMANDS.md, "Make Parameter from Measure").
- **Undo.** Adding it is one undo step; Undo takes the feature and its
  parameter away.

Tests: `core.model.analysis` (`measured_parameter_4708_tests.rs`, mock
kernel, whose `measures_edge_lengths` gives an edge's length: a total
length driving a later Extrude and following the box, a gone pick,
the order refusal;
`measured_parameter_4787_tests.rs`: with a sub-component active, its own
box's total length and a held component's edge through that occurrence,
holding and following their boxes;
`measured_parameter_5597_tests.rs`: two holes' walls, their axis and
maximum distances as the `measure` query gives them, following the second
hole moved;
`measured_parameter_5629_tests.rs`: two faces of a box, their boundary,
outer and inner following the box, a sheet plate's Flat
Pattern boundary following its width; the boundary's rules in
`core/model-leaves/src/features/measured_parameter/boundary_tests.rs`;
`measured_parameter_6005_tests.rs`: one face's boundary, outer and inner
equal to the `measure` query's with and without holes, following the
box; a corner's, a construction point's and the origin's X, Y and Z;
Δx, Δy and Δz between the box and a construction point, signed both
ways, equal to the query's `main_points`; a gone corner),
`cli.measured_parameter_6005` (`tools/cli/tests/measured_parameter_6005.json`,
real kernel: a box top with a hole and a cylinder's wall with a cross
hole, their boundary, outer and inner as the query gives them; a hole's
wall without holes; a corner's X, Y and Z and two corners' signed Δx, Δy
and Δz following the box; two hole walls' Δx along the axis distance and
the farthest points following the moved hole; the box suppressed),
`cli.measured_parameter` (`tools/cli/tests/measured_parameter.json`, real
kernel: a block's 8 edges, the Extrude following its sketch, an area, a
volume, an angle, a distance, the suppressed block; a plate's two holes'
axis, maximum and minimum distances following the second hole moved),
`cli.measured_parameter_boundary`
(`tools/cli/tests/measured_parameter_boundary.json`, real kernel: a
bracket's Flat Pattern outer, inner and total following the plate's
width; a box's top and side with a hole, their boundary, outer and inner
following the box, the box suppressed; a body that is no sheet) and the
UI tests `ui-measured-parameter` (Make Parameter… in Measure's panel),
`ui-measure-main-distance` (the Axis and Maximum distance rows).

#### A wing's values

```json
{"cmd": "add_feature", "def": {"type": "measured_parameter",
  "parameter": "wingspan1 = 0", "value": "wingspan", "wing": "F1"}}
{"cmd": "add_feature", "def": {"type": "measured_parameter",
  "parameter": "structure_mass1 = 0", "value": "structure_mass", "wing": "F2"}}
```

| `value` | What it is | Unit |
|---|---|---|
| `wingspan` | the projected span with the wingtips, of the halves the wing has: from end to end with both, from the root to the end with one | length |
| `planform_area` | the panels seen from above, without the wingtips and as if no section were turned, of the halves the wing has | area |
| `aspect_ratio` | the whole wing's: the span of both halves' panels squared by their area, without the wingtips; the same for one half and for both | none |
| `mean_aerodynamic_chord` | the integral of the chord squared along the span by that of the chord, over the panels, without the wingtips | length |
| `rib_count` | the ribs of the halves that have the structure; the root's rib that both halves share is one | none |
| `spar_length` | the axes of all spars together, of the halves that have the structure | length |
| `structure_volume` | the structure's bodies | volume |
| `structure_mass` | the same by their materials, a plain number of kilograms: expressions have no unit of mass | none |
| `center_of_gravity_x`, `center_of_gravity_y`, `center_of_gravity_z` | of the same bodies, in the coordinates of the wing's component | length |

The first four are given for a Wing and for a Wing Structure, whose wing they
are of; the others for a Wing Structure only (`a wing alone has no rib count:
choose a Wing Structure`).

The bodies are those of the structure at the feature's place in the timeline,
each once: a hole that a feature before it cuts counts, a body it took is gone.
Neither the wing the structure is made in nor stock or outlines for the
workshop are among them, and one half is not doubled for the other. A body's
material is its own, else the one the structure gives it, else its component's
default, the design's, else steel. Setting a material makes the values that
count it anew, and the features that use them. A structure without mass has no
center of gravity: the feature fails in words and its parameter keeps its last
value.

The order is that of every measured parameter: the wing, the structure and
whatever else is before it cannot use the value, directly or through other
parameters (`wingspan1 is what MeasuredParameter1 measures: Wing1, before
MeasuredParameter1 in the timeline, cannot use it; only features after
MeasuredParameter1 can`), so nothing depends on itself. The application makes
them with Inspect › Wing Parameter (`app/command-notes/wing-parameter.md`).

Code: `core/model/src/features/wing_values.rs`. Tests: its own (the planform
of a half and of a whole wing, the nearest material),
`core.model.features-construction` (`measured_wing_7785_tests.rs`, mock kernel:
every value of one half and of both, a later box that follows the wing and a
material, the refusals), `cli.wing_aircraft_link` (real kernel, against the
airfoils' formulas).

## Construction sets

A construction set is a named group of a component's Browser rows that
collects the inputs and results of a surfacing session as they are made:
while it is the **active** set, every new sketch (planar or 3D),
construction feature (plane, axis, point, coordinate system or any curve
feature: every feature of the Browser's Construction folder) and surface
body of its component joins it. It is
organisation only, as a folder of the Bodies folder is: its items keep
their component, their place in the timeline and their references, and a
set changes no geometry, timeline, bill of materials or export. Each
command below is one undo step that recomputes nothing, none when nothing
changes. Set names are unique in the design.

A member, in commands, in the query and in the design file:
`{"feature": "F5"}` (a sketch or construction feature of the set's
component; in commands also its name, refused when several features have
it) or `{"body": "F7.b0"}` (a body of the set's component at the marker;
in commands also its name). An item is in one set at most.

| Command | Fields | Effect |
|---|---|---|
| `add_construction_set` | `name` (the next free `ConstructionSet<n>` when left out or empty), `component` (uid or name; the active component when left out), `activate` (default true) | undo step `Add Construction Set Guides`; with `activate` the set becomes the active one (the set active before is not any more) and its component the active component; refused: a name another set has, a component linked from another file or around a design edited in place; result `name`, `component`, `active` |
| `activate_construction_set` | `name` | the set becomes the active one and its component the active component; undo step `Activate Construction Set Guides`; result `name`, `component` |
| `deactivate_construction_set` | | no set is active any more; undo step `Deactivate Construction Set Guides`, none while no set is active; result `name` (the set that was active, or null) |
| `set_construction_set_members` | `name`, `add`, `remove` | `add` puts items into the set (each out of the set it was in), `remove` takes items out (a member removed need not be in the design any more); refused: a feature that is not a sketch or construction geometry (`Extrude1 is not a sketch or construction geometry`), an item of another component (`Sketch3 is not in Rail`); undo step `Change Construction Set Guides`; result `name`, `members` (the count) |
| `rename_construction_set` | `name`, `new_name` | undo step `Rename Construction Set ConstructionSet1`; refused: an empty name, a name another set has |
| `delete_construction_set` | `name` | the set alone, never its items, which go back to their usual Browser folders; undo step `Dissolve Construction Set Guides` |

| Query | Fields | Result |
|---|---|---|
| `construction_sets` | | every set in the order added: `name`, `component`, `component_name`, `active`, `members` in the order they joined: each with `kind` (`feature`, `body`), its uid (`feature` or `body`), `name` (its current name), `type` (a feature's: `sketch`, `spatial_sketch`, `construction_plane`, …), `exists` (its item, or the feature that made the body, is in the design) and `active` (false for a feature suppressed or after the timeline marker, and a body not at the marker) |

- **New items join the active set** in the undo step that makes them, so
  that undo and redo take an item and its membership together: a sketch
  or construction feature of the set's component the edit adds (Create
  Sketch, a 3D sketch, a construction plane, a paste), and a surface body
  (a sheet, not a solid or a mesh) of that component at the marker that
  the result before the edit did not have, made by a feature the edit adds
  or changes. The surface feature itself (Extrude with `surface`, Patch,
  Loft, …) stays in the timeline only; its body is the member. A marker
  moved or an earlier feature edited brings no body in; an item in a set
  already stays in its set. Undoing the set's creation takes the items
  made after it out of the design first, as always.
- **Only in the active component**: an edit that makes another component
  active (Activate Component, New Component, an activation as the design
  opens) leaves the set inactive in that step;
  Activate on the set makes its component active again.
- **A deleted item leaves its set** in the step that deletes it, and so
  does an item moved into another component (`move_to_component`,
  `move_history_into_component`); a deleted component takes its sets
  along. Undo brings them back with the item. A body that a later feature
  consumes or that the marker rolls back stays a member, inactive.
- **The design file** keeps the sets in `construction_sets` (`name`,
  `component` unless the root, `"active": true` on the active one,
  `members`), left out when there are none; a design without them has none
  and keeps its Browser as it is. A name listed twice and two active sets
  are refused; a set of a component the file does not have and a member
  whose item it does not have are left out when the design is read.
- MCP has the six commands (their schemas in
  `core/mcp/src/schemas/construction_sets.rs`) and the query. An exported
  script lists the sets among what its replay lacks.

In the application: the sets' rows before each component's Bodies folder
in the Browser, New Construction Set on a component's row and in the
Surface tab's Construct group with Deactivate Construction Set
(app/COMMANDS.md "Construction Sets"). Code:
`core/model/src/document/construction_sets.rs` (`ConstructionSet`,
`ConstructionMember`, `construction_kind`, `Document::add_construction_set`,
`activate_construction_set`, `deactivate_construction_set`,
`set_construction_set_members`, `rename_construction_set`,
`delete_construction_set`; `DocState::prune_construction_sets` and
`DocState::gather_into_active_set`, called after every edit),
`core/model-api/src/construction_sets.rs`, `core/model/src/file/v2.rs`
(`construction_sets`). Tests: `core.model.assembly`
(`core/model-tests/assembly/src/construction_set_tests.rs`): a 3D guide
sketch, a construction plane, a sketch and its surface body join the
active set (not the surface feature, not a solid body), each still
editable and recomputed; another set or none takes the new items while
the earlier keep theirs, and another component made active leaves the
set inactive; undo and redo of an item with its membership; the design
file read back, a design without sets writing none; members added and
taken out, the set renamed and deleted, the items staying, without a
recompute. `app.unit` (`browser_construction_sets.cpp`): the Browser's
rows.

## Selection sets

A selection set is a name and a list of links to items of the design:
bodies, occurrences and features (sketches, construction geometry and
joints are features). It changes no geometry, timeline, bill of materials
or export: every command below is one undo step that recomputes nothing,
none when nothing changes. Members are kept by reference, the way the
selection names items, never by name, so a renamed item stays a member
and the query lists its new name.

A member, in commands, in the query and in the design file:

| Member | Fields |
|---|---|
| a body | `body` (uid `F2.b0`; in commands also its name at the marker), `occurrence` (the path from the root that places it, `O1/O4`; left out in the root) |
| a feature | `feature` (uid `F5`; in commands also its name, refused when several features have it), `occurrence` as for a body |
| a component placed in the design | `occurrence` alone (its path from the root; the root itself is refused) |

In commands an `occurrence` path may name the occurrences (`Arm:1/Pin:2`)
instead of their uids. A member must be in the design: a body at the
timeline marker, a feature in the timeline, placed where its path says (a
feature or body of another component than the path's end is refused, `…
is not in Rail:1`). Each member is kept once, in the order first given.

| Command | Fields | Effect |
|---|---|---|
| `add_selection_set` | `name` (the next free `SelectionSet<n>` when left out or empty), `members` (default none) | undo step `Add Selection Set Favourites`; refused when another set has the name; result `name`, `members` (the count) |
| `set_selection_set_members` | `name`, `members` (all of them; left out: those it has), `add`, `remove` | `members` replaces them, then `add` adds those not in it yet and `remove` takes those out (a member removed need not be in the design any more); undo step `Change Selection Set Favourites`; result `name`, `members` (the count) |
| `rename_selection_set` | `name`, `new_name` | undo step `Rename Selection Set SelectionSet1`; refused: an empty name, a name another set has |
| `delete_selection_set` | `name` | the set alone, never its items; undo step `Delete Selection Set Favourites` |

| Query | Fields | Result |
|---|---|---|
| `selection_sets` | | every set in the order added: `name`, `members`: each with `kind` (`body`, `component`, `feature`), its reference (`body` or `feature`), `occurrence` (the path, `""` in the root), `path_name` (`Arm:1/Pin:2`, when placed by an occurrence), `component` (the component it is in), `name` (its current name: the body's, the feature's, the occurrence's), `type` (a feature's type: `sketch`, `extrude`, `joint`, …), `exists` (its item is in the design) and `active` (false for a feature suppressed or after the timeline marker, and a body that is not at the marker) |

- **A deleted item leaves every set** in the undo step that deletes it:
  a feature deleted takes its members and those of the bodies it made out
  of every set; an occurrence deleted takes itself and what it places.
  Undo brings them back with the item. A body that a later feature
  consumes, removes or that the marker rolls back stays a member, inactive.
- **A moved item takes its members along**, in the undo step that moves
  it: the features (and the bodies they made) that `move_to_component`
  (into new components or a `destination`) or
  `move_history_into_component` puts into another component are placed by
  the occurrence path that leads there now, and so are the bodies a
  `transfer_bodies` moves (seen at its source's path: at its
  destination's); an occurrence reparented (`reparent_occurrence`) takes
  the paths through it along (the occurrence's own member and what it
  places); Save Component as Design with Replace renames the members'
  references as it renames the comments'. A member that becomes one the
  set has already is kept once. Undo puts them back with the move. Deleting
  or rolling back a body transfer later does not take its bodies' members
  back to the source.
- **The design file** keeps the sets in `selection_sets` (`name`,
  `members` as above, with uids), left out when there are none; a member
  whose item the file does not have is left out when the design is read,
  a name listed twice is refused.
- MCP has the four commands (their schemas in
  `core/mcp/src/schemas/document.rs`) and the query.

In the application: the Browser's Selection Sets folder, Create Selection
Set in the row and view menus (app/COMMANDS.md "Selection Sets"). Code:
`core/model/src/document/selection_sets.rs` (`SelectionSet`,
`SetMember`, `Document::add_selection_set`, `set_selection_set_members`,
`rename_selection_set`, `delete_selection_set`,
`DocState::prune_selection_sets`, called after every edit;
`follow_set_members` and `follow_set_paths`, called by the moves),
`core/model-api/src/selection_sets.rs`. Tests: `core.model.assembly`
(`core/model-tests/assembly/src/selection_set_tests.rs`), `app.unit`
(`browser_selection_sets.cpp`) and the UI tests
`tools/ui-selection-sets-test.sh`.

## Datum queries: datums and datum

| Query | Fields | Result |
|---|---|---|
| `datums` | `origin` (also the origin datums) | per datum: `uid`, `name`, `type` and its geometry; `display_size` and `display_offset` where set; `"screen_size": true` where Keep Screen Size is on; `folder` where it is in [a folder of the Construction folder](app-and-agents.md#folders-of-sketches-and-construction); a construction plane's or axis's `drawn` (below) |
| `datum` | `uid` (`F3`, or an origin datum by id or name in any case: `"xy"`, `"XY"`, `"xz"`, `"yz"`, `"x"`, `"y"`, `"z"`, `"origin"`) | `type` `plane`: `origin`, `normal`, `x_axis`, `y_axis`; `axis`: `origin`, `direction`; `point`: `point`; `display_size`, `display_offset`, `screen_size` and `drawn` as `datums` gives them |

A coordinate system's or a joint origin's datum is a plane with its frame.
Where a feature wants a line or a point, a joint origin also gives its z axis
through its origin, and its origin; a coordinate system does not.
`display_size` is set by `set_datum_display_size` ([Display size of
planes and axes](app-and-agents.md#display-size-of-planes-and-axes))
or with the feature, `screen_size` by `set_datum_screen_size` ([Display
size and Keep Screen Size](#display-size-and-keep-screen-size)).

**Where a construction plane or axis is drawn (`drawn`).** Without a
`display_size` a construction plane or axis is drawn at the size and shape
of what it is made from, worked out with the feature
(`features/construction/drawn.rs`), so it follows the model. The `datums`
and `datum` queries (and a construction feature's preview, under `datum`)
give it as `drawn`:

| Field | Meaning |
|---|---|
| `source` | `fitted` (what it is made from), `display_size` (its resize handles' size) or `default` (nothing to measure) |
| `rect` | a plane's: `center`, `x_axis`, `y_axis` (unit, in the plane), `width`, `height` (mm, the margin included) |
| `segment`, `length` | an axis's: `start`, `end` (along its direction), and the distance between them |
| `size` | with `display_size` and `default`: the square's side, a rectangle's `[width, height]` or the line's length |

- A plane made on or from a face (`offset`, `offset_through_point`,
  `angle`, `tangent`, `tangent_at_point`, `midplane`): a rectangle over
  the faces' outlines seen along its normal (`Kernel::face_boundary`,
  else `Kernel::face_outline`), along their longest straight edge, else
  along the plane's `x_axis`; made from another construction plane, over
  that plane's extent (without its margin).
- A plane through edges or points (and one on a face without an
  outline, and `perpendicular_at_point`, edge-on to its face): a square
  over where it cuts the boxes of the bodies its references are on, else
  over the referenced geometry.
- A plane made through a point (`three_points`, `edge_and_point`,
  `normal_to_line`, `normal_at_point`, `offset_through_point`,
  `tangent_at_point`, `perpendicular_at_point`) is drawn at the size above
  (or the default one), centred on its point as seen along its normal, the
  first one of three.
- An axis: along its edge's, faces', planes' or points' extent, else
  where it passes through their bodies' boxes.
- The margin all round: 5 % of the larger side, at least 3 mm. Nothing
  to measure (a `fixed` or `flange_wall` plane, an offset of an origin
  plane, a `fixed` axis): `default`, 100 mm about the datum's origin.
- A `display_size` draws a square of that side or a rectangle of that
  width and height (a line of that length) about the middle of the fitted
  extent (about the origin, or the point it is made through, without one);
  null brings the fitted extent back. Origin datums, points, joint
  origins and coordinate systems have no `drawn`.
- A plane's `display_offset` moves the `rect` from there and is in its
  `center`; `source` still says what sets the size.
- With Keep Screen Size on, `drawn` is still the size in millimetres.
- Tests: `core/model-tests/api/src/datum_drawn_extent_tests.rs` (a plane
  off a face and one off that plane, an axis along an edge, the default,
  a display size over it, a rectangle, a shift that follows the face and is
  reset, a plane about its first point, the file, an edit followed), the unit tests in
  `features/construction/drawn.rs`; `app.ui-*construction-size`.

`analysis_shape` with `{"shape": "datum", "uid": "F3", "size": 100}`
gives a datum's shape for display: a square face, an edge or a vertex
([Section Analysis](#section-analysis) lists the other shapes).

## Measure

| Query | Fields | Result |
|---|---|---|
| `measure` | `a`, `b` (optional) selections ([Selections by names and as entities](#selections-by-names-and-as-entities)); `a_at`, `b_at` (optional, where a click hit each pick, [Where a pick was clicked](#where-a-pick-was-clicked)); `face_range` (optional, two faces, [Bounded face separation](#bounded-face-separation)); `explode` (optional, [Measure in an exploded view](#measure-in-an-exploded-view)) | `a`, `b`: `kind` and `volume`, `area`, `length`, `point`, `circle` {`center`, `axis`, `radius`, `sweep`}, `wall` {`diameter`, `radius`} of the cylindrical face a closed edge that is no circle goes round ([Measure in the design](#measure-in-the-design)), `axis` {`origin`, `direction`} ([Measure with axes](#measure-with-axes)), `plane` {`origin`, `normal`} of a planar face or a datum plane (the middle of the face on its plane, the normal out of the material), `line` {`origin`, `direction`} of a straight edge or sketch line (its start and the unit direction to its end), a face's `boundary_length`, `outer_boundary_length`, `inner_boundary_length` ([Boundary lengths of a face](#boundary-lengths-of-a-face)), a sheet body's `flat_pattern` ([A sheet body's Flat Pattern boundary](#a-sheet-bodys-flat-pattern-boundary)), a toroidal face's `torus` ([A toroidal face's ring](#a-toroidal-faces-ring)), `occurrence` (the path resolved, by ids, for a selection that gave one), `at` (for a pick with a click) as they apply; with `b` also `between`: `main` (`"offset"` or `"distance"`), `main_points` (the main dimension's two endpoints), `distance` (the finite shapes' minimum), `on_a`, `on_b`, `inside`, `angle` (null unless both have a normal, a direction or an axis), `offset` (only for two parallel planes, [Measure in the design](#measure-in-the-design)), `axis_distance`, `axis_points`, `center_distance`, `max_distance`, `max_points` (two round picks with parallel axes, their farthest points across the axes) ([Measure with axes](#measure-with-axes)), `maximum_distance` (with `face_range`) |

The distance between an extrusion's end face and a datum plane, and the
area of the end face:

```json
{"query": "measure", "a": {"body": "F2.b0", "face": "F2:end(r{c1})"}, "b": {"datum": "xy"}}
```

- Units: mm, mm², mm³, radians.
- Volumes, areas and centres are integrated as [How volumes and
  areas are computed](#how-volumes-and-areas-are-computed) says.
- Kernels without an analysis answer with an error (`the geometry kernel
  does not support …`).
- `Document::analysis(query, json)` (C++ `analysis`) answers `measure`,
  `properties`, `interference`, `section`, `compare_step` and `datums` as
  text (`mitcad-cli`) or pretty JSON.
- Two planar faces in parallel planes are measured from a few points of
  each (a point inside it, its vertices) whose foot on the other's plane
  lies in the other face: the gap of the planes, with that point and its
  foot as the closest points, instead of the general distance of every
  edge and vertex of the two faces; when no such point is found, the
  general distance. Measurement objects take the same way.
- The application's Measure and the selection card send each pick's
  occurrence and the explode view shown.

### Selections by names and as entities

A selection is one of:

- **Fields:** `{"body": "F2.b0"}` with an optional `"face"`, `"edge"` or
  `"vertex"`, or `"opening"` and `"at"` (one open edge, below),
  `{"datum": "F5"}` (a construction feature, or an origin
  datum), or `{"sketch": "F4", "curve": "c3"}` or `{"sketch": "F4",
  "point": "p1"}` (a sketch's curve or point, below), each with an
  optional `"occurrence"` ([Measure in the
  design](#measure-in-the-design));
- **an entity** as `ui_state` lists the selection (below);
- **text:** `"Body1"`, `"F2.b0"`, `"Body1/F2:end(r{c5})"`, `"xy"`, `"F5"`.

They take what an agent has at hand without looking up ids first, and
every refusal names the values that would be taken (`api::analysis`
`resolve_selection`, `occurrence_path`, `selection_transform`):

- **Occurrence paths by names.** `occurrence` is a path from the root by
  occurrence ids (`"O1/O4"`), by the occurrences' names as the
  `components` query gives them (`"Arm:1/Pin:2"`), or
  both mixed (`"O1/Pin:2"`); spaces around the `/` do not
  matter. A name matches in any case, and a component's name alone
  (`"Arm/Pin:2"`) matches its occurrence where that
  component is placed only once. The answer gives the path resolved, by
  ids: `a.occurrence` and `b.occurrence` (`"O1/O4"`) for each selection
  that gave one. A name that matches nothing where the path has got to is
  refused with the occurrences there (`invalid occurrence path “…”:
  there is no occurrence Block:9 in Assembly; its occurrences are
  O1/O2 (Assembly:1/Block:1), O1/O3 (Assembly:1/Block:2)`), and one that
  matches several likewise (`'Block' in Assembly is any of …`).
- **Errors name the placements.** A body or construction feature of a
  component placed more than once, without an occurrence, is refused
  with each path that places it and its names (`Plane1 is in a
  component placed 3 times: O1/O2 (Arm:1/Pin:1),
  O1/O3 (Arm:1/Pin:2), O1/O4 (Arm:1/Pin:3); give one as occurrence`). An occurrence that
  does not place it, a path through the wrong parent (`Pin:2 is
  placed in Arm, not in …`) and an occurrence that does not
  exist (`occurrence O9 does not exist`) are refused with the same list
  (`…; Plane1 is placed at O1/O2 (Arm:1/Pin:1), …`); a root body or
  datum given another occurrence: `… is in the root: give no occurrence,
  or ""`. At most ten paths are listed, then `… and n more; the instances
  query lists them`. [Measurement objects](#measurement-objects)' picks
  are placed by the same code and refused with the same texts, and a
  body of Section Analysis's shapes (`section`, `clip`) given an occurrence
  that does not own it lists the paths that do.
- **Origin datums by name.** `datum` (and a text selection) takes the
  origin datums by id or name in any case: `"xy"`, `"XY"`, `"xz"`,
  `"yz"`, `"x"`, `"y"`, `"z"`, `"origin"`; with `occurrence` it is that
  occurrence's own origin datum. Anything else that is no construction
  feature is refused as `invalid datum top: a construction feature
  ("F5") or an origin datum ("xy", "xz", "yz", "x", "y", "z", "origin")`.
  The `datum` query takes them the same way.
- **The entity form.** A selection can be an entity as `ui_state` lists
  the selection and `ui_select` takes it: `kind`, `owner`, `name`,
  `occurrence` (its `geometry`, `reference` and `text` are taken and not
  used, so an entity can be passed on unchanged). `face`, `edge` and
  `vertex` are `{"body": owner, kind: name}`, `body` is `{"body":
  owner}`, `plane`, `axis` and `point` are `{"datum": owner}` (`name`
  empty), each with the entity's `occurrence`; so `{"kind": "point",
  "owner": "origin", "name": "", "occurrence": "O1/O3"}` is that
  occurrence's origin point. `sketch_curve` and
  `sketch_point` are `{"sketch": owner, "curve" | "point": name}`. Other
  kinds (profiles, components, sketches, features) are refused (`a sketch
  entity cannot be
  measured: …`), as is an entity that also gives `body`, `face`, `edge`,
  `vertex`, `datum`, `opening`, `at`, `sketch`, `curve` or `point`.
- **One open edge of a surface body.** An edge of one face only, on the
  open boundary of a surface body, has no name. It is given by the opening it lies on, as a
  definition names one (`faces`, the faces the opening's edges bound, and
  `index` among the openings along the same faces, 0 when left out), and a
  point `at`, in the coordinates of the body (its component's), that picks
  the opening's nearest edge:
  `{"body": "F2.b0", "opening": {"faces": ["F2:side(c1)"], "index": 1},
  "at": [20, 0, 10]}`, with an optional `occurrence`. It is `a` or `b` as
  any edge is and answers as one: `kind` `"edge"`, `length`, a round one's
  `circle` and `axis`, and `between` with the distance, the angle and the
  rest. The entity form takes it as the view names it, `kind` `"edge"` and
  the `name` `{"at": [...], "opening": {...}}`. The exact edge is measured
  (`Kernel::free_edge_copy`, a copy of that edge alone;
  `features::sheet_edges::single_free_edge`), and the body stays as it is.
  An opening the body does not have is refused (`the surface has no open
  edge where it was picked: pick the edge again`), and so is an `opening`
  without `at` or the other way round. A Measured Parameter and the
  annotations take named picks only.
- **A sketch's curve or point.** `{"sketch": "F4", "curve":
  "c3"}` or `{"sketch": "F4", "point": "p1"}`, with an optional `occurrence`,
  is `a` or `b` as any other pick, where the sketch as last solved has it: a
  curve answers as an edge, a point as a vertex, and `between` has the
  distance, the angle, `axis_distance` and `center_distance` as for a body's
  edges and vertices. The exact curve is measured (`Kernel::free_curves`,
  `core/model-api/src/measure_sketch_picks.rs`). A curve or point the sketch
  does not have is refused (`Sketch1 has no solved c99`). The selection card
  shows a pair of sketch picks from it.

Tests: `api::measure_tests` (`occurrence_paths_are_taken_by_names`,
`the_entity_form_measures_as_the_fields`: a component placed three times
in a nested assembly),
`measure_open_edge_6374_tests` (open edges on the mock kernel) and
`cli.measure_open_edges_6374` (`tools/cli/tests/measure_open_edges_6374.json`,
OCCT: an open box's rim and a tube's round ends),
`measure_sketch_pick_6968_tests` (sketch curves and points on the mock
kernel) and `cli.measure_sketch_picks_6968` (OCCT).

### Measure in the design

The `measure` query measures every selection where the design shows it,
as Section Analysis cuts each occurrence (`world`):

- **Occurrence.** A selection given as fields takes an optional
  `occurrence`: the path of occurrences from the root that places its body
  or datum (`"O1/O4"`; `""` or none for the root). The body is placed by
  that path's transform (the body is not changed): a selection alone,
  and two of one placement, are measured on the body as it is and their
  points, circles and closest points moved by the transform when it is a
  rigid motion; otherwise, and for two placed apart, on a moved copy. A
  datum is placed likewise (a construction feature's datum is in its
  component's coordinates; an origin datum with an occurrence is that
  occurrence's origin). The path can also name the occurrences
  (`"Arm:1/Pin:2"`, [Selections by names and as
  entities](#selections-by-names-and-as-entities)). Without `occurrence`,
  a body or construction feature of a component placed exactly once is
  placed there; one placed more than once is refused with the paths that
  place it (`body F4.b0 is in a component placed 2 times: O1/O2
  (Assembly:1/Block:1), O3/O2 (Assembly:2/Block:1); give one as
  occurrence`), and an occurrence that does not place it as well
  (`occurrence O1 does not place body F4.b0; body F4.b0 is placed at
  O1/O2 (Assembly:1/Block:1), …`). Text selections (`"Body1/…"`, `"F5"`)
  take the only placement the same way. The root's bodies and datums are
  measured without a copy.
- **Design coordinates.** `point`, `circle.center` and `circle.axis` of
  each selection and `between`'s `on_a`, `on_b`, `main_points`, `distance`
  and `angle` are in the design's coordinates; lengths, areas and volumes
  do not change with the placement.
- **Round items stored as splines.** An edge within 1e-6 mm
  of a circle and a face within 1e-6 mm of a cylinder or a sphere have the
  `circle` of the exact one, whatever curve or surface the kernel stores
  them as (`geometry::edge_circle`, `geometry::analytic_surface`: the walls
  and rims of holes in a rebuilt sheet body, some imported ones); a spline
  edge's `sweep` is the angle between its ends, 2π where they meet. So a
  measurement's `diameter` and `radius` and a Measured Parameter's take
  them too. A curve farther from a circle has no `circle`: the line
  where a hole leaves a curved face or a slanted plane is in general none.
  Tests: `core.measure_round_splines`, `cli.measure_round_splines`.
- **A rim that is no circle.** A closed edge that is neither straight nor a
  circle and goes once all the way round the only cylindrical face beside it
  has that face's size as `wall` {`diameter`, `radius`}, beside its `length`:
  how wide the hole is (`geometry::rim_cylinder`; a face stored as a spline
  counts within 1e-6 mm of a cylinder). The values are the face's own,
  nothing is fitted to the edge. They are not in `circle`, so that no reader
  takes the edge for a circle: it has no centre, no axis, no
  `center_distance` or `axis_distance`, and no Measurement or Measured
  Parameter of a diameter. An edge between two cylindrical faces (crossing
  holes) has its `length` alone, as which diameter is meant is not known; so
  has one that closes beside the axis or is one of several pieces of a rim.
  Tests: `core.measure_rim_wall`, `cli.measure_rim_wall`.
- **Offset.** When both selections are planes — planar faces (the face's
  plane as the kernel gives it, `Kernel::face_plane`) or datum planes —
  and their normals are parallel or opposite within 1e-6 rad (the
  assembly constraints' tolerance), `between` also has `offset`: the
  distance between the two planes along the normal, in mm and never
  negative. The closest `distance` stays: it is longer than the offset
  when the faces do not overlap across the normal. Planes that are not
  parallel, and bodies, edges and vertices, have no `offset`.
- **Main result.** `between.main` is `"offset"` for these parallel planar
  pairs, otherwise `"distance"`. `distance` and `on_a`/`on_b` are always
  the finite shapes' closest-point measurement. `main_points: [[x,y,z],
  [x,y,z]]` gives the main dimension's endpoints in design coordinates.
  For a plane gap they are perpendicular to the planes: the closest
  common projection when minimum and gap agree within 1e-6 mm, otherwise
  the first face's middle (or datum origin) and its foot on the second
  plane. `mitcad-cli measure` and text analysis label the selected value
  `Distance: … mm (main: offset|distance)` and add `Minimum distance`
  only when it differs by more than 1e-6 mm; the text output keeps the
  Offset line.
- **The app.** Measure sends each pick's occurrence, labels the main
  value **Distance**, adds **Minimum distance** immediately below only
  when distinct, and draws the line between `main_points`. The selection
  card sends the occurrence too.

A side placement's Offset is measured this way: a profile placed on the
side of an upright one from end A or end B with Offset 100 (a typed `100`
is 100 mm) has its face nearer that end 100 from the end's plane, and
from the middle its middle 100 past the target's middle, at every turn
(*Side placements*; a tilted part's Offset is to its foot's long point,
*Tilt*).

Tests: `api::measure_tests` (nested occurrences, a component placed twice,
the root unchanged, parallel faces overlapping or not, of two
occurrences, against construction and origin planes, and planes that are
not parallel), `build::side_offset_tests` (the side placement's Offset
from end A, end B and the middle, turned, typed without a unit), on the
mock kernel's measure of the selections' boxes
(`MockKernel::measures_selections`); `tools/cli/tests/construction.json`
(the offset of two faces and of a face and a construction plane on the
OCCT kernel); `tools/cli/tests/measure_planar.json` and `geometry.analysis`
(a synthetic stepped shell's gaps 16/48/58 mm and distinct exact minima);
the shared `tools/ui-scripts/measure-planar.mitcad-ui` on Windows (the
primary Distance, distinct Minimum distance, the
perpendicular dimension and the equal-distance case).

### Measure in an exploded view

The `measure` query takes `"explode": {"name": <view>, "time": <seconds>}`
(no `time`: every step done; [Exploded views](assemblies.md#exploded-views)):
each pick is measured where the view shows it, a body by its occurrence's
explode motion (or its own, a body of the view's component), a datum with
its occurrence; distances, angles, axes, planes and points are in the
design's coordinates as shown. What the view does not move is measured
where the design has it. A view that is not there is refused (`there is
no explode view Gone`). The application's Measure and selection card send
the view shown (app/COMMANDS.md "Exploded views").

### Measure with axes

The model takes each pick's geometry from the kernel's descriptions
(`Kernel::face_geometry`, `Kernel::edge_geometry`, `Kernel::vertex_point`,
`Kernel::face_plane`), places it by its occurrence ([Measure in the
design](#measure-in-the-design)) and works out the rest itself
(`mitcad_model::measure_axes`, which the measured parameter shares):

- **Axis.** A selection with an axis gets `axis`: `{"origin": [x, y, z],
  "direction": [dx, dy, dz]}` in the design's coordinates, the direction
  a unit vector. A cylindrical or conical face: its axis through the
  `origin` the kernel gives (the axis point nearest to the face's centre
  on the OCCT kernel, the direction along its largest component); a
  toroidal face: through its centre; a circle or an arc: through its
  centre along its normal; a construction or origin axis: through its
  origin. Planar faces, straight edges, vertices, spheres and
  bodies have none.
- **Angle.** `between.angle` is the kernel's where it has one (two planar
  faces' normals 0 to π, straight edges, a straight edge and a planar
  face); otherwise for every pair with a normal (a planar face, a datum
  plane), a direction (a straight edge) or an axis: two axes or an axis
  and an edge 0 to π/2, an axis against a plane 0 to π/2 from the plane.
  Null when either has none (a vertex, a body, a sphere).
- **Axis distance.** With an axis on one side at least, `axis_distance`
  (mm) and `axis_points` (`[on a, on b]`): another axis or a straight
  edge's line — parallel within 1e-6 rad: their distance, from `a`'s
  axis point (or its foot on `a`'s axis) across; skew: the common
  perpendicular's length and ends; meeting: 0 and the point twice; a
  vertex, a construction point or a sphere's centre: the perpendicular
  distance from the axis and the foot; a plane parallel to the axis: the
  offset, from the axis point to its foot on the plane; a plane across
  the axis: no distance (its `angle` tells). The closest `distance` stays
  (between the surfaces of two cylinders, not their axes).
- **Centre distance.** Two circles or arcs: `center_distance`, the
  distance of their centres.
- **Maximum distance.** Two
  round picks (each a cylindrical face, or a circle or an arc) whose axes
  are parallel within 1e-6 rad: `max_distance` (mm) and `max_points`
  (`[on a, on b]`), their farthest points across the axes: in a
  cross-section square to the axes, each point beyond its own axis away
  from the other on the line through both axes, so that `max_distance`
  is the axis distance and both radii. The cross-section is a circle's
  plane (two circles must lie in one plane within 1e-5 mm), else the one
  through `a`'s axis point, where `axis_points` measures; coaxial picks
  are measured along a fixed direction square to the axis. Given only
  where both points lie on the picks (within 1e-5 mm of the face, the
  kernel's nearest point of every piece of its name; within an arc's
  sweep): a partial face or an arc that does not reach there, a cone, a
  torus, an axis, skew axes or circles in different planes get none,
  nothing approximated. Not the face range's `maximum_distance` (the
  largest gap of two planar faces, [Bounded face
  separation](#bounded-face-separation)). The main distance stays
  `main`'s; the application's Measure can show this one or the axis
  distance as its main row (`app/COMMANDS.md`, *Measure: Main Distance*).
- **Text.** The text form (`mitcad-cli analysis`, `mitcad-cli measure`)
  adds `axis through [..] along [..]` to a selection's line and
  `Axis distance: <d> mm, from [..] to [..]`, `Centre distance: <d>
  mm` and `Maximum distance: <d> mm, from [..] to [..]`.

The app shows the axes and draws them (`app/COMMANDS.md`, *Actions and
tools*).

Tests: `mitcad_model::measure_axes::tests` (the geometry: parallel, skew and
meeting axes, axes against edges, points and planes, circles' centres),
`api::measure_tests` (cylinders' axes in the design, turned by an
occurrence and repeated, against a plane, a cone's axis against a
straight edge, circles against origin axes, on the mock kernel's
`surfaces` and `edge_curves`); `tools/cli/tests/measure_axes.json`
(`cli.measure_axes`, on the OCCT kernel: parallel and skew cylinders, a
cylinder against its top, a chamfer's cone against an upright edge, a
circle against a construction axis, a Pin placed turned as an
occurrence); the Maximum distance:
`mitcad_model::measure_axes::tests` (parallel cylinders, coplanar circles, a
cylinder and a circle, coaxial picks, points on an arc),
`api::measure_tests` (parallel cylinders placed by occurrences, coplanar
circles, and none for a half face or an arc that the farthest point
misses, skew axes, circles in two planes, a cone, a plane or an axis; the
mock's `cylinder_points` and `half_cylinders`),
`tools/cli/tests/measure_maximum.json` (`cli.measure_maximum`, on the
OCCT kernel: two parallel holes' walls, their rims, a wall and a rim);
`tools/ui-measure-test.sh` (the panel's axis lines, the axis and centre
distances, the axes drawn).

### Boundary lengths of a face

The answer for a single face has `boundary_length`, in mm: the face's
outer boundary and every hole's boundary added together, each edge once;
a seam (where a closed surface such as a cylinder's meets itself) and a
degenerated edge (a cone's apex) bound nothing and are left out
(`analysis::boundary_length`). Measure shows it as **Total boundary
length**. The circle's `sweep` (2π for a full circle) tells a trimmed arc
from a full circle; its chord is `2 · radius · sin(sweep / 2)`.

A single face with at least one hole, planar or curved (cylindrical,
conical, spherical, toroidal and free-form faces), also has two numbers in
mm: `outer_boundary_length`, the length of the face's outer boundary, and
`inner_boundary_length`, the boundaries of all its holes added together.
They follow `boundary_length`'s rules (each edge once; seams and
degenerated edges left out; an edge that the outer boundary shares with a
hole counts as outer), so the two add up to `boundary_length`
(`analysis::boundary_split`). A face without holes (a band, a whole
ball), an edge, a body and several faces have neither.

- **A planar face** (a face that lies in a plane, a flat spline face too:
  an imported face, a sheet body's wall): the outer boundary is its outer
  wire (`BRepTools::OuterWire`), the holes every other wire.
- **A curved face**: the wires do not tell the outline from the holes (a
  hole that crosses the surface's seam shares a wire with the band's
  rims), so the face's boundary is traced into closed loops: each wire's
  edges in the order the face runs them, cut where an edge bounds nothing
  (a seam, a pole), the pieces joined end to start again (the two halves
  of a hole across a seam make one loop). Each loop is followed in the
  surface's parameters, each edge moved by whole periods to go on where
  the one before it ended:
  - a loop that ends whole periods from where it began runs round the
    surface and goes through: **outer** (both rims of a full cylindrical
    band or a cone's frustum, the ends of a ring's segment, a ring round
    a sphere's pole);
  - a loop that closes on itself is **outer** when the face lies inside
    it (the outline of a trimmed wall) and **inner** when the face lies
    outside it (the rim of a cutout), as the face's own orientation runs
    its loops.

  A closed surface bounded only by cutouts (a ball or a ring with holes
  drilled into it) has `outer_boundary_length` 0. A curved face whose
  boundary does not close into loops (an edge inside the face) has
  neither field.

`mitcad-cli measure` prints them after the boundary length (`outer
boundary length … mm, inner boundary length … mm`). Measure shows them as
**Outer** and **Inner** under **Total boundary length**
(`app/COMMANDS.md`, *Measure: a planar face's Outer and Inner*).

```json
{"query": "measure", "a": {"body": "F1.b0", "face": "F1:top"}}
→ {"a": {"kind": "face", "area": 537.168…, "boundary_length": 137.699…,
         "outer_boundary_length": 100, "inner_boundary_length": 37.699…, …}}
{"query": "measure", "a": {"body": "F1.b0", "face": "F1:side0"}}
→ {"a": {"kind": "face", "boundary_length": 316.104…,
         "outer_boundary_length": 237.079…, "inner_boundary_length": 79.025…, …}}
```

Code: `geometry/analysis/src/measure.cpp` (`boundary_length`,
`boundary_split`, `boundary_loops`, `outline_loop`),
`core/cpp/bridge/analysis.cpp` (`analysis_measure`),
`core/model-api/src/analysis.rs` (`measurement_json`,
`measurement_text`). Tests: `geometry_analysis` (`test_boundary_lengths`:
a box face, the same face with a hole, a cylinder's wall without its seam,
a cone's side without its apex; `test_boundary_split`: a 30 × 20 mm
plate's top face with holes of radius 2 and 4 mm, outer 100 mm and inner
12π mm adding up to the total, the same face as a flat spline, none for a
face without holes or a cylinder's wall, a band without holes;
`test_curved_boundary_split`: a perforated trimmed cylindrical wall, its
outline 20π + 80 mm and its holes the drilled rims by an independent
integral; the same wall as a spline face; a full band drilled across,
the holes off and across the seam, both rims outer; a drilled conical
frustum; a drilled ball, outer 0 and its holes 12π mm; a drilled ring,
the holes off and across its seam, outer 0),
`core/model-api/src/analysis.rs` (`boundary_split_tests`: the two fields
and the CLI's text, none without holes, a curved face's fields and text,
outer 0 kept), `cli.measure_boundary_split_text`
(`tools/cli/tests/measure_boundary_split.json`: the plate made by the CLI,
its top and bottom faces' three lengths),
`cli.measure_boundary_split_curved_text`
(`tools/cli/tests/measure_boundary_split_curved.json`: a quarter tube's
outer wall with two round holes, alone and as the second pick beside a
drilled plate's top face).

### A sheet body's Flat Pattern boundary

The answer for a whole body (`{"body": …}`, its entity form `{"kind":
"body", …}` or its name) that is a sheet-metal body at the marker has
`flat_pattern`, the lengths of its developed blank's boundary in mm:

- `outer_boundary_length`: the outer contour of the blank (of each piece
  of material, added together): the outer cutting perimeter;
- `inner_boundary_length`: its holes and cut-outs added together;
- `boundary_length`: the two added.

They are the lengths of the contours the Flat Pattern DXF cuts
(`CUT_OUTER` and `CUT_INNER`), read from the developed outline the
developed solid (`flat_pattern_shape`) is made of: each region's first
contour is outer, its others inner, consecutive pieces of one line or
circle joined, a Tear's slit closed across its mouth and counted once as
its cut line, as the drawing writes it. Bend lines, tangent lines, facet
lines, beads and forms are no boundary. Lines, arcs and circles are
exact; an ellipse or spline contour is measured along the curve. The
pattern is developed with the Flat Pattern item's settings, or, for a
sheet without an item, with those a new item gets, as an export takes
them. A sheet whose Flat Pattern cannot be developed has `flat_pattern`
with `refusal`, the Flat Pattern's own words why (*the Flat Pattern of
Bracket is invalid: …*), and `detail`, the agent's text with the ids,
where it says more. A body that is no sheet, a face, an edge, a vertex
and a datum have no `flat_pattern`. On a folded part an edge across a
bend is an arc of the inner or outer skin, whose length is not the
bend's developed length: only these values are the blank's.

```json
{"query": "measure", "a": {"body": "F3.b0"}}
→ {"a": {"kind": "body", "volume": …, "area": …,
         "flat_pattern": {"outer_boundary_length": 382.619…,
                          "inner_boundary_length": 31.415…,
                          "boundary_length": 414.035…}}}
```

Measure shows them under Bodies as the group **Body 1: Flat Pattern**
with **Total boundary length**, **Outer** and **Inner** (`app/COMMANDS.md`,
*Measure: face sets with Tangent Chain and a sheet's Flat Pattern*).

Code: `core/model/src/sheet/flat_dxf.rs` (`boundary_lengths`),
`core/model/src/document/flat_patterns.rs` (`flat_pattern_boundary`),
`core/model-api/src/analysis.rs` (`flat_pattern_boundary_json`). Tests:
`flat_dxf_tests.rs` (`boundary_lengths_are_the_drawn_contours`: the
developed L's outer and inner lengths are its DXF drawing's `CUT_OUTER`
and `CUT_INNER` entities' lengths; `a_curved_contour_is_measured_along_the_curve`),
`core.model.analysis` (`measured_parameter_5629_tests.rs`, mock kernel:
a plate's boundary following its width) and `cli.measure_flat_pattern_boundary`
(`tools/cli/tests/measure_flat_pattern_boundary.json`: a 2 mm bracket
with two 90° bends and a 10 mm hole, its blank 131.31 × 60 mm as the Flat
Pattern view gives it, its DXF's four outline lines and one circle,
Outer 382.619 mm and Inner 31.416 mm).

### A toroidal face's ring

A toroidal face has `torus` besides its area and its `axis`:

```json
"torus": {"major_radius": 25, "tube_radius": 5, "outer_diameter": 60,
          "inner_diameter": 40}
```

- The values describe the face's supporting torus (`Kernel::face_geometry`,
  its `Torus { major_radius, minor_radius }`), in mm in the design's
  sizes: `outer_diameter` is twice the sum of the major and the tube
  radius, `inner_diameter` twice their difference, as a drawing's
  silhouette circles of a torus seen along its axis are. A trimmed face (a
  fillet's or a rounding's part of a ring) or an imported one gives its
  whole ring; `tube_radius` is then the rounding's radius.
- A ring without an opening (its major radius not larger than its tube
  radius by more than 1e-7 mm) has no `inner_diameter`.
- A face placed by an occurrence keeps its sizes (a rigid motion or a
  mirror); a scaled placement is measured on the placed shape.
- Other picks (cylindrical faces, circular edges, spheres) have no
  `torus`. The text form adds `inner diameter`, `outer diameter` and
  `tube radius` to the face's line.

Measure's panel and the selection card show them as *Inner diameter*,
*Outer diameter* and *Tube radius* in the design's length unit
(`app/COMMANDS.md`).

Code: `core/model-api/src/analysis.rs` (`torus_of`, `add_torus_json`,
`measurement_text`). Tests:
`core/model-tests/analysis/src/measure_tests.rs`
(`toroidal_faces_report_their_ring`: a 25 mm ring with a 5 mm tube, inner
40 and outer 60 also where an occurrence turns it, a ring without an
opening, a cylinder's and a circle's readings without a ring),
`tools/cli/tests/measure_torus.json` (`cli.measure_torus`, the OCCT
kernel: a 25 mm ring with a 5 mm tube; a cylinder's rim rounded with 6.35
mm, its whole ring 25.4 mm inside and 50.8 mm outside; the cylinder's
circle).

### Where a pick was clicked

The query takes optional `"a_at"` and `"b_at"`, where a click hit each
pick, `[x, y, z]` in the coordinates of the pick's body (its component's,
as `SelectionItem::at` keeps it). The answer gives each such pick an
`"at"` in the design's coordinates, placed as the pick is measured: by
its occurrence and the explode view shown (`explode`). A datum is made
where it is in the design, so its click is answered as given. Measure's
callout of the last pick points there.

```json
{"query": "measure", "a": {"body": "F4.b0", "face": "F4:end(r{c1})", "occurrence": "O1/O2"},
 "a_at": [10, 5, 20]}
→ {"a": {"kind": "face", "area": 400, "boundary_length": 80, "at": [88, 35, 61], …}}
```

Tests: `core/model-tests/analysis/src/measure_click_3551_tests.rs` (a
click through two nested occurrences, a root body's, none without a
click).

### Bounded face separation

The query accepts optional `"face_range": true` with two face selections
`a` and `b`. Without it the result has no maximum. With it,
`between.maximum_distance` is either the exact **symmetric Hausdorff
distance**, in mm, or `null` when that maximum is unavailable. This is
the largest nearest-face gap in either direction:
`max(max(p in A) min(q in B) |p-q|, max(q in B) min(p in A) |p-q|)`.
It is not the largest distance between an arbitrary pair of points.
Matching parallel plates therefore have the same minimum and maximum,
without including a plate's diagonal.

The maximum is given for two bounded convex planar polygon faces, each
having one closed wire of straight edges and no holes. OCCT computes the
exact distance from every boundary vertex to the other bounded face; Rust
checks convexity and takes the maximum in both directions. Distance to a
convex face is convex, so a polygon's vertices contain its maximum.
Curved, concave, holed or unresolved/multi-piece faces return `null` for
this optional maximum; no sampled or supporting-plane substitute is used.
The ordinary exact `between.distance` and closest points remain available
even when the maximum is unavailable. Missing `b` and non-face selections
are refused.

Both faces are resolved with their occurrence placements, just as the
ordinary measure query. Supporting planes that intersect outside the
selected faces do not turn the bounded minimum into zero; touching or
intersecting bounded faces do have minimum zero. `offset` means
perpendicular separation of parallel supporting planes. The idle
selection card requests this query automatically for exactly two faces,
and without `face_range` for any other two picks.

Tests: `cli.face_separation` checks a known parallel gap, an angled pair
with minimum 5 mm and maximum 17 mm whose supporting planes meet outside
the faces, reversed picks, distinct occurrence placements, touching and
intersecting faces, and an unavailable curved maximum. The selection UI
test covers both Qt layouts, unchanged picks after a placement edit,
document units, unavailable maxima, one-face selection and clearing.

## Measurement objects

Measurements kept in the design are [Annotations](drawing-annotations.md#annotations),
and these commands are their short forms
(`core/model/src/document/annotations.rs`, `api/measurements.rs`): the
application's Annotations window. Each has a `name` (`Distance1`, `Angle1`,
…), a `color` (`#rrggbb`, or `auto`: [Annotations' look](drawing-annotations.md#annotations-height-colour-and-placement)), a light bulb (`visible`), the `kind` of value
it shows and one or two picks `a` and `b`, given as the `measure` query's
selections as fields (`{"body", "face" | "edge" | "vertex",
"occurrence"}` or `{"datum", "occurrence"}`). The picks refer to
geometry by topological names, so a measurement follows the model: it is
measured at the timeline marker whenever it is asked for, as the `measure`
query measures its picks (in the design's coordinates, [Measure in the
design](#measure-in-the-design), [Measure with axes](#measure-with-axes)).

| Command | Fields | Result |
|---|---|---|
| `add_measurement` | `a`, `b` (optional), `kind` (optional), `name` (the next free `<Kind><n>` when left out), `color` (`auto` when left out) | `name`, `kind`; undo step `Add Distance1` |
| `rename_measurement` | `name`, `new_name` | undo step `Rename Distance1` |
| `set_measurement_color` | `name`, `color` (`#rrggbb` or `auto`, any case; stored in lower case) | undo step `Colour of Distance1` unless nothing changes |
| `set_measurement_visible` | `name`, `visible` | undo step `Show Distance1` / `Hide Distance1` unless nothing changes |
| `set_measurement_kind` | `name`, `kind` | undo step `Kind of Distance1` unless nothing changes |
| `delete_measurement` | `name` | undo step `Delete Distance1` |

The kinds (`kind`) and the picks they take:

| `kind` | Picks | Value | Default name |
|---|---|---|---|
| `distance` | two | the closest distance (`between.distance`), mm | `Distance<n>` |
| `angle` | two, each with a normal, a direction or an axis | `between.angle`, radians | `Angle<n>` |
| `offset` | two parallel planes (planar faces, datum planes) | `between.offset`, mm | `Offset<n>` |
| `axis_distance` | two, one with an axis at least | `between.axis_distance`, mm | `AxisDistance<n>` |
| `center_distance` | two circles or arcs | `between.center_distance`, mm | `CenterDistance<n>` |
| `radius` | one with a circle (a round edge or face) | the circle's radius, mm | `Radius<n>` |
| `diameter` | one with a circle | twice the radius, mm | `Diameter<n>` |

- **Kept.** `add_measurement` measures the picks first and refuses those
  that are not there (`the measurement's picks: …`) and a kind they do not
  have (`the picks have no offset; they have distance, angle`). Without a
  `kind` it takes the first the picks have of: a circle's `diameter` (an
  arc's `radius`); of two picks `offset`, then `axis_distance`, then
  `center_distance`, then `distance` (each when longer than 1e-6 mm), then
  `angle` (two picks that touch), else `distance`. One pick without a
  circle has nothing to keep. Names are the measurements' own (an
  analysis or a body may have the same). `set_measurement_kind` refuses a
  kind the picks do not have now. The picks are placed and refused as the
  `measure` query's ([Selections by names and as
  entities](#selections-by-names-and-as-entities)).
- **Nothing recomputed.** The commands are undo steps that change no
  geometry and recompute nothing. The measurements are saved in the
  design file (`"measurements": [{"name", "kind", "color", "visible"
  (only when false), "a", "b"}]`, left out when there are none; as
  `"annotations"` once one has a field of the annotations; their values
  are not stored), the comparison of versions lists them by name, and Move
  to another parent rewrites their picks' occurrence paths.

The `measurements` query (the same as `annotations`) lists them in the
order added: the file form (`name`, `kind`, `color`, `visible`, `a`, `b`,
and the annotations' fields) and, measured at the marker:

- `values`: every value the picks have now, by kind (`{"distance": 40,
  "angle": 0, "offset": 40}`);
- `value`: the one of its own `kind`;
- where its dimension is drawn, in the design's coordinates: `points`
  (`[p, q]`: a length's two ends — the closest points, for `offset` the
  closest point on `a` and its foot on `b`'s plane along the normal, for
  `axis_distance` the `axis_points`, for `center_distance` the two
  centres; a `radius` from the centre to a point of the circle, a
  `diameter` across it) with, for a circle, `center`, `axis` (its unit
  normal) and `radius`; for an `angle` `arc`: `{"center", "from", "to"}`,
  the corner and the unit rays that bound the sector measured (the angle
  between them is the value): where two lines come closest, where two
  planes meet nearest the closest points (the rays in the planes, square
  to where they meet), where a line meets a plane (the line and its shadow
  in the plane); parallel picks have the middle of the closest points and
  no sector;
- or `error` instead of `value` and the geometry: `a pick is not there:
  <why>` (a body or a face that is gone, rolled back or no longer named so)
  or `the picks have no <kind> now`. Such a measurement is broken: it stays
  in the design and is measured again when its picks come back (an undo,
  the marker rolled forward). A broken one is a warning about it (`level`
  `warning` and its `notices`), unless its picks (its plane's pick, a
  frame's dimension's picks) name a feature after the timeline marker (a
  sketch edited rolls the timeline back to it): then it is
  `"rolled_back": true`, with its `error` and without `level` or
  `notices`, rolled back as those features are
  (`Document::annotation_rolled_back`, `MeasurePick::features`: a body's
  maker, the features of a face's, an edge's or a vertex's name, a datum
  feature). With the marker at the end a pick that is gone is broken.

When the values are worked out:

- **Hidden ones only when asked.** A hidden one (`"visible": false`) is
  not drawn, so it is not measured: it is listed in its file form with
  `"measured": false` and without `values`, `value`, the geometry,
  `label` (a leader's `label` stays) and `deviations`; `error` only when a
  pick's body or datum is not there at the marker (known without
  measuring). `{"query": "annotations", "measure_hidden": true}` (or
  `measurements`) measures them too, answering every one as shown ones
  are answered; the application asks so for its Annotations window and
  the editor of one.
- **Measured again only when changed.** The model keeps what each pair of
  picks gave, keyed by the picks as named, each picked body's shape
  version (the recompute's, which changes whenever the shape does: the
  `bodies` query's `version`), its component and placement, and each
  picked datum as placed. A command that changes none of these — a
  rename, a colour, a light bulb, a change to other bodies, an annotation
  hidden or shown — answers from what was kept; an undo back to a shape
  measured before as well. Failures are measured again each time. The
  last 256 kept are held, in memory only, or twice as many as there are
  annotations when that is more, so that every annotation's picks and
  plane's pick stay kept.
- Two planar faces in parallel planes are measured as the `measure`
  query measures them (a few points of each whose foot lies in the other
  face, else the general distance).

The application (`app/COMMANDS.md`, *Measurement objects*, *Annotations*)
keeps a measurement from the Measure panel, lists them in its Annotations
window, draws the shown ones in the view and in its snapshots.

Tests: `measurement_tests` (kept with a default kind, name and colour;
measured again after a parameter change and its undo; refused picks and
kinds; renamed, recoloured, hidden, changed and deleted as undo steps;
saved and read back, measured after reopening, listed by the comparison of
versions, broken entries of a file refused; a pick that is gone breaks the
measurement until the marker or an undo brings it back),
`api::measurements::tests` (the corners and rays of angles between planes,
lines, an axis and a plane, parallel picks), `document::annotations::tests`
(colours, kinds, the picks a kind needs), on the mock kernel's measure of
the picks' boxes (`MockKernel::measures_selections`).

## Physical Properties

| Query | Fields | Result |
|---|---|---|
| `properties` | `bodies` (default all), `components` ([Placed bodies, boxes and topology](#placed-bodies-boxes-and-topology)), `density`, `densities` {uid: g/cm³}, `temperature` (`C` or `F`, the preferred unit when left out) | `bodies`, one entry per placement of a body: `uid`, `name`, `occurrence` (a body of a component), `material`, `density`, `no_material`: true when no material is set for it anywhere (the built-in default gives `material`, `density` and `mass`), `component`, `component_name` and `component_bodies` (the body's component, its name and its own body count; not for the root's bodies), `path` (the occurrence path by uids, `O1/O4`; not for the root's bodies), `part` (a placed part's body: its definition with the values and the body's index as text, the same for equal parts), `volume`, `area`, `mass`, `center_of_mass` (design coordinates), `inertia` (3 × 3, at the centre of mass, along the design's axes), `principal_moments`, `principal_axes`, `bbox` {`min`, `max`, `size`} along the design's axes, `faces`, `edges`, `vertices`, `material_properties` and `material_properties_by_units` (a body with a material, [Units, decimals and material values](#units-decimals-and-material-values)); `total`: `volume`, `area`, `mass`, `center_of_mass`, `inertia`, `bbox`, `faces`, `edges`, `vertices`; with `components` also `components`: `uid`, `name`, `occurrence`; `units`, and `decimals` and `thousands_separator` when the design sets them |

- Units: mm, mm², mm³, g/cm³, kg, kg mm², radians. Density:
  `densities[uid]`, else the body's material (its own, else the nearest
  component default up the occurrence path that places it), else
  `density` for bodies without one. A body with none of these has no
  material: `material` null, `no_material` true, no `density`, `mass`,
  `inertia` or `principal_moments` (its volume, area, center and box as
  any body's), and the total then has no `mass`, `inertia` or
  `center_of_mass` but `no_material`, how many such entries it counts;
  the text answer says `no material` and `no mass`. Never steel unasked.
- Volumes, areas, centres, masses and inertia are integrated as [How
  volumes and areas are computed](#how-volumes-and-areas-are-computed)
  says.
- Kernels without an analysis answer with an error (`the geometry kernel
  does not support …`).

### Placed bodies, boxes and topology

The `properties` query places the bodies as the design places them and
also gives each body's overall size and its topology, and their totals
(`physical_extent.rs`):

- **Placed bodies**: a body counts once per occurrence that places it, as
  the [Center of Mass](#center-of-mass) query counts it. `bodies` has one
  entry per placement, in the document's order of the bodies and the
  assembly's order of the occurrences; the entry of a body of a component
  has `occurrence`, the path's name (`Arm:2`, `Frame:1/Arm:2`), and the
  root's bodies have none. Each entry's `center_of_mass`, `inertia` and
  `principal_axes` are in the design's coordinates, moved and turned by
  its occurrence (mass, volume, area and the principal moments do not
  change with a rigid placement), and its `material` and `density` are
  what the body has on that occurrence path: its own material, else the
  nearest component default up the path, else the root's, else none
  (`no_material`, no mass). Each body's properties are computed once per
  density. A body asked for in `bodies` and also in a component of
  `components` counts once per occurrence. The total adds every entry, so
  a component placed twice counts twice; over every body (neither `bodies`
  nor `components`) when every body has a material, its `mass`, `volume`
  and `center_of_mass` are the `center_of_mass` query's. A body that no
  occurrence places (a component placed nowhere) has one entry, in its own
  coordinates; the `center_of_mass` query leaves it out. One in a component
  that [Remove Component](assemblies.md#remove-component-remove_component)
  took out has an entry only when `bodies` names it.
- `bbox` {`min`, `max`, `size`}: the axis-aligned box along the design's
  axes, of the body at its entry's placement; the total's is the box
  around all the entries'.
- `faces`, `edges`, `vertices`: how many distinct faces, edges and
  vertices the body has (`Kernel::topology_counts`: an edge two faces
  share counts once, a seam edge once); the total's are the sums over the
  entries, a body counted once per placement (as its mass is). A **mesh
  body** (STL, OBJ, an imported model's mesh) has its box but no counts:
  its faces are groups of triangles, not faces on surfaces, so the three
  fields are left out, and the total sums the other bodies (it has no
  counts when no body has them).
- `components`: components whose bodies count, those of their
  sub-components included, besides `bodies`. An entry is a component's
  uid or name (`"C2"`, `"Arm"`: every placement of it counts), or
  `{"component": …, "occurrence": …}` with either or both: `occurrence`
  (a path from the root by uids, `"O1/O4"`, or by names, `"Arm:1/Pin:2"`)
  takes the component only as placed there, the way the app's selection
  of a component in the view or the browser names it. The root component
  is the whole design. The answer then lists `components` (`uid`, `name`,
  and `occurrence`, the path's name, when one was given), which Physical
  Properties' window names in its title. An unknown component or
  occurrence, or an occurrence that places another component, is an
  error. With neither `bodies` nor `components`, every body counts, with
  all its placements.
- **Measured once**: a body's integrals are kept with its
  shape (`analysis::BodyIntegrals`) whatever the density, and its rigid
  copies (a pattern's, a moved body's) take them, moved
  (`geometry::Shape::shared_integrals`). The box of a turned placement is
  the kernel's `Kernel::placed_bounding_box`: exact, of the trimmed faces as
  they are turned, without a named copy of the body, and kept with the shape
  for each rotation, so that placements turned alike and the next query
  measure nothing. Only a changed body or a new rotation is measured again;
  a translation, a material or a mass override is not. The same holds for
  `center_of_mass`, the selection card's readouts and the text answer. Both
  queries first have the kernel measure the bodies on all cores
  (`Kernel::measure_ahead`: a body on each core, one of more faces than a
  core's share of them all first and alone, its faces on all cores) and then
  ask for them one after another.
- A kernel without boxes or topology counts leaves the fields out.
- The text answer (`Document::analysis`, `mitcad-cli`) names an entry's
  occurrence after the body (`Body1 (F4.b0) in Arm:2: Steel, …`) and adds
  a body's `bounding box [min] to [max], size X x Y x Z mm` and `F faces,
  E edges, V vertices`, and the totals' before the `Total:` line.

Tests: `physical_properties_tests` (core/model-tests/analysis: a
component's bodies with its sub-component's; a component placed twice
and moved, an entry per occurrence with the total the `center_of_mass`
query's; nested placements, with and without a material; an occurrence in a
component with a default material), `core.physical_properties_assembly`
(`core/tests/test_physical_properties_assembly.cpp`: 250 places of 50 bodies
on the real kernel, the passes over their faces counted, first asked, asked
again and after edits, against every place measured on its own; it prints
the times of both), `core.physical_properties_heavy` (100 different lofted
and threaded bodies, moved and turned, and 50 repeated: each integrated
once, and at most half of their faces searched for the boxes), the
unit test of the turned inertia tensor in `physical_extent.rs`, the Physical
Properties steps of `tools/ui-modify-more-test.sh` and
`tools/ui-windows-workflow-test.ps1`.

### Units, decimals and material values

The values themselves (`volume` mm³, `area` mm², `mass` kg, `density`
g/cm³, `principal_moments` kg mm², points and boxes in mm) are the
model's; the window converts them for its Units, Mass and Density choices
(app/COMMANDS-3.md *Physical Properties*), so a choice never asks the model
again and changes nothing in the design. Beside them the answer gives:

| Field | Meaning |
|---|---|
| `units` | The design's unit system, `metric` or `imperial` (inches, feet, yards, miles and mils make a design imperial): the units the Properties window shows by default |
| `material_properties` (each body with a material) | `{key, name, group, text}` for each value the material gives (`group` `mechanical`, `thermal` or `printing` for the print settings' extruder and bed temperature; a stress–strain curve after the mechanical values as its first and last point, `250 MPa at a strain of 0.00125 to 360 MPa at 0.05`), its text in the design's units (`29007500 psi`, `212 °F`), temperatures in the query's `temperature` |
| `material_properties_by_units` (each body with a material) | `{metric: [...], imperial: [...]}`: the rows of `material_properties` written in each unit system, temperatures in the query's `temperature` (the preferred unit) in both; `material_properties` itself stays in the design's system |
| `decimals` | when the design sets how many decimals masses, areas and volumes are shown with ([Decimals of physical properties](parameters.md#property-value-formats)): the window then shows the mass, volume and area of its summary, its table's rows and a body's details with them (density, principal moments, lengths and points keep theirs) |
| `thousands_separator` | `true` while the design's thousands separator is on |

Code: `core/model-api/src/analysis.rs` (`properties_json`); the app's
`app/commands/PropertiesReport.*` (`propertiesUnits` and the texts) and
`app/commands/InspectCommands.cpp` (`presentProperties`). Tests:
`core/model-tests/appearance/src/material_properties_tests.rs` (the rows
in each system of an inch and a mm design), `app/tests/properties_report.cpp`
(a 1 in cube in imperial and metric units, Imperial for a metric design's
bodies), the shared UI script `tools/ui-scripts/properties-window.mitcad-ui`,
and `core/model-tests/drawing/src/physical_decimals_tests.rs` (the
`properties` answer's decimals).

### Volume, Area and Mass of a component

A component's computed properties ([Properties](parameters.md#properties),
[Property values that refer to other
values](parameters.md#values-that-refer-to-other-values))
`Volume`, `Area` and `Mass` (set `Computed`) are totals: its own bodies
and the bodies of every occurrence below it, at any depth, each placement
counted (a component placed twice counts twice), linked components' bodies
included, hidden occurrences too (a total of the design, not of the view).
They are taken as Physical Properties (`properties`) takes them: a body
once per occurrence path, with the material it has there (`body_material`
with the path from the root), a machined occurrence by its pieces, a
linked design's display envelope by its shared body; the root's values
equal the `properties` query's `total` of the whole design. A component
placed more than once counts under its first placement (one piece; a parts
list row's quantity multiplies it); a component placed nowhere counts its
own bodies. `Area` is the sum of the counted bodies' areas. `Mass` is
there only while every counted body has a material; `Volume` and `Area`
are there whenever a body is measured. A component without sub-components
has its own bodies' values.

What reads them: the `property_sets` answer with `computed` (the
component's level, and an occurrence's inherited from it), references in
property values (`{Mass}`, `{Volume}`, `{Area}` on the component and its
occurrences, filled in without a warning), the `parts_list` query's
property columns (`Mass`, `Area`; one piece of the row), a drawing's parts
list columns, and a title block field that names the property (`{Mass}`,
`{Area}`, `{Volume}`, or a property that refers to one). The title
block's `{mass}` key is a stored `Mass` of the drawing's component, else
the mass of the bodies its views show.

Code: `counted_bodies` and `component_computed_values` in
`core/model/src/document/properties.rs`. Tests:
`core/model-tests/links/src/assembly_totals_4789_tests.rs`.

### How volumes and areas are computed

Every volume, area, centre of mass, mass and inertia a query gives comes
from one integration of the body's faces in the geometry facade (the
analysis library's `volume_properties` and `surface_properties`): the
`bodies` and `instances` queries' `volume`, `area` and `center`,
`properties` (Physical Properties: `volume`, `area`, `mass`,
`center_of_mass`, `inertia`), `measure`'s `volume` and `area`,
`section`'s `area`, `interference`'s `volume`, the BOM's and the reports'
masses and volumes, the print estimates ([Print
analysis](printing.md#print-analysis) and the Make tab's), the design
checks (`"volume"`, `"area"`) and the imports' reports. So the same body
gives the same value everywhere.

- Each face is integrated span by span by the divergence theorem (a
  volume) or over its surface (an area): along its boundary curves and
  across the surface, split at the knots of the surface and the curves,
  where the curves cross the surface's knot lines and at every eighth of
  a turn of an angle parameter, with Gauss rules exact for the polynomial
  pieces' second moments and more points for rational and offset faces.
  Faces without a surface (mesh bodies) are integrated over their
  triangles; faces reaching to infinity keep the geometry kernel's fixed
  rule.
- Accuracy: within 1e-9 (relative) of the exact value for planes,
  cylinders, cones, spheres, tori, extrusions, revolutions and B-spline
  faces of the tests (`geometry.accurate_volumes`; a loft and its shells
  in `geometry.merged_loft_volumes`). The geometry kernel's own rules
  (OCCT's `BRepGProp`, with or without an accuracy) integrate along a
  face's boundary curves alone, so where an offset leaves gaps between
  the curves' ends (within the edges' tolerance) they leave out a strip
  at each gap, 3e-6 of a 1 mm shell of a loft; MitCad's integration joins
  the gaps.
- Cost: the number of points is fixed by the geometry, not by a
  tolerance, so a body measures the same every time: a piece per span (a
  rational span in four), at most 1024 steps of an angle parameter per
  stretch, at most 30 points per piece. Faces are integrated on all
  cores, and a body's measures are kept with its shape, so it is
  measured once. There is no time limit with a coarser fallback.
- The FreeCAD import's reference check alone measures with the kernel's
  default rule too (`Kernel::fixed_point_properties`), to compare with
  programs that measure so.

## Center of Mass

The Center of Mass marker (`core/model/src/document/display.rs`,
`core/model-api/src/center_of_mass.rs`; the application's *Center of Mass*
in `app/COMMANDS.md`): the center of mass of the whole design, drawn as a
marker, with a row under the root's Origin folder.

| Command | Fields | Result |
|---|---|---|
| `add_center_of_mass` | | undo step `Add Center of Mass`; a hidden marker is shown (`Show Center of Mass`), a shown one stays as it is (no undo step) |
| `set_center_of_mass_visible` | `visible` | undo step `Show Center of Mass` / `Hide Center of Mass` unless nothing changes; refused without a marker (`the design has no Center of Mass marker`) |
| `delete_center_of_mass` | | undo step `Delete Center of Mass`; refused without a marker |

| Query | Fields | Result |
|---|---|---|
| `center_of_mass` | | `center_of_mass` (mm, design coordinates; null without bodies of a material), `mass` (kg), `volume` (mm³, of the bodies counted), `bodies` (counted, one per placement), `without_material` (how many placements of bodies without a material were left out), `marker`: `{"visible": bool}`, or null without a marker |

- **Display state**, as the Origin folder is ([Visibility and
  display](app-and-agents.md#visibility-and-display)): the commands recompute nothing, and
  the design file keeps the marker, versioned in a project, in
  its display state, `"display": {"center_of_mass": {"visible": false}}`
  (left out without a marker). The `document` query's `display` has
  `center_of_mass` (`{"visible": bool}`) while there is a marker.
- **Placed bodies.** The query counts the bodies the `properties` query
  counts, each once per occurrence that places it, at the occurrence's
  place in the design and with the material it has there: its own, else
  the nearest component default up the occurrence path, else the root's;
  a body with none has no mass and is left out (its volume too), never
  steel. Each body's properties are computed once per density and
  their centers moved by the placements, so a component placed twice
  counts twice and moving a component moves the center. It is the
  `properties` query's total over every body when every body has a
  material: both walk the bodies' placements the same way and give each
  the same material ([Placed bodies, boxes and
  topology](#placed-bodies-boxes-and-topology)); only a body that no
  occurrence places counts in `properties` and not here. A body the kernel
  cannot measure fails the query with its name.

Tests: `center_of_mass_tests` (`core/model-tests/api`: the total of two
bodies of different materials, one in a component, moved with its
occurrence by its share of the mass, a material of its own counted; the
marker added, shown, hidden, saved, read back, deleted, refused without a
marker, undone).

## Analyses

Analyses kept in the document (`core/model/src/document/analyses.rs`): the
browser's Analysis folder. Each is a `def` with a `type`:

| `type` | Default names | What it is | The `analyses` query adds |
|---|---|---|---|
| `section` | `Section1`, … | [Section Analysis](#section-analysis) | `section` {`origin`, `normal`} |
| `print` | `Print1`, … | a [print analysis](printing.md#print-analysis): its bodies, bed face and settings | `down` (the print direction at the marker) |
| `draft` | `Draft1`, … | a [draft analysis](#draft-analysis): its bodies, pull direction, flip, angle and refinement | `pull_direction` (the unit pull at the marker) |
| `point_cloud_deviation` | `Deviation1`, … | a [point cloud deviation](import-export.md#point-cloud-deviation): its cloud, body, faces, tolerance, sample count, sign and colour limit | — |
| `min_radius` | `MinRadius1`, … | a [minimum radius analysis](#minimum-radius-analysis) | — |
| `minimum_distance` | `MinDistance1`, … | a [minimum distance](#minimum-distance): its two selections' picks and its clearance | — |
| `zebra`, `curvature`, `isocurve`, `environment` | `Zebra1`, `Curvature1`, `Isocurves1`, `Environment1`, … | a [surface quality analysis](#surface-quality-analyses): its bodies and faces and its settings | a Zebra's `stripe_direction` |
| `accessibility` | `Accessibility1`, … | an [accessibility analysis](#accessibility-analysis): its bodies, method, direction or plane, flip, tool radius and obstacles | `approach` (where the tool comes from at the marker) |
| `interference` | `Interference1`, … | an [interference check](#interference) | — |
| `thickness` | `Thickness1`, … | a [thickness analysis](#thickness-analysis) | `limits` |
| `manufacturing` | `Manufacturing1`, … | a [manufacturing check](#manufacturing-check) | — |
| `curvature_comb` | `CurvatureComb1`, … | a [curvature comb](#curvature-comb) | — |
| `symmetry` | `Symmetry1`, … | a [symmetry check](#symmetry-check) | `plane` {`origin`, `normal`} |
| `surface_type` | `SurfaceType1`, … | a [surface type analysis](#surface-type-analysis): its bodies and faces | — |
| `tolerance_stack` | `ToleranceStack1`, … | a [tolerance stack](#tolerance-stack): its chain of dimensions, direction, gap and target | — |

Each analysis gets `error` in the `analyses` query instead, in words,
while what it needs is not there at the marker (a body, a face, a
reference, an obstacle, a cloud); the analysis stays and the application
shows it red with the reason. Each kind's own section says which.

| Command | Fields | Result |
|---|---|---|
| `add_analysis` | `def`, `name` (the next free one of the type's default names, above, when left out) | `name`; undo step `Add Section1`. It is shown and the others are hidden; an interference check and a tolerance stack are never shown and leave the others as they are |
| `edit_analysis` | `name`, `def`, `visible` (optional: true shows it and hides the others, false hides it; as it was when left out; true is refused for an interference check and a tolerance stack) | undo step `Edit Section1` unless nothing changes |
| `set_analysis_visible` | `name`, `visible` | undo step `Show Section1` / `Hide Section1` unless nothing changes; showing hides the others. Showing an interference check or a tolerance stack is refused in words, hiding it changes nothing |
| `rename_analysis` | `name`, `new_name` | undo step `Rename Section1` |
| `delete_analysis` | `name` | undo step `Delete Section1` |
| `duplicate_analysis` | `name`, `new_name` (`Section1 (2)`, the next free number, when left out) | `name`; undo step `Duplicate Section1`. The copy stands right after it and is not shown; a broken one is copied too |

| Query | Fields | Result |
|---|---|---|
| `analyses` | | the analyses in the order added: `name`, `type`, `visible`, the `def`'s fields, and what its type adds (above) or `error` |

- At most one analysis is shown at a time: one section cuts the bodies.
  Showing one hides the others, also in a file read with several shown
  (the first shown stays). An interference check and a tolerance stack
  are never shown (`AnalysisDef::is_drawn`).
- Analyses change no geometry and recompute nothing. They are saved in
  the design file (`"analyses": [...]`, each in its file form with
  `"visible"` only when false, left out when there are none; files
  without it have none), and the comparison of versions lists them by
  name.
- A reference of a definition (a face, an edge, a plane) follows the model
  by its topological name, as features' do. A reference's `occurrence` is
  a path from the root (`"O1/O3"`): a component's face, edge or datum is
  moved through it into design coordinates; left out for the root, or
  inferred when the component is placed once (a component placed more
  than once needs it). Assembly moves rewrite the paths.

## Section Analysis

A section analysis is `{"type": "section", "plane": <plane reference>,
"offset": mm, "flip": bool}` (`offset` default 0, `flip` default false):
the bodies cut at `plane` moved by `offset` along its normal, the side the
normal points to cut away; `flip` reverses the normal. The plane is a
[plane reference](core.md#references-to-geometry) (origin plane,
construction plane, planar face, fixed plane) or a pick ([A section
through a pick](#a-section-through-a-pick)); `add_analysis` and
`edit_analysis` refuse one that is no plane at the marker, and other
fields than those below.

```json
{"cmd": "add_analysis", "def": {"type": "section", "plane": "xz", "offset": 10}}
```

- **`occurrence`** (optional) is the selected plane's UID path from the
  design root, for example `"O1/O3"` (empty for the root). Component-owned
  faces and construction planes are transformed through that path into
  design coordinates before applying the offset. Flip reverses only the
  normal, after offsetting, and leaves the physical plane in place.
  Without a path, a component's reference is taken at its only placement;
  repeated components require an explicit path. A path that does not own
  the referenced face or datum is refused. Fixed planes and origin planes
  without a path are in design coordinates.
- **`angle`, `axis`, `axis_occurrence`**: a section can be turned by an
  angle about an axis: `angle` (radians, default 0, not written when 0),
  `axis` (a line reference: a straight edge, a sketch line, a construction
  axis or an origin axis) and `axis_occurrence` (the axis' UID path from
  the design root, as `occurrence` is the plane's; inferred and checked
  the same way). The picked plane is first turned rigidly by `angle` about
  the axis, right-handed about the axis' direction, in design coordinates
  after both occurrence paths; then it is moved by `offset` along the
  turned normal; `flip` then reverses only the normal. An axis with angle
  0 leaves the plane as it is. `add_analysis` and `edit_analysis` refuse a
  non-zero `angle` without an `axis`, and an axis along the plane's
  normal; an analysis whose axis cannot be found at the marker gets the
  `analyses` query's `error` and cuts nothing, as a plane that cannot be
  found. Drawing section views cut by a Section Analysis follow its angle.
- The `analyses` query gives each section its `section`: {`origin`,
  `normal`} (the plane in design coordinates at the marker, offset, angle
  and flip applied; the origin is the plane's origin, see [References to
  geometry](core.md#references-to-geometry)), or `error` when the plane
  (or the axis) cannot be found there (a face of a body that is gone or
  rolled back).
- The file form: `{"name", "visible" (only when false), "type", "plane",
  "occurrence" (when supplied), "offset", "flip"}`, and `angle`, `axis`
  and `axis_occurrence` when the angle is not 0.

### section_plane

| Query | Fields | Result |
|---|---|---|
| `section_plane` | `plane`, `occurrence`, `offset`, `flip`, `angle`, `axis`, `axis_occurrence` (as a section analysis; the optional ones with its defaults) | the plane of that definition without adding an analysis: design-space `origin`, `normal`, and the resolved `occurrence`; with an axis also `axis` (`{"origin", "direction"}` in design coordinates) and the resolved `axis_occurrence`; for a pick the picked axis as `axis` (without `axis_occurrence`) |

```json
{"query": "section_plane", "plane": "F5", "occurrence": "O1/O3", "offset": -5, "flip": false}
```

### A section through a pick

`plane` also takes one face or edge that places a plane, stored as the
reference (with its `occurrence`) so that the section follows the model:

- **a cylindrical face** (also a conical or toroidal one: a hole, a
  boss, a countersink, a fillet): the plane contains the face's axis;
- **a circular edge or arc**: the plane contains the circle's axis
  (through its center, along its normal);
- **a straight edge**: the plane passes through the edge's midpoint,
  normal to the edge (its normal runs from the edge's start to its end).

For the first two the axis points along its largest component (as an
[axis reference](core.md#references-to-geometry)) and the plane's turn about it
starts at the first of the origin planes XY, XZ and YZ (of the
reference's component) whose normal is at least 45 degrees from the
axis: that normal, made square to the axis, is the plane's. For an axis
along a model axis this is the first origin plane that contains it (XZ
for a hole along Z, XY for one along X or Y); it never depends on the
view. `angle` then turns the plane about that axis without an `axis`
field (an `axis`, when given, is used instead); `offset` and `flip` work
as for any plane. A straight edge's plane needs an `axis` for an angle,
as a plane does. The `section_plane` query returns the picked axis as
`axis` (without `axis_occurrence`), so that a panel can draw the Angle's
ring about it. A face that is neither planar nor round about an axis, or
an edge that is neither straight nor circular, is refused; an analysis
whose face or edge is gone at the marker gets the `analyses` query's
`error`, as a plane that cannot be found.

### The section query and the shapes

| Query | Fields | Result |
|---|---|---|
| `section` | `plane`, `bodies` (default all), `world` (default false) | `plane`, per body `edges`, `faces`, `length`, `area`, `holes` (the faces' inner loops: one for each opening or passage the plane passes through, so a ring is 1 face with 1 hole), `clip`, and the totals with `cut`, `kept` and `removed` ([Section Analysis past every body](#section-analysis-past-every-body)) |

By default the `section` query and the `section`/`clip` shapes work in
component-local coordinates. With `world:true`, the `section` query
resolves its plane in design coordinates and measures each visible
occurrence separately; entries also include `occurrence` (UID path) and
`component`. Repeated bodies contribute once per visible occurrence.
Resolve an ambiguous plane reference with `section_plane` first and pass
its fixed `origin`/`normal` to this query. A section `plane` is a plane
reference; a section's `area` is integrated as [How volumes and areas are
computed](#how-volumes-and-areas-are-computed) says. `Document::analysis`
answers it as text (`mitcad-cli`) or pretty JSON.

`analysis_shape(request)` returns a shape handle for display, null when
there is none:

| `shape` | Fields | Shape |
|---|---|---|
| `datum` | `uid` (`F3`, `xy`), `size` (default 100) | a square face, an edge or a vertex |
| `section` | `plane`, `body`, `occurrence` (optional), `curves` (default false) | the section faces, or curves |
| `clip` | `plane`, `body`, `occurrence` (optional) | the body without the half-space on the plane's normal side; what is left of its faces, edges and vertices keeps the body's names (picks on the clipped view refer to the body), faces on the plane stay whole, and the caps have no names. A body the plane does not reach is not cut: one behind the plane (touching it at most) is the body's own shape, one wholly on the normal side an empty compound |
| `interference` | `a`, `b` (each a body uid, its component's only placement, or `{"body", "occurrence"}`) | their overlap where the design places them, in the design's coordinates ([Interference](#interference)); with `"threads": true` what is left of it without the overlap of [mating threads](#interference-of-threaded-joints) |

The `section` and `clip` shape requests accept an optional `occurrence`
UID path for the **body**. When supplied, their input plane is in design
coordinates and is transformed into that occurrence's local coordinates.
The returned shape remains local: display it using the body's original
placement. The path must own the body; one that does not is refused with
the paths that do ([Selections by names and as
entities](#selections-by-names-and-as-entities)). This gives every
displayed component the same physical cutting plane without applying
placement twice.

Mesh bodies (triangles without surfaces, from STL, OBJ and the meshes of
imported models) are sectioned and clipped triangle by triangle: the
`section` edges are one straight edge per triangle the plane crosses (an
edge of triangles lying in the plane counts once), and it has faces and
an area only when the mesh is closed. The `clip` shape keeps the
triangles behind the plane, cut along it, with the section faces as
planar caps when the mesh is closed; when the plane removes nothing it is
the body itself. A body that mixes mesh faces with faces on surfaces is
an error.

When the kernel cannot intersect the plane with a face it crosses, the
`section` query and shape fail with `the section could not be computed:
the plane could not be intersected with one of the faces` instead of
giving a section without that face's curve (its faces and area wrong or
missing). A failed intersection with a face the plane only touches, or
does not reach within the face's own boundary, changes nothing. The
`clip` shape tries its next way of cutting then, as when a boolean fails,
and is an error when none works. It does the same when a cut reports
nothing but leaves material beyond the plane (`the cut left material
beyond the plane`): the body is never given back whole as its clip.

### Section Analysis of many bodies

`analysis_clips(request)` (C++ `Document::analysis_clips`) clips several
bodies at one plane at once, as the `clip` shape clips each:
`{"plane": <plane>, "bodies": [{"body": "F2.b0", "occurrence": "O1/O2"}, …]}`
(`occurrence` optional, as for `clip`). The result has one entry per body
in the request's order (`count`, `shape(i)`, `error(i)`): the clipped
shape, or null with the error the `clip` request would give that body (an
unknown body, an occurrence that does not own it, a failed boolean); one
body's error does not stop the others. Section Analysis and Hide Above
Sketch clip the bodies shown with it (`MainWindow::modelBodies`).

The bodies' booleans run on all cores (OCCT's thread pool, each body one
operation of `geometry::run_operation`, so a crash inside OCCT is that
body's error), and so do the sections of the `section` query with
`world:true` (`Kernel::clip_all` and `Kernel::section_all`, whose defaults
take one body after another). A body the plane does not reach needs no
boolean: its kept bounding box tells the bridge
(`core/cpp/bridge/analysis.cpp`) that the clip keeps or removes it whole,
or that the plane passes it farther than the body's tolerances, which
gives an empty section.

### Section Analysis off the UI thread

`prepare_clips(request)` (C++ `Document::prepare_clips`) takes the same
request as `analysis_clips` and `prepare_query(request)` a `section` query
(`{"query": "section", ...}`, the only query it prepares; another is
refused as an invalid prepared query): each takes from the document what
the work needs (each body's shape with the plane in its coordinates, the
answer's fields, or a body's error) while the document is idle, and its
`run()` works it out later without the document, on any thread, as the
document would have answered when it was prepared: what it holds of the
bodies stays as it was when the document changes. The section worker of
the application runs them (`app/framework/SectionWorker.hpp`). What they
hold is detached from the bodies when they are prepared
(`Kernel::detach_all`, whose default takes the shapes as they are): a
body the plane may cut or touch as a copy that shares no face, edge or
vertex with it, with the same face names, its box and its mesh faces'
triangles; a body the plane passes farther than its tolerances as
itself, its box measured then, which alone tells its clip (kept or
removed whole) and its empty section. So `run()` never reads a sub-shape
the application's view or a model job may write into meanwhile (meshes),
and what it clips can be meshed on its thread. A clipped body is what is
left of its copy (the copy itself when the clip leaves it whole after
all); a body the plane passes and keeps is its own shape, as with
`analysis_clips`. `input(i)` and `detached(i)` tell what the clip of body
`i` reads.
Both stop when the running thread's geometry is told to
(`geometry/cancel.hpp`): the bodies not started by then fail as
cancelled.

### Section Analysis over a preview

A body of the `analysis_clips` and `prepare_clips` requests takes two
more fields: `"preview": true` clips the body as the previewed command
leaves it (`Document::preview`'s result, as `preview_body_shape` gives
it) instead of the body at the marker, also a body the preview makes,
which is no body at the marker (an error `body … is not in the preview`
when the preview has no such body, or there is no preview); and
`"transform": {"linear": [[…], […], […]], "translation": [x, y, z]}`,
the rigid placement that puts the body in the design where the view
draws it (a preview's moved occurrence, a body the preview makes), takes
the plane into the body's coordinates by its inverse instead of by
`occurrence` (which it replaces; the body's component is not checked).
`{"plane": {"origin": [10, 0, 0], "normal": [1, 0, 0]}, "bodies":
[{"body": "F2.b0", "preview": true, "transform": {"linear": [[1, 0, 0],
[0, 1, 0], [0, 0, 1]], "translation": [0, 0, 0]}}]}`. The application
clips the bodies a feature preview draws with their new shapes or
placements this way while Section Analysis is on or the Sketch Palette's
Above Sketch is cleared (`app/framework/SectionPreview.hpp`), prepared
while the document holds the preview and run on the section worker.

### Section Analysis past every body

The `section` query's answer also tells what the clip of the view does
with each body: each body's `clip` is `cut`, `kept` (whole: its box lies
behind the plane, touching it at most) or `removed` (whole: its box lies
on the plane's normal side, touching it at most), told from the body's
box as the `clip` shape and `analysis_clips` tell it without a boolean
(`analysis::clip_side`, within `Precision::Confusion`; a body without a
box counts as cut). `cut`, `kept` and `removed` count them; with `world`
they count the visible occurrences the query measures, a body once per
occurrence. A plane that cuts none of the bodies (`cut` 0) leaves the
view empty (all `removed`) or shows the bodies uncut (all `kept`), with a
zero `area` and `length`; a plane on a face of a body behind it keeps the
body (`kept`) while its section is that face. `prepare_query` answers the
same: the boxes are read when it is prepared. The text answer
(`Document::analysis`, `mitcad-cli`) adds `The plane cuts no body: <n>
kept whole, <m> removed whole` then. Section Analysis' panel shows a
warning instead of the zero totals in that case (`app/COMMANDS.md`).

The box of a body with faces whose surfaces have no value beyond them (a
shelled body's inner offset faces) is read like any other, so such a body
is sectioned like any other. `cli.section_bounds_reported`
(`tools/cli/section-bounds-reported-test.py`, on a reported design under
`MITCAD_MITCAD_REPORTED`; skipped without it) checks the shelled bottle's
box (the `properties` query) at its own sides, its sections at YZ
moved 48 mm (also in design coordinates and through a kept analysis), at
YZ and at XY moved 114 mm (one body cut, an area and an outline), and YZ
moved 114 mm, past the body (kept whole, or removed whole when flipped).

## Draft analysis

A draft check before molding: each face of bodies colored by its draft
from the pull direction of a mold, the angle between the face's outward
normal `n` and the plane square to the pull: `asin(n · pull)`. It is an
analysis only: no body, feature or export changes. The work is done in
Rust (`print_analysis::drafts` in `core/model-leaves/src/print_analysis.rs`, the
query in `api/print.rs`) on each body's `Kernel::triangle_mesh_faces`, at
the analysis' `refinement` (medium: as Print Analysis meshes it, the 3MF
export's tolerance), triangle by triangle, in three classes; the areas
and the triangles are of the same mesh:

| Class | Draft | Means |
|---|---|---|
| `positive` | `angle` or more towards the pull (`n · pull ≥ sin(angle)`) | releases when the mold half is pulled along the pull |
| `under` | less than `angle` either way | needs more draft |
| `negative` | `angle` or more against the pull | releases only when pulled the opposite way (the other mold half) |

A face exactly at the angle has enough; with `angle` 0 nothing is
`under` and a face square to the pull is `positive`. Curved faces are
classed where they are steep, triangle by triangle, not as a whole. A
face hidden by another part of the body along the pull (an undercut) is
not looked for.

A draft analysis is kept in the document as an [analysis](#analyses)
with `"type": "draft"` (default name `Draft1`, `Draft2`, …):

```json
{"type": "draft", "bodies": ["F2.b0"], "pull": {"body": "F2.b0", "face": "F2:end_a"},
 "occurrence": "O1", "flip": false, "angle": 1}
```

| Field | Value |
|---|---|
| `bodies` | body uids, at least one |
| `pull` | the pull direction: a plane's normal (an origin or construction plane, a planar face, a fixed plane) or a line's direction (an origin or construction axis, a straight edge, a sketch line, a fixed axis) as a [reference](core.md#references-to-geometry); `null` (the default): the design's +Z. A face or edge follows the model by its topological name (found again after a sketch change renames it, as features' references are), and the direction is taken where the reference is at the marker |
| `occurrence` | the pull reference's occurrence, a path from the root (`"O1/O3"`), as a section's `occurrence`: a component's face, edge or datum is moved through it into design coordinates; left out for the root, or inferred when the component is placed once. Assembly moves rewrite it as a section's |
| `flip` | the pull reversed (default false; written only when true) |
| `angle` | the least draft a face needs, degrees, from 0 to less than 90 (default 1) |
| `refinement` | how finely the bodies are meshed, as an export's: `"low"` (0.1 mm, 30 degrees), `"medium"` (0.03 mm, 15 degrees; the default, not written, and what an analysis of an older design has), `"high"` (0.01 mm, 8 degrees), or `{"deviation", "angle"}`: the largest distance between a triangle and the surface (mm, 0.0001 to 100) and the largest angle between neighboring triangles (radians, 0.5 to 90 degrees); the one left out is medium's. An export's `max_edge` and `face_triangles` are refused |

Other fields are refused, in commands and in design files.
`add_analysis` and `edit_analysis` refuse an angle or a refinement out of
range, no body, a body that is not there at the marker, and a pull reference that
is neither a plane nor a line there (an origin point, a curved face, a
circular edge). The `analyses` query gives each draft analysis its file
form with `pull_direction` (the unit pull, flipped when it says so, in
design coordinates at the marker) or `error` (why a body or the pull
reference is not there, in words: "the pull direction: …"; the analysis
stays and the application shows it red with the reason). A design turned
by Reorient keeps its pull with the bodies: the design's +Z, an origin
datum or a fixed plane or axis becomes the one the turn takes it to.

| Query | Fields | Result |
|---|---|---|
| `draft_analysis` | `bodies` (all at the marker when empty or left out), `pull`, `occurrence`, `flip`, `angle` (1), `refinement` (`"medium"`) as above, `deviation` (mm; replaces the refinement's surface deviation), `triangles` (true; false: the areas only) | `pull` (unit, design coordinates), `angle`, `bodies`: [{`body`, `name`, `area`, `positive_area`, `under_area`, `negative_area` (mm²), `positive_share`, `under_share`, `negative_share` (0 to 1), `triangles`: {`positive`, `under`, `negative`: [[x, y, z, x, y, z, x, y, z], …]}, `triangle_faces`: {`positive`, `under`, `negative`: [the face each triangle lies on, by its place among the body's faces, …]}, `mesh` (true for a mesh body, whose one face has every triangle; else left out)}], and `area`, the three areas and the three shares of all of them |

A body is analysed where Print Analysis analyses it (its first shown
occurrence, else its first; a mirroring placement keeps its triangles
facing out), so triangles are in design coordinates. A body that is
gone, a pull reference that cannot be found or a mesh the kernel cannot
make answers `{"error": ...}`; an angle or a refinement out of range or
an unknown field is refused. It runs as a model job ([Long live queries as model
jobs](core.md#long-live-queries-as-model-jobs)) and stops
when the job is cancelled. Results are kept by the body's shape, its
placement, the mesh tolerance, the pull and the angle (the print cache),
so showing an analysis again computes nothing. `model_render`'s `draft`
overlay (docs/mcp.md) draws the `under` class and reports the other two in
numbers (`positive_area`, `negative_area`).

In the application: Inspect › Draft Analysis (app/COMMANDS.md "Draft
Analysis"). Code: `core/model/src/document/analyses.rs` (`DraftAnalysis`,
`Document::draft_pull`, `Document::pull_direction`),
`core/model-leaves/src/print_analysis.rs` (`drafts`, `DraftClass`),
`core/model-api/src/print.rs` (`DraftOps`). Tests:
`core/model-tests/analysis/src/draft_analysis_tests.rs`,
`core/model-leaves/src/print_analysis_tests.rs` (a box with drafted walls of
+2°, 0° and −2°, exact areas; a sphere by class), the UI tests
`tools/ui-draft-analysis-test.sh`.

## Minimum radius analysis

The smallest radius of curvature of faces: where the faces of bodies, or
faces picked, bend most, and with a limit the faces that bend tighter than
it, such as the inside corners a milling tool of that radius cannot reach.
It is an analysis only: no body, feature or export changes.

A face's radius of curvature at a point is one over its largest principal
curvature there (its magnitude: convex and concave alike); a face's
smallest radius is that of the point where it bends most. The kernel
evaluates it on the exact surface (`Kernel::face_curvatures`; OCCT's
`BRepLProp_SLProps` in `core/cpp/bridge/min_radius.cpp`) at a 16 by 16
grid of points over the face's parameters, its bounds included and only
the points inside its loops, then on five finer grids about the largest,
each half the step of the one before: a plane is flat, a cylinder or a
sphere has its radius everywhere, a cone its smallest radius at its small
end, a torus, a variable rounding or a free-form face where it bends
most. A face that does not bend (a plane, a mesh body's facets) has no
radius.

A minimum radius analysis is kept in the document as an
[analysis](#analyses) with `"type": "min_radius"` (default name
`MinRadius1`, `MinRadius2`, …):

```json
{"type": "min_radius", "bodies": ["F2.b0"],
 "faces": [{"body": "F5.b0", "face": "F5:side0"}], "limit": 3}
```

| Field | Value |
|---|---|
| `bodies` | body uids whose every face is analysed (default none; always written) |
| `faces` | face references (`{"body", "face"}`) of any body, analysed besides `bodies`' faces; a face of a body in `bodies` adds nothing. Faces are named by their topological names, as a Point Cloud Deviation's |
| `limit` | mm, greater than 0: the faces whose smallest radius is under it are marked; left out: none is |

A body or a face is needed. Other fields are refused, in commands and in
design files. `add_analysis` and `edit_analysis` refuse a limit of 0 or
less, a reference that is not a face (`the XY plane is not a face of a
body`), a body that is not there at the marker and a face its body does
not have there. The `analyses` query gives each its file form with
`error` when a body or a face is gone (the analysis stays and the
application shows it red with the reason). Reorient and moves to other
components change nothing in it: bodies and faces are kept by uid and
name.

| Query | Fields | Result |
|---|---|---|
| `min_radius_analysis` | `bodies`, `faces` as above (every body at the marker but a [reference wing](solid-features.md#wing-structure-ribs-and-spars) when both are empty or left out), `limit` (mm; none when left out), `deviation` (mm, the marked faces' mesh; the 3MF export's 0.03 when left out), `triangles` (true; false: the numbers only) | `smallest` (mm, the smallest radius of all, null when no face bends), `at` (where it is, design coordinates), `body`, `body_name`, `face` (its face's name), `limit`, `under_count` and `under_area` (the faces under the limit, their exact area in mm²), `bodies`: [{`body`, `name`, `faces` (how many were analysed), `smallest`, `at`, `face`, `under_count`, `under_faces` (their names), `under_area`, `triangles`: the marked faces' triangles [[x, y, z, x, y, z, x, y, z], …]}] |

A radius equal to the limit is not under it. A body is analysed where
Print Analysis analyses it (its first shown occurrence, else its first),
so places and triangles are in design coordinates; the triangles are those
of the body's mesh with their faces (`Kernel::triangle_mesh_faces`), made
only when a face is under the limit. A body or face that is gone or a
curvature the kernel cannot evaluate answers `{"error": ...}`; a limit of
0 or less, a reference that is not a face or an unknown field is refused.
It runs as a model job and stops between bodies when the job is
cancelled. Results are kept by the body's shape, its placement, the faces
named and the limit (the print cache), so showing an analysis again
computes nothing.

In the application: Inspect › Minimum Radius (app/COMMANDS.md "Minimum
Radius"). Code: `core/model/src/document/analyses.rs`
(`MinRadiusAnalysis`, `targets`, `Document::min_radius_check`),
`core/model-api/src/print.rs` (`MinRadiusOps`, `min_radius_of`),
`core/model-base/src/kernel.rs` (`Kernel::face_curvatures`,
`FaceCurvature`), `core/ffi-kernel/src/kernel/min_radius.rs`,
`core/cpp/bridge/min_radius.cpp`. Tests:
`core/model-tests/analysis/src/min_radius_tests.rs` (the mock kernel's
block with sides taken for roundings of 2, 5 and 10 mm: 2 mm at the 2 mm
one, a limit of 4 mm marking it alone, 6 mm two; a block of planes
reporting none; saved and read back) and
`core/tests/test_bridge.cpp` (`test_minimum_radius_of_a_filleted_block`:
the real kernel's block with fillets of 2, 5 and 10 mm, the smallest 2 mm
on the 2 mm fillet, a limit of 4 mm marking that face alone with its
exact area, the block before its fillets reporting none).

## Minimum distance

The smallest distance between two selections, each one or more picks of
bodies, faces, edges, vertices and components, with the two closest
points, kept as an [analysis](#analyses) that is measured again whenever
the model changes; with a clearance, whether the selections come closer
than it. It is an analysis only: no body, feature or export changes.
Measure measures two picks once; a minimum distance keeps its selections,
takes several picks a side and stands a component for its bodies.

A minimum distance is kept with `"type": "minimum_distance"` (default
names `MinDistance1`, `MinDistance2`, …):

```json
{"type": "minimum_distance", "first": [{"body": "F2.b0"}, {"body": "F2.b0", "face": "F2:end_a"}],
 "second": [{"occurrence": "O1"}], "clearance": 6}
```

| Field | Value |
|---|---|
| `first`, `second` | each at least one pick, as the `measure` query's selections given as fields: `{"body"}` a body, `{"body", "face" \| "edge" \| "vertex"}` a face, edge or vertex of it, each with an optional `"occurrence"` (a path from the root, `"O1/O3"`, for a body of a component placed more than once); or `{"occurrence"}` alone, a component as placed there: every body in that occurrence and in the components inside it (`""` the root: every body of the design), without a [reference wing](solid-features.md#wing-structure-ribs-and-spars) where there is another body. Datums are refused. Faces, edges and vertices follow the model by their topological names |
| `clearance` | mm, greater than zero; left out (the default): no clearance checked |

Other fields are refused, in commands and in design files.
`add_analysis` and `edit_analysis` refuse an empty selection, a datum, a
face, edge or vertex without its body, a pick with neither a body nor an
occurrence, a clearance of zero or less, a body that is not there at the
marker, and an occurrence that does not exist or does not place its body.
The `analyses` query gives each its file form, with `error` (in words:
"body F6.b0 does not exist at the timeline marker") while a picked body or
component is gone; the analysis stays, is measured again once the body
comes back (an undo, the marker rolled forward), and the application
shows it red with the reason. Assembly moves rewrite the picks'
occurrence paths; Reorient keeps the picks as they are (names, not
places).

| Query | Fields | Result |
|---|---|---|
| `minimum_distance` | `name` (a kept minimum distance), or `first`, `second` and `clearance` as above (a definition not kept: the application's panel before OK) | `distance` (mm, 0 where the selections touch or one lies inside the other), `points` ([the closest point on the first selection, the one on the second], design coordinates), `touching` (closer than 1e-6 mm), `inside`, `first` and `second` (the picks the points lie on: `pick`, the index of the selection's pick it comes from, its `body`, `face`, `edge`, `vertex`, `occurrence`, and the body's `name`), `pairs` (the pairs of picks), `measured` (the pairs measured); with a clearance `clearance` and `within_clearance` (true when the distance is less than the clearance) |

Every pair of a pick of the first selection and one of the second is
measured as the `measure` query measures two selections (each placed in
the design by its occurrence, then `Kernel::measure_between`, the exact
distance), the pairs nearest by their placed boxes (`Kernel::enclosing_box`)
first: a pair whose boxes are farther apart than the smallest distance
found so far cannot be nearer and is not measured, so two components of
many bodies cost a few measurements. A pick paired with itself (a body in
both selections) is left out; when nothing else is left the answer is
`{"error": "the two selections are the same"}`. A body or component that
is gone, a face, edge or vertex not found, or an occurrence that does not
place its body answers `{"error": ...}`; a query with both a name and
picks, with neither, a name that is no minimum distance, or a clearance of
zero or less is refused. What a pair gave is kept, in memory only, by the
picks as named, their bodies' shape versions and their placements (the
key of the measurement objects), at most 1024 pairs, so a shown analysis
asked again after a change elsewhere measures nothing. Run inside a model
job, the query stops when the job is cancelled; one distance measurement
(`Kernel::measure_between`, the geometry's `analysis::min_distance`) stops
inside its extrema on the job's cancel (`geometry::CancelRange` in the
bridge's `analysis_between`); outside a job nothing stops it.

The application's Inspect › Minimum Distance (`app/COMMANDS.md`,
"Minimum Distance") asks the query for its panel and for the shown
analysis, and draws the line between the closest points with the
distance.

Code: `core/model/src/document/analyses.rs` (`MinimumDistanceAnalysis`,
`check_distance_pick`, `Document::minimum_distance_check`),
`core/model-api/src/min_distance.rs`, `core/model-api/src/analysis.rs`
(`AnalysisOps::pick_separation`), `geometry/analysis/src/measure.cpp`
(`min_distance` with a progress range), `core/cpp/bridge/analysis.cpp`
(`analysis_between`). Tests: `core.model`
(`core/model-tests/analysis/src/minimum_distance_tests.rs`): two boxes
5 mm apart give 5 mm and their closest points, touching ones 0; a component stands for its
bodies, the far one not measured; several picks a side; a body against
itself refused in words; kept as `MinDistance1`, measured again after a
parameter change and an occurrence moved, edited, hidden by a section;
saved and read back. `api::min_distance::tests` (boxes apart, meeting, unknown).
`geometry.analysis` (`test_distance_cancelled`: a stopped range stops the
distance of a sphere and a box, an empty one measures 3 mm).

## Surface quality analyses

Zebra, Curvature Map, Isocurve Analysis and Environment Map: how smoothly
faces join and how their surfaces bend. They are analyses only: no body,
feature or export changes. Each is kept in the document as an
[analysis](#analyses) and works on `bodies` (all their faces) and on
`faces` of other bodies (face references, `{"body": "F2.b0", "face":
"F2:top"}`, which follow the model by their topological names); one of
the two is needed, and a body picked whole takes in its faces.

```json
{"type": "zebra", "bodies": ["F2.b0"], "direction": "z", "stripes": 12, "width": 0.5}
{"type": "curvature", "faces": [{"body": "F2.b0", "face": "F2:top"}], "kind": "mean", "limit": 0.1}
{"type": "isocurve", "bodies": ["F2.b0"], "count": 10, "curvature": true}
{"type": "environment", "bodies": ["F2.b0"], "image": "/pictures/studio.png"}
```

| Type (default names) | Field | Value |
|---|---|---|
| all | `bodies` | body uids analysed whole (default none; always written) |
| all | `faces` | face references of other bodies (default none; written when there are any) |
| `zebra` (`Zebra1`, …) | `direction` | where the stripes come from: a plane's normal or a line's direction as Draft Analysis' `pull`; `null` (the default): the design's +Z |
| | `occurrence` | the direction reference's occurrence, as Draft Analysis' |
| | `stripes` | stripes over the half turn from the direction to its reverse, 2 to 200 (default 12): their density |
| | `width` | the dark share of each stripe, more than 0 and less than 1 (default 0.5) |
| `curvature` (`Curvature1`, …) | `kind` | `gaussian` (the default; 1/mm²), `mean`, `maximum` or `minimum` (the larger or smaller principal curvature; 1/mm) |
| | `limit` | the colors' full strength at this value either way, more than 0; left out: the largest magnitude found |
| `isocurve` (`Isocurves1`, …) | `count` | u and v curves per face each, 1 to 100 (default 10): their density |
| | `curvature` | each curve colored by the normal curvature along it (default false; written only when true) |
| | `limit` | with `curvature`, as a Curvature Map's (1/mm) |
| `environment` (`Environment1`, …) | `image` | a picture file reflected in the faces; left out: the application's studio picture; an empty name is refused |

Other fields are refused, in commands and in design files.
`add_analysis` and `edit_analysis` refuse settings out of range, neither
a body nor a face, a reference in `faces` that is no face, a body that is
not there at the marker and a Zebra direction that is neither a plane nor
a line. The `analyses` query gives each its file form, a Zebra's with
`stripe_direction` (the unit direction at the marker), or `error` (why a
body or the direction is not there, in words). A design turned by
Reorient turns a Zebra's direction as Draft Analysis' pull.

Curvatures are signed by the body's outside: positive where a face bulges
outwards (a ball's outside, a shaft), negative where it is hollow (a
bore), zero on a plane; a sphere of radius R has 1/R both ways, a
cylinder 1/R round it and 0 along it. The kernel works them out exactly
at each vertex of the faces' mesh from the surface's first and second
fundamental forms (`Kernel::surface_samples`; at a pole or an apex, where
the surface has no normal, a point beside it); a mesh body's faces have
none (null), and a vertex without one takes the mean of its triangles'
other vertices that have one.

- **Zebra** (`surface_analysis::zebra`): a point is in stripe `k` where
  the angle between its face's normal and the direction is between `k`
  and `k + 1` times 180° / `stripes`, dark in the first `width` of each
  (the stripes are the lines of equal light from the direction,
  isophotes). They jump where faces meet at an angle (G0 only), meet with
  a kink where faces are only tangent (G1), and run on smoothly across
  curvature continuous faces (G2). Each triangle is cut along the
  stripes' borders (the angle taken linear over it), so the stripes are
  sharp on a coarse mesh too; a coordinate within 1e-9 of a stripe's
  start is that start, so a plane facing the direction, against it or
  square to it is in one stripe.
- **Curvature Map:** the value of `kind` at each vertex.
- **Isocurve Analysis** (`Kernel::face_isocurves`): per face `count`
  curves along u and `count` along v, the held parameter at (i + 1) /
  (count + 1) of the face's parameter range, trimmed to the face (a curve
  crossing a hole is two pieces; their ends found on the boundary), as
  polylines within the mesh deviation of the curve, each point with the
  outward normal and the surface's normal curvature along the curve.
- **Environment Map:** the faces' mesh with each vertex's outward normal;
  the application reflects the picture in it by the camera's direction.

| Query | Fields | Result |
|---|---|---|
| `surface_analysis` | `analysis` (a definition as above with its `type`; a kept one as the `analyses` query lists it, its `name`, `visible`, `error` and `stripe_direction` left), `deviation` (mm; the 3MF export's 0.03 when left out), `geometry` (true; false: the numbers only) | `type`, and per type: **zebra** `direction` (unit), `stripes`, `width`, `bodies`: [{`body`, `name`, `faces` (count), `triangles`: {`dark`, `light`: [[x, y, z × 3], …]}, `dark_area`, `light_area` (mm²), `dark_triangles`, `light_triangles`}], and the four totals; **curvature** `kind`, `unit` (`1/mm^2` or `1/mm`), `limit` (given, else the largest magnitude), `automatic`, `bodies`: [{`body`, `name`, `faces`, `triangles`, `mesh`: {`positions` (x, y, z after each other), `indices` (three per triangle), `values` (per vertex, null for none)}, `min`, `min_at`, `max`, `max_at`}], `triangles`, `min`, `min_at`, `max`, `max_at`; **isocurve** `count`, `curvature`, `bodies`: [{`body`, `name`, `count` (curves), `points`, `curves`: [{`face` (its index among those analysed), `along` (`u` or `v`), `at` (0 to 1), `points`, `normals` (flat), `curvatures` (1/mm, null for none)}], `min`, `min_at`, `max`, `max_at`}], `curves`, `points`, the extremes, and with `curvature` `limit` and `automatic`; **environment** `image`, `bodies`: [{`body`, `name`, `faces`, `triangles`, `mesh`: {`positions`, `normals`, `indices`}}], `triangles` |

As Draft Analysis' query: a body is analysed where Print Analysis
analyses it (its first shown occurrence, else its first), so everything
is in design coordinates; a body, a face or the direction that is gone, or
faces the kernel cannot mesh, answer `{"error": ...}`; settings out of
range, a definition of another type or an unknown field are refused; run
inside a model job, the query stops when the job is cancelled; results
are kept by the body's shape, its placement, the mesh tolerance, the
faces and the settings (the print cache).

In the application: Inspect › Zebra, Curvature Map, Isocurve Analysis and
Environment Map (app/COMMANDS.md "Zebra, Curvature Map, Isocurve Analysis
and Environment Map"). Code: `core/model/src/document/surface_analyses.rs`,
`core/model-leaves/src/surface_analysis.rs`, the kernel's
`core/cpp/bridge/surface_quality.cpp`, the query in
`core/model-api/src/surface_quality.rs`. Tests:
`core/model-leaves/src/surface_analysis_tests.rs`,
`core/model-tests/analysis/src/surface_analysis_tests.rs`, the kernel's in
`core/tests/test_bridge.cpp` (`test_surface_quality_of_known_surfaces`: a
ball's, a shaft's, a plane's and a bore's curvatures, trimmed iso curves),
the UI tests `tools/ui-surface-analysis-test.sh`,
`app.ui-windows-surface-analysis` and `app.ui-macos-surface-analysis`.

## Accessibility analysis

Which faces of bodies a tool reaches from a direction or a plane, the
rest of the design in its way; an analysis only. Worked out in Rust
(`core/model-leaves/src/accessibility.rs`) on the triangle meshes Print Analysis
uses, in design coordinates; no kernel method of its own.

Each triangle is sampled (up to 8 × 8 pieces, about one per 2 mm). A
sample is reached, without a tool radius, when its face turns towards the
tool (a face square to the direction is not) and the ray from it meets no
triangle; with a tool radius `r`, when the ball of radius `r` touching the
face from outside moves away without cutting into a triangle by more than
the meshes' accuracy (three times the mesh deviation): the face may be
square to the direction, not turned away, and a slot, hole or pocket
corner narrower than the ball is not reached. The direction method goes
to far away; the plane method goes square to the plane from either side
and stops there (a sample on the plane is reached). A face is
`accessible` when all its samples are reached, `inaccessible` when none
is, else `partial`; areas are the mesh's.

An accessibility analysis is kept in the document as an
[analysis](#analyses) with `"type": "accessibility"` (default name
`Accessibility1`, `Accessibility2`, …):

```json
{"type": "accessibility", "bodies": ["F2.b0"], "direction": {"body": "F2.b0", "face": "F2:end_a"},
 "occurrence": "O1", "flip": false, "tool_radius": 3, "obstacles": [{"body": "F4.b0"}, {"occurrence": "O2"}]}
```

| Field | Value |
|---|---|
| `bodies` | body uids, at least one, each where Print Analysis places it |
| `method` | `direction` (the default) or `plane` |
| `direction` | towards the tool, as a [draft analysis](#draft-analysis)' `pull`; left out: +Z. Not with the plane method |
| `plane` | the plane method's plane (needed there; not with the direction method) |
| `occurrence` | the direction's or plane's occurrence, as a section's |
| `flip` | the direction reversed; not with the plane method |
| `tool_radius` | mm, 0 or more (default 0: a ray) |
| `obstacles` | picks `{"body"}` (its every placement), `{"body", "occurrence"}` or `{"occurrence"}` (every body it places, without a [reference wing](solid-features.md#wing-structure-ribs-and-spars) where there is another; `""` all); empty: only the analysed bodies; left out: every shown body but a reference wing |

The analysed bodies are always in their own way. Other fields are
refused; so are no body, a negative tool radius, the plane method without
a plane, and a body, obstacle, occurrence or direction not there at the
marker. The `analyses` query adds `approach` (`{"direction": [x, y, z]}`
or `{"plane": {"origin", "normal"}}`, design coordinates) or `error` in
words. Reorient turns the direction and plane with the bodies.

| Query | Fields | Result |
|---|---|---|
| `accessibility_analysis` | `bodies` (all at the marker when empty or left out), `method`, `direction`, `plane`, `occurrence`, `flip`, `tool_radius` (0), `obstacles` (every shown body when left out or null) as above, `deviation` (mm; the 3MF export's 0.03 when left out), `triangles` (true; false: the numbers and faces only) | `direction` (unit, design coordinates) or `plane` {`origin`, `normal`}, `method`, `tool_radius`, `obstacles` (how many placed bodies are in the way), `bodies`: [{`body`, `name`, `area`, `accessible_area`, `partial_area`, `inaccessible_area` (mm²), `accessible_share`, `partial_share`, `inaccessible_share` (0 to 1), `reached_area`, `reached_share`, `faces`: [{`face` (its topological name; null for a mesh body), `index` (in the kernel's order), `class`, `area`, `reached_share`, `min`, `max` (the box around it, design coordinates)}], `triangles`: {`accessible`, `partial`, `inaccessible`: [[x, y, z, x, y, z, x, y, z], …] (each face's triangles in its face's class)}}], and `area`, the three classes' areas and shares, `reached_area` and `reached_share` of all of them |

A body, reference or obstacle that is gone answers `{"error": ...}`;
settings out of range and unknown fields are refused. It runs as a model
job that can be cancelled, and results are kept by the bodies' shapes and
placements, the mesh tolerance and the settings. In the application:
Inspect › Accessibility Analysis (app/COMMANDS.md).

## Thickness analysis

Every face of bodies coloured by the wall thickness behind it, with a
minimum and a maximum marking the walls too thin and too thick for a
moulded, cast or printed part. It is an analysis only: no body, feature or
export changes.

The walls are the rays [Print analysis](printing.md#print-analysis) casts for its
thin walls (`print_analysis::thickness_map`, on the same mesh): from
sample points on each triangle of the body's mesh, a ray along the
surface's inward normal to where it leaves the material, rays that only
cross an edge left out. Here every ray is kept, not only the
thinnest: a triangle's wall is the shortest ray of its samples, and the
surface is coloured in pieces, a triangle whole where its samples agree
(within 0.05 mm or 2 %), else the pieces of the finer subdivision a
triangle thin in part gets, so a large triangle under a boss and beside
it shows both walls. Those finer rays are the only rays beyond the ones
Print Analysis casts. The thinnest and the thickest wall, and whether a
wall is under the minimum or over the maximum, are
[measured on the exact faces](printing.md#print-analysis) as Print
Analysis' thin walls are, so `thinnest` is the same number there, here and
in the Manufacturing Check; the other pieces' `values` on curved faces are
within the mesh's deviation. The method is a ray, not the largest ball that
fits: on flat and gently curved walls it is the wall's thickness; at
sharp corners and cones it differs, and from a narrow face (a rim, a
plate's side) the ray runs along the wall and reads its length.

A thickness analysis is kept in the document as an [analysis](#analyses)
with `"type": "thickness"` (default name `Thickness1`, `Thickness2`, …):

```json
{"type": "thickness", "bodies": ["F2.b0"], "minimum": 1.5, "maximum": 4,
 "rules": false, "scale": "limits"}
```

| Field | Value |
|---|---|
| `bodies` | body uids whose every face is analysed; at least one |
| `minimum` | mm, greater than 0: walls thinner than it are marked; left out: the Plastic Rules' `min_thickness` (with `rules`), else 0.8 mm (Print Analysis' minimum wall) |
| `maximum` | mm, greater than the minimum: walls thicker than it are marked; left out: the Plastic Rules' `max_thickness` (with `rules`, when above the minimum), else none |
| `rules` | true (the default, left out of the file): limits left out are the design's [Plastic Rules](holes-machine-elements.md#plastic_rule)'; false: their defaults |
| `scale` | `found` (the default, left out): the colours from the thinnest wall found to the thickest; `limits`: from the minimum to the maximum (to the thickest found without a maximum) |

The Plastic Rules are the `plastic_rule` features before the marker that
are not suppressed; of them, the first in the timeline that gives a
`min_thickness` (a `max_thickness`) gives the minimum (the maximum).
Other fields are refused, in commands and in design files.
`add_analysis` and `edit_analysis` refuse an analysis without a body, a
limit of 0 or less, a maximum not above the minimum, a scale other than
the two and a body that is not there at the marker. The `analyses` query
gives each its file form with `limits` (`minimum`, `minimum_from`,
`maximum`, `maximum_from`: the limits as used and where each comes from,
`given`, `rules` or `default`), and `error` when a body is gone (the
analysis stays and the application shows it red with the reason). A
change of the Plastic Rules changes `limits`, so the application computes
a shown analysis again. Reorient and moves to other components change
nothing in it: bodies are kept by uid.

| Query | Fields | Result |
|---|---|---|
| `thickness_analysis` | `bodies` (every body at the marker when empty or left out), `minimum`, `maximum`, `rules`, `scale` as above, `deviation` (mm, the mesh; the 3MF export's 0.03 when left out), `triangles` (true; false: the numbers only) | `minimum`, `minimum_from`, `maximum` (null for none), `maximum_from`, `scale`, `low` and `high` (the colour scale's ends, mm), `thinnest` (mm) with `thinnest_at` (the sample point), `thinnest_to` (the other side), `thinnest_body` and `thinnest_body_name`, `thickest` likewise, `area` (mm²), `thin_area` and `thin_regions` (the walls under the minimum: their area and connected groups), `thick_area` and `thick_regions` (over the maximum; 0 without one), `bodies`: [{`body`, `name`, `area`, `thinnest`, `thinnest_at`, `thinnest_to`, `thickest`, `thickest_at`, `thickest_to`, `thin_area`, `thin_regions`, `thin_pieces`, `thick_area`, `thick_regions`, `thick_pieces`, `pieces` (their count), `mesh`: {`positions`: 9 numbers per piece, `values`: each piece's wall in mm, null where its ray met no other side}, `thin`: the walls under the minimum [[x, y, z, x, y, z, x, y, z], …]}] |

The walls under the minimum are Print Analysis' thin walls for that
minimum (`print_thickness`' pieces and regions: pieces that touch, and
the two sides of one wall); the walls over the maximum are the pieces
whose wall is above it, their regions the triangles holding them that
share a corner, and the two sides of one wall. A wall equal to a limit is
within it. A body is analysed where Print Analysis analyses it (its first
shown occurrence, else its first), so places and pieces are in design
coordinates. A body that is gone or a mesh the kernel cannot make answers
`{"error": ...}`; limits out of range or an unknown field are refused.
It runs as a model job; the rays stop when the job is cancelled. The
walls are kept by the body's shape, its placement, the mesh tolerance and
the minimum, and the answer also by the maximum (the print cache), so a
new maximum or scale casts no ray (the walls near a new maximum are
measured on the exact faces) and showing an analysis again computes
nothing. `model_render`'s `thickness_analysis` overlay (docs/mcp.md,
Overlays) draws the same walls.

In the application: Inspect › Thickness Analysis (app/COMMANDS.md
"Thickness Analysis"). Code: `core/model-leaves/src/print_analysis.rs`
(`thickness_map_on`, `ThicknessMap`, `WallPiece`, `thick_walls`,
`Bvh::coarse`, `Bvh::fine`; `print_analysis/exact.rs` for the exact faces), `core/model/src/document/thickness_analysis.rs`
(`ThicknessAnalysis`, `Document::thickness_limits`,
`Document::plastic_rule_thicknesses`), `core/model-api/src/print.rs`
(`ThicknessOps`, `thickness_body_json`), `core/model/src/preview/overlay.rs`
(`thickness_analysis_overlay`). Tests: `core/model-leaves/src/print_analysis_tests.rs`
(`a_plate_with_a_boss_has_its_walls_on_every_triangle`: a plate 2 mm thick
with a boss 5 mm high, each triangle's wall, 2 and 5 mm found, one region
of 2382 mm² under 2.5 mm, two regions over 4 mm;
`a_large_triangle_under_a_boss_and_beside_it_is_coloured_in_pieces`),
`core/model-tests/analysis/src/thickness_analysis_tests.rs` (the limits
from a Plastic Rule, given or off, edits, undo and redo, saved
and read back, the query on the mock kernel's plate) and
`core/preview/src/overlay_tests.rs`.

## Symmetry Check

Whether solid bodies are symmetric about a plane, face by face. For a
point `p` of a face, its trimming boundary included, `d(p)` is the
distance from `p`'s mirror image in the plane to the nearest point of the
union of the same body's trimmed faces. A point matches when `d(p)` is at
most the tolerance (a distance equal to the tolerance matches). Each face
gets one class:

| Class | Means |
|---|---|
| `symmetric` | every point of the face matches |
| `asymmetric` | some points match and some do not |
| `unique` | no point matches |

A match may land on any face of the body, the face itself included, and
on several faces: face ids and pairings play no part, so a face split in
pieces is still covered across the split. A face touching or crossing the
plane meets its own mirror image and is never `unique`. Each body is
checked against its own faces only: other selected bodies never supply a
match. It is an analysis only: no body, feature or export changes.

The classes are decided on the exact faces by the geometry kernel
(`Kernel::symmetry_faces`, `geometry/src/symmetry_check.cpp`), never on a
view mesh, so coarse and fine view tessellation give the same classes:
- whether a face has a matching point at all is the exact distance from
  its mirror image to the body's faces;
- a free-form mirror image (a B-spline or Bezier face, or a linear
  extrusion of such a curve: an extruded sketch's curved sides)
  matches as a whole when it lies on a body face of the same control net,
  its parameters exchanged or reversed;
- the part of the mirror image lying on faces of the body with the same
  surface (and, for planes, on a parallel plane within the tolerance) is
  found by the kernel's Boolean of coincident faces and matches;
- what is left is cut into parameter cells, each bounded by the control
  net of its patch: a cell matches as a whole when its whole net lies
  within the tolerance of one convex part of the body (a straight edge, a
  vertex, a convex planar face, a disk), or when its centre's distance
  plus the net's radius does; the centre of each cell is a sample, and a
  sample past the tolerance makes the face `asymmetric`.

A face neither certified `symmetric` nor found to have a point past the
tolerance within the cell budget is a computation failure, said in words:
the check never guesses. A tolerance finer than 0.0001 mm, or finer than
twice the body's own largest edge or vertex tolerance (an imported part's
accuracy), is refused in words, never raised silently.

A symmetry check is kept in the document as an [analysis](#analyses) with
`"type": "symmetry"` (default name `Symmetry1`, `Symmetry2`, …):

```json
{"type": "symmetry", "bodies": ["F2.b0"], "mode": "faces",
 "references": [{"body": "F2.b0", "face": "F2:end_a"}, {"body": "F2.b0", "face": "F2:end_b"}],
 "occurrences": ["O1", null], "tolerance": 0.01}
```

| Field | Value |
|---|---|
| `bodies` | solid body uids, at least one, each once; kept as given, so bodies made or shown later are not added |
| `mode` | how the infinite plane of symmetry is given (default `reference`): `reference`, one origin plane, construction plane or planar face (its own plane) or fixed plane; `faces`, two planar faces parallel within the model's angular precision (whatever the tolerance), their unit normals turned the same way and added, the plane through the middle of the faces' area centroids (exactly parallel faces: their mid-plane; coplanar faces: their common plane); `points`, two points (vertices, construction points, sketch points, fixed points), the plane through their middle square to the line joining them |
| `references` | the mode's [references](core.md#references-to-geometry): one, or two (both kept); they may lie outside the checked bodies and follow the model by their topological names |
| `occurrences` | each reference's occurrence, a path from the root (`"O1/O3"`) or `null`, as a section's `occurrence`; left out when none has one. Assembly moves rewrite them as a section's |
| `tolerance` | mm, at least 0.0001 and finite (default 0.01) |

Reversing the two faces or the two points, or a face's side, gives the
same plane: the plane's normal is turned so that its largest coordinate is
positive. Nonplanar or nonparallel faces and points at the same place
(closer than 1e-6 mm) give no plane, in words. Other fields are refused,
in commands and in design files. `add_analysis` and `edit_analysis`
refuse no body, a body listed twice, a body that is not there or not a
solid at the marker, the wrong number of references, a reference of the
wrong kind, a plane that cannot be found and a tolerance out of range. The
`analyses` query gives each symmetry check its file form with `plane`
(`origin`, `normal`, design coordinates at the marker) or `error` (why a
body or a reference is not there or the faces give no plane, in words:
"the first face: …"; or why the kernel could not class a body's faces
once the check has been computed): the analysis stays and the application
shows it red with the reason, without its earlier colours, until an undo
or an edit repairs it. A design turned by Reorient turns the references as
Draft Analysis' pull.

| Query | Fields | Result |
|---|---|---|
| `symmetry_check` | `bodies` (every solid body at the marker but a [reference wing](solid-features.md#wing-structure-ribs-and-spars) when empty or left out), `mode`, `references`, `occurrences`, `tolerance` as above, `deviation` (mm; the 3MF export's 0.03 when left out), `triangles` (true; false: the faces and areas only) | `plane` {`origin`, `normal`}, `tolerance`, `bodies`: [{`body`, `name`, `faces`: [{`face` (its name, or null), `class`, `area`}], `area`, `symmetric_area`, `asymmetric_area`, `unique_area` (mm²), `symmetric_share`, `asymmetric_share`, `unique_share` (0 to 1), `symmetric` (every face `symmetric`), `triangles`: {`symmetric`, `asymmetric`, `unique`: [[x, y, z, x, y, z, x, y, z], …]}}], and `area`, the three areas and shares of all the bodies together (weighted by their areas) and `symmetric` (every body's) |

Areas are the faces' triangles as Draft Analysis takes them (each body's
`Kernel::triangle_mesh_faces` at the mesh tolerance), grouped by their
face's class: an asymmetric face counts its whole area as asymmetric, and
before rounding the three areas add up to `area`. A body is checked where
Print Analysis analyses it (its first shown occurrence, else its first),
the plane moved into the body's own coordinates. A body that is gone, a
reference that cannot be found, faces that give no plane or a computation
that fails answer `{"error": ...}` (a body's failure starts with its
name), with no result as current; a tolerance out of range, a deviation
out of range or an unknown field is refused. Run inside a model job, the
query stops when the job is cancelled. The classes are kept by the body's
shape version, its placement, the plane and the tolerance (the print
cache), the areas and triangles by the mesh tolerance too, so showing an
analysis again computes nothing.

In the application: Inspect › Symmetry Check (app/COMMANDS.md "Symmetry
Check"). Code: `core/model/src/document/symmetry_analysis.rs`
(`SymmetryAnalysis`, `Document::symmetry_plane`,
`Document::symmetry_classes`), `core/model-api/src/print.rs`
(`SymmetryOps`), `geometry/src/symmetry_check.cpp` (`symmetry_check`,
`faces_centroid`), `core/cpp/bridge/symmetry_check.cpp`. Tests:
`core/model-tests/analysis/src/symmetry_check_tests.rs` (the
plane from two faces and two points, the query's classes, areas and status on
the mock kernel's boxes, two bodies of different areas, lost and repaired
references, a failed computation, saved and read back) and
`geometry.symmetry_check` (`geometry/tests/test_symmetry_check.cpp`, the
real kernel: a centered box about its middle and its face x = 10, the plane
moved 0.0025, 0.005 (exactly at the tolerance) and 0.01 mm, blind holes of
radius 2 and 0.02 and a nearly flush bottom, a sphere centered and moved
0.02 mm, a cylinder about its axis, a split face, boxes apart from the
plane, coarse and fine meshes, refused tolerances; extruded B-spline and
Bezier profiles about their mid-plane and 0.01 mm off it, alone and as
one compound).

## Curvature comb

How sharply curves bend, for checking the smoothness of splines and of
edges: along each curve, teeth at right angles to it, equally far apart
along it, each as long as the curvature there (1/mm) times a scale and
standing on the curve's outer side (away from its centre of curvature);
the line through the teeth's tips is the comb's envelope. Where the bend
turns from one side to the other the comb changes sides: an inflection
point, found to the parameter by halving between the samples where
d1 × d2 turns round. A straight curve (a line, a spline whose control
points lie on a line) has no comb. Each comb gives its tightest bend, the
answer the smallest radius of all, the portions under a radius limit and
the radius at one place. It is an analysis only: nothing in the design
changes; a Curvature Comb can be kept as an analysis (below).

| Query | Fields | Result |
|---|---|---|
| `curvature_comb` | `items` (below), `teeth` (per curve, 2 to 1000; 50), `scale` (mm per 1/mm; left out: the longest tooth of all the combs is `size` times a quarter of the diagonal of the box round the teeth's points), `size` (1, above 0), `in_sketch` (false), `limit` (mm, above 0), `read` (`{"item", "at"}`) | `scale` (the one used), `teeth`, `inflections` (how many in all), `smallest`, `limit` (echoed), `reading`, `combs`: one per curve, in the items' order: {`item` (its index), `kind` (`sketch_curve`, `edge` or `geometry`), `closed`, `straight`, `undefined`, `length` (mm), `max_curvature` (1/mm), `min_radius` (mm; null when straight), `tightest`, `under` (with `limit`), `teeth`: [{`t` (the curve's parameter), `point`, `tip` ([x, y, z]), `curvature`, `under` (with `limit`)}], `inflections`: [{`t`, `point`}]}, or {`item`, `error`} for an item that cannot be combed |

An item is one of:

- a sketch curve, `{"sketch": "F1", "curve": "c3", "occurrence": "O1"}`:
  the curve as the sketch solves now (the evaluation's solve when it is
  of the definition and values there are now, else solved as the
  `sketch` query solves), placed in the design by the sketch's frame and
  its component's occurrence (left out: its only placement). With
  `in_sketch` it stays in the sketch's coordinates (z = 0). A sketch on a
  cylindrical or conical face has its combs in its flat coordinates only
  (`in_sketch`); placed, its item answers an error;
- a 3D sketch's curve, `{"sketch": "F3", "curve": "c2", "occurrence":
  "O1"}` of a `spatial_sketch`: its curve as the sketch's last evaluation
  solved it (a path piece: a line, an arc or a circle as a conic, a spline
  by its solved control net, an ellipse), or a reference curve's geometry
  as the evaluation found it (an included edge, another sketch's curve; a
  helix by its own radius and pitch). It is placed by the sketch's frame
  and its component's occurrence; with `in_sketch` it stays in the
  sketch's local frame. A 3D sketch that does not solve, or that has no
  such curve, is the item's `error`;
- an edge, as `measure` takes a selection (`{"body": "F2.b0", "edge":
  "E{…}", "occurrence": "O1"}`): each curve the edge's name gives
  (`Kernel::curves_of`: lines, circles and ellipses, B-splines, helices),
  combed in its body's coordinates and moved by its occurrence's
  placement;
- `{"geometry": {...}}`: a sketch curve's geometry as the `sketch` query
  writes it (a line's `start` and `end`; `center` and `radius`, an arc's
  also `start_angle` and `end_angle`; an ellipse's `major_radius`,
  `minor_radius`, `rotation`; a spline's `degree`, `control`, `weights`,
  `knots`), combed in those coordinates: sketch mode sends the curves it
  has just read, so that a drag's steps are combed without solving the
  sketch again;
- `{"geometry3": {...}}`: a 3D curve's geometry in the form the `sketch3d`
  query gives a reference curve's (`kind` `line`, `conic`, `bspline` with
  `poles`, or `helix`), combed where it is (the 3D sketch editor's drag
  steps).

Teeth stand at equal lengths along a curve, measured on a fine walk of
at least 400 steps (8 per tooth), the first at its start; a closed
curve's are spread round it without repeating the first. A circle of
radius r has every tooth `scale / r` long; a curve's curvature is read
from its first and second derivatives (`|d1 × d2| / |d1|³`), so a
rational curve (a conic) is combed as it is. A rigid placement keeps the
curvatures. `teeth` out of range, a negative or non-finite `scale` and a
`size` that is not above 0 are refused; an unknown sketch, curve, body
or edge, or geometry that is not a curve's, is the item's `error` while
the others are combed.

- **Tightest bends** (on every answer). Each comb has `tightest`: {`t`,
  `point`, `curvature` (1/mm), `radius` (mm)} where the curve bends most,
  or null for a straight curve; the answer has `smallest`: {`radius`,
  `combs` (the indices in `combs` of those that have it, ties within
  1e-9 of each other), `points` (their tightest points)}, or null. They
  are read from the curve, never from its teeth: a fixed walk of at least
  512 steps over the curve, at least 16 in each span between knots, a
  knot read from either side (a hair inside each span), the ends and a
  closed curve's seam included, and each peak between two places refined
  by golden-section search; of places within 1e-9 of the largest
  curvature, the first along the curve (a circle's at its start). Neither
  `teeth` nor `scale` changes them. A comb's `max_curvature` and
  `min_radius` are its tightest bend's.
- **Undefined curvature.** Each comb says `undefined`: true where the
  curve stands still somewhere (zero speed, as a spline whose two control
  points lie at one place has at its end or at a knot) or its derivatives
  are not numbers, read at its ends, exactly at each knot and at every
  place of the walk the tightest bend is found on. There the curvature has
  no value, so the curve's smallest radius cannot be told: Measure's
  *Smallest radius of curvature* (app/COMMANDS.md "Measure's sketch
  curves, chains and coordinates") reads its comb's `straight` first (∞),
  then `undefined` (unavailable), else `tightest` (its radius and point).
  The comb's teeth, inflections, `tightest` and `smallest` are read as on
  any curve, and Curvature Comb draws it.
- **`limit`** (mm, above 0; another value is refused): each comb's
  `under`: [{`start`, `end` (the curve's parameters), `points` (along
  the portion, to draw it)}], the portions where the curvature's
  magnitude exceeds the limit's reciprocal (whichever way the curve bends;
  a radius equal to the limit to 1e-9 is not under it), their ends refined
  by halving to where the curvature crosses it, or at the curve's end or a
  knot where it jumps there; a portion between two places of the walk is
  found by its refined peak, also where no tooth stands on it. Teeth whose
  radius is under it have `"under": true`. The answer echoes `limit`.
- **`read`**: `{"item": 0, "at": [x, y, z]}`, a place on an item, in that
  item's component's coordinates (where a pick's `at` is); `reading`:
  {`item`, `t`, `point` (the item's curve's point nearest `at`, in the
  answer's coordinates), `tangent` (unit; null where the curve stands
  still), `state`: `bent` (with `curvature`, `radius`, the osculating
  circle's `center` and its plane's `axis`, along d1 × d2), `straight`
  (curvature 0: an infinite radius) or `undefined` (the curve stands still
  there, zero speed, or its derivatives are not numbers)}, or {`item`,
  `error`} when that item cannot be combed. An item out of range is
  refused.

```json
{"query": "curvature_comb", "teeth": 2, "items": [{"sketch": "F2", "curve": "c27"}]}
→ {"combs": [{"item": 0, "kind": "sketch_curve", "straight": false, "undefined": false,
              "tightest": {"t": 0.41, "point": [-40.2, 17.3, 8.6], "curvature": 0.071, "radius": 14.1}, …}], …}
```

**Kept as an analysis** (`add_analysis`, `edit_analysis`; files):
`{"type": "curvature_comb", "curves": [...], "teeth": 50, "size": 1,
"limit": 5}`, named `CurvatureComb<n>`: `curves` sketch curves (`{"sketch",
"curve"}`, of 2D or 3D sketches) and edges (`{"body", "edge"}`), each
with its `occurrence` when its component is placed more than once;
`teeth` (2 to 1000) and `size` (above 0) left out of files at their
defaults, `limit` left out when none. It is drawn while shown (one shown
at a time, as every drawn analysis); the `analyses` query's `error` says,
in words, how many of its curves are not in the design at the timeline
marker (a sketch not computed there or without the curve, a body without
the edge, an occurrence that no longer places its component). A
reorientation keeps it; moving an occurrence into another component
rewrites its curves' occurrence paths.

In the application: Inspect › Curvature Comb for picked sketch curves and
edges, and sketch mode's Curvature comb option (app/COMMANDS.md
"Curvature Comb"). Code: `core/model-leaves/src/curvature_comb.rs` (`comb`,
`sketch_curve_comb`, `curve3_comb`, `auto_scale`; `Bendable`:
`tightest`, `under`, `nearest`, `reading`, `undefined`, `comb`;
`Comb::limit_by`, `Comb::undefined`),
`core/model/src/document/curvature_comb_analysis.rs`
(`CurvatureCombAnalysis`, `CombPick`, `Document::curvature_comb_check`),
`core/model-api/src/curvature_comb.rs` (the query, `comb_json`),
`core/model-api/src/analysis.rs` (`picked_edge_curves`,
`component_placement`). Tests: `core/model-leaves/src/curvature_comb.rs` (a
circle's teeth all 1/r times the scale outside it, a line and a straight
spline without a comb, an S-shaped Bézier's one inflection at t = 0.5, a
tilted circle edge, a helix, the automatic scale, a moved comb; the vertex
of a parabola found between sparse teeth, an end, a seam and a tie, knots
from either side against a dense walk, a limit's refined ends and
equality, a short bump under the limit without a tooth, opposite bends
alike, Read Radius bent, straight and undefined, a placed curve,
`a_curve_that_stands_still_has_undefined_curvature`),
`core/model-tests/analysis/src/curvature_comb_tests.rs` (the query on
sketch curves, an edge's B-spline and circle on the mock kernel, geometry
items),
`core/model-tests/analysis/src/curvature_comb_3636_tests.rs` (a 3D
sketch's fitted and control-point splines in an occurrence away from the
origin, density and scale independence, a line's reading, the kept analysis saved, edited,
shown one at a time and red once a curve is removed),
`core/model-tests/analysis/src/curvature_comb_3702_tests.rs` (still,
bent and straight splines by their geometry), the app unit test `curvature_comb` and
the UI tests `tools/ui-curvature-comb-test.sh`.

## Interference

| Query | Fields | Result |
|---|---|---|
| `interference` | `bodies` (default all; each a body uid, every placement of the body, or `{"body", "occurrence"}`, the body where that occurrence path places it, by ids or names), or `name` (a kept interference check: its bodies, all when it has none), `min_volume` (mm³, default 1e-6), `threads` (whether mating threads are recognised, [Interference of threaded joints](#interference-of-threaded-joints); left out: as the kept check has it, else true), `motion` with its own fields (checked while the design moves: [Interference over a motion](#interference-over-a-motion)) | `bodies` (count of the placements checked), `pairs`: `a`, `b` (body uids), `names`, `volume`, and where a component places either body `occurrences` (the two paths by ids, `""` for a root body) and `occurrence_names` (the same by names), and unless `threads` is false `kind`, `excused_volume`, `remaining_volume` and, where there are any, `threads` and `diagnostics`; `accepted`, only when the design has [accepted overlaps](#accepted-overlaps); `uncomputed` (the same fields without `volume`), only when there are [pairs whose overlap could not be computed](assemblies.md#pairs-without-a-computed-overlap); `warning` (text for an agent) when there are such pairs, or when no `bodies` were given and the design's bodies make more than 1000 pairs |

The `interference` query, a kept interference check and the
`analysis_shape` request `interference` check each body where the design
places it, as `measure` and `assembly_path` do: a body of a component is
moved by its occurrence's transform (nested occurrences' translations and
rotations, a flexed joint's position) before the pairs are checked, so
moving an occurrence moves its bodies in the check. A component placed
twice is two bodies to check, also against each other: two placements of
one body can overlap, also in a design with a single body definition.
Overlap volumes are integrated as [How volumes and areas are
computed](#how-volumes-and-areas-are-computed) says.

What the check takes:

- no `bodies`: every placement of every body at the marker, each where it
  is placed (a machined occurrence's pieces in place of the bodies they
  stand for);
- a body uid (`"F2.b0"`): every placement of that body; a body of a
  component placed nowhere is checked where it is made;
- `{"body": "F2.b0", "occurrence": "O1/O4"}`: that one placement (the path
  by ids or names, as `measure` takes it); an occurrence that does not
  place the body's component is refused, naming where it is placed.

A placement given twice (also once by its uid and once at an occurrence)
is checked once; a kept check refuses such a list ("lists a body more than
once"). `bodies` in the answer counts the placements checked. Each pair
keeps `a`, `b` (body uids), `names` and `volume`; where a component places
either body it adds `occurrences` and `occurrence_names`, which tell two
placements of one body apart; a design with only root bodies has neither.
Where one rigid motion places every body checked (a design whose bodies
are all in one placed component, or all in the root) the bodies are
checked where they are made, without moved copies.

- **The whole design.** An `interference` query without `bodies` over more
  than 1000 pairs (about 45 bodies; about 100 bodies, 4950 pairs, took 159 s)
  answers with `warning`, which names the bodies and pairs
  checked and asks for `bodies` next time; the check itself is the same
  (`interference_warning`).
- **A model job.** It runs as a model job ([Long live queries as model
  jobs](core.md#long-live-queries-as-model-jobs)) and stops on
  the job's cancel before each pair and inside each pair's boolean. The
  application's Interference command (`inspect.interference`,
  `app/COMMANDS.md`) runs its query as a model job too
  (`CommandHost::jobQuery`): the window draws meanwhile, the progress
  shows with its Cancel, and a cancel shows the inspection as canceled
  (`CommandSession::showCancelledInspection`, also for Print Analysis'
  jobs), not as an error.

`analysis_shape` `interference` takes `a` and `b` as uids or `{"body",
"occurrence"}` (a uid: its component's only placement) and gives their
overlap in the design's coordinates, which the application draws as it is.

### Kept interference checks

An interference check is the `interference` query's check kept as an
[analysis](#analyses), so that the same check runs again while the design
changes: `"type": "interference"` (default names `Interference1`,
`Interference2`, …) with `bodies`, the bodies checked against each other
(uids, each once; a body picked at an occurrence as `{"body",
"occurrence"}` by ids). Without `bodies` (left out or empty) it checks
every body at the timeline marker when it runs, so bodies added after it
was kept are checked too. `"threads": false` keeps it without the
recognition of [mating
threads](#interference-of-threaded-joints); left out, as in the
checks kept before it was there, they are recognised. It changes no body
and no feature.

```json
{"type": "interference", "bodies": ["F2.b0", "F4.b0"]}
{"type": "interference", "bodies": [{"body": "F2.b0", "occurrence": "O1"}, {"body": "F2.b0", "occurrence": "O2"}]}
```

It is not drawn in the view (`AnalysisDef::is_drawn`): `add_analysis`
keeps it not shown and leaves the shown analysis shown, `edit_analysis`
with `"visible": true` and `set_analysis_visible` showing it are refused
in words ("an interference check is not shown in the view: open it to run
it"), hiding it changes nothing. Its file form always has
`"visible": false`; a file that leaves `visible` out loads it not shown,
and a shown section after it stays shown. A body picked at an occurrence
is stored as `{"body", "occurrence"}` (ids), a plain body as its uid.

The `interference` query with `name` runs a kept check on its bodies and
answers as for `bodies` given; with both `name` and `bodies` it is refused,
as is a name that is no interference check. Other fields of the
definition, and a body listed twice, are refused in commands and in
design files. `add_analysis` and `edit_analysis` refuse a body that is not
there at the marker. While a kept check's body is gone (deleted, or past
the marker) the `analyses` query gives its `error` in words without the
body's id ("one of its bodies is not in the design at the timeline
marker: edit the check to choose its bodies again", "2 of its bodies …"),
the query by its name is refused with the same words, and the check stays
until it is edited or the body comes back (an undo). A body kept with its
occurrence counts as gone, with the same words and in the same count,
while that occurrence no longer places the body's component (deleted, or
placing another component since). Moving an occurrence into another
component (`reparent_occurrence`) takes the paths through it along.

The application's Inspect › Interference (`app/COMMANDS.md`,
"Interference checks kept in the Analysis folder") sends each picked body
with its occurrence, keeps the check on OK, opens it from the Analysis
folder to run it again, shows each side of a pair with its occurrence's
names, and draws each pair's overlap where the two placements meet.

Code: `core/model-api/src/analysis.rs` (`InterferenceTarget`,
`interference_instances`, `placed_target`, `placed_shapes`,
`interference_json`, `interference_warning`),
`core/model/src/document/analyses.rs` (`InterferenceAnalysis`,
`InterferenceBody`, `AnalysisDef::is_drawn`, `Document::interference_check`),
`core/model/src/file/v2.rs` (the shown analysis when a file is read),
`core/model/src/document/reparent.rs`, `app/commands/InspectCommands.cpp`
(`interferenceQuery`), `app/framework/CommandSession.cpp`
(`showCancelledInspection`). Tests: `core.model`
(`core/model-tests/analysis/src/interference_analysis_tests.rs`: a check
of two of three bodies kept as `Interference1` and run again after a
parameter raises one clear (none) and half way (half the volume), a body
added since left out of it; never shown, a shown section left shown, showing refused,
edited; a file without `visible` read with the section shown; a deleted
body said in words until an undo or an edit, two gone said with their
count; `interference_placement_tests.rs`: three boxes in sibling
components, A–B before and A–C after the occurrences are moved, with the
overlap drawn there; nested rotated and translated occurrences; two
placements of one body overlapping each other, the only body of the
design; plain uids, explicit occurrences, whole-design checks and kept
checks (a plain uid and a picked placement) following the current
placements, a kept picked placement saved, read back and gone with its
occurrence; a root-only design without occurrences in its pairs, with the
minimum volume), `core.model-api` (`interference_warning_tests`), and the
UI test `tools/ui-mcp-long-query-test.sh` (part 4: the Interference
command as a job, the window answering meanwhile, the dialog's Esc ending
it).

## Continuity analysis

How smoothly a body's faces meet across its edges, for Inspect ›
Continuity Analysis. It is an analysis only: nothing in the design
changes, nothing is kept. Each edge is sampled along its length, its ends
included, between its two faces on the exact geometry
(`Kernel::edge_continuity`, `geometry/src/edge_continuity.cpp`): at each
sample the edge's parameter is taken on both faces through their curves on
the surfaces, and

| Value | What it measures | Class |
|---|---|---|
| `gap` | the distance between the two faces' points, mm | G0: the faces touch |
| `angle` | the angle between the faces' normals out of the material, degrees | G1: tangent |
| `curvature` | the difference of the faces' normal curvatures across the edge (square to it in the first face's tangent plane), 1/mm, compared only where the normals agree within the `angle` tolerance (elsewhere the edge is G0 at best; 0 when they agree nowhere); `curvature_percent` the same as a share of the larger of the two curvatures, or of 1 / the body's size (its box's diagonal) where both are flatter | G2: curvature continuous |

The worst value of each along the edge is kept, with where it is. An edge
reaches the highest class whose tolerance it keeps together with every
class before it: `g2` needs `g1` and `g0`, `g1` needs `g0`; `none` is a
gap wider than its tolerance. A seam (where a closed face meets itself)
is measured between its two sides. A free edge (one face) and an edge
none of whose samples has a normal on both faces (a pole) are
`unmeasured`. A sample where a face comes to a point (the corner a loft's
side tapers to, a cone's apex) has no normal there and is passed over.
Degenerate edges are left out.

| Query | Fields | Result |
|---|---|---|
| `edge_continuity` | `bodies`, `samples`, `gap`, `angle`, `curvature` (below) | the settings, `edges`, `counts` and `worst` (below) |

```json
{"query": "edge_continuity",
 "bodies": [{"body": "F2.b0", "occurrence": "O1", "edges": ["E{…|…}"], "faces": ["F5:fillet(…)"]}],
 "samples": 16, "gap": 0.01, "angle": 0.1, "curvature": 2}
```

| Field | Value |
|---|---|
| `bodies` | at least one: `body` (uid), `occurrence` (the path from the root that places it, by ids or names; left out, its only placement, none in the root), `edges` (edge names) and `faces` (face names: every edge of each, once); neither: every edge of the body |
| `samples` | samples along each edge, 1 to 1000 (16): the points are one more |
| `gap` | mm, 0 or more (0.01) |
| `angle` | degrees, from 0 to less than 90 (0.1) |
| `curvature` | percent, 0 or more (2) |

Result: the settings (`samples`, `gap`, `angle`, `curvature`), `edges`
(each edge measured, in each body's edge order: `body`, `name` (the
body's), `occurrence` (when placed by one), `edge` (its name), `sides`
(`shared`, `seam` or `open`), `class` (`none`, `g0`, `g1`, `g2` or
`unmeasured`), `samples` (those measured), `points` (the edge's points at
the samples, in order along it); measured ones also `gap`, `angle`,
`curvature`, `curvature_percent`, `gap_at`, `angle_at`, `curvature_at`),
`counts` (edges per class) and `worst` (`gap`, `angle`,
`curvature_percent` over the edges measured). Points are in design
coordinates. A body that is not there, an edge or face name that finds
nothing on it ("an edge asked about is not on the body"), settings out of
range and unknown fields are refused.

A box's edges are `g0` at 90°; a tangent rounding's edges along its
faces `g1` (0°, the curvature jumping by 1 / its radius: 100 %); a
curvature continuous rounding's `g2`; a cylinder's seam `g2`.

In the application: Inspect › Continuity Analysis (`app/COMMANDS.md`,
"Continuity Analysis"). Code: `core/model-api/src/continuity.rs`,
`core/model-base/src/kernel.rs` (`ContinuitySpec`, `EdgeContinuity`,
`ContinuityClass`), `core/ffi-kernel/src/kernel/edge_continuity.rs`,
`core/cpp/bridge/edge_continuity.cpp`,
`geometry/include/mitcad/geometry/edge_continuity.hpp`. Tests:
`geometry.edge_continuity` (`geometry/tests/test_edge_continuity.cpp`),
the settings in `continuity.rs` and the application's
`app/tests/continuity_analysis.cpp`.

## Check geometry

What is wrong with bodies' B-rep before Stitch, Shell or a boolean meets
them, for Inspect › Check Geometry. It is an analysis only: nothing in the
design changes, nothing is kept. Each body is checked on its exact
geometry (`Kernel::check_geometry`, `geometry/src/geometry_check.cpp`):

| `kind` | What it is | `severity` |
|---|---|---|
| `opening` | a loop of free edges (edges of one face, not a seam), `value` its length, `closed` whether its edges close up | `opening` in a surface body (its expected boundary), `invalid` in a solid |
| `gap` | two free edges that share no vertex, come within `gap` of each other and run alongside (the points a quarter, half and three quarters along the shorter are within `gap` of the other too; edges crossing at a point are no gap): `value` the smallest distance, `largest` the largest along the shorter edge, `from` and `to` the closest points | `warning` |
| `non_manifold_edge` | an edge of three or more faces | `invalid` |
| `non_manifold_vertex` | a vertex whose faces fall into separate fans (faces meeting at a point only) | `invalid` in a solid, `warning` in a surface body |
| `collapsed_edge` | an edge no longer than its tolerance (not a pole's degenerate edge), `value` its length | `invalid` |
| `small_edge` | an edge shorter than `small`, `value` its length | `warning` |
| `collapsed_face` | a face no wider than its tolerance, `value` its width (twice its area over its perimeter) | `invalid` |
| `small_face` | a face narrower than `small` (a sliver), `value` its width | `warning` |
| `self_intersecting_face` | a face whose boundary crosses itself or whose boundaries cross (the checker's `BRepCheck_SelfIntersectingWire`, `BRepCheck_IntersectingWires`), or whose surface folds over itself inside its boundary (an own check, the kernel's checker has none: the surface's normals on a 24 x 24 grid of its parameter range, neighbours turned against each other followed to where the normal turns over; a fold where it still turns by more than about 154° there, inside the face; `detail` `the surface folds over itself`, `at` the fold) | `invalid` |
| `intersecting_faces` | faces, edges or vertices of the body that cross where they share nothing, at least one a face (the kernel's non-destructive self-interference check; only with `intersections`); faces only touching along free edges, which the gaps report, are left out (edges crossing at a point do not count); a face said to cross itself where every crossing found is one place of its surface taken twice crosses nothing and is left out too | `invalid` |
| `orientation` | faces whose normals disagree across their edge (the edge runs the same way in both): one face when every neighbour disagrees with it (the face turned over), else the two | `invalid` |
| `inside_out` | a closed solid whose faces agree but point into it (negative volume), its faces | `invalid` |
| `invalid` | what else the kernel's checker finds, `part` where (`vertex`, `edge`, `face` or `shell`), `detail` its status names | `invalid` |

A valid sharp edge is no finding. The checker's statuses that another
finding already says (a shell not closed, free edges, a bad orientation,
an edge of several faces) are left out.

| Query | Fields | Result |
|---|---|---|
| `check_geometry` | `bodies`, `gap`, `small`, `intersections` (below) | the limits, `bodies`, `findings`, `counts`, `unlisted` and `gaps_between` (below) |

```json
{"query": "check_geometry",
 "bodies": ["F2.b0", {"body": "F3.b0", "occurrence": "O1"}],
 "gap": 1, "small": 0.01, "intersections": true}
```

| Field | Value |
|---|---|
| `bodies` | at least one: a uid or name, or `{"body", "occurrence"}` for one placement (the path from the root, by ids or names) |
| `gap` | mm, 0 or more (1): free edges this far apart are a candidate gap; 0 looks for touching ones |
| `small` | mm, 0 or more (0.01): edges shorter and faces narrower are small; 0 looks for none |
| `intersections` | whether faces are checked for crossing each other (true), the slowest part |

Result: the limits; `bodies` (each `body`, `name`, `occurrence` when
placed by one, `kind` `solid` or `surface`, `valid` (the kernel's
checker), `intersections_failed` (only when the crossing check could not
finish), `faces`, `edges`, `vertices`, `counts` (every finding found per
kind, also those not listed) and `listed`); `findings` (by body, then by
kind in the table's order; at most 200 of a kind per body): `body`,
`name`, `occurrence`, `kind`, `severity`, `part`, the `faces`, `edges`
and `vertices` it is about by name (free edges have none), `opening` (an
opening's name as Patch's `opening` takes it, `{"faces": [...], "index":
k}`, the index left out when 0), the measures above, `detail`, `unnamed`
(what it is about without a name), `at` (a point of it), `min` and `max`
(its box) and `places` (as a notice's, in the body's coordinates: its
faces, edges and vertices by name, an opening's loop as an edge named by
the opening, a free edge as an edge named `{"at": [x, y, z], "opening":
{...}}` as the application names a single free edge, a gap's `segment`
between its closest points, a `point` where something has no name);
`counts` (the findings listed per severity), `unlisted` and
`gaps_between`. Points and
boxes are in design coordinates. A body that is not there, a mesh body
("bodies[0] is a mesh body: it has no exact faces to check"), an empty
`bodies`, limits out of range and unknown fields are refused. The
application runs it as a model job with its Cancel; so do live MCP
clients (`core/mcp/src/query_jobs.rs`).

Gaps between bodies: with two or more bodies (each placement once; the
same body given twice in one placement counts once), the free edges of
different bodies are measured too, each body where the design places it
(`Kernel::check_gaps_between`), by the same rule as the gaps within a
body: the gaps a Stitch of the bodies meets. Each is a `gap` finding, a
`warning`, after the bodies' own findings (at most 200; `gaps_between`
counts every one found, `unlisted` those not listed): of the first body
(`body`, `name`, `occurrence`, its edge in `edges`), the other body in
`other` (`body`, `name`, `occurrence`, `edges`), `value`, `largest`,
`from` (on the first body's edge), `to`, `at`, `min` and `max` in design
coordinates, and `places`: first the `segment` between the closest points
in the first body's coordinates, then each body's edge (by name, or a free
edge by its opening as above, each with its own `body` and `occurrence`),
so that the view paints both edges.

In a model job a cancel ends the query with `the computation was canceled`
within a moment, wherever the check is, and starts neither the next body
nor the gaps between bodies; the findings so far are not returned, and
the check stops computing soon after.

A box, a cylinder and a knife edge of 1.7° have no findings. A box's five
faces as a surface body have one `opening` (`opening`, 40 mm round for a
10 mm cube); the same shell as a solid has it `invalid`.

In the application: Inspect › Check Geometry (`app/COMMANDS.md`, "Check
Geometry"). Code: `core/model-api/src/check_geometry.rs`,
`core/model-base/src/kernel.rs` (`GeometryCheckSpec`,
`GeometryCheckReport`, `GeometryFinding`, `OpeningName`,
`FreeEdgeName`; `BodyGapsReport`, `BodyGap`, `GapSide` of the gaps
between bodies), `core/ffi-kernel/src/kernel/geometry_check.rs`,
`core/cpp/bridge/geometry_check.cpp`,
`geometry/include/mitcad/geometry/geometry_check.hpp`. Tests:
`geometry.geometry_check` (`geometry/tests/test_geometry_check.cpp`:
clean bodies and a knife edge, an expected opening against a solid's
hole, gaps of 0.05 mm and 0, a box's six faces not stitched (six openings,
twelve gaps of 0, nothing crossing), three fins on an edge, two triangles
at one corner, small and collapsed edges and a sliver, a bow-tie face,
squares and boxes through each other, a turned face, a solid inside out,
the body read only; two squares as two bodies 0.05 mm apart, one gap
between them, also placed by moves and by a mirror, none within 0.01 mm;
a face folding over itself, at its fold, and no fold in a tight hairpin
bend, a sphere, a torus and a cylinder; a cancel in the check's own passes,
among the crossing faces and among the gaps between two bodies),
the limits and places in `check_geometry.rs`,
`core/model-tests/analysis/src/check_geometry_tests.rs` (the mock
kernel; two surface patches 0.05 mm apart: a gap between them painting
both; a cancel before the check, during a body and during the gaps), `core.bridge` (a kernel call deaf
to the cancel given up), the application's
`app/tests/check_geometry.cpp` and the UI tests
`tools/ui-check-geometry-test.sh` and `tools/ui-check-geometry-cancel-test.sh`.

## Comparison of bodies by their surfaces

| Query | Fields | Result |
|---|---|---|
| `compare_step` | `file`, `bodies` (all but a [reference wing](solid-features.md#wing-structure-ribs-and-spars) when left out, as an export writes them), `step_body` (name or index), `samples`, `fuzzy`, `max_deviation`, `max_relative`, `booleans_above` (mm, default 0: the volume booleans are left out when every point was sampled and none lies farther than this from the other side; of nearly coincident bodies they are slow) | `step_bodies`, `volume`, `step_volume`, `volume_only_mitcad`, `volume_only_step`, `relative_difference`, `max_deviation`, `complete` (every point of both sides measured: with a time limit, `max_deviation` is the largest of the points measured otherwise), `mitcad_to_step` and `step_to_mitcad` {`max`, `rms`, `at`, `samples` (measured), `points` (sampled), `every_face` (each face with a point had one measured)} (exact distances of points sampled on one side's faces from the other side's faces, edges and vertices; each face's projection is set up once for all the points, so that lofted faces of hundreds of spans take seconds, not minutes), `bounds_difference`; with limits `pass` and `exceeded` |

`compare_step`, and the `.f3d` import's comparison of its final bodies
with the bodies stored in the file (ten seconds a body), compare two
bodies by their surfaces against one deadline. Both sides' points are
measured in turns, the side with the smaller share of its points measured
going next, and each side's points come in an order that reaches every
face first: one point on each face (the middle of its grid, or of a finer
grid for a narrow face whose grid has no point inside), then the edges'
midpoints, then the faces' other points a round over the faces at a time,
then the vertices; so a comparison cut short has measured both sides and
every face. The stored body's slivers give no points. A point found within
0.00001 mm of a face of the other body is measured: no other face or edge
is tried for a nearer one, which leaves out most of the work for nearly
equal bodies (each face and edge whose box held the point, and the
searches on free-form faces). Of the minima a face's projection gives, the
nearest is classified first, and the others not once one lies in the face.

What was measured is reported: `compare_step` gives `complete` and each
side's `points` (sampled) beside `samples` (measured) and `every_face`.
The import's report gives a body compared in part a `deviation_in_part`
{`measured`, `points`, `every_face`}, its text "(measured in part: n of m
points, every face)", and its trace each side's points measured, of those
sampled, and their time. The designs test (`f3d_design_body_checks`) takes
a body measured in part as measured where its row gives a `surface
deviation:` only when every face of both bodies had a point measured.
`Document::analysis` answers `compare_step` as text (`mitcad-cli`) or
pretty JSON.

Each side also reports where its time went. The import's report gives
each compared body a `deviation_sides` list (the replay's side, then the
file's: `max`, `measured`, `points`, `every_face`, `seconds`, `searched`,
`searched_seconds`, `free_form_seconds`, `classified_seconds`): the points
not found within the resolution at a vertex or by the quick search,
which went through every face and edge near them, the seconds of those
full searches and of the free-form faces' among them, and the seconds of
the questions whether a point lies in a face. Those questions go to each
face's polygon classifier, built once at its first question, which asks
the exact classifier only of points near the face's boundary; the exact
classifier for every question intersected a line through the point with
every edge's parameter curve, and took most of a body's comparison time.
The import's trace line of each body's deviation names the same figures.

A design row's `surface deviation at least: <mm>` (with a `surface
deviation:` it does not exceed) asks for the comparison's reading itself:
every stored body measured completely and the largest distance at least
this. The designs test's output notes each body's reading and each side's
points and time.

Code: `sample`, `face_grid`, `Direction`, `measure`, `SurfaceDistance`,
`FaceProjection::nearer` in `geometry/analysis/src/compare.cpp`
(`CompareOptions::most_points`, `resolution`); `deviation_in_part` and
`compare_body` in `core/import-replay/src/refs.rs`; `DeviationPart` in
`core/import-replay/src/report.rs`; `Deviation::searched`,
`searched_seconds`, `free_form_seconds`, `classified_seconds` and
`FaceProjection::inside`, `deviation_sides` and `DeviationSide`,
`f3d_design_body_checks` in `tools/cli/f3d-design-rows.cmake`. Tests:
`geometry.analysis` (`test_compare_cut_short`: a 1 mm2 boss top 0.05 mm
off on an otherwise equal block, found both ways with 60 of some 4000
points and with a two second limit on 600000;
`test_compare_where_the_time_goes`), `deviation_part_tests` in the
import-replay crate, `tools/cli/f3d-design-rows-test.cmake`.

## Cancelling long analyses

The analyses that check exact geometry across many bodies or many
positions run as model jobs ([Long live queries as model
jobs](core.md#long-live-queries-as-model-jobs)) and are bounded
so that a Cancel ends them quickly:

- **An assembly path of a body flush against its neighbours.** Its
  contacts (the bodies it touches at the start without overlap) are not
  halved for, and the search has a probe and a time limit after which it
  answers partially, with `stopped` ([Assembly paths](assemblies.md#assembly-paths)).
- **One distance measurement in a probe.** The distance between two
  bodies (`Kernel::measure_between`) stops inside its extrema on the job's
  cancel ([Minimum distance](#minimum-distance)), and the assembly path is
  then rejected as cancelled: a Cancel ends a running probe within a
  second.
- **Whole-design interference** answers with a `warning` over more than
  1000 pairs, and the application's Interference command runs as a model
  job ([Interference](#interference)).

Code: `core/model-leaves/src/assembly_path.rs` (`search`, `Probe::contact`,
`PathSettings::most_probes` and `time_limit`, `PathResult::stopped`),
`core/model-api/src/assembly_path.rs` (the contacts found at the first
probe, `max_probes`, `time_limit`, `stopped`). Tests: `core.model`
(`assembly_path_tests.rs`), `cli.assembly_path` (the flush bracket, the
probe limit), and the UI test `tools/ui-mcp-long-query-test.sh` (part 2:
the probe ends less than a second after the cancel).

## Planes from another component's origin

A construction plane's definition names origin datums (`"xy"`, `"y"`) of
its own component. `"origin_links"` names those of another component
instead: an `OccurrenceLink` per origin datum, keyed by its id, as
`datum_links` is keyed by a datum feature
([Geometry of other components](#geometry-of-other-components)). An origin
datum listed there is the linked component's (the root's, with no
`source`), moved into the plane's coordinates by the placements at the
plane's point of the timeline; one not listed stays the plane's own
component's. A plane at an angle about the root's Y axis from the root's
XY plane, made in a component placed through occurrence O1:

```json
{"cmd": "add_feature", "def": {"type": "construction_plane",
 "definition": {"type": "angle", "line": "y", "angle": "45 deg", "plane": "xy"},
 "origin_links": {"xy": {"target": "O1"}, "y": {"target": "O1"}}}}
```

A link of an origin datum the definition does not use is refused ("the
link of the origin XZ names nothing the plane uses"), and so is an id
that is no origin datum. The links follow reparenting and copies as
`datum_links` do, go to the replacement's component or are marked in
Replace Component ([Replace
Component](linked-designs.md#replace-component)), count as references for
the design policy, and make
the plane `fixed` where it is when its component is saved on its own
with the linked component outside. The `.f3d` import writes them for a
plane at an angle picked in the assembly about another component's
origin axis (the decoder's `_f3d_origin_component` of the axis, the
component whose origin it is), where the plane's own origin planes do
not give the file's stored plane: the first reading in the stored
plane's place is kept, the own origin planes before that component's,
so a plane that lies there without links takes none.

Code: `origin_links` of `ConstructionPlaneDef`
(`core/model/src/features/construction/plane.rs`), `Resolver::origin`
(`core/model/src/features/geom_ref.rs`), `origin_component`
(`core/f3d-design/src/build.rs`) and `foreign_origin`
(`core/import-replay/src/features.rs`). Tests:
`plane_origin_links_tests` (`core/model`) and
`foreign_origin_plane_5112_tests` (`core/import`).

## Mass property overrides

Measured mass properties (`core/model/src/document/mass_overrides.rs`,
`core/model-api/src/mass_overrides.rs`; the application's *Override Mass
Properties* in `app/COMMANDS.md`): a mass, and optionally a center of
mass and moments of inertia, that stand for what the geometry and the
materials give, for a body, a component's definition or one occurrence.

| Command | Fields | Result |
|---|---|---|
| `override_mass_properties` | the target: `body` (with `occurrence`, the body at that placement only), `component` (uid or name; not the root) or `occurrence` (a path by uids `O1/O4` or names `Arm:1`; with `component` it must place it); `mass` (> 0), `unit` (`kg`, the default, or `g`), `center` ([x, y, z] mm, optional), `inertia` (`ixx`, `iyy`, `izz`, and `ixy`, `ixz`, `iyz` (0 when left out), kg mm², optional) | `target` (the fields above with `name`), `stored` (`mass` in kg, `center`, `inertia`), `changed`; undo step `Override Mass Properties of <name>`, none when nothing changes; replaces the target's override |
| `restore_mass_properties` | the target, as above | `target`, `changed`; undo step `Restore Mass Properties of <name>`, none without an override |

| Query | Fields | Result |
|---|---|---|
| `mass_overrides` | | `overrides`: `[{"target", "stored"}]`, bodies first, then bodies at a placement, components and occurrences; with any, `inherited`: `[{"target", "stored", "from"}]`, what linked designs give targets without an override here (`from`: the linked component, `component` and `name`; `target.bodies` when it stands for some of the component's bodies only) |
| `check_mass_properties` | the values of `override_mass_properties`, each optional: `mass` with `unit`, `center`, `inertia`; no target | `problems`: `[{"field", "message"}]`, at most one for each of `mass`, `center` and `inertia` (`field`), with the words the command refuses it with; empty when the command would take the values. Nothing changes |

```json
{"query": "check_mass_properties", "mass": 0.75, "inertia": {"ixx": 1, "iyy": 1, "izz": 3}}
```

- **Coordinates.** `center` and `inertia` are in the target's own
  coordinates: the body's component's for a body, the component's for a
  component or an occurrence (the design's for the root's bodies). The
  inertia is about the center of mass along those axes, as the tensor's
  entries (the products are `-∫xy dm`, as `properties` writes `inertia`
  and URDF `ixy`). Placed, the center moves with the placement and the
  tensor turns (`L I Lᵀ`).
- **Checks.** Refused in words: a mass that is not a number greater than
  zero, a coordinate or a moment that is not finite, and moments no
  object has (a negative principal moment, or one larger than the other
  two together). A target the design does not have, the root component,
  a body not at the marker and an occurrence that does not place the
  body are refused too. `check_mass_properties` runs the same checks of
  the values without a target and without changing anything, for a dialog
  that checks them while they are typed.
- **What counts.** For a body at a placement, the outermost occurrence
  or component override on its path within what is measured (an
  occurrence's own before its definition's), which stands for its whole
  subtree once; else the body's at that placement, else the body's
  (`Document::applied_mass_override`). What is measured: the whole design
  counts every override; `components` count the component's own and
  those below it; `bodies` count only the body's own (a child keeps its
  values for separate inspection). A body asked for and in a component
  asked for counts as the component measures it.
- **Values not given.** Mass alone keeps the calculated center and
  scales the calculated central inertia with the mass. The calculated
  values are those of the covered bodies: their own (a material's or a
  body override's) when each has a mass, else their volumes at one
  density (a uniform distribution). Without volume there is no estimate:
  the center and the inertia not given are `unavailable`, never
  invented.
- **Linked designs.** The overrides of a linked design count here, at any
  depth (`core/model/src/document/linked_masses.rs`): its
  own and those that the designs it links give it. They stand for the
  body, component or occurrence here that the link made for theirs, and
  the linked component takes those of the one component its design
  stands for. An override of this design for the same target counts
  before them, and `restore_mass_properties` takes only that one away:
  the linked design's counts again, as it is now. They are never written
  into `mass_overrides` of this design. A design linked without its
  components (a library part, a part with options) has the override of a
  component inside it for the bodies that came in through that component:
  `target` is the linked component with these `bodies`. Given centers and
  moments lie where the linked design places them. An override of a
  component counts only where the whole component came in (`parts`), and
  one part of a library design of several parts takes only its bodies'.
  The link takes them at insert and with each changed file
  ([Materials of inserted
  components](linked-designs.md#materials-of-inserted-components)).
- **Copies without the link.** `paste_new`, `paste_components` and
  `insert_component` or a library insert with `link` false make components
  without a link. What a link gave them is written into `mass_overrides` as
  the copy's own, this design's own override of the same target first. The
  override of a component that came in flat is then the component's when
  the component holds no other bodies, else the body's when it stands for one;
  one of several of its bodies is left out, and `link_messages` says so.
  The same is done when the linked component is deleted and components of
  its design stay placed, shared by a `paste_new` of it.
- **`properties`.** A body with its own override has `mass`,
  `center_of_mass`, `inertia`, `principal_moments` and `principal_axes`
  from it (the last three left out when the inertia is unavailable), no
  `no_material`, `calculated` (`mass` when it has a material,
  `center_of_mass`, `inertia`) and `mass_override`: `target`, `stored`,
  `manual` (`mass`, `center`, `inertia`: what was given),
  `unavailable` and, when a linked design gives it, `inherited` (the
  linked `component` and its `name`). A body a component's or an occurrence's override stands
  for keeps its own values and has `covered_by`, the index in
  `overrides`: one entry per overridden placement with `target`,
  `stored`, `manual`, `unavailable`, `inherited`, `path` (by uids), `occurrence` (by
  names), `bodies` (how many it covers), `mass`, `center_of_mass` and
  `inertia` (design coordinates), `principal_moments`, `principal_axes`
  and `calculated` (when each covered body has a mass). Each body has
  `counted_mass`: what it adds to the total (a covering override's mass
  on its first body, 0 on the others). The `total` combines the bodies
  not covered that have a mass and the `overrides` (geometric `volume`
  and `area` stay the bodies'), with `overridden` (how many count),
  `no_material` only for bodies neither with a material nor covered,
  then also `known_mass` and `known_center_of_mass` (of what has a
  mass), and `unavailable` (`center`, `inertia`) with those left out.
  `components` entries have `path`, the stored `component_override`
  and `occurrence_override`, and `component_inherited` and
  `occurrence_inherited`, what a linked design gives the same targets.
- **`center_of_mass`.** The same resolution over every body: `bodies`
  counts covered placements too, `without_material` only those neither
  with a material nor covered, `overridden`, and `center_unavailable`
  (the center null) when an override's center could not be had.
- **Elsewhere.** Property Sets' computed `Mass` of a body (its own
  override) and of a component (its definition's, else its bodies' with
  the overrides below it, each once); the bill of materials' masses (a
  body's and a component definition's overrides; occurrences' own are
  not a part's mass); a drawing's `Mass` (the drawn component's, else
  those below it); URDF link inertials (a component's or an
  occurrence's once, in the link that holds its bodies). All of them
  count a linked design's as well.
- **Kept.** Saved with the design (`mass_overrides`, see
  `core/model/src/file/mod.rs`), undone and redone, untouched by edits of
  the geometry and the materials; an override goes with its body's
  feature, its component or its occurrence. Restore takes the current
  geometry and material. What the links took is saved beside it
  (`linked_masses`, by the linked component).

Tests: `mass_override_5822_tests` and
`physical_properties_tests::a_component_placed_twice_counts_once_per_occurrence`
(`core/model-tests/analysis`), the module tests of
`core/model/src/document/mass_overrides.rs` (checks, turned tensors,
estimates, the file form). A drawing's mass: `mass_override_6172_tests`
(`core/model-tests/drawing`); URDF links' inertials:
`urdf_mass_override_6172_tests` (`core/model-tests/files-formats`).
Linked designs: `linked_masses_8185_tests` (`core/model-tests/links`).

## Surface type analysis

Which kind of surface each face is: the faces of bodies, or
faces picked, colored by the type of their surface. It is an analysis
only: no body, feature or export changes. The kernel tells each face's
type (`Kernel::face_surface_types`, `geometry/src/surface_type.cpp`) in
seven classes:

| Class | Faces |
|---|---|
| `planar` | on a plane |
| `cylindrical` | on a cylinder |
| `conical` | on a cone |
| `spherical` | on a sphere |
| `toroidal` | on a torus |
| `spline` | on a B-spline or Bézier surface that is none of the above |
| `other` | on a surface of revolution, of extrusion, an offset surface or another kind |

A face stored as a B-spline or Bézier surface that lies within 1e-7 mm of
a plane, cylinder, cone, sphere or torus (the same recognition as the
canonical surfaces of Simplify, `geometry/src/canonical.cpp`) is in that
surface's class, and the class counts it among its `spline_faces` too.

It is kept in the document as an [analysis](#analyses) with
`"type": "surface_type"` (default name `SurfaceType1`, `SurfaceType2`,
…), on `bodies` and on `faces` of other bodies as the [surface quality
analyses](#surface-quality-analyses) are, with no settings of its own:

```json
{"type": "surface_type", "bodies": ["F2.b0"], "faces": [{"body": "F4.b0", "face": "F4:side"}]}
```

| Field | Value |
|---|---|
| `bodies` | body uids analysed whole (default none; always written) |
| `faces` | face references of other bodies (default none; written when there are any) |

Other fields are refused, in commands and in design files.
`add_analysis` and `edit_analysis` refuse neither a body nor a face, a
reference in `faces` that is no face, and a body or face that is not
there at the marker. The `analyses` query gives each its file form, or
`error` (why a body or face is not there, in words). A design turned by
Reorient keeps it as it is, and assembly moves rewrite its body uids and
face references as the surface quality analyses'.

| Query | Fields | Result |
|---|---|---|
| `surface_type_analysis` | `bodies` (all at the marker but a [reference wing](solid-features.md#wing-structure-ribs-and-spars) when empty and no `faces`), `faces`, `deviation` (mm; the 3MF export's 0.03 when left out), `triangles` (true; false: the numbers only) | `bodies`: [{`body`, `name`, `faces`, `area` (mm²), `classes`: [{`class`, `faces`, `spline_faces`, `area`, `share` (0 to 1)}, … all seven in the order above], `triangles`: {class: [[x, y, z, x, y, z, x, y, z], …], one list per class}}], and `faces`, `area` and `classes` of all of them |

Areas are the faces' exact areas (`Kernel::faces`), the triangles those
of the mesh Print Analysis makes (`Kernel::triangle_mesh_faces`). A body
is analysed where Print Analysis analyses it (its first shown occurrence,
else its first), so triangles are in design coordinates; a body picked by
its faces counts those faces only. A body that is gone, a face that is not
there or a body the kernel cannot type or mesh answers `{"error": ...}`;
an unknown field is refused. It runs as a model job and stops between
bodies when the job is cancelled. Results are kept by the body's shape,
its placement, the mesh tolerance and the faces named (the print cache),
so showing an analysis again computes nothing.

In the application: Inspect › Surface Type Analysis (app/COMMANDS.md
"Surface Type Analysis"); Measure titles a face or edge by the same types
(app/COMMANDS-3.md, "Measure's panel"). Code:
`core/model/src/document/surface_type_analysis.rs` (`SurfaceTypeAnalysis`,
`SurfaceClass`), `core/model-api/src/surface_types.rs`
(`SurfaceTypeOps`), `geometry/src/surface_type.cpp`. Tests:
`core/model-tests/analysis/src/surface_type_tests.rs`,
`geometry.surface_type`, the app.unit test
`app/tests/surface_type_analysis.cpp`, `cli.surface_type_reported` (a
reported pipe along two lines and a Blend Curve) and the UI tests
`tools/ui-surface-type-analysis-test.sh`.

## Interference of threaded joints

A tapped hole is bored at its thread's basic minor diameter, and a rod
with a cosmetic thread keeps its major diameter, so a screw in its hole
overlaps it by design, in the ring between the two diameters. One of the
two threads may be modelled: its teeth lie in the same ring. The
`interference` query recognises such threads and tells what of a pair's
overlap they make, what is left of it, and where two threads do not fit
each other. `"threads": false` leaves it out: the answer then has
the fields and values it had before.

```json
{"query": "interference"}
{"bodies": 2, "pairs": [{"a": "F1.b0", "b": "F3.b0", "names": ["Body1", "Body2"],
  "volume": 117.178, "excused_volume": 117.178, "remaining_volume": 0, "kind": "thread",
  "threads": [{"status": "matching",
    "external": {"side": "b", "body": "F3.b0", "name": "Thread1", "designation": "M10x1.5",
      "class": "6g", "text": "M10x1.5", "text_with_class": "M10x1.5 6g", "basis": "iso_metric",
      "major_diameter": 10, "pitch": 1.5, "starts": 1, "right_handed": true, "modeled": false},
    "internal": {"side": "a", "body": "F1.b0", "designation": "M10x1.5", "class": "6H", "…": "…"}}]}]}
```

| Field of a pair | Value |
|---|---|
| `volume` | the whole overlap, as without the recognition, mm³ |
| `excused_volume`, `remaining_volume` | what of it lies in the rings of matching threads, and what is left; they add up to `volume` |
| `kind` | `thread_mismatch` when two of its threads differ, else `solid` when more than `min_volume` is left, else `thread`: a threaded joint and no interference |
| `threads` | the pairs of threads that mate, each with its `external` and `internal` thread, its `status`, `differs` (`mismatching`) or `explanation` (`unsupported`); left out without any |
| `diagnostics` | in words, why threads of the two bodies could not be compared or taken off the overlap; left out without any |

- **Which threads mate.** An external and an internal thread, at least
  one of them cosmetic, whose axes are one line within 0.01 mm along the span they share and
  0.001 rad, either way along it, and whose threaded spans share some of
  it. Others are no joint: the pair is an ordinary interference. So is a
  pair of two modelled threads, whose overlap is their geometry's.
- **`matching`**: the same profile basis, major diameter, pitch, starts
  and hand, sizes within 0.001 mm. A taper `R` and a parallel `G` pipe
  thread match a parallel `Rp` of their size. The resolved thread counts, not its
  designation, so a custom thread matches a standard one of its size, and
  two custom threads of one name may differ. Tolerance classes are shown,
  never compared; fit, engagement and strength are not assessed. A
  modelled thread (`"modeled": true`) is compared by its size too: its
  clearance and its turn about the axis change nothing, and a mirrored
  copy counts with its original's hand.
- **`mismatching`**: `differs` names the parameters (`profile`,
  `major_diameter`, `pitch`, `starts`, `hand`). Nothing is excused for
  such threads.
- **`unsupported`**: a thread whose profile is not known, and a modelled
  thread whose own `diameters` leave more material than its size's basic
  profile (one of them more than 0.001 mm larger on an external thread,
  smaller on an internal one). Nothing is excused for them. A difference
  in size is still told as `mismatching` for the second.
- **What is excused.** The ring from the internal minor to the external
  major diameter over the range both threads cover (of a tapering pipe
  thread, from its cone's narrowest to its widest), and nothing else: a
  plain part of the rod, a hole's end past its thread, a fade and a rod's
  core in the hole's floor stay. The ring is taken off the overlap found,
  so what is excused is part of both bodies.
- **Cones at a thread's end** count with the thread, on either of the two:
  one that adjoins the end of its span on the same axis and opens away
  from it, a hole's countersink or a shaft's chamfer. All of a chamfer
  counts that the Thread feature itself made; of any other cone, whatever
  feature made it, the part within one pitch of where it meets the
  thread's face. A thread that ends before the cone does not reach it. On
  a modelled thread the cone counts only as far as the grooves run into
  it: not at all with `"ends": "flat"`, and less than a pitch where
  material stopped them. At the ends of a tapering thread no cone counts.
- **Copies of a thread.** A Thread feature's thread is on every copy of its
  face made after it that the `threads` query lists: a pattern's, a
  mirror's, a Move with Copy's and a Derive's, so on the mirrored component
  of a threaded part with no plane of symmetry too. A copy
  made before the thread has none: its overlap is an ordinary interference.
  A modelled thread counts on these copies too, which the `threads` query
  does not list: where each copy has it, with the moves of the body before,
  between and after the copies.
- **Scaled and joined bodies.** A modelled thread whose body was scaled after
  it is compared at the size the `threads` query lists for it there (M10x1.5
  in a body scaled by 2: M20x2.5; within 5 % its own size), at its place and
  length in the scaled body. One whose body was joined to another is on the
  joined body, with the moves and scales of each before and after the join.
  Its teeth are the ones that were cut, scaled: what of them reaches past the
  size it is compared at stays in the overlap. A Thread feature's and a
  tapped hole's cosmetic thread, and the threads of a linked body and of a part
  made with options, cosmetic and modelled, are found so too: a cosmetic one is as long as what
  the join left of its face, and one whose face the join took whole is none of
  the joined body's.
- **Bodies elsewhere.** A linked design's bodies keep their threads in the
  record of where they come from
  ([Linked designs](linked-designs.md#linked-faces-followed-on-a-reread)),
  so a linked part, nested or turned, answers as its copy. A part made
  with options answers for its row and values. A tapering thread is known
  there by its cone, which takes the place of the face it was cut from. A
  link saved before the record, or before it told of modelled threads,
  takes it when its unchanged file is next read. A design linked as its
  one component answers alike wherever its root places that component.
- **Scaled copies.** On a copy a pattern makes at another size (a Size per
  Step, a `scale`) a cosmetic thread has the size of its series that suits
  the copy, as the `threads` query lists it (M10x1.5 at 90 %: M9x1.25; a
  custom thread its own major diameter scaled, at its pitch), and is
  compared by that size. So have the copies of a linked body and of a part
  made with options. A copy of a scaled copy goes by the size the thread was
  given and both scales.
- **Copies of a linked body**, or of a part made with options, have its
  threads as the body has them, modelled and tapering ones and cones at
  their ends too: on a body of their own, on one the copy was joined to,
  and on a copy of a copy. Each is followed on the copy, so one cut shorter
  has what is left of its thread. A mirrored copy keeps the thread's hand.
  A copy that a Thread feature threads itself has that thread instead.
- **When it cannot tell**, nothing is excused and `diagnostics` says why:
  a thread that failed or whose face is gone (on a copy of a linked body
  too), a linked design whose threads are not known, a body placed scaled, a
  scaled copy that no size of the thread's series is small enough for (or a
  scaled body's thread), a thread that a scale left oval, a scaled body or
  copy linked before its record told the sizes its threads
  were given (until its file is next read), a modelled thread that a pattern made at
  another size or that cannot be measured, or an overlap that cannot be
  split reliably. What concerns a modelled thread is told only where the
  other body has a cosmetic one. Where only the grooves' way into a cone is
  not known, the rest is excused and the cone's part stays with a note.

The text answer lists the threaded joints after the interferences. The
`analysis_shape` request `interference` with `"threads": true` gives what
is left of the overlap where part of it is excused, else all of it.

Code: `core/model-api/src/thread_joints.rs` (the pair's fields),
`core/model/src/thread_mates.rs` (`mate`, `differing`: what two threads are
to each other and their ring), `core/model/src/document/cosmetic_threads.rs`
(`Document::mating_threads_on`, `LinkedThreads`),
`core/model/src/document/thread_ends.rs` (how far a thread reaches into a
cone; `Kernel::end_cones` and `Kernel::faces_along` read the body),
`core/model/src/document/threads.rs` (`Document::threads_listed`, the
`threads` query's), `Kernel::without_rings` and `analysis::without_rings`
(`geometry/analysis/src/interference.cpp`). Tests:
`cli.interference_cosmetic_threads` (a plate and a rod: matching, partly
threaded, chamfered, custom, differing, off the axis, blind, linked,
patterned, mirrored, copied at another size, joined and scaled, and failed), `cli.interference_modeled_threads` (one and two modelled threads,
their pitch, turn and own diameters, countersinks, chamfers and flat ends,
a cone past a partial thread, a long cone, a fade, copied, moved and linked
ones, copies of moved and of linked ones), `core/model-tests/analysis/src/thread_joints_6575_tests.rs` and
`thread_ends_6703_tests.rs`, `thread_joint_copies_6615_tests.rs` (copies of
a linked body), `thread_moved_copies_7036_tests.rs` (copies of a moved body),
`threads_in_scaled_bodies_7416_tests.rs` (scaled and joined bodies, linked
ones and cosmetic threads too),
`thread_joint_placed_7255_tests.rs` (a linked design's one component placed
away from its origin), the unit tests of the three model files, `geometry.analysis`
(`test_rings_taken_off_an_overlap`), and the panel's (`app/COMMANDS.md`,
"Interference: threaded joints and thread mismatches").

## Interference over a motion

The `interference` query with a `motion` checks bodies against each other
while a joint goes over its range, or a motion study over its steps. It
moves nothing in the design.

| With a motion | Fields | Result |
|---|---|---|
| `interference` | `motion`: `{"study": name}`, or `{"joint": uid or name, "motion": "rx" \| "ry" \| "rz" \| "tx" \| "ty" \| "tz" (default: its first free one), "occurrence": a flexible occurrence's path, "from", "to"}` (mm or radians, or expressions; default: the joint's limits); `clearance` (mm, default 0: collisions only); `steps` (1 to 10 000, at least 48 are used: how many equal steps the search begins with; it does not change what is found); `time_limit` (s, default none); and `bodies`, `name`, `threads` and `min_volume` as [without a motion](#interference) | `bodies` (count), `motion`, `clearance`, `clear`, `pairs`, `overlapping`, `accepted`, `touching`, `unchecked`, `least`, `checked`, `of`, `positions`, `stopped`, `check` (below) |

One position of such a motion, for a preview:

| Query | Fields | Result |
|---|---|---|
| `motion_pose` | `motion` as above, `at` (the joint's value in mm or radians, or the study's step) | `at`, `placements`: `path` (an occurrence, by ids) and `transform` (4×4, row by row) of each occurrence that the motion places elsewhere there than the design does |

```json
{"query": "interference", "motion": {"joint": "Hinge"}}
{"query": "interference", "motion": {"joint": "Rail", "from": 0, "to": "120 mm"}, "clearance": 0.5}
{"query": "interference", "motion": {"study": "Study1"}, "bodies": ["Arm", "Post"]}
```

- **The range.** A turn without limits goes a whole turn from where it is,
  or from the `start` (radians) in the motion of a kept check; `start` counts
  only where `from`, `to` and the limits are missing. A
  slide without limits needs `from` and `to`; with one of them missing the
  query is refused in words.
- **The motion** is a study's playback: motion links, constraints and
  flexible occurrences follow by the same code (`MotionPoser`). It goes
  through the contacts of contact sets, so that a collision behind one is
  found too.
- **The pairs.** Bodies as without a motion (none given: all). Two bodies
  that keep their places against each other over the whole motion are not a
  pair of it.

The answer:

| Field | Meaning |
|---|---|
| `motion` | `joint`, `joint_name`, `motion` and `occurrence`, `occurrence_name` where it moves in one; or `study`; and `from`, `to`, `unit` (`mm`, `rad` or `step`: the unit of every position below) |
| `clear` | true when no pair is in `pairs` or `overlapping`, everything was checked and the check ran to its end |
| `pairs` | the pairs that collide or come closer than `clearance`, worst first: collisions by their overlap, then clearances. Each has `a`, `b`, `names`, `occurrences`, `occurrence_names` as without a motion, `kind` (`collides` or `close`), `first` (the first position), `ranges` (`from`, `to` each), `at` (the worst position), and there `volume` (mm³) and `center`, or `distance` (mm) and `points` (the nearest two). A collision of a pair that overlapped from the start has `volume_at_start` too |
| `overlapping` | the pairs that overlap where the motion starts and whose overlap does not grow: `volume`, `at`, `center` |
| `accepted` | the pairs whose overlap the design [accepts](#accepted-overlaps) wherever the motion brings it, with the fields they would have in `pairs` or `overlapping`, and `state` (`accepted`), `depth` (the greatest) and `accepted`; only when there are any |
| `touching` | how many pairs touch where the motion starts and do not run into each other |
| `unchecked` | what could not be decided: `from`, `to`, `message` and `reason`: `motion` (the assembly cannot be placed there) or `close` (the pair, with its fields, is so close there that a contact cannot be ruled out) |
| `least` | the least clearance of all with its pair, `distance`, `at` and `points`; only when no pair is listed |
| `checked`, `of`, `positions` | the pairs checked of all there are; the positions of the motion that were placed |
| `stopped` | left out unless the check was halted; then `reason` (`cancelled` or `time`), `checked`, `message`: what was found until then stays in the answer |
| `check` | the check as a definition for `add_analysis`, with the state it was run on |

- **Nothing is passed over silently.** Between two positions the clearance
  changes at most by the way the pair's points move against each other, for a
  turn and a slide at once too. A span whose clearances add up to that way
  has no contact in it; any other is halved until it is ruled out. A face
  that only slides along itself (a pin in its hole, a carriage on its rail)
  is ruled out by its surface. A span that stays undecided is in `unchecked`,
  and the answer is not `clear`. [`assembly_path`](assemblies.md#assembly-paths)
  rules out, halves and refines with the same functions.
- **Contacts from the start** are no collisions as long as the overlap does
  not grow. Threads that mate are left out as [without a
  motion](#interference-of-threaded-joints).
- **Exactness.** The first contact and the ends of a range are found to
  0.0001 mm of movement. An overlap no thicker than 0.000 01 mm over the
  smaller body's faces is a touch.
- **Speed.** Pairs whose boxes stay apart over the whole motion are left out
  first; the others are measured beside each other on the processors. Two
  bodies that touch at the start and only slide on each other from there to
  the end (a pin that turns in its hole) are measured at the start alone. The
  query runs as a [model job](core.md#long-live-queries-as-model-jobs) with
  progress; its cancel answers with what was found so far.

`analysis_shape` with `"shape": "interference"` takes `motion` and `at` too
and gives the overlap of the two bodies at that position.

**Kept in the document.** `add_analysis` takes `motion` (the joint by its
uid), `clearance` and `checked` beside `bodies` and `threads` of a [kept
check](#kept-interference-checks); the query's `check` is
such a definition, ready to be kept (one kept without `checked` has no
`changed`, below). The `interference` query by `name` runs
it over its motion again. `checked` holds the state of the design it was run
on, and the `analyses` query then has `changed`: whether the bodies, the
components' places and whether they are grounded, the
motion or what moves with it differ from that state. Moving the checked
joint itself is no change, nor is saving the design and opening it again; a
design opened and not recomputed yet says `false`. For a check in one flexible `occurrence` it is
the joint in that occurrence that is no change; moving it in its own component, which moves
the component's other occurrences, is one. A check whose joint or study
is gone has its `error` in words.
A check over a whole turn without limits is kept
with where the turn began, `start` in its `motion` (the query's `check` has
it, `add_analysis` and `edit_analysis` write it where it is missing), so it
goes over the same range again wherever the joint is driven.
Making an occurrence flexible or rigid is a change, and so is moving a free
part or a free joint of a flexible occurrence that the check does not move
itself. Moved by a drag, the checked joint is no change either, when the
parts it moves are held to something grounded or to the design's own
geometry.

```json
{"cmd": "add_analysis", "def": {"type": "interference", "motion": {"joint": "F9", "motion": "rz"}, "clearance": 0.5}}
```

Code: `core/model-leaves/src/motion_search.rs` (the search, without a
kernel), `core/model/src/document/checked_motion.rs` (`MotionPoser`, the
ranges, the state), `core/model/src/document/analyses.rs`
(`InterferenceAnalysis`), `core/model-api/src/interference_motion.rs` (the
query on the kernel). Tests: `core/model-leaves/src/motion_search_tests.rs`
(motions whose contacts are known), `core/model-tests/joints/src/interference_motion_7238_tests.rs`
(on the model), `cli.interference_motion`, `cli.interference_motion_reopened`
and `cli.interference_motion_100` (`tools/cli/ctests/interference-motion.cmake`:
the kernel's shapes, and 100 bodies with one swinging arm). In the
application: [command note](../../../../app/command-notes/interference-motion.md).

## Tolerance stack

Does it still go together when every dimension is off within its
tolerance? A tolerance stack is a chain of dimensions in one direction,
each of which opens a gap or closes it, and the gap they leave: in the
worst case, by statistics and by a simulation of random assemblies. It is
kept as an analysis of `"type": "tolerance_stack"`
([Analyses](#analyses)), changes no body, is never shown in the view, and
is calculated by the `tolerance_stack` query. Stacks in two or three
directions (turning parts, slanted chains) are not calculated.

```json
{"cmd": "add_analysis", "name": "End play", "def": {
  "type": "tolerance_stack",
  "gap": {"a": {"body": "F8.b0", "face": "F8:end"}, "b": {"body": "F2.b0", "face": "F2:end"}},
  "rows": [
    {"name": "Housing", "sign": "opens", "from": {"type": "dimension", "parameter": "depth"},
     "tolerance": {"type": "symmetric", "value": "0.15"}},
    {"name": "Bearing", "sign": "closes", "from": {"type": "value", "value": "15"},
     "tolerance": {"type": "deviations", "upper": "0", "lower": "-0.12"}},
    {"name": "Ring", "sign": "closes", "from": {"type": "annotation", "annotation": "Distance1"}}],
  "general": {"type": "iso2768", "class": "m"},
  "least": "0.05", "largest": "0.6"}}
```

| Field | Value |
|---|---|
| `direction`, `occurrence` | a plane's normal or a line's direction, as a draft analysis' `pull`; left out: between the gap's two picks, else between the first and the last pick of the rows (the normal of a planar one) |
| `gap` | `a` and `b`, the gap's two sides in the model: picks as `measure` takes them (a face, edge or vertex of a body, or a datum) |
| `rows` | the chain, 1 to 200 rows |
| `general` | the tolerance of the rows that have none: `{"type": "iso2768", "class": "f"\|"m"\|"c"\|"v"}` or `{"type": "value", "value": "0.1"}` |
| `least`, `largest` | the gap allowed, either or both |
| `cpk` | the process capability, over 0 up to 10, default 1 |
| `tries` | the simulation's random assemblies, 1000 to 1000000, default 100000 |

A row has a `sign` (`opens` or `closes`), a `name` (what it is picked from
when left out), a `distribution` for the simulation (`normal`, the default,
or `even`), a `tolerance` of its own and a `from`:

| `from` | Fields | Nominal value |
|---|---|---|
| `annotation` | `annotation` (its name) | the length the annotation shows, and its tolerance unless the row has one |
| `dimension` | `parameter` | a sketch's dimension or a feature's value, by its parameter |
| `measured` | `a`, `b` (picks) | their distance along the direction |
| `value` | `value` | typed |
| `coating` | `thickness`, `times` (1 or 2) | typed; with 2 the same thickness on both sides, off by the same amount |

| `tolerance` | Fields |
|---|---|
| `symmetric` | `value` |
| `deviations` | `upper`, `lower`, signed |
| `fit` | `code`, ISO 286 (`H7`, `g6`) at the row's nominal value; of a radius, half its diameter's |

- Values, tolerances and limits are expressions of the design's parameters;
  a bare number is in the design's length unit. A rename rewrites them, and
  a parameter or table they use is not deleted.
- A row picked from an annotation or a dimension follows its rename. When it
  is deleted the row gets `"gone": true` and stays broken until it is picked
  again; a later one of the same name does not take its place. Undo brings
  both back.
- `add_analysis` and `edit_analysis` refuse a row whose pick is gone, an
  expression that gives no length and a least gap over the largest.

**The query** `tolerance_stack` takes a kept stack's `name` or a `def`.

| Answer | |
|---|---|
| `calculated`, `error` | whether the gap was calculated, or why not |
| `rows` | each row's `row`, `name`, `sign`, `times`, `distribution`, `nominal`, `upper`, `lower`, `tolerance_from` (`row`, `annotation`, `general` or null), `arrow` (two points, the way it counts: where a measured row is, the others end to end from the gap's first side, or from its second when the first row opens the gap); or its `error`, with `broken` when its pick is gone |
| `without_tolerance` | the rows that lack a tolerance |
| `direction`, `direction_from` | the unit direction or null; `picked`, `picks` or `none` |
| `nominal` | the gap of the nominal values |
| `gap`, `gap_arrow` | with a `gap`: `measured` (less than 0 where two faces have passed each other), `difference` (the rows' gap less the measured one), `adds_up` (within 0.001 mm) |
| `target` | `least`, `largest` in mm, or null |
| `worst_case`, `statistical`, `simulated` | each `minimum`, `maximum`, `passed` (null without a target), `under` and `over`: how much it misses the target |
| `matters_most` | each row's share of the worst case and of the variance, 0 to 1, the largest first |
| `shown_for` | in a design with options: the `configuration`'s row (null between rows) and the `options` it was calculated for |

- A row that does not run along the direction is refused in words: a face
  or an edge that slants, an annotation or a sketch's dimension that
  measures another way, an extrusion's distance along another direction.
  `direction_unknown` marks a dimension whose direction MitCad does not
  know (a value of another feature, a component placed several times).
- A row without a tolerance and without a general one leaves the stack
  uncalculated.
- A chain that does not add up to the measured gap is calculated, and its
  `passed` is false by every method.
- *Worst case*: every row at the end that makes the gap least, or largest;
  unequal deviations as they are.
- *Statistical*: root sum of squares about the middle of each tolerance. A
  row's standard deviation is half its tolerance over 3 `cpk`; the range is
  the `mean` ± 3 standard deviations (`deviation`), 99.73 % of the
  assemblies; `outside` is the share outside the target. It assumes
  independent dimensions and centered processes (`assumes`).
- *Simulated*: `tries` random assemblies from a fixed `seed`, so that the
  same stack gives the same numbers; the range holds 99.73 % of them,
  `least_seen` and `largest_seen` are the extremes, `outside` the counted
  share.

Code: `core/model-base/src/tolerance_stack.rs` (the calculation, a pure
function), `core/model-base/src/iso2768.rs`,
`core/model/src/document/tolerance_stack.rs` (the definition),
`core/model-api/src/tolerance_stack.rs` (the query). Tests: those files'
own, `core/model-tests/analysis/src/tolerance_stack_tests.rs`,
`cli.tolerance_stack` and the panel's
(`app/command-notes/tolerance-stack.md`).

## Manufacturing check

Whether each component can be made by its **Manufacturing Method**
([Properties](parameters.md#properties), `Bill of Materials /
Manufacturing Method`), and what to change where it cannot
(`core/model-api/src/manufacturing_check.rs` and its folder; the measuring
in `core/model-leaves/src/manufacturing/`).

```json
{"query": "manufacturing_check", "bodies": ["F3.b0"], "limits": {"hole_to_bend": 5}}
```

| Field | Meaning |
|---|---|
| `bodies` | The bodies whose components to check, by uid; left out or empty: every visible solid body. A component is checked once however often it is placed, with only its bodies of the list. |
| `method` | Checks every component as if it were made so (`Sheet Metal`, `Milling`, `3D Printing`, `Injection Molding`, …); the design keeps its methods. |
| `limits` | The caller's own limits by their keys (below), in place of what the design or the defaults give: mm, degrees, a ratio or a whole number. |
| `pull`, `occurrence`, `flip` | A mold's pull direction, as [Draft analysis](#draft-analysis) takes it; without it the component's X, Y or Z axis with the fewest undercuts, which a note says. |
| `project` | A project's folder, for its tool libraries. |
| `name` | A kept check by its name, in place of `bodies`, `limits` and the pull. |
| `check` | `false`: the components with their methods and limits and what is known of those that did not change; nothing is worked out, the others are `waiting`. |

The answer: `problems` and `warnings` (their numbers over all components),
`components` (those with the most problems first, then warnings) and
`left_out` (`component` or `body`, `name` and `why`: `purchased`, also for
a reference component, or `not_solid`). While a listed body or the pull is
not there at the marker the answer is `{"error": …}`, in words. A
component has:

| Field | Meaning |
|---|---|
| `component`, `name`, `bodies` | Which one, and its bodies checked. |
| `method`, `method_from`, `method_text` | The method; `query`, `chosen` (its property), `automatic` or `none`; and as the interface shows it (`Milling (automatic)`). |
| `status` | `findings`, `no_problems`, `choose_method` (none is worked out), `not_checked` (there is no check for the method), `waiting`, or `failed` with `error`. |
| `limits` | Each limit of the method: `key`, `label`, `unit` (`length`, `angle`, `number`, `count`), `value` (null: not checked), `source`, `from` (the rules', printer's or machine's name), and what it is without the caller's own: `default`, `default_source`. |
| `findings` | What is wrong, each with `kind`, `title`, `level`, `message`, `advice`, `measured`, `needed`, `measure` (what the two are: `length`, `angle`, `area`, `count`), `body`, `places` (faces by their [topological names](core.md#references-to-geometry), or the body) and the box round the place in the design, `min` and `max`. |
| `problems`, `warnings`, `notes` | Their numbers, and what else is worth saying in words. |
| `pull` | A molded component's `direction` and `from` (`given`, `automatic`). |
| `unchanged` | True when nothing it depends on changed since it was checked last: the answer is the kept one. |

`level` is `problem` (it cannot be made so), `warning` (costly or risky)
or `info` (a fact). The kinds:

| Method | Kinds |
|---|---|
| Sheet Metal | `no_flat_pattern`, `hole_to_bend`, `hole_to_edge`, `web`, `small_hole`, `narrow_slot`, `blank`, `long_bend`, `bend_radius` (warning), `short_flange`, `no_relief`, `bend_collision`; a board or a laser cut sheet has those of the blank only |
| Milling | `unreachable`, `setups` (info, a warning over the limit), `sharp_corner`, `tight_corner`, `deep_hole` (warning), `narrow_flat_hole`, `thin_wall` (warning), `machine_travel` |
| 3D Printing | `overhang` (warning), `thin_wall`, `narrow_gap`, `build_volume` as [`design_review`](app-and-agents.md#design-review) answers them, `small_hole`, `narrow_slot`, `small_contact` (warning) |
| Injection Molding | `undercut`, `low_draft` (warning), `thin_wall`, `thick_wall` (warning), `sink_mark` (warning) |

A `thin_wall`'s and a `narrow_slot`'s `measured` is the wall's or slot's
own, measured on the exact faces: the same number as `print_thickness`
gives ([Print analysis](printing.md#print-analysis)).

**Limits** and where they come from (`source`: `given`, `sheet_rules`,
`plastic_rule`, `printer`, `nozzle`, `parameter`, `tool_libraries`,
`machine`, `material` or `default`):

| Method | Key | Without the caller's own |
|---|---|---|
| Sheet Metal | `hole_to_bend`, `hole_to_edge`, `smallest_hole`, `smallest_web` | the body's Sheet Rules ([Limits for the Manufacturing Check](sheet-metal.md#limits-for-the-manufacturing-check)), else 2, 1.5, 1 and 1 thicknesses |
| | `bend_radius` | the rules' bend radius |
| | `blank_width`, `blank_length`, `longest_bend` | the rules', else not checked |
| | `flange_ratio` | 2.5: a flange is at least so many thicknesses and the bend's setback high |
| Milling | `smallest_cutter`, `depth_to_diameter` | the end mills of the setup's machine, else of the tool libraries, each to its own reach; else 3 mm and 4 |
| | `hole_depth_ratio`, `setups` | 10, 3 |
| | `milled_wall` | 0.8 mm for a metal, 1.5 mm for plastics and wood |
| 3D Printing | `nozzle`, `overhang_angle` | the printer's nozzle, else 0.4 mm; 45 degrees from vertical |
| | `printed_wall`, `printed_hole`, `printed_gap` | from the nozzle; the gap as [`print_min_gap`](printing.md)'s |
| | `bed_height_ratio` | 8: a body is at most so many times as high as its contact with the bed is wide |
| Injection Molding | `smallest_draft`, `smallest_wall`, `largest_wall`, `nominal_wall` | the component's Plastic Rule, else the design's own, else 1 degree, 0.8 mm, 4 mm and the part's usual wall as measured |
| | `sink_ratio` | 1.5 times the walls round it |

A body in CNC setups is checked with those setups' directions and machine
only. A wrong key or value is refused in words.

**Kept in the document** as an analysis (`add_analysis`, `edit_analysis`)
of type `manufacturing` with `bodies`, `limits`, `pull`, `occurrence` and
`flip`, each as above and each optional:

```json
{"cmd": "add_analysis", "def": {"type": "manufacturing", "bodies": ["F3.b0"], "limits": {"hole_to_bend": 5}}}
```

As an [interference check](#kept-interference-checks) it
is not drawn, so `visible` cannot be set; the query with its `name` gives
the results of the design as it is now.

In the live server the query is a
[model job](core.md#long-live-queries-as-model-jobs) with its progress and
Cancel, unless `check` is `false`. The findings of a component are kept by
all they depend on (its bodies, limits, method and what they come from),
so that a component that did not change is not worked out again. A Cancel
also stops the kernel inside its operations (`Kernel::interruptible`), and
nothing of the component it stopped in is kept.

Tests: `core/model-tests/analysis/src/manufacturing_check_7292_tests.rs`
(mock kernel), `core/model-leaves/src/manufacturing/tests.rs`,
`cli.manufacturing_check_sheet`, `_milling`, `_printing` and `_molding`
with the real kernel, each also with 200 holes (`…_holes`), and
`app.manufacturing_check_cancel`.

## Accepted overlaps

Some bodies overlap because they are meant to: a pin pressed into its hole,
a seal squeezed in its groove. Such an overlap is accepted by a command and
kept with the design. Every [interference](#interference) check, kept or
not, then lists it apart from the overlaps that are faults, and tells it
again when it gets worse.

| Command | Fields | Result |
|---|---|---|
| `accept_overlap` | `pairs`: `a` and `b` of each, a body as the `interference` query takes it (a uid or `{"body", "occurrence"}`); `note` (why it is meant; may be `""`, but an agent must give one); `every` (default false: the two placements given; true: every placement of both bodies); `volume_limit` (percent, default 10), `depth_limit` (mm, default 0.01); `threads` (default true, as the query's) | `accepted`: each overlap accepted, `id`, `names`, `note`, `volume`, `depth`, `volume_limit`, `depth_limit`, `every`; undo step `Accept Overlap` / `Accept 3 Overlaps` |
| `edit_accepted_overlap` | `id`, and any of `note`, `volume_limit`, `depth_limit`; the rest stays | `accepted`, as above; undo step `Edit Accepted Overlap`, none when nothing changes |
| `remove_accepted_overlap` | `ids` | none; undo step `Stop Accepting Overlap` / `Stop Accepting 3 Overlaps` |

```json
{"cmd": "accept_overlap", "pairs": [{"a": "F2.b0", "b": "F4.b0"}], "note": "H7/p6 press fit"}
{"accepted": [{"id": 1, "names": ["Plate", "Pin"], "note": "H7/p6 press fit",
  "volume": 3.141, "depth": 0.02, "volume_limit": 10, "depth_limit": 0.01, "every": false}]}

{"query": "interference"}
{"bodies": 2, "pairs": [], "accepted": [{"a": "F2.b0", "b": "F4.b0", "names": ["Plate", "Pin"],
  "volume": 3.141, "excused_volume": 0, "remaining_volume": 3.141, "kind": "solid",
  "state": "accepted", "depth": 0.02,
  "accepted": {"id": 1, "note": "H7/p6 press fit", "volume": 3.141, "depth": 0.02,
    "volume_limit": 10, "depth_limit": 0.01, "every": false}}]}
```

- **What is accepted** is the overlap of the moment the command runs, which
  measures it: its volume, its greatest depth and its place. What matching
  threads share by design is taken off first
  ([Interference of threaded
  joints](#interference-of-threaded-joints)), so only the rest is
  accepted; with `"threads": false` the whole overlap is. Bodies that do
  not overlap, that overlap only where their threads mate, or whose overlap
  could not be computed are refused.
- **The depth** is the greatest distance from a point of one body's surface
  inside the other to the other's surface: a pin 0.04 mm wider than its
  hole goes 0.02 mm deep.
- **The place** is the box of each separate piece of the overlap, in the
  coordinates of each of the two bodies.
- **An accepted overlap has grown** when its volume is more than
  `volume_limit` percent larger than accepted, its depth more than
  `depth_limit` mm deeper, or when it is at another place: the middle of
  one of its pieces is outside every piece accepted, whatever the limits
  (a deeper overlap that still covers the middle of the piece accepted may
  have its own up to `depth_limit` outside it). A smaller overlap
  stays accepted. A pair that has grown is back in `pairs`, with `grown`:
  `in` (`volume`, `depth`, `place`: what is past the limits), `depth` (now)
  and `accepted` (what was accepted). Accepting it again takes the overlap
  it has now, under the same `id`.
- **By placement.** Without `every` the two bodies are meant where the
  given occurrences place them, and the overlap must stay at its place on
  both. With `every` all placements of both count, also those added later,
  each with the same limits; the overlaps of all the placements given are
  accepted together (the largest volume and depth, every place), and each
  overlap must be at an accepted place on one of the two bodies: a dowel
  pin overlaps at the same place of the pin in every hole of the plate, a
  seal that slides in its bore at the same place of the seal. A body placed
  more than once needs its occurrence without `every`. Accepting for every
  placement replaces what was accepted for single placements of the two.
- **The bodies** are kept by their ids. A new name, a moved component and
  added features change nothing; Body Transfer, moving, copying and
  replacing components take the overlaps along as they do a kept check's
  bodies. A copy of a component with both bodies has the overlap too.
- **A linked design's own** accepted overlaps hold in the design that links
  it, at each of its placements, with `from` (the linked component's name)
  in place of `id`: they are changed in their own design. They are taken
  whenever the linked design is read, and kept with the link. This design's
  own come first, and an overlap that any of them accepts is accepted.

The query's `accepted` lists the overlaps accepted in the check, each with
the pair's fields and `state`:

| `state` | The two bodies |
|---|---|
| `accepted` | overlap, within the limits; `depth` is the depth now |
| `gone` | overlap no longer |
| `threads` | overlap only where their threads mate; the pair is in `pairs` as a threaded joint |
| `uncomputed` | are among the pairs that could not be computed, so are not accepted |
| `broken` | a body is not in the design at the timeline marker, or not placed where it was; it has the name it had |

A check without `bodies` lists all of them; one of chosen bodies those
whose two bodies are both checked. `accepted` is there only when there is
something to list: a design that accepts none is answered, and written, as
before. A pair whose depth or place could not be measured stays in `pairs`,
with that in its `diagnostics`.

[Over a motion](#interference-over-a-motion) a pair is compared at every
position at which its overlap was measured, the largest first. It is
accepted when it is within the limits at all of them, and is then neither in
`pairs` nor in `overlapping`, nor does it keep the motion from being
`clear`. Else it stays there with `grown`, whose `at` is a position where it
is past the limits. A seal that slides in its bore moves along one of the
two bodies: accept it with `every`. The overlaps that are gone or broken are
told by a check without a motion.

Design file: `accepted_overlaps`, and `overlaps` in a component's `link`.
The version comparison lists the ones added, deleted and changed.

Code: `core/model-leaves/src/overlap_extent.rs` (`OverlapExtent::growth`,
`deepest`), `core/model/src/document/accepted_overlaps.rs`
(`AcceptedOverlap`, `resolved_overlaps`),
`core/model-api/src/accepted_overlaps.rs` (the commands, `judge`,
`Judgement`), `core/mcp/src/accepted_overlaps.rs` (the note an agent must
give), `Kernel::distances_from_both`. Tests:
`core/model-tests/analysis/src/accepted_overlaps_7242_tests.rs`, over a
motion `core/model-tests/joints/src/interference_motion_7238_tests.rs` and
`cli.interference_motion`, `cli.accepted_overlaps`, the app.unit test
`accepted_overlaps` and the UI test `tools/ui-accepted-overlaps-test.sh`.

## Silhouette Curve from a draft analysis

`draft_silhouette` tells which [`silhouette_curve`](sketch-3d.md#silhouette_curve)
the bodies and the pull of a [draft analysis](#draft-analysis) start. The
analysis colors triangles; the curve is computed on the exact faces, so the
analysis' `angle` and `refinement` have no part in it. The query changes
nothing and reads no mesh.

| Query | Fields | Result |
|---|---|---|
| `draft_silhouette` | `bodies` (at least one), `pull`, `occurrence`, `flip`, as a draft analysis has them | `left_out`: the bodies that are no solids, such as mesh bodies, and either `component` and `definition`, or `reason` |

```json
{"query": "draft_silhouette", "bodies": ["F2.b0", "F4.b0"], "flip": true}
{"component": "C0", "left_out": ["F4.b0"],
 "definition": {"type": "silhouette_curve", "bodies": ["F2.b0"], "direction": "z", "flip": true}}
```

- **`definition`** is a feature of `component`, the bodies' own: activate it
  before `add_feature`. It has no `angle`, so it is the silhouette; an
  `angle` in it is measured along the pull, as the analysis measures it.
- **The direction is the analysis' pull**, brought from design coordinates
  into the component through the occurrence that the analysis reads the bodies
  at. `flip` is worked out from the two directions, not copied: a planar
  face pulls along its outward normal in the analysis and points into its
  material in the curve.
- **What names it:** the pull's own reference when that is geometry of the
  component, and the curve then follows it; else the component's origin
  axis along the pull (`"z"` for a body of the root and no `pull`), which
  does not follow a pull reference in another component or a later turn of the
  occurrence. A fixed vector is never written.
- **`reason`**, when no curve starts: `no_solid` (no analyzed body is a
  solid), `several_components` (the solids are in more than one component),
  `no_direction` (the pull is not along the component's own reference or one
  of its origin axes, within 1e-9: a component turned by 30 degrees and a pull
  along the design's Z).
- A body or a pull reference that is gone answers `{"error": ...}`, as
  `draft_analysis` does.

In the application: *Open Silhouette Curve after OK* in the panel of Draft
Analysis (app/command-notes/draft-silhouette.md). Code:
`core/model/src/document/draft_silhouette.rs`
(`Document::draft_silhouette`), `core/model-api/src/draft_silhouette.rs`.
Tests: `core/model-tests/analysis/src/draft_silhouette_8108_tests.rs`.
