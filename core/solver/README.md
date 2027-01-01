# mitcad-solver

2D sketch constraint solver for MitCad, without third-party dependencies: residual
equations, Newton / Levenberg-Marquardt with minimum-norm steps, LDL^T
factorization of the Gram matrix in a minimum degree ordering, rank
detection by pivot thresholds, forward-mode automatic differentiation.
An independent MIT implementation of published methods.

The sketch model keeps its own stable ids (`EntityUid`, see
`docs/architecture.md`) and maps them to solver ids.

The same iteration, factorization, rank analysis and differentiation
solve the joints of assemblies: rigid bodies joined by joints
([Joints](#joints-rigid-bodies), `src/rigid.rs`) and the points and lines
of 3D sketches ([Spatial points and lines](#spatial-points-and-lines-3d-sketches),
`src/spatial.rs`).

## Usage

```rust
use mitcad_solver::{Analysis, Constraint::*, DragGoal, SolveOptions, System};

let mut s = System::new();
let p0 = s.add_point(0.0, 0.0);
let p1 = s.add_point(9.0, 0.4);          // imperfect geometry is fine
let line = s.add_line(p0, p1)?;
s.add_constraint(FixPoint(p0))?;
s.add_constraint(Horizontal(line))?;
let len = s.add_constraint(Length { line, value: 10.0 })?;

let r = s.solve(&SolveOptions::default()); // r.status, r.iterations, r.residual
assert!(r.is_ok());
let [x, y] = s.point(p1).unwrap();         // (10, 0)

let a: Analysis = s.analyze();             // a.dof == 0, p1 fully constrained
s.set_dimension_value(len, 25.0)?;         // incremental re-solve
s.solve(&SolveOptions::default());

// While the user drags: constraints hard, the pointer a soft goal.
s.drag(&[DragGoal::Point { point: p1, target: [30.0, 5.0] }], &SolveOptions::default());
```

`SolveResult::conflicts` and `Analysis::{redundant, conflicts}` list
`Dependency { constraint, involved }`: `constraint` is the most recently added
constraint of a dependent set (the one an interactive sketcher would refuse),
`involved` the whole set.

## Entities and unknowns

All values are in sketch plane coordinates (mm, radians). Points are shared
between entities: a shared point is a join; an explicit `Coincident` works too.

| Entity | Defined by | DOF |
|---|---|---|
| Point | x, y | 2 |
| Line | two points | 4 |
| Circle | centre point, radius | 3 |
| Arc | centre, start, end (CCW start -> end); implicit `|end-c| = |start-c|` | 5 |
| Ellipse | centre, major-axis end point, minor radius | 5 |
| Elliptical arc | ellipse + start/end points, each tied to the ellipse by an internal parameter | 7 |
| B-spline | control points; degree, knots, weights fixed (default: clamped uniform, non-rational) | 2 per control point |
| Fitted spline | fit points; cubic, internal control points, interpolation at fixed chord-length parameters; natural or free ends, or closed (periodic at both ends, mitcad#783: the curve runs back to the first fit point with equal first and second derivatives at both ends of its clamped knots); fit points' own tangents (`add_fitted_spline_with_tangents`, mitcad#2627: `C'(t)` held at the point, an inner point's knot doubled so the curve is C1 there; at an end a tangency holds, only the tangent's length, at a smooth end none) | 2 per fit point (+2 per free end, +2 per inner own tangent) |

Internal unknowns (curve parameters of point-on-curve and spline tangency,
hidden control points of fitted splines) are balanced by their equations, so
they do not change the DOF count. A spline's curve parameter starts at the
best of a sampling (32 samples per control point) refined by a golden-section
search between the neighbouring samples: started half a sample off, the step
would share the gap between the parameter and the point, and a point already
on the curve would slide along it (mitcad#396).

## Constraints and dimensions

| Constraint | Equations (residual = 0) |
|---|---|
| `Coincident(p, q)` | `p - q` (2) |
| `PointOnCurve(p, e)` | line: signed distance; circle/arc: `|p-c| - r`; ellipse, elliptical arc, spline: `p - C(t)` with internal `t` (2) |
| `Horizontal(l)`, `Vertical(l)`, `HorizontalPoints`, `VerticalPoints` | `dy`, `dx` |
| `Parallel(a, b)`, `Perpendicular(a, b)` | `unit(a) x b`, `unit(a) . b`; `Perpendicular` of a line and a circle/arc (mitcad#2114): the center's signed distance from the line `= 0`; of two circles/arcs: `|c1-c2| - sqrt(r1^2 + r2^2)` (they cross at right angles); of a line and a spline (mitcad#3902): `unit(l) . unit(C'(t))` (1) at a place the line meets already (a clamped spline end or a fit point the line meets: `t` a constant; a point of the line held on the spline by `PointOnCurve`: that constraint's `t`), else `C(t)` on the line and `unit(l) . unit(C'(t))` (2, an internal `t` started where the spline is nearest to crossing the line at right angles, or by `System::seat_perpendicular_contact` at the crossing nearest a picked parameter, mitcad#3946, that `t` then weighted 100 times a point's coordinate for the same distance along the spline) |
| `Tangent(a, b)` | line-circle/arc: signed centre distance `= side * r`; circle/arc-circle/arc: `|c1-c2| = r1 + r2` or `side (r1 - r2)`; at a shared/coincident/point-on-curve/midpoint/collinear-end contact point (mitcad#2006; the end of an ellipse's own major axis is on it too, mitcad#6135): line perpendicular to the radius, or centres collinear with the point (G1 join); line, arc or spline at a spline end: end leg parallel/perpendicular; line or circular arc at an end of an elliptical arc (mitcad#3233, a Sketch Fillet's join): the line along `E'(t)`, the arc's radius to the join perpendicular to it, `t` the end's parameter; a spline at an end of an elliptical arc: its end leg along `E'(t)` (mitcad#2107); line or circle/arc inside a spline: at a point both hold already (mitcad#8057; a point on the line, circle or arc that `PointOnCurve` holds on the spline: that constraint's `t`; a fit point of the spline: `t` a constant) `C'(t)` tangent (1), the one `TangentAt` names or else the one nearest to tangent, unless the two touched elsewhere when the tangent was added; elsewhere contact point `C(t)` on the curve and `C'(t)` tangent (2, internal `t`); ellipse or elliptical arc and circle/arc (mitcad#3235): at a point on both, the ellipse's normal there (the gradient of its implicit equation) through the centre (1), elsewhere `|E(t) - c| = r` and `E'(t) . (E(t) - c) = 0` (2, internal `t` on the ellipse, started where the curves come nearest to touching); a circular arc sharing an end with an elliptical arc is held as the end join above; line and full ellipse (mitcad#4623): at a point on both, the line along the tangent there, `unit(n) . unit(l)` with `n` the gradient (1), elsewhere `E(t)` on the line and `unit(E'(t)) x unit(l)` (2, internal `t` started at the nearer of the two points where `E'(t)` is along the line, the line's side of the ellipse) |
| `Smooth(a, b)` (G2) | spline end joined to a line, arc or spline: G1 plus equal signed curvature |
| `TangentAt { a, b, at }`, `SmoothAt { a, b, at }` (mitcad#783) | as `Tangent` and `Smooth`, at the end of each curve at the point `at` (joined to it, else the nearer end): a curve can be tangent at both ends; `a == b`: an open spline whose ends meet at `at`, its two end legs joined (G1, G2) |
| `Equal(a, b)` | lines: equal length; circles/arcs: equal radius; ellipses and elliptical arcs: equal minor radius |
| `FixPoint`, `FixEntity` | unknowns stay at their value when the solve starts (as many equations as the entity has DOF) |
| `Midpoint(p, e)` | line: `2p - a - b` (2); arc: `p = c + r unit(rot_cw(e - s))` (2) |
| `Concentric(a, b)` | centres coincide (2) |
| `Collinear(a, b)` | both end points of `b` on line `a` (shared points skipped) |
| `SymmetricPoints`, `SymmetricEntities` | midpoint on the axis and segment perpendicular to it (2 per point pair); circles: centres + equal radius; arcs: centres, start <-> end, mirrored end direction |
| `Translated`, `Rotated` (pattern copies) | `b - a - by`, `b - c - R(angle)(a - c)` (2) |
| `TurnedDirection` (arc ends of copies) | `unit(b - cb) x R(angle)(a - ca)` (1) |
| `EqualSize` (circle and ellipse copies) | equal radius / equal minor radius |
| `Slid { a, b, by, direction }` (guided copies, mitcad#3525) | `(b - a - by) x direction` (1): `b` is `a` moved by `by`, then any distance along the unit `direction` |
| `RadiusStep { a, b, by }` (size increments, mitcad#3525) | `r_b - r_a - by` (1), two circles |
| `Distance`, `Length`, `MajorRadius` | `|q - p| - d` |
| `PointLineDistance`, `LineDistance` | signed distance `- side * d` |
| `TangentDistance(circle, line)` | signed distance of the centre `- side * (r + d)`; `far` (mitcad#2451): `- side * (d - r)`, to the far side; `inside` (mitcad#3901), a line that cuts the circle: `- side * (r - d)`, the depth `r - side * dist` of the cap on the side away from `side` (an arc: the side of its middle when the constraint is added; a circle: across the line from its centre); `left` (mitcad#3971) gives that cap's side of the line instead (left or right of its direction), so that a full circle keeps it when a depth past the radius takes its centre across |
| `RadiusGap(a, b)` (mitcad#445) | `r_b - r_a - side * d`: the gap between concentric circles or arcs |
| `HorizontalDistance`, `VerticalDistance` | `dx - side * d`, `dy - side * d`; `signed` (mitcad#404): `side` is 1 and `d` may be negative |
| `Angle(a, b)` | oriented angle from `a` to `flip * b` minus `sigma * value` (wrapped) |
| `Radius`, `Diameter`, `MinorRadius`, `ArcLength` | `r - d`, `2r - d`, `b - d`, `r * sweep - d` |
| `ArcSweep` (mitcad#3389) | the arc's sweep, counter-clockwise from its start to its end in `(0, 2 pi)`, minus `d`; as `Angle`, the turn from the start's direction to the end's minus `d`, wrapped |
| `EqualSpacing { anchors, mode }` (mitcad#221) | `I(a[i], a[i+1]) - I(a[i+1], a[i+2])` for successive anchors (n - 2); an anchor is a point or the middle of two points (a line's midpoint); `I` is `dx`, `dy`, the offset projected on a line's unit direction (`Along`; the line is a reference: its direction counts as a constant in the Jacobian, so a spacing moves its anchors along the line and never turns it, while a line turned by other constraints carries the anchors along), or the distance (`PointToPoint`) |
| `Spacing { a, b, mode }` (its common spacing) | `I(a, b) - side * d` (`side` 1 for `PointToPoint`) |
| `PointOnOffset { point, curve, left, at }` (mitcad#2278) | `p - S(t) - left n(t)` (2): the point on the exact offset of a line, circle, arc, ellipse, elliptical arc or spline, `n` its unit left normal, `left` a known value (a negative one is the right); `t` the curve's own parameter (a line's 0..1, an angle on a circle or arc, the ellipse parameter, the spline parameter): `OffsetAt::Along` an internal unknown kept in its range (or free all round a closed curve), `At` a constant, `Start`/`End` the curve's end (an arc's end point, an elliptical arc's end parameter) |
| `SymmetricAbout { a, b, center, radii }` (mitcad#3394) | two lines, circles or arcs a half turn apart about a point: `q - c + (p - c)` (2) for each pair (a line's ends as they are nearest when added, an arc's start with start); circles: centres + equal radius; arcs: centres, starts, turned end direction (the oriented angle from `e_a - c_a` to `-(e_b - c_b)`, wrapped, zero: no root at the opposite direction, so a large drag does not flip an end, mitcad#3455); without `radii` the centres and both turned end directions only. Two points: `Rotated` by pi |
| `PointOnOffsetCorner { point, corner, a, b, .. }` (mitcad#2278) | `p - corner - |a_left| unit((1 - s) a_left n_a + s b_left n_b)` (2) with an internal `s` kept in 0..1: the point on a round corner of an offset, between the offset directions of `a` and `b` at their places (`At`, `Start` or `End`) |
| `TangentToOffset { circle, curve, left, side, at }` (mitcad#3847) | `c - S(t) - (left + side r) n(t)` (2): the circle or arc (centre `c`, radius `r`) tangent to the exact offset of `curve` by `left`, as `PointOnOffset` for its centre with the offset `left + side r`; `side` (1 or -1, along `n`) is the side of the offset the circle is on, `t` the contact's parameter (`OffsetAt::Along` an internal unknown kept in the part of the curve the offset keeps) |
| `OffsetPerpendicular { line, curve, left, at }` (mitcad#3902) | the line at right angles to the offset of `curve` by `left` where they meet: `unit(l) x n(t)` (1, the line along the curve's normal, so across the offset's tangent) at the place of a `PointOnOffset` of the same curve and side whose point the line meets (its `t`), else also `S(t) + left n(t)` on the line (2, `t` as `PointOnOffset`'s `at` gives it) |

`side`, `flip` and `sigma` (and internal vs external tangency) are chosen from
the geometry when the constraint is added and stored, so later dimension
changes cannot mirror the geometry. A signed horizontal or vertical
distance has no side to choose: its value's sign is the side, so a value
that changes sign moves the point across. An angle's `flip` is -1 when its
`supplement` is `Some(true)`, 1 for `Some(false)`, and for `None` whichever
of the two angles is closer to the value (mitcad#296).

Residuals are lengths (mm). Direction-only residuals (unit vectors, angles)
are multiplied by the sketch size `scale` (bounding box diagonal, at least
1 mm), so one tolerance `tolerance * scale` (default `1e-9 * scale`) applies
to all equations.

## Solving

1. **Preparation** (cached until points, entities or constraints are added or
   removed): constraints become scalar equations, each over a few unknowns.
   Union-find splits them into independent components. For each component the
   pattern of the Gram matrix `G = J D J^T` and its symbolic LDL^T
   factorization in a minimum degree order are computed once. Dimension
   changes only update equation constants. The plans of components of 64
   rows or more are also shared between systems: the model builds a new
   system for every edit and drag step with the same equations, and takes
   the 32 latest plans by their structure (the columns of every row)
   instead of computing them again (mitcad#677).
2. **Jacobian**: every residual is generic over a `Scalar` trait; evaluating
   it with dual numbers (8 derivative lanes, several passes for more
   unknowns) gives exact derivatives, including through B-spline evaluation
   (Cox-de Boor with first and second derivatives).
3. **Step**: minimum-norm Levenberg-Marquardt step in the weighted metric
   `W = D^-1`, `dx = -D J^T (J D J^T + mu I)^-1 f`
   (equal to `-(J^T J + mu W)^-1 J^T f`). For the usual under-constrained
   sketch this moves the geometry as little as possible; `mu` follows the gain
   ratio (Nielsen's update), so far-off geometry converges and
   rank-deficient (redundant) systems stay well defined. Coordinates and radii
   have weight 1, hidden control points 0.01 (they follow their fit points),
   curve parameters `(0.1 * curve size)^2`.
4. **Continuation**: a dimension that changes by more than about 30 % (or
   pi/8 for angles) is applied in up to 16 steps, each solved from the
   previous one, which keeps the geometry on its branch (no flips). A step
   after which an arc lies on the other side of its chord (the sine of its
   sweep changed sign, each clearly away from a half circle) is taken again
   in halves, up to 8 times in all, the step growing back after each one that
   keeps the arcs (mitcad#1774). So is a step that does not converge, and one
   after which a tangent's contact changed its side (mitcad#6145), up to 8
   times in a row and 16 in all (`EqKind::contact_side`): the equations of a
   tangency at a point on both curves or at a contact parameter hold on
   either side, and a slot whose arcs touch two splines came out of a 50 mm
   step with one side line crossing over between its arcs, every constraint
   met. Two circles or arcs tangent at a point on both are such a contact
   too (mitcad#6247): an arc slot moved far came out with an end arc turned
   out of its sides. When the halves run out:
   - a circle or arc that lost its contact with its spline or ellipse is
     taken once to the other place where it comes to touch the curve
     (`EqKind::other_contact`, mitcad#6247), and the step solved from there:
     a circle moved into a valley too tight for it touches the valley's
     other side. That place is exact, from the geometry of the last step
     that held: of the curve's points whose normal goes through the centre,
     on the circle's own side and with the same kind of contact (the curve
     nearest the centre, or farthest from it), the one the circle is nearest
     to touching. At most 4 times in a run, each with its own 16 halvings;
   - without such a place, a circle or arc on the other side of its spline
     or ellipse is a step without a solution: a dimension change never takes
     it across;
   - a contact of a line (with a circle or arc at a point on both, a spline
     or a full ellipse) or of two circles or arcs at a point on both is
     taken as it first turned: the side of a rounded corner shrunk past
     nothing runs the other way.

   If the stepped solve fails, a direct solve is tried; its steps are halved
   for a contact or an arc that turned, not for a failure. Drags, and solves
   without a changed dimension, take no steps and may move a contact across.
5. **Failure**: a component that does not converge is analysed at its
   least-squares point (see below) to name the conflicting constraints, and
   then restored to its geometry before the solve. Other components keep
   their solution. Of a step taken again in halves in vain, the first
   failure, at the full change, is the one told and left.
   Parallel lines to be made perpendicular, and perpendicular ones to be
   made parallel (within 1e-3 rad), are where their equation is at an
   extreme: it has no slope to turn a line by, so the solve gives up or
   shortens a line to nothing. When it does, it runs once more from where it
   started with one line of each such pair turned a quarter turn, about its
   fixed end or else its middle; that is taken only when all constraints
   hold and the lines keep their length (mitcad#6365).
6. **Drag**: goals (point positions, circle radii) are pulled toward their
   targets: each iteration projects the goal step onto the linearized
   constraints (`dx = g - D' J^T (J D' J^T)^-1 (J g + f)`, goals weighted
   10^6 heavier so the rest moves minimally), restores the constraints with
   the LM iteration, and halves the step when it does not reduce the goal
   distance enough (the constraint curvature can make full steps
   oscillate). The result is the constrained point nearest to the target.
   A drag that gets nowhere from a singular point of the solution set (an
   arc held about its centre, its ends on two lines it touches: its radius
   is free, but the linearized constraints hold it) is taken again from a
   point beside it (every unknown moved by up to 1e-3 of the sketch size,
   the same pseudo-random amounts every time, and solved), and kept when
   the goals get nearer (mitcad#1774).

## Analysis

- **Rank in creation order.** The Jacobian rows, scaled to unit length, are
  processed in creation order (implicit entity equations first, then
  constraints as added). The LDL^T factorization of their Gram matrix in that
  order has as pivot each row's squared distance from the span of the rows
  before it; a pivot below `1e-10` marks a dependent row (relative distance
  below about `1e-5`). DOF = unknowns - rank. The rank is at most the
  number of unknowns: once that many rows are accepted, every later row is
  dependent (the Gram matrix squares the Jacobian's condition number, so with
  nearly dependent rows rounding error can lift the pivot of a dependent row
  above the threshold).
- **Fixed geometry** (mitcad#883). A row with one column (fixing an
  unknown: `FixPoint`, `FixEntity`, a radius dimension) puts that unit
  vector into the span, so later rows leave the column out (measured
  against their full length, the pivots stay the same), and a dependent
  row's combination gets the left-out parts back through the rows that
  fixed them. The implicit equations of entities are factored just before
  the first row that fixes a column they cannot do without, instead of
  first; rows factored after rows created after them change no answer
  while they are independent there, which the analysis checks (else it
  factors in creation order). A sketch of thousands of projected edges
  with arcs about shared centres factored a nearly dense matrix of 1 174
  rows in creation order (0.15 s); this way its factor has no entries
  below the diagonal (0.4 ms).
- **Singular points** (mitcad#1774). The rank only drops at special points
  of the solution set: an arc whose ends lie on two lines, its centre held,
  touching both (its circle meets each line in a double point) has the rows
  of its end equations along the lines vanish, so that its ends seemed free
  to slide and the lines' dimensions followed from the rest. A component
  with consistent dependent rows and free unknowns (at most 4000) is moved
  as a drag is (above), solved, and analysed there with a stricter pivot
  (`1e-8`, so that a point the solve left within its tolerance of a double
  point does not count as regular); where the rank there is higher, that
  analysis is the component's (`regular_nearby` in `analysis.rs`).
- **Culprits.** For a dependent row the factor gives the coefficients of the
  combination of earlier rows that reproduces it (`L^T c = l`). The
  constraints with non-zero coefficients form the dependent set. The same
  combination of residuals tells whether the set is consistent (redundant,
  accepted) or contradictory (conflict).
- **Directions.** Horizontal, vertical, parallel, perpendicular, collinear and
  angle constraints are also checked exactly on a graph of line directions
  (angles modulo pi, union-find with offsets). This catches contradictions
  whose polynomial equations still have a degenerate solution (a line that is
  both horizontal and vertical collapses to a point). Two points both
  horizontal and vertical to each other only coincide: their pair gives no
  direction (mitcad#235). Perpendicular circles or arcs whose centers
  coincide (one point class, or joined by concentric constraints) are a
  conflict found there too: only zero radii would satisfy them
  (mitcad#2114). The directions of fixed lines are not in this check, as a
  projected line is only almost along its constraints; they are added when
  a solve has failed, or has shortened a line as above to nothing, with a
  tolerance of 1e-6 rad. A conflict that the culprits told in part (a
  Perpendicular against a fixed line parallel to its own) is then told
  whole, with the Horizontal that keeps the line from turning
  (mitcad#6365).
- **Fully constrained.** An unknown is determined when its unit vector lies in
  the row space of `J`: the Schur complement `1 - b^T G^-1 b` of its column
  is zero (below `1e-8`). A point is fully constrained when both coordinates
  are, an entity when all its points and radii are (sketch mode shows
  these in black). Components without remaining DOF skip this test.
  `b^T G^-1 b` comes from the entries of `G^-1` on the pattern of the
  factor (a selected inverse by Takahashi's equations), since the rows of
  one column are a clique there; its cost is the sum of the squared column
  counts of `L`, linear for chains and bands (mitcad#677). A factor so
  dense that one forward solve per unknown costs less uses those instead.
  With fixed unknowns, those are determined, and the others are tested
  against the accepted rows without the fixed columns (orthogonal to
  them), factored in a minimum degree order (mitcad#883).

### Patterns of many copies

The model binds each copy of a sketch pattern to its neighbour instance
one step toward the originals (`Translated`, `Rotated`, `TurnedDirection`,
`EqualSize` with the transform between the two instances), not to the
originals (mitcad#677). The rows of the bindings to the originals are
differences of the chained rows, so the solution, the degrees of freedom
and the dependent sets are the same, but their Gram matrix shares only
neighbours' unknowns: a chain or a tree factors with linear fill, where
every copy bound to the original's unknowns makes `G` dense (a clique per
coordinate) and its factorization cubic in the copies. In
`tests/planar/pattern.rs` a drag step of a 20 x 20 grid of circles (as the model
runs it: a new system, solves, the drag, the analysis) took 0.7 s with
the copies bound to the original before the plans were shared and the
analysis used the selected inverse, 0.13 s with them, and 0.7 ms chained
(release).

## Joints (rigid bodies)

`RigidSystem` (`src/rigid.rs`, mitcad#55) places rigid bodies joined by
joints; the model builds one per component from its joint features
(`core/model/src/joints.rs`).

```rust
use mitcad_solver::{Freedom, JointMotion, Pose, RigidJoint, RigidOptions, RigidSystem};

let mut s = RigidSystem::new();
let base = s.add_body(true);                   // fixed
let arm = s.add_body(false);
let hinge = s.add_joint(RigidJoint {
    a: Some(arm), frame_a: Pose::translation([100.0, 0.0, 0.0]),
    b: Some(base), frame_b: Pose::IDENTITY,      // frames where the bodies are
    motions: vec![JointMotion { target: Some(0.5), ..JointMotion::free(Freedom::Rz) }],
    alignment: Pose::IDENTITY,
})?;
let r = s.solve(&RigidOptions::default());     // r.status, r.conflicts, r.at_limits
let moved: Pose = s.body_pose(arm);            // the arm's motion since it was added
let values = s.joint_values(hinge);            // [0.5]
s.drag(arm, [10.0, 0.0, 0.0], [0.0, 10.0, 0.0], &RigidOptions::default());
let a = s.analyze();                           // a.dof, a.body_dof, a.redundant
```

- **Degrees of freedom by parts** (mitcad#6088). `analyze` ranks the whole
  system once, for `dof` and the redundant and conflicting joints. A body's
  own freedom (`body_dof`) is ranked from the joints on it and those
  couplings relate to them, and whether it moves (`body_mobile`) from the
  linkage its joints and free bodies hang together in; the answers are the
  whole system's (`src/rigid_parts_tests.rs`). A framed wall's 88 screws,
  each on a joint of its own, so take a few times the wall's rows, not two
  analyses of the whole wall each.
- **Unknowns.** Each free body has six: a translation `t` and a rotation
  vector `w` turning about the body's centre `c` (the mean of its joint
  frames' origins), `X = T(c + t) · R(w) · T(-c) · X0` (Rodrigues'
  formula, with its series near zero so the derivatives stay exact). A
  run starts at `t = w = 0` and folds the result into `X0`. Each joint's
  free motions' values are unknowns too, kept within their limits
  (bounds, as spline parameters are).
- **Equations.** A joint holds when `frame_a = frame_b · M(values) ·
  alignment` (`M` composes slides along and turns about frame `b`'s axes
  in the order given). Six rows per joint: the origins' difference (mm)
  and the skew part of the rotation between the frames, times the
  system's size (the diagonal of the box around the frames). A driven
  motion (a target value) adds `value - target`.
- **Weights.** A body's turn weighs as moving points at the system's size
  by the angle; values weigh a hundredth of that, so a step changes
  values before it moves bodies. The minimum-norm step then moves the
  bodies as little as possible.
- **Placing first.** In joint order, a joint between a side that is fixed
  (or joined to a fixed body by the joints before it) and one that is not
  moves the free side's bodies, with every body joined to it so far, so
  that the joint holds at its targets and, for free motions, at their
  start values (`RigidSystem::set_start`, mitcad#1745: a new joint's
  origins put together, a dragged joint where the drag left it), else at
  the values nearest to where it is (closed forms: slides from the
  translation, one turn from the rotation, turns about z, y and x as
  angles in that order). Between two free sides `a` moves. Only joints
  that close loops are iterated (a start value is unused there).
- **Rigid poses.** Every motion folded into a body's pose (placing, a
  run's result, turning over) leaves it a rotation to rounding
  (`Pose::rigid`: the orthogonal polar factor when it is off by at most
  1e-3, by the iteration `X ← X·(3I − XᵀX)/2`), and `Pose::inverse` is
  the inverse of that rigid pose (mitcad#1668). Frames a little off a
  rotation (`RᵀR = S`) then no longer double their error with each
  placing (`S²`): poses stay within about 1e-15 of a rotation however
  often they are placed (`tests/rigid/rigid.rs`).
- **Half turns.** The skew part of a rotation also vanishes at half a
  turn; a run that ends more than a quarter turn off turns the joint's
  body over about the error's axis and iterates again (up to four runs).
- **Analysis.** The rows in joint order (each joint's frame rows, then
  its targets) give the rank as in the sketch analysis: `dof` is the
  unknowns less the rank (targets left out), `body_dof` the same with
  every other body held (its unknowns weigh nothing), and dependent rows
  are `redundant` (they hold) or `conflicts` (they do not), the newest
  joint of a set reported with the joints (and targets) involved. A
  failed solve reports the conflicts at the least-squares point and
  leaves the bodies where they were.
- **Redundant rows that nearly agree** (mitcad#3988). Dependent rows
  whose inconsistency is within the conflict tolerance (1e-6 of the
  system's size) are redundant, not conflicts; they hold only as well as
  they agree, so the iteration cannot bring every residual within
  `tolerance` (1e-10 of the size). A run that ends there, with redundant
  rows, no conflicts and every residual within the conflict tolerance,
  is `Converged` at that least-squares place: three faces of a part
  5e-8 rad from square, each on one of three square planes, hold
  (`tests/rigid/rigid_constraints.rs`), as the parts of an imported
  assembly whose faces are square only to the file's precision do.
  The bodies then end at the first place, from where the iteration
  started, where every residual is within the conflict tolerance (the
  start itself when the rows already agree that well there), not at the
  least-squares place: rows that disagree a little along nearly parallel
  faces have that place far along what they leave nearly free, and the
  iteration walked there (mitcad#4025: an imported assembly whose every
  row held where its parts were turned 2.9e-4 rad and its frames and
  profiles slid 10 mm apart in one solve). Where every residual is
  within the conflict tolerance where the bodies were before the solve
  (and no joint has a start value) and no constraint or joint is turned
  the wrong way there (parallel and twist rows hold as well half a turn
  over), the bodies stay there: placing snaps the rows one by one and
  can leave some farther off than the rows disagree (mitcad#4389).
  Otherwise the run from the placed start begins with a damping as large
  as the normal matrix's largest diagonal entry (`solve::lm_damped`), so
  that each step moves the bodies about as far as the rows are off and
  stops at the first place where they agree within the tolerance, not a
  nearly Gauss-Newton step that slides them along what the rows leave
  nearly free (a frame loop of 42 rows slid 19 µm;
  `tests/rigid/rigid_constraints.rs` has a loop with a plane 1e-3 rad
  off the others). The undamped run from the placed start runs too, as
  it did before: of the two places that hold within the tolerance and
  are not turned over, the one that moves the bodies least from where
  they were is taken, the place of the run before only when neither
  holds (the damped run alone can stop short of the tolerance; with it
  alone, a mirrored frame assembly's rigid relationships turned a square
  profile half a turn about its edge).
- **Drag.** `drag(body, point, target)` turns the body about `point`,
  so the point's motion is the body's translation, a goal of the sketch
  solver's drag iteration; targets are let go (read the values to drive
  them there).
- **Limits.** Turns of three free motions are angles about z, y and x
  (the ball joint's); at ±90° about y they lose a direction, and the
  analysis there counts one more degree of freedom.

### Assembly constraints

`add_constraint(RigidConstraint)` (mitcad#148) adds some of a joint's
equations only, between a frame on `a` and one on `b`, numbered with the
joints (`JointId`) and solved, dragged and analysed with them
(`tests/rigid/rigid_constraints.rs`). Each `ConstraintPart` is written in frame
`b`'s coordinates (`d` frame a's origin, `z` and `x` its axes):

| Part | Rows | Holds |
|---|---|---|
| `OriginX`, `OriginY` | 1 | `d.x = 0`, `d.y = 0` |
| `OriginZ(amount)` | 1 | `d.z` at the amount |
| `Distance(amount)` | 1 | `|d|` at the amount (not zero: the three origin parts) |
| `Radial(amount)` | 1 | the distance from b's z axis at the amount (not zero: `OriginX` and `OriginY`) |
| `Parallel(sense)` | 2 | `z.x = z.y = 0`, z the same way, opposite or either |
| `Perpendicular` | 1 | `z.z = 0` |
| `Angle(amount)` | 1 | the angle between the z axes (0 to π; not 0 or π: `Parallel`) |
| `Twist(angle)` | 1 | a's x axis at `angle` about b's z: `x.y cos − x.x sin = 0` |

Rows of directions are scaled by the system's size, as a joint's turn
rows are. An amount is `Fixed(v)` or `Value`: the constraint's one value
(`value: Option<JointMotion>`, labelled `Tz` for a length, `Rz` for an
angle), an unknown within its limits and driven to its target like a
joint's motion; its target is a target row, named in dependencies.

- **Placing first.** Before iterating, a constraint between a fixed side
  and a free one moves the free side's bodies by the smallest motion
  that makes each part hold on its own. Between two free sides the side
  that a joint or constraint before it (in order) relates first stays and
  the other moves; a's side when neither is related before
  (mitcad#4006: a constraint between a frame that earlier constraints
  place and a part not yet placed moved the frame off them, and the
  iteration then moved both part of the way). Where both are related
  before, the side whose move takes fewer of the joints and constraints
  before it off (leaves them farther from holding than they are) moves,
  the one related first staying when they take as many off (mitcad#4245:
  a holder held on a plane by an earlier constraint and an end cap held
  to a third part by two, made concentric; the holder, related first,
  stayed and the end cap moved off its constraints, where the holder
  slides along its plane and keeps everything). The motion:
  the z axis turned onto b's (or across it, or to the angle) about a's
  origin, then x turned to the twist, then a's origin moved to the
  coordinates the parts ask for. It joins nothing: what it leaves free
  is left to the iteration.
- **What the placing moved moves first** (mitcad#4245). Where a
  constraint placed a side, the bodies no placing of that solve moved
  cost `STAY_WEIGHT` (10⁶) times as much to move in the iteration
  (`RigidSystem::solve` only; drags and the rank analysis weigh as
  before): the rows that placing left off are taken up by the bodies it
  moved, along what their constraints leave free, and the others move by
  a millionth of that; they still move where the rows cannot hold
  otherwise. Before, every body of the loop moved part of the way (the
  end cap above: made concentric, then a face of the holder on a plane of
  the end cap, which turns the holder about a point off the axis; the
  iteration moved the end cap 6.3 mm to put the axes back together).
- **Turning over.** `Parallel` and `Twist` hold both ways; a run that
  ends with z (or x) the wrong way turns the side's body half a turn about
  b's x axis (z for a twist) through a's origin and iterates again.
- **Errors.** `joint_error` of a constraint gives its largest length
  residual and direction error (half a turn when an axis points the
  wrong way); `RigidConstraint::error` and `measured` give them, and the
  measure its value holds, for frames where they are (the model checks
  constraints whose sides cannot move with them).

### Couplings

`add_coupling(RigidCoupling)` (mitcad#466) ties one joint's motion (the
follower) to another's (the driver), numbered with the joints and in
the same solves, drags and analyses (`tests/rigid/rigid_couplings.rs`): one
row `follower − relation(driver)` (scaled by the system's size for a
turning follower). `Relation::Linear { ratio, offset }` is a gear pair,
a rack and pinion or a screw; `Relation::Table { values, offset }` is a
periodic table over one turn of the driver (a cam's follower), between
its samples a cubic Hermite piece with slopes limited as Fritsch and
Carlson limit them, so it never passes the samples either side.

- **Who drives.** A follower whose driver is determined (driven to a
  target, or followed from a driven motion through couplings) lets go
  of its own target, as does every table's follower; a linear follower
  driven while its driver is free drives the driver (the row is the
  same either way).
- **Placing first.** A follower's start value is the relation at its
  driver's start value, so the free side of its joint is placed there.
  A free turn without limits is known from the bodies only up to whole
  turns; a driver's turn is taken where its follower is (the turn whose
  relation is nearest to it), so a gear turned past half a turn keeps
  its mate where it is.
- **Analysis.** The row counts in the rank: two gears on revolute
  joints have one degree of freedom together; a coupling that
  contradicts driven motions is named in the conflict.

## Spatial points and lines (3D sketches)

`SpatialSystem` (`src/spatial.rs`, mitcad#1520) solves the points and
lines of 3D sketches, separate from the planar `System`: its own unknown
layout, rows and ownership on the same iteration, drag, factorization,
dual numbers and rank analysis. The components come from the helper the
planar preparation uses (`prepare::connected_components`); the planar
direction graph (angles modulo pi) is not used.

```rust
use mitcad_solver::{Axis, AxisSense, SpatialConstraint::*, SpatialOptions, SpatialSystem};

let mut s = SpatialSystem::new();
let a = s.add_point([0.0, 0.0, 0.0])?;
let b = s.add_point([38.0, 1.0, -2.0])?;  // a start position, not a fix
let ab = s.add_line(a, b)?;               // refers to a and b: no unknowns
s.add_constraint(Attach { point: a, target: [0.0; 3] })?;  // the origin
s.add_constraint(Align { line: ab, axis: Axis::X, sense: AxisSense::Positive })?;
let len = s.add_constraint(Length { line: ab, value: 40.0 })?;
let r = s.solve(&SpatialOptions::default());  // r.status, r.conflicts, r.issues
let an = s.analyze();                         // an.dof == 0, a and b determined
```

Points have three coordinates in the sketch's local orthonormal frame;
the frame (`O + R p` in the component) is the caller's and no unknown: a
source vertex `V` becomes the local target `R^T (V - O)` of an `Attach`
before the solve (`set_target` when it moves). Lines that share an end
point id are joined there; separate points are joined only by
`Coincident`. Every residual is a length in mm:

| Relation | Rows (`d = b - a`) |
|---|---|
| `Coincident(a, b)` | `d_x`, `d_y`, `d_z` (3; never `|d|^2`, whose gradient vanishes where it holds) |
| `Fix { point, at }`, `Attach { point, target }` | `p_k - t_k` (3) |
| `Align { line, axis, sense }` | the two transverse differences (2): parallel to the axis anywhere, not on it |
| `Offset { a, b, axis, value }` | `d_j - value` (1), signed, may be 0 |
| `Length { line, value }` | `|d| - value` (1); on an aligned line `d_j - s value` (linear, `s` the alignment's sense) |
| `Extension { line, end, point, value }` (mitcad#8106) | `|d| - |p - f| - value` (1), `f` the line's other end: how far the line runs on past `point`, a point on it (`PointOn` holds it there), to its first or last end; may be 0 |

Driven measurements (`line_length`, `offset`, `measure`) add no rows.
New values (`set_value`, `set_target`) keep the prepared rows and plans;
adding or removing points, lines or constraints (identity, attachments,
the compiled form of a length) prepares them again.

- **Before solving**, the definition is checked: a line whose ends are
  one point by identity or coincidences is `Invalid`; alignments of one
  pair of points with two axes or two senses, or an offset along the
  aligned axis against the sense (or zero), are `Conflicting`.
- **Acceptance** is absolute: every residual within `tolerance`
  (`SPATIAL_TOLERANCE`, 1e-6 mm), refined by the iteration to 1e-9 mm
  where floating point allows, whatever the route's length; the size
  that scales drag steps is the local extent, not the distance from the
  origin. Large value changes are applied in steps (continuation).
- **Validation** after convergence: a line at most `SPATIAL_MIN_SEGMENT`
  (1e-6 mm) long or an aligned line pointing against its sense makes the
  result `Invalid`.
- **Failure** is classified at the least-squares point: dependent rows
  whose residuals cannot vanish together are `Conflicting` (named by
  constraint, the newest first); a row without gradient (a length of a
  line whose ends are at one place) is `SpatialIssue::Singular` under
  `NotConverged`; else `NotConverged`. Anything but `Converged` restores
  every point (the whole system, not only the failed component).
- **Drag** goals are soft; a coordinate no row uses (a wholly free
  point) goes to its target directly.
- **Analysis**: DOF is `unknowns - rank` (redundant rows take none
  away); a point is determined when its three coordinates are, a line
  when both points are, and nothing is reported fully constrained unless
  the geometry is solved, valid and without conflicts.

### Spatial arcs, splines and curve relations

mitcad#1542 adds curves (`SpatialCurveId`; `SpatialCurve` is a line or a
curve where a relation takes either) with the unknowns of the solver
study:

| Curve | Unknowns | Internal rows | DOF |
|---|---|---|---|
| `add_arc(c, s, e, SpatialNormal::Free(n))` | its points and a unit normal | `abs(s-c)-abs(e-c)`, `n.(s-c)`, `n.(e-c)`, `L (n.n-1)/2` | 8 |
| `add_arc(.., SpatialNormal::Axis(k, sense))` (plane-bound) | its points | `abs(s-c)-abs(e-c)`, `s_k-c_k`, `e_k-c_k` | 6 |
| `add_circle(c, r, normal)` | centre, radius, normal (free) | the unit row (free) | 6 / 4 |
| `add_bspline` | control points (degree, knots, weights fixed) | none | 3 per point |
| `add_fitted_spline` | fit points and hidden control points, chord-length parameters fixed | interior fit points, natural end `C''`, periodic seam | 3 per fit point, + 3 per free end |
| `add_reference_curve` (`SpatialReferenceCurve`: line, conic, B-spline, helix) | none (constant) | none | 0 |

Arcs run counter-clockwise about their normal. The basis of
`spline.rs` evaluates two and three coordinates alike (`Coords`), and the
interpolation takes either.

| Relation | Rows |
|---|---|
| `PointOn` a line / arc or circle / spline or reference curve | `p-a-t(b-a)` (3) / `n.(p-c)`, `abs(p-c)-r` (2) / `p-C(t)` (3); `t` is an unknown kept in the curve's range |
| `Midpoint` of a line / arc / reference curve | `2m-a-b` / `abs(m-s)-abs(m-e)`, `n.(m-c)`, `abs(m-c)-abs(s-c)` (side validated) / `m - target` |
| `Tangent { a, b, at }` | line-round `u.(P-c)`, `L u.n`; round-round `u_a.(P-c_b)`, `L u_a.n_b`; otherwise `L u.w1(v)`, `L u.w2(v)` with the frame axis least aligned with `v` (prepared again when `abs(v.e) > 0.9`) |
| `Equal`, `Radius`, `Diameter`, `ArcLength` | length or radius differences, `abs(s-c) theta - A` |
| `NormalAlign { curve, axis, sense }` | `L n_i`, `L n_k` |
| `OnSketchPlane(p)` | `p_z` |
| `OnSurface { point, surface }` (mitcad#1549; `SpatialSurface`: plane, cylinder, cone, sphere, torus; `set_surface` replaces it) | the signed distance to the surface (1): `n.(p-o)`; `abs(w-(w.a)a)-r`; `(rho-r-h tan(t)) cos(t)`; `abs(p-c)-r`; `sqrt((rho-R)^2+h^2)-r` |
| `add_in_plane(planar Constraint)` | the planar rows, on the x and y columns |

Unit-vector rows are multiplied by their entity's characteristic length
`L` (at least 1 mm), so every residual is in mm; curve parameters are
weighted by their curve's length, normals by their radius. Tangency and
normal-alignment senses are validated after the solve, like an
alignment's; a radius, an arc chord or a spline spacing at most
`SPATIAL_MIN_SEGMENT` is `SpatialIssue::DegenerateCurve`, an arc's
midpoint on its complement `MidpointOffArc`. `circle_through` is the
Three-Point Arc helper and refuses collinear input.

In-plane relations (a converted sketch): `in_plane_point` and
`in_plane_curve` give a shadow planar `System`'s points and entities for
the spatial ones (a fitted spline with the same basis and hidden control
points), and `add_in_plane` compiles a planar constraint or dimension
with `prepare::compile_mapped`, the planar row compilation extracted
from `prepare` behind a column mapping: the planar rows, evaluated on the
spatial x and y columns. The planar direction graph runs over these
relations only. `elevation_groups` names the points that carry one
`OnSketchPlane` each after a conversion (one per group of points whose
elevations coincidences and plane-bound arcs tie), so that DOF and
redundancy stay the planar sketch's.

The relations' rows come before the curves' internal rows in the rank
analysis: a dependency among a curve's own rows (a half circle turning
about its diameter) is that curve's geometry and no relation's
redundancy. A curve is determined when its points and own unknowns are;
curve parameters are auxiliary. `drag_with` takes fitted spline end
tangents (`SpatialTangentGoal`) as soft goals.

### Splines through points outside a sketch

`fit_spline_through(points, start, end)` (mitcad#4130, `fit_spline.rs`)
gives the open cubic B-spline (`FitSpline`: degree, knots, poles) through
points in space with the fitted splines' interpolation: chord length
parameters, a knot at each inner point, C2 throughout, each end natural or
leaving along a given direction. The model's Curve Through Points makes
its spline with it, so that it runs as the same points sketched would.

### Images under rigid maps (3D sketch Mirror and patterns)

A 3D sketch's mirror and pattern copies (mitcad#4707,
`core/sketch/src/spatial_pattern.rs`) are bound to their originals by
`SpatialMap` (`src/spatial/map.rs`: `x' = L x + t`, a translation, a
reflection across a plane or a turn about an axis, composed with
`after`). `Image { a, b, map, along }` holds a copy point at its
original's image, three linear rows `n.b - (Lᵀn).a = n.t` (`ImageAlong`:
`Whole`; `Across`, two across a radius, for an arc copy's end, which the
arc's own rows already hold along it; `Square`, one square to two radii,
for the end of two arc copies, mitcad#5038, whose rows hold it along
both); `ImageNormal` holds a round copy's free normal at the image of
its original's (the `TanAxis` rows with `Tan::Mapped`); `ImageTangent`
holds a fitted spline copy's free end tangent at the image of its
original's (`RowKind::DerivImage`). The maps are fixed during a solve, so
the rows add no unknowns and a copy adds no degrees of freedom.

## Performance

Benchmark (release build):
`cargo test --release -p mitcad-solver --test planar -- bench:: --ignored --nocapture`.
Sketches of a few hundred constraints solve and analyse in well under a
millisecond; 2000 lines with 3999 constraints take a few milliseconds.
Re-solving after a dimension change is cheaper than the first solve,
which includes the preparation.

## Limitations

- The analysis is first order at the current geometry: at singular
  configurations (e.g. two tangent circles drawn exactly touching but without
  a tangent constraint) rank decisions use the tolerances above.
- Fitted splines keep the chord-length parameters of their fit points from
  creation; after large edits the caller may recreate the spline. A tangent or
  smooth constraint at a natural end replaces the natural condition, leaving
  the tangent magnitude free (like a tangent handle). A closed fitted
  spline keeps its periodic conditions with a tangent at its first point.
- Point on a line, circle, arc or ellipse means the infinite line or full
  curve; point on a spline stays within the parameter range.
- Ellipses support point-on-curve, concentric, axis dimensions, equal
  (minor radius) and fix; tangency only with a circle or an arc
  (mitcad#3235; an elliptical arc also with a line or a spline at a
  shared end, mitcad#2107, mitcad#3233).
  Without a point on both curves the contact may lie anywhere on the full
  ellipse and the full circle, as point on curve, not only within an
  arc's span.
- Spline tangency at ends and `Smooth` need clamped knot vectors; spline-spline
  tangency needs a shared end point.
- Mid-arc and symmetric-arc equations have a second (far) solution; Newton
  from nearby geometry stays on the near one.
- Dense fill can grow for unusual creation orders in the analysis
  factorization; sketches of a few thousand unknowns are fine.
