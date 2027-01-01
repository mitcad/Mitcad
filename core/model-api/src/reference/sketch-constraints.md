# Sketch constraints and dimensions

The model API reference of constraints, dimensions and degrees of freedom of sketches. [README.md](README.md) lists every topic file.

The commands that add, change and remove constraints and dimensions
(`sketch.add_constraint`, `sketch.add_dimension`, `sketch.set_dimension`,
`sketch.set_driven`, `sketch.set_signed`, `sketch.set_diameter`,
`sketch.set_active`, `sketch.remove`) and the `sketch` query that reports
the degrees of freedom have their entries in
[sketch-geometry.md](sketch-geometry.md). This file has the rules those
commands follow, the kinds of constraints and dimensions with more to say
than a line of the definition, and the entries of Equal Spacing, Auto
Constrain and Show Dimensions.

## Adding constraints and dimensions

### A constraint replacing a redundant one

A new constraint the others imply in full (it raises the solve's
redundant count and takes no degree of freedom away) is refused: "the new
constraint would over-constrain the sketch: it takes no freedom away, the
others already fix all it constrains"; a new driving dimension "the new
dimension …". When it is implied only in part, `sketch.add_constraint`
first removes the older constraints it makes redundant, as the user's last
intent (`SketchEdit::drop_implied` in `core/sketch/src/edit.rs`): a
rectangle standing on a projected line, its bottom `horizontal` and its
left corner `coincident` with the line's left end; a `coincident` of its
right corner with the line's right end fixes the corner's x, which
nothing else does, and its height, which the left corner and the
`horizontal` already fix. The `horizontal` goes and the `coincident` is
added:

- `sketch.add_constraint` removes older geometric constraints from the
  redundant sets the new constraint makes (the solver's diagnosis), one
  at a time, each only when it lowers the redundant count, until the
  count is back where it was before the command; the new constraint must
  still take at least one degree of freedom away. When that does not
  bring the count back, nothing is removed.
- Never removed: a dimension, a fixed entity, an `equal_spacing` and a
  constraint on projected geometry (the links that hold the sketch to the
  model). When nothing can be removed, the new constraint is added as long
  as it takes at least one degree of freedom away; its redundant part is
  listed in the `sketch` query's `redundant` and `partly_redundant`, as
  information (see "Rounded corners of offsets and partly implied
  constraints" in [sketch-geometry.md](sketch-geometry.md)). A constraint
  that contradicts the others (a dimension of another length) fails the
  solve and is refused (see [Conflicting
  constraints](#conflicting-constraints)).
- The result lists the removed constraints in `removed` and, with their
  types, in `implied_removed`: `[{"constraint": "k1", "type":
  "horizontal"}]`. The command is one undo step: undo restores them.
- The sketch tools show it as a hint (`Horizontal removed: implied by the
  new Coincident`), also for a constraint a snap makes while drawing.
- The removal tries first the constraints on the new constraint's own
  movable geometry (its points and curves and the points of those
  curves, not fixed ones such as an axis or the origin), then the others,
  each group in id order: a Symmetry of two circles replaces the
  constraint that held one of the circles, not one further along the
  chain its position follows from.

### A constraint only checked

`sketch.add_constraint` with `"check": true` runs the same edit on a copy
of the design and drops it: nothing changes, not the sketch, its
solution, the undo history or the evaluated design
(`Document::check_sketch_edit` in `core/model/src/document.rs`). When
the constraint would be added the answer is `{"check": true}`, with the
`merged` and `implied_removed` the command would give; otherwise the
command is refused with the words the plain command would give (implied
by the others, a conflict, a kind of curve it does not take). With
`auto` it checks the automatic addition.

The sketch's Horizontal/Vertical asks with it which direction to add
(`app/COMMANDS.md`, "Horizontal/Vertical in the other direction"): two
points nearer to level whose heights are already held, the fixed point
p1 (-10, 6) and p2 held on a fixed line along y = 0, refuse
`horizontal_points` (a conflict) and take `vertical_points`, which puts
p2 at (-10, 0). Tests:
`core/model-tests/sketch-constraints/src/sketch_constraint_check_2184_tests.rs`.

### Automatic drawing constraints

The sketch tools add the constraints the geometry they have just drawn
already satisfies (`app/COMMANDS.md`): an end at a circle's quadrant is
held on the circle and level or plumb with its centre, a line drawn level
gets `horizontal`, a line ending where it touches a circle gets
`tangent`. They add them with `sketch.add_constraint` and `"auto": true`,
which adds the constraint only when that is safe
(`SketchEdit::add_constraint_if_safe`, `core/sketch/src/auto.rs`):

- the others do not imply it, in full or in part: the redundant count
  does not rise. Unlike a plain `sketch.add_constraint`, no older
  constraint is removed in its favour ([A constraint replacing a redundant
  one](#a-constraint-replacing-a-redundant-one)),
  no Symmetry is fitted, and a `coincident` of two curve ends is refused
  ("a coincident of two curve ends joins them; add it as a plain
  constraint") instead of joining them into one point;
- the sketch still solves with it (no conflict);
- the solve moves no point and changes no radius by more than 1e-9 mm
  (`AUTO_CONSTRAINT_TOLERANCE`): the geometry stays as drawn.

Otherwise the command is refused and nothing changes. The message a person
reads starts with `auto constraint: `; its detail says why after `auto
constraint k<n>: `: `redundant`, `conflict: <the solver's reason>` or
`moves p3 by 1.000e-2 mm` (the point or curve that moved most). The tools
skip such a constraint without a hint and log the reason. Accepted, the
result is that of any `sketch.add_constraint` (`constraints`: the new
id). Order matters for a tangent: a line end first held on a circle
(`coincident`) is then tangent there, at the shared point; the tools add
the end holds first.

Example: a circle of radius 10 about the origin and a line from
(-20, 10) to (0, 10). `coincident` of the line's end with the circle,
`vertical_points` of that end and the centre, and `tangent` of the
circle and the line are added; a `horizontal` of the line is then
refused as `redundant` (the end above the centre on the circle and the
tangent make the line level), and so is the same tangent again. A
`horizontal` of a line 0.01 mm off level is refused as `moves p… by
5.000e-3 mm`, where a plain `sketch.add_constraint` would level it.

Tests: `core/model-tests/sketch-constraints/src/sketch_auto_1024_tests.rs` (mock
kernel); the application's use in `app/tests/sketch_snap.cpp`
(`autoConstraintTests`), step 7 of `tools/ui-sketch-tools-test.sh`.

### Conflicting constraints

A sketch whose constraints and dimensions contradict each other does not
solve, and its message says what cannot hold in the words the user sees,
never by ids (`sketch/conflict.rs`): a constraint by its type and the
entities it is on ("the Equal between two lines", "the Horizontal on a
line"), a dimension by its value ("the 2.00 mm distance", "the 45.00°
angle"), the first three named and the rest counted ("and 4 more");
fixed entities are summarised as "projected geometry" (or "fixed
geometry" when none is projected), never listed.

- A sketch that does not solve (its `error`, the timeline's): every
  constraint and dimension of the conflict, "conflicting constraints: the
  Equal between two lines, the 2.00 mm distance and 3 more can't all
  hold with projected geometry". The ids are the `sketch` query's
  `conflicts`.
- A `sketch.*` edit refused for a conflict names what blocks the change:
  "the Equal between two lines can't hold with the fillet". Of the
  constraints and dimensions of the conflict, those the user had (not
  fixed geometry, not what the command adds itself, such as a fillet's
  tangents and radius, not a dimension whose value it changes or what
  it activates), each is left out in turn; those whose leaving out lets
  the sketch solve with the least movement of the points that were
  there are named (up to 24 are tried; more, or none found, and all of
  them are named). The change is named by the command: the fillet, the
  chamfer, the trim, the new constraint, the new dimension, the new
  value, the activated constraints, … With no constraint of the user's
  in the conflict: "the new dimension can't hold with fixed geometry".
- The refusal's last line lists the named ones' ids, for agents, the log
  and the application: `[conflicts: k5]`, `[conflicts: none]`
  (`conflict::split` takes it off). The application shows the message
  without it and paints those constraints and dimensions, and the
  curves and points they are on, in the view while the message shows.
- The sentences above are the agents' text (the detail of the message,
  `notice::FeatureError`); a person reads one whole message for each case
  ("Sketch conflict messages as whole messages" in
  [sketch-geometry.md](sketch-geometry.md)).

### Inactive constraints and dimensions

A sketch constraint or dimension can be inactive: kept in the sketch and
shown, but left out of the solve until it is activated. An import makes
the constraints and dimensions of a file's sketch that keep it off the
file's geometry inactive instead of leaving every constraint out
(core/import/docs/f3d.md, freecad.md); the user sees what was left out
and activates or deletes it.

In the definition, an inactive constraint or dimension has
`"active": false` and an optional `inactive_reason`, both written only
for an inactive one:

```json
{"id": "k7", "type": "coincident", "point": "p3", "entity": "c5",
 "active": false, "inactive_reason": "not met in the imported file"}
```

- The solve leaves inactive constraints out; an inactive driving
  dimension keeps its parameter and value but drives nothing (its value
  is not checked against its range). An inactive driven one constrains
  nothing either way, so it still measures: its reference parameter, and
  what uses it, never keep a stale value. The spacing dimension of an
  inactive equal spacing is left out with it. Drawings leave inactive
  dimensions out.
- Edits keep what an inactive item asks for: Extend and Trim keep an
  inactive length of the line, and Extend never re-measures an inactive
  dimension on the end it moves (an imported one keeps the file's value);
  a point merge (two curve ends made coincident) that makes an inactive
  constraint the same as an active one keeps the active one.
- `sketch.set_active` sets the flag: `{"cmd": "sketch.set_active",
  "sketch": "F1", "items": ["k7", "k9"], "active": true}`; `active` false
  with an optional `reason`. Activating is refused, the sketch left as it
  was, when the sketch then does not solve (`cannot be activated: the
  Vertical on a line can't hold with the activated constraints`, then
  `[conflicts: k3]` on its last line; see [Conflicting
  constraints](#conflicting-constraints)) or when an activated one is
  implied by the others (over-constraining, as `sketch.add_constraint`
  refuses it). One undo step, `Activate in Sketch1` or `Deactivate in
  Sketch1`. An equal spacing takes its spacing dimension with it either
  way, and activating the spacing dimension activates its equal spacing,
  since it applies only with it; deactivating the dimension alone leaves
  the equal spacing. A copy (`sketch.move` with `copy`) of an inactive
  constraint is inactive too.
- The `sketch` query: each constraint and dimension with its `active` and
  `inactive_reason` as in the definition; an inactive driving dimension's
  `measured` is its value. A spacing dimension the solve does not apply
  (its equal spacing inactive) has `"active": false` and the equal
  spacing's `inactive_reason` there, so that it is drawn as it acts.
  `unmet_inactive` (only when not empty) lists the inactive ones the
  solved geometry does not meet (1e-4 mm): those whose activation would
  move it.
- Model: `Constraint::active`, `Dimension::active` and their
  `inactive_reason` (`core/sketch/src/lib.rs`),
  `SketchDef::dimension_applied`, `SketchStatus::unmet_inactive` and
  `sketch::solve::unmet` (`solve.rs`), `SketchEdit::set_active`
  (`modify.rs`).

The sketch view draws inactive constraints and dimensions in pink, their
frames and lines dashed; the tooltip says `Not applied: <reason>`. The
context menu of selected inactive ones offers **Activate**, of active
ones **Deactivate**; Delete removes them as any other
(`app/COMMANDS.md`). For UI tests the sketch view logs where each inactive
constraint's symbol is (`Constraint k1 glyph at x,y`) when the view or the
sketch moves it.

Classes: the model's. Tests: `api::sketch_inactive_tests` (the solve
leaves an inactive constraint out, a contradicting activation refused,
activation and undo, delete; an inactive dimension keeps its value and
drives nothing; the file round trip; a point merge keeps the active
duplicate, an equal spacing and its dimension set aside and activated
together, Extend keeps inactive values, an inactive driven dimension keeps
its reference measured), the imports' (`sketch::inactive`,
`tests::constraint_tests`, `freecad::tests`),
`tools/ui-sketch-inactive-test.sh` (drawn inactive, its tooltip, Activate
refused and applied, undo, Delete).

## Kinds of sketch constraints

### Coincident of a point and a round curve

`sketch.add_constraint` with a `coincident` of a point of the sketch and a
circle, an arc, an ellipse or an elliptical arc (not `auto`) puts the
point at the place on the curve nearest where it stood before the
constraint, among the places its other constraints allow; the curve and
the circles offset from it keep their centre and size. The sketch is
first solved with the curve held still (a fix the definition does not
keep) and the point dragged toward where it stood; that solution is the
start of the command's solve. When the point cannot reach the curve held
still (a fixed point off a free circle), nothing of this is done and the
solve moves the curve. A point already on the curve, a fixed or projected
point, a curve's own point and a curve a derived offset computes (held by
`offset_hold`) are left to the plain solve. `near` (the place the curve
was picked) does not change it: a click and a selection give the same.
With `check` the answer is the same and nothing changes.

The solve's start for an exact offset's result end that a constraint or a
driving dimension holds and that would else be free (an open chain's
first or last end) is its stored place, moved onto the result's line or
circle, where it was the offset of its source's end. A line's end dragged
down from its source's end and then held by Coincident on a circle it
crosses twice stays at the crossing it was placed at, and a sketch with
such an end reopens as it was saved.

Code: `SketchEdit::place_on_round` in `core/sketch/src/round_coincident.rs`
(called from `add_constraint_edit` in `core/model-api/src/sketch.rs`);
`placement` in `core/sketch/src/offset.rs` (`seed`). Tests:
`core/model-tests/sketch-constraints/src/sketch_coincident_round_nearest_4497_tests.rs`
(mock kernel: a vertical line's end below a free circle, from the selection
and picked at the far side; an offset circle; an ellipse; an offset's line
end dragged off its source's end).

### Tangent of a line and an ellipse

`sketch.add_constraint` with `{"type": "tangent", "a": …, "b": …}` takes
a line and a full ellipse, in either order. Tangent with Shift+T, the
button with a selection and the picks of the Tangent command send the
same constraint. The definition is the plain tangent's (`{"type":
"tangent", "a", "b"}`, `at` optional).

- **At a shared point.** When a point is on both curves (an end of the
  line held on the ellipse by a `coincident`, a point held on both, or
  the constraint's `at` when it is one), the line is held square to the
  ellipse's normal there (the gradient of the ellipse's implicit
  equation, one equation). The point then slides along the ellipse and
  the line turns with it: a line whose end is on an otherwise fixed
  ellipse keeps two degrees of freedom.
- **Free contact.** Otherwise the constraint has a contact parameter `t`
  of its own on the ellipse, with two equations: `E(t)` on the line and
  the line along `E'(t)`. `t` starts at the nearer (to the line segment)
  of the two places where the ellipse runs in the line's direction, so
  the line comes to touch the ellipse on the side it is on; the solve
  then carries `t` along as the ellipse changes or the line is dragged,
  and a design opened again starts at the contact the line has. One
  degree of freedom less.
- An elliptical arc takes a line only at one of its ends (the Sketch
  Fillet join); another ellipse or a spline is refused with `an ellipse is
  tangent only to a line, a circle or an arc`.

Solver: `core/solver/src/system.rs` (`setup_ellipse_line`,
`ellipse_line_contact`), `prepare.rs` (`TanPlan::EllipseLineAt`,
`TanPlan::EllipseLine`), `equations.rs` (`EqKind::EllipseOnLine`,
`EqKind::TanEllipseLineAt`, with `EqKind::DirEllipse` for the
direction). Tests: `core/solver/tests/planar/ellipse_line_tangent_4623.rs`
(free contact in either order, outside and crossing the rim; the side
kept through radius changes and drags; the end held on the ellipse, two
degrees of freedom), `sketch_ellipse_line_tangent_4623_tests`
(`sketch-constraints`: the model commands, undo, redo, saved and
opened).

### Tangent at a point inside a spline

`sketch.add_constraint` with `{"type": "tangent", "a": …, "b": …}` takes
a line, a circle or an arc and a `spline` or `fitted_spline`, in either
order, drawn or projected. Where they touch:

- **At a shared point.** A point of the line, circle or arc that a
  `coincident` holds on the spline, or that is one of its fit points, is
  the contact. The tangent adds one equation, the direction at that
  point's own place on the spline, so it takes one degree of freedom and
  the point still slides along the spline as the others allow. `at` names
  the point when the two share several; without it, or when `at` is not
  on both curves, it is the one where they run nearest to the same
  direction. The `coincident` stays, and the same tangent again is refused
  as already implied.
- **At a spline's end** on the other curve, as before: the first control
  leg along it. `at` that names a shared point inside the spline goes
  first.
- **Free contact.** Otherwise the tangent has a contact parameter of its
  own, with two equations. A tangent that already touches the spline
  elsewhere than at a shared point stays there: a line whose end is held on
  the spline and that touches it farther along.

`check` answers the same. Solver: `core/solver/src/prepare.rs`
(`places_inside`, `touching_place`, `TanPlan::SplineShared`), `system.rs`
(`touches_spline`). Tests:
`core/solver/tests/planar/tangent_spline_shared_8057.rs`,
`sketch_tangent_spline_shared_8057_tests` (`sketch-constraints`) and
`cli.sketch_tangent_spline_reported` (the reported design, skipped without
it).

### Symmetry of circles with fixed radii

A `symmetric` constraint of two circles or two arcs mirrors their
centres and makes their radii equal (an arc: its ends mirrored, start to
end). When the others already make the radii equal (both dimensioned,
or an `equal`), `sketch.add_constraint` leaves the radius equality out
(`SketchEdit::fit_symmetric` in `sketch/edit.rs`) and stores the
constraint with `"radii": false`: it then mirrors the positions only
(the centres, and an arc's end directions from its centre), so that it
takes what is not fixed yet instead of over-constraining the sketch:

- Implied in part, it replaces the older geometric constraints it makes
  redundant, as in [A constraint replacing a redundant
  one](#a-constraint-replacing-a-redundant-one), never a
  dimension: four Ø10 circles in a dimensioned square, the bottom left
  one free along a construction diagonal (1 degree of freedom), and a
  Symmetry of the two left circles about the x axis: the radii are left
  to the dimensions, the bottom left centre's `coincident` with the
  diagonal goes, and the sketch is fully constrained.
- Implied in full, it is refused (`the new constraint would
  over-constrain the sketch: …`).
- Without `radii`, or with two radii free, the radii are made equal.

### Symmetry about a center point

A `symmetric` constraint whose `axis` is a point instead of a line keeps
its two points, or its two lines, circles or arcs, a half turn apart
about that point: the point is the middle of each pair, so the two stay
opposite each other and the same distance from it as the geometry
changes. The center is any point of the sketch: the origin (`sketch.axis`
with `"origin"` gives its point), a standalone point, a curve's end, or
the midpoint of a line or an arc (`c4:mid`). A free center moves with the
pair; a fixed one holds it. A line as `axis` mirrors about the line
(`"axis": "c4"`).

```json
{"cmd": "sketch.add_constraint", "sketch": "F1",
 "constraint": {"type": "symmetric", "a": "p1", "b": "p4", "axis": "p9"}}
{"cmd": "sketch.add_constraint", "sketch": "F1",
 "constraint": {"type": "symmetric", "a": "c3", "b": "c6", "axis": "p9"}}
```

- Two points (or midpoints): the second is the first turned half a turn
  about the center (two degrees of freedom).
- Two lines: each end of one is opposite an end of the other, the ends
  paired as they are nearest when the constraint is added (four degrees
  of freedom). Two endpoint pairs constrained one by one give the same
  relation; the lines' Symmetry about the same center after them is then
  refused as over-constraining.
- Two circles: the centers opposite and the radii equal; two arcs: the
  centers and the starts opposite, the end in the turned direction (a
  half turn keeps an arc's direction, so a start pairs with the other's
  start). With `radii: false`, chosen as for a line (see [Symmetry of
  circles with fixed radii](#symmetry-of-circles-with-fixed-radii)) when
  other constraints fix both radii already, only the centers and the end
  directions.
- Two arcs: an arc's end (without `radii` also its start) is held by its
  direction from the center, as the wrapped oriented angle to the turned
  direction. It has no solution at the opposite direction, so a drag that
  turns one arc's end by more than a quarter turn at once does not flip
  the other arc's end to the far side of its circle.
- An ellipse's or elliptical arc's own point is a center too: the end of
  its major axis (its `major` point) or a point held on it by a
  Coincident. The point goes to the middle of the two and the ellipse
  changes its size to follow. Where the point was held on the line
  between the two, the Symmetry implies that Coincident, which goes in
  its favour (`implied_removed`). A radius dimension of the ellipse, or
  anything else that keeps the point off the middle, refuses the Symmetry
  and is named and listed as in every conflict.
- Refused: a center that is one of the two points (`an entity is
  constrained to itself`), a curve other than a line as `axis`, two curves
  of different kinds, ellipses and splines (as about a line).
- Merging the two points of a Symmetry about a center makes the point
  coincident with the center. The conflict and partly-redundant texts
  name it "the Symmetry between two points about a point".
- `sketch3d.convert` keeps a Symmetry about a point as an in-plane
  relation of the sketch plane (listed in `kept` and `in_plane`): the
  pairs stay a half turn apart about the center when the 3D sketch's
  points are dragged, and `sketch3d.convert_to_2d` gives the same
  `symmetric` constraints back. A Symmetry about a line's or an arc's
  midpoint (`c4:mid`) is refused as every relation on a midpoint is:
  "hold a point there with Midpoint before the conversion".
- The `.FCStd` import turns a Symmetric of two points about a point into
  a `symmetric` constraint with that point as its `axis`, with no helper
  geometry. Where the center is joined to one of the two points, which a
  Symmetry about a center refuses, the import holds the center at the
  middle of a construction line between the two points with a Midpoint.

Code: `ConstraintKind::Symmetric` with `axis` a `Ref`
(`core/sketch/src/lib.rs`, checked in `def.rs`, solved in `solve.rs` as
the solver's `Rotated` by pi for points and `SymmetricAbout` for curves,
`core/solver`; its equations in `core/solver/src/prepare.rs`),
`Translator::translate` (`core/import-fcstd/src/sketch.rs`). Tests:
`core/solver/tests/planar/symmetric_about_3394.rs`,
`core/sketch/src/symmetry_center_3394_tests.rs` and
`core/model-tests/sketch-constraints/src/sketch_symmetry_center_3394_tests.rs`
(lines, circles and arcs about the origin through drags, the two endpoint
pairs of two lines, a movable center through undo, redo and a reopened
design, a repeated and a contradicting constraint);
`a_symmetry_about_a_point_is_the_symmetry_about_a_center`
(`core/import-fcstd/src/tests.rs`),
`core/solver/tests/planar/symmetric_about_drag_3455.rs` (an arc's end,
and without `radii` its start, dragged five and three times by 110 to
150 degrees each; the center dragged far) and
`core/model-tests/sketch-constraints/src/sketch_symmetry_center_3d_3455_tests.rs`
(lines, arcs and points about the origin and a free point, kept through
the conversion, drags in the 3D sketch and the conversion back; a
midpoint center refused) and
`core/model-tests/sketch-constraints/src/sketch_symmetry_ellipse_point_6371_tests.rs`
(a line's ends about the end of the major axis of an ellipse and of an
elliptical arc, and about a point held on each, through drags, undo, redo,
a reopened design and a changed dimension; a radius dimension that blocks
it named).

### Midpoints as constraint points

A constraint's point may be the midpoint of a line or an arc, written
`c<n>:mid` (`"c4:mid"`), without a point entity there:

- **Where.** Coincident's `point` and `entity`, Horizontal and Vertical of
  two points (`horizontal_points`, `vertical_points`: `a`, `b`) and
  Symmetry's `a` and `b` (as a point: the other one a point or a midpoint
  too) and its `axis` (a Symmetry about a center point). Among the
  dimensions, the distances between points and the distance from a line
  take it ("Sketch dimensions from midpoints" in
  [sketch-geometry.md](sketch-geometry.md)). Nothing else takes it: not
  Midpoint, Equal Spacing (whose `c4` anchor stays a line's midpoint or a
  circle's or arc's centre), Tangent's `at`, the other dimensions,
  `sketch.set_fixed`, `sketch.remove` or a selection; a plain entity id
  never reads as one.
- **What.** The midpoint as the curve has it: a line's `(start + end) / 2`,
  an arc's point halfway along it (counter-clockwise from its start). The
  solve holds a point of its own system there (two unknowns, two
  equations, so the degrees of freedom are as for a point entity held
  there by a Midpoint constraint, without that point's own two); the
  constraint follows the curve as it is edited, dragged or solved. The
  sketch query lists the constraint with the id as written (`"entity":
  "c3:mid"`); no entity is added.
- **Refused.** The midpoint of any other curve (`k9: c9 is a circle,
  expected line or arc`), and a curve's midpoint with the curve itself or
  with its midpoint again (`k9: an entity is constrained to itself`), before
  the solve.
- **Edits.** Removing the curve removes the constraints on its midpoint, as
  any constraint on a removed entity goes. Trim, Extend, Extend to Meet,
  Break and Split at Point drop them as they drop a Midpoint constraint on
  the curve, whose middle moves (Break and Split with their note). Copy and
  paste, Move/Copy, Mirror, Sketch Scale and patterns name the copy's
  midpoint. Convert to 3D Sketch makes a point coincident with a midpoint a
  Midpoint relation of the 3D sketch; it refuses any other constraint on a
  midpoint: `a constraint holds the midpoint of a line or an arc, which a 3D
  sketch does not take: hold a point there with Midpoint before the
  conversion`. A copy of the planar geometry into a 3D sketch leaves those
  constraints out, counted with the others it leaves out.

The sketch tools (`app/sketch/EditTools.cpp`): Coincident,
Horizontal/Vertical and Symmetry pick a line's or an arc's midpoint where
the drawing tools snap to one (the snaps' midpoint triangle shows it under
the pointer, a point there wins), and add the constraint with it; the other
constraint tools do not take it. Endpoint and whole-curve picks work as
for any other point or curve.

Tests: `cargo test -p mitcad-sketch midpoint_refs_3356`
(`core/sketch/src/midpoint_refs_3356_tests.rs`),
`core/model-tests/sketch-constraints/src/sketch_midpoint_picks_3356_tests.rs`,
and the UI test `sketch-midpoint-picks`
(`tools/ui-sketch-midpoint-picks-test.sh`).

### Constraints on control polygon segments

The straight segment between two consecutive control points of a spline
by control points (`"type": "spline"`, its `control` list) is a line
operand of constraints and dimensions, in 2D and 3D sketches
(`core/sketch/src/polygon_segments.rs`). A segment is written
`"<curve>:<point>-<point>"`, e.g. `"c5:p2-p3"`: the spline and two of its
control points that follow each other in its `control` list, in that
order (a closed spline's last and first control point too). It acts as
a line from the first point to the second: the solver moves the two
control points, so a driving value reshapes the spline, and the line
adds no unknowns. A fit point spline, a conic and an equation curve have
none.

- 2D constraints: `segment_horizontal`, `segment_vertical` (`segment`),
  `segment_parallel`, `segment_perpendicular`, `segment_equal`,
  `segment_collinear` (`segment`, `to`: a line of the sketch or another
  segment), `segment_coincident` (`point`: a point or `<curve>:mid`,
  `segment`: the point is on the segment's line, also past its ends, as
  Coincident on a line) and `segment_midpoint` (`point`, `segment`: the
  point is halfway between the two control points).
- 2D dimensions: `segment_length` (`segment`, the distance between its
  two points, a length) and `segment_angle` (`segment`, `to` as above,
  `reverse`: the other direction of `to`, written only when true; 0 to
  180 degrees, an angle). Both may be driven, as other dimensions.
- 3D relations (`sketch3d.add_constraint`): `segment_align` (`segment`,
  `axis` `x`, `y` or `z` of the sketch, `sense` `positive` or
  `negative`), `segment_align_along` (`segment`, `direction` in the
  sketch's coordinates, `sense`), `segment_parallel`,
  `segment_perpendicular` (`segment`, `to`: a line, an arc's or circle's
  normal, or another segment), `segment_equal` (`segment`, `to`: a line
  or another segment). 3D dimensions (`sketch3d.add_dimension`):
  `segment_length` (`segment`) and `segment_angle` (`segment`, `to` as
  for Parallel).
- `sketch.add_constraint`, `sketch.add_dimension`, their 3D forms,
  `dof`, `conflicts`, `set_dimension`, Undo, Redo, saving and opening
  work as for any other constraint or dimension
  (`"dimension": {"type": "segment_length", "segment": "c5:p2-p3"},
  "value": 25`). Conflict texts name them "the Horizontal on a control
  polygon segment", "between two control polygon segments", "between a
  control polygon segment and a line".
- Refused, in words: a curve that does not exist or is no spline by
  control points ("c4 is not a spline by control points"), two
  control points that are not next to each other ("p1 and p3 are not
  consecutive control points of c5"), a segment written against the
  control points' order ("write it c5:p2-p3"), a `to` that is no line,
  a segment constrained to itself, a point held on or at the middle of a
  segment that ends at it.
- Two segments of one spline may be held to each other, also two that
  share a control point; a merge of two points keeps such a constraint
  unless the two segments, or the held point and an end of its segment,
  become one.
- An edit that leaves a segment out of its spline (Insert Point between
  its two points, Remove Point of either, Break, a changed control list)
  drops the constraints and dimensions on it in the same edit, so in the
  same undo step (`SketchEdit::finish`, `SpatialEdit::finish`,
  `drop_lost_segments`); one is never moved to another segment. Remove
  Point drops them as it drops any item naming the point.
- Copies, pattern copies, Move, mirror and paste rename the segment's
  parts with the spline (a quarter turn swaps `segment_horizontal` and
  `segment_vertical`). A 3D sketch flattened to a planar one keeps them
  (`segment_align` along the sketch's X or Y as `segment_horizontal` or
  `segment_vertical`; along Z, `segment_align_along` and a relation to a
  normal are left out). Converting a planar sketch to a 3D sketch is
  refused while a constraint or dimension holds a segment ("delete it
  before the conversion and add it again in the 3D sketch"); pasting a
  planar sketch's items into a 3D sketch leaves them out.

Tests: `core/sketch/src/polygon_segments_4706_tests.rs` (the written
form, the checks and their words, the kinds' references),
`sketch_polygon_segments_4706_tests` (`core/model-tests/sketch-constraints`:
a driving length and angle that reshape a spline, Parallel to a line,
Equal and a driven length; Insert Point and Remove Point dropping their
dependents in one undo step; the refusals; a 3D sketch's Align X,
length, Parallel and driven angle; saved and opened);
`core/sketch/src/polygon_segments_6573_tests.rs` and
`sketch_polygon_segments_6573_tests` (`core/model-tests/sketch-constraints`):
Coincident, Midpoint and Collinear on segments, kept through a drag, undo,
redo and reopening, dropped with their segment, kept by a merge, refused in
words.

### Constraints on Fit Point Spline handles

A `fitted_spline`'s tangent handles ("Tangent handles of fit point
splines" in [sketch-geometry.md](sketch-geometry.md)) take constraints and
dimensions of their own, so that a spline can be fully constrained
without construction lines (`core/sketch/src/spline_handles.rs`). A
handle is written `"<curve>:<point>:<side>"`, e.g. `"c4:p3:after"`: the
tip after (or `before`) fit point `p3` of `c4`, as a line from the fit
point to the tip. An open spline has no handle before its start or after
its end; an equation curve has none.

- Constraints: `handle_horizontal`, `handle_vertical` (`handle`),
  `handle_parallel`, `handle_perpendicular` (`handle`, `to`: a line, a
  sketch axis, or another handle), `handle_collinear` (`handle`, `to` as
  they: on one line with it), `handle_equal` (`a`: a handle, `b`: a line,
  whose length the handle's is, or another handle) and `handle_tangent`
  (`handle`, `curve`: a circle or an arc its line touches).
- The tip as a point: where a relation takes a line's or an arc's midpoint
  (`"c4:mid"`) it takes a tip, written as its handle (`"c4:p3:after"`).
  Constraints: `coincident` (`point` and `entity`: on a point, a midpoint,
  another fit point's tip, or on a line, an axis, a circle, an arc or
  another curve), `horizontal_points` and `vertical_points` (`a`, `b`),
  `symmetric` (`a`, `b` as points, `axis` as a center) and
  `segment_coincident` (`point`). Dimensions: `distance`,
  `horizontal_distance`, `vertical_distance` (`a`, `b`) and
  `point_line_distance` (`point`). Nothing else takes it, and no point is
  made; the sketch query lists the relation with the id as written.
- `sketch.add_constraint` of one of these with other geometry turns the
  handle to the geometry, which stays where it is, when the handle can
  meet it there; else the solve moves both as for any constraint.
- Dimensions: `handle_length` (`handle`: fit point to tip, in sketch
  millimetres; slot `dimensions[k3].handle_length`, a length) and
  `handle_angle` (`handle`, `to` as above, `reverse`: the line's direction
  reversed, written only when true; the angle from the handle to the
  line's direction, start to end, or to the other handle, 0 to 180
  degrees; slot `dimensions[k3].handle_angle`, an angle). Both may be
  driven, as other dimensions.
- `sketch.add_constraint` and `sketch.add_dimension` take them as any
  other (`"dimension": {"type": "handle_length", "handle": "c4:p1:after"},
  "value": 5`); the `dof`, `conflicts`, `set_dimension`, Undo and Redo work as
  for any other constraint or dimension.
- In the solve a fit point a handle constraint or a driving handle
  dimension names, or one that takes its tip (active and not left out),
  has a free tangent: two
  degrees of freedom, started from its own tangent or the automatic one
  it had, which the handle relations take away. Without such a relation
  the tangent is no unknown of the solve; control point splines,
  equation curves and 3D sketches have no handle unknowns. The solved tangent is
  stored as the fit point's own tangent (its `tangents` entry), so that
  the curve keeps its shape when the relations go; the curve still passes
  through every fit point, and a handle's length holds when the
  neighbouring fit point moves.
- The two sides of a fit point share one tangent: they stay opposite
  (also at a closed spline's seam), and a relation between them is
  refused ("the two sides of a fit point share one tangent"). At an end
  a `tangent` constraint holds, the direction is the constraint's and only
  the handle's length is free, so a handle direction there is redundant
  or in conflict; at an end a `smooth` constraint holds, the handle
  follows the join.
- Handles of two fit points of one spline may be held to each other. A
  merge of two points (a line's end made coincident with the spline's
  end), Join Open Ends, Remove Duplicates and Clean Up keep such a
  constraint or dimension, the handle at the point that stays. It goes
  when both handles are then at one fit point, or when the spline no
  longer has one of them: Join Open Ends made its own two ends one point
  (it does not when an end has a tangent of its own, as one an active
  handle constraint or a driving dimension holds has), or Remove Point
  took an open spline's end, and the next fit point lost its outer
  handle. What goes is listed in `removed`.
- `sketch.trim` and `sketch.break` (Break and Split at Point) make a fit
  point spline a spline by control points, which has no tangent handles:
  every constraint and dimension that names a handle or a tip of it goes,
  also at an end that stays, listed in `removed` and counted in `notes` in
  words. The pieces keep the shape the spline had, and so does another
  spline whose handle was held to one of its handles.
- Refused, in words: a curve that is no fit point spline, a point that
  is no fit point of it, a side an open spline has not there, an
  equation curve ("an equation curve follows its formulas and has no
  tangent handles"), a `to` that is neither a line nor a handle, a
  `curve` that is no circle or arc, a tip coincident with its handle's own
  fit point ("a handle's tip cannot be at the handle's own fit point") or
  with its own spline ("a handle's tip cannot be held on its own spline").
  A tip may be level or plumb with its own fit point and measured from it.
  Converting the sketch to a 3D sketch is refused while a constraint or
  dimension holds a handle ("delete it before the conversion"). The
  conflict texts name them "the ... on a spline handle", "between two
  spline handles" or "between a spline handle and a line".
- A copy, a pattern copy, a Move and a mirror carry them with the spline
  (a quarter turn swaps `handle_horizontal` and `handle_vertical`).
- [Auto Constrain](#auto-constrain-of-a-sketch) dimensions the handles of
  the tangents the solve has free: a tangent its tip's relations hold
  gets none.

```json
{"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": {"type": "handle_horizontal", "handle": "c4:p1:after"}}
{"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": {"type": "coincident", "point": "c4:p2:after", "entity": "p9"}}
{"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": {"type": "handle_equal", "a": "c4:p3:before", "b": "c7"}}
{"cmd": "sketch.add_dimension", "sketch": "F1", "dimension": {"type": "handle_angle", "handle": "c4:p2:after", "to": "c4:p1:after"}, "value": "60 deg"}
```

In the application the Dimension tool and the constraint tools
(Horizontal/Vertical, Parallel, Perpendicular, Equal, Collinear, Tangent,
Coincident) show and pick the handles of every editable Fit Point Spline
as they pick lines, or their tips as points: one handle gives a length, a
handle and a line or another handle an angle or the tip's distance, a
handle and a point the tip's distance; the labels and glyphs sit on the
handle.

Code: `core/sketch/src/spline_handles.rs`, `solve.rs`; the solver's
`add_fitted_spline_with_handles` and `Constraint::Handle*`
(`core/solver/src/spline.rs`). Tests:
`core/solver/tests/planar/spline_handles_3619.rs`,
`core/sketch/src/spline_handles_3619_tests.rs`,
`core/model-tests/sketch-constraints/src/sketch_spline_handles_3619_tests.rs`;
kept by a merge:
`core/sketch/src/spline_handles_6584_tests.rs`,
`core/model-tests/sketch-constraints/src/sketch_spline_handles_6584_tests.rs`;
gone with a cut: `core/sketch/src/trim_spline_handles_6891_tests.rs`;
tips, and handles with lines, circles and arcs:
`core/solver/tests/planar/handle_tips_6707.rs`,
`core/sketch/src/handle_tips_6707_tests.rs`,
`core/model-tests/sketch-constraints/src/sketch_handle_tips_6707_tests.rs`.

## Kinds of sketch dimensions

### Angle dimensions

An `angle` dimension between the lines `a` and `b` measures one of the
four sectors the two lines' extensions make where they meet, from 0 to
180 degrees. `reverse_a` and `reverse_b` say which: the sector between
the rays `a.end - a.start` and `b.end - b.start`, each reversed where its
field is true. The sector's angle is what the dimension measures and the
solver holds: a new value keeps the side, also one closer to the other
angle. Reversing both rays gives the opposite sector (the same angle);
reversing one, a neighbouring sector (the supplement).

- Sketch Dimension sends both fields, from the sector the value is placed
  in: `cursor - corner = s (a.end - a.start) + t (b.end - b.start)`,
  `reverse_a` = `s < 0`, `reverse_b` = `t < 0`.
- Without either field (a sketch that has neither, `sketch.chamfer`'s
  angle, commands that give neither), the dimension measures the angle
  between the directions when driven, and a driving one the angle between
  the directions or its supplement, whichever is closer to its value
  where the lines are when the sketch is solved. One field alone counts
  as the other false. The `sketch` query and saved files give the fields
  only when the dimension has them.
- Clean Up Projections keeps the side when a line is replaced by one
  running the other way (the replaced line's field is flipped).
- The `.f3d` and `.ipt` imports set both from the file: the sector its
  value is shown in (`textPosition`) when that sector's angle is the
  file's value (within 0.001 rad), else the neighbouring sector nearer to
  the text when the supplement is (without a text position, the sector
  between the directions or a neighbour of it); without a value, or with
  neither angle being it, neither field.
- Any value is taken modulo a whole turn, and one over 180 degrees as the
  rest of the turn: 270 degrees holds 90, 315 holds 45,
  -60 holds 60, 400 holds 40. The same holds for a `handle_angle` and a
  `segment_angle`; the value itself stays as written.

Tests: `core/model-tests/sketch/src/sketch_tests.rs` (`an_angle_dimension_*`),
`core/model-tests/sketch/src/sketch_directions_5804_tests.rs`
(`angles_are_taken_modulo_a_whole_turn`),
`core/sketch/src/tests.rs`, `core/model-tests/sketch-refs/src/projection_tests.rs`,
`core/import/src/tests/constraint_tests.rs`, `tools/ui-sketch-angle-test.sh`.

### Arc sweep dimensions

A dimension of type `arc_angle` (`arc`: an arc) holds the arc's sweep: the
angle from its start to its end as the arc runs, counter-clockwise, in
radians (a person's value in degrees, `"270 deg"`). Unlike an `angle`
between two lines, which measures 0 to 180 degrees, it takes any value
more than 0 and less than 360 degrees. A value outside
that is taken modulo a whole turn (400 degrees holds 40, -30 holds 330);
one that comes to 0 (0, 360, 720 degrees) is refused (`… must be more
than 0 and less than 360 degrees, got 0°`). It takes one degree of freedom away (an arc with a
fixed centre and start and its sweep is fully constrained), measures the
sweep in the sketch query's `dimensions`, and a changed value moves the
arc's end round its circle, across 180 degrees in either direction (the
solver's `ArcSweep`: the turn from the start's direction to the end's
minus the value, wrapped, as an angle between lines; a large change goes
in steps of at most 22.5 degrees). Scaling the sketch keeps it, as it
keeps angles. Trimming, extending or splitting the arc removes it, as an
arc length.

```json
{"cmd": "sketch.add_dimension", "sketch": "F1",
 "dimension": {"type": "arc_angle", "arc": "c1"}, "value": "270 deg"}
```

Center Point Arc (`sketch.arc_center` in the app) keeps a typed Angle as
this dimension, below 180 degrees and at 180 degrees and more, in the
arc's one undo step. A sketch whose arc is held instead by an angle
dimension between construction lines from the arc's centre keeps it; that
one measures up to 180 degrees.

Code: `DimensionKind::ArcAngle` and `ValueRange::Sweep`
(`core/sketch/src/lib.rs`, `def.rs`, `solve.rs`), `Constraint::ArcSweep`
and `EqKind::ArcSweep` (`core/solver`), the app's drawing in
`app/sketch/SketchOverlay.cpp`. Tests: `core/sketch/src/arc_angle_3389_tests.rs`,
`core/solver/tests/planar/arc_sweep_3389.rs`,
`core/model-tests/sketch-constraints/src/sketch_arc_angle_3389_tests.rs`
(90, 180, 270 and 359 degrees through undo, redo and a reopened design;
changed values across 180 degrees; refusals; Sketch Scale).

### Signed point dimensions

A `horizontal_distance` or `vertical_distance` holds the coordinate
offset `b.x - a.x` (`b.y - a.y`) in sketch axes at its value, or
`a.x - b.x` (`a.y - b.y`) with `"reversed": true`. Its
direction is stored, not read from the geometry at each solve, so that no
value is refused for its sign and a value below zero puts `b` on the
other side of `a`. A point `p3` dimensioned from a centre `p1` with

```json
{"cmd": "sketch.add_dimension", "sketch": "F1", "value": "r * cos(angle)",
 "dimension": {"type": "horizontal_distance", "a": "p1", "b": "p3"}}
{"cmd": "sketch.add_dimension", "sketch": "F1", "value": "r * sin(angle)",
 "dimension": {"type": "vertical_distance", "a": "p1", "b": "p3"}}
```

follows the parameter `angle` through all four quadrants, its x with the
sign of `cos(angle)`, its y with the sign of `sin(angle)` (drawn there
first, at a small `angle`). To dimension a point from the sketch origin,
use a fixed point at [0, 0] (`sketch.add_point` with `"fixed": true`) as
`a`.

- The direction of a new dimension: toward where `b` is when it is added
  (`reversed` where `b` lies on `a`'s negative side, level points
  measuring toward `b`), so that it measures a positive value there.
  `"signed": true` (the form of earlier versions) or `"reversed"` given in
  the command sets it instead: `signed` alone is `b - a`.
- A plain negative number (`-20`, `"-20 mm"`), given to
  `sketch.add_dimension` or `sketch.set_dimension`, is stored as its size
  with the direction turned around: the point goes to the other side and
  the value reads 20. An expression keeps its sign inside it (`-w`,
  `r * cos(a)`): below zero, the point lies on the other side.
- A driving dimension's `measured` in the `sketch` query is its value; a
  driven one measures in its direction (`b - a`, or `a - b` when
  `reversed`), as does a driving one added without a value (then the
  size). The app shows every horizontal and vertical distance as its size.
- The `sketch` query and saved files give `"signed": true` on every one
  (its direction is stored) and `"reversed": true` on one that measures
  `a - b`.
- Older designs: a dimension saved with `"signed": true` keeps `b - a`; one
  saved without it (the size, on the side where `b` was solved) takes its
  direction once, from the saved positions, as the sketch is read, so that
  it opens in place. A signed one saved with a plain negative number is
  turned into its size the other way round at the sketch's next edit.
- Sketch Move and Sketch Scale's Angle by a half or quarter turn turn the
  direction around where the turn changes the offset's sign, a quarter
  turn also making it the other axis's distance; Mirror makes no
  dimensions for its copies and leaves the originals' as they are.
- Solver: `HorizontalDistance { signed: true }` keeps side 1 and holds
  `dx - d`, with `d` the value negated for a reversed one
  (`core/solver/README.md`).

`sketch.set_signed` is kept for older scripts: there is
no signed or unsigned to switch between, so it leaves a horizontal or
vertical distance, its value and its point as they are; other dimension
types are refused (`dimension k3 is not a horizontal or vertical
distance`).

```json
{"cmd": "sketch.set_signed", "sketch": "F1", "dimension": "k4", "signed": true}
```

Tests: `core/model-tests/sketch/src/sketch_tests.rs` (`a_signed_point_dimension_*`,
`a_point_dimension_added_without_a_sign_*`, `point_dimensions_round_trip_*`,
`set_signed_leaves_a_distance_*`, `unsigned_point_dimensions_switched_*`),
`core/model-tests/sketch/src/sketch_directions_5804_tests.rs` (every quadrant,
a typed negative number, older designs' signed and unsigned distances,
half and quarter turns, Mirror), `core/sketch/src/directions_5804_tests.rs`,
`core/solver/tests/planar/constraints.rs`
(`signed_distances_follow_through_all_quadrants`).

### Tangent dimensions between circles

A sketch dimension can measure from a circle's or arc's tangent side
instead of its centre: the gap between two circles, or from one circle's
side to a point. Each is the nearest gap, measured along the line through
the centres; its value is a length that must not be negative.

- `tangent_circle_distance` (`a`, `b`: circles or arcs, two different
  ones; optional `side`): with `side` `outside` (the default, not
  written) the gap between two circles outside each other, the distance
  of their centres minus both radii; with `inside`, one within the other,
  the gap between the inner circle's far side and the outer circle: the
  larger radius minus the smaller one minus the distance of the centres.
  Which one is the outer is taken from the radii when the dimension is
  added; `a` and `b` may come in either order.
- `tangent_point_distance` (`circle`: a circle or arc, `point`; optional
  `side`): with `outside` (the default) the point's distance from the
  centre minus the radius, for a point outside the circle; with `inside`
  the radius minus that distance. The point may be another circle's
  centre: the distance from one circle's tangent side to the other's
  centre.
- From a circle's side to a line: `tangent_distance` (`circle`, `line`);
  between centres, the usual `distance` and `point_line_distance` of the
  centre points.
- The far side of each, and `tangent_distance`'s sides, are in [Tangent
  dimensions to the far side](#tangent-dimensions-to-the-far-side) and
  [Tangent distance from a cutting
  line](#tangent-distance-from-a-cutting-line).

Driving ones move the geometry to the value (the solver's
`TangentCircleDistance` and `TangentPointDistance` constraints, equations
`CircleGap` and `CirclePointGap` in `core/solver/src/equations.rs`, with
their derivatives by forward differentiation); a driven one (`"driven":
true`) only measures, and the `sketch` query gives its `measured` value.

```json
{"cmd": "sketch.add_dimension", "sketch": "F1",
 "dimension": {"type": "tangent_circle_distance", "a": "c3", "b": "c5"}, "value": 12}
{"cmd": "sketch.add_dimension", "sketch": "F1",
 "dimension": {"type": "tangent_point_distance", "circle": "c3", "point": "p4", "side": "inside"},
 "driven": true}
```

The Sketch Dimension tool makes them from its right-click menu: Center
or Tangent for each circle or arc picked, and Driving or Driven for the
dimension (`app/COMMANDS.md`, Sketch Dimension).

Tests: `core/solver/tests/planar/constraints.rs`
(`tangent_circle_distance_is_the_gap_between_two_circles`,
`tangent_point_distance_is_the_gap_between_a_circle_and_a_point`),
`core/model-tests/sketch-constraints/src/sketch_tangent_dimensions_1540_tests.rs`
(tangent to tangent and tangent to centre between two circles solve to
the typed value within 1e-6 mm, the gaps inside a circle, and driven ones
that only measure); the UI test `tools/ui-sketch-tangent-dimension-test.sh`.

### Tangent dimensions to the far side

A tangent dimension can measure to a circle's or arc's far side, the
side away from the other item, instead of its near side: from a line to
the top of an arc above it. `side` takes `far` on each tangent dimension:

- `tangent_distance` (`circle`, `line`): `far` measures the centre's
  distance from the line plus the radius. It takes `outside` (the near
  side, the default, not written), `far` and `inside` (the depth of a
  circle the line cuts, see [Tangent distance from a cutting
  line](#tangent-distance-from-a-cutting-line)); `near_far`
  is refused (`k5: a tangent distance to a line takes side outside, inside
  or far`).
- `tangent_point_distance` (`circle`, `point`): `far` measures the
  point's distance from the centre plus the radius, for a point inside
  the circle or outside it. It takes `outside`, `inside` and `far`;
  `near_far` is refused (`k5: a tangent distance to a point takes side
  outside, inside or far`).
- `tangent_circle_distance` (`a`, `b`): `far` measures between the outer
  tangents, the distance of the centres plus both radii; `near_far` from
  `a`'s near side to `b`'s far side, the distance minus `a`'s radius plus
  `b`'s.

As with the near side the value must not be negative, the measurement is
along the line through the centre (and the other centre, or the point, or
the line's foot), and an arc counts as its whole circle: the far side of
an arc is where its circle's far side is. The solver's equations carry it
(`TangentDistance { far }`, `TangentCircleDistance { far_a, far_b }`,
`TangentPointDistance { far }`; `CircleLine`, `CircleGap` and
`CirclePointGap` in `core/solver/src/equations.rs`).

```json
{"cmd": "sketch.add_dimension", "sketch": "F1",
 "dimension": {"type": "tangent_distance", "circle": "c5", "line": "c1", "side": "far"},
 "value": 30}
{"cmd": "sketch.add_dimension", "sketch": "F1",
 "dimension": {"type": "tangent_circle_distance", "a": "c3", "b": "c5", "side": "far"},
 "driven": true}
```

The Sketch Dimension tool makes them from its right-click menu's
**Tangent Far** (`app/COMMANDS.md`, Sketch Dimension).

Tests: `core/solver/tests/planar/constraints.rs`
(`far_tangent_distances_measure_to_the_far_side`),
`core/model-tests/sketch-constraints/src/sketch_tangent_far_2451_tests.rs` (an arc
above a fixed line: a far dimension of 30 puts its top 30 from the line;
`outside` is the default and not written; a driven far one measures; far and
`near_far` between circles and to a point; the refused sides), and step
5 of `tools/ui-scripts/sketch-tangent-dimension.mitcad-ui`.

### Tangent distance from a cutting line

A `tangent_distance` from a line that cuts the circle (or an arc's whole
circle) takes `"side": "inside"`: the depth the circle reaches across the
line, its radius minus the centre's distance from the line. An arc over a
chord, its ends held on a line, gets its radius from that depth and the
span: 10 deep over 50 is a radius of 36.25, and nothing is left free once
the ends are held symmetric about a centerline.

```json
{"cmd": "sketch.add_dimension", "sketch": "F1",
 "dimension": {"type": "tangent_distance", "circle": "c3", "line": "c1", "side": "inside"},
 "value": 10}
```

- **Which side of the line.** An arc's depth is measured on the side of
  the line its middle is on; a circle's on the side its `cap` names (see
  [A full circle's cap past the
  radius](#a-full-circles-cap-past-the-radius)). A depth past the
  radius takes the arc's centre across the line too: the depth is then
  the radius plus the centre's distance, and the arc stays on its side,
  through value edits, undo, redo, a recompute and saving and opening
  again (the solver reads the side from the arc's middle each time it
  sets up the sketch; `TangentDistance { inside }`, `CircleLine` in
  `core/solver/src/equations.rs`).
- **Measured.** The same depth in the sketch query's `measured`, in the
  solver (`System::measure`) and in the Sketch Dimension preview. The value
  must not be negative; 0 is a line touching the circle.
- **The Sketch Dimension tool** writes `inside` for a newly placed
  **Tangent Near** from a circle or arc to a line (a sketch line or a body
  edge it projects, linked) when the line cuts the circle; the preview
  logs `Sketch Dimension preview: tangent_distance inside 3.00`. A line
  clear of the circle keeps the gap, without a side.
- **Without a side.** A `tangent_distance` without a side measures the
  centre's distance minus the radius, also across a line that cuts the
  circle (a negative value, driven).
- **Made driving.** `sketch.set_driven` with `driven: false`, or
  `sketch.set_dimension` with a value, on such a driven dimension whose
  value is negative makes it `inside` first: it then drives the depth,
  starting from the depth it measures. Its reference parameter becomes its
  parameter, reading the positive depth; when other parameters use it,
  the result's `notes` say so ("the dimension now measures how far the
  circle reaches across the line, a positive value: what uses its value
  reads that from now on"), with the parameters in the note's detail.

Code: `SketchEdit::tangent_across_when_driving`
(`core/sketch/src/modify.rs`), `measure` (`core/sketch/src/solve.rs`),
`System::arc_middle` (`core/solver/src/system.rs`),
`DimensionTool::decide` (`app/sketch/EditTools.cpp`) and `linearOf`
(`app/sketch/SketchOverlay.cpp`).
Tests: `core/solver/tests/planar/tangent_inside_3901.rs` (the reported
layout above and below the line, depths past the radius, a system set up
again from its positions, a circle),
`core/model-tests/sketch-constraints/src/sketch_tangent_inside_3901_tests.rs`
(the 3-Point Arc over a chord: 36.25 and no freedom, edits, undo, redo,
recompute, saved and opened again, mirrored; from a linked projected edge
that then moves; Make Driving and a value for a driven one, with and
without a parameter that uses it; a line clear of the circle unchanged)
and step 6 of `tools/ui-scripts/sketch-tangent-dimension.mitcad-ui`.

### A full circle's cap past the radius

A `tangent_distance` with `"side": "inside"` on a full circle (not an arc)
stores the side of the line its cap is on, `"cap": "left"` or `"right"`,
looking along the line from its start to its end. A depth past the
radius takes the centre across the line onto that side; the cap stays
where it was placed through value edits, undo, redo, a recompute and
saving and opening again, where the sketch is set up again from its
stored positions and the centre alone does not tell the side.

```json
{"type": "tangent_distance", "circle": "c3", "line": "c1", "side": "inside", "cap": "left"}
```

- **Written** by `sketch.add_dimension` for a new one (the side away from
  the centre, where it measures when placed; a `cap` given is kept), and
  by `sketch.set_dimension` or Make Driving for one stored without it:
  the side whose depth matches the value it holds, so a depth already
  past the radius keeps the centre where it is. An arc gets none: its
  middle tells its side.
- **Without `cap`** a full circle's `inside` depth keeps its value and
  formula and measures on the side away from the centre until its value
  is next set.
- **A line that comes to run the other way** (a projection made again
  from an edge that runs the other way, two lines joined into one) turns
  `cap` over, so the cap stays where it is.

Code: `LineSide` and `DimensionKind::TangentDistance` (`core/sketch/src/lib.rs`),
`circle_cap` and `measure` (`core/sketch/src/solve.rs`),
`SketchEdit::place_circle_cap` (`core/sketch/src/modify.rs`),
`reverse_angle_ray` (`core/sketch/src/cleanup.rs`), the solver's
`Constraint::TangentDistance { left }` (`core/solver/src/types.rs`).
Tests: `core/solver/tests/planar/tangent_inside_circle_3971.rs`,
`core/sketch/src/tangent_circle_cap_3971_tests.rs` and
`core/model-tests/sketch-constraints/src/sketch_tangent_inside_circle_3971_tests.rs`
(above and below the line: past the radius, edits, undo, redo,
recompute, saved and opened again; one stored without `cap`).

### Tolerances of dimensions

Any sketch dimension, driving or driven, may have a `tolerance` of its
own, an annotation's ([Annotations](drawing-annotations.md#annotations)),
in mm, or in degrees for an angle:

- `{"type": "symmetric", "value": 0.1}`;
- `{"type": "deviations", "upper": 0.1, "lower": -0.05}`;
- `{"type": "limits", "upper": 0.1, "lower": -0.05}`: the same
  deviations, written as the largest and the smallest size;
- `{"type": "fit", "code": "h6"}`, an ISO 286 fit code; an angle takes
  none (`a fit code is a length's tolerance`).

`sketch.add_dimension` and `sketch.set_dimension` take it; `null` in the
second takes it off. It never moves the sketch, and the distance label of
an offset has none. Copies, pasted dimensions and blocks keep it, a radius
and diameter switch scales it with the value ([Radius and diameter
switched in place](#radius-and-diameter-switched-in-place)), and a
conversion to a 3D sketch leaves it out and says so. The `sketch` query
gives it with `tolerance_text`, its words in the design's length unit, and
a drawing view that retrieves the dimension writes it ([The model's items
in drawing views](drawing-views.md#the-models-items-in-drawing-views)).
A view retrieves `distance`, `horizontal_distance`, `vertical_distance`,
`length`, `radius` and `diameter`, and, only with a tolerance,
`linear_diameter` (`Ø`, to the mirror image across the axis),
`line_distance` and `point_line_distance`. It retrieves no other kind, with
a tolerance or without (angles, `arc_length`, `tangent_distance` and the
other tangent distances, `concentric_distance`, `major_radius`,
`minor_radius`, `spacing`, those of spline handles and polygon segments).

Code: `core/model-base/src/tolerance.rs`, `SketchEdit::set_tolerance`
(`core/sketch/src/modify.rs`), `retrieved_words`
(`core/model-api/src/drawing_annotations.rs`). Tests:
`core/model-tests/sketch/src/dimension_tolerances_8219_tests.rs`,
`core/model-tests/drawing-views/src/model_items_tests.rs`,
`tools/ui-sketch-inch-entry-test.sh`.

### Radius and diameter switched in place

`sketch.set_diameter` makes a placed `radius` dimension a `diameter`
(`"diameter": true`, the default) or a `diameter` a `radius` (`false`):

```json
{"cmd": "sketch.set_diameter", "sketch": "F1", "dimension": "k3", "diameter": false}
```

The dimension keeps its id, its curve (a circle or an arc), its `text`
position and whether it drives; the sketch keeps its size. One undo step,
`Make Diameter in Sketch1` or `Make Radius in Sketch1`; switching to what
it is already changes nothing; any other kind of dimension is refused ("the
dimension is not a radius or a diameter").

- A driving dimension's value is scaled: a plain number by 2 or 0.5 (`10
  mm` becomes `20 mm`), an expression wrapped as `2 * (…)` or `0.5 * (…)`
  (`base + 2 mm` becomes `2 * (base + 2 mm)`), a bare parameter name as
  `2 * name`. The definition's `"switched": true` says the switch put the
  factor there: switching back takes off only that factor (`2 * (base + 2
  mm)` back to `base + 2 mm`), never one of the user's own (`2 * (w)` typed
  for a radius becomes `2 * (2 * (w))` and back `2 * (w)`), and never two
  stacked. A new value set for the dimension (`sketch.set_dimension`) or
  Make Driven clears it.
- Its `tolerance` is scaled by 2 or 0.5 as the value is, driven or not; a
  fit code stays.
- What uses the dimension's parameter keeps the value it had, at its own
  scale. When anything else uses the parameter (another parameter's
  expression, another dimension or feature, a binding, the form, CAM, a
  drawing's sketch dimension or dimensional constraint, the
  configurations; `DocState::parameter_used_besides_slot`), the dimension
  takes a new parameter of its own with the new value (result
  `parameters`), and the old one becomes `0.5 * d2` (or `2 * d2`) of it, so
  that it follows the dimension: with `d1 = base + 2 mm` (10 mm) and
  `dep = d1 + 5 mm`, the diameter is `d2 = 2 * (base + 2 mm)` (20 mm),
  `d1 = 0.5 * d2` and `dep` stays 15 mm, and after `base` changes to 10 mm
  the diameter is 24 mm and `dep` 17 mm. Switching back finds that
  parameter (the sketch's, not in a slot, its expression exactly `0.5 *
  d2`), gives it the expression again (`d1 = base + 2 mm`) and makes it the
  dimension's; the new one goes when nothing uses it. Otherwise the
  dimension keeps its parameter and name, and a comment such as `Sketch1
  radius` follows the kind.
- A parameter that is not the sketch's (a user parameter the dimension
  uses by name) is never changed, so its other users keep its value: the
  dimension takes an expression of it of its own (`2 * r`), and switching
  back uses `r` itself again.
- A driven dimension stays driven and measures the other size; its
  reference parameter takes the new measure. When something uses the
  reference, the dimension gets a new reference and the old one becomes
  `0.5 * d3` of it (a model parameter of the sketch), so that its users
  keep their scale as the curve changes; switching back makes it the
  reference again.

Code: `core/sketch/src/size_switch.rs` (`SketchEdit::set_diameter`),
`Dimension::switched` (`core/sketch/src/lib.rs`), the command in
`core/model-api/src/sketch.rs`. Tests: `size_switch.rs`'s own and
`core/model-tests/sketch-refs/src/size_switch_3213_tests.rs`. In the
application: Make Diameter / Make Radius in a placed dimension's context
menu, the value editor's R/Ø switch and Preferences › Sketch › Circle and
arc dimensions (`app/COMMANDS.md`, "Circle and arc dimensions: radius or
diameter").

### Placed values follow translated geometry

A dimension's placed value (`text`, set by `sketch.add_dimension` or
`sketch.set_dimension_text`) moves with its geometry in every
`sketch.drag` and `sketch.move`:

- When every point of the geometry a dimension measures (a point
  itself, a curve's ends, centre and control points; an equal spacing's
  dimension, its constraint's) moves by the same offset, within 1e-5 mm,
  the value moves by that offset. It is the offset the solve made, not
  the one asked for: a move the constraints hold back carries the value
  as far as the geometry went, a blocked one leaves it in place.
- A dimension to geometry that stays (a fixed point, projected
  geometry, a point outside the moved set), or whose geometry changes
  shape (one end of a line dragged), keeps its value where it is; it
  goes on measuring and spanning its own references.
- A drag in many steps carries the value by each step's offset. The
  value is part of the sketch, so the same undo step takes back the
  geometry and the value, and a saved sketch keeps where it is.
- A rotation (`sketch.move` with `rotate`) turns placed values too: when
  the geometry a dimension measures turns and moves as one rigid motion
  (its points keep their places among themselves within 1e-5 mm), the
  value goes with that motion, about the same centre by the same angle,
  so it keeps its place beside the geometry, also a value dragged by
  hand. As with an offset, the motion is the one the solve made. A
  dimension of a single point (a circle's diameter or radius) turns its
  value by the rotation when its point is among the moved ones and went
  where the rotation puts it, also when the circle turns about its own
  centre; held elsewhere, the value moves by the point's offset. A
  dimension to geometry that stays, or whose geometry changes shape,
  keeps its value where it is, as for an offset. `copy` leaves the
  original geometry and its values as they are; the copies get no
  dimensions.
- Other drags and moves only translate placed values: a drag that
  happens to turn a line about one of its ends leaves its value in
  place.
- A linear diameter to a point (a circle's centre) follows the span it
  draws its arrows on instead of its points: the point and its mirror
  image across the axis. When that span moves by one offset (or, in a
  rotation, as one rigid motion), the value goes with it, also when the
  axis and the point moved by different offsets: a circle slid along its
  centre line, a centre line pulled aslant while the dimension holds the
  circle's centre at its distance. A centre line slid along itself leaves
  the span, and so the value, in place. A linear diameter to a parallel
  line goes by its points as above.

## Equal spacing in sketches

An equal spacing keeps the successive intervals between independent
sketch objects equal: one constraint, without copies, construction lines
or chains of dimensions, and without binding the objects' sizes or
shapes. Code in `core/sketch/src/spacing.rs`; the solver's
`EqualSpacing` and `Spacing` equations (`core/solver/README.md`).

| Command | Fields | Notes |
|---|---|---|
| `sketch.add_equal_spacing` | `sketch`, `anchors`, `mode`, `direction` (a line, for `along` only), `keep_order` (default false), `dimension` (default false), `spacing` (a value), `driven` (default false), `text` [x, y] (where the dimension's value is shown) | the constraint and, with `dimension`, `spacing` or `driven`, its common spacing dimension (driven with `driven`; else driving, with `spacing` or the mean of the current intervals), in one undo step `Equal Spacing in Sketch1`; result as other edits, `made` [the constraint's id]. Refused with nothing changed when it or its dimension is implied by the others, even in part, or contradicts them |
| `sketch.edit_equal_spacing` | `sketch`, `constraint` (`k4`), and any of `anchors`, `mode`, `direction`, `keep_order` | the members, their order, the mode or the direction; what is not given stays (a mode other than `along` drops the direction), a directional spacing is sorted again unless `keep_order`; its dimension stays and keeps driving; undo step `Edit Equal Spacing in Sketch1`; `made` [the constraint's id]. Refused as `sketch.add_equal_spacing` is, and for a constraint that is no equal spacing (`k3 is not an equal spacing`) |

```json
{"cmd": "sketch.add_equal_spacing", "sketch": "F1", "anchors": ["p1", "p2", "p3"], "mode": "horizontal", "spacing": 10}
{"cmd": "sketch.edit_equal_spacing", "sketch": "F1", "constraint": "k7", "mode": "vertical"}
```

In the definition:

```json
{"id": "k4", "type": "equal_spacing", "anchors": ["p1", "c2", "c5", "c9"],
 "mode": "along", "direction": "c12"}
{"id": "k5", "type": "spacing", "constraint": "k4", "value": "d3"}
```

- `anchors` (at least three, in order): a point `p<n>`, a circle or an arc
  `c<n>` (its centre), a line `c<n>` (its midpoint). Nothing else is an
  anchor (no centres of ellipses, splines or boxes); an anchor listed
  twice, or two anchors for the same point (a circle and its centre), are
  refused. As with any constraint on an arc's centre, a moved centre
  leaves the arc's ends where the solve can keep them: a radius dimension
  keeps its size.
- `mode`: what equal intervals mean between A-B, B-C, C-D (successive
  anchors only, never every pair):

  | Mode | Equal quantity |
  |---|---|
  | `horizontal` | successive x offsets |
  | `vertical` | successive y offsets |
  | `along` | successive offsets projected on the direction of the line `direction` (kept as a reference, so the spacing follows the line when it turns) |
  | `point_to_point` | the distances between successive anchors (a chain; it may bend) |

  The directional modes compare signed offsets, so the stored order holds;
  nothing across their direction is constrained, and a point-to-point
  chain is not made straight. Alignment is a separate constraint.
  `along` needs `direction`, a line that is not one of the anchors; the
  other modes take none.
- The common spacing is free unless one `spacing` dimension
  (`dimensions[k5].spacing`, positive, a value or an expression like any
  dimension) drives it: every interval is that value; no interval is a
  master and no other interval has a dimension. A driven `spacing`
  dimension measures it. At most one per constraint; removing it leaves the
  intervals equal with a free size; removing the constraint removes it too.
  `sketch.add_dimension` with `{"type": "spacing", "constraint": "k4"}`
  adds it to an existing equal spacing (measured: its first interval),
  `sketch.set_dimension` changes it and `sketch.remove` removes it, as for
  any dimension.
- Order: stored, and never sorted again by later geometry edits (a drag
  stretches the row as it is). A new or edited `horizontal`, `vertical` or
  `along` spacing is sorted along its direction unless `keep_order`; two
  anchors at the same place along it (within a millionth of the row) are
  refused, naming them, so the caller gives their order. A
  `point_to_point` chain takes the order given.
- Deleting an anchor's entity takes it out of the chain (the others keep
  their order and its neighbours become successive); a chain left with
  fewer than three anchors, or without its direction line, is removed with
  its dimension. No anchor reference is left dangling.
- Refused, with nothing changed: anchors that are all instances
  (originals or copies) of one sketch pattern (its spacing governs them:
  `sketch.edit_pattern`), a spacing (or its dimension) the other
  constraints imply, even in part: any rise of the redundant count
  (redundant, "the equal spacing would over-constrain the sketch: …",
  naming the constraints it follows from in the detail;
  `require_spacing_needed`), unlike a plain constraint, which is added
  while it still takes a degree of freedom away ([A constraint replacing
  a redundant one](#a-constraint-replacing-a-redundant-one)); and a
  spacing the others contradict (conflicting).
  An equal spacing is never removed to make room for a new constraint
  ([A constraint replacing a redundant
  one](#a-constraint-replacing-a-redundant-one)).
- A copy (`sketch.move` with `copy`) of all the anchors copies the
  constraint among the copies (a turned copy drops a horizontal or
  vertical one).
- Inactive, it takes its spacing dimension with it ([Inactive constraints
  and dimensions](#inactive-constraints-and-dimensions)); a placed spacing
  value moves with its constraint's anchors ([Placed values follow
  translated geometry](#placed-values-follow-translated-geometry)).

## Auto Constrain of a sketch

`sketch.auto_constrain` makes a sketch that exists (an imported DXF, a
sketch drawn without inference, one whose constraints were deleted) fully
constrained in one edit: first the relations its geometry already has,
then driving dimensions for the degrees of freedom still free. One undo
step, `Auto Constrain <sketch>`.

| Command | Fields | Notes |
|---|---|---|
| `sketch.auto_constrain` | `sketch`; `entities` (optional: the curves and points to constrain, `c3`, `p4`; the whole sketch when left out); `relations` (default true), `dimensions` (default true; not both false); `length_tolerance` (mm, greater than 0, default 0.01), `angle_tolerance` (degrees, greater than 0 and less than 45, default 0.5) | the editing commands' fields, and `added` (how many of each constraint and dimension type, `{"coincident": 4, "horizontal": 2, "length": 2}`), `relations` (constraints added plus ends joined), `joined` (curve ends that became one point), `dof` (the sketch's degrees of freedom afterwards) and `summary` (`"8 constraints, 4 dimensions; the sketch is fully constrained"`, or `"…; 4 degrees of freedom left"`) |

```json
{"cmd": "sketch.auto_constrain", "sketch": "F1"}
{"cmd": "sketch.auto_constrain", "sketch": "F1", "entities": ["c3", "c4", "c5"], "dimensions": false, "length_tolerance": 0.05}
```

Refused: `relations` and `dimensions` both false ("sketch.auto_constrain
needs relations, dimensions or both"), a length tolerance not greater
than zero, an angle tolerance not between zero and 45 degrees.

Every candidate of both phases is tried on a copy of the sketch first and
kept only when it takes a degree of freedom away (the held tangents of
phase 2 excepted: they are kept when they add none), the redundant,
conflicting and collapsed counts do not rise (nothing the others imply,
not even in part), the solve leaves every point and radius within the
length tolerance of where it was when the command started, and every fit
point spline keeps its shape (see [Fit point splines](#auto-constrain-and-fit-point-splines)).
A refused candidate is skipped without a word. An angle relation found
within the angle tolerance is thus kept only when it moves no point more
than the length tolerance. Only what is not fully constrained is tried
(a handle's tangent excepted: its fit point and spline can be fully
constrained while it is free, so only the trial solve tells); with
`entities`, a candidate may refer only to them (and their points), the
origin and the axes.

### Phase 1, relations

With `relations`, in this order, the stronger first:

1. Curve ends (and lone points, a centre with an end) within the length
   tolerance of each other: two curve ends become one point, as
   `sketch.add_constraint` joins them; the others get a point-to-point
   `coincident`.
2. `midpoint`: a point at a line's middle.
3. `coincident` of a point on a curve (a line within its ends, a circle,
   an arc, an ellipse), away from the curve's ends.
4. `tangent` (with `at`) where a line and an arc, or two arcs, join with
   directions within the angle tolerance.
5. `equal` radii of circles and arcs (before the lines' directions: a
   slot's lines held level would imply them).
6. `horizontal` and `vertical` lines.
7. `collinear` lines; where both directions are held already, an end of
   one on the other.
8. `perpendicular` lines at a corner they share; `parallel` lines.
9. `equal` lengths of lines (not construction lines).
10. `concentric` circles and arcs.
11. `symmetric` pairs of points about a construction line, a centre line
    or a sketch axis.
12. A point at the origin (`coincident` with the origin point), on the x
    or y axis (`coincident` with the axis line).

### Phase 2, dimensions

With `dimensions`: driving dimensions with the values the geometry has
(it does not move), each kept only when it takes a degree of freedom
away (the held tangents of step 5 excepted), in this order:

1. Sizes: `length` of lines (profile lines first), `radius` of arcs,
   `diameter` of circles, `major_radius` and `minor_radius` of ellipses.
2. `angle` at a corner of two lines that are neither perpendicular nor
   parallel within the angle tolerance (its sides the corner's rays).
3. The tangent handles of fit point splines whose tangents the solve has
   free (see [Fit point splines](#auto-constrain-and-fit-point-splines)): `handle_length`,
   then `handle_angle`.
4. Positions, per connected part, the part nearest to the origin first:
   `horizontal_distance` and `vertical_distance` from the origin of the
   part's point nearest to the origin (`signed` where it is on the axis),
   the `angle` of its longest line that is neither level nor upright to
   the x axis, then the distances of any point of it still free.
5. The fit point tangents no handle relation frees: `handle_length` and
   `handle_angle`, tried together (see [Auto Constrain holds every fit
   point tangent](#auto-constrain-holds-every-fit-point-tangent)).

Each value is placed beside its curve (a length on the outer side of its
line, a radius beyond its arc, the positions in rows below and left of the
geometry), moved on where it would lie on one placed before. The origin
point and the axes are made when a relation or a dimension needs them, and
taken away again when nothing came to use them.

### Auto Constrain and fit point splines

- **Free tangents.** A fit point's tangent is free in the solve when an
  active handle constraint or a driving handle dimension names one of its
  handles ([Constraints on Fit Point Spline
  handles](#constraints-on-fit-point-spline-handles)).
  Every other tangent, automatic or its own, the solve takes as given: it
  counts no freedom, while a handle drag can change it. Auto Constrain
  dimensions the free ones (below) and holds the others ([Auto Constrain
  holds every fit point tangent](#auto-constrain-holds-every-fit-point-tangent)).
- **Their dimensions** (phase 2, step 3): for each free tangent in scope,
  one handle (the side an active handle relation of that fit point names,
  else the one after it, before it at an open spline's end: the handle
  `spline_handles::check_handle` allows) gets a driving `handle_length`,
  then a driving `handle_angle` to the x axis (`to` the x axis line,
  `reverse` false; to the y axis when the handle is level within the
  angle tolerance, so the value is not near 0 or 180 degrees), each with
  the value it measures and each kept only when the trial solve takes a
  degree of freedom away as for any other candidate. A handle held level
  or upright thus gets only its length, one with a length or held equal
  to another only its angle, and the two sides of a fit point count once.
  A second run adds nothing. With `entities`, only the handles of the
  splines selected (and their fit points) are dimensioned; `relations`
  alone adds none. The result's `added` counts them as `handle_length`
  and `handle_angle`.
- **Their values** (also those of the held tangents below) are placed as
  for lines: a length beside the handle's middle on the side away from the
  geometry's middle, an angle on the bisector of the handle and the axis,
  moved on past those placed before.
- **Shape.** The trial check of both phases keeps every fit point
  spline's shape: 33 places along the curve as the command started (at
  fractions of its parameter span) must stay within the length tolerance
  plus the farthest its fit points moved, at the same fraction or as the
  nearest place of the new curve. A tangent's freedom moves no point, so
  the points and radii alone could not see it turn the curve.

### Auto Constrain holds every fit point tangent

With `dimensions`, after the positions (phase 2, step 5), each tangent no
handle relation frees, of a fit point spline in scope, gets on the handle
after its fit point (before it at an open spline's end) a driving
`handle_length` and a driving `handle_angle` to the x axis (the y axis for
a handle level within the angle tolerance). The two are tried together:
they free the tangent's two unknowns and take both again, so they are
kept when the trial adds no freedom (the sketch's degrees of freedom may
stay as they are, also at 0, so this step runs also on a fully
constrained sketch), no redundancy or conflict, and keeps every point and
every fit point spline's shape within the length tolerance
(`Run::holds_as_held`).

- An open spline's end that a `tangent` constraint holds tries the
  `handle_length` alone first (the tangency holds the direction), then
  the two; an end a `smooth` constraint holds gets none.
- Equation curves and splines whose shape is not the sketch's to change
  (projected, derived, a block instance's) get none. `relations` alone
  adds none; with `entities`, only the selected splines get them.
- A second run adds nothing: every tangent is then freed and held.
- The result's `added` counts them as `handle_length` and
  `handle_angle`.
- A handle whose length and direction the new dimensions hold does not
  move when dragged: its `drag` in the `sketch` query is `fixed` and
  `sketch.set_spline_tangent` refuses it in words ("Tangent handles of
  fit point splines" in [sketch-geometry.md](sketch-geometry.md)).

Code: `core/sketch/src/auto_constrain.rs` (`SketchEdit::auto_constrain`,
`handle_dimensions`, `free_handles`, `named_side`, `SplineShape`,
`Run::keeps_splines`, `hold_handles`, `held_handles`, `try_held`,
`handle_places`), `core/model-api/src/sketch_auto_constrain.rs`.
Tests: `core/model-tests/sketch-constraints/src/sketch_auto_constrain_2019_tests.rs`,
`core/sketch/src/auto_constrain_handles_4567_tests.rs`,
`core/model-tests/sketch-constraints/src/sketch_auto_constrain_handles_4567_tests.rs`,
`core/sketch/src/auto_constrain_held_handles_4728_tests.rs`;
the application's Auto Constrain command
(`app/commands/AutoConstrainCommands.cpp`, app/COMMANDS.md) with
`tools/ui-sketch-auto-constrain-test.sh`.

## Show Dimensions of a sketch

| Command | Fields | Result |
|---|---|---|
| `set_sketch_dimensions_shown` | `sketch` (a planar sketch, `F3`), `shown` | undo step `Show Dimensions of Sketch1` / `Hide Dimensions of Sketch1` unless nothing changes; nothing recomputed; a feature that is not there, or one that is not a planar sketch (a 3D sketch, a plane), is refused |

```json
{"cmd": "set_sketch_dimensions_shown", "sketch": "F1", "shown": true}
```

- The sketch row's **Show Dimensions**: the application draws the
  sketch's dimensions in the view while the sketch is shown and not
  edited. Display state as View › Show's ("View › Show of the whole
  design" in [app-and-agents.md](app-and-agents.md);
  `document/display.rs`): the sketch's definition and light bulb stay as
  they are. Kept in the design file as `"display": {"sketch_dimensions":
  ["F1", "F4"]}` (left out while none has it), also in a project, an
  undo step that names the project's version. A design without the
  entry opens with none. The application allows it in read-only
  documents.
- The `document` query's `display` has `"sketch_dimensions": ["F1"]`,
  the planar sketches in the design that have it on, in uid order (left
  out while there are none; a deleted sketch is left out, and back with
  its undo).

Tests: `core.model.api` (`sketch_dimensions_shown_tests.rs`), the UI test
`tools/ui-sketch-show-dimensions-test.sh`.

## Dimensions linked to a parameter

A dimension's `value` in a command may be a parameter's name alone
(`"Width"`, `"d10"`). The dimension then has that parameter for its value
and none of its own, so its `expression` in the `sketch` query is that
parameter's (`20 mm`) and reads like a number typed for the dimension.
The query marks such a driving dimension with `"parameter_link": true`:

```json
{"id": "k2", "type": "length", "line": "c4", "value": "Width",
 "measured": 20.0, "expression": "20 mm", "parameter_link": true}
```

- Marked: a dimension on a user parameter, on another feature's or another
  sketch's parameter, or on a driven dimension's reference.
- Marked too: every dimension of the sketch whose parameter another value
  of the sketch has as well (a dimension, an offset's distance, a
  pattern's spacing). Which of them the parameter was made for is not
  stored, so the first one is marked with those linked to it, until the
  others have values of their own again. A chamfer of equal distances
  holds both with one parameter: both are marked.
- An offset's distance is one value, however many dimensions hold it: they
  are marked only when something else has the parameter too, or when it is
  not the sketch's own.
- Left out for a number or a formula of the dimension's own, also under a
  name (`Leg = 25 mm`: every parameter has a name, so a name is no sign of
  a link), and for a driven dimension.
- Nothing is stored: every design is marked when it is read.

The application shows `fx:` before the value of a marked dimension, as
before a formula's.

Code: `linked_parameters` in `core/sketch/src/parameter_links.rs`. Tests:
`core/model-tests/sketch-constraints/src/sketch_parameter_links_7410_tests.rs`,
an offset's in
`core/model-tests/sketch-offset/src/sketch_offset_labels_3468_tests.rs` and
`sketch_offset_derived_labels_7206_tests.rs`; the UI test
`tools/ui-sketch-parameter-links-test.sh`.
