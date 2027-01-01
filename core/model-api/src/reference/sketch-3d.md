# 3D sketches and curves

The model API reference of 3D sketches, curves on faces, projected curves and curve features. [README.md](README.md) lists every topic file.

A 3D sketch is the feature type `spatial_sketch`, edited with the
[3D sketch commands](#3d-sketch-commands) (`sketch3d.*`) and read with the
[`sketch3d` query](#sketch3d). The curve features (`intersection_curve`,
`helix_curve`, `equation_curve`, `curve_on_face`, `offset_curve`,
`composite_curve`, `curve_through_points`, `isoparametric_curve`,
`silhouette_curve`) each make one 3D curve without a body ([Curve features](#curve-features)); the
[`feature_curves` query](#feature_curves) lists their curves.

## Feature definitions

### spatial_sketch

A 3D sketch holds points with three coordinates and lines, arcs, circles,
splines, ellipses and texts through them, in a frame that follows its
support. Its own commands (`sketch3d.*`) and query (`sketch3d`) edit and
read it: the planar `sketch.*` commands and the `sketch` query refuse a 3D
sketch (`3DSketch1 (F2) is a 3D sketch: the sketch3d.* commands edit it`),
and the `sketch3d` commands and query refuse a planar one. The model side
is `core/sketch/src/spatial.rs` (definition, solver adapter, output),
`spatial_edit.rs` (its edits) and
`core/model/src/document/spatial_sketches.rs`; `docs/architecture.md`, "3D
sketches", says how they fit together.

The definition (`add_feature`, `edit_feature`, the design file) is written
flat, ids with each item; the stored positions, normals and radii are where
the last solve left them and where the next one starts:

```json
{"type": "spatial_sketch", "support": "xy",
 "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [40, 0, 0]}],
 "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}],
 "constraints": [{"id": "k1", "type": "attach", "point": "p1", "source": "origin"},
                 {"id": "k2", "type": "align", "line": "c3", "axis": "x", "sense": "positive"}],
 "dimensions": [{"id": "k3", "type": "length", "line": "c3", "value": "d1"}]}
```

#### Support, frame and values of a 3D sketch

- `support`: `xy` (default), `xz`, `yz`, a construction plane (`"F5"`) or a
  planar face `{"face", "body"}` of the active component. The edit that
  places the sketch on a face (`sketch3d.create` with a face `support`, an
  edit of its definition whose `support` is another face, a 3D sketch
  added or pasted on a face) stores the face's frame in the support,
  `"support": {"face": …, "body": …, "placed": {…}}`, in the same undo
  step, and later evaluations carry it onto the face as a planar face
  sketch's plane is carried ([A face sketch on a tilted
  face](core.md#a-face-sketch-on-a-tilted-face)), so
  its points and curves stay on the same side of a face whose tilt changes
  side. The frame stored is the support's, before the 3D sketch's own
  frame and its placement on the support, which apply on the carried
  frame. A support without `placed` keeps the default rule, opened or
  edited, so nothing moves in it. Reorient Design turns the placed frame as
  a planar sketch's. A planar face sketch converted to 3D keeps its plane
  as the support, with its placed frame or without one, and converted back
  keeps it the same way.
- `frame` (optional): the sketch's own frame on its support, as a planar
  sketch's (a converted sketch keeps the planar sketch's; its normal is the
  3D sketch's local +Z).
- Points are local coordinates `[x, y, z]` in millimetres: `x` and `y`
  along the support's axes, `z` along its normal. Lengths, radii and arc
  lengths are millimetres; values follow [Values](core.md#values) (a
  number, a parameter's name or an expression). The `sketch3d` query gives
  each point also as `position` in the component's coordinates and the
  frame as `origin`, `x_axis`, `y_axis` and `normal`.
- Ids: points, curves and texts share one numbering (`p1`, `c3`, `t5`),
  relations, dimensions and patterns another (`k2`), as in a planar
  sketch.

#### Curves, relations and dimensions of a 3D sketch

- Curves: `line` (`start`, `end`), `arc` (`center`, `start`, `end`,
  `normal`, `plane` {`axis`, `sense`} for a plane-bound one), `circle`
  (`center`, `radius`, `normal`, `plane`), `spline` (`degree`, `control`,
  `weights`, `knots`), `fitted_spline` (`points`, `closed`, `ends`,
  `tangents`: the end tangents C'(t) [start, end] the last solve left at a
  free or tangent end, null at another; the next solve starts from them, so
  a dragged handle stays), `ellipse` and `elliptical_arc` (plane-bound,
  [Shapes on a frame plane](#shapes-on-a-frame-plane); `frame` in place of
  `normal` on a rotated plane) and `reference` (a
  [reference curve](#linked-references-of-3d-sketches)); each with
  `construction` when it is one.
- Relations as [`sketch3d.add_constraint`](#relations-and-dimensions-of-3d-sketches)
  takes them, with `id` (and a Fix's `at`, a tangency's `sense`); the shapes'
  `in_plane`, `in_frame`, `plane_bound` and `frame_bound` relations; a
  converted sketch's `in_plane` and `in_plane_fixed`.
- Dimensions as `sketch3d.add_dimension` takes them, with `id` and, when
  driving, `value` (the parameter's name); a driven one with `reference`
  (its reference parameter's name).
- `patterns`: the sketch's [mirrors and patterns](#mirrors-and-patterns-in-a-3d-sketch)
  (`{"id": "k9", "type": "rectangular_pattern", "directions": [...],
  "originals": ["c1"], "copies": [...]}`), left out when there are none.
- `texts`: the sketch's texts ([Shapes on a frame plane](#shapes-on-a-frame-plane)).
- `planar`: what a sketch converted from a planar one keeps in the plane
  ([Planar sketch to 3D sketch](#planar-sketch-to-3d-sketch)).

#### Parameters, history and files of a 3D sketch

A driving dimension's own parameter belongs to the sketch: it goes with the
dimension (or when the dimension becomes driven) and with the sketch; a
named parameter it is bound to stays. Changing a parameter solves the
sketch again from its stored positions; an upstream change that breaks it
(a lost source vertex, a moved support that a dimension disagrees
with) fails the feature and keeps its definition, and the query gives the
failure without geometry. A fit-point spline's hidden control points are
fitted to its fit points before each solve, so a solve moves no fit point
that it need not move. Undo and redo restore the definition, the
parameters and the ids; a drag's preview and a refused edit leave no step.

The design file keeps the definition as above, under the feature type
`spatial_sketch`: a reader without the type refuses the design
(`features[1] (3DSketch1): unknown variant spatial_sketch`) rather than
dropping the sketch. The results of a 3D sketch are not kept in the result
store: opening a design solves it again from its definition. No tool's
state (a drawing plane, a pending point, a drag) is stored.

#### A 3D sketch in the timeline and the browser

A 3D sketch is a sketch there: the `timeline` query gives its `dof` (when
it solved) and its light bulb (`visible`, `visible_set`), which
`set_feature_visible` sets as a planar sketch's (`Hide 3DSketch1`, one undo
step); it is shown unless hidden. The `timeline` query's `sketches` of a
feature lists the 3D sketches it uses beside the planar ones: the browser
lists a Pipe under its route's sketch, and editing the Pipe shows that
sketch for the edit. A 3D sketch is not hidden when a feature uses it
(planar sketches are): its route stays in view.

#### Profile regions of a 3D sketch

A solved 3D sketch's closed loops in its sketch plane (`|z|` at most 1e-6
mm: its On Sketch Plane geometry and any loop drawn there) bound profile
regions as a planar sketch's curves do, with the supporting face's edges,
its texts and derived offsets, and under the keys a planar sketch's same
curves have (`r{c1[c4,c2],...}`). Extrude, Revolve, Sweep and Loft profiles
and every other profile user take them as `{"sketch": "F3", "region":
"r{...}"}`; the `profiles` query lists them, and the `sketch3d` query's
`regions` names them. Loops out of the plane bound none of these regions;
a loop in one other plane is taken as a profile of curves (next), and the
`spatial_profiles` query lists those ([Profiles out of the sketch
plane](#profiles-out-of-the-sketch-plane)).

#### A 3D sketch's loop in a plane of its own

A profile of curves (`profile_curves`) whose first entry is a 3D sketch
may lie in one plane other than the sketch plane: a closed loop of lines
rising out of the plane, such as the side of a pyramid (a base line, two
lines up to the apex and a line between them). Its areas then lie in that
plane: its normal is the one nearer the sketch's normal (where it is
square to the sketch's normal, the one nearer the sketch's x axis, then
its y axis), its x axis the sketch's x axis put into the plane (its y
axis where the x axis is square to the plane), its origin the sketch
origin's foot on the plane. Extrude goes along that normal (`flip` the
other way), Revolve and Sweep take the areas in that plane. The side
faces keep their curves' names (`F4:side(c6[c5,c7])`), so a later edit of
the sketch that keeps the loop keeps them. Curves that lie in no one
plane are refused (`the profile's curves do not lie in one plane`). Where
the lines up to the apex are cut by the line between them, `portions`
choose the part below the cut, as for any cut curve.

An imported design's sketch whose own lines leave its plane comes in as
such a 3D sketch, and an extrusion of a loop of them as such a profile of
curves (`core/import/docs/f3d.md`, "Sketches whose own lines leave their
plane"). Code: `core/model/src/features/curve_loop.rs` (`loops_frame`,
`profile_regions`). Tests:
`core/model-tests/features-extrude/src/spatial_loop_plane_4223_tests.rs`,
`curve_loop_tests.rs` (the frame of the loops' plane).

#### Curves of a 3D sketch that grow walls and surfaces

What grows from curves in their sketch's plane takes a 3D sketch's curves
in its sketch plane, in the planar form, as its profiles are taken: a
rib's or web's `curves`, thin walls along curves (`thin.curves` of an
extrusion), and the `curves` a surface extrusion, revolution or sweep
sweeps:

```json
{"cmd": "add_feature", "def": {"type": "rib",
  "curves": {"sketch": "F1", "curves": ["c3", "c5"]}, "thickness": 2,
  "extent": {"type": "depth", "depth": 10}}}
```

The curves are those of the sketch plane's planar form (`|z|` at most 1e-6
mm), with the ids the 3D sketch has; the feature grows in and along the
sketch plane as from a 2D sketch on the same plane (the rib's thickness
across it, a web's and a surface extrusion's along its normal), and follows
the 3D sketch's edits. Chain selection (`"chain": true`) adds the curves
joined end to end to the picked ones in the sketch plane (construction
curves left out), as in a 2D sketch. The `sketch3d` query's `plane_curves`
lists the curves that lie in the sketch plane now.

- **Refused** before the evaluation, as a path's selection is: an id the
  sketch does not have, one listed twice, a reference curve (draw a curve on
  it). At the evaluation, a curve out of the sketch plane fails the feature,
  naming the sketch and the curves (`3DSketch1's c7 does not lie in its
  sketch plane: walls and surfaces grow from a 3D sketch's curves in its
  sketch plane`); no other plane is taken in its stead.
- A planar sketch whose curves a rib, a web, thin walls or a surface sweep
  use turns into a 3D sketch and back with them (`sketch3d.convert`,
  `sketch3d.convert_to_2d`).
- The app's Rib, Web, Extrude (Thin Extrude) and Surface Extrude, Surface
  Revolve and Surface Sweep panels take a 3D sketch's curves in its sketch
  plane and refuse a click on one out of it, saying why (`app/COMMANDS.md`);
  Surface Sweep's Path takes a 3D sketch's curves as a Pipe's does.

Tests: `core/model/src/spatial_plane_curves_tests.rs` (mock kernel: a rib
and a web from a route's curves in the plane, chained without the one out
of it, thin walls and a surface extrusion, revolution and sweep following
an edit, the curve out of the plane refused naming the sketch, a planar
sketch with a rib, a surface extrusion and a surface sweep converted both
ways), `core/model-tests/api/src/sketch3d_tests.rs`
(`routes_are_ordered_and_refused_as_paths`), CLI `sketch3d_plane_curves`
and the UI step in `tools/ui-sketch3d-more-test.sh`.

#### 3D sketch curves as paths

A Pipe's or a Sweep's `path` (and a sweep's `guide_rail`, `guide_rail2`
and auxiliary `frame` curve), a loft's `centerline`, `rails` and auxiliary
`frame` curve, a path pattern's `path` and a construction plane's or
point's `path` (`along_path`, `normal_at_point`) may be curves of a 3D
sketch of the same component before it, named by the typed path form
([Paths](core.md#paths)):

| JSON | Meaning |
|---|---|
| `{"spatial_sketch": "F3", "curves": ["c3", "c6", "c9"]}` | the curves, in any order, joined end to end |
| `{"spatial_sketch": "F3", "curves": ["c3"], "chain": true}` | also every curve joined to them end to end (construction curves only when listed) |
| `"reversed": true` (with either) | the path runs the other way |

- **Pieces.** Lines, arcs, elliptical arcs and splines (control-point and
  fit-point ones) in any mix; a construction curve when it is listed. A
  curve without ends (a circle, an ellipse, a closed fit-point spline) is a
  closed path by itself, and so is a curve that starts and ends at one
  point; with other curves it is refused at the recompute (`c7 is a closed
  curve: it is a closed path by itself, not a piece of a longer one`). A
  reference curve is refused (`3DSketch1's c12 is a reference curve,
  geometry from outside the sketch: it is no path piece (draw a curve on
  it)`). Each piece is the curve's model curve in the component's
  coordinates (a line, an arc as a circular conic, an ellipse as a conic, a
  spline as a B-spline, a fit-point spline by its solved control net),
  mapped once from the sketch's frame and turned round where the path runs
  against it.
- **Closed paths.** Curves that close a loop without branching are a closed
  path: from the first listed curve's start (its end when `reversed`) round
  to it again; one chained pick of any of its curves takes the whole loop.
  A Pipe and a Sweep along a closed path are closed (a Sweep's Distance 2
  is none, as along a closed planar path).
- **Joints and order.** Curves join where they share a point, or where
  their ends are points made coincident (a `coincident` relation; in a
  sketch converted from a planar one also an in-plane coincidence of two
  points, whose ends must still meet). Ends that only lie near each other
  do not join, and curves that cross do not meet there. The curves must
  make one chain, open or closed, without branches; the joints, not the
  positions, decide the order, so it stays the same whatever a recompute
  solves. Chain selection adds the curves joined to the listed ones the
  same way. The check that the joined curves still meet uses the paths'
  join tolerance ([Path features far from the
  origin](#path-features-far-from-the-origin)).
- **Direction.** The path runs through the first listed curve along its
  own direction (a line from `start` to `end`, an arc counter-clockwise
  about its normal, a spline from its first point), against it with
  `"reversed": true`; first curve and direction are kept across edits and
  recomputes. Use the existing Pipe `corners` and Sweep orientation
  options: tangent joins (`tangent` relations) give a smooth path, a sharp
  corner a mitered or rounded one; no bend is added. A path that runs
  through a [fillet](#fillet-of-3d-sketches) takes its arc.
- **Associativity and failures.** The path is found from the sketch's
  current solve on every recompute: a dimension, a parameter or a moved
  support moves the pipe or sweep. When the feature is added or edited the
  selection is checked (the sketch is a 3D sketch before the feature, of
  its component; every listed curve is a curve of it that can be a piece,
  listed once; `no curves selected`, `3DSketch1 has no curve c99`); a
  planar path form naming a 3D sketch, or the 3D form naming a planar one,
  is refused naming the right form (`3DSketch1 (F3) is a 3D sketch: as a
  path its curves are {"spatial_sketch": "F3", "curves": [...]}`). Whether
  the curves still make one chain is found by the recompute, so an edit of
  the sketch that breaks it is taken and fails the Pipe or Sweep with the
  reason (`the path branches at p2 (10, 0, 0): c3, c5 and c8 meet there`,
  `c9 does not join the others`); deleting a curve a path lists is refused
  (`Pipe1 would no longer work: ...`). A sketch that fails (a lost support
  or source, conflicting relations) fails the feature using it, and no last
  geometry is used. A failure of the pipe's or sweep's own geometry is the
  consumer's: the sketch stays solved and editable.
- **Every other curve input.**
  - A path pattern's `path` and a construction plane's or point's `path`
    take the typed form, measured along the path's exact pieces as along a
    curve feature's curve (a fraction of the whole length, a length from
    the start with `physical`, the point nearest to a point); Pattern on
    Path along a 3D sketch's route moves the copies along it, and turns
    them with its tangent with `along_path`.
  - An axis or a line reference (a construction axis through an edge, a
    plane at an angle to a line, a plane through two lines or a line and a
    point, a point where two lines or a line and a plane meet, a helix's or
    a revolve's or a circular pattern's axis) takes a 3D sketch's line,
    `{"sketch": "F3", "curve": "c4"}`, from its start to its end, and for an
    axis also its arc or circle, the line through its centre along its
    normal.
  - A point reference (`{"sketch": "F3", "point": "p2"}`) takes a 3D
    sketch's point where it is now.
  - An Intersection Curve's `first` or `second`, a boundary surface's
    curves and a surface loft's sections of curves take a 3D sketch's
    curves in the sketch-curves form (`{"sketch": "F3", "curves": [...],
    "chain": true}`): curves anywhere in space, as a set, chain selection
    by the sketch's joints; an Intersection Curve sweeps them along the
    normal of the 3D sketch's support plane, as its Project takes geometry
    onto it.
  - What grows from curves in their sketch's plane takes the planar form
    ([above](#curves-of-a-3d-sketch-that-grow-walls-and-surfaces)); a tool
    of sketch curves takes a planar sketch's alone.

  All of these follow the 3D sketch's edits and fail with it, as a Pipe
  does.
- **Planar paths in a conversion.** `mitcad_model::features::path::spatial_rewrite`
  gives the typed path that a planar path along a sketch's curves becomes
  when that sketch turns into a 3D sketch in place: the same curve ids and
  `chain`, `reversed` set so that it runs the way the planar path ran, a
  closed one too. `rewrite_spatial_paths` does it for every path a feature
  holds (a Pipe's, a Sweep's, a loft's centre line, rails and auxiliary
  curve, a path pattern's, a construction plane's or point's) and refuses a
  surface sweep's curves, which grow from their sketch's plane.
- The `sketch3d` query's [`chains`](#sketch3d) lists what chain selection
  finds, and its `route` how a Pipe would run along given curves. The
  application lists a picked path's route with it while a path input is
  open (app/COMMANDS.md, "Pipe and Sweep along 3D sketches").

Tests: `core/model/src/spatial_path_tests.rs` (mock kernel: the route on a
turned support driving a Pipe and a reversed Sweep, BC at 50 and the
support turned, saved and read again; a subchain of a branching sketch,
an explicit construction line, a Coincident joint, the failing and
refused selections, an edit that breaks a chain, the query's chains; a
failed sketch and a failing pipe; lines, a tangent arc and splines either
way with W11's edits; a planar path rewritten),
`core/model-tests/api/src/sketch3d_tests.rs` (the commands, the query's
chains and a pipe from them; `routes_are_ordered_and_refused_as_paths`:
the query's routes either way, from one pick and of a sub-chain, their
refusals, a Pipe's sketches in the timeline and a rib's planar form
refused) and CLI `sketch3d_pipe` (a pipe and a sweep along a line, a
tangent arc and a spline on the geometry kernel, their volumes, AB
edited). Closed paths and every curve input:
`core/model/src/spatial_consumers_tests.rs` (a circle, a closed spline and
a closed chain either way and from one chained pick, a closed curve with
others refused, the chains; a loft's centre line, rails and curve
sections; planes, points, an axis, a point and a path pattern along a 3D
sketch following AB's edit; an Intersection Curve; every planar path
rewritten by a conversion, a closed one too) and CLI `sketch3d_consumers`
(the datums and the pattern's copies on the geometry kernel, before and
after AB's edit; a pipe round a 3D sketch's circle, a torus).

### intersection_curve

`intersection_curve` makes a 3D curve from two inputs, `first` and
`second`. Each is either a chain of sketch curves in the form of a sweep's
path (`{"sketch", "curves", "chain"}`, [Paths](core.md#paths), of a planar
or a [3D sketch](#3d-sketch-curves-as-paths); a chain that does not branch)
or faces and bodies (`{"geometry": [...]}`, a list of `{"body", "face"}` and
`{"body"}` references, or one plane by itself), or, to be projected onto
faces or bodies, the whole curve of a curve feature (`{"feature": "F4"}`).
The pair decides what the
curve is:

| `first` and `second` | The curve |
|---|---|
| curves of two sketches | the 3D curve whose views along the two sketches' normals are the curves ([below](#two-sketches-curves)) |
| sketch curves or a curve feature's curve, and faces or bodies | the curves projected onto the faces or bodies, a Projected Curve ([below](#projected-curve-sketch-curves-projected-onto-faces)) |
| faces or bodies on both sides | where they meet ([below](#faces-and-bodies-that-meet)) |
| a plane and faces or bodies | where the plane cuts them ([below](#a-planes-section)) |

Its pieces are joined into a curve, in order, each running along it; the
pieces are named `F5:curve1`, `F5:curve2`, ... in that order. A result in
several separate runs is kept whole, and `keep` (a point `[x, y, z]`) keeps
one of them ([Curves in several runs](#curves-in-several-runs)). The curve is
the feature's curve as every [curve feature's](#curve-features): a path as
`{"feature": "F5"}` (a sweep's path and guide rails, a pipe's path, a
loft's centre line and rails, a path pattern's path, the path of a
construction plane or point along a path), Project and Intersect take it,
the `feature_curves` query lists it. It follows its inputs: an edit, a
dimension or a parameter of a sketch, a moved plane or an edited body
evaluates it again, and the features that take it with it.

- **Refusals** say why: the two chains of one sketch (`both chains are
  curves of Sketch1: take the second from another sketch, on a plane at an
  angle to the first`); a result that branches (`the curve branches at (x,
  y, z)`, each point where more than two pieces meet); each mode's own
  below.
- **Ribs and webs** grow from it when it lies in one plane: `"curves":
  {"feature": "F5"}` ([rib, web](sweeps-surfaces.md#rib-web)); a curve
  that lies in no one plane is refused. A curve of faces and bodies has no
  sketch normal to orient the plane by.
- **Measured along its length.** A path pattern and the construction along
  a path measure it along its length (`CurveChain`): along its exact
  pieces, each piece's speed integrated (Gauss-Legendre between samples,
  within a B-spline's knot spans) and a length's parameter found by
  Newton's method on the same integral, so a point at a length or a
  fraction lies on the curve at that length to rounding (within 1e-6 mm on
  a curve of 1 m).
- **In another component.** The curve is in its component's coordinates,
  as sketches and construction geometry are: a feature of another
  component that names it without a link is refused (`… is in Motor; a
  feature of Frame cannot use it`). A construction plane, axis or point
  takes it through its `datum_links` (`{"F5": {"source": "O1", "target":
  "O2"}}`), and a sketch's projection through the occurrence that shows it
  (`sketch.project` with `occurrence`, and `context`): the curve is moved
  into the feature's coordinates by the placements at its point of the
  timeline and follows when the occurrences move.
- **Projected into a sketch.** `sketch.project` with `"source": {"feature":
  "F5"}` projects the curve along the sketch's normal, its ends with it;
  with `"section": true` the points where the sketch's plane crosses it
  instead. Linked (the default for Project and Intersect), the projection
  records the source `{"feature": "F5"}` and follows the curve; the curve
  comes before the sketch, in its component, or in another one through
  `occurrence` (and `context`) as another component's sketch geometry is
  (the projection records the `link`). It takes no `body`. The sketch's
  Project and Intersect pick it in the view, on its Browser row or on the
  timeline (`app/COMMANDS.md`, "Intersection Curve").
- **The name.** A new Intersection Curve is `IntersectionCurve<n>`, a new
  Projected Curve `ProjectedCurve<n>` (`IntersectionCurveDef::PROJECTED_BASE_NAME`,
  `document.rs#name_base`); the type is `intersection_curve` for both.

Tests: `core/model/src/features/intersection_curve.rs` (joining and
measuring), `core/model-tests/features-curves/src/intersection_curve_tests.rs`
(the mock kernel: the curve of an arc on XZ and a line on XY, a circle swept
along it following a dimension of each sketch, construction along it,
projection, a branching crossing refused; a rib and a web grown from it
following it, construction along a 1 m curve of a line and an arc within 1e-6
mm, a construction point and a section in another component through Motor:1),
`geometry/tests/test_intersection_curve.cpp` (`geometry.intersection_curve`:
an arc and a line, two cylinders whose crossing branches),
`tools/ui-intersection-curve-test.sh` (Project and Intersect take the curve,
whole sketches as well).

#### Two sketches' curves

```json
{"type": "intersection_curve",
 "first": {"sketch": "F1", "curves": ["c1"], "chain": true},
 "second": {"sketch": "F2", "curves": ["c1"]}}
```

Each chain is swept along its own sketch's normal (a 3D sketch's: its
support plane's normal), through the other chain's extent, and the curve
is where the two surfaces cross. The pieces come from the geometry kernel
(`Kernel::intersection_curves`, `geometry/src/intersection_curve.cpp`: the
chains swept both ways past the box of both, crossed by OCCT's section)
and are joined from the end nearer to where the first chain starts. The
two are curves of different sketches. Refused: sketches in parallel planes
(`Sketch1 and Sketch2 lie in parallel planes: curves swept along the same
normal cross in no curve`); no crossing (`the curves do not cross`).

#### Projected Curve: sketch curves projected onto faces

A chain of sketch curves (of a planar or a 3D sketch) or a curve feature's
curve as one input and faces or bodies as the other make a Projected Curve,
along one direction or, with `normal`, normal to the faces:

```json
{"type": "intersection_curve",
 "first": {"sketch": "F2", "curves": ["c1"], "chain": true},
 "second": {"geometry": [{"body": "F1.b0", "face": "F1:side0"}]},
 "direction": "z", "both_sides": false, "flip": true}
```

```json
{"type": "intersection_curve", "first": {"feature": "F4"},
 "second": {"geometry": [{"body": "F1.b0", "face": "F1:side0"}]},
 "normal": true}
```

- **The curves** are sketch curves in the form of a path, or `{"feature":
  "F4"}`: the whole curve of a [curve feature](#curve-features) (a Blend
  Curve, a Composite Curve, a Curve on Face, another Projected Curve), in
  one run.
- **The curve along a direction.** The chain is swept along the direction, far enough to
  pass through the faces and bodies from every point of the curves (as a
  split's tool sweeps, `face_refs::sweep_length`), into a surface
  (`Kernel::extrude_sheet`), and the surface is sectioned with the faces
  picked, or with the whole body where a body is picked
  (`Kernel::shape_section`). The pieces are joined into a curve
  (`joined_curve`'s rules and tolerance), which runs from its end nearer
  to where the chain starts. Where the direction meets the faces twice
  (both sides of a cylinder) the curve has a run on each
  ([Curves in several runs](#curves-in-several-runs)).
- **`direction`** (optional, a reference): an axis, a straight edge or a
  sketch line (its direction), or a plane or a planar face (its normal),
  resolved as Emboss's projection direction. Absent: the sketch's normal
  (a 3D sketch's support plane's); a curve feature's curve has none and
  needs a `direction`. A direction in a planar sketch's own
  plane is refused: "the projection direction lies in the sketch's plane".
- **`both_sides`** (default true): false sweeps only along the direction,
  from where the curves lie. **`flip`** (default false) reverses the
  direction. Both are written only when they differ from the default.
- **`normal`** (default false, written only when true): each point of the
  curves goes to the point of the faces and bodies nearest to it, along
  their normals, and not along one direction (`Kernel::nearest_curves`,
  `geometry/src/nearest_curve.cpp`). The result follows the curves without
  the stretching a direction gives where a face turns away, runs as they
  do and is one curve in one run, within 1e-6 mm of the nearest points. It
  is in several pieces where it turns or changes its speed at once: over an
  edge between faces, at a corner of the curves. Over a sharp edge that
  stands out it runs along the edge while the curves are nearest to it.
  `direction`, `both_sides` and `flip` are refused with it.
- **Refusals**, in words, naming no face: a direction, one side or a flip
  on an intersection curve that is no projection (`a direction, one side
  only or a flip is taken only when sketch curves are projected onto faces
  or bodies`); a plane as the faces (`sketch curves are projected onto
  faces or bodies, not onto a plane: pick the faces or bodies to project
  onto`); curves that miss the faces (`projected along the direction, the
  curves do not meet the faces or bodies`, one way: `project the other way,
  or both ways`); a result that branches; a curve feature without a
  `direction` or `normal`, and one beside a sketch or another curve feature
  (`a curve feature's curve is only projected onto faces or bodies`).
  With `normal`: a point of the curves with no nearest point along the
  faces' normals (`it lies past the faces' edges, or in the middle of a
  round face`; 0.01 mm past an edge is taken), a nearest point that jumps
  from one place on the faces to another, curves that fold back over
  themselves, and curves that come to one point.
- **The app.** Solid › Create › Curves › Projected Curve
  (`solid.projected_curve`, after Intersection Curve; a repeat in the
  Surface tab's Curves group), app/COMMANDS.md "Projected Curve".

Code: `core/model/src/features/intersection_curve.rs`
(`IntersectionCurveDef::projected`, `nearest`, `projects`, `Unjoined`),
`face_refs.rs` (`sheet_spec`, `sweep_length`). Tests of `normal` and of
curve features: `projected_curve_normal_6977_tests`,
`geometry.nearest_curve`, `cli.projected_curve_normal_6977`. Tests along a
direction:
`projected_curve_4962_tests` (`model-tests/features-curves`, the mock
kernel), `cli.projected_curve_4962`
(`tools/cli/tests/projected_curve_4962.json`: the real kernel, a circle on
a cylinder's side and a spline on a half cylinder, edited, saved and
reopened).

#### Faces and bodies that meet

`first` and `second` may each be faces, surface bodies or solid bodies:

```json
{"type": "intersection_curve", "first": {"geometry": [{"body": "F5.b0"}]},
 "second": {"geometry": [{"body": "F6.b0", "face": "F6:side0"}]}}
```

The two sides meet as they are: the geometry kernel's section of them
(`Kernel::shape_section`, OCCT's section of the shapes, approximated),
joined into one curve as the sketches' crossing is, from its end nearer to
the component's origin. A whole body picked takes all its faces. Faces and
bodies that do not meet are refused (`the faces or bodies do not meet: they
have no curve in common`), as is a result that branches.

#### A plane's section

An input of faces and bodies may instead hold one origin plane,
construction plane or fixed plane by itself: `{"geometry": ["F9"]}`,
`{"geometry": ["xy"]}`. The curve is then where the plane cuts the other
input's faces and bodies (`Kernel::section_curves` of each body, of its
picked faces where faces are picked, as a sketch's Intersect takes it),
joined into one curve from its end nearer to the origin, as the
faces-and-bodies form's is. It follows the plane and the bodies. Refused: a
plane beside faces or bodies in one input, both inputs planes (`both inputs
are planes, which meet in a straight line: cut faces or bodies with the
plane, or make a construction axis where two planes meet`), a construction
feature that is no plane; at evaluation a plane that cuts nothing (`the
plane does not cut the faces or bodies: they have no curve in common`).
Sketch Intersect is the way to put a section into a sketch.

Code: `core/model/src/features/intersection_curve.rs`
(`IntersectionCurveDef::section`). Tests:
`core/model-tests/features-curves/src/curves_on_faces_3532_tests.rs` (a
construction plane's section following the plane, the refusals).

### helix_curve

`helix_curve` makes a helical 3D curve about an axis, a helical path for a
later Sweep or Pipe:

```json
{"type": "helix_curve", "axis": {"body": "F1.b0", "face": "F1:side0"},
 "pitch": 5, "revolutions": 4}
```

- `axis`: an origin or construction axis, a straight or circular edge, a
  sketch line (a circle's or an arc's axis), a cylindrical or conical face
  (its axis) or a fixed axis (`{"origin": [x, y, z], "direction": [x, y,
  z]}`). On a cylindrical or conical face the curve starts where the face
  starts along the way it rises (its boundary's lowest point that way);
  about another axis it starts at the axis' origin (a construction axis's
  origin, an edge's start).
- `radius` (optional): the distance from the axis where it starts. Left
  out, the picked face's: a cylinder's radius, so that the curve lies on
  the face; a cone's radius where the curve starts, and the curve then
  widens or narrows with the cone (its growth per turn the pitch times the
  tangent of the cone's half angle), lying on it too. Without a face it is
  needed.
- `pitch`, `revolutions`: the rise per turn and the turns (need not be
  whole); both greater than zero. A height goes in as their ratio, as
  Helix's does (`app/COMMANDS.md`, "Helix").
- `left_handed`, `flip` (optional): turning left-handed about the way it
  rises; rising against the axis direction.
- `start_angle` (optional, an angle): where it starts round the axis,
  right-handed about the way it rises, from the model X axis seen along the
  axis (Y where the axis lies along X).
- `growth` (optional, a length): how far it moves out per turn (negative:
  in), a conical helix; it replaces a cone's own growth. A curve that would
  reach the axis before its last turn is refused (`the helix curve narrows
  to its axis before its last turn`).
- `start_setback`, `end_setback` (optional): how far the curve is cut back
  from each of its original ends, as a [coil's](sweeps-surfaces.md#coil):
  `{"angle": a}`, `{"arc_length": l}`, `{"fraction": f}` or
  `{"axial_distance": d}`. The part between stays where it is.
- Refused: a face neither cylindrical nor conical without a `radius`, an
  axis without a face and without a `radius`; setbacks that leave nothing.

A helix that keeps its radius is exact (one `Curve3::Helix` piece,
`F5:curve1`); a growing one comes from the geometry kernel
(`Kernel::helix_curve`, `geometry/src/intersection_curve.cpp`: a line on
the cone its turns lie on, made 3D within 1e-7 mm), its pieces
`F5:curve1`, `F5:curve2`, ... in order. It is a [curve
feature](#curve-features); a rib or a web refuses it, as it lies in no one
plane. A helix of surfaces is the Helix feature's (`helix` with `surface`:
[Surface helices](sweeps-surfaces.md#surface-helices)).

Tests: `core/model/src/features/helix_curve.rs`,
`core/model-tests/features-curves/src/curve_tools_tests.rs` (the mock kernel:
a helix curve on a 20 mm cylindrical face, pitch 5 and 4 turns, on the face
within 1e-6 mm and driving a Pipe, left-handed; following a cone; a helix of a
line a surface body; its heights, growth and flat ends reaching the kernel and
kept; an intersection curve of that surface and a body one helix, a face taken
by its name, saved and read back, and the refusals),
`geometry/tests/test_curve_tools.cpp` (`geometry.curve_tools`: a growing helix
on its cone, a line's helix the helicoid of its area, the helicoid and a
cylinder meeting in one helix on the cylinder, a missing face refused; a
growing helicoid's outer edge on its cone within 1e-6 mm, a helicoid with flat
ends planar at both ends), `tools/cli/tests/curve_tools.json`
(`cli.curve_tools`: pipes along a helix curve, along the intersection of the
helicoid and a cylinder and along a growing helix, by their volumes; the
helicoid's area), the UI test `tools/ui-curve-tools-test.sh`.

### equation_curve

`equation_curve` makes a parametric 3D curve in the timeline without a
sketch: three formulas `x(t)`, `y(t)` and `z(t)` of the design's parameters
over a range of `t`, in a frame. It is named `EquationCurve1`,
`EquationCurve2`, ... and is a [curve feature](#curve-features): its curve
is one piece `F5:curve1`, a path for Sweep and Pipe (`{"feature": "F5"}`),
a Loft rail, an Intersection Curve input, and taken by construction planes
and points along a path, Project and Intersect.

```json
{"type": "equation_curve",
 "x": "r*cos(2*PI*t)", "y": "r*sin(2*PI*t)",
 "z": "p*if(t < 1, t/2 - sin(PI*t)/(2*PI), if(t > n - 1, n - 1 - ((n - t)/2 - sin(PI*(n - t))/(2*PI)), t - 1/2))",
 "start": 0, "end": "n"}
```

(A helical spring with flat ends, `t` in turns: its pitch rises from 0 to
`p` over the first turn and falls back to 0 over the last.)

| Field | Takes | Default |
|---|---|---|
| `x`, `y`, `z` | formulas of `t` and the parameters (a text; a number is kept as its text) | required |
| `start`, `end` | the range of `t`: expressions of the parameters, `end` beyond `start` | required |
| `variable_unit` | what `t` is: `none` (a plain number), `angle` or `length` | `none` (left out) |
| `frame` | a plane with its axes: an origin plane (`"xy"`), a construction plane or a Coordinate System (its uid), a planar face (`{"body", "face"}`) | the component's origin and axes (left out) |
| `tolerance` | how far the curve may be from its formulas, mm, from 1e-6 to 10 | 0.01 (left out) |
| `expression_units` | the default units the formulas and the range are read in instead of the design's, `{"length": "mm", "angle": "deg"}`: what a curve copied from another design keeps ([Equation curves in a sketch](sketch-geometry.md#equation-curves-in-a-sketch), "Units of its own"); `edit_feature` with a definition without them reads the curve in the design's units | the design's (left out) |

- **Formulas** read as the Sketch tab's parametric equation curve's
  ([sketch-geometry.md](sketch-geometry.md), "Equation curves in a sketch"):
  inside them `t` is a plain number, an angle or a length as
  `variable_unit` says, and hides a parameter of the same name; a plain
  number given to `sin`, `cos` or `tan` is in radians; each formula gives
  a length, or a plain number in the design's length unit. The range is
  read as `t` (a plain number, or a length or an angle in the design's
  units, as a value of those units would be; a plain `t`'s range in angle
  units is its value in radians).
- **The frame:** the formulas' x, y and z are along the frame's X and Y and
  its normal (Z = X × Y), from its origin: a Coordinate System's own
  frame, an origin or construction plane's, a planar face's plane. Left
  out, the component's origin and axes.
- **The curve** is a cubic B-spline through points the formulas place
  (chord length parameters and a knot at each inner point, as a 3D
  sketch's fit point spline). An open curve's ends run along the formulas'
  own tangents (their derivative there, the derivative of the spline the
  tangent times the total chord length), so the ends bend as the formulas
  do: a natural spline's straight ends would have no curvature, where a
  Pipe's frame along the curve is not defined. A closed curve is the 3D
  sketch's closed spline (`SpatialSystem::add_fitted_spline`, periodic).
  The points follow the curve's shape: the range is cut into 16 spans, and
  each span whose spline is further from the formulas than four fifths of
  the tolerance (checked at a quarter, a half and three quarters of it, the
  nearest point of the span's spline) is cut again into 2 to 4, until every
  span is within it or the curve has 1000 points. A curve that ends where
  it starts (within the tolerance) is closed and smooth there. Its details
  tell how many points and how far from the formulas (`the curve runs
  through 96 points of its formulas, within 0.0021 mm of them`).
- **Following the parameters:** the parameters its formulas and range
  name are read, and the tables they look values up in, so a change of a
  parameter's value or of such a table makes the curve again, and the
  features after it. A renamed parameter is renamed in its formulas and
  range (not `t` in the formulas), in the rename's undo step
  (`document/equation_curves.rs`). A parameter they name is not deleted
  (`delete_parameter` names the curve among its users), and a feature's own
  one stays as a user parameter when the feature is deleted
  (`document/parameter_readers.rs`). A renamed table or
  column they read is renamed in them too, and a table they read is not
  deleted (`document/table_readers.rs`).
- **Refused at once** (`add_feature`, `edit_feature`): a formula or a range
  end that is empty (`the curve needs the formula z`, `the curve needs the
  end of its range`) or does not read (`the formula y does not read: …`),
  a tolerance out of range, a `frame` that is not a plane.
- **Fails in words** at evaluation: a range that is empty or reversed (`the
  range of t is empty or reversed: its end (1) must be greater than its
  start (5)`), a range end with units when `t` is a plain number, a formula
  that gives no length (`the formula z gives no length at t = 0.5 (its
  value has the units angle): it is to give a length, or a plain number in
  the design's length unit`), none that is finite, or names what is no
  parameter (`the formula y cannot be evaluated at t = 0: q is not a
  parameter`), and a curve that stands still (`the formulas give the same
  point at t = 0 and t = 0.0625: …`).
- **Warnings:** a curve that crosses or touches itself (its points and the
  formulas' points between them, pieces apart along the curve within the
  tolerance of each other) is made with `the curve crosses or touches
  itself: a sweep or pipe along it, or a loft through it, would cross
  itself there and is refused`, its place painted on hover; the features
  that refuse it are [below](#a-self-crossing-equation-curve-as-a-path-or-a-rail).
  A curve still further from its formulas than its tolerance at 1000
  points says how far.
- It makes no body, has a light bulb as construction geometry, is listed
  in the Browser's Construction folder and by the `feature_curves` query,
  and its curve is made again rather than kept in the result store.

Code: `core/model/src/features/equation_curve.rs`. Tests: its unit tests (a
helix within its tolerance, points where the curve bends, a closed curve, a
figure eight that crosses itself, refusals, renames, numbers as text),
`core/model-tests/features-curves/src/equation_curve_3222_tests.rs` (the
spring with flat ends on its cylinder driving a Pipe and following a changed
pitch, a Coordinate System's frame with a plain and an angle `t`, refusals),
`cli.equation_curve` (`tools/cli/tests/equation_curve.json`: the spring piped
with OCCT, a valid solid of its length, again at another pitch) and the UI
test `tools/ui-equation-curve-3d-test.sh`.

#### A self-crossing equation curve as a path or a rail

A 3D Equation Curve that crosses or touches itself is refused in words by
a feature that cannot make a valid result along it, before the geometry
kernel is asked; everywhere else it only warns.

- **Refused:** a Sweep's or a Pipe's `path` (`{"feature": "F5"}`): `the
  path crosses or touches itself, so the sweep along it would cross
  itself there; change the curve's formulas or range so that it does not`
  (`the pipe along it` for a Pipe); a Loft's rail: `a rail crosses or
  touches itself, so the loft through it would cross itself there; …`;
  a Loft's `centerline`: `the center line crosses or touches itself, so
  the loft along it would cross itself there; …`. The failure's place is
  a point midway between the two nearest points of the pieces that come
  together (painted on hover, docs/ui-conventions.md "What a message
  says"); the message names no feature, id or coordinates, the agents'
  detail names the curve and the point.
- **Only the warning:** the curve itself (made, with its warning painted
  at the same place) and every other use of it: a construction curve, an
  Intersection Curve, a construction plane or axis on it, a Sweep's guide
  rail.
- **How it is checked:** on the curve as the feature reads it (in its
  coordinates, moved by a link as it reads the curve): the spline's points
  at its distinct knots (the points the formulas placed) and midway
  between them, as one polyline, with pieces apart along it (more than
  twice the curve's tolerance) no further than the tolerance from each
  other, as the curve's own warning is checked
  (`equation_curve::spline_crossing`). A Move's moved copy of it and a
  sketch curve projected from it are checked too
  ([next](#an-equation-curve-through-a-move-or-a-projection-and-a-pipes-near-pass)),
  and so is a Composite Curve's piece that comes from one.

Code: `core/model/src/features/path.rs` (`refuse_crossing`, `CrossingUse`),
called by `sweep.rs`, `pipe.rs` and `loft.rs` (`resolve_rails`, the center
line); `equation_curve.rs` (`spline_crossing`, `tolerance_of`, the warning's
place). Tests: the unit test
`the_spline_of_a_figure_eight_crosses_itself_where_its_formulas_do` and
`core/model-tests/features-curves/src/equation_curve_crossing_3513_tests.rs`
(the figure-eight x = 10 sin(2t), y = 10 sin(t) alone only warned, its place
at the origin; a Pipe along it refused in words with that place, no kernel
call; a half circle in its place piped).

#### An equation curve through a Move or a projection, and a Pipe's near pass

- **Where the curve comes from.** A piece of a Sweep's or a Pipe's
  `path`, a Loft's rail or `centerline` is checked as a 3D Equation Curve
  when it is made from one (`path::equation_sources`): the curve itself
  (`{"feature": "F5"}`); a Move's moved curve (`{"feature": "F7"}`, a
  Move whose `curves` list it, copy or not, a Move of a Move too: each
  moved piece from the piece of the curve it moves, in the order of
  `curves`); or a curve of a planar sketch made by a linked projection of
  either of them (`sketch.project` with `{"feature": …}`, the path
  `{"sketch": …, "curves": [...]}`), also one a 3D sketch keeps in its
  planar records after `sketch3d.convert` (the path `{"spatial_sketch":
  …}`). A 3D sketch's own reference curve of the curve (`sketch3d.include`)
  is no path piece and is refused as such (`spatial_path::not_a_piece`).
  Each piece is checked as the feature reads it (moved, projected) with
  the source curve's tolerance; any other piece is not checked.
- **Crossing:** a piece that crosses or touches itself is refused with the
  words above (`the path crosses or touches itself, so the pipe along it
  would cross itself there; …`), the place the crossing as the feature
  reads it (a Move's copy's crossing where the copy is; a curve that does
  not cross itself in space but does seen along the sketch's normal is
  refused through its projection).
- **Near pass (Pipe):** along the whole path (`extent` `full`), a piece
  that comes closer to itself than the section is wide, without crossing,
  is refused before the geometry kernel is asked: `the path comes within
  1 mm of itself, closer than the pipe's section of 2 mm is wide, so the
  pipe would pass through itself there; make Section Size smaller than 1
  mm or keep the parts of the curve further apart`. The width is the
  diameter of the circle inside the section (`size` for a circular
  section, less for a square or a triangular one: twice the largest wall a
  section takes), which the section holds however it turns about the
  path: two tubes overlap as soon as their center lines come closer than
  that. The places are the two nearest points (painted on hover); the
  agents' detail names the curve and the points. Along a part of the path
  (`partial`) only that part counts (sweeps-surfaces.md, the Pipe's near
  pass).
- **How it is checked** (`equation_curve::spline_near_pass`): the polyline
  through the spline's points at its distinct knots and three more in
  each span; two of its pieces count when the curve between them (both
  ways round a closed curve) leaves the ball of the width about the middle
  of their nearest points, that is, the curve went away and came back. A
  bend, however tight, never leaves that ball: a bend tighter than the
  section stays the Pipe's fold. Only certain passes count: closer than
  the width less twice the curve's tolerance. Along a part of the path
  (`partial`) only that part counts
  ([A pipe's near pass](sweeps-surfaces.md#a-pipes-near-pass)).

Code: `core/model/src/features/path.rs` (`equation_sources`, `EquationSource`,
`refuse_crossing`), `pipe.rs` (`refuse_near_pass`), `equation_curve.rs`
(`spline_near_pass`, `NearPass`, `spline_line`). Tests: the unit test
`a_spline_that_passes_near_itself_is_found_and_a_tight_bend_is_not` and
`core/model-tests/features-curves/src/equation_curve_paths_3579_tests.rs` (a
Pipe along a Move's copy of the figure-eight refused at the copy's crossing,
and piped once the curve does not cross; no kernel call for a refusal). The
panels:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#a-3d-equation-curve-through-a-move-or-a-projection-and-a-pipe-wider-than-its-near-pass-mitcad3579).

### curve_on_face

`curve_on_face` makes a free curve through fit points on one face, or on
several faces of one body that meet at edges, as one curve:

```json
{"type": "curve_on_face", "face": {"body": "F1.b0", "face": "F1:side0"},
 "points": [[7.0710678118654755, -7.0710678118654755, 15], [10, 0, 15], [7.0710678118654755, 7.0710678118654755, 15]]}
```

- `face`: a face of a body of the feature's component, or of another
  component's body by `links`.
- `faces` (optional): the further faces after `face`, faces of the same
  body, each chosen once ([Curve on Face across several
  faces](#curve-on-face-across-several-faces)); left out for a curve on one
  face.
- `points`: 2 to 200 points in order, in the coordinates of the face's
  body (where the view's clicks give them: the linked component's for a
  linked face); none twice in a row, all finite. Reorient Design turns
  them with the design (with the linked component for a linked face).
- `start`, `end` (optional): what each end is held at ([Curve on Face's
  held ends](#curve-on-faces-held-ends)); left out when free.
- `links` (optional, by body): `{"F7.b0": {"source": "O1"}}`, a body of
  another component linked from the occurrence it was picked at, as an
  Isoparametric Curve's face: the face's body, and the body of the edges
  (`{"body", "edges"}`) or of the vertex an end meets. The body is read in
  its component and moved, with the points, into the feature's coordinates
  by the placements at its point of the timeline. A `links` body that is
  neither the face's nor that of an edge or a vertex an end meets is
  refused (`the curve on a face links a body that is not the one of its
  face or of an edge or a vertex its ends meet`).
- `datum_links` (optional, by feature, as a construction point's): the
  sketch, 3D sketch, construction point, curve feature or derived part
  (its mount frame, `{"mount": "F7:mount(end_b)"}`) an end meets, in
  another component ([Curve on Face's ends at other components'
  curves](#curve-on-faces-ends-at-other-components-curves)).
- Each link is `{"source": <occurrence path>, "target": <where the curve's
  component is seen>}`, the root's empty path left out. `faces`, `start`,
  `end`, `links` and `datum_links` are left out when empty, so a curve
  without them reads and writes as a plain curve on one face.

The kernel (`Kernel::curve_on_face`) takes each point to the face's point
nearest to it and lays a spline through them in the face's own surface
parameters (chord-length spaced, continuous across a periodic surface's
seam), so the curve lies on the surface all along; the 3D curve is a
B-spline within 1e-6 mm of it, `F5:curve1`. A face of several pieces takes
the piece nearest to the first point. It is a [curve
feature](#curve-features): a path for Sweep and Surface Sweep paths, Loft
and Surface Loft rails, Pipe, Pattern on Path.

Refusals in words: fewer than two points (`a curve on a face needs at
least two points on the face`), two points at one place, a reference that
is no face; at evaluation, a curve that runs outside the face between two
points (`the curve leaves the face between its points: it would cross a
hole or the face's boundary; move or add points so that it stays on the
face`, placed on the face).

Code: `core/model/src/features/curve_on_face.rs` (`CurveOnFaceDef`),
`core/model-base/src/kernel.rs` (`Kernel::curve_on_face`),
`geometry/src/curve_on_face.cpp` (`geometry::curve_on_face`), the bridge in
`core/ffi-kernel/src/kernel/intersection_curve.rs`. App:
`app/commands/SweepCommands.cpp` (`curveOnFaceCommand`, `pickFitPoint`,
`dragFitPoint`). Tests:
`core/model-tests/features-curves/src/curves_on_faces_3532_tests.rs` (the
mock kernel: the curve through its points, a Pipe and a Surface Sweep
along it, a Timeline edit and save/reopen, the refusals),
`geometry/tests/test_curve_on_face.cpp` (`geometry.curve_on_face`: arcs on
a cylinder across its seam, a trimmed B-spline face, a hole refused),
`tools/cli/tests/surface_curves_3532.json` (`cli.surface_curves_3532`: the
real kernel on a cylinder with a window through its side, each curve a
pipe's path, through Timeline edits), `tools/ui-curve-on-face-test.sh`.

#### Curve on Face's held ends

```json
{"type": "curve_on_face", "face": {"body": "F2.b0", "face": "F2:end(...)"},
 "points": [[20, 10, 20], [35, 30, 20], [50, 30, 20]],
 "start": {"condition": "tangent", "curve": {"feature": "F3"}},
 "end": {"condition": "coincident", "point": {"sketch": "F4", "point": "p1"}}}
```

`start` and `end` each hold:

- `condition`: `free` (the default: the fit alone), `coincident` (G0: the
  end at what it meets), `tangent` (G1: also on along the other curve's
  direction there) or `curvature` (G2: also with its curvature there), as
  Blend Curve names them.
- `curve`: what the end meets, a path as an Offset Curve's source (sketch
  curves, edges of a body, a curve feature's `{"feature": "F3"}`, a 3D
  sketch's `{"spatial_sketch", "curves"}`), at one of its ends: `end`
  (`start` or `end`, along the path's own direction), left out the one
  nearer the curve's own end point (its first point for `start`, its last
  for `end`).
- `point`: Coincident only, instead of `curve`: a point reference (a
  sketch or 3D sketch point, a vertex, a construction point).
- `run` (optional, with a curve feature as `curve` and with `end`): the run
  that `end` is an end of, of a curve in several runs apart ([One run of a
  curve in several, as an end](#one-run-of-a-curve-in-several-as-an-end)).
- `flip`: Tangent and Curvature, the other way along the direction.

Refused by the definition's check, in words: a free end with a curve, a
point, `end` or `flip`; a coincident end with neither or both of `curve`
and `point`, or with `flip`; a tangent or curvature end without `curve` or
with `point`; `end` without `curve`. The ends' curves and points are the
feature's references; they are read in the feature's own component, or in
another one by the feature's links.

At each recompute what an end meets is read again (the curve follows it),
and the end's fit point (still stored, the hint for the nearer end) is
replaced by its place: the other curve's end, or the point. With every end
free the kernel's `Kernel::curve_on_face` makes the curve; with a held end
`Kernel::curve_on_face_with_ends` (`FaceCurveEnd`: the hold, the direction
the curve runs there, the curvature vector):

- A held end's place must lie within 0.01 mm of the face (the import's
  geometric tolerance); else `the curve's start is held at a point off the
  face: …` (or end), with the face and the place painted.
- Tangent: the direction (the other curve's outward direction at its end
  leaving the start; taken back arriving at the end; flipped with `flip`)
  is carried into the face's tangent plane and taken as the first
  derivative of unit length (the parameters are chord-length spaced);
  within half a degree of the face's normal it is refused: `the direction
  the curve's start takes stands square to the face: …`.
- Curvature: also the second derivative whose part in the tangent plane
  across the direction is the other curve's curvature vector's (the
  geodesic curvature); the part along the normal is the face's own bend
  in that direction, as on any curve on it, so on the same face the
  whole curvature vectors meet.
- The derivatives are mapped into the face's surface parameters by the
  surface's first and second derivatives (u' from Su u' + Sv v' = t; u''
  from Su u'' + Sv v'' = k - (Suu u'^2 + 2 Suv u'v' + Svv v'^2) in the
  tangent plane) and the spline in u,v is fitted through the points with
  them (a cubic, its knots averaged from the conditions' parameters,
  OCCT's interpolation with orders of contact); the 3D curve is built on
  the surface as a free one is (C2 with a Curvature end). Held at points
  only, the fit is the free curve's.
- The free curve's refusals hold: a curve that leaves the face between
  its points, two points at one place.

**In the preview.** A preview (`add_feature` or `edit_feature`) of a
`curve_on_face` with a held end reports where its curve starts or ends
there, at what holds it, under `curve_on_face`, in the feature's
component's coordinates (as the preview's `curve`):

```json
{"curve_on_face": {"start": [12.0, 8.0, 20.0]}}
```

`start` is given when `start` is held (Coincident, Tangent or Curvature),
`end` when `end` is; a free end is left out, and a curve with both ends
free, or a preview that failed, reports no `curve_on_face`. A held end's
fit point only picks the target's nearer end (the model replaces it by
that end), so the panel marks the held end here rather than at that point.

The mock kernel records `curve_on_face_with_ends <face> through <n>
points: <x,y,z;…>; start <hold>; end <hold>` (`free`, `point`, `tangent
<dir>`, `curvature <dir> <curvature>`) and reads a held point outside the
body's box as off the face and a direction along Z as square to it.

Code: `core/model/src/features/curve_on_face.rs` (`CurveOnFaceEnd`,
`EndCondition`, `held_ends`), `core/model/src/features/blend_curve.rs`
(`curve_space_end`), `core/model/src/document/datums.rs`
(`preview_curve_on_face_held`), `core/model-base/src/kernel.rs`
(`Kernel::curve_on_face_with_ends`, `FaceCurveEnd`, `FaceCurveHold`),
`geometry/src/curve_on_face.cpp` (`curve_on_face` with `CurveOnFaceEnd`s), the
bridge `curve_on_face_with_ends`
(`core/ffi-kernel/src/kernel/intersection_curve.rs`,
`core/cpp/bridge/intersection_curve.cpp`). Tests:
`geometry/tests/test_curve_on_face.cpp` (`geometry.curve_on_face`: on a
cylinder's side and on a freeform face a curve held at another curve's end
or start meets it within 0.01 degrees and 1 % of its
curvature, the curve through its middle point by projection; held at
points only it is the free curve; a held point off the face and a
direction square to it refused),
`core/model-tests/features-curves/src/curve_on_face_ends_4145_tests.rs`
(the mock: ends at a 3D sketch's line and point and at another Curve on
Face, following the line, the nearer end, flip, save and reopen, the
refusals), `curve_on_face_held_ends_4413_tests.rs` in
`core/model-tests/features-curves` (the preview).

#### Curve on Face's ends at other components' curves

What a held end meets (its `curve` or `point`) may be in another component
than the curve's. It is linked as the face of another component's body
is, through the occurrence it was picked at:

```json
{"type": "curve_on_face", "face": {"body": "F2.b0", "face": "F2:end(...)"},
 "points": [[20, 10, 20], [40, 30, 20]],
 "start": {"condition": "tangent", "curve": {"spatial_sketch": "F1", "curves": ["c3"]}},
 "datum_links": {"F1": {"source": "O1"}}}
```

- `links`: the body of the edges or of the vertex an end meets, read in
  its component and moved into the curve's coordinates.
- `datum_links`: the sketch, 3D sketch, construction point or curve
  feature (`{"feature": "F3"}`) whose curve or point an end meets; a
  joint origin's point is its origin. Its
  curves and points are moved into the curve's coordinates by the link's
  placements (a sketch's or 3D sketch's pieces moved whole, a curve
  feature's as a linked Intersection Curve's; a sketch point, a
  construction point and a derived part's mount frame, linked by the part,
  as a construction feature's datum references).

At each recompute the link's placements are read again, so the end
follows the other component's curve when that curve changes and when its
occurrence moves or turns (the place, the direction and the curvature
vector moved together); the nearer end of the curve is chosen in the
curve's coordinates. Without the link a sketch or curve feature of
another component is refused (`… is in Rail; a feature of Root cannot use
it`), and a body of another component fails the curve.

Refused by the definition's check: a `datum_links` feature no end meets
(`the curve on a face links F7, which none of its ends meets`). The
document's component check takes `datum_links` as a construction
feature's: the link must lead to the feature's component.

The links are carried wherever links are: copy and paste and patterns of
components (`document/copy.rs`, the datum links mapped as a construction
point's), Move to Component and reparenting (`move_features.rs`,
`move_destination.rs`, `reparent.rs`), Replace Component's picks (the
feature map `datum_links`), the occurrence and policy lists (`joints.rs`,
`policy.rs`), the Browser's geometry links (`geometry_links.rs`), and Save
Component as Design (`save_component.rs`): a body outside is frozen as the
face's is; an end at a sketch, construction point or curve feature
outside is let go, free at its fit point (listed as a cut reference), and
replacing a component by a link is refused while an end meets a sketch or
curve in it, as for a construction feature.

Code: `core/model/src/features/curve_on_face.rs` (`datum_links`, `end_curve`,
`CurveOnFaceEnd::body`, `CurveOnFaceEnd::datum`). Tests:
`core/model-tests/features-curves/src/curve_on_face_linked_ends_4183_tests.rs`
(the mock: an end Tangent to a 3D sketch's line in another component follows
the line's change and its occurrence's move and turn, the direction turned
with it; unlinked refused; save and reopen).

#### Curve on Face across several faces

A `curve_on_face` may run over several faces of one body that meet at
edges (the flat top of a part and the rounded ends beside it), as one
curve:

```json
{"type": "curve_on_face", "face": {"body": "F2.b0", "face": "F2:end(r{c1})"},
 "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
 "points": [[30, 20, 20], [30, 5, 20], [30, 0, 10]]}
```

- A curve on one face (no `faces`) is made by `Kernel::curve_on_face` and
  `Kernel::curve_on_face_with_ends`. `links`, the points' coordinates and
  their carrying go by the faces' one body, as for one face.
- The kernel (`Kernel::curve_on_faces`, `geometry::curve_on_faces`) takes
  each point to the chosen face nearest to it (on a tie, the face of the
  point before) and to that face's nearest point. Points of one face in a
  row are a run; between two runs the curve crosses an edge the two
  faces share, where the edge comes nearest a provisional spline through
  all the points (chord-length spaced), between the run's last point and
  the next run's first (a point within 0.01 mm of that place is taken as
  the crossing). There the curve runs as that spline does: its direction
  and curvature are laid into the faces' tangent planes (the two faces'
  views averaged, carried over the edge as the faces would unfold about
  it). Each run is fitted in its face's surface parameters with those
  ends held Curvature (the held-end fit above), the curve's own Start and
  End held on the first and the last point's faces, and the pieces are
  joined into the one 3D B-spline `F5:curve1`, a path for Sweep, Loft
  rails, Pipe and Project.
- At each crossing the pieces have one place, one direction and the same
  curvature along the faces (the geodesic curvature); across the faces
  each bends as its own face does, so on faces that meet smoothly and
  bend alike (coplanar faces) the curve is smooth to curvature, and over
  a sharp edge it folds, keeping its direction's part along the edge.
- Refusals in words: `the faces of a curve on several faces must all be
  faces of one body: …`, `a face of the curve on several faces is chosen
  twice: …` (the definition's check); at evaluation, with the faces
  painted, `the faces of a curve on faces must meet at edges: pick faces
  that join one another, each sharing an edge with another of them`, `two
  points of the curve, one after the other, lie on faces that do not meet
  at an edge: add a point on each face the curve crosses between them`,
  and the one face's refusals (a curve that leaves the face between its
  points, held ends off the face).

Code: `core/model/src/features/curve_on_face.rs` (`CurveOnFaceDef::faces`,
`check_faces`), `core/model-base/src/kernel.rs` (`Kernel::curve_on_faces`),
`geometry/src/curve_on_face.cpp` (`geometry::curve_on_faces`,
`crossing_between`, `carried_over`), the bridge
(`core/cpp/bridge/intersection_curve.cpp`, `curve_on_faces`). Tests:
`core/model-tests/features-curves/src/curve_on_faces_4640_tests.rs` (two and
three faces of a block, a Pipe along the curve, save and reopen, faces that do
not meet, a placed component's faces by their link),
`geometry/tests/test_curve_on_faces.cpp` (`geometry.curve_on_faces`: a plane
between two cylinders meeting it smoothly, G2 along the faces at both
crossings within 0.01 degrees and 1 %, a pipe along it; two coplanar faces,
the whole curvature vector within 1 %; a box's sharp edge, the fold; the
refusals), `tools/ui-curve-on-face-test.sh` (a second curve over the block's
front and top).

#### Curve on Face carried through copies, moves, saves and replacements

`face`, every entry of `faces`, the links and the points go through the
edits of the design together, so the curve keeps lying on its faces and a
Sweep, Loft or Pipe along it still builds:

- **Copy and Paste New** of the component holding the body and the curve:
  `face` and every entry of `faces` name the copy's body and its faces
  (Copy maps every reference of the definition); of a component whose
  curve reads another component's body through `links`: the faces stay
  that body's, seen from the copy's occurrence.
- **Move Features into a Component** (`move_to_component`, a new
  component or an existing one placed the same way): the faces keep
  their names; a body moved along stays the curve's own, a linked one is
  seen from the new component. An existing destination placed
  differently is refused, saying that the curve cannot keep its geometry
  between placements.
- **Save Component as Design**: a body inside the saved component is
  kept; a body outside is frozen into the new design as a hidden copy
  (`{"kind": "body", "frozen": true, …}`), and `face` and every entry of
  `faces` name that copy and its faces, without a link.
- **Reparent** (`reparent_occurrence`) of the body's or of the curve's
  occurrence: the link takes the new paths; the faces are unchanged.
- **Replace Component** of the linked body's component: `face` and every
  entry of `faces` name the replacement's matching faces, by the same
  link.
- **Reorient Design**: the points turn with the faces' body; the faces
  are unchanged.

Code: the definition's references are remapped by the walks of its JSON
form that carry `face` (`copy.rs` `copy_def`, `save_component.rs`
`Renames`, `replace_component/picks.rs`), which take arrays as they take
one object; the links and points by the per-type code of
`curve_on_face.rs`. Tests:
`core/model-tests/features-curves/src/curve_on_faces_carried_4725_tests.rs`
(a two-face curve on a cube and a Sweep along it, through each edit
above, the cube in the curve's own component and linked).

### offset_curve

`offset_curve` makes a curve at a distance from a source, measured along a
face:

```json
{"type": "offset_curve", "source": {"feature": "F6"},
 "face": {"body": "F1.b0", "face": "F1:side0"}, "distance": "d", "flip": true}
```

- `source`: a path ([Paths](core.md#paths): edges of a body, sketch curves,
  a curve feature's curve, a 3D sketch's curves), lying on the face within
  0.01 mm (the import's geometric tolerance).
- `face`: the face the distance is measured along.
- `distance` (a length, a value or a parameter): positive to the left of
  the source's direction seen from outside the face (the face's normal
  out of the body crossed with the source's tangent), negative to the
  right; not zero. `flip` (left out when false) takes the other side.

The kernel (`Kernel::offset_curve_on_face`) offsets the source in smooth
runs, split where it turns at a corner (more than half a degree where two
of its curves meet; a closed source with corners starts at one). Along
each run it starts from places at most 0.5 mm apart (64 to 2000 of them),
goes from each across the face square to the source for the distance in
steps of at most 0.05 mm, each step turned into the surface's tangent
plane (a geodesic within the steps' accuracy, by the midpoint rule), and
fits one spline in the face's surface parameters through the places
reached. At a corner the runs' offsets are cut where they cross when the
source turns towards the offset's side, and joined by the corner's own
offset, an arc at the distance round the corner (places at most five
degrees apart), when it turns away; a closed source closes the same way.
Each piece is a B-spline within 1e-6 mm of the surface, and the feature's
curve is the pieces in order, `F5:curve1`, `F5:curve2`, … (one piece for a
smooth source), one path. It is a [curve feature](#curve-features).

Refusals in words, at evaluation: a source off the face (`the offset
curve's source does not lie on the face: pick a curve or an edge on it`),
an offset that runs off the face or into a hole (`the offset runs off the
face: the face cannot hold the curve at that distance on that side`), one
that folds over itself where the source bends more tightly than the
distance, and runs whose offsets never cross at a corner (`the offset's
sides meet nowhere at a corner of the source: its parts there are too
short for the distance`).

Code: `core/model/src/features/offset_curve.rs` (`OffsetCurveDef`),
`core/model-base/src/kernel.rs` (`Kernel::offset_curve_on_face`),
`geometry/src/curve_on_face.cpp` (`geometry::offset_curve_on_face`), the
bridge in `core/ffi-kernel/src/kernel/intersection_curve.rs`. Tests:
`core/model-tests/features-curves/src/curves_on_faces_3532_tests.rs` (an
offset following its parameter and Flip, through save/reopen, one off the
face), `geometry/tests/test_curve_on_face.cpp` (offsets along a cylinder,
a box's top and a sphere, the refusals), `cli.surface_curves_3532`.

### composite_curve

`composite_curve` joins existing curves of several sources end to end into
one curve feature: curves of planar and 3D sketches, named and free edges
of one body or several, and whole curve features (an Intersection, Helix,
Blend, Isoparametric or 3D Equation Curve, another Composite Curve, any
feature that makes a curve). Later features take it as a
[path](core.md#paths) with `{"feature": "F7"}`, as every curve feature:
Sweep's path, guide rail and second rail, Pipe's path, a Loft's rails and
center line, Pattern on Path, a construction plane or point along a path,
and Project and Intersect in a sketch, each with its own checks.

```json
{"type": "composite_curve",
 "curves": [{"sketch": "F2", "curve": "c3"},
            {"feature": "F3"},
            {"body": "F1.b0", "edge": "E{F1:bottom|F1:side0}"}],
 "chain": false, "reversed": false}
```

- `curves`: the picks in the order picked, each a curve of a sketch or a
  3D sketch (`{"sketch", "curve"}`), a named edge of a body (`{"body",
  "edge"}`), free edges of a surface body by their opening as a path's
  `openings` entry picks them (`{"body", "free_edges": {"opening",
  "faces", "at"}}`) or a whole curve feature (`{"feature"}`: all of its
  pieces, in its own order). Picks of one sketch, one body or one feature
  make one source. Empty: `pick the curves to join`; the same pick twice:
  `a curve is picked more than once: remove the repeated pick`; a feature
  that is no sketch or makes no curve: `a composite curve joins sketch
  curves, edges and curve features: …`. Whether a sketch still has a
  curve, or a body an edge, is the evaluation's, as for a Blend Curve.
- `chain` (Chain Selection): within each source, on every recompute, what
  that source's paths add: a planar sketch's curves joined end to end
  (construction curves only when picked), a 3D sketch's at its joints,
  a body's named edges met end to end where only one edge continues the
  chain (`Kernel::edges` and `curves_of`; an end where two or more meet
  stops it), a free edge's whole opening. A curve feature adds nothing.
  A piece reached twice within its source is taken once. It never looks
  into another source.
- `reversed`: runs the chain the other way; a closed chain keeps its
  start.
- The pieces are checked before they are joined, each refusal in words
  with the place marked (`places`, points): the same piece twice by what
  it is (the sketch and curve, the body and edge, the feature and its
  piece) or by its geometry, also through a nested Composite Curve or a
  chained pick (`the same curve is taken more than once: remove the
  repeated pick`); a closed piece among others (`a closed curve can only
  be a composite curve by itself: …`); two pieces where two or more
  points inside one lie on the other (`two of the curves overlap at the
  marked place: …`; one such point is a crossing, which is no join and is
  left to the feature that uses the curve); an end within the join
  tolerance of two points where ends meet that are apart (`ends of the
  curves lie too close together at the marked point to tell which of
  them join`); three or more ends at a point (`the curves do not make one
  chain: three or more of them meet at the marked point`); a gap wider
  than the join tolerance (`the curves do not make one chain: there is a
  gap between them at the marked ends`, the two nearest free ends marked;
  separate closed loops: `… they make separate loops`). Ends join within
  `curves::join_tolerance`, as every path's do ([Path features far from
  the origin](#path-features-far-from-the-origin)). Nothing is bridged,
  trimmed, split or smoothed: each piece keeps its geometry and only turns
  as the chain runs; sharp corners stay.
- The chain runs as every path does (`path::chain_within`, [Paths](core.md#paths)):
  from the free end of the first piece of the first pick when that piece
  ends the chain, else along that piece's own direction; a closed chain
  from that piece's start. A chained pick keeps its seed as its first
  piece, a curve feature its own first piece. The chain is joined again
  on every recompute, so the same picks give the same start and
  direction, also after saving and opening.
- A source that is gone fails the feature: `a picked sketch curve is
  gone: it was deleted from its sketch, or the sketch was suppressed or
  failed; pick the curves again`, `a picked edge is no longer on its
  body: pick the edges again` (the edge marked), `a picked free edge is
  no longer on its body: …`, `a picked curve feature has no curve: it was
  suppressed, removed or failed`, `the body of a picked edge has no
  result: …`. The messages a person reads name no ids or coordinates;
  the agents' detail does. Edges of bodies of other components are not
  taken (the feature's own component's, as a path's edges).
- The curve is the feature's curve, its pieces `F7:curve1`, `F7:curve2`,
  ... in order along it ([Curve features](#curve-features)); the design
  file keeps the definition as above (the curve is joined again, never
  stored). The 3D Equation Curve each piece comes from (the curve itself,
  a Move of it or a sketch curve projected from it) is kept with the
  curve, so that a Sweep's or a Pipe's path or a Loft's rail along the
  composite refuses a self-crossing equation curve's piece as it refuses
  the curve itself (`path::equation_sources`).
- A preview of a `composite_curve` reports its chain under
  `composite_curve`: `length` (mm, along its pieces), `closed`, `start`,
  `direction` (the unit tangent at the start), `end` and `pieces`; none
  when the chain failed. The panel's result line and Start, Direction
  and End markers read it.

Code: `core/model/src/features/composite_curve.rs` (`CompositeCurveDef`,
`compose`, `curve_run`), `core/model/src/features/path.rs` (`curve_sources`),
`core/model/src/document/datums.rs` (`preview_composite_run`). Tests:
`composite_curve.rs` (the first-piece rule with an interior and a last pick
first, the same geometry in any order, a closed chain reversed at an
in-tolerance seam, gaps on both sides of the tolerance, branches, overlaps,
repeats, a crossing that is no join, ambiguous ends, a closed piece, the
definition's forms) and
`core/model-tests/features-curves/src/composite_curve_3866_tests.rs` (mock
kernel: a sketch line, a Blend Curve and a box edge swept and piped along end
to end; pick orders and Reverse; a source moved, the design file, the source
deleted; edges of two boxes as a point's and a plane's path and projected in a
sketch; a Helix Curve with a straight 3D sketch leg piped; a closed 3D sketch
square by Chain Selection, reached twice, reversed; a nested Composite Curve
and a repeat through it; the refusals and their places; a free edge and its
whole opening; a self-crossing 3D Equation Curve refused through the composite
as through itself) and
`core/model-tests/features-curves/src/composite_curve_consumers_3904_tests.rs`
(mock kernel: a composite of two bodies' edges as a Loft's center line and
rail and as Pattern on Path's path, both pieces taken; Intersect in a sketch
crossing the second piece; a gap just inside the join tolerance joined with
the pieces unmoved and one just outside refused with its two ends marked; a
crossing inside two pieces that is no join, alone and within a chain; ends too
close to tell which join refused in words with the end marked).

### curve_through_points

`curve_through_points` makes a curve feature through points taken in
order, without a sketch: rails for surfaces, routes for pipes and cables.
Its points are anything a point reference resolves to: construction points
(Point Offset from Plane or Face, Points from Coordinates and the others),
sketch points of planar and 3D sketches (`{"sketch", "point"}`), vertices
of bodies (`{"body", "vertex"}`) and fixed points (`{"point": [x, y,
z]}`). The curve is made again from them on every recompute, so it follows
them; later features take it as a [path](core.md#paths) with `{"feature":
"F7"}`, as every curve feature (Sweep, Pipe, a Loft's rails and center
line, Surface Sweep, Surface Loft, Pattern on Path, Project and
Intersect).

```json
{"type": "curve_through_points",
 "points": [{"at": "F1"}, {"at": "F2"}, {"at": "F3"}, {"at": "F4"}],
 "start": {"condition": "perpendicular", "support": "xy"},
 "end": {"condition": "tangent", "support": {"body": "F5.b0", "face": "F5:top"}}}

{"type": "curve_through_points", "form": "straight",
 "points": [{"at": "F1"}, {"at": "F2", "radius": 5}, {"at": "F3"}, {"at": "F4"}]}
```

- `form`: `spline` (the default, left out of the definition) or
  `straight`.
- `points`: two or more, in the order the curve runs through them; each
  `{"at": <point reference>}`. Fewer than two: `pick two points or more
  for the curve to run through`. Two following each other at one place
  fail the evaluation: `two points one after the other are at the same
  place: …`, the place marked. A point that is gone fails it with the
  point's own message.
- **Spline**: one cubic B-spline through every point (one piece), with
  chord length parameters and a knot at each inner point, C2 throughout:
  the interpolation of a sketch's fit point spline
  (`mitcad_solver::fit_spline_through`). `start` and `end` are each left
  out for a free end (a natural end: no bending there) or
  `{"condition", "support"}` with `condition` `perpendicular` or
  `tangent` and `support` a plane (an origin or construction plane, a
  fixed plane) or a face of a body (`Want::FaceOrPlane`):
  - `perpendicular`: the curve leaves the first point (reaches the last)
    along the support's normal at its point nearest to the end, the
    normal turned the way the curve goes on (towards the next point, from
    the point before). The end need not lie on the support.
  - `tangent`: the end point must lie on the support (within 0.001 mm):
    `a tangent end's point must lie on its support: the marked end point
    is off the face or plane; …`. The curve leaves along the support in
    the direction of the next point (the one before at the end) laid into
    the tangent plane there; a next point straight off the support along
    its normal gives no direction: `the point next to the marked tangent
    end lies straight off its support along the normal: …`.

  A radius on a spline's point is refused (`a spline has no corners:
  corner radii belong to a straight curve`).
- **Straight**: a line between each point and the next. An inner point
  may have `radius` (a length, a parameter like every value; none or 0:
  a sharp corner): the arc of that radius tangent to both segments rounds
  the corner, the segments shortened by `radius · tan(turn / 2)` on that
  side. A radius at a point where the path runs straight on leaves it
  straight. Refused in words with the corner marked (`places`, points):
  an arc that would run past a whole segment beside it (`the radius at
  the marked corner does not fit: …`), two corners whose arcs together
  need more than the segment between them (`the radii at the two marked
  corners overlap: …`, both marked; arcs that use it exactly meet with no
  line between), a corner where the path turns straight back (`the path
  turns straight back at the marked point: …`). A radius at the first or
  last point (`the first and the last point have no corner: …`), a
  negative radius (`a corner radius cannot be negative: give 0 for a
  sharp corner`) and `start` or `end` with the straight form (`a straight
  curve's ends follow their segments: end conditions belong to a
  spline`) are refused.
- The curve is the feature's curve, its pieces `F7:curve1`, `F7:curve2`,
  ... in order along it (a spline one; the straight form a line per
  segment and an arc per rounded corner), a [curve
  feature's](#curve-features); the design file keeps the definition as
  above (the curve is made again, never stored). The radii are parameters
  of the feature (slots `points.1.radius`, ...).
- A preview of a `curve_through_points` reports its curve under
  `curve_through_points`: `length` (mm), `closed`, `start`, `direction`
  (the unit tangent at the start), `end` and `pieces`; none when it
  failed. The panel's result line and Start, Direction and End markers
  read it.

Code: `core/model/src/features/curve_through_points.rs`
(`CurveThroughPointsDef`, `straight_pieces`), `core/solver/src/fit_spline.rs`
(`fit_spline_through`), `core/model/src/document/datums.rs`
(`preview_through_points_run`). Tests: `curve_through_points.rs` (sharp
corners, an arc in a right-angled and a slanted corner meeting both segments
tangentially, a radius on a straight run, radii that do not fit, overlap, use
a segment whole, a turn straight back, the radius's checks), `fit_spline.rs`
(through every point in space, an end direction, points at one place) and
`core/model-tests/features-curves/src/curve_through_points_4130_tests.rs`
(mock kernel, no sketch for the route: a spline through four construction
points not in one plane followed when one moves, its Pipe made again; ends
Perpendicular to a box's face and to XY, Tangent to a construction plane
followed when the plane moves, refused off it and with the next point along
the normal; a straight path with a radius, a sharp corner at 0, a circle swept
along it, the radius as a parameter made larger, too large and 0; the
refusals; the design file, an edit in reverse order and its undo keeping the
order, the ends and the radii).

### isoparametric_curve

`isoparametric_curve` makes the curves of a face along which one of its
surface's two parameters keeps one value, as 3D curves that follow the
face when it changes:

```json
{"type": "isoparametric_curve", "face": {"body": "F1.b0", "face": "F1:side0"},
 "position": 0.25}
```

- `face`: a face of a body (`{"body", "face"}`); another reference is
  refused (`… a face`).
- `direction` (optional): `u` (the default, left out when saved) holds
  the surface's u parameter, so the curve runs along v (on a cylinder a
  line along its axis); `v` holds v (on a cylinder a circle about its
  axis).
- Exactly one of (`an isoparametric curve needs one of a position, a
  point or a count` otherwise):
  - `position` (a value, 0 to 1): the one curve at that fraction of the
    face's range of the held parameter, 0 at its least; outside 0 to 1 is
    refused (`the isoparametric curve's position must lie from 0 to 1
    across the face`);
  - `point` (`[x, y, z]` in the coordinates of the face's body: the
    feature's component's, or with a link the linked component's, where
    the view's click on the face gives it): the one curve through the
    face's point nearest to it, found again on each recompute, so it
    stays on the face when the face moves;
  - `count` (a value, a whole number from 1 to 100): that many curves
    evenly spaced across the face, at 1 / (n + 1), 2 / (n + 1), ...,
    n / (n + 1) of the range (none on the face's edges).
- `links` (optional): the face's body when it is another component's,
  `{"<body>": {"source": <occurrence path the face was picked at>,
  "target": <path the feature's component is seen at>}}` (an empty path,
  the root, left out), as a construction point's `links` ([Geometry of
  other components](sketch-projections.md#geometry-of-other-components)).
  The body is read in its component and moved into the feature's
  coordinates by the placements at the feature's point of the timeline,
  and so is `point`: the curve runs through the clicked place wherever
  either occurrence puts the face, and follows it when an occurrence
  moves. A position and a count are fractions of the face's own range and
  need no move. Without the link a face of another component's body fails
  the curve (`… belongs to …; a feature works on the bodies of its own
  component`); a link for another body than the face's is refused (`the
  isoparametric curve links a body that is not the one of its face`).
  Moving and copying features and occurrences carries the links as a
  sweep's `body_links`; Save Component as Design freezes a linked body
  outside into a hidden copy in the curve's coordinates and moves `point`
  there with it.
- Reorient Design turns `point` with the coordinates it is in (the face's
  body's component; not a component linked from another file, which does
  not turn), so the curve still runs through the same place on the turned
  face.

The geometry kernel (`Kernel::iso_curves`, `geometry::iso_curves` in
`geometry/src/iso_curve.cpp`) takes the face's surface's own iso curve at
that parameter (an exact line or circle on a cylinder, the face's own
B-spline on a B-spline face, other curves as B-splines within 1e-6 mm)
and cuts it to the face: where its parameter line meets the face's
boundary, keeping the pieces whose middles lie on the face, so a hole or
a notch cuts a curve into pieces. A face split into pieces under one name
spans the range of all of them. A curve that runs nowhere on the face is
refused (`the isoparametric curve there runs nowhere on the face`, the
face painted).

The pieces of all the curves, in order, are the feature's curve
(`F5:curve1`, `F5:curve2`, ...), a [curve feature's](#curve-features):
Project and Intersect take its pieces, and one curve in one piece is a
[path](core.md#paths) as `{"feature": "F5"}`. Curves that do not join are
drawn apart: the `feature_curves` query, and the preview report's `curve`,
give besides `points` (all pieces as one polyline) `polylines`, one
polyline for each run of pieces that join, when there is more than one
(`intersection_curve::curve_polylines`).

Code: `core/model/src/features/isoparametric_curve.rs`
(`IsoparametricCurveDef`), `core/model-base/src/kernel.rs`
(`IsoParameter`, `IsoPlace`, `IsoCurve`), `core/ffi-kernel/src/kernel/intersection_curve.rs`
(`iso_curves`), `geometry/src/iso_curve.cpp`. Tests:
`geometry.iso_curve` (`geometry/tests/test_iso_curve.cpp`: a cylinder's
u curve a line along its axis and its v curve a circle of its radius,
also through a point and on the seam; a B-spline face's curves on the
face within 1e-6 mm, ending on its boundary; a hole cutting a curve in
two; the refusals), `cli.isoparametric_curve`
(`tools/cli/tests/isoparametric_curve.json`: pipes along a u and a v
curve of a cylinder, three evenly spaced, the curves following the
cylinder made taller; a cylinder in a component placed 50 mm off and
turned 30 degrees about Z, the root's u curve through the clicked place
within 1e-6 mm, and following the face when the occurrence moves and
turns), the model's checks with the mock kernel
(`core/model-tests/features-curves/src/isoparametric_curve_tests.rs`: the
linked face, the point moved with it before and after the occurrence
moves, Evenly Spaced and At Position unaffected, the link kept in the
file, the refusals; an At Point curve on the cylinder turned 90 degrees
about X by Reorient Design, its point turned and the line the old one
turned within 1e-6 mm, Undo restoring both).

## Curve features

A curve feature makes one 3D curve and no body: `intersection_curve`,
`helix_curve`, `equation_curve`, `curve_on_face`, `offset_curve`,
`composite_curve`, `curve_through_points`, `isoparametric_curve` and
[`silhouette_curve`](#silhouette_curve) here,
and `blend_curve`, `reference_edges`, a cosmetic weld and a `move` of
curves elsewhere (`FeatureDef::makes_curve`). What they share:

- Every type named above, `blend_curve` and `reference_edges` included
  (`FeatureDef::CURVE_FEATURE_TYPES`, `FeatureDef::curve_feature`), has `"curve_feature": true` in the
  `timeline` query's entry ([Queries](core.md#queries)); the application
  follows that mark (`DocumentSnapshot::Feature::makesCurve`), so these
  are the features it files under Construction, picks in the view and lets
  curve inputs take. A cosmetic weld and a Move of curves make curves for
  the model's inputs but are not marked. The model's test
  `the_application_lists_every_curve_feature_type`
  (`core/model/src/features/mod.rs`) reads `app/browser/DocumentSnapshot.hpp`
  and fails when the application's list of types, for the places that have
  only a type, misses one.
- Trim and Split Face take the curve as their tool where it lies on the
  surface ([trim_surface](sweeps-surfaces.md#trim_surface),
  [split_face](face-features.md#split_face)).

- The curve is the feature's curve (`Extras::curve`), its pieces
  named `F5:curve1`, `F5:curve2`, ... in order along it, run after run when
  it is in several ([Curves in several runs](#curves-in-several-runs)).
- It is a [path](core.md#paths) as `{"feature": "F5"}` (Sweep and Surface
  Sweep paths and guide rails, Pipe, Loft and Surface Loft rails and centre
  line, Pattern on Path, construction planes and points along a path), each
  consumer with its own checks; Project and Intersect take it in a later
  sketch; a 3D sketch takes it as a [linked source](#linked-references-of-3d-sketches).
- It has a light bulb as construction geometry has (`set_feature_visible`;
  View › Show's construction hides it too), the Browser files it in the
  Construction folder, and the [`feature_curves` query](#feature_curves)
  lists it; the view draws it as the construction geometry's lines, and a
  click picks the feature, which path inputs take (`app/COMMANDS.md`,
  "Intersection Curve").
- Its results are not kept in the result store (`store.rs`): the curve is
  made again.
- The `preview` of a curve feature (added or edited) adds its `curve`:
  `{"points": [[x, y, z], …]}` (and `polylines` when its pieces make more
  than one run), the polyline the `feature_curves` query gives the
  finished curve, in its component's coordinates
  (`Document::preview_curve`). A preview that fails (`status` `error`,
  e.g. curves that do not cross) and the previews of other features have
  none.

### Drawn curves follow their shape

The polylines the `feature_curves` query and a preview's `curve` give for a
curve feature (`curve_polyline`, `core/model/src/features/intersection_curve.rs`)
are cut by each piece's shape, as the view cuts the lines of bodies
(`app/view/ViewEdges.hpp`): no step turns by more than 4 degrees or
leaves the curve by more than 0.001 mm. A line is its two ends; a circle,
an ellipse (by its sharpest end) and a helix (by how steeply it rises)
are cut in even steps; a B-spline (a tapered helix, the crossing of two
faces) in even steps over each knot span, as many as that span is found
to turn and bend.

A curve that would take more than 8 192 points is cut with a deviation
four times as large, up to six times, and then its steps are thinned
evenly to that bound: a helix of radius 10 keeps the 0.001 mm up to about
20 turns and the 4 degrees up to about 90, and one of any number of turns
is drawn in at most 8 192 points. Only the drawing is cut so: the curve
itself, which a Sweep or Pipe along it takes as its path, keeps its exact
pieces. The Small circles preference (body meshes) does not apply to these
curves.

Tests: `core/model/src/features/intersection_curve.rs` (a four-turn
helix within 4 degrees and 0.001 mm a step, helices of 20, 90 and
100 000 turns, a line and a short arc, a tapered spiral as a cubic
B-spline and a circle as a rational one).

### Path features far from the origin

The features that chain a path join its pieces' ends within
`curves::join_tolerance` (`core/model-base/src/curves.rs`), so that ends
of short pieces far from the origin stay apart and a gap stays a gap.

- **The tolerance.** `curves::size_tolerance` (1e-6 of the diagonal of
  the box round the pieces' ends, at least 1 mm, plus 1e-11 of their
  distance from the origin), but never less than 1e-6 of their largest
  coordinate up to 0.01 mm (`curves::JOIN_SHARE_LIMIT`, the import's
  default geometric tolerance, reached 10 m from the origin). Within 10 m
  of the origin, ends that meet within 1e-6 of their largest coordinate
  join, so an imported body's edges or an imported sketch's curves whose
  ends meet only within that share make one path; 215 km away it is
  0.01 mm, and pieces 0.05 mm apart there are not joined, while each 10 mm
  line keeps its two ends apart.
- **Where.** The pieces of a path ordered into one chain
  (`path::chain`: Sweep and Pipe paths, guide rails, a Loft's center line,
  rails and sections of edges, a Rib's curves, a Boundary Surface's
  curves, sketch-curve and edge references), a planar sketch's curve taken
  for one listed before it (the same curve twice is one piece), a chained
  selection's neighbours (`"chain": true`), thin walls and a Loft's curve
  sections (`path::wall_chains`), whether a path is closed
  (`curves::is_closed`, also in the mock kernel), whether a Sweep's path
  ends lie in the profile's plane, a Boundary Surface's runs and the order
  of its loop (and the tolerance the kernel's fill gives the chains' ends,
  `geometry/src/surface_fills.cpp`), the check that a 3D sketch's joined
  curves still meet (`spatial_path::pieces`), and the joins of a
  [Composite Curve](#composite_curve).

Tests:

- `core/model-tests/features-sweep/src/far_paths_3563_tests.rs` (mock
  kernel), each at the origin and 215 km from it with 10 mm lines: a Sweep
  along a U listed out of order and chained from its first line; a Pipe
  along a 3D sketch's U, open.
- `path::tests::pieces_far_from_the_origin_chain_by_their_size`
  (`core.model`), and
  `curves::join_tolerance_tests` (`mitcad-model-base`).

## 3D sketch commands

Every `sketch3d.*` command but `sketch3d.create` names its sketch
(`"sketch": "F2"`) and is one edit of the model: a segment or arc with its
new points, attachments, axis or normal alignment, tangency and dimensions
is solved with the support and the sources where they are now and taken
whole, as one undo step named `<what> in <sketch>` (`Add Line in
3DSketch1`; the rows below name each). One that does not solve, or whose
input is invalid, is refused with nothing changed (definition, parameters,
ids, history). The refusal says why in plain words for a person and, in
its detail for agents, names the relations involved (`docs/ui-conventions.md`
"What a message says": shown `3DSketch1: relations of the sketch
contradict each other`, detail `3DSketch1: the relations k2, k7 contradict
each other`, carried as the refusal's `[placed: ...]` tail). Refused
input: a coordinate that is not finite, a segment, radius or spacing of an
arc's ends or of a spline's successive points at most 1e-6 mm, three
Three-Point points on one line, a sense without an axis, a field of
another mode, a driving spline length. Consistent redundant relations are
kept with one warning (`a relation is redundant: ...`, its detail `k7 is
redundant: ...`) and take no freedom; the query marks them `redundant`.

- **Point inputs.** `[x, y, z]` (a new point, fixed by nothing: its
  coordinates only start the solve; a coordinate may be an expression,
  [below](#coordinates-written-as-expressions)) or `"p3"` (an existing
  point, which joins the new curve to it); `[x, y]` is refused, as is a
  curve's id where a point is wanted.
- **Results.** A command's result gives the ids it made: `entities` (new
  points and curves in the order they were made), `points`, `curves`,
  `constraints`, `dimensions`, `parameters` (created for new driving
  dimensions), `removed` (when anything was removed), `made` (the main
  item: the line, arc, circle, spline, point, relation or dimension) and
  `status` (as the `sketch3d` query's); take ids from there or from the
  query.
- **Values** follow [Values](core.md#values); a new driving dimension gets
  a model parameter owned by the sketch, or binds the named parameter
  given.

### Drawing in a 3D sketch

| Command | Fields | Result |
|---|---|---|
| `sketch3d.create` | `support` (default `xy`; `xz`, `yz`, a construction plane `"F5"` or a planar face `{"face", "body"}`: the face's frame is stored in it as `placed`, [Support, frame and values of a 3D sketch](#support-frame-and-values-of-a-3d-sketch)), `name` (optional) | `uid`, `name` (`3DSketch1`) |
| `sketch3d.add_point` | `at` [x, y, z] (its coordinates may be expressions; a point id is refused), `source` (optional: a [linked source](#sources-of-linked-references): a source point the point is attached to, a source curve it is put on, a face of a body it lies on, a construction point), `fixed` (default false: a Fix where it is) | `made` the point; `Add Point` |
| `sketch3d.add_line` | `start`, `end` (point inputs), `construction`, `axis` (`x`, `y` or `z`: the line stays along that frame axis) and `sense` (`positive`, the default, or `negative`: from start to end), `length` (a driving true length), `offsets` ([dx, dy, dz]: driving signed offsets from start to end, `null` leaves one free), `frame` (a rotated plane's frame: `axis` and `offsets` along its x, y and normal, [Shapes and lines on a rotated plane](#shapes-and-lines-on-a-rotated-plane)), `start_source`, `end_source` (as `add_point`'s `source`), `start_extension`, `end_extension` (values, zero or more: [Lines past their points](#lines-past-their-points)) | `made` the line, `start`, `end`, with an extension `through`; a new end starts where the axis and length or the offsets put it; `Add Line` |
| `sketch3d.add_arc` | `mode`: `three_point` (`through` [x, y, z]: a position the arc passes, not stored), `center` (`center` point input, `normal` [x, y, z], or `normal_axis` alone for an axis's direction; a new end is placed on the arc's circle) or `tangent` (`from`: the line, arc or spline whose end `start` is; the arc continues it tangentially, in the plane of that tangent and `end`, with a `tangent` relation); `start`, `end` (point inputs), `construction`, `normal_axis` and `normal_sense` (`Keep Plane`: the normal along a frame axis), `radius`, `arc_length` (driving), `start_source`, `end_source` | `made` the arc, `center`, `start`, `end`; it runs counter-clockwise about its normal from start to end; `Add Arc` |
| `sketch3d.add_circle` | `center` (point input), `radius` (value), `normal` [x, y, z] or `normal_axis` (with `normal_sense`: kept along that axis), or `plane` (`xy`, `yz` or `zx`: bound to the plane square to that axis; or a rotated plane's frame: its normal held along the frame's normal), `through` (existing points held on it), `dimension` (default true: a driving radius dimension; false: the radius is a plain number and only starts the solve), `diameter` (the dimension and `radius` a diameter), `construction` | `made` the circle; `Add Circle` |
| `sketch3d.add_spline` | `points` (point inputs), `degree` (left out: a cubic through the points, chord-length parameters; given: a B-spline by these control points, clamped uniform knots, weights 1), `closed` (fit points only: periodic through the first point), `ends` ([start, end] of an open fit-point spline: `natural`, the default, or `free`), `construction` | `made` the spline, `spline_points` its points in order; a fit-point spline's hidden control points are the solver's, not addressable; `Add Spline` |
| `sketch3d.add_ellipse` | `center`, `major` (point inputs: the end of the major axis, a new one put in the plane through the centre), `minor_radius` (mm, where the solve starts), `plane`, `major_value`, `minor_value` (driving major and minor radius dimensions), `construction` | `made` the ellipse; `Add Ellipse` |
| `sketch3d.add_rectangle` | `mode`: `two_point` (`a`, `b`: opposite corners), `center` (`center`, `corner`) or `three_point` (`a`, `b`: the first side, `c` [x, y, z]: a place of the opposite side); `plane`; `width`, `height` (driving lengths of the first and second side); `construction` | `made` the four lines counter-clockwise about the plane's axis from the lower left corner (in the plane's own first and second axis), `corners` the four points, `center` (a centre rectangle's), `construction` (its diagonal), `relations`; `Add Rectangle` |
| `sketch3d.add_polygon` | `center`, `vertex` (the first corner of an inscribed polygon, an existing point too; the middle of the first side of a circumscribed one, a place), `sides` (3 to 256), `inscribed` (default true), `plane`, `radius` (driving radius of its circle), `construction` | `made` its sides, `corners`, `center`, `construction` (its circles), `relations`; `Add Polygon` |
| `sketch3d.add_text` | `text`, `at` [x, y, z] (the anchor, a place), `plane`, `height` (a plain number, mm); `frame` [x, y, z] (the frame's opposite corner, a place: a text in a frame), `angle`, `font`, `bold`, `italic`, `align`, `valign` | `made` [`t5`], `texts`; `Add Text`. A 3D sketch's text has no path, and no command edits it after it is made |

#### Lines past their points

`sketch3d.add_line` with `start_extension` or `end_extension`
makes one line that runs on past `start` and past `end`, along the
direction from one to the other. From `[0, 0, 0]` to `[50, 0, 0]` with 3 and
7 it is 60 mm long, from `[-3, 0, 0]` to `[57, 0, 0]`.

- Where a value is given, the point of `start` or `end` stays a point of its
  own, with its source, held on the line by a `point_on` relation, and the
  line's end is a new point. The driving dimension `extension` (`line`,
  `end`: `start` or `end`, `point`) holds how far the line runs on past the
  point: zero or more, changed by `sketch3d.set_dimension`. The line follows
  when a source moves. The number 0 is as if the field was left out.
- The result's `start` and `end` are the line's ends; `through` gives the two
  points of the request, which are the line's ends where it has no extension.
- `axis` holds the line; `offsets` are between the two points. `length` is
  too, along `axis`, as an `offset` dimension; without `axis` it is refused
  with an extension.
- Refused, with the sketch as it was: a negative value, and two points at one
  place.
- Trim and Extend drop the dimension when the line no longer has the point
  and that end. Break keeps it on a construction line over the whole length,
  as it keeps a `length`. Turned back into a planar sketch, it becomes a
  `distance`, or goes when it is zero.

#### Coordinates written as expressions

A 3D sketch's drawing commands take coordinates written as expressions as
the planar ones do ([core.md](core.md), "Point coordinates as
expressions"): a new point's `[x, y, z]`
coordinate is a number (millimetres in the sketch's frame) or a text, an
expression of the document's parameters read as a dimension's value is
(`["w", 0, "h / 2"]`). The fields: `sketch3d.add_point`'s `at`, and the
point inputs of `sketch3d.add_line`, `sketch3d.add_arc` (`start`, `end`, a
centre arc's `center`), `sketch3d.add_circle`, `sketch3d.add_spline`,
`sketch3d.add_ellipse`, `sketch3d.add_rectangle` and
`sketch3d.add_polygon`.

- **Held by Offset dimensions.** The expression is evaluated when the
  command runs and the point is drawn there; a driving `offset` dimension
  (the signed `b - a` along the frame's X, Y or Z) from the sketch's origin
  point to the new point holds it there, with the text as its value, so
  that changing a parameter it uses moves the point at the next
  recompute. A number coordinate stays free.
- **The origin point** is a point attached to the sketch's origin (an
  `attach` relation with the source `"origin"`): the first such point the
  sketch has (a line's start given `"start_source": "origin"` is one), or
  a new one made in the same edit.
- **Which point:** the point the command made at the input, also where
  the tool moved it (a line's end put on its `axis` or `offsets`, a centre
  arc's end on its circle).
- **Result:** as other edits (the dimensions in `dimensions`, new
  parameters in `parameters`, the origin point among `entities` when it
  was made), and, when a coordinate was written as an expression,
  `inputs` (the point at each point input; `null` where none, a spline's
  `points` as a list) and `coordinates` (`[{"point": "p2", "axis": "x",
  "dimension": "k3", "expression": "w", "parameter": "w"}]`). A command
  with numbers only answers without `inputs` and `coordinates`.
- **Refused in words**, the sketch as it was: an expression that does not
  evaluate (`at.x: …`); a text where the command makes no point of its own,
  a place only: a three-point arc's `through`, a three-point rectangle's
  `c`, a circumscribed polygon's `vertex`, a text's `at` and `frame`
  (`through: the command makes no point of its own there, so its
  coordinates cannot follow parameters: give numbers, and dimension a point
  afterwards`); `sketch3d.add_point`'s `at` given as a point id. On a point
  that is also fixed or attached the solve refuses a contradiction, or
  lists the redundant dimension in `status`'s `redundant`.

Code: `core/sketch/src/spatial_inputs.rs` (`SpatialDrawnInputs`), read by
`core/model-api/src/sketch3d.rs`. Tests:
`core/model-tests/sketch-points/src/sketch_expression_points_1912_tests.rs`.

#### Shapes on a frame plane

The SKETCH tab's circle, ellipse, rectangle, polygon and text tools draw
in a 3D sketch on a frame plane, `plane` `xy`, `yz` or `zx` (the plane
square to Z, X or Y), through the first point given; new points of the
shape are put in that plane. Each command is one undo step with all it
makes, or refused with nothing changed; `sketch3d.add_circle` with `plane`
(and `through`) is the circles' command. What they store, as the planar
tools make them, in the shape's plane:

- A rectangle or a polygon is lines through points with the planar
  relations as **in-plane** relations of its plane (`in_plane` with
  `normal`: `x`, `y` or `z`, the axis square to the plane; a converted
  sketch's are `z` and leave it out): a 2-point or centre rectangle's
  sides `horizontal` (along the plane's first axis: X of XY, Y of YZ, Z of
  ZX) and `vertical` (along its second: Y, Z, X), a 3-point one's
  `perpendicular`, a centre rectangle's construction diagonal with the
  centre at its `midpoint`; an inscribed polygon's corners `coincident`
  with its construction circle (bound to the plane) and its sides
  `equal`, a circumscribed one's sides `tangent` to the inner circle and
  its corners on the outer one. One `plane_bound` relation (`points`,
  `normal`) keeps the shape's points in one plane square to that axis:
  their coordinates along it stay equal, wherever the plane is. So a
  shape has the planar shape's freedoms and one more, its plane's place;
  nothing is redundant.
- A circle on a plane is bound to it (`plane` {`axis`, `sense`}). An
  ellipse (or an elliptical arc) is plane-bound with `normal` (`z` when
  left out): its major point and an arc's ends stay in the plane through
  its centre, and its **minor radius is solved**: `minor_radius` is where
  the last solve left it, a `point_on` relation holds a point on the
  ellipse, and the dimensions `major_radius` and `minor_radius`
  (`{"type": "minor_radius", "curve": "c5"}`) drive it. The `sketch3d`
  query's `geometry` of an ellipse is `major`, `minor` and `normal`.
- A text is the planar text in its plane at `z` along its `normal`, its
  `at` and frame in that plane's coordinates; a framed text's frame is a
  construction rectangle of the plane whose corner, x corner and y corner
  it follows. The query lists each text with `id`, `plane` (`XY`, `YZ`,
  `ZX`) and its `outline` (polylines of local points, laid out with the
  kernel's fonts), or `outline_error`. `sketch3d.remove` deletes a text by
  its id (`t5`); its frame stays.

Deleting a shape's line leaves its corners while other lines use them;
a point only a `plane_bound` relation lists goes with the last curve that
used it, and the relation goes when fewer than two points are left.

#### Shapes and lines on a rotated plane

The drawing tools' placement plane rotates freely (app/COMMANDS.md "3D
sketch drawing tools"); what they draw on it is stored with the rotated
plane's **frame** `{"x": [x, y, z], "normal": [x, y, z]}` (local
directions: `x` in the plane, `normal` across it, `y = normal × x`; made
unit and square, `x` taken across the normal; refused when they have no
length or `x` lies along the normal). The frame gives the plane's
directions only: the shape's own points place it, and the sketch's frame
never changes.

- `sketch3d.add_circle`, `add_ellipse`, `add_rectangle`, `add_polygon`
  and `add_text` take the frame as their `plane` in place of `xy`, `yz`
  or `zx`. The shapes are what the frame planes' are (above) with the
  frame's x and y as the plane's first and second axis: a rectangle's
  sides `horizontal` along x and `vertical` along y, its points kept in one
  plane square to the normal. A circle's normal is free, held along the
  frame's normal by a `normal_along` relation; an ellipse stores
  `frame` beside `normal`; a text stores `frame`, its `at`, angle and
  frame in the frame's x and y and `z` along its normal (the query's
  `plane` says `rotated`).
- `sketch3d.add_line` takes `frame`: its `axis` (with `sense`, Keep Axis
  and Axis and Length) and `offsets` are then along the frame's x, y and
  normal, stored as an `align_along` relation and `offset_along`
  dimensions.

| Relation or dimension | Fields | Rows |
|---|---|---|
| `in_frame` | `relation` (a planar relation, as `in_plane`'s), `frame` | the planar relation on the points' coordinates along the frame's x and y (the solver's rotated planes, `SpatialSystem::add_in_plane_frame`) |
| `frame_bound` | `points`, `frame` | their coordinates along the frame's normal equal the first's (one each but the first) |
| `align_along` | `line`, `direction` (unit), `sense` | the line along the direction, anywhere (2), its sense validated as `align`'s |
| `normal_along` | `curve` (an arc or circle with a free normal), `direction` (unit) | its normal along the direction, either way (2) |
| `offset_along` (dimension) | `a`, `b`, `direction` (unit) | `(b - a).direction - value` (1), signed |

`in_frame` relations come with the shapes only (`sketch3d.add_constraint`
refuses them, as `in_plane`); the others can be added to any sketch. A
sketch with them turns back into 2D only where its geometry lies in the
sketch plane: they go with it as another frame plane's do, a tilted
ellipse, a text on a rotated plane and a circle's normal held across the
sketch's normal are named. Tests:
`core/model-tests/api/src/sketch3d_tests.rs`
(`shapes_on_a_rotated_plane_are_solved_saved_and_read_again`: a circle, a
rectangle, an ellipse, a polygon, a text and lines along the frame's axes
solved, saved and read again).

#### The application's drawing tools

The drawing tools of the application (app/COMMANDS.md "3D sketch drawing
tools") send these commands as an API client would: a Line's typed Offsets
as `offsets` (a field not typed `null`, a typed 0 kept as a driving 0),
Axis and Length as `axis`, `sense` and `length`, Keep Axis as `axis` and
`sense`, Keep Plane as `normal_axis` and `normal_sense`, a snap's source as
`start_source`, `end_source` or `source`; what a curve's command does not
take follows it in the same undo step, merged with `merge_undo` (`Add Line
in 3DSketch1`): an attachment of a spline point or an arc's centre
(`sketch3d.attach`), a relation of a new point with the sketch's own curve
(`point_on`, `midpoint`), an offset typed for an arc's or a spline's point
(`sketch3d.add_dimension` of type `offset` from the point before it). No
command is only the tools'. The 3D Sketch Palette's Text Height is a plain
field that evaluates what is typed once. Tests:
`core/model-tests/api/src/sketch3d_tests.rs`
(`the_drawing_tools_commands_make_one_step_each`: offsets with an explicit
zero, Axis and Length, a free end's two degrees of freedom, a merged Point
on Curve undone as one step, a spline point's offset, a Center Point Arc
with Keep Plane, radius and arc length) and CLI `sketch3d_tools` (the same
on the geometry kernel with a Midpoint snap of a box edge that follows the
box).

### Relations and dimensions of 3D sketches

| Command | Fields | Result |
|---|---|---|
| `sketch3d.add_constraint` | `constraint`: as in the definition without `id`: `coincident` (`a`, `b`: points), `fix` (`point`; `at` left out: where it is now), `attach` (`point`, `source`), `on_face` (`point`, `source` a face), `align` (`line`, `axis`, `sense`), `point_on` (`point`, `curve`: a line between its ends, an arc's full circle, a spline within its range), `midpoint` (`point`, `curve`: a line or an arc), `tangent` (`a`, `b`: curves, `at`: their shared point; `sense` left out: taken from the geometry and then kept), `equal` (two lines' lengths or two arcs' or circles' radii), `normal_align` (`curve`, `axis`, `sense`: an arc's or circle's free normal), `on_sketch_plane` (`points`: their elevation groups join the sketch's one On Sketch Plane relation), the [3D relations](#3d-relations-and-dimensions) `parallel`, `perpendicular`, `symmetric`, `concentric`, `curvature` and `on_plane`, a rotated plane's `align_along` and `normal_along`, and the relations of control polygon segments `segment_align`, `segment_align_along`, `segment_parallel`, `segment_perpendicular`, `segment_equal` ([sketch-constraints.md](sketch-constraints.md), "Constraints on control polygon segments") | `made` the relation (the On Sketch Plane relation it joined); `in_plane` and `in_frame` relations are a converted sketch's and the shapes' only and refused; `Add Constraint` |
| `sketch3d.add_dimension` | `dimension`: as in the definition without `id` and `value`: `length` (`line`), `offset` (`a`, `b`: points, `axis`: the signed `b - a`), `offset_along` (`a`, `b`, `direction`), `radius`, `diameter`, `arc_length` (`curve`), `major_radius`, `minor_radius` (`curve`: an ellipse), `spline_length` (`curve`: driving or driven), `angle` (`a`, `b`: two lines, or a line and an arc or circle whose normal is the direction, or two normals; radians strictly between 0 and pi, a person's value in degrees; no intersection implied), `tangent_magnitude` (`curve`: an open spline, `end`: `start` or `end`; `abs(C'(t))` in its parameter, the stored tangent's length, mm; a fit-point spline's end must be free or held by a tangency or curvature continuity), `segment_length` (`segment`), `segment_angle` (`segment`, `to` as for Parallel), `extension` (`line`, `end`: `start` or `end`, `point`: a point on the line; how far the line runs on past it, zero or more); `value` (default: what it measures now), `driven` (default false; a driven one takes no `value`; it gets a read-only reference parameter `d<n>`, [below](#driven-dimensions-of-a-3d-sketch)) | `made` the dimension; a driving one's value is a parameter owned by the sketch, or the named parameter given; `Add Dimension` |
| `sketch3d.set_dimension` | `dimension` (`k3`), `value` | a number or expression changes its own parameter, a parameter's name binds it to that parameter, `name = expression` renames its parameter and sets it; a value that uses the dimension's own parameter keeps that parameter as a user parameter, and its bare name only moves it there (result `user_parameters` and `notes`, as `sketch.set_dimension`'s; see [Values](core.md#values)); a driven one becomes driving; `Edit Dimension` |
| `sketch3d.set_driven` | `dimension`, `driven` (default true) | driven: it only measures, its parameter goes when nothing else uses it; driving: at its measured value; `Make Driven` or `Make Driving` |
| `sketch3d.set_construction` | `curves`, `construction` (default true) | `Construction` |
| `sketch3d.fix` | `points`, `fixed` (default true) | Fix where each point is now; `fixed: false` (Unfix) removes the Fix only, an attachment stays (`removed`); `Fix` or `Unfix` |
| `sketch3d.release_from_plane` | `points` | their elevation groups (coincident points, a plane-bound curve's points) leave the On Sketch Plane relation, which goes when it is empty; `released`: the representatives taken out; `Release from Plane` |
| `sketch3d.release_plane` | `curves` (plane-bound arcs and circles, as a converted sketch has them) | the normal starts along its axis and is free from then on; `Release Plane` |

#### 3D relations and dimensions

| Relation | Fields | Rows and freedom |
|---|---|---|
| `parallel` | `a`, `b`: each a line (its direction from start to end) or an arc or circle (its normal) | parallel either way, with no intersection implied: two rows |
| `perpendicular` | `a`, `b` as `parallel` | at right angles, no intersection implied: one row |
| `symmetric` | `a`, `b` (points), `plane` | the points mirrored across the plane: their middle on it and the line between them along its normal (three rows) |
| `concentric` | `a`, `b` (arcs or circles), `normal` (default true) | one centre (three rows; none when they share the centre point) and, with `normal`, parallel planes (two rows); `"normal": false` keeps the centre only |
| `curvature` | `a`, `b` (a spline and a line, an arc or a spline), `at` (the point where the spline ends and they join), `sense` (as a tangency's) | curvature continuity (G2): the tangency's rows and equal curvature vectors across the tangent (two rows); the spline's end then is held as by a tangency (its tangent handle drags, a natural end's curvature rows go); a cubic through fit points takes the rest from its next fit points |
| `on_plane` | `points`, `plane` | each point on the plane (one row each; it slides on it) |

A relation's `plane` is `{"frame": "z"}` (the plane of the sketch's frame
square to that axis, through its origin: `z` is the sketch plane, `x` its
YZ plane and `y` its ZX plane), `{"construction": "F3"}` (a construction
plane of the sketch's component before it), `{"face": {"body": "F2.b0",
"face": "F2:top"}}` (a planar face of a body before the sketch, of
another component through `occurrence` and `context` as the linked
references' sources) or `{"sketch": "F4"}` (another sketch's plane: a
planar sketch's, or a 3D sketch's XY plane). A plane outside the sketch
is found before each solve where it is now (`SpatialInputs::surfaces`), so
the points follow a moved plane; one that is not found fails the sketch
with a reference failure, its face painted; a later feature as the plane
is refused as a link cycle. `sketch3d` lists the relation with its
`plane`.

The solve measures a spline's length with the formula a driving one holds
(Gauss-Legendre quadrature of `abs(C')` on its knot spans), so a driving
length measures its value.

Errors in words: `a parallel relation takes two lines, or a line and an
arc or circle (its normal)`, `an angle between two directions must be
greater than 0° and less than 180°; make them parallel instead`, `a
tangent magnitude needs a spline end that is free or tangent: a natural
end has its tangent already`, `the plane of a relation was not found`, `a
driving dimension uses a driven dimension of the sketch that it moves
itself (a circular dependency)`; ids only in the agents' detail. The
refusals of Parallel, Perpendicular, Angle and the segment relations are
one whole text per relation (`an angle needs two different curves`, `an
equal relation takes a control polygon segment with a line or another
segment`), never the relation's word put into a shared text, so each
translates as a whole.

Tests: `core/sketch/src/spatial_relations_tests.rs` (each relation and
dimension: solve, drag, redundant and contradicting ones, the file form),
`core/model-tests/api/src/sketch3d_relations_tests.rs` (planes outside the
sketch followed when they move, saved and read again; a driven
dimension's reference used by a driving one; curvature, concentric and
tangent magnitude through the commands), the solver's rows in
`core/solver/src/spatial.rs`.

#### Driven dimensions of a 3D sketch

Every driven dimension has a read-only reference parameter (`reference` in
the definition and the query, commented `3DSketch1 offset (driven)`), set
from what it measures by each recompute; the features after the sketch use
it as a planar sketch's ([Values](core.md#values)). A driving dimension of
the same sketch may use it in its expression (`d4 / 2`): the sketch is then
solved in stages, first with those driving dimensions held as driven so the
driven ones measure without them, then whole with the measured values,
again until the driven values stay where they are (a chain settles in as many
solves as it is long). One that moves what it uses never settles and is
refused as a circular dependency, naming the dimensions in the agents'
detail. Another value of the sketch (its patterns' distances and angles
too) cannot use it, as in a planar sketch.

### Linked references of 3D sketches

A 3D sketch's points follow geometry from outside it through linked
reference records, kept in its definition and found again before every
solve: an **attachment** (`attach` relation) holds a point at a source
point; a **reference curve** (`reference` curve) is a source curve that
points lie on (`point_on`) or at the middle of (`midpoint`), one record per
source and occurrence, reused by every point put on it; an **On Face**
relation (`on_face`) holds a point on a face
([below](#points-on-faces-of-3d-sketches)).

| Command | Fields | Result |
|---|---|---|
| `sketch3d.attach` | `point`, `source`, `projected` (default false; refused for a face) | a source point: an attachment; a source curve: a Point on Curve relation on its reference curve, made or reused (`reference`); a face: an On Face relation; `made` the relation; `Attach`. Refused: a point attached to a source point already (Detach first), whatever the new source; a point on a reference curve or a face attached to a source point; the same curve or the same face twice. A point may lie on several faces (on two it slides along where they meet) |
| `sketch3d.include` | `source` (a curve), `projected` | `made` the reference curve, `reused` (true when the sketch had it); `Include` (`Project` when projected) |
| `sketch3d.replace_reference` | `item` (an attachment `k3`, a reference curve `c7` or an On Face relation `k4`), `source` | the record follows another source of the same kind (a point for an attachment, a curve the sketch has no record of yet for a reference curve, a face for an On Face relation); what uses it stays; refused with nothing changed when the new source is not eligible or the sketch does not solve with it; `Replace Reference` |
| `sketch3d.detach` | `points` | removes each point's attachment, its Point on Curve and Midpoint relations with reference curves (a reference curve nothing uses any more goes with them) and its On Face relations; the point stays where it is, free as far as the other relations allow (`removed`); `Detach` |

`sketch3d.add_point`'s `source`, `sketch3d.add_line`'s and
`sketch3d.add_arc`'s `start_source` and `end_source`, an `attach` relation
of `sketch3d.add_constraint` and an `on_face` relation (`{"type":
"on_face", "point": "p3", "source": {...}}`) take every source: a curve
source puts the point on the curve, a face on the face. A record nothing
uses any more goes with its last user (also when its last relation is
removed or its last point deleted).

**Modes.** A record is included in true 3D (`include`, the default: a
vertex keeps its elevation), or with `"projected": true` projected along
the sketch's normal onto its plane (`project`, as a planar sketch's
Project makes it; a curve seen end on, which projects to a point, is
refused as a reference curve). A face is always in true 3D.

**In the query.** The `sketch3d` query lists the records in `references`:
[{`id` (`k3` or `c7`), `kind` (`point`, `curve`, or `face` for an On Face
relation), `source`, `body`, `occurrence` (the link's source path), `mode`
(`include` or `project`), `users` (the attached point, the relations with
the reference curve, or the point on the face), `status` (`ok`, `failed`
with its `message`, or `unknown` when the last evaluation stopped before
it)}]; an On Face relation is in `constraints` too.

A 3D sketch's points and curves are sources too: of later 3D sketches, and
of a later planar sketch's `sketch.project` (`{"sketch": "F3", "curve":
"c4"}`, linked), which follows the 3D sketch's edits. An Intersection
Curve takes a 3D sketch's curves too ([3D sketch curves as
paths](#3d-sketch-curves-as-paths)).

Tests: `core/sketch/src/spatial_tests.rs` (the sources' written forms, the
records' kinds and reuse, `linked_sources_round_trip_and_keep_their_kind`),
`core/model/src/spatial_links_tests.rs` (W12: an edge's middle, start and a
point on it follow a resized body, records reused, replaced with undo and
redo, detached, saved and read again, a lost source; a turned support
including and projecting; W13: another sketch's line end and circle
followed, a planar sketch projecting a 3D spline; W14: another component's
vertex and edge through its occurrence, moved and edited, link cycles
refused), `core/model-tests/api/src/sketch3d_tests.rs` (the commands and
the query's records, saved and read again), CLI `sketch3d_links` (W12 on
the geometry kernel), `core/model-tests/features-construction/src/point_offset_tests.rs`
(a 3D sketch line linked to construction points, its Pipe made again when
they move) and `app/tests/sketch3d_model.cpp` (a construction point source
in words).

#### Sources of linked references

Written `"origin"` (the frame's origin) or an object named by its keys:

- `{"body": "F2.b0", "vertex": "V{...}"}`: a point;
- `{"body": "F2.b0", "edge": "E{...}"}`: a curve; with `"at": "start"`,
  `"end"` or `"middle"` a point (the middle halfway along it by length,
  the midpoint the planar body-midpoint snap uses: it stays the middle
  when the edge changes);
- `{"body": "F2.b0", "face": "F2:side(c1[c4,c2])"}`: a face (no `at`),
  for an On Face relation;
- `{"sketch": "F3", "point": "p2"}`: a point of another sketch, planar or
  3D;
- `{"sketch": "F3", "curve": "c4"}`: a curve of another sketch, planar or
  3D; with `at` a point of it;
- `{"feature": "F5"}`: the curve of a feature that makes one (a [curve
  feature](#curve-features)); with `at` a point of it. Another feature is
  refused (`… makes no curve`);
- `{"datum": "F7"}`: a construction point, a point (`kind` `point` in
  `references`); it takes no `at`, and a route made of the sketch's lines
  follows the point when it moves, a Pipe along the route made again along
  it. A source that names anything but a construction point is refused
  (`… is not a construction point`). Converted to a planar sketch, it
  becomes the projection of the point.

A source of the sketch's own component comes before the sketch in the
timeline (a later one is refused; one that uses the sketch, directly or
through other features, is refused as a link cycle: `F7 (F7) uses this 3D
sketch: a reference to it would make a link cycle`). Geometry of another
component is seen through its occurrence, as a planar projection's: in a
command give `"occurrence": "O1/O3"` (and `"context"`, as `sketch.project`
takes them) in the source, and the record keeps the `link` made from them
(`{"source": "O1/O3", "target": ...}`, none for the sketch's own
component); it follows that component's changes and the occurrences'
placements. A vertex or an edge renamed by a sketch change is found again
when that is unambiguous (a warning says so); an edge name that matches
several edges is refused (name one with `#k`). A lost source (a deleted or
suppressed feature, an entity gone from its sketch, a 3D sketch that does
not solve, a face gone) fails the sketch as a `reference` failure naming
the relation, keeping its definition: no point is silently detached and no
last geometry is kept.

Code: `SpatialSource` (`core/sketch/src/spatial.rs`), `source_geometry` in
`core/model/src/features/spatial_sketch.rs`, the 3D sketch's linked-point
snap (`Sketch3dController::addPickedCandidates`).

#### Points on faces of 3D sketches

A point of a 3D sketch (a line's or an arc's end, a spline's fit or
control point, a free point) may lie on a face of a body: an On Face
relation, the face's linked reference record, kept in the definition and
found again before every solve like the other records. The relation takes
one degree of freedom: the point keeps two to slide on the face.

- A face whose surface is a plane, a cylinder, a cone, a sphere or a
  torus is solved in closed form, on its whole surface (the row is the
  signed distance to it).
- Any other face (a B-spline surface, a surface of revolution, an offset
  surface) is solved through the kernel's closest-point projection: the
  point is put on the plane that touches the face at its nearest point,
  and the solve is repeated from the projection of the solved point until
  the point lies on the face itself within 1e-6 mm (a point that does not
  reach it in 16 rounds fails the sketch as `not_converged`).

The relation counts in the solve's redundancy and conflicts as the others
do: a point fixed on the face makes it `redundant` (kept, said), one fixed
off it is a `conflict` refusing the edit. When the face moves (its
feature's parameter, an earlier feature edited, the occurrence moved),
the point follows on the next solve.

Tests: `core/solver/tests/spatial/spatial_surfaces.rs` (the closed forms, DOF,
a moved surface, redundancy and conflict), `core/model/src/spatial_faces_tests.rs`
(a line end on a planar face determined by two offsets and following a
parameter change, a free point's two freedoms, Detach and Undo, saved and
read again, a lost face; points on a cylinder, a sphere and a free-form
face; a redundant and a contradictory relation; a converted sketch on a
face) and CLI `sketch3d_faces` (a line end on a cylinder of another body,
piped; the cylinder widened, the end and the pipe follow; its face lost).

### Editing 3D sketches

| Command | Fields | Result |
|---|---|---|
| `sketch3d.remove` | `items` (`p3`, `c4`, `t5`, `k5`), `dependents` (default false) | relations and dimensions, then curves (with their own relations; their points stay where another curve or relation uses them), then points; a point that a curve or relation not listed uses is refused naming them, unless `dependents`; a relation that only lists a point in a plane (`on_sketch_plane`, `on_plane`, a plane-bound shape's) is no use of it: the point leaves its list and the others stay. A text goes by its id (its frame stays); a pattern's `k<n>` removes the pattern and leaves its copies, unbound; deleting a pattern's original deletes its copies ([Mirrors and patterns](#mirrors-and-patterns-in-a-3d-sketch)); deleting a curve a later feature's path lists is refused (`Pipe1 would no longer work: ...`); `Delete` |
| `sketch3d.drag` | `points` [{`point`, `to` [x, y, z]}], `tangents` [{`curve` (an open fit-point spline), `end` (`start` or `end`), `to` [x, y, z]: the wanted end tangent C'(t), the spline's parameter running from 0 to 1}] (a tangent handle's drag, at an end that is free or held by a tangency; a natural end is refused), at least one of the two; `preview` (default false; the command's own field, also inside a script step) | pulls the points and the end tangents toward the targets as far as the relations allow (soft goals: no relation is stored; a tangent reached is kept with the spline as its `tangents`), one undo step `Drag in 3DSketch1`; `preview`: only `points` (every point where it would go), `curves` (each curve's `geometry` as the query gives it, where the drag would take it) and `status`, nothing changes and no step is left |
| `sketch3d.fillet` | `sketch`; `a`, `b` (two lines that share an end: their corner) and/or `points` (corners: points where exactly two ordinary lines end; construction lines are rounded by naming them); `radius` (value: a number, a parameter's name or an expression) | one undo step `Fillet in 3DSketch1` for all the corners; `made` the arcs, `fillets` [{`corner`, `lines` [first, second], `arc`, `center`, `tangent_points` [on the first line, on the second], `corner_lines` (the two construction lines to the corner), `full_lines` (construction lines that took the lines' segment relations)}], `dimension` (the radius dimension), and the edit's `entities`, `points`, `curves`, `constraints`, `dimensions`, `parameters` and `status` |
| `sketch3d.trim` | `sketch`; `curve` and `at` ([x, y, z], a place on or near the piece), or `pieces` [{`curve`, `at`}]; `preview` | removes each piece up to the nearest cuts on either side, one undo step `Trim in 3DSketch1`: [Editing curves in a 3D sketch](#editing-curves-in-a-3d-sketch) |
| `sketch3d.extend` | `sketch`, `curve`, `at` (nearest to the end); `to` (`{"construction": "F3"}`, `{"face": {"body", "face"}}`, `{"sketch": "F4"}` or `{"frame": "z"}`; the next curve when left out); `preview` | `Extend in 3DSketch1`: [Editing curves in a 3D sketch](#editing-curves-in-a-3d-sketch) |
| `sketch3d.break` | `sketch`, `curve`, `at` ([x, y, z] or a point `p3`); `mode` (`crossings`, the default, or `point`); `preview` | splits it and keeps every piece, `Break in 3DSketch1`: [Editing curves in a 3D sketch](#editing-curves-in-a-3d-sketch) |
| `sketch3d.offset` | `sketch`, `curves`, `distance` (value); `toward` ([x, y, z]), `corners` (`sharp`, the default, or `round`); `preview` | a copy of a chain in its plane, `Offset in 3DSketch1`: [Editing curves in a 3D sketch](#editing-curves-in-a-3d-sketch) |

Cut is a copy (`sketch_fragment`) and then `sketch3d.remove` of the same
items ([Copy and paste of 3D sketch
geometry](#copy-and-paste-of-3d-sketch-geometry)).

#### Fillet of 3D sketches

`sketch3d.fillet` rounds the corner between two lines of a 3D sketch that
share an end with a tangent arc of a radius, the bend of a tube route.

- **What a corner becomes.** Both lines are trimmed back to the tangent
  points: they keep their ids, their direction (start and end stay in
  their order) and their other relations (an alignment, a tangency at the
  far end). A tangent arc of the radius in the lines' plane joins them,
  counter-clockwise about its normal from the tangent point on the first
  line to the one on the second, with two `tangent` relations (the first
  line and the arc, the arc and the second line) and a driving `radius`
  dimension. The corner point stays where the lines' extensions meet, with
  its own relations and dimensions (a Fix, an attachment, offsets typed for
  it): two construction lines run from the tangent points to it, the first
  `tangent` to the first line (in line with it) and both `equal`, which
  together hold it there with nothing redundant. What took a line as a
  segment to the corner, its `length` dimension, an `equal` of lines, a
  `point_on` or a `midpoint` relation, moves to a construction line between
  the line's other end and the corner, so that a typed length keeps
  measuring to the corner. In-plane relations of a converted sketch stay on
  the trimmed line. Construction lines make a construction arc.
- **Several corners.** Corners are rounded in the order given, `a` and `b`
  first: the first arc gets the radius dimension, the others are `equal` to
  it, so one value sets them all. A corner given by its point takes the two
  ordinary lines that end there when its turn comes, so both ends of a line
  can be rounded in one command (the second fillet trims what the first left
  of it).
- **Refusals** (the edit then changes nothing: definition, parameters, ids,
  history): a line named twice, a curve that is no line; lines that do not
  share an end (`c3 and c7 do not share an end: a fillet rounds the corner
  where two lines meet`); lines collinear at their corner, straight on or
  folded back (`c7 and c9 are collinear at p6: there is no corner to
  round`); a radius whose tangent point would not lie inside either line
  (`a radius of 35 mm does not fit c5: the arc would touch it 35 mm from the
  corner p2, and it is 30 mm long`), or that is not above 1e-6 mm; a point
  where not exactly two ordinary lines end (`p1 is no corner of two lines:
  ...`, or `p2 is an end of the lines c3, c5, c7: name the two lines to
  round`); neither `a` and `b` nor `points`, and `a` without `b`.
- **Editing it later.** The radius is a dimension like any other:
  `sketch3d.set_dimension` (or a parameter bound to it) moves the tangent
  points and the centre, the corner stays. Undo restores the corner whole:
  the lines end at it again with their own lengths.
- **Paths through a fillet.** A Pipe's or a Sweep's path along curves of
  the 3D sketch ([3D sketch curves as paths](#3d-sketch-curves-as-paths))
  runs through the arc: a chain selection finds it by itself (the corner's
  construction lines are in no chain), and a path that lists both lines of
  a corner takes the arc into its `curves` in the fillet's undo step, so
  that the pipe still runs through the corner, bent.

The application's Fillet in a 3D sketch (app/COMMANDS.md "3D sketch
Fillet") sends one `sketch3d.fillet` with `points` or `a` and `b` per
corner picked.

Tests: `core/model/src/spatial_fillet_tests.rs` (mock kernel: the route's
corner trimmed with its ids, alignments and lengths kept, the arc tangent
to both lines, nothing free or redundant; an obtuse corner in a slanted
plane by its lines; the radius edited; both corners in one edit, the second
Equal to the first; the refusals; undo restoring the corner; a pipe that
lists the lines taking the arcs and a chained one finding them),
`core/model-tests/api/src/sketch3d_tests.rs`
(`corners_are_filleted_and_their_radius_edited`) and CLI
`sketch3d_fillet` (a three-segment route rounded at both corners and
piped, its volume; the radius edited; undone).

#### Editing in the application

Editing in the application (app/COMMANDS.md "3D sketch editing") sends
these commands as an API client would: a relation or a dimension added
from the selection (`sketch3d.add_constraint`, `sketch3d.add_dimension`
without `value`: at what it measures; several alignments merged into one
step), `sketch3d.set_dimension` and `sketch3d.set_driven` from the list,
`sketch3d.remove` of a relation, a dimension or the selection
(`dependents` once the user takes them), `sketch3d.fix`,
`sketch3d.detach`, `sketch3d.attach` and `sketch3d.replace_reference` with
a source picked in the view, and `sketch3d.drag` with `preview` while a
point, a curve (its points by one offset) or a tangent handle is dragged,
without it on release. Tests: `core/model-tests/api/src/sketch3d_tests.rs`
(`tangent_handles_curves_and_dimensions_are_edited`),
`core/model/src/spatial_sketch_tests.rs` (`a_dragged_tangent_handle_stays`)
and CLI `sketch3d_edit` (W2, W3 and W17 through the commands).

Tests of the commands as a whole: `core/model-tests/api/src/sketch3d_tests.rs`
(mock kernel: the route of W1-W3 from returned ids, its dimensions edited,
bound to a named parameter and removed; refused compound actions and
invalid input with nothing changed and no history, a consistent duplicate
length; the bent route of W11 edited, saved, read again, edited and undone;
W17's fit-point and control-point splines, a driven spline length, a drag
previewed and taken, safe deletion; Fix, Unfix, Attach, Detach, On Sketch
Plane, Release from Plane and Release Plane; planar commands and queries
refusing a 3D sketch, a planar sketch read again unchanged beside one, an
unknown feature type refused), `core/model/src/spatial_sketch_tests.rs`
(the model's edits), CLI `sketch3d_route`
(W11 through the commands, undone and redone, saved and opened again).

### Mirrors and patterns in a 3D sketch

A 3D sketch has Mirror, Rectangular Pattern and Circular Pattern of its
own points and curves, with the transforms of the body commands: a
reflection across a plane; moves along one to three directions with a
spacing or an extent and a count each; turns about an axis with a total
angle and a count, and again about a second axis. The copies are editable
points and curves of the sketch, which other relations, dimensions and
features use like any other; every solve binds each copy to its
original, so the copies follow every edit of the originals and of the
pattern's distances and angles (parameters of the sketch) and add no
degrees of freedom.

```
{"cmd": "sketch3d.mirror", "sketch": "F1", "entities": ["c1", "c2", "p7"],
 "plane": {"frame": "x"}}
{"cmd": "sketch3d.rectangular_pattern", "sketch": "F1", "entities": ["c1"],
 "directions": [{"along": {"reference": "z"}, "count": 3, "distance": "10 mm"},
                {"along": {"frame": "x"}, "count": 2, "distance": "40 mm", "extent": true}]}
{"cmd": "sketch3d.circular_pattern", "sketch": "F1", "entities": ["c3"],
 "axes": [{"axis": {"reference": {"body": "F2.b0", "edge": "E{…}"}}, "count": 6, "angle": "360 deg"},
          {"axis": {"frame": "x"}, "count": 3, "angle": "90 deg", "symmetric": true}]}
→ {"pattern": "k9", "entities": [...], "points": [...], "curves": [...],
   "constraints": ["k9"], "parameters": [...], "status": {...}}
{"cmd": "sketch3d.edit_pattern", "sketch": "F1", "pattern": "k9",
 "directions": [{"along": {"reference": "z"}, "count": 5},
                {"along": {"frame": "x"}, "count": 2, "distance": "-25 mm"}]}
```

| Command | Fields | Result |
|---|---|---|
| `sketch3d.mirror` | `sketch`; `entities` (points and lines, arcs, circles and splines, `p<n>`, `c<n>`: a curve's points go with it); `plane` (below; the sketch's YZ plane, `{"frame": "x"}`, when left out) | one undo step `Mirror in 3DSketch1`; `pattern` (its id `k<n>`), and the edit's `entities`, `points`, `curves`, `constraints`, `dimensions`, `parameters` and `status` |
| `sketch3d.rectangular_pattern` | `sketch`; `entities`; `directions`: one to three of {`along` (below; the sketch's X, Y and Z axis for the first, second and third when left out), `count` (instances along it, the originals' included), `distance` (value: the spacing, or with `extent` true the distance from the first instance to the last; negative against the direction), `extent`, `symmetric` (the originals in the middle of an odd count)} | as `sketch3d.mirror`'s, `Rectangular Pattern in 3DSketch1` |
| `sketch3d.circular_pattern` | `sketch`; `entities`; `axes`: one or two of {`axis` (below; the sketch's Z axis for the first when left out; the second is needed), `count`, `angle` (value: the total angle; a full turn spreads the instances evenly, a smaller one puts the last at the angle; a full turn when left out), `symmetric`} | as `sketch3d.mirror`'s, `Circular Pattern in 3DSketch1` |
| `sketch3d.edit_pattern` | `sketch`; `pattern` (`k<n>`); a Mirror's `plane`, or a rectangular pattern's `directions`, or a circular pattern's `axes`, as they are to be (a `distance` or `angle` left out keeps its parameter; nothing given changes nothing) | one undo step `Edit Pattern in 3DSketch1`: instances that stay keep their copies and ids (a deleted copy stays out, below), new ones get theirs, those gone take theirs with them |

A plane, direction or axis is `{"frame": "x"}`, `"y"` or `"z"` (the
sketch's own axis through its origin; for a mirror the plane through its
origin square to that axis: `z` the sketch plane, `x` its YZ, `y` its ZX
plane), or `{"reference": …}`: a reference of the sketch's component as
the body commands take it ([References to
geometry](core.md#references-to-geometry)): an origin plane or axis
(`"yz"`, `"z"`, the design's, which a tilted sketch's own are not), a
construction plane or axis (`"F5"`), a planar face or an edge (`{"body",
"face"}`, `{"body", "edge"}`: a straight edge, or a circular edge's axis),
a face of revolution's axis, another sketch's line (`{"sketch",
"curve"}`). It is checked as the body patterns check theirs and found in
the sketch's frame at every evaluation; a curve of the sketch itself is
refused, since its solve moves it.

- **Copies.** A reflection turns an arc's sense: its copy runs from the
  image of the original's end to the image of its start about the image
  of its normal. Copies of arcs and circles have free normals (the image
  of a frame axis is no frame axis in general); a circle's copy keeps its
  original's radius and the image of its normal; an open fit-point
  spline's copy has free ends held at the images of the original's end
  tangents, so a tangency or a dragged tangent of the original carries
  over. Points the originals share are shared in each copy. Ellipses,
  elliptical arcs, texts and reference curves are refused in words.
- **Bindings.** The solver's `Image` (a copy point the image of its
  original under the instance's rigid map, three linear rows), `ImageNormal`
  and `ImageTangent` relations, owned by the pattern; each solve starts the
  copies at the images of their originals, so a copy stays on its
  original's branch.
- **Arc copies.** Each arc keeps its end's distance from its centre, so a
  copy point that ends one arc copy is bound only across that radius (two
  rows). A copy point that ends two arc copies (two arcs ending at one
  point in a rectangular or circular pattern, or starting at one point in
  a mirror, which turns their senses) is bound only square to both radii:
  one row (`ImageAlong::Square`, the solver's `Image` relation); where
  three radii span space, not at all. So no relation is redundant and no
  freedom is added.
- **Deleting.** Deleting an original deletes its copies; `sketch3d.remove`
  of the pattern's `k<n>` removes the pattern and leaves its copies,
  unbound. A copy deleted stays out of its instance: `copies[].deleted`
  lists the originals whose copy there was deleted, and
  `sketch3d.edit_pattern` does not make it again while the instance stays.
  An instance whose copies were all deleted is kept with `deleted` alone,
  and stays out after an edit too. An instance that the edit takes away
  goes with its list; one that it makes anew is whole.
- **The query.** `sketch3d`'s `patterns` lists each with `id`, `type`
  (`mirror`, `rectangular_pattern`, `circular_pattern`), `plane`,
  `directions` or `axes` (values by their parameters' names),
  `originals`, `copies` [{`index` [i, j, k], `entities` {original: copy},
  `deleted` [originals whose copy was deleted]}], `expressions` and
  `values` of its distances and angles, and `redundant` when it is.
- **Reorient Design** (`reorient_design`) turns a 3D sketch, its mirrors
  and patterns with the design, each copy staying with its original:
  [What Reorient Design rewrites](solid-features.md#what-reorient-design-rewrites).
- **Convert to 2D.** A 3D sketch in its sketch plane converts with its
  patterns' copies as geometry of the 2D sketch, not bound; a note says so
  for each.

The definition keeps them in `patterns` of the `spatial_sketch` (`{"id":
"k9", "type": "rectangular_pattern", "directions": [...], "originals":
["c1"], "copies": [...]}`), left out when there are none. The app's Edit
Pattern panels are `app/COMMANDS.md` "Edit Pattern in a 3D sketch". Code:
`core/sketch/src/spatial_pattern.rs` (records, maps, copies, bindings),
`spatial_edit.rs` (`add_pattern`, `edit_pattern`, the bookkeeping of
deletions), `core/solver/src/spatial/map.rs` and the solver's image rows,
`core/model/src/features/spatial_sketch.rs` (references found, checked
and followed). Tests: `spatial_pattern_4707_tests` (`mitcad-sketch`),
`sketch3d_pattern_4707_tests` (`model-tests/api`),
`spatial_pattern_5038_tests` (`mitcad-sketch`: two arc copies ending at
one point by a rectangular pattern and by a mirror, no redundant relation
and no new freedom; a deleted copy and a whole deleted instance kept out by
an edit to more instances, read back from the file form),
`sketch3d_pattern_5038_tests` (`model-tests/api`: Reorient Design turns a
3D sketch with a rectangular pattern along the design's X axis and a
mirror across its YZ plane, every point's place in the sketch kept, the
references rewritten, the copies with their originals, one undo step),
`copied_3d_sketch_patterns_name_the_copied_references` (`mitcad-model`,
`document/copy.rs`).

### Copy and paste of 3D sketch geometry

The `sketch_fragment` query ([sketch-geometry.md](sketch-geometry.md),
"Copy and paste of sketch geometry") copies a 3D sketch's points and curves
too, and `sketch3d.paste` adds a copy to a 3D sketch: another 3D sketch's
(its z, relations, dimensions and linked references kept) or a planar
sketch's (onto a frame plane at a place). Cut is the copy and then
`sketch3d.remove` of the same items.

```json
{"query": "sketch_fragment", "sketch": "F1", "items": ["c3", "c5"]}
→ {"sketch": "F1", "sketch_name": "3DSketch1", "kind": "3d", "base": [0, 0, 0],
   "entities": 5, "texts": 0, "kept": 5, "left_out": 0, "references": 1,
   "fragment": {"version": 1, "sketch": "F1", "base": [0, 0, 0],
                "points": [...], "curves": [...], "constraints": [...],
                "dimensions": [...], "left_out": 0}}
{"cmd": "sketch3d.paste", "sketch": "F2", "fragment": {...}}
{"cmd": "sketch3d.paste", "sketch": "F2", "fragment": {...}, "at": [100, 10, 5]}
{"cmd": "sketch3d.paste", "sketch": "F2", "fragment": {<a planar sketch's>},
 "plane": "yz", "at": [0, 5, 7]}
→ {"made": ["p1", "p2", "p3", "c4", "c5"], "kept": 5, "left_out": 0, "dropped": 0,
   "entities": [...], "constraints": [...], "dimensions": [...], "status": {...},
   "warnings": [...]}
```

| Command | Fields | Result |
|---|---|---|
| `sketch3d.paste` | `sketch`; `fragment` (a `sketch_fragment` answer's, of a 3D or a planar sketch); `at` [x, y, z] (where the base point goes: where it was for a 3D sketch's copy, the origin for a planar one); `plane` (`xy`, `yz` or `zx`: a planar copy's plane through `at`, `xy` by default) | one undo step `Paste in 3DSketch2`; `made` (new points, curves and texts in the fragment's order), `kept`, `left_out`, `dropped` (linked references left out), `values`, `warnings` (in words), and the edit's `entities`, `points`, `curves`, `constraints`, `dimensions`, `parameters` and `status` |

- **What is copied** (`items`: points `p3`, curves `c4`, texts `t5`;
  relations and dimensions listed are ignored, they come with their
  geometry): the selected points, curves and texts, the points the curves
  use and the points of a text's frame, each point with its three local
  coordinates. A relation or dimension is kept when it names copied
  geometry and nothing else but the sketch's reference curves (a reference
  curve it names comes with it); one that names copied geometry and other
  geometry of the sketch is left out and counted (`left_out`). On Sketch
  Plane and a shape's Plane-Bound relation keep the copied points they
  list. Attachments, points on faces and reference curves keep their
  sources as they are (`references` counts them). Driving dimensions keep
  their value and expression as a planar copy's do.
- **The fragment** has `curves` and no `entities` (a planar fragment always
  has `entities`): that tells the two apart. `sketch` is the sketch it was
  copied from; `base` the first selected item's first point (a line's or
  an arc's start, a circle's centre, a spline's first point, a text's
  anchor) in local coordinates.
- **`sketch3d.paste`** adds the copy with new ids. A 3D sketch's copy is
  moved by `at - base` (without `at` it goes where it was: the same local
  coordinates and z); it takes no `plane`. A Fix is fixed where the point
  goes; the copy's On Sketch Plane points join the sketch's own relation.
  A planar sketch's copy (its `held` does not apply) goes onto the frame
  plane `plane` (`xy`, the default, `yz` or `zx`) through `at` (the origin
  by default), its base point at `at`: its points on that plane, its arcs
  and circles bound to it (their normal its axis), its ellipses,
  elliptical arcs and texts on it, a coincidence of two points a 3D
  coincidence, its other constraints and dimensions in-plane ones of that
  plane (`in_plane` with `normal`), a fixed point a Fix where it goes, all
  its points kept in the plane by one Plane-Bound relation; a centre line
  becomes a construction line. Constraints and dimensions on the planar
  sketch's origin and axes, inactive ones, common spacings and those on
  control polygon segments are left out and counted.
- **References outside the copy** are kept as the same references where
  the sketch can use their sources: the origin; geometry of features
  before the sketch in the timeline, of its own component; another
  component's (through a link) only when the copy's sketch is of the same
  component, where the link starts. Otherwise the attachment, the point on
  a face or the reference curve is left out (`dropped` counts them) with
  the relations that named a dropped reference curve (in `left_out`). A
  reference curve of a source the sketch has a record of already is that
  record. When a source kept does not evaluate in the sketch (a copy of
  another design), the paste is made again without its sources and says
  so.
- **Warnings**, in words with no ids: `N relation(s) and dimension(s) left
  out: they name geometry the copied geometry lacks` (what this paste or
  the planar copy's move onto a plane left out; what the copy left out was
  said at the copy), `N link(s) to geometry outside the copy left out:
  this sketch cannot use their sources`, and the dimensions that took
  their values (as a planar paste's).
- **Refused**: a fragment of a newer version, one whose curves use points
  it lacks or that names an id twice, an empty one, a place that is not
  finite, `plane` with a 3D sketch's copy, and a paste that does not solve
  (nothing changes). `sketch.paste` refuses a 3D sketch's copy: `3D sketch
  geometry cannot be pasted into a 2D sketch: paste it into a 3D sketch`.

The application's Copy, Cut and Paste in a 3D sketch use these
(`app/COMMANDS.md`, "3D sketches"): a 3D sketch's copy goes where it was,
a planar one onto the active placement plane at the anchor.

Classes: `sketch3d.paste` is the model's. Code:
`core/sketch/src/spatial_clipboard.rs`,
`core/model-api/src/sketch_clipboard.rs` (the query),
`core/model-api/src/sketch3d.rs` (the command). Tests:
`core/model-tests/api/src/sketch3d_clipboard_tests.rs` (a route between 3D
sketches keeping z, relations, dimensions and the origin attachment as one
undo step; a copy moved to a place with what it left out; a cut's copy
pasted; a reference left out in words or kept; planar geometry onto the YZ
plane; a 3D copy refused by a 2D sketch),
`tools/ui-sketch3d-keys-clipboard-test.sh`.

### Planar sketch to 3D sketch

`{"cmd": "sketch3d.convert", "sketch": "F3"}` turns the planar sketch F3
into a 3D sketch in place, as one undo step (`Convert Sketch1 to 3D
Sketch`). Undo takes it back to the planar sketch as it was, and
`sketch3d.convert_to_2d` turns a 3D sketch that all lies in its sketch
plane back into a planar one ([Turning a 3D sketch back into
2D](#turning-a-3d-sketch-back-into-2d)); a 3D sketch is refused here (`is a
3D sketch already`).

| Command | Fields | Result |
|---|---|---|
| `sketch3d.convert` | `sketch` (a planar sketch) | the same feature as a 3D sketch with its ids kept: `uid`, `name`, `type` (`spatial_sketch`), `kept` {`points`, `curves`, `texts`, `constraints`, `dimensions`} (the planar ids kept), `in_plane` (the constraints and dimensions kept in plane), `coincident` (kept as 3D coincidences), `fixes` (the new in-plane fixes), `on_sketch_plane` {`relation`, `points`}, `attachments` (made for linked projections), `references` (projected curves made reference curves), `dropped` (points of those curves that nothing else used), `rewritten` [{`uid`, `name`}], `planar` (what it keeps in the plane, below), `warnings` (what it does not keep, below; left out when nothing), `midpoints` (points made at midpoints, below; left out when none) and `status` (as an edit's); refused as a whole, naming the features in the way |

**What is kept.** The feature (its uid, name, place in the timeline,
visibility), its support and its own frame (`frame`, the planar sketch's;
its normal is the 3D sketch's local +Z), and every point, curve, text,
constraint and dimension id, construction flag, driving dimension's
parameter (name and expression), driven dimension and text. Points start
where the planar sketch last solved them, at `z = 0`.

| Planar | 3D sketch |
|---|---|
| point `(x, y)` | point `(x, y, 0)` |
| line | line; a centre line becomes a construction line |
| arc, circle | arc or circle whose normal is bound to +Z (`plane`; `sketch3d.release_plane` frees it) |
| ellipse, elliptical arc, text | plane-bound ellipse, elliptical arc, text |
| spline (control-point or fit-point, open or closed) | spline of the same kind, degree, weights and knots; an own tangent at an open spline's start or end a `free` end with that tangent |
| coincidence of two points | 3D coincidence (`coincident`) |
| a fixed point or curve | in-plane fix (`in_plane_fixed`: its x and y) |
| every other constraint and dimension | in-plane relation or dimension (`in_plane`), evaluated on the x and y of its points, with its id, value, expression and driving state (a Symmetry about a point too: the pairs stay a half turn apart about the centre when the points are dragged) |
| a dimension from a line's or arc's midpoint (`c4:mid`) | the same in-plane dimension from a point held at that midpoint by a `midpoint` relation ([below](#dimensions-from-a-midpoint-in-a-conversion)) |

One `on_sketch_plane` relation keeps the geometry in the sketch plane: it
lists the lowest id of each group of points whose elevations are tied
(by coincidences and plane-bound curves), so a fully constrained planar
sketch stays fully constrained (`dof` 0) and nothing becomes redundant. A
group that something else holds (an attached point, a point on a projected
curve) is not listed. `sketch3d.release_from_plane` frees a point's group
(DOF +1 per group: its elevation); relations and dimensions added after the
conversion are 3D ones (an in-plane length stays in plane until it is
removed and dimensioned again). The `sketch3d` query then flags in-plane
relations and dimensions (`in_plane`), plane-bound curves (`plane_bound`)
and the points kept on the sketch plane (`on_sketch_plane`).

**Linked projections** keep following their sources (mode Project): a
projected point of a vertex or another sketch's point is attached to it
(`attach` with `projected`); a projected line stays a construction line
whose ends are attached to the source curve's start and end (matched by
where they are); any other projected curve becomes a reference curve of its
source (`reference` with `projected`), with its ends attached where
something uses them, a point on it (a planar coincidence with the curve) a
`point_on` of the reference curve and a midpoint of it a `midpoint`.
Unlinked projected geometry stays fixed (in-plane fixes), as construction
geometry.

**Consumers.** In the same step, later features' planar paths along the
sketch's curves (a Pipe's or Sweep's path, guide rails, an auxiliary
curve, a loft's centre line and rails, a path pattern's, a construction
plane's or point's, closed ones too) are rewritten to the typed path with
the same curves and direction ([3D sketch curves as
paths](#3d-sketch-curves-as-paths)), and later sketches' linked
projections of its points and curves keep following. The features that use
the sketch's profile regions (Extrude, Revolve, a Sweep's or Loft's
profile, every other region user) keep them: the 3D sketch's closed loops
in its sketch plane bound the same regions under the same keys ([Profile
regions of a 3D sketch](#profile-regions-of-a-3d-sketch)). The curves a
rib, a web, thin walls or a surface sweep grow from keep their form, which
the 3D sketch's curves in its sketch plane have too.

**Kept in the plane.** What 3D sketches have no own form for is kept in
the 3D sketch's planar records (`planar` in the definition and the
`sketch3d` query; `planar` in the result names them) and acts in the
sketch plane as it acted in the planar sketch: patterns and offsets (their
copies and results bound in the plane; the curves of derived offsets, of
ellipses and splines, computed there after every solve), the placement on
the plane (an offset, a move, a rotation), the origin chosen on the plane
(`origin`, which the 3D sketch follows as the planar one did), a plane of
another component (found through its link), texts that follow text
parameters (`text_values`) and numbers of texts that follow parameters
(`text_numbers`), inactive
constraints and dimensions (kept in plane, holding nothing), and every
linked projection a reference record cannot stand for (a face's edges,
section curves, a chain of edges, a source as an earlier feature left it,
several curves of one source, a projected curve other than a line whose
centre is used or that a relation other than a point on it names): its
entities stay geometry held in the plane by in-plane fixes, moved to their
sources at every evaluation. The planar flags (projected entities, centre
lines, the sketch's axes, where the dimensions' values are shown) are kept
too, so the sketch turns back into the same planar sketch, but for what
follows.

**Not kept.** What a 3D sketch does not follow stays as plain
geometry in the shape it has now, and `warnings` of the result says so in
words, one for each kind (left out when there is none; the ids are in its
detail): block instances (their curves are no longer held together),
a conic's Rho parameter (its pattern's copies and mirror images keep the
shape it gives now too), an equation curve's formulas, a linked Convert to
Curve, the source a projection with Projection Link off remembers, and a
projection's link to the assembly. Turned back into 2D they are not there
again; Undo brings them back.

**Refused**, nothing converted, naming why or the features in the way: a
later feature that takes the sketch in a form only a planar sketch has, a
constraint or dimension that holds a control polygon
segment (`delete it before the conversion and add it again in the 3D
sketch`), a relation on a midpoint other than a point held there (`hold a
point there with Midpoint before the conversion`), and a change that would
make an evaluated feature fail. A driven dimension keeps its reference
parameter (the same name, measured by the 3D sketch's driven dimension),
so a feature or a parameter that uses it is no obstacle: a Pipe whose size
is the reference keeps it and follows it.

```json
{"cmd": "sketch3d.convert", "sketch": "F1"}
```
→ `{"uid": "F1", "name": "Sketch1", "type": "spatial_sketch", "kept":
{"points": ["p5", "p6", "p7", "p8"], "curves": ["c1", "c2", "c3", "c4"],
"texts": [], "constraints": ["k1", "k2", "k3", "k4"], "dimensions": ["k5",
"k6"]}, "in_plane": ["k1", "k2", "k3", "k4", "k5", "k6"], "coincident": [],
"fixes": ["k7"], "on_sketch_plane": {"relation": "k8", "points": ["p5",
"p6", "p7", "p8"]}, "attachments": [], "references": [], "dropped": [],
"rewritten": [], "status": {"dof": 0, "fully_constrained": true, ...}}`

The app's Sketch Palette has a `3D Sketch` box for the open sketch, and the
Browser's and timeline's menus of a planar sketch `Convert to 3D Sketch`
(`app/COMMANDS.md`); an agent's `sketch3d.convert` of the sketch it has
open switches the editor the same way.

Tests: `core/sketch/src/spatial_convert_tests.rs` (the mapping: a fully
constrained rectangle at DOF 0 and its released corner, fixture 15's arc
with a coincident line end without redundancy, frames, texts and driven
dimensions, linked projections of a line and an arc, the refusals),
`core/model/src/sketch_conversion_tests.rs` (mock kernel: W15's rectangle
in place, undo, redo, saved and read again, a corner released; W16's
refused Extrude, a Pipe's rewritten path, projections that keep following
across conversions), `core/model-tests/sketch/src/sketch_convert_keeps_6467_tests.rs`
(a chosen origin, a text's formula, a conic's Rho parameter told),
`core/model-tests/api/src/sketch3d_tests.rs`
(`a_planar_sketch_is_converted_in_place`) and CLI `sketch3d_convert` (a
rectangle kept fully constrained, undone and redone, and a Pipe's path
rewritten on the geometry kernel).

#### Dimensions from a midpoint in a conversion

`sketch3d.convert` takes a planar sketch whose dimensions measure from the
midpoint of a line or an arc (`c<n>:mid` in `distance`,
`horizontal_distance`, `vertical_distance` and `point_line_distance`).

- **What it makes.** Each such dimension stays the in-plane dimension it
  was (its id, value, expression, driving or driven state, where its
  value is shown), measuring from a point held at that midpoint instead
  of `c<n>:mid`. One point per curve: a point a planar Midpoint (or a
  Coincident with `c<n>:mid`) already holds there, else a new point
  (the next free entity id) at the curve's solved midpoint with a 3D
  `midpoint` relation on the curve (the next free relation id). That
  relation holds all three of the point's coordinates, so the point is
  in no On Sketch Plane group, the freedom stays as it was and nothing
  becomes redundant. A projected curve kept as a reference curve takes
  the same relation.
- **Result.** `midpoints` [{`point`, `curve`, `relation`}] lists the
  points made (absent when none were); `kept` lists neither them nor
  their relations.
- **Refused in words.** A midpoint of a curve that a derived offset of a
  spline or an ellipse computes (`a dimension measures from the midpoint
  of a curve that an offset of a spline or an ellipse computes, which a
  3D sketch only computes: dimension from another point before the
  conversion`); a midpoint that is no line or arc of the sketch (`a
  dimension measures from the midpoint of a curve that is not a line or
  an arc of the sketch`). Agents read the dimension's id and kind and
  the `c<n>:mid`. Other constraints on a midpoint, a Symmetry about a
  midpoint among them, are refused (`hold a point there with Midpoint
  before the conversion`).
- **Back to 2D.** `sketch3d.convert_to_2d` keeps the points made, each
  with a planar Midpoint on its curve, and the dimensions measure from
  them.
- **Undo** takes the conversion back to the planar sketch with its
  `c<n>:mid` dimensions.

Sketch: `core/sketch/src/spatial_convert.rs` (`spatial_from_planar`,
`Converted::midpoints`); model: `SketchConversion::midpoints`
(`core/model/src/document/sketch_conversion.rs`); API:
`core/model-api/src/sketch3d.rs`. Tests:
`midpoint_dimensions_4587_tests` (`a_slot_dimensioned_from_midpoints_converts_and_solves_to_the_same_places`,
`a_point_held_at_the_midpoint_is_taken_and_a_derived_curve_refused`) and
`sketch_conversion_tests::a_slot_with_midpoint_dimensions_converts_and_undo_takes_it_back`.

### Turning a 3D sketch back into 2D

`{"cmd": "sketch3d.convert_to_2d", "sketch": "F3"}` turns the 3D sketch F3,
whose geometry all lies in its sketch plane, into a planar sketch in place,
as one undo step (`Convert 3DSketch1 to 2D Sketch`). The `sketch3d` query's
`flat` says whether it can (`off_plane` names what lies out of the plane,
with the ids; `off_plane_messages` says the same in plain words).

| Command | Fields | Result |
|---|---|---|
| `sketch3d.convert_to_2d` | `sketch` (a 3D sketch) | the same feature as a planar sketch with its ids kept: `uid`, `name`, `type` (`sketch`), `kept` {`points`, `curves`, `texts`, `constraints`, `dimensions`}, `dropped`, `projected`, `notes`, `rewritten` [{`uid`, `name`}] and `dof`; refused naming what lies out of the plane or the features in the way |

**What it becomes.** Every point, curve, text, relation and dimension id;
in-plane relations and dimensions back as the planar ones they were, active
or not, with their values' places (a Symmetry about a point as the same
`symmetric` constraint); the planar records back in place (patterns,
offsets, placement, plane link, text parameters, linked projections). 3D
relations as their planar equivalents: a coincidence as a coincidence, an
alignment along X or Y as horizontal or vertical, a point on a curve as a
coincidence with it, midpoint, tangency, equal; a fix and an in-plane fix
as a fixed entity; a true length as a length, an offset along X or Y as a
signed horizontal or vertical distance, radius, diameter and arc length as
theirs; a control polygon segment's `segment_align` along X or Y as
`segment_horizontal` or `segment_vertical`. An arc about -Z runs
counter-clockwise with its ends swapped. What the plane holds by itself is
left out (`dropped`): On Sketch Plane, a normal along Z, an offset along Z,
a spline's driven length, a point on a planar face in the sketch plane, a
segment's alignment along Z, its `segment_align_along` and its relation to
a normal. Attachments become linked projections with the point on them (a
vertex or another sketch's point as a projected point, a curve's start,
end or middle as the projected curve with the point on its end or middle;
the origin as a fixed point; a construction point as its projection), and
reference curves linked projections of their sources keeping their ids
(`projected`). A fit-point spline's free end becomes a natural one
(`notes`). The 3D sketch's own mirrors and patterns leave their copies as
geometry, not bound ([Mirrors and
patterns](#mirrors-and-patterns-in-a-3d-sketch)).

**Consumers.** In the same step, later features' paths along the sketch's
curves (a Pipe's and a Sweep's path, rails and auxiliary curve, a Loft's
centre line and rails, a path pattern's, a construction plane's or point's
along a path) are rewritten to the planar form with the same curves, and
each keeps its direction: where the planar chain of its curves would run
the other way (a path against its first curve, an arc about -Z that runs
counter-clockwise in 2D with its ends swapped), the planar path gets
`"reversed": true` (see [Paths](core.md#paths)); the profile users keep
their regions, and the curves a rib, a web, thin walls or a surface sweep
grow from keep theirs.

**Refused**, nothing changed: geometry out of the sketch plane, named (`p3
is 7 mm off the sketch plane`, a curve whose normal is not the plane's, a
line kept along Z, a tilted ellipse, a text on a rotated plane, a circle's
normal held across the sketch's normal), a point on a face that is not a
plane in the sketch plane (Detach it first), a later feature in the way, a
change that would make an evaluated feature fail.

```json
{"cmd": "sketch3d.convert_to_2d", "sketch": "F1"}
```
→ `{"uid": "F1", "name": "Sketch1", "type": "sketch", "kept": {"points":
["p5", "p6", "p7", "p8"], "curves": ["c1", "c2", "c3", "c4"], "texts": [],
"constraints": ["k1", "k2", "k3", "k4"], "dimensions": ["k5", "k6"]},
"dropped": ["k7", "k8"], "projected": [], "notes": [], "rewritten": [],
"dof": 0}`

The app's 3D Sketch Palette has the `3D Sketch` box checked: unchecking it
turns the open sketch back into 2D, and the Browser's and timeline's menus
of a 3D sketch have `Convert to 2D Sketch` (`app/COMMANDS.md`).

Tests: `core/sketch/src/spatial_planar_tests.rs` (a rectangle back to the
same planar sketch, a point off the plane named, the region of a loop in
the plane and none of one out of it, a kept pattern binding its copies),
`core/sketch/src/spatial_convert_tests.rs` (what is kept),
`core/model/src/sketch_conversion_tests.rs` (an extruded sketch both ways
keeping its profile, a 3D sketch drawn in its plane back to 2D with its
Pipe's path, refused off its plane, a pattern through both conversions),
`core/model/src/spatial_sketch_tests.rs` (W9),
`core/model-tests/api/src/sketch3d_tests.rs`
(`a_3d_sketch_is_turned_back_into_2d`) and CLI `sketch3d_to_2d`.

## Queries

### sketch3d

| Query | Fields | Result |
|---|---|---|
| `sketch3d` | `uid`; `path` (optional: {`curves`, `chain`, `reversed`}, a route, below) | `uid`, `name`, `type` (`spatial_sketch`), `support`, `frame` {`origin`, `x_axis`, `y_axis`, `normal`} (null when the support was not found), `points` [{`id`, `at` (local, solved), `position` (component), `determined`, `on_sketch_plane`}], `curves` (as in the definition, with `plane_bound`, `determined` and `geometry`: a line's `start`, `end`, `length`; an arc's or circle's `normal`, `radius` and an arc's `sweep` and `length`; an ellipse's `major`, `minor` and `normal`; a spline's `degree`, `knots`, `weights`, `control_points`, and an open fit-point spline's `end_tangents` [start, end] (C'(t), where its tangent handles are); a reference curve's, as found from its source before the solve, also when it failed: `kind` `line` (`start`, `end`), `conic` (`center`, `normal`, `x_axis`, `major`, `minor`, `start`, `end`, `closed`), `bspline` (`degree`, `poles`, `weights`, `knots`) or `helix` (`center`, `axis`, `x_axis`, `radius`, `pitch`, `start`, `end`), local coordinates), `constraints` (as in the definition, with `in_plane`, a tangency's solved `sense`, an attachment's `target` as found before the solve, `redundant`), `dimensions` (as in the definition with `value` the parameter's name, `driven`, `expression`, `measured`, `in_plane`, `redundant`), `references` (the [linked reference records](#linked-references-of-3d-sketches)), `chains` (below), `evaluated`, `status` {`dof`, `fully_constrained`, `determined` {`points`, `lines`, `curves`}, `redundant`, `measured` {`k3`: value}} (null when it did not solve), `warnings`; when there are any: `patterns` ([Mirrors and patterns](#mirrors-and-patterns-in-a-3d-sketch)), `texts` [{…, `id`, `plane` (`XY`, `YZ`, `ZX` or `rotated`), `outline` or `outline_error`}] (a text that follows parameters with the text and numbers they give now), `failure` (below), `planar` (the records a converted sketch keeps in the plane); when it has a planar view: `regions` (the profile regions' keys) and `plane_curves` (its curves in its sketch plane); when it solved: `flat` (whether `sketch3d.convert_to_2d` can turn it into 2D), `off_plane` and `off_plane_messages` (what lies out of the plane, when anything does); with `path`: `route` |

```json
{"query": "sketch3d", "uid": "F3",
 "path": {"curves": ["c6", "c3"], "chain": false, "reversed": false}}
```

- **`failure`** gives a failed evaluation's `kind` (`definition`,
  `support`, `reference`, `value`, `conflict`, `not_converged`,
  `invalid_geometry`), `message` (plain words), `detail` (the same with the
  ids, names and points, when it says more), `places` (a source's vertex,
  edge or face, when it has one), `constraints` and `entities` (the
  sketch's own places, by id).
- **`chains`** lists what chain selection finds: [{`curves` (an open
  chain's in order from the free end of the end curve with the smaller id,
  a closed one's from its smallest curve, a branched one's in id order),
  `closed`, `branches` (the points where three or more meet, when any),
  `path` (the typed path that takes the chain whole, for an open or closed
  one without branches)}]; a curve without ends (a circle, an ellipse, a
  closed spline) is a closed chain of its own; construction curves and
  reference curves are in none.
- **`route`** (with `path`): how a Pipe would run along those curves of the
  sketch (`chain` and `reversed` as in the typed path, both optional),
  found from the sketch's joints as the recompute finds it: {`curves` (in
  order along the path), `forward` (for each, whether the path runs along
  its own direction), `start`, `end` (the points the path starts and ends
  at; null for a closed curve), `closed` (it ends where it starts)}, or
  {`error`, `message`, `places`} with the reason a Pipe along them would
  fail or be refused: `error` for agents with the ids and points (`the path
  branches at p2 (40.000000, 0.000000, 0.000000): c3, c5 and c8 meet
  there`, `c9 does not join the others: ...`, `c7 is a closed curve: ...`,
  `3DSketch1 has no curve c99`), `message` the same in plain words (`the
  path branches at a point: 3 curves meet there`) and `places` the points
  it is about, when it has them. A uid that is no 3D sketch gives
  `{"error": "F3 is not a 3D sketch"}` as the route.

The curvature comb analysis takes a 3D sketch's curves as its items
([construction-measure.md](construction-measure.md), "Curvature comb").

### feature_curves

| Query | Fields | Result |
|---|---|---|
| `feature_curves` | none | `[{"uid", "name", "points"}]` in timeline order: each [curve feature](#curve-features) before the timeline marker that evaluated (an Intersection, Helix, Equation, Isoparametric, Blend, Composite Curve, a Curve on Face, an Offset Curve, a Curve Through Points, a Silhouette Curve, a Reference Edges, a cosmetic weld, a Move of curves; `FeatureDef::makes_curve`), its curve as one polyline in its component's coordinates ([Drawn curves follow their shape](#drawn-curves-follow-their-shape)); a curve whose pieces do not all join also has `polylines`, one for each run of pieces that join, which the view draws instead. A curve that a Move before the marker moved without a copy is not listed: it is drawn where the Move put it, as the Move's own curve |

It reads the results only: no geometry is computed. Code:
`core/model-api/src/feature_curves.rs` (`feature_curves_json`,
`add_polylines`), `Document::feature_curves` (`core/model/src/document/datums.rs`).

## Moving and copying 3D sketch geometry

`sketch3d.move` moves or copies points and curves of a 3D sketch once,
rigidly: by an offset, from one point to another, or turned about an axis.

```
{"cmd": "sketch3d.move", "sketch": "F1", "entities": ["c1", "c2", "p7"], "by": [0, 0, 10]}
{"cmd": "sketch3d.move", "sketch": "F1", "entities": ["c1"], "from": "p3", "to": [10, 0, 5]}
{"cmd": "sketch3d.move", "sketch": "F1", "entities": ["c1", "c2"],
 "rotate": {"axis": {"reference": {"sketch": "F1", "curve": "c9"}}, "angle": 1.5707963}}
{"cmd": "sketch3d.move", "sketch": "F1", "entities": ["c1", "c2"], "by": [0, 0, 10], "copy": true}
→ {"made": ["c21", "c22"], "entities": [...], "points": [...], "curves": [...],
   "constraints": [...], "status": {...}}
```

| Command | Fields | Result |
|---|---|---|
| `sketch3d.move` | `sketch`; `entities` (points and lines, arcs, circles and splines, `p<n>`, `c<n>`: a curve's points go with it); one of `by` ([dx, dy, dz] in the sketch's frame, mm), `from` and `to` (Point to Point: each `"p3"` or [x, y, z]) or `rotate` {`axis` (below; the sketch's Z axis when left out), `angle` (radians, right-handed about the axis)}; `copy` (default false) | one undo step `Move in 3DSketch1`, with `copy` `Copy in 3DSketch1`; the edit's `entities`, `points`, `curves`, `constraints`, `dimensions`, `parameters` and `status`; `made` (with `copy`: the copy of each entity, in order); `held` and a warning when a relation kept geometry from where the move takes it (below) |

- **Read once.** The offset, the points, the axis and the angle are read
  before the move and not kept: a coordinate written as an expression is
  refused.
- **The axis** is written as a circular pattern's
  ([Mirrors and patterns](#mirrors-and-patterns-in-a-3d-sketch)): `{"frame":
  "z"}` or `{"reference": …}` (an origin or construction axis, a straight
  or circular edge, a face of revolution, another sketch's line), where it
  is at the timeline marker; also a straight line of the sketch itself,
  which must not be among the entities.
- **A move keeps the relations.** The points are pulled to where the move
  takes them as far as the relations let them, as
  [`sketch3d.drag`](#editing-3d-sketches) pulls them. What is wholly in the
  moved geometry turns with it: arcs' and circles' normals, fit-point
  splines' end tangents, and the relations and dimensions along a
  direction or in a plane (an `align` to X is one to Y after a quarter turn
  about Z, and an `align_along` at other angles). A plane-bound arc or
  circle turned off the frame's axes has a free normal then, held along its
  turned direction (`normal_along`). A relation or dimension that cannot be
  written in the turned plane is refused in words, as is a turn out of the
  sketch plane of geometry that On Sketch Plane keeps there.
- **`held`** {`short` (mm, of the point farthest from its image), `by`
  (`fixed`, `link`, `sketch_plane` or `relation`), `relations` (their ids),
  `points`, `unturned` (arcs and circles whose normal did not turn whole)}
  is given when a fixed point, a link to other geometry, On Sketch Plane or
  a relation to geometry that stays holds a moved point; `warnings` says it
  in words (`the move stops 2.50 mm short: a fixed point holds the
  geometry`).
- **A copy** has the relations among the copied entities, turned with
  them, and is not bound to its originals. Dimensions, Fix, attachments, On
  Face, On Plane and symmetry are not copied; On Sketch Plane is, for a copy
  that stays in the plane.
- **Refused in words:** ellipses, elliptical arcs, texts and reference
  curves, as the patterns refuse them.

The app's Move/Copy panel is `app/COMMANDS.md` "Move/Copy in a 3D sketch".
Code: `core/sketch/src/spatial_move.rs`, `Document::spatial_axis`
(`core/model/src/document/spatial_sketches.rs`) and
`core/model-api/src/sketch3d.rs`. Tests: `spatial_move_6144_tests`
(`mitcad-sketch`), `sketch3d_move_6144_tests` (`model-tests/api`).

## Curves in several runs

Surfaces often cross in more than one place: a tube through a tube, a plane
lengthwise through a tube, a circle projected through both sides of a tube.
An [`intersection_curve`](#intersection_curve) (two sketches, faces and
bodies, a plane's section) and a Projected Curve keep every run of such a
crossing as the feature's one curve.

- **Order.** The runs come by how far each one's nearer end lies from the
  point a curve in one run starts by (where the first chain starts, for
  faces, bodies and planes the component's origin), the nearest first, and
  each runs from that end. A closed run stays as the kernel gives it and
  counts by the point it starts at. Of runs as far (within 0.001 mm) the one
  farther along X comes first, then along Y, then along Z. The pieces' names
  go on across the runs (`F5:curve1` … `F5:curveN`). A curve in one run is
  what it always was.
- **`keep`** (optional, `[x, y, z]`, mm in the component's coordinates) keeps
  only the run nearest the point, its names from `F5:curve1` on. It is asked
  again whenever the curve is made, and does nothing to a curve in one run.
  Reorient Design turns it with the design. A crossing that branches is
  refused with it too.

  ```json
  {"type": "intersection_curve", "first": {"geometry": [{"body": "F2.b0"}]},
   "second": {"geometry": [{"body": "F4.b0"}]}, "keep": [20, 0, 8]}
  ```
- **Drawn apart.** The `feature_curves` query and a preview's `curve` give a
  polyline for each run in `polylines`.
- **What takes every run:** a sketch's Project and Intersect, Trim and Split
  Face (each run cuts), Surface Extrude and Surface Revolve, a Move of the
  curve.
- **What refuses them.** Sweep and Pipe paths, guide rails and auxiliary
  curves, a loft's centre line, rails and curve sections, Pattern on Path,
  construction planes and points along a path, a router's path, Rib and Web
  need one continuous curve and fail in words: `the curve is in 2 separate
  runs, and one continuous curve is needed here: pick a curve in one run, or
  keep one run of an Intersection Curve or a Projected Curve with its Keep
  Point`; the agents' text names the feature (`the curve of
  IntersectionCurve1 is in 2 separate runs, not one continuous curve: …`). A
  Boundary Surface and a Composite Curve refuse them in their own words. The
  same holds for every curve feature whose pieces lie apart: an
  Isoparametric Curve's several curves, a Move of several curves.
- **Ends.** A Blend Curve's end and a Curve on Face's held end are at
  either free end of any open run, named by `run` beside the end's `end`
  ([One run of a curve in several, as an end](#one-run-of-a-curve-in-several-as-an-end)).
  Without `run` they read the start of the first run and the end of the
  last.

Code: `core/model/src/features/intersection_curve.rs` (`join`, `ranked`,
`nearest_run`, `check_continuous`, `end_run`). Tests: the module's own,
`intersection_curve_runs_6788_tests` (`model-tests/features-curves`, the mock
kernel: the order, the names, `keep`, every refusal, the sketch and the
surface that take every run), with the real kernel `cli.curve_runs_6788`
(`tools/cli/tests/curve_runs_6788.json`: a tube through a tube, Trim by both
loops and by each kept in turn), `cli.curve_runs_pipe_6788` and
`cli.curve_runs_pipe_seam_6788` (a pipe round each loop: in one piece, and in
two across the seam, solid and hollow), `cli.curve_runs_sweep_6896` and
`cli.curve_runs_sweep_seam_6896` (a circle swept round each),
`cli.curve_runs_plane_6788` (a plane lengthwise through a tube),
`cli.projected_curve_4962` (a circle through both sides of a
cylinder), ui-curve-keep-point (the panel).

### One run of a curve in several, as an end

Nothing names a run: a plane lengthwise through a tube gives two lines of
the same face, and their order changes with their places. So an end that is
on one run keeps where all open runs started and ended when it was picked:

```json
{"type": "blend_curve",
 "first": {"curve": {"feature": "F3"}, "end": "end",
           "run": {"picked": 0, "ends": [[[-60, 0, 8], [60, 0, 8]], [[-60, 0, -8], [60, 0, -8]]]}},
 "second": {"curve": {"feature": "F3"}, "end": "end",
            "run": {"picked": 1, "ends": [[[-60, 0, 8], [60, 0, 8]], [[-60, 0, -8], [60, 0, -8]]]}}}
```

- `run`: `ends`, the start and the end of each open run, in the
  coordinates of the curve feature's component; `picked`, the place of the
  run in them, from 0. `end` is then an end of that run as `ends` gives it.
  A [`blend_curve`](sketch-geometry.md#blend_curve)'s `first` and `second`
  and a [`curve_on_face`](#curve-on-faces-held-ends)'s `start` and `end` take
  it, with a curve feature's `{"feature"}` only; a `curve_on_face` with
  `end` given.
- **Asked for.** `{"query": "sketch_curve_ends", "curve": {"feature": "F3"},
  "at": [x, y, z]}` answers the run nearest the point: `start`, `end` and
  the `run` to write; `{"no_ends": true}` for a run that is closed or
  branches; for a curve in one run its `start` and `end` alone. With `run`
  in place of `at` it answers where that run's ends are now, `null` for one
  lost.
- **Free ends.** The ends of a run's pieces that no other piece of it meets
  (within the pieces' joining tolerance): a joint inside a run is none.
- **Found again** whenever the curve is read: the end that lies where the
  picked one was; else, when all runs moved by one shift, the run at the
  picked one's place in them; else, with as many open runs as before, the
  nearest run, when each run has another one as its nearest and no two are
  as near. The direction and the curvature come from that end.
- **Lost**, and said, when none of these tells it, or when the first two
  tell different runs: `the part of the curve that the blend's first end is
  on can no longer be found: pick the end again` (`… second end …`), `the
  part of the curve that the curve's start meets can no longer be found:
  pick it again` (`… end …`). A run that vanishes while another appears
  elsewhere cannot be told from one that moved there.
- Reorient Design turns `ends` with the curve feature's component; a
  Curve on Face at another component's curve moves them by the curve's
  `datum_links`.

Code: `core/model/src/features/curve_runs.rs` (`CurveRunRef`, `run_at`),
`Document::curve_run_at` and `curve_run_ends` (`blend_curve.rs`),
`core/model-api/src/sketch_curve_ends.rs`. Tests: the module's own,
`curve_runs_8128_tests` (`model-tests/features-curves`, the mock kernel:
every free end of a run in two pieces, an arc and a line beside a closed
run, the order changed, a run gone, Reorient Design, a held end at another
component's curve), `cli.blend_curve_runs_8128` (the real kernel: a plane
lengthwise through a tube), ui-blend-curve-runs (the panel).

## Editing curves in a 3D sketch

`sketch3d.trim`, `sketch3d.extend`, `sketch3d.break` and `sketch3d.offset`
edit the lines, arcs, circles, ellipses, elliptical arcs and splines of a 3D
sketch as `sketch.trim`, `sketch.extend`, `sketch.break` and `sketch.offset`
edit a planar one's. Each is one undo step. A refusal says why in words and
changes nothing. Coordinates are the sketch's own, in millimetres.

```
{"cmd": "sketch3d.trim", "sketch": "F2", "curve": "c8", "at": [50, 0, 40]}
→ {"trimmed": [{"pieces": ["c8"], "ends": ["p26"]}], "entities": [...], "status": {...}, ...}
{"cmd": "sketch3d.trim", "sketch": "F2", "pieces": [
   {"curve": "c8", "at": [50, 0, 40]}, {"curve": "c3", "at": [5, 0, 0]}]}
{"cmd": "sketch3d.extend", "sketch": "F2", "curve": "c14", "at": [0, 50, 20], "to": {"construction": "F1"}}
→ {"extended": "c14", "end": "p13", ...}
{"cmd": "sketch3d.break", "sketch": "F2", "curve": "c14", "at": [0, 50, 10], "mode": "point"}
→ {"pieces": ["c14", "c31"], "ends": ["p30"], ...}
{"cmd": "sketch3d.offset", "sketch": "F2", "curves": ["c20", "c22"], "distance": 5, "toward": [115, -8, 0]}
→ {"made": ["c35", "c37"], "normal": [0, 0, 1], ...}
{"cmd": "sketch3d.trim", "sketch": "F2", "curve": "c8", "at": [50, 0, 40], "preview": true}
→ {"paths": [[[30, 0, 40], [60, 0, 40]]]}
```

| Edit | Result besides the edit's `entities`, `points`, `curves`, `constraints`, `dimensions`, `parameters`, `notes` and `status` | With `preview` |
|---|---|---|
| Trim | `trimmed`: for each pick `pieces` (the curves left, none for a deleted one) and `ends` (the points at its cuts) | `paths`: each piece that would go, as points along it |
| Extend | `extended`, `end` (the point it ends at now; null when an arc closed into its circle), `reached` (the curve it met) | `paths`: what would be added |
| Break | `pieces` in order along the curve, the curve itself first, and `ends` | `places`: where it would split |
| Offset | `made` and `normal` (the unit normal of the chain's plane) | `paths` of the copies, and `normal` |

- **What cuts a curve.** The places where another curve of the sketch, a
  reference curve too, comes within the sketch's tolerance of it in space,
  and the lone points and other curves' ends that lie on it. Curves that only
  seem to cross in a view do not cut.
- **Trim** removes the piece at the pick, up to the nearest cut on each side.
  A curve nothing cuts, and a closed one not cut twice, is deleted. The
  picks of `pieces` are trimmed one after another in one step.
- **The id.** The curve keeps its id on its first piece, so a later
  feature's path, section or profile that used it keeps working. A trim in
  its middle and a Break give the other pieces new ids. After a Break the
  paths and curve lists of later features that name the curve (a Pipe's, a
  Loft's or Extrude's sections, a Boundary Surface's curves) take every
  piece in the same step; a chain selection finds them itself.
- **Each piece lies exactly on the old curve.** A cut circle becomes an arc,
  a cut ellipse an elliptical arc, and a cut fit-point spline a spline by
  control points.
- **Relations and dimensions** of a piece that goes go with it, and those of
  a kept piece stay. A dimension of the whole curve goes, said in `notes`.
  An end made at a crossing is held on the curve that crosses there where the
  sketch still has a freedom for it. The pieces of a Break stay in line, on
  one circle, or smooth where they meet.
- **Extend** runs a line on along its line, an arc along its circle, an
  elliptical arc along its ellipse and a spline straight along its end's
  tangent, up to the first curve it meets, or up to `to`: a construction
  plane, a face of any shape, another sketch's plane or one of the sketch's
  own planes. The new end lies on the plane or face it reached (On Plane or On
  Face) and follows it.
- **Break** with `crossings` splits the curve at the nearest cuts on either
  side of `at`; with `point`, or at a named point that lies on the curve, it
  splits there. A closed curve is broken between two cuts only.
- **Offset** takes a chain of curves joined end to end, or one closed curve,
  that lies in one plane, and makes the copy in that plane as the planar
  Offset does. `distance` is read once: above zero it goes to the right of
  the chain's direction seen against `normal`, out of a circle or an ellipse,
  or with `toward` to the side of that place. The copy is plain curves, not
  linked to the source; construction curves give construction curves. A chain
  in no one plane is refused (`the curves do not lie in one plane, so there is
  no plane to offset them in: use Offset Curve for a curve on a face`), and so
  is a lone straight line parallel to none of the sketch's planes.
- **Mirrors and patterns.** A copy or an original that is cut or extended
  leaves its mirror or pattern, whose copies are plain geometry then, as in a
  planar sketch; `notes` says so.
- **Refused in words:** reference curves and texts, except as what cuts, and
  reference curves as Offset's source.

The app's tools are described in `app/command-notes/sketch3d-curve-tools.md`.
Code: `core/sketch/src/space_curve.rs` (the curves, `meets`),
`core/sketch/src/spatial_edit/cut.rs` and `offset.rs`,
`core/model/src/document/spatial_cuts.rs` (the previews, the planes and faces
an Extend reaches), `core/model/src/features/broken_curves.rs`,
`core/model-api/src/sketch3d/cuts.rs`. Tests: `space_curve_6979_tests` and
`spatial_cut_6979_tests` (`mitcad-sketch`), `sketch3d_cut_6979_tests`
(`model-tests/api`), and with the real kernel `cli.sketch3d_cut_6979`.

### silhouette_curve

`silhouette_curve` makes the curves on faces where they turn
away from a direction (their normal is square to it), or, with an angle,
where their draft along it is that angle (an isocline). It is the natural
parting line of a body along its pull direction:

```json
{"type": "silhouette_curve", "bodies": ["F2.b0"], "direction": "z"}
{"type": "silhouette_curve", "faces": [{"body": "F1.b0", "face": "F1:side0"}],
 "direction": {"body": "F1.b0", "face": "F1:top"}, "flip": true, "angle": "3 deg"}
```

- `faces`: faces of bodies or surface bodies (`{"body", "face"}`), and
  `bodies`: whole bodies, every face of each. One of the two at least (`a
  silhouette curve needs faces or bodies`); a face or a body twice is
  refused. A mesh body has no surfaces and is refused. They are bodies of
  the feature's own component.
- `direction`: a reference as a [draft's](face-features.md#draft) `pull`: an
  axis, a straight edge or a sketch line, a face or an edge of revolution
  (its axis), or a plane's normal, a planar face's into its material.
- `flip` (default false, left out when saved): the direction reversed. A
  silhouette is the same both ways; with an angle it changes the side.
- `angle` (a value, radians as a number; optional, left out: 0): the draft
  along the direction on the curves: the outward normal makes 90 degrees
  less this angle with the direction. Positive where the face narrows along
  the direction, as a positive draft leans it. Between -90 and 90 degrees,
  neither included.
- **No curve.** A planar face has none, nor a cylinder or a cone along the
  direction: their draft is the same all over. Where no face has any the
  feature fails in words (`the faces nowhere turn away from the direction:
  they have no silhouette along it; pick another direction or other
  faces`). A sharp edge between a face that leans one way and one that
  leans the other lies on no such curve and is not made one.
- **Pieces.** Each face's curves are joined where they meet at the faces'
  shared edges (within 0.01 mm; the ends are put together). The runs come
  in the order of the faces: as picked, then the bodies', each body's faces
  in their order, a run at its first piece; the pieces are `F5:curve1`,
  `F5:curve2`, ... run after run. Where three pieces or more meet the runs
  end. A curve along an edge that both its faces give is kept once. Several
  runs are drawn and taken as [Curves in several
  runs](#curves-in-several-runs) says; one run is a
  [path](core.md#paths).
- The curves follow the faces when the body changes. They lie on the faces,
  so Split Face and Trim take them as a tool, and the edges Split Face makes
  there are a parting line for [Draft from a parting
  line](face-features.md#draft-from-a-parting-line).

The geometry kernel gives the curves (`Kernel::isoclines`,
`geometry::isoclines` in `geometry/src/face_outline.cpp`): straight lines
worked out on cylinders and cones, else OCCT's contour search over the
face's domain with the angle. What it finds is then made exact: on a torus
or another surface of revolution about the direction the circle it is, else
its points moved onto the exact place on the surface and joined by a cubic
B-spline within 1e-7 mm (`geometry/src/isocline_fit.cpp`). `Kernel::face_silhouettes`, which
drawings and Project use, is a query of its own and unchanged.

Code: `core/model/src/features/silhouette_curve.rs` (`joined`: the runs).
Tests: the module's own, `silhouette_curve_7003_tests`
(`model-tests/features-curves`, the mock kernel: what the kernel is asked,
the names, following an edit, Split Face),
`geometry/tests/test_face_outline.cpp` (a torus as a B-spline face, lying
cylinders and cones, a sphere, at 0 and 3 degrees), `cli.silhouette_curve_7003`
(the lines and loops with the real kernel, and Split Face at them),
`cli.silhouette_curve_parting_7003` (a barrel's parting line: a pipe along
it, Split Face, a Draft from its edge, all following an edit),
ui-silhouette-curve (the panel).

## Profiles out of the sketch plane

The closed flat loops that a 3D sketch's curves make in planes other than
its sketch plane, each with the profile of curves
([A 3D sketch's loop in a plane of its
own](#a-3d-sketchs-loop-in-a-plane-of-its-own)) that Extrude, Revolve,
Sweep and a Loft section take it by. The `profiles` query lists the
regions in the sketch plane alone, as before.

| Query | Fields | Result |
|---|---|---|
| `spatial_profiles` | `sketch` (optional: a 3D sketch's uid; another feature is refused, `Sketch1 is not a 3D sketch`); or `profile_curves` (optional: a feature's, whose loops are listed) | `[{"sketch", "sketch_name", "component", "region", "profile_curves", "frame", "area", "hash"}]`, a sketch's together, in timeline order |

```json
{"query": "spatial_profiles", "sketch": "F3"}
{"query": "spatial_profiles", "profile_curves": [{"sketch": "F3", "curves": ["c13", "c14", "c15"]}]}
```

```json
[{"sketch": "F3", "sketch_name": "3DSketch1", "component": "C0", "region": "r{…}",
  "profile_curves": [{"sketch": "F3", "curves": ["c13", "c14", "c15"]}],
  "frame": {"origin": [0, 0, 0], "x_axis": [1, 0, 0], "y_axis": [0, 0.78, 0.62], "normal": [0, -0.62, 0.78]},
  "area": 288.140591, "hash": "…"}]
```

- **`profile_curves`** is what a feature stores, as it is: an `extrude`'s
  (a solid, or walls round the loop with `thin`), a `revolve`'s or a
  `sweep`'s `profile_curves`, or a `loft` section's `entries`. Its curves
  are the outer loop's and the holes'; `portions` are there only where the
  curves whole bound more than the one area (a chord across a circle).
- **`region`** names the loop among the sketch's profiles, for the `profile`
  query and the application's picks. It is no region of the sketch: a
  feature's `profiles` do not take it.
- **`frame`** is the loop's own plane in the sketch's component; `normal` is
  the way an extrusion goes. `area` is in mm², its holes left out; `hash`
  changes with the loop's shape and place.
- **What is a loop.** The sketch's own curves, joined where their ends meet
  or where an end lies on another curve, that close and lie in one plane. A
  loop inside another is its hole and a profile itself; loops that share a
  curve are an area each; loops that cross are each whole. An outline that
  is open, that lies in no one plane, or that needs a construction or a
  reference curve to close is none, and nothing is guessed for it: curves
  that only cross on the screen do not meet.
- **With `profile_curves`**: the loops that such a profile takes now, by
  which a panel shows an edited feature's; empty for anything else (curves
  of several sketches, chained ones, an area in the sketch plane, curves
  that make no profile).

Code: `core/model/src/features/curve_loop/spatial_loops.rs`
(`spatial_loops`, `loops_taken`), `Document::spatial_loops`
(`core/model/src/document/spatial_loops.rs`: worked out when asked, once
for each evaluation of a sketch), `core/model-api/src/spatial_profiles.rs`.
Tests: `spatial_loops_tests.rs` beside the code (flat, twisted, open,
shared, cut and crossing loops, holes),
`core/model-tests/features-extrude/src/spatial_loop_plane_4223_tests.rs`
(`the_loop_is_offered_as_the_extrusion_takes_it`),
`cli.spatial_loop_profiles` with `cli.spatial_loop_profiles_reopened` (the
query, and each feature's volume with the real kernel),
ui-spatial-loop-profiles (the panels).
