# Sweeps, lofts and surfaces

The model API reference of sweep, loft, pipe, helix and coil, emboss, wrap, surface fills and networks, form bodies and knurls. [README.md](README.md) lists every topic file.

## Feature definitions

### sweep

```json
{"type": "sweep", "profiles": [{"sketch": "F2", "region": "r{c1}"}],
 "path": {"sketch": "F1", "curves": ["c1"], "chain": true},
 "orientation": "perpendicular", "twist_angle": 0, "taper_angle": 0,
 "guide_rail": {"sketch": "F1", "curves": ["c9"]}, "profile_scaling": "scale",
 "extent": {"type": "partial", "fraction": 0.5, "fraction2": 1}, "flip": false,
 "operation": "new_body"}
{"type": "sweep", "profiles": [{"sketch": "F2", "region": "r{c1}"}],
 "path": {"sketch": "F1", "curves": ["c1"]}, "end_scale": 0.5, "operation": "new_body"}
{"type": "sweep", "profiles": [{"sketch": "F2", "region": "r{c1}"}],
 "path": {"sketch": "F1", "curves": ["c1"]}, "guide_rail": {"sketch": "F1", "curves": ["c2"]},
 "guide_rail2": {"sketch": "F1", "curves": ["c3"]}, "operation": "new_body"}
{"type": "sweep", "profiles": [{"sketch": "F2", "region": "r{c1}"}],
 "path": {"sketch": "F1", "curves": ["c1"]}, "guide_rail": {"sketch": "F1", "curves": ["c2"]},
 "rail_point": "plane", "operation": "new_body"}
```

A profile swept along a path. Sweeps, lofts, pipes, coils, ribs and webs
share their kernel inputs (`core/model-base/src/sweeps.rs`) and geometry
(`geometry/src/{path_sweep,loft,rib,spine}.cpp`). Fractions of a path,
revolutions and loft weights are unitless values. Examples:
`tools/cli/tests/f3_*.json`. A surface sweep: [Surface
sweeps](#surface-sweeps).

- `profiles`: regions of one sketch (touching regions sweep together,
  holes stay holes). Instead of them: `profile_curves`, sketch curves of
  one sketch or several ([Curve portions and profiles across
  sketches](sketch-projections.md#curve-portions-and-profiles-across-sketches)),
  a body's planar face ([A body face as the
  profile](#a-body-face-as-the-profile)), or, for a surface sweep, curves.
  Points at the path's ends may be added as profiles ([Points as a
  sweep's profiles](#points-as-a-sweeps-profiles)).
- Where the sweep starts: where the path crosses the profile's plane. Of
  several crossings, the one nearest to the profile's regions themselves
  (0 inside them); of crossings equally near within a micrometre, the
  first along the path. A path that does not cross the plane: the path's
  point nearest to the middle of the profile's bounds; a profile beside
  the path is swept as it is placed against it.
- `path`: a [path](core.md#paths). A 3D sketch's curves are taken in the
  typed path form ([Pipe and Sweep along 3D sketch
  curves](sketch-3d.md#3d-sketch-curves-as-paths)). Curves that Chain
  Selection adds along the profile itself are left out ([A chained path
  that ends along the profile](#a-chained-path-that-ends-along-the-profile)).
  Along a fixed helix (a spiral stair's rail) a perpendicular profile
  keeps its angle to the helix's axis as it turns about it
  (`tools/cli/tests/f3_sweep.json`, Sweep6); the [helix](#helix) and
  [coil](#coil) features instead keep their section in a plane through
  the axis.
- `orientation`: `perpendicular` (default; the profile keeps its angle to
  the path, without twisting about it) or `parallel` (it keeps its
  direction and only moves; where the path turns back through the
  profile's plane, the copies passing over each other are fused into one
  body).
- `twist_angle`: the profile's turn about the path over the swept length
  (right hand about the path's direction); it must be a number.
- `taper_angle`: positive widens. Every side of the profile leans out by
  the angle as an extrusion's taper does, the outline offset by
  `s tan(taper)` at distance `s` (a circle on the path becomes a cone, a
  square stays a square: 5 degrees over 50 mm turn a 10 mm square into
  one of 18.75 mm). Less than 90 degrees either way (`the taper angle must
  be less than 90 degrees either way, got … rad`). Along corners and its
  refusals: [Sweep Taper Angle](#sweep-taper-angle).
- `guide_rail`: turns the profile towards the rail and with
  `profile_scaling` `scale` (default) sizes it by the rail's distance
  from the path, `stretch` only towards the rail, `none` not at all.
  Twist and taper are ignored with a rail. A rail that meets the path is
  an error (`the guide rail meets the path; it must run beside it`), but
  for one that ends with it ([A rail that ends with the
  path](#a-rail-that-ends-with-the-path)).
- `rail_point` (only with a guide rail: `a rail point is only taken with
  a guide rail`): where the rail's point is for each place along the
  path.
  - `plane`: where the rail crosses the plane square to the path there.
    At the profile that is the crossing nearest to the path; from there
    the sweep follows the rail place by place, each time to the next
    crossing onwards along the rail in the way it runs with the path
    (back along it before the profile), so a rail that crosses a plane
    more than once is taken in order, and the rail's direction does not
    matter. An end of the rail within 1e-3 mm (or a millionth of the
    path's length) of a plane counts as crossing it; a rail that does not
    reach the plane of every place of the swept part fails the sweep
    (`the guide rail does not reach the plane square to the path …% of
    the way along the swept part`), but for a rail that ends with a
    straight path ([A rail that ends with the
    path](#a-rail-that-ends-with-the-path)). The `.f3d` and `.solidcraft`
    imports and the Sweep command take `plane`.
  - `fraction` (left out): the point at the same fraction of the rail's
    length as the place is of the path's, taken into the plane square to
    the path.
  - The two agree for a rail that runs evenly beside the path (a straight
    rail beside a straight path) and differ where the rail's speed along
    the path varies: an arc that bulges away from a straight path
    (`geometry/tests/test_sweeps.cpp`, `test_rail_plane`; the
    `.solidcraft` test design `sweep-rail-plane`).
- `guide_rail2` (with `guide_rail`: `a second guide rail needs a first
  one`): a second rail. The profile moves with its point where the first
  rail starts (the first rail's point in the plane square to the path),
  turns with the line across to the second rail and is sized by that
  line's length against its length at the profile: `scale` evenly about
  the first rail's point, `stretch` only along the line, `none` not at
  all. Each rail's point is chosen by `rail_point` (each rail followed on
  its own), in the plane square to the path
  (`geometry/tests/test_sweeps.cpp`, `test_two_rails_and_end_scale`,
  `test_rail_plane`). Rails that meet are an error (`the guide rails
  meet; they must run apart`).
- `end_scale` (unitless, 0.01 to 100: `the sweep's end scale must be
  between 0.01 and 100, got …`): the profile's size at the ends of the
  swept part, from 1 at the profile in proportion to the length run
  along the path, about the path (a circle on a straight path becomes a
  cone frustum; with `extent` the scale is reached at each end of the
  swept part). With twist and taper. Refused with a guide rail or guide
  surfaces (`an end scale is not taken with a guide rail or guide
  surfaces: they size the profile`) and with a fixed binormal (`a fixed
  binormal is not taken with an end scale`).
- `guide_surfaces`: faces the path lies on, `[{"body": "F2.b0", "face":
  "F2:side(c1)"}, …]` (every piece of a split face; each once: `a guide
  surface is selected twice`), instead of a rail (`a sweep takes a guide
  rail or guide surfaces, not both`). The profile keeps its place in the
  frame of the path's tangent and the surface's normal where the path
  runs, so it turns with the surface (a thread's profile swept along a
  helical edge of the thread's flank keeps its angle to the flank). A
  path on the faces (within 1e-4 mm) takes their normal where it runs,
  each of its curves the normal of the face it lies on (a path round a
  wall of flat and rounded faces); a path beside them (a thread's crest
  guided by its flank) takes their normal at their points nearest to it.
  The orientation must be
  perpendicular (`guide surfaces need the perpendicular orientation`);
  twist and taper are ignored. The path is usually an edge of the faces,
  or sketch curves on them. A sweep that passes over itself (a profile
  taller than a helix's pitch) is swept in pieces that do not, each from
  the profile placed in the frame where it starts, and the pieces are
  fused. Along a helix whose guide surfaces turn with it: [Guided sweeps
  along a helix](#guided-sweeps-along-a-helix).
- `body_links`: bodies of other components the path's edges and the
  guide surfaces are on, each with where it is seen, `{"F2.b0":
  {"source": "O1", "target": "O2"}}` (an `OccurrenceLink`, as a
  combine's `tool_links`, [Geometry of other
  components](sketch-projections.md#geometry-of-other-components)): the
  body is read in its component and moved into the sweep's coordinates
  by the occurrences' placements at the sweep's point of the timeline. A
  link for a body neither the path nor a guide surface is on is refused
  (`body … is linked but neither the path's nor a guide surface's`);
  another component's body without a link fails the sweep (`body F2.b0
  (from Extrude1) belongs to A; …`).
- `datum_links`: the sketches, 3D sketches and curve features of other
  components the path, the guide rails and the auxiliary curve run along,
  each with the occurrence it was picked at, `{"F12": {"source": "O1"}}`
  (as a Curve on Face's): read in its component and moved into the
  sweep's coordinates by the placements at its point of the timeline.
  The sweep's `curves`, `profile_curves` and profiles of such a sketch lie
  where the link shows them too. Left out for curves of the sweep's own
  component; a link of a curve no
  path runs along is refused ([Paths on another
  component](linked-designs.md#paths-on-another-component)).
- `extent`: `{"type": "full"}` (default: the whole path both ways from
  the profile, once round a closed path) or `{"type": "partial",
  "fraction": f1, "fraction2": f2}`: f1 of the path's part beyond the
  profile, f2 of the part before it (`distanceOne` and `distanceTwo` in
  `.f3d` designs; `fraction2` left out: the whole part before it, none on
  a closed path, where f1 + f2 <= 1). The Sweep panel shows them as
  Distance 1 and Distance 2 (`app/COMMANDS.md`) and writes 1 / 1 as
  `full`. A profile within the modelling tolerance (1e-7 mm) of an end
  of the path is at that end: `fraction` 0 with the whole `fraction2`
  sweeps only backwards from it, and an extent that covers none of the
  path is an error.
- `flip`: runs the path the other way (`isDirectionFlipped` in `.f3d`
  designs).
- `operation` and `participants` as for extrude; mesh bodies are refused
  as participants ([Mesh bodies in surface
  operations](import-export.md#mesh-bodies-in-surface-operations)).
- A sweep's preview adds `sweep_path`: `{"closed": false, "profile_at":
  "start"}`: whether the path is closed and where the profile lies on it
  as it is swept (after `flip`): `start` or `end` when that end of an
  open path lies in the profile's plane (the end nearer to the middle of
  the profile's bounds when both do), else `inside` (always on a closed
  path); `start_tip` and `end_tip` (true, else left out) for the path's
  ends with a point as a profile, so that the Sweep panel hides that
  side's Distance. Reported also when the sweep then fails (an extent the
  path cannot take); not for a body face as the profile, fixed curves or
  a surface sweep of curves only. Test:
  `f3_tests::sweep_previews_tell_where_the_profile_lies_on_the_path`.

#### Sweep corners and varied sweeps

- Where a path turns at a corner, the sides of the swept profile run on
  until they meet (a mitre). A corner whose mitre does not build (a
  slight kink between path curves) is rounded, or else the profile turns
  through it. A profile of one closed edge whose mitres do not build from
  its seam (an ellipse whose seam lies along the normal of the path's
  plane) is swept as its two halves. A swept solid must enclose a
  positive volume (a mitre whose sides fold through each other can pass
  the shape check).
- Twists, tapers, end scales and rails sweep copies of the profile placed
  along the path through a smooth loft. They need the perpendicular
  orientation (`unsupported: twists, tapers, end scales and guide rails
  with parallel orientation`; a taper alone: see [Sweep Taper
  Angle](#sweep-taper-angle)), and round a whole closed path only a
  twist is built ([Twists round a closed
  path](#twists-round-a-closed-path)). The loft is made for a smooth
  path: at a corner of the path the lofted copies round it over, except
  for a taper alone, which is swept run by run with mitred corners. Where
  two curves of the path
  meet without a corner but bend differently (a line and an arc, arcs of
  other radii or in other planes), the walls lose their continuous
  curvature, which one loft through all the copies would overshoot (a
  dent near the place): the path is cut there into runs, each lofted
  through copies of its own, and the runs joined, so each wall
  is one face per run (`#k`). The path is cut so inside a curve too, where
  its curvature jumps: at a fit point of a spline with a tangent of its own
  (`sketch.set_spline_tangent`). A straight run has 8 even copies per curve,
  or one per 5 degrees of the twist over the run. A run along
  arcs of circles alone has as many, and more where the path would turn by over
  15 degrees from one to the next. In any other run that bends they
  stand closer in its bends: the path turns by at most 10 degrees from one
  copy to the next, by less the farther the profile reaches from the path
  for the bend's radius. The walls then follow the profile's exact copies
  between those lofted (their area within 0.1 %), up to 240 copies a run.
  A twist that needs more than 120 copies in a run has them all, one per 5
  degrees however far it turns, in a solid sweep as in a surface sweep; a run
  whose twist needs 120 or fewer has at most 120 whatever its curves or rails ask
  for. A run that needs more than 2160 (30 turns) is cut evenly, a wall to
  each part (`#k`), and a twist of more than 1000 turns is refused (`the Twist Angle of a sweep must lie between
  -360000 and 360000 deg`).
- A taper alone whose walls meet or vanish on the way (a slot it closes,
  a narrow part it eats away), where the copies cannot be lofted, is an
  extrusion's taper from the profile with its topology events resolved:
  along a line as it is, along a smooth curved path bent along it, each
  place of the straight taper going to the profile's frame as far along
  the path, the copy there. Its caps are planes, its walls B-splines
  within 1e-7 of their size of the bend; a path of several curves is bent
  curve by curve, the walls split where the curves meet (`#k`). Not where
  the profile reaches as far from the path as its centres of curvature.


#### Twists round a closed path

Once round a whole closed path (`extent` `full`, or fractions that add up
to 1) a `twist_angle` works where it turns the profile onto itself, so
that the last copy of the profile lies on the first (within 5e-6 mm):

- a multiple of 360 degrees for any profile, a multiple of its symmetry
  angle for a profile with rotational symmetry about the path (180 degrees
  for a rectangle centred on it). A profile of circles about the path alone
  closes at every angle and is swept as without a twist.
- A closed path in no plane turns the profile itself by some angle in one
  round (the perpendicular frame carried along it without twisting). The
  twist and that angle together must turn the profile onto itself.

A surface sweep's walls close by the same rule, for profiles and for curves:
one sheet, sewn where its last copy lies on its first, without a free edge
there. The curves must also run the same way after the turn. Open curves
therefore close at whole turns only: half a turn of a line centred on the path
would give a sheet with one side (`… for this profile a multiple of 360 deg`).

The result of a solid sweep is a closed solid without caps. The walls are cut
at the profile's place and named `side(<segment>)` after the segment they start
from, `#k` pieces where the path has several curves that bend differently.
Beside the copies of every twisted sweep there is one per 5 degrees that
the path itself turns.
Where the twist takes one segment onto another, the wall of the first runs
into the wall of the second, with an edge between them at the profile. A
segment that the twist takes only onto a part of the profile's edges is cut
there first (an ellipse turned by 180 degrees: two walls, `#k`).

Refused:

- a twist that does not turn the profile onto itself: `round a whole closed
  path the Twist Angle must turn the profile onto itself: for this profile a
  multiple of 180 deg`, along a path in no plane `… for this profile and
  path 23.456789 deg, or a multiple of 180 deg more or less`, with the
  closing angle nearest to the given one;
- a corner of the path at the profile (`round a whole closed path the Twist
  Angle needs a path that runs on smoothly at the profile; …`);
- `taper_angle`, `end_scale` and guide rails, whose last copy cannot match
  the first: `unsupported: tapers, end scales and guide rails round a whole
  closed path`.

The texts are listed in `KernelError` (`core/model-base/src/kernel.rs`) for
the translations. Code: `closed_twist_sweep`, for open curves
`closed_twist_walls`, and `closing_turn` for both in
`geometry/src/path_sweep.cpp`. Tests: `test_twists_round_closed_paths` in
`geometry/tests/test_sweeps.cpp`, `test_twist_round_closed_paths` in
`geometry/tests/test_surface_sweep_options.cpp`.

#### Sweep faces

`side(<segment>)` from each profile segment, `#k` pieces where the path
has several curves; `start(<region>)` and `end(<region>)`: with the
profile at an end of the swept part `start` is at the profile, otherwise
`start` ends side one (beyond the profile) and `end` side two, as for
extrusions; the same where part of a closed path is swept on over the
path's start point. A sweep round a whole closed path has no caps. With the
`parallel` orientation, where the path turns back through the profile's
plane the copy there is a face of its own, `turn(<region>)` (`#k` when it
turns back several times).

#### Sweep Taper Angle

A `taper_angle` along a path whose curves meet at corners (a turn of the
tangent above 1e-4 rad) is built: each smooth run between corners is
swept from a copy of the profile where it starts, offset by the taper so
far, so the taper carries on round the corner as the path's length does;
the copy turns with the path at the corner (the least turn, about the
axis square to both tangents), and the corner is mitred as a sweep
without a taper (the corner's section run on along each tangent to the
plane halving the corner). The runs' walls are named after the profile's
edges (`side(…)`, split where the runs meet, `#k`), the caps `start` and
`end`; the faces where the runs meet carry no names. With the profile
inside the path a taper is swept each way from it and the two fused (as
an end scale), so the crease at the profile stays sharp.

Refused in words naming the Taper Angle:

- with `orientation` `parallel`: `a Taper Angle is not taken with the
  Parallel orientation, which keeps the profile's direction along the
  path: set Orientation to Perpendicular or the Taper Angle to 0`;
- a narrowing taper that closes the profile (or a part of it) before the
  end: `the narrowing Taper Angle closes the profile, or a part of it, N
  mm along the path from it, before the end of the sweep; make the Taper
  Angle closer to zero or the path shorter`, N where the profile's offset
  first fails (a circle of radius r: r / tan|taper|); a widening one that
  closes a hole or a notch: `the widening Taper Angle closes a hole or a
  notch of the profile N mm …`; without N where it cannot be told;
- a corner where the path turns back on itself, and runs that cannot be
  joined (`the Taper Angle could not be carried round the corners of the
  path: …`);
- round a whole closed path (as an end scale and guide rails).

The texts are listed in `KernelError` (`core/model-base/src/kernel.rs`)
for the translations. Code: `geometry/src/path_sweep.cpp`
(`cornered_taper_sweep`, `mitre_half`, `closing_run`,
`taper_closes_message`). Tests: `geometry/tests/test_sweeps.cpp`
(`test_sweep_tapers`, ctest `geometry.suite.sweeps.5`; the closing
message also in `test_sweeps`, `geometry.suite.sweeps.1`).

#### A fixed binormal

`"binormal": [x, y, z]` (any length but zero: `the binormal must be a
direction of some length, got …`; left out by default) keeps a
perpendicular sweep's profile at its angles to that direction instead of
to the path: its frame along the path is the tangent, `binormal ×
tangent` and the binormal made square to the tangent. With the binormal
up, a profile whose x is level where the sweep starts stays level and
square to the path all along a sloped path (the `.rvt` import's sloped
elliptical rail pieces), where without it the profile keeps its angle to
a planar path's plane. Refused with the `parallel` orientation (`a fixed
binormal needs the perpendicular orientation`), a guide rail or guide
surfaces (`a fixed binormal is not taken with a guide rail or guide
surfaces`), a twist or a taper (`a fixed binormal is not taken with a
twist or a taper`) and an end scale. It fails where the path runs along
the binormal or turns at a corner (`unsupported: a fixed binormal along a
path with corners`: the frames either side of a corner do not meet in a
mitre). A [surface sweep](#surface-sweeps) follows it with its `profiles`
and with its `curves`, `profile_curves` and `fixed_curves` alike, and fails
at the same paths. The geometry sweeps the profile with the path's curves on
the surfaces they sweep along the binormal, whose normals give the frames
(`binormal_support` and `require_binormal_frames` in
`geometry/src/spine.cpp`; `test_fixed_binormal` in
`geometry/tests/test_sweeps.cpp`, for curves
`geometry.surface_sweep_binormal`).

#### A Frenet or auxiliary frame

`"frame"` (left out by default) sets how a perpendicular sweep's profile
turns along the path instead of keeping its angle to it:

- `{"type": "frenet"}`: the path's Frenet frame (its tangent, its
  principal normal towards the centre of its curvature, their binormal);
  the profile turns with the path's curvature. Along a planar path it is
  the default frame, except where the path's bend changes side.
- `{"type": "auxiliary", "curve": <path>, "curvilinear": false}`: the
  frame's normal points from the path to a curve beside it (an auxiliary
  spine, a [path](core.md#paths)), so the profile turns about the path as
  that direction does; the curve's point is where it crosses the plane
  square to the path there, or with `curvilinear` the point at the same
  fraction of its length as the path's (the frame's normal then the
  direction to it, its tangent square to that normal). The curve runs the
  way the path runs (`flip` reverses both) and must stay apart from the
  path. Unlike a guide rail it never sizes the profile.
- `{"type": "constant_binormal", "binormal": [x, y, z]}` (any length but
  zero): the frame keeps that binormal exactly, its normal `binormal ×
  tangent` and its tangent the path's made square to the binormal, so the
  profile turns only about the binormal. Unlike the fixed `binormal`
  (which keeps the path's tangent and makes the binormal square to it),
  the profile leans with the path where the path leaves the plane square
  to the binormal; where the path runs at right angles to it the two
  agree.

One frame at a time (`a sweep follows the Frenet frame, an auxiliary
curve or a constant binormal, not both`). The geometry sweeps them as
OCCT's pipe shell's Frenet, auxiliary and constant binormal modes,
approximated within 1e-7 mm (`geometry/src/spine.cpp`,
`geometry/src/path_sweep.cpp`; `test_sweep_frames` in
`geometry/tests/test_sweeps.cpp`: along a straight path a curve crossing
from one side above it to the other turns a bar a quarter turn, by
either rule; the OCCT port's patch 1030 corrects the second derivative of
the curvilinear rule's frame). A frame is refused with the `parallel`
orientation (`a sweep's frame needs the perpendicular orientation`), a
guide rail, guide surfaces, a fixed binormal or curves (`a sweep's frame
is not taken with a guide rail, guide surfaces, a fixed binormal or
curves`), and a twist, a taper or an end scale (`a sweep's frame is not
taken with a twist, a taper or an end scale`). The FreeCAD import's pipes
in the Frenet, Auxiliary and Binormal modes are sweeps with these frames
(the Binormal mode's binormal turned by the pipe's own placement: the
file gives it in the pipe's own coordinates).

#### Frames along paths that run straight at a point

A perpendicular sweep (no twist, taper, end scale, guide rail, guide
surface or frame of its own) and a [pipe](#pipe), along an open, smooth
path in no plane one of whose curves (not a line or a circle) runs
straight at a point while it bends elsewhere, sweep the profile along the
frames carried along the swept part without twisting about it: the
frames a varied sweep (an `end_scale` other than 1) follows. Such a path
is a Blend Curve with a Curvature end, or one that joins a line (it
starts or ends straight; one Bézier span of degree 5, its first or last
three poles in line), or a spline whose second derivative vanishes at a
point: its Frenet frame is not defined there. The profile keeps its exact
size and stays square to the path; its sides and caps are named as
usual. A surface sweep (`"surface": true`, with `curves`) follows the
same frames along such a path. Other paths keep their frames: in one
plane its normal as a constant binormal, a lone helix its axis, any other
path in no plane the corrected Frenet frame; a whole closed path, a path
with corners and the frames a sweep asks for (`frenet`, `auxiliary`,
`constant_binormal`, `binormal`) keep theirs. A sweep that cannot be
built along such a path fails in words.

A path that hardly bends at a place where it begins to bend the other
way turns its normal over within a fraction of a mm; so does one whose bend
jumps, at a spline's fit point with a tangent of its own. Where it turns by a
quarter turn or more within a tenth of the curve (an open, smooth path in
no plane), a round pipe and a sweep of circles about the path follow
frames carried from point to point, OCCT's discrete trihedron: the
corrected Frenet frame ripples or turns there. Circles sweep the same
solid in any frame; other profiles, and surface sweeps, keep the corrected
Frenet frame, so that their turn about the path stays as it is in saved
designs.

Code: `geometry/src/spine.cpp`
(`frenet_undefined`, `carried_mode`, `PipeMode::Kind::Carried`,
`normal_turns_over`, `PipeMode::discrete`),
`geometry/src/path_sweep.cpp` (`sweep`, `pipe`),
`geometry/src/surface_sweeps.cpp` (`pipe_of`). Tests:
`geometry/tests/test_sweep_straight_ends.cpp`
(`geometry.sweep_straight_ends`).

#### A body face as the profile

`"profile_face": {"body": "F2.b0", "face": "F2:end(r{…})"}` instead of
`profiles` sweeps a planar face of a body (as an extrusion's and a
revolution's `profile_face`): its bounded area with its holes, found by
its topological name on every recompute, its plane the profile's
(`Kernel::face_sweep`); the body is left as it is. Faces: `side(<edge>)`
by the edges' names in the body (an edge without a name by its index
among the face's edges), the caps `start(<face>)` and `end(<face>)` keyed
by the stored reference. Perpendicular or parallel, with a frame or a
fixed binormal. Refused with `profiles`, `curves` or `surface` (`a sweep
of a body face takes no sketch profiles, curves or surface`), guide rails
or guide surfaces (`a sweep of a body face is not taken with guide rails
or guide surfaces`), and a twist, a taper or an end scale (`a sweep of a
body face is not taken with a twist, a taper or an end scale`). A face
that is gone, not planar or of a mesh body fails the sweep
(`geometry/tests/test_sweeps.cpp`, `test_face_sweep`). The Sweep command
does not open such a sweep (its profiles are a sketch's); the FreeCAD
import's pipes of a face are these.

#### Points as a sweep's profiles

A `sweep` takes points as profiles beside its profile, so that it ends in
a sharp tip at each:

```json
{"type": "sweep", "profiles": [{"sketch": "F2", "region": "r{c1}"}],
 "path": {"sketch": "F1", "curves": ["c1"]},
 "profile_points": [{"sketch": "F1", "point": "p2"}, {"sketch": "F1", "point": "p3"}],
 "operation": "new_body"}
```

| Field | Value |
|---|---|
| `profile_points` | points (a sketch point `{"sketch", "point"}`, a vertex `{"body", "vertex"}`, a construction point `{"datum"}`, the origin or a fixed point `{"point": [x, y, z]}`), each within 0.01 mm of an end of the open path, at most one at each end; left out: none |

The rules, in words when broken:

- A point lies at an end of the path as the sweep runs it (after `flip`),
  within 0.01 mm: else `a point can only be a profile at an end of the
  path` (also on a closed path, which has no ends). Two points at one
  end: `only one point can be a profile at each end of the path`; the
  same point twice: `a point is selected twice as a profile`; more than
  two: `a sweep takes at most two points as profiles, one at each end of
  the path`.
- Beside a profile that is not a point (`profiles`, `profile_curves` or
  `profile_face`): else `a point can only be a profile beside a profile
  that is not a point`. The profile has no holes (`a sweep to a point
  takes a profile without holes`; one area: the geometry refuses several
  apart, `a sweep to a point takes one profile without holes`). A point
  at the end of the path where the profile lies leaves nothing to
  narrow: `a point can only be a profile at the end of the path away from
  the profile`.
- A solid sweep: not `surface`, `curves` or `fixed_curves` (`a surface
  sweep takes no points as profiles`); no guide rail or guide surfaces
  (`a sweep to a point takes no guide rail or guide surfaces`); a taper
  other than 0 or an end scale other than 1 is refused (`a sweep to a
  point takes no taper or end scale: the point sizes the profile`).

What it builds: the whole path on a point's side of the profile, that
side's fraction of `extent` not used (`fraction` for a point at the end,
`fraction2` at the start); the other side as `extent` says. Each side of
the profile is swept on its own and the sides are fused into one solid. A
side to a point narrows from the profile to a sharp tip at the point: in
proportion to the length run along a circular path (a cone along a line;
the volume a third of the side's prism), as OCCT's pipe shell through the
profile and the point gives it, the profile turned as the sweep's
`orientation`, `frame` and `binormal` turn it, as a loft's point section
along a centre line ([loft](#loft), `centerline`). With a `twist_angle`
(the perpendicular orientation, no frame or fixed binormal) the profile's
copies along the side are turned and shrunk in proportion to the length
run and lofted to the point. A side without a point is swept as the
sweep's own. Faces: `side(<segment>)` from the profile's segments; no
cap at a tip; the other caps as a sweep's: with the profile inside the
swept part `start` ends side one (beyond the profile) and `end` side two,
with the profile at an end of the path `start` is at the profile. The
preview's `sweep_path` has `start_tip` and `end_tip`. A Loft through a
point, a profile and a point along a centre line (the path's start point,
the profile, the path's end point, the path as the centre line) builds
one solid with a tip at each point.

Code: `core/model/src/features/sweep.rs` (`profile_points`,
`point_tips`, `check_profile_points`), `SweepSpec::tips`
(`core/model-base/src/sweeps.rs`, the bridge's `SweepInput`),
`geometry/src/path_sweep.cpp` (`tipped_sweep`, `tipped_pipe`, the tip of
`lofted_sweep`'s `Variation`). Tests: `geometry.sweep_point_tips`,
`core/model-tests/features-sweep/src/sweep_points_4115_tests.rs` (mock
kernel) and `cli.sweep_point_tips_reported` (a reported design under
`MITCAD_MITCAD_REPORTED`).

#### A rail that ends with the path

A wing's airfoil between its leading and its trailing edge: a straight
`path` and one `guide_rail` that start at two points of the profile's
outline and end in one point, the tip. Where the planes square to the path
do not serve (the airfoil stands oblique to the path, so that they miss the
rail's start; or the rail meets the path at the tip), the sweep follows both
curves in planes parallel to the profile instead:

- In each plane the profile is moved to the path's point, turned in the
  plane towards the rail's point and scaled evenly by the distance between
  the two against that at the profile. The profile itself stays as it is,
  and both curves lie on the body all along. The sides are exact B-spline
  surfaces, one for each profile segment and rail curve (`#k` pieces).
- The whole path (`fraction` 1) ends in the tip, one vertex, without an
  `end` face. A part of it ends in a flat `end` face, the profile scaled.
- It takes `rail_point` `plane`, `profile_scaling` `scale`, one rail, one
  profile without holes and a straight path (one line or several in a row)
  with the profile at one of its ends. The path and the rail start on the
  profile's outline and end together within a millionth of the longer of
  the two; the rail's direction does not matter.
- Each plane between the profile and the tip must meet the rail once. A rail
  that runs back, one that stops short of the tip and any other pair of
  curves fail as before, as does a rail that meets the path before the tip
  (`the guide rail meets the path; it must run beside it`).
- A sweep that the planes square to the path do build keeps them. So do
  `fraction`, `stretch`, `none`, a second rail and surface sweeps.

Code: `geometry/src/shared_tip_sweep.cpp` (`shared_tip_sweep`), asked by
`geometry/src/path_sweep.cpp` (`sweep_of`). Tests:
`geometry.sweep_shared_tip`,
`core/model-tests/features-sweep/src/sweep_shared_tip_7388_tests.rs` (mock
kernel) and `cli.sweep_shared_tip_reported` (a reported design under
`MITCAD_MITCAD_REPORTED`).

#### A profile that passes through itself

A perpendicular sweep of sketch profiles without a twist, a taper, an end
scale, guide rails, guide surfaces or a frame of its own (the default,
and a constant binormal) whose profile passes through itself along the
path (it reaches past the centre of a circular arc of the path, a
straight piece is too short for the mitres at its ends, or the path comes
back near itself and the sweep's faces cross) is built in pieces fused
into one solid, as a pipe is ([Pipes that pass through
themselves](#pipes-that-pass-through-themselves)): the profile's reach is
that of its farthest point from the path, and its own extent in each
direction decides the arcs and the mitres. The sweep then shows the
information `the swept profile passes through itself along the path; it
was built in pieces joined into one solid` as a note. A circle about a
path in one plane along a tight bend of an ellipse or a spline, and about
a path in no plane along a tight bend of a helix between straight legs,
is built from its tube as a pipe is. Where it is not built in pieces (a
tight bend of another curve, or of such a curve under another profile; a
path in no plane with other curves than lines and arcs, for a profile
that is not a circle about the path) the sweep in one piece is kept with a
warning where it is a sound solid, and refused where it is not, as
[below](#varied-sweeps-that-pass-through-themselves): never given without a
word, as the kernel's check does not see a face that crosses itself. A path
that turns right back is refused with `the sweep's path turns right back at a
corner, where no mitered corner can be built`. A sweep with a twist, a taper,
an end scale or guide rails: [Varied sweeps that pass through
themselves](#varied-sweeps-that-pass-through-themselves). One along guide
surfaces or in a frame of its own, and one along a path in no plane with
other curves than lines and arcs under a profile that is not a circle about
it: [Sweeps in a frame of their own that pass through
themselves](#sweeps-in-a-frame-of-their-own-that-pass-through-themselves).
Test:
`geometry.pipe_folds`, `f3_tests` (mock kernel).

Along one arc alone, the faces at the two ends are `start(<region>)` and
`end(<region>)` (a pipe's `start` and `end`), as of every sweep. Designs
saved before each end had its own name call both pieces of the start,
`F3:start(<region>)#0` and `#1` (of the end where the profile lies at the
path's end). The faces carry those numbers too, as
`F3:was_start(<region>)#k` (`was_end`), and a reference by such a number
finds its face, edge or corner. It does so without a warning: MitCad gave
the face its new name, no sketch was changed. (A sketch edit that renames
another face of the edge or corner warns as it does everywhere.) Where a
sketch edit changed the profile's region and the sweep takes the new one
(`auto_fix`, or the profile picked again), the ends are named by the new
region, and the reference finds the
end that has its number by the likeness of the regions, as every renamed
face is found: with the warning of a sketch change, and `auto_fix` writes
the face's own name. Refer to the faces by `start` and `end`. Where the
start is several faces, their numbers begin after the former ones. Test:
`cli.sweep_former_end_names_after_edit`.

Where the path runs on beyond such an arc at its start or end, the face
at that end can have a number (`F3:end(<region>)#0`; `F3:end(<region>)`
finds it too). The other number is the arc's face at the joint, bare where
the profile's far side turns backwards: `F3:was_end(<region>)#1`
(`was_start` at the start), once a piece of the end, by whose name it is
still found, without a warning too. Tests:
`geometry.sweep_ends_past_bend_axis`, `cli.sweep_ends_past_bend_axis`,
`core/model/src/features/turned_ends.rs`.

#### A sweep's profile around a near pass

Where a path piece made from a 3D Equation Curve comes closer to itself
than the solid around it is wide, a solid sweep of sketch regions with the
`perpendicular` orientation is refused in words before the geometry
kernel is asked, as a pipe is ([A pipe's near
pass](#a-pipes-near-pass)), when every copy of its profile holds a circle
about the path, square to it. The profile's width around the path is the
diameter of the largest circle about the point where the path crosses the
profile's plane (the crossing the sweep starts at) inside the region it
lies in (its lines, circles and arcs exactly, ellipses in short chords),
times the cosine of the angle between the path and the plane's normal
there (the section square to the path is that much narrower). Twist,
guide surfaces, a frame or a fixed binormal only turn the profile about
the path and keep the circle; a widening taper or an end scale of 1 or
more only widen it. Words: `the path comes within 1 mm of itself, closer
than the profile's 1.999 mm width around the path, so the sweep would
pass through itself there; keep the parts of the curve further apart or
make the profile narrower around the path`; the places are the two
nearest points, the agents' detail names the curve and the points. A
`partial` extent counts only the swept part, from the crossing
`fraction` of the rest of the path on and `fraction2` back (on a closed
path of the whole length), with `flip` the path run the other way.

Not checked: a sweep whose path does not cross the profile's plane
inside a profile (the solid is not around the path), a profile with a
spline edge (its width is not measured), the `parallel` orientation (the
profile keeps its direction, not a circle square to the path), a guide
rail (it sizes the profile), a narrowing taper or an end scale below 1,
a body face as the profile, a surface sweep. A [loft](#loft) is not
checked: a rail lies on the loft's outside, not inside it, and between
the sections along a centre line the loft's own sections are blends whose
width about the line is not known before the geometry kernel builds
them; its self-crossing rail or centre line is refused.

Code: `core/model/src/features/sweep.rs` (`refuse_near_pass`,
`profile_width`, `edge_distance`), `core/model/src/features/path.rs`
(`near_pass`, `swept_part`, `SweptPart`, `plane_crossings`,
`piece_lengths`, `dense_line`). Tests:
`core/model-tests/features-curves/src/equation_curve_parts_3590_tests.rs`
(no kernel call for a refusal). The panels:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#the-near-pass-along-a-part-of-the-path-and-a-sweeps-profile-mitcad3590).

#### Guided sweeps along a helix

A sweep with `guide_surfaces` whose path is a helix (its points within
1e-4 mm of one) and whose guide surfaces turn with it (screw surfaces
about the helix's axis, as a thread's flank: their normal along the path
stays within 1e-3 rad of the frame the screw motion carries along) is the
profile moved by the screw motion: every frame the motion carries along
moves the profile alike. Where such a sweep passes over itself (a profile
taller than the pitch) it is built as the helix feature's overlapping
turns are: in pieces of at most a third of a turn along the exact helix,
each from the profile moved by the motion to the piece's start, with the
axis as the fixed binormal. The sides that straight edges along the axis
sweep are made exact cylinders, the same surface in every turn they
overlap, and the pieces are fused with a fuzzy value of 1e-5 mm (the caps
at the ends have their edges on the cylinders the next turn's sides lie
on). The faces of one surface stay apart, so that the turns' sides on one
cylinder do not become one face winding round the axis several times.
The result is the union of the turns exactly. A guided sweep that does
not pass over itself, or whose guide surfaces do not turn with the helix,
is swept along the path with the guide surfaces' normal.

Where the path crosses the profile's plane at several places (a helix
passing a thread's profile on either side of it, equally near), the
profile lies at the crossing nearest to its regions themselves, and of
crossings equally near at the first along the path (see `profiles`
above).

Code: `geometry/src/path_sweep.cpp` (`profile_on_path`, `path_helix`,
`screwed_sweep`, `guided_sweep`). Tests: `geometry/tests/test_sweeps.cpp`,
`test_guide_surfaces` (a rectangle taller than the pitch on a cylinder).

#### Surface sweeps

`"surface": true` makes walls without caps, new surface bodies: the
operation is `new_body` or `new_component` (`a surface sweep is a new
body or a new component`), without participants. The rules shared with
the surface extrusions, revolutions and lofts: [Surface
modelling](#surface-modelling).

```json
{"type": "sweep", "surface": true, "operation": "new_body",
 "curves": {"sketch": "F5", "curves": ["c1"]}, "path": {"sketch": "F6", "curves": ["c1"]}}
```

- `profiles`: the walls the regions' boundaries sweep, the solid sweep's
  faces without its caps, so every option of the solid sweep applies
  (partial paths, guide rails and surfaces) and the walls keep its names,
  `<feature>:side(<segment>)`.
- `curves`: sketch curves (of the profiles' sketch; `chain` adds the
  curves joined to them) in chains of curves that meet end to end, open
  or closed; each curve's wall is `<feature>:side(<curve>)` (`#k` pieces
  along the curves of the path). A sweep of curves takes the solid
  sweep's options too: extent, orientation, flip, guide rails, guide
  surfaces, twist, taper and end scale, but no `frame` ([Surface sweeps
  with sweep options](#surface-sweeps-with-sweep-options)), and a
  [fixed binormal](#a-fixed-binormal) (the curves keep their angle to it
  as a solid sweep's profile does: a level line stays level along a sloped
  path), which takes none of twist, taper, end scale, guide rail or guide
  surfaces; `Kernel::sweep_sheet`. With both, the profiles' walls are the
  first new body (`<feature>.b0`), the curves' walls the second.
  Curves of a replaced component that the replacement does not have are
  written `{"body", "edges"}`, the mark of [Replace
  Component](linked-designs.md#replace-component) (beside `profiles` they
  are marked as the profiles are); a body's other edges are
  refused (`a surface sweep's curves are a sketch's, not a body's edges`).
- `profile_curves` with `surface` sweep their loops and open chains, as
  `curves`, with the same options.
- A surface sweep of curves follows the frames of [Frames along paths
  that run straight at a point](#frames-along-paths-that-run-straight-at-a-point).
- A 3D sketch's curves are swept in its sketch plane; a conversion of the
  path's sketch into a 3D sketch refuses a surface sweep's curves, which
  grow from their sketch's plane.

#### Fixed curves of a surface sweep

`"fixed_curves": [...]` (the curves of a path's
[`fixed_curves`](core.md#paths)) with `"surface": true` sweeps curves that
no sketch can hold, lying in no plane, into walls without caps, as a
surface sweep's `curves`: their chains (open or closed) along the path,
faces `side(fixed<n>)` by the curves' places in the list. The sweep
starts where the path meets the plane through the first curve's start
square to the path at its start (to its exact tangent there, so curves
that start beside the start of a bent path, in that plane, are swept from
the path's start). Refused with `profiles`, `curves` or
`profile_face` (`fixed curves are a surface sweep's alone: no profiles,
sketch curves or body …`), a solid sweep, a join or cut, a twist, a
taper, guide rails, guide surfaces or a frame (`a surface sweep of fixed
curves takes no twist, taper, guide rail, guide …`). The FreeCAD
import's Part sweeps of a section in no plane are these.

### loft

```json
{"type": "loft", "sections": [
   {"type": "profile", "sketch": "F1", "region": "r{…}"},
   {"type": "face", "body": "F4.b0", "face": "F4:end(r{c1})"},
   {"type": "point", "point": "F7"},
   {"type": "point", "point": {"sketch": "F3", "point": "p5"}}],
 "start_condition": {"type": "free"}, "end_condition": {"type": "point_sharp"},
 "centerline": {"sketch": "F9", "curves": ["c1"]}, "rails": [],
 "closed": false, "ruled": false, "surface": false, "operation": "new_body"}
{"type": "loft", "surface": true, "operation": "new_body", "ruled": true, "sections": [
   {"type": "curves", "sketch": "F8", "curves": ["c1"]},
   {"type": "curves", "sketch": "F9", "curves": ["c1"]}]}
{"type": "loft", "surface": true, "operation": "new_body",
 "sections": [{"type": "feature_curve", "feature": "F7"},
              {"type": "feature_curve", "feature": "F8"}]}
{"type": "loft", "surface": true, "reverse_pairing": true, "operation": "new_body",
 "sections": [{"type": "edges", "body": "F2.b0", "edges": ["E{…}"]},
              {"type": "edges", "body": "F5.b0",
               "openings": [{"opening": {"faces": ["F5:side(c1)"]}, "at": [[10, 0, 5], [10, 5, 5]]}]}]}
```

A loft runs through two or more sections in order, smooth or ruled, open
or closed, along a centre line or through rails, with end conditions at
its first and last section and the operations of an extrusion. Its weights
are unitless. Code: `core/model/src/features/loft.rs` (`LoftDef`,
`LoftSectionDef`, `EndCondition`, `check`, `curve_loft`), the kernel's
inputs in `core/model-base/src/sweeps.rs`, the geometry in
`geometry/src/loft.cpp`, `loft_skin.cpp` (`skinned_loft`, `meet_rails`,
`boundary_neighbours`, `end_rows`), `loft_merge.cpp` (`opposed`,
`merge_tangent_edges`, `align_closed_sections`) and `surface_sweeps.cpp`
(`loft_sheet`). Examples: `tools/cli/tests/f3_*.json`.

#### Loft sections

`sections`: two or more, in order, each listed once (`section 2: it is
listed more than once`):

- `profile`: a sketch region (`link`: the occurrence it was picked at, for
  a sketch of another component).
- `profile_curves` (`{"type": "profile_curves", "entries": [...]}`): the
  area of one closed profile of sketch curves of one sketch or several, cut
  at their joins and assembled as `extrude`'s `profile_curves` are
  ([Curve portions and profiles across
  sketches](sketch-projections.md#curve-portions-and-profiles-across-sketches));
  two areas are refused (`a loft section of curves is one closed profile of
  them`); a section as a `profile` is, its holes too.
- `face`: a face of a body, its outer boundary.
- `point` (`{"type": "point", "point": …}`: the origin, a construction
  point, a vertex, a sketch point `{"sketch": "F3", "point": "p5"}` or a
  fixed point): only first or last (`section 2: a point can only be the
  first or the last section`), never in a `closed` loft (`section 1: a
  closed loft has no point sections`); not every section a point (`a loft
  needs a section that is not a point`).
- Curve sections, surface lofts only ([Surface lofts](#surface-lofts)):
  `curves` (sketch curves), `edges` (a chain of a body's edges, free edges
  too) and `feature_curve` (a curve feature's curve).

Sections of different numbers of edges are matched by the kernel. A face
with holes lofts its outer boundary: the loft is solid across its holes,
its `tangent` and `smooth` conditions follow the faces next to that
boundary, and the body keeps its face as it is. Two faces of one opening
each loft their openings through as well with `keep_opening` ([Keep
Opening: a loft of openings](#keep-opening-a-loft-of-openings)).

#### Hollow lofts and holes left out

A loft whose two `sections` are sketch profiles of one hole each (a ring:
two concentric circles, a square round a smaller square) is hollow: the
outside lofts through the outer outlines and the opening through the
holes, as a loft of those outlines alone would (smooth or `ruled`,
`tangent_edges` merged or kept), and the opening is cut out of the
outside, so the body is open at both ends. The outlines may lie at
different gaps at the two ends. Faces: `side(<segment>)` of the outer
outlines' segments and of the holes' (the opening's walls); the caps
`start(<region>)` and `end(<region>)` are the rings between each section's
outlines. Editing either outline in its sketch lofts its wall again. The
operations are those of any loft; the panel's Loft takes the ring regions
as they are picked. A hollow loft takes free ends only: no rails, no
centre line, not `closed`, not `surface`.

Where the sections' holes cannot make a hollow loft they are left out:
each sketch profile lofts its outer outline, solid across its holes, as a
face with holes lofts its outer boundary, and the feature computes with a
warning at each profile whose holes are left out (placed at its region),
naming its section:

- a ring paired with a filled profile, either way round (a mesh section
  with a stray inner loop gives such a ring): `section 1: the hole is not
  lofted: a hollow loft needs a hole in every section`, about the ring's
  section, as a solid and as a surface;
- a ring paired with a face or a point: `section 1: the hole is not
  lofted: a hollow loft needs a sketch profile with a hole in every
  section`;
- a profile of two or more holes: `section 1: the holes are not lofted: a
  hollow loft needs one hole in every section` (and `the hole is not
  lofted` for a ring beside it);
- two rings as a surface: `section 1: the hole is not lofted: a surface
  loft goes through the outer outlines`, and the same for section 2: the
  side surface through the outer outlines.

Drawing a hole in the filled profile, so that both are rings, makes the
hollow loft and the warning goes. The hollow loft's own limits are
refused as unsupported, naming the sections, all of which have a hole:
three or more rings (`sections 1, 2 and 3: unsupported: a hollow loft
through more than two sections`), a closed loft, a centre line or rails
(`sections 1 and 2: unsupported: a hollow loft that is closed, along a
center line or through rails`), end conditions (`sections 1 and 2:
unsupported: end conditions of a hollow loft`). The geometry kernel's
`loft` decides alike: regions of one hole each in a solid make the hollow
loft, any other regions with holes loft their outer loops. Where the
opening's wall would run through the outer wall between the sections (the
cut takes away less than the opening holds, by more than 1e-5 of the
outside's volume) the loft fails: `the loft's opening runs through its
outer wall between the sections`.

Tests: `core.model-tests.features-sweep` (`loft_hollow_tests.rs`, mock
kernel: two rings reach the kernel with the opening's side; either outline
edited lofts again; a ring with a filled profile either way round, solid
and surface, two rings as a surface and a profile of two holes reach the
kernel as outer outlines with their warnings and places; the refusals,
before the kernel is asked), `geometry.loft_hollow` (rings of circles and
of squares, merged and kept: one valid solid, the frustums' difference,
each cap a ring of both outlines of the area between them, the axis
outside all through; holes left out: the outer frustum, solid across the
axis, and as a surface its side's area; the refusals naming the sections),
`geometry.sweeps` (a square with a hole to a square without: the
frustum), `cli.f3_failures` (`tools/cli/tests/f3_failures.json`: the
preview and the feature for both rings, the volumes after each outline is
edited; a ring of circles with a filled circle, solid and surface, and a
ring of squares with a filled square: the outer outlines with the
warning).

#### Smooth, ruled and closed lofts

- `ruled`: straight between neighbouring sections; smooth otherwise (two
  sections are straight either way; three circles give the parabola
  through their radii).
- A smooth loft through three or more sections, without end conditions or
  rails, is a piecewise cubic Hermite surface (the form of the stored
  lofts, checked against the bodies of the reference models
  `diff_loft_closed_*`: 9503.318 mm3 open and 12880.53 closed for four
  circles of 10 mm 30 mm from the axis at quarter turns): every point of a
  section follows the curve through its matching points of the sections, a
  cubic piece between two sections whose tangent at a section is the
  derivative of the parabola through its neighbours (by the chord lengths
  between the sections' centres), the curve continuous in its tangent but
  not its curvature; at an end the first piece is the parabola that
  arrives with the inner tangent. The sections' edges are matched corner
  for corner (each section turned and reversed to lie as near as possible
  to the one before it).
- A section that is one whole circle or ellipse is lofted in the geometry
  kernel's exact form of it that is continuous in its first derivative
  (`Convert_RationalC1`): the side through such sections is continuous in
  its first derivative all round and periodic where it closes, so Offset
  Face works on it.
- Two sections, free, smooth or `ruled` (as the `.solidcraft` import makes
  every loft): a face runs straight across each pair of matched edges.
  Where both sections run on smoothly through a pair of matched vertices
  (a circle cut where a slot's arcs meet its straight sides; a rounded
  rectangle), the two faces beside the line between them are tangent all
  along it: each face's edges are eased (followed faster or slower towards
  an end, the edges themselves unchanged) so that on both sides of the
  line the two sections advance alike, and the faces joined so are pieces
  of one B-spline surface (periodic when they run round the whole
  section), within 1e-7 mm of the edges; so a Shell or a Thicken of the
  loft can offset them. Where a section has a corner the faces meet at an
  angle; lofts with no such line (a square to a circle, a circle to a
  circle) are the kernel's ruled lofts. The eased faces run straight
  between the two sections, so a ruled loft gets the same faces as a
  smooth one. Tests: `geometry.loft_circle_slot`,
  `cli.loft_circle_slot_reported`.
- `closed`: from the last section back to the first, without caps and
  without point sections; a smooth closed loft needs three or more
  sections (`a smooth closed loft needs three or more sections`). A smooth
  closed loft is tangent where it closes: the same curves, periodic, which
  needs sections of as many edges, starting at corresponding points. A
  closed loft takes no centre line or rails (`a closed loft has no center
  line or rails`) and no end conditions (`a closed loft has no end
  conditions`).

#### Tangent edges

`tangent_edges`: what the loft does with a section's edges that meet
tangentially (within the model's angular tolerance, 1e-6 rad):

- `merge` joins each run of them into one smooth edge before the loft, so
  that the side between such runs is one face. A new loft from the panel or
  MCP takes `merge` (MCP fills it in where an `add_feature` of a loft
  leaves it out; an `edit_feature` keeps what its definition says).
- `keep` (left out, also when saved) keeps every edge its own face.

A joined edge is the run's edges by arc length, a polynomial curve within
1e-8 mm of them whose first derivative is the same on both sides of every
join: a two-section loft is straight between its sections, its cross
tangent `(1 - v) C1' + v C2'`, so equal derivatives (not only one face)
keep the side tangent-continuous (G1) across the joins (a slot's line-arc
joins). A section smooth all round becomes one closed edge; such sections
start at corresponding points (each where the ray from its centre towards
the neighbouring section's start meets it, the start of the first section
with corners, else of the first section's first edge, fixed) and run the
same way round, so that the face does not twist and is tangent-continuous
across its seam too; when every section is one, they are lofted edge for
edge as they are. Edges that meet at a corner keep their edges there (a
rectangle to a circle: four side faces). It applies to every form of the
loft: two sections, three or more (the Hermite surfaces), end conditions
and rails (a `tangent` or `smooth` end follows the faces next to each of
the joined edges), `closed`, a `centerline`, and a surface loft's sections
of curves.

Which way round two sections that are each one smooth closed loop are
paired: Merge turns one section's plane into the next one's; each plane's
normal points the way between the two sections' centres where both
normals run clearly along it (the cosine of the angle at least 0.1), both
the same way along it, as OCCT's matching of sections' wires (Keep) turns
them; so two circles on perpendicular planes (an elbow) are not paired
mirrored. Sections side by side (normals square to the way between them)
compare the normals alone.

Tests: `geometry.loft_tangent_edges` (a circle R30 to a 160 x 40 slot 50 mm
above it: one side face, its normals equal within 1e-6 rad across the
slot's joins and the seam, with two and three sections and with a tangent
end; `keep`, four side faces; `perpendicular circles`: two circles of
radius 25 in two halves each on perpendicular planes, every way round and
in either order, one valid face through both whole circles whose lines
across run from 21.2 mm (the inner sides) to 91.9 mm (the outer ones),
Keep valid too, one face per pair of halves; `parallel circles`: the
cylinder between two coaxial circles, every line across 50 mm, each
circle either way round; `perpendicular circles with rails`: the same
circles with two quarter-circle rails round the corner, Merge and Keep, a
valid sheet through both circles and within 1e-3 mm of the rails),
`cli.f3_loft_tangent_edges` (a fillet on the merged face's rim through the
slot edited into a rectangle and back).

#### Centre line, frame and orientation

- `centerline`: a [path](core.md#paths); keeps the sections at right
  angles to it on the way (the part of it between the first and the last
  section). Not with rails (`a loft has a center line or rails, not
  both`).
- `frame` (only with a `centerline`: `a loft's frame turns its sections
  along a center line: it needs one`): how the sections turn along it
  instead, as a sweep's frame ([sweep](#sweep)): `{"type": "frenet"}`,
  `{"type": "auxiliary", "curve": <path>, "curvilinear": false}` (`auxiliary
  curve: …` when the curve is refused) or `{"type": "constant_binormal",
  "binormal": [x, y, z]}`; the pipe shell through the sections follows
  that frame, approximated within 1e-7 mm (the FreeCAD import's pipes
  through several sections in the Frenet, Auxiliary and Binormal modes).
- `orientation` (only with a `centerline` and without a `frame`: `a
  parallel loft moves its sections along a center line: it needs one`, `a
  parallel loft along a center line takes no frame`): `perpendicular`
  (default, left out) keeps the sections' angle to the centre line;
  `parallel` keeps their direction, as a sweep's parallel orientation:
  they only move along it (a pipe shell of a fixed frame, approximated
  within 1e-7 mm; the FreeCAD import's pipes through several sections in
  the Fixed mode).
- End conditions along a centre line are unsupported (`unsupported: end
  conditions of a loft along a center line`).
- `datum_links`: the sketches, 3D sketches and curve features of other
  components the `centerline`, the `rails` and the auxiliary curve run
  along, each with the occurrence it was picked at, as a sweep's; the
  sections of such a sketch lie where the link shows them too
  ([Paths on another
  component](linked-designs.md#paths-on-another-component)).

#### Loft end conditions

`start_condition`, `end_condition`: how the loft leaves its first section
and reaches its last one. End conditions need an open, smooth loft (`a
ruled loft has no end conditions or rails`). `free` (default) and
`point_sharp` (a point section's default) impose nothing. The others set
the takeoff: the derivative of the surface across the section, from the
section into the loft, its length given over the span to the next section
(the derivative by the parameter from 0 at one section to 1 at the other;
checked against the bodies stored in the reference models `loft_*`, kept
outside the repository in `MITCAD_F3D_MODELS`). Weights are greater than 0
and at most 10 (`the start condition's weight must be at most 10, got
12`); angles lie between -90° and 90°. Slots: `start_condition.angle`,
`start_condition.weight`, `end_condition.weight`, …

- `direction` (`angle`, `weight`; a sketch profile, a `profile_curves`
  section, or sketch curves lying in a plane: `the start condition
  direction needs curves that lie in a plane; give perpendicular with the
  face they lie on instead`): at `angle` from the profile's normal (the
  side of the next section), `weight` times the distance between the
  sections' centres long. The angle is measured along the loft: a positive
  angle leaves the first section outward (tilted out of the profile) and
  arrives at the last one moving outward, so the takeoff into the loft
  from the last section tilts inward (the stored lofts with the condition
  at the end section arrive outward). `fit`: `exact` (left out) or
  `quarters`, how the condition's fields run round a section that is one
  whole circle (below).
- `tangent` (`weight`; a face section, or a chain of a body's edges):
  at a face section, each face next to the section continued across its
  edge (G1), `weight` times the mean distance between the section's
  vertices and the matching ones of the next section long; a face section's
  `tangent` takes no `face` (`the start condition tangent takes a face only
  at a chain of a body's edges`). At an `edges` section (Tangent to Face):
  `{"type": "tangent", "weight": 1, "face": {"body": "F2.b0", "face":
  "F2:side(c2)"}}`: at every point of the section the takeoff lies in the
  face's tangent plane at right angles to the edge, pointing out of the
  face (the face continued across its edge, out of it), as long as the
  sections' corresponding vertices are apart, times `weight`. Without
  `face`, the face the edges all bound; where that is not one face it is
  refused as `perpendicular` is (`… give the one to continue tangentially
  as the start condition's face`). The chain must run along the face's
  boundary edges within 0.01 mm (`the start section does not run along the
  edges of the face it is to continue tangentially: pick a face beside the
  section's edges`). The surface holds the takeoff all along the section
  (its rows fitted until within 1e-7 of it, as `perpendicular`'s on a
  face), so its tangent plane is the face's within 1e-6 rad.
- `smooth` (`weight`; a face section): as `tangent`, also with that face's
  curvature across the edge (G2).
- `point_tangent` (`weight`; a point): a rounded tip; the surface leaves
  the point at right angles to the line to the next section's centre, each
  point of that section by `weight` times its distance from the line (a
  circle to a point is a paraboloid).
- `perpendicular` (`weight`, `face`; any section but a point;
  Perpendicular to Face in the panels): the surface leaves the section at
  right angles to a face the section lies on: at every point of the
  section the takeoff runs along the face's normal there, to the side of
  the next section (one side for the whole section, the one the
  corresponding points of the next section lie on). `face` (`{"body":
  "F2.b0", "face": "F2:side(c1)"}`, a face of a body or a surface body)
  names the face; left out, it is the face the section lies on: a face
  section's own face, a sketch profile's plane, the plane of curves of a
  planar sketch, the face of a sketch on a curved face. Curves of a 3D
  sketch need `face` (`the start condition perpendicular needs the face
  that the 3D sketch's curves lie on: give it as the condition's face`), so
  does a curve feature's curve (`the start condition perpendicular needs
  the face that the curve feature's curve lies on: give it as the
  condition's face`). At a chain of a body's edges, left out it is the
  face its edges all bound; edges that bound no one face, or that all lie
  between the same two faces (a single edge), need `face` (`the start
  section's edges lie between the same two faces: give the one to leave at
  right angles as the start condition's face`). On a plane without `face`
  it is `direction` at angle 0 (`weight` times the distance between the
  sections' centres); on a face `weight` times the mean distance between
  the section's vertices and the matching ones of the next section long, as
  `tangent`'s. The section must lie on the face within 0.01 mm (the
  import's geometric tolerance; else `the start section lies 0.5 mm off the
  face it is to leave at right angles`). The face's normals are fitted
  along each face of the loft in the section's own curve form, its knot
  spans halved until the fit is within 1e-7 of them everywhere, so that the
  surface meets the face at 90° within 1e-6 rad all along the section.
  Test: `geometry.loft_perpendicular` (a circle on a plane, a cylinder's
  rim on its wall, an open half circle on a cylinder, a skewed barrel's
  rim, a block's top with rails, a cylinder's rim with two rails sampled
  between them, chains of a box's and of a round wall's edges, open half
  circles with an upright rail at their ends leaving the first one's plane
  at right angles).

Which condition fits which section: `direction` a profile, a
`profile_curves` section or sketch curves; `tangent` a face or a chain of
edges; `smooth` a face; `point_sharp` and `point_tangent` a point;
`perpendicular` anything but a point; `free` any. Otherwise: `the start
condition direction does not fit a chain of a body's edges` at an `edges`
section, else `the start condition tangent does not fit a curves section`
(the section's kind: `profile`, `face`, `point`, `curves`, `edges`, `curve
feature`; `curve` for a point condition at a section that is not a
point: `the start condition point_tangent does not fit a curve section`).
A `perpendicular` end's `face` whose body or face is not there is refused
(`the start condition's face: …`).

At a section's corners the neighbouring faces leave along the line where
their takeoff planes meet.

With two sections and a condition at one end only, the free end follows a
rule too: every point reaches it with the derivative `2 c - (c·d) d` (`c`
the chord from the conditioned point to the matching one, `d` the
takeoff's direction), the end of the parabola that leaves along `d` by
`c·d`, so a direction or tangent of weight 1 straight across is that
parabola. Above weight `w` = 1 the part along `d` is `c·d - (w - 1) max(0,
c·d - r / w)`, `r` the mean distance between the sections' corresponding
vertices (one value for the whole section). That is `r / 2` at weight 2,
and below 0 for large weights, the curves then rising beyond the far
section and coming back to it. The stored bodies of the reference models
of weights 1.5, 2 and 3 straight across (`loft_direction_w15`, `_w2`,
`_w3`, `_squares_w2`) have exactly these curves; tilted takeoffs above
weight 1 follow the same rule, not checked against stored bodies. The
curves across are cubic; with `smooth` quintic, their second derivative at
the section that of the cubic along `d` and the neighbouring face's
curvature across, and at the far section the cubic's. With more sections
the free end follows the interpolation.

A `direction` end with `"fit": "quarters"` (the `.f3d` import sets it) at a
section that is one whole circle (a closed edge whose curve lies on a
circle within 1e-6 of its size, whatever its kind: with `"tangent_edges":
"merge"` a circle is one spline edge by arc length) takes its takeoff, and
with two sections, the other end free and the far section a whole circle
too, the far end's derivative, as the `.f3d` files' lofts store them:
cubic in the angle round the circle between each two of its quarter points
from its start (the cubic Hermite piece through the field's values there,
joined with one tangent). The takeoff has its own derivative by the angle
at the quarter points; the far end's derivative `2 c - (c·d) d` splits
into the chord `c`, with its own derivative there, and the rest, whose
derivative by the angle counts as the derivative over the quarter (not
times π/2). The loft between two circles is then not round: from a 40 mm
circle to a 20 mm one 30 mm above at weight 1, halfway up 17.5 mm from the
axis at the quarter points and 17.336 mm between them. The stored bodies
of the reference models (`loft_direction_0`, `_20`, `_w05`, `_w15`, `_w2`,
`_w3`, and `diff_loft_condition_end` with the condition at the small
circle) have these volumes within 1e-8, where the fields themselves are
0.3 to 1.6 % off. The fields are held within 1e-7 of their size all round
(the sections' knot spans halved as for a perpendicular end; else `the
loft's end conditions could not be held all along the section`). Other
sections, and `exact`, take the fields themselves, so that round sections
give a round loft.

End conditions with rails:

- `perpendicular`: the takeoff runs along the face's normal at every point
  of the section, and is as long as each rail's speed at its point (the
  derivative of the rail's point by the loft's parameter, which runs along
  the rail from section to section), the speeds between two rails shared
  out by the same smooth step as the rails' bends: so the loft leaves each
  rail's point as the rail does, the bends leave the section without a
  slope of their own, and the surface meets the face at 90° within 1e-6
  rad all along the section, on curved faces between the rails too.
  A side between two points the sections share, whose edges differ between
  them, turns with the rails about the line through the two points: its
  takeoff is as long as the rails' turn there times the distance from that
  line, of the point of the section and the one of the next section
  together, so it leaves at 90° too and slows to nothing at the points.
  `weight` then sets nothing. Every rail must leave the section along the
  face's normal, to the loft's side, within 5e-7 rad; else the loft is
  refused (`rail 1 leaves the start section 36.9 degrees off the face's
  normal; leaving the section at right angles to the face needs rails that
  leave it so`, the rail's point as the error's place).
- `tangent` (at a face section or a chain of edges): each rail is eased
  into the takeoff near that section, as the `.f3d` files' lofts store it.
  Over the first third of the span to the next section the loft follows
  the rail plus δ·s·t(1 − 3t)² (t the share of that span, s its length in
  the loft's parameter), δ the rail's velocity turned into the takeoff's
  direction at the rail's point, as long as the rail's speed, less the
  rail's velocity; from there on it follows the rail exactly. So the loft
  leaves the section along the faces next to it at the rails too, as fast
  as each rail leaves it, and meets the rail with its tangent (its
  curvature may jump there). At the rails `weight` sets nothing. Mirrored
  at a `tangent` last section (`geometry.loft_rail_tangent`).

#### Loft rails

`rails`: [paths](core.md#paths) the loft's surface passes through (not
with a centre line, not `closed`, not `ruled`; with a point section
unsupported: `unsupported: loft rails with a point section`).

- Each must meet every section (within 1e-4 mm, or 1e-6 of the sections'
  size) and run through them in order; beyond them it is ignored. A rail
  splits the sections' edges where it meets them (pieces `#k` of their
  faces).
- **Stretching.** The loft is bent onto the rails by stretching: each
  rail's bend is its distance from the loft without the rails, along the
  line where the rail meets the sections, and at each place along the loft
  the section is stretched between the two rails on either side of it. A
  point p between rails a and b (their points on the unbent loft there qa
  and qb, their bends d_a and d_b) moves by d_a + s (d_b - d_a), where s
  is how far p lies along the line from qa to qb, as a share of the way
  from qa to qb (0 on the plane through qa at right angles to that line,
  1 on the one through qb). This moves each rail's point onto its rail and
  is an affine map of the section: a straight run of a section through a
  rail, at right angles to the line between the rails, moves exactly as
  the rail does, and does not stand out beyond the rail. Two arcs bowed
  3 mm out on either side of a 20 mm cylinder (`loft_rails_circle_two`)
  give 0.24 % more volume than the stored body: each circle becomes an
  ellipse. With two rails one map stretches the whole section, so a closed
  section stays smooth along its rails; with three or more each part
  between neighbouring rails has its own (the faces are made tangent across the rails afterwards, below), and the side may turn along a
  rail whose neighbours lie in different directions from it. Not where
  the sections run on smoothly through the rail (closed splines through
  three or more sections, each meeting four rails): there closed sections
  through three or more sections are stretched by s^2 (3 - 2 s), or by its
  one-sided form where only one of the two rails is so, instead of s, so that next to the
  rail the section moves as the rail does on either side of it and the
  side stays smooth along the rail. Through such smooth rail lines (and
  other smooth vertex lines) the side faces are also tangent all along,
  between the sections too, where every section's pieces are curvature
  continuous inside (not, for example, a rounded rectangle's lines and
  arcs): each section's pieces are reparametrised so
  that the faces beside a line meet it with one tangent plane, and faces
  so joined are pieces of one surface (periodic where they run round the
  whole section). Their faces and names stay as before; Shell, Thicken
  and Offset Face meet no creases along such lines. A single rail
  moves every section with it (circles through one bent rail give the
  cylinder shifted along it). With end conditions too, the rails decide
  where they run.
- **Points the sections share.** Where all the sections meet at a point (a
  wingtip: an airfoil and a tip profile standing at right angles on the
  airfoil's trailing edge), the loft stays at that point: it counts as a
  rail that does not move, so with one rail too the loft is stretched
  between the rail and the shared point, and the rail's bend fades out
  towards it (towards the line through the shared points where there are
  several, as along a shared edge). A point's share of the way is measured
  on the sections and runs linearly from one to the next. The sections are matched at their
  shared points as at the rails (a corner of one that lies on the others,
  or the point where two sections touch between their corners), and an
  end condition's takeoff vanishes there. A side along an edge that all
  the sections share has no area: the loft has no such face, and its caps
  meet along that edge. Through three or more sections a point that only
  some neighbouring ones share holds the loft between those, and the loft
  goes on from the last of them as its rails do, with one tangent plane on
  either side of that section. A side along an edge that only two
  neighbouring sections share has no area between them and starts (or ends)
  at the second one. So the side faces are cut at the sections where a point
  or an edge starts or stops being shared, all round: each side is then in
  several pieces of one name, numbered `#0`, `#1` as split faces are, their
  common edges marked smooth where the pieces are tangent. Where the sections
  share two points but have different edges between them (a trailing edge
  curved on one profile and straight on the next), the side there has a face,
  which ends in the two points and runs through every inner section with one
  tangent plane, as the sides beside it do: there it goes on as the parabola
  through the three neighbouring sections does.
- **Tangent across rails.** Where every section runs on smoothly through
  a rail's point (a closed spline cut at its rails), the two faces on
  either side of the rail are tangent along it, between the sections too,
  within 1e-6 rad. Each face's tangent plane along the rail is turned into
  the mean of the two faces' by a correction that is nothing at both of
  the face's rails, has its slope across the face only at this rail, and
  is nothing at every section (and leaves an end condition's derivatives
  as they are), fitted along the loft in the face's own basis (finer where
  the fit misses). So the rails and the sections stay on the loft, and the
  edges along such rails are marked smooth. Where the sides are cut at a
  section (above) and only one of the two faces is held by a shared point
  on one side of the cut, that face keeps its tangent plane and the other
  one is turned into it, so that the pieces stay tangent across the cut
  too. Without it the faces met at
  creases between the sections wherever the rails cut the sections in
  different shares of their lengths or the neighbouring rails stretched
  the two faces differently (up to 24 degrees on a surface loft through
  three closed splines with four rails). A rail where a section turns a
  corner keeps the corner (`geometry/tests/test_loft_rails_tangent.cpp`).
- **Between sections.** A rail that is the outermost point of the loft's
  section without the bend stays the side's outermost line, between the
  sections too: through three or more sections the loft without the bend
  blends neighbouring sections. Each place between two neighbouring
  sections is a blend of those two alone, its weights never negative (one
  Bezier piece per span, cubic, quintic with a Smooth end; each section's
  derivatives along the loft zero at the inner sections, the end
  conditions' at the ends), so a rail at each section's outermost point
  stays outermost between them. The blend stays still at each inner
  section; the rails' bends carry the loft on through it, so the side runs
  on with one tangent there (the surface C1 along the loft, with a crease
  only where a rail turns a corner; where the side faces are made tangent
  along smooth vertex lines as above, C1 within the distance the rails'
  bends are fitted to, 1e-7 of the loft's size, so that the geometry
  kernel's offset takes the side).
- **Matching.** The result is the same whatever vertices the sections have
  between the rails. A section of one closed edge (a circle, a ring of
  tangent edges merged into one) starts at a rail: its seam is no vertex
  of the loft. The rails run through corresponding points of the sections
  whatever their edges (a circle to a circle cut by a chord, a circle to a
  rectangle with rails meeting its edges' middles): where the kernel's
  matching of the sections' edges keeps the rails at corresponding
  vertices, the loft keeps that matching; elsewhere every section runs the
  same way round the loft's axis from rail 1's point, and between each
  pair of neighbouring rails the sections' edges are cut by arc length
  until they have as many, each over the same share of the way from one
  rail to the next (one rail: all the way round). Either way, with rails
  each face relates the sections' points by the share of the way along
  their pieces of it (arc length), whatever the curves' own parameters, so
  mirrored sections and rails give a mirrored loft.
- **The bends piece by piece.** The bend towards each rail is fitted piece
  by piece between breaks: the sections, where the arc length along the
  rail (a cubic of the loft's parameter per span) changes its second
  derivative; the joints of a rail's edges between them (a chain of a
  spline and a line), where its curvature jumps or it turns a corner; and
  the knots inside a rail's spline edges and the loft's surfaces along it,
  where their third derivatives jump. Each piece is fitted with its own
  derivatives at its ends; the pieces join with one tangent, and with
  their second derivatives too, where every rail's bend allows it within
  1e-8 of the sections' size; where a rail's edges meet at an angle (above
  1e-6 rad) the side has a crease there, as the rail has.
- **Where a rail cannot be followed.** When a bend cannot be fitted within
  1e-7 of the sections' size, or the bent side misses a rail by more than
  1e-5 mm (or 1e-6 of the sections' size), the error names the rail by its
  place and says where along the loft, in words: `the loft could not be
  bent to follow the second rail about halfway from the first profile to
  the second profile` (`the rail` when there is one; `near the last
  profile`, `about a quarter of the way …`, `about three quarters of the
  way …`). Its detail gives agents the rail's number, how far along it in
  mm, the point and by how much it missed; the point is the error's place.
- Refused: a rail that misses a section (`rail 1 misses the first profile
  by 0.3 mm`, a surface loft's `rail 2 misses the second section by 0.5
  mm`: the sections named as the panel lists them; its nearest points on
  the rail and the section as the error's places and in its detail) or
  runs through them out of order; rails that meet a section in another
  order round it than the first.
- Rails along open sections (chains of curves or edges that do not close,
  in a surface loft): a rail meets an open section at one of its vertices,
  where one of its curves starts or where its last curve ends; the
  sections are split where a rail meets them inside a curve. Rail and
  section ends meet within the loft's tolerance (1e-4 mm or 1e-6 of the
  sections' size). OCCT's matching of open wires turns each section to
  start at its end nearer the previous section's start; each section whose
  rails meet it at the first section's vertices only when it runs the
  other way is turned round. When no way round makes every rail meet every
  section at the same vertex, the loft is refused: `the open sections
  could not be matched along their rails: each rail must meet every
  section at the same corner or end of it`. Each face is bent towards the
  rails on either side of it, as for a closed section, nothing going
  round; beyond the outermost rails, the two nearest rails' stretch
  carries on; with one rail, the whole section moves with it. End
  conditions along rails (Perpendicular to Face, Tangent) work as for
  closed sections.
- Closed curve sections with rails are split where the rails meet them and
  lofted by the kernel's `loft` with the chains as sections, the surface
  bent through the rails.

Tests: `geometry/tests/test_skin.cpp` (`test_loft_rails_four_sections`:
four sections, mirrored spline rails, Merge and Keep, its own mirror image
within 1e-6 mm, the rails on it and its outermost lines within 1e-4 mm;
`test_loft_rails_chained`:
rails of a spline and a line, smooth at the joint and with a corner,
together and each alone; `test_loft_rail_not_followed`: the error in
words), `geometry.loft_open_rails` (`geometry/tests/test_loft_open_rails.cpp`:
two lugs' facing edges with tangent blend curves as rails, the second edge
given either way round: one valid face, both rails on its boundary within
1e-4 mm, no normal flip on a 16 x 16 grid; a rail 0.5 mm off refused
naming rail 2 and the second section), `geometry.loft_rail_shared_edge`
(`geometry/tests/test_loft_rail_shared_edge.cpp`: a wingtip and other
sections turned about an edge or a point they share, one rail: closed,
clean in Check Geometry, the volumes worked out by hand),
`geometry.loft_rail_part_shared_edge`
(`geometry/tests/test_loft_rail_part_shared_edge.cpp`: three sections of which
only two neighbours share an edge, along one rail and two, the same checks,
the side faces tangent across the section where they are cut),
`geometry.loft_rail_held_side` (`geometry/tests/test_loft_rail_held_side.cpp`:
profiles that share two points with arcs of different depths, or a straight
edge, between them: one tangent plane through the inner section within 1e-5
rad, where the points are let go too), `geometry.loft_rail_held_perpendicular`
(`geometry/tests/test_loft_rail_held_perpendicular.cpp`: such profiles with
`perpendicular` ends: every side at right angles to the section within
1e-5 rad, the one between the two points too), the CLI tests
`cli.loft_rail_shared_edge_reported`
(`tools/cli/loft-rail-shared-edge-reported-test.py`: the reported wingtip
under `MITCAD_MITCAD_REPORTED`, skipped without it: clean in Check Geometry,
its profiles meeting along the edge they share, its volume and two sections
as worked out apart from the kernel), `cli.loft_rails_reported.<part>`
(`tools/cli/loft-rails-reported-test.py`: reported designs under
`MITCAD_MITCAD_REPORTED`, skipped without them), `core.lug_bridges.loft` (a
reported design: a surface loft
through two lugs' facing edges along two blend curves, one valid face,
start-cap corners joined to each other, a section the rails miss refused
naming both; skipped without the design under `MITCAD_MITCAD_REPORTED`),
`core/model-tests/features-sweep/src/loft_perpendicular_tests.rs` and
`core/model/src/spatial_consumers_tests.rs` (curve sections with a rail
reach the kernel's loft with it).

#### Surface lofts

`surface`: the loft as a surface, a sheet body of the side faces only (no
caps; `isSolid` false in `.f3d` designs). A new body or a new component
(`a surface loft is a new body or a new component`), never joined or cut;
a sheet has no volume. A surface loft of profiles and faces is the loft's
own `surface`, with its rails or centre line. The `.solidcraft` import
brings SurfaceLoft in as this.

Curve sections loft a surface only (`only a surface loft has sections of
curves`); beside them only other curve sections, and points first or last
(`a loft of curve sections has only curve sections, and points first or
last`); no `centerline` (`a loft of curve sections has no center line`);
rails and end conditions are taken.

- `curves` (`{"type": "curves", "sketch": "F1", "curves": ["c1", "c2"]}`,
  `chain` adds the curves joined to them end to end): one chain of a
  sketch's curves, open or closed; a planar sketch's, or a 3D sketch's
  anywhere in space. A 3D sketch's closed loops in its sketch plane are
  profile sections, and its curves in any plane are rails or a centre line
  in the typed path form ([sketch-3d.md](sketch-3d.md)).
- `edges` (`{"type": "edges", "body": "F2.b0", "edges": ["E{…}", "E{…}"]}`):
  a loose chain of a body's or surface body's edges, named edges (each must
  name one edge) joined end to end, open or closed, in any order as a
  path's ([Paths](core.md#paths)); they need not be a whole face's boundary
  (three of a box's top edges, an edge round a cylinder's top and one down
  its side). Its curves are the edges' own; the faces they make are
  `side(<edge name>)`; it mixes with sketch-curve sections. Free edges of
  a surface body, which have no names, join the chain as `openings`,
  picked as the surface features pick them ([Free edges](#free-edges): an
  opening, the faces they bound, points that pick single edges), with
  `edges` or without (the last example above). The kernel gives their
  curves (`Kernel::opening_curves`); each is named after the face it
  bounds, so the loft's faces from them are `side(<face>)` (`#k` where
  several), and `perpendicular` without a `face` leaves the face they
  bound (with named edges, the face they all bound). Refused in words: an
  opening the body does not have (`body F5.b0 (from Extrude2) has no
  opening along the faces …`), openings that pick no free edges (`the
  section's openings pick no free edges of body F5.b0`), a free edge of a
  face without a name. The Surface Loft panel's Sections input takes such
  chains as picks: an edge, a free edge or an opening that meets the chain
  of edges picked just before it, of the same body, joins that section
  (app/COMMANDS.md, Surface Loft). At an `edges` section `direction` and
  `smooth` do not fit; `perpendicular` and `tangent` take the face as
  above.
- `feature_curve` (`{"type": "feature_curve", "feature": "F7"}`): the curve
  of a curve feature (a Curve on Face, an Intersection Curve, a Helix
  Curve, any feature that makes a curve, `FeatureDef::makes_curve`), read
  on every recompute ([Curves of a curve
  feature](#curves-of-a-curve-feature)): its pieces one chain, without a
  plane of its own (as a chain of edges). It goes with other curve
  sections, chains of edges, points first or last, rails and end
  conditions. A Direction end does not fit it; a Perpendicular end needs
  its `face`. A feature that makes no curve is refused (`the picked
  feature makes no curve: pick sketch curves or a curve feature's curve`);
  one that has no curve when the loft is made fails it (`the picked curve
  feature has no curve: it was suppressed, removed or failed`).
- A `point` section first or last (a vertex, a sketch point, a
  construction point, the origin): such a loft is built by `Kernel::loft`
  with `LoftSection::Point` beside `LoftSection::Chain` sections, never by
  `loft_sheet`, so open and closed chains both go to the point; `ruled`
  gives straight lines from the section to the point, and the point's end
  takes `point_sharp` and `point_tangent` as a loft of profiles does
  (`geometry/src/loft.cpp` reads the chains' openness from the first
  section that is not a point).

How a loft of curve sections is built:

- Without end conditions, rails, points or `reverse_pairing`, every section
  a chain, all open or all closed (`surface loft: the sections must be all
  open or all closed`), through which the surface runs in order, ruled or
  smooth, `closed` back to the first (`Kernel::loft_sheet`).
- With end conditions (`direction` at curves in a plane, `perpendicular`,
  `tangent` at a chain of edges) the chains, open or closed, go to
  `Kernel::loft` as `LoftSection::Chain` sections with their sketch's plane
  and are lofted by MitCad's own surface interpolation as sections of the
  loft (an open chain has no corner at its ends).
- Its faces are `<feature>:side(<curve>)` after the first section's curves
  either way (`side(<edge name>)`, `side(<face>)` for edges and free
  edges).
- Closed sections that lie on planes, each with the same number of edges,
  some at an angle to the section before, are matched edge for edge by
  MitCad itself when Tangent Edges is Keep (and under Merge when not every
  section became one smooth loop): each section after the first runs the
  same way round as the one before about their planes' normals, both
  turned the same way along the way between the two sections' centres (as
  Merge turns smooth sections), and starts at the vertex from which,
  turned into the plane before with its centre on that one's, its vertices
  and edges lie nearest to that one's. The first section's wire is not
  changed, so the faces keep their names. Sections whose planes are all
  parallel are matched by OCCT.
- Open sections without rails are matched as OCCT matches open wires
  (`BRepFill_CompatibleWires`, its `SearchOrigin`): each later section
  starts at the end its rule pairs with the previous section's start. For
  straight sections that is the pairing whose two distances add up to
  less; for others the one whose chords point within 90 degrees of each
  other. Two lugs' facing edges a quarter turn apart differ by a few
  hundredths of a millimetre between the two ways, so the matching can
  pair them the way the design did not mean, a surface turned the other
  way round.
- `reverse_pairing` (Reverse Edge Pairing, default false, left out): the
  open sections are matched as above, then every section after the first
  that is not a point is turned round (its curves in reverse order, each
  reversed), so the first two meet at their other ends and each later one
  keeps its pairing with the one before. Such a loft is built by MitCad's
  own surface interpolation, as one with end conditions (between two
  sections the ruled surface OCCT would give). With rails nothing changes:
  the rails' matching stays as it is. Refused in words: a loft with no
  section of curves or edges (`reverse edge pairing turns sections of
  curves or edges round, and the loft has none`), a `closed` loft (`a
  closed loft has no reverse edge pairing`), a `ruled` one through more
  than two sections (`a ruled loft through more than two sections has no
  reverse edge pairing`), and closed sections (`Reverse Edge Pairing turns
  open sections round, and the sections are closed`).

Tests: `core/model-tests/features-sweep/src/loft_point_4290_tests.rs`, the
kernel's `geometry.loft_point_chains`, `geometry.loft_edge_pairing` (the
two lugs paired both ways with Perpendicular to Face at both ends; two
blocks' tops and a post's round wall continued tangentially),
`core/model-tests/features-sweep/src/loft_pairing_4438_tests.rs`,
`app.unit` (`blend_sides.cpp`: the end choices at a chain of edges),
`core/model-tests/features-surface/src/curve_feature_sheets_5021_tests.rs`
(a Curve on Face, an Intersection Curve and a Helix Curve lofted).

#### Loft errors

Besides those above: a loft of fewer than two sections (`a loft needs two
or more sections`); a condition that does not fit its section; a
`perpendicular` end's `face` whose body or face is not there; end
conditions of a closed loft; end conditions or rails of a ruled one; a
centre line and rails; a closed loft with a centre line or rails; a frame
or a parallel orientation without a centre line; a rail that misses a
section or runs through them out of order; rails that meet a section in
another order round it than the first. Unsupported (`unsupported: …`):
end conditions with a centre line, rails with a point section, the hollow
loft's limits. A mesh body is refused as a participant and a face of it as
a section ([Mesh bodies in surface
operations](import-export.md#mesh-bodies-in-surface-operations)).

#### Loft faces

`side(<key>)` from the edges of the first section that is not a point,
keyed by segment for a region and by edge name for a face
(`F7:side(E{…})`), `#k` pieces between sections of a ruled loft;
`start(<key>)` and `end(<key>)` at the first and last sections, keyed by
the region or the face name (`F7:start(F4:end(r{c1}))`). With
`tangent_edges` `merge` a joined run's face is `side(<key>)` of the run's
first edge (the key that edge's face has under `keep`; a section smooth
all round has no first edge, so its edge whose key sorts first, wherever
the sketch's loop starts: `side(c1[c4,c2])` for a slot of c1 to c4), so a
slot's side is one face named after one of its segments, and a reference
to it still finds a face when the slot is edited into a rectangle (each
segment its own face then) and back; under `keep` every edge names its own
face.

#### Lofts in imports

With end conditions or rails the loft is MitCad's own surface
interpolation (the sections matched edge for edge, each face's rows of
poles interpolated with the ends' derivatives); without them the kernel's
through-sections. The importer accepts these lofts within 0.5 % of the
file's history, with a warning beyond 0.1 %: the stored bodies build round
sections from polynomial approximations of their circles. Lofts of
circles with a direction condition come in with `"fit": "quarters"`, which
gives the stored surfaces between them, not round, and keep it when
edited in the Loft or Surface Loft panel. With a rail and an end condition
together the stored surface follows the rail eased into the condition as
the loft does, but with one rail it moves the rest of a section whose
size changes by a rule of its own, not with the rail (a block's top to a
square half its size through one arc rail: the stored loft about 10 %
smaller than the replay), and such a loft falls back.

### pipe

```json
{"type": "pipe", "path": {"sketch": "F1", "curves": ["c1"], "chain": true},
 "section": "circular", "size": 8, "thickness": 1,
 "extent": {"type": "partial", "fraction": 0.75}, "operation": "new_body"}
```

A section swept along a [path](core.md#paths) (a 3D sketch's curves in the
typed path form: [Pipe and Sweep along 3D sketch
curves](sketch-3d.md#3d-sketch-curves-as-paths)).
`operation` and `participants` as for extrude; mesh bodies are refused as
participants ([Mesh bodies in surface
operations](import-export.md#mesh-bodies-in-surface-operations)).

- `section`: `circular` (default), `square` or `triangular`
  (equilateral); `size` is the circle's diameter, the square's side or
  the triangle's height (the volumes of the `.f3d` variant models). The
  section is at right angles to the path at its start; a square's sides
  follow the path's plane, a triangle's corner points along the plane's
  normal (along the normal of a straight path) and the path runs through
  the middle of the triangle's height.
- Round a whole closed path in no plane (a crown, a wavy ring; smooth
  where its curves meet and where it closes) a square or a triangle keeps
  its angle to the axis the path winds round (the direction of the loop's
  vector area): a pair of sides, or the side under the triangle's corner,
  stays along the level normal axis × tangent, the corner points along
  the axis made square to the path, and every section is still at right
  angles to the path. The geometry sweeps it with that axis as a fixed
  binormal (a pipe shell on the path's own support surface, as a sweep's
  [fixed binormal](#a-fixed-binormal) is swept), so the section comes back
  to itself where the path closes and its sides meet the start's there,
  hollow or not. Only where the path's tangent keeps at least about 11.5
  degrees (a sine of 0.2) from that axis all round; otherwise, as along a
  loop that winds round no axis (a figure of eight), the section follows
  the corrected Frenet frame as along an open path, which can come back
  turned about the path where it closes. A circle about the path closes
  along any frame: where the corrected Frenet frame's sweep is unsound, a
  circular pipe is swept with the Frenet frame (a path in one piece) or
  with frames square to that axis (in several), the fit of its surfaces
  checked. A [sweep](#sweep) of circles about such a path, smooth all
  round, does the same from the path's start (`closing_circles`,
  `circles_at_start` in `geometry/src/path_sweep.cpp`). The warning that
  the path bends tighter than the pipe reaches takes a square's corner
  circle (half its diagonal) on a path in no plane, whichever way the
  square turns; round such a crown a 3 mm square whose sides keep inside
  the crests' bends is built whole and still warned of. Tests: `tools/cli/tests/sketch3d_pipe.json`,
  `cli.pipe_closed_square_reported` (a reported design under
  `MITCAD_MITCAD_REPORTED`; skipped only where the reported designs are
  not there).
- `thickness`: makes it hollow, the wall inside the section (`isHollow`
  and `sectionThickness` in `.f3d` designs); less than the radius of the
  circle inside the section (half the side, a third of the height).
- `extent`: as for a [sweep](#sweep) from the path's start; `fraction2`
  only on a closed path (the part before the start).
- `datum_links`: the sketch, 3D sketch or curve feature of another
  component the path runs along, with the occurrence it was picked at,
  `{"F12": {"source": "O1"}}`, as a sweep's ([Paths on another
  component](linked-designs.md#paths-on-another-component)).
- `corners`: the joints at the path's sharp corners (where its curves
  meet at an angle), `mitered` (default; left out, also when saved) or
  `rounded`. Mitered, the sides run on until they meet in the corner's
  bisecting plane; rounded, both legs end square at the corner and the
  section turned about it (about the line through the corner at right
  angles to both legs) fills its outside: a circle sweeps a piece of a
  ball there, a square a piece of a cylinder. Where the kind asked for
  cannot be built (a slight kink, whose mitre is a sliver), the other kind
  is tried, then the section turned through the corner. One kind for
  every corner: a bend of a radius, a bevel or a different joint at one
  corner is a fillet or a chamfer at that corner of the path's sketch.
  Test: `geometry.pipe_corners`, `pipe_corners_tests` (mock kernel),
  `tools/cli/tests/f3_pipe_coil.json`.
- Along a path that runs straight at a point: [Frames along paths that
  run straight at a point](#frames-along-paths-that-run-straight-at-a-point).
- A pipe's preview adds `sweep_path` as a sweep's ([sweep](#sweep)), the
  section at the start of an open path, with `corners`: how many sharp
  corners the path has (left out when none; a closed path's joint of its
  last curve to its first counts). The Pipe panel shows Corners only for
  such a path.

Faces: `side<i>` for the section's edges (`side0` for a circle; the
square's and the triangle's sides in turn), `inner<i>` inside a hollow
pipe, `start` and `end` as for a sweep.

#### Pipe tight bends

A pipe folds through itself where its path bends with a smaller radius
than the section reaches from the path (half the circle's diameter; along
a path in one plane half the square's side or half the triangle's side,
along any other path the radius of the circle round the section), and
where a straight piece of the path is too short for the mitres at its
ends. A mitered corner that turns by θ cuts the side leaning towards its
other leg back by `reach tan(θ/2)`; the piece needs `reach` times the
length of the difference of its two corners' leans (each the other leg's
direction across the piece, `tan(θ/2)` long): `2 reach tan(θ/2)` between
two corners turning the same way (a chamfer), nothing in a jog, and
`reach tan(θ/2)` with a corner at one end only. The model works out the
smallest radius of each curve (an arc's radius, an ellipse's at its
flattest point, a helix's, a spline's sampled inside its knot spans) and
the length each straight piece needs, and warns for each such curve with
the place and the numbers: `the path bends with radius 3 mm at a curve of
Sketch1; the pipe needs at least 5 mm`, `a curve of Sketch1 is 2.828 mm
long; the pipe's mitered corners need at least 4.142 mm there`. When the
geometry then refuses the pipe, its error ends with these messages and with
the size to stay below, `; make Section Size smaller than 6 mm`: the largest
`size` that clears every bend and mitered piece, the path's distance from
itself and a helix's turns (`Room::largest` in `features/pipe.rs`; the near
pass and the helix's turns name the same size). A circular pipe along [free
edges](#free-edges-as-paths) that reaches past the center of a bend and was
not built in pieces is refused the same way, `the pipe could not be built: the
path bends with …`, though the geometry gave a solid: it passes through
itself. Along other paths it stays, with its warning. Where
the geometry builds such a pipe in pieces (below), each becomes a note
instead: `the path bends with radius 3 mm at a curve of Sketch1, tighter
than the 5 mm the pipe reaches; the pipe was built in pieces there,
joined into one solid`, `a curve of Sketch1 is 2.828 mm long, shorter
than the 4.142 mm the pipe's mitered corners need; the pipe was built in
pieces there, joined into one solid`. Rounded corners have no mitres, so
only bends are checked for them; a pipe along part of its path (`extent`
partial) is not checked. Test: `pipe_tight_bends_tests` (mock kernel),
the unit tests in `features/pipe.rs`.

#### Pipes that pass through themselves

The geometry builds a pipe (and a [sweep](#a-profile-that-passes-through-itself))
whose section passes through itself in pieces, each a sound solid, and
fuses them with the kernel's boolean union, so the material they share
counts once, as a tube bent that tightly holds it.

- Where it cuts: at both ends of each circular arc the section reaches
  past the centre of, at the corners of each straight piece too short for
  its mitres, and, where the path comes back within twice the section's
  reach of itself (points farther apart along it than four reaches) and
  the pipe in one piece has faces crossing each other (OCCT's checker),
  between those places so that no piece comes back on itself, never
  closer to a mitered corner than its mitre cuts back; where those pieces
  make no sound solid, at every corner of the path as well. Where two points of
  the path, each at least two reaches from its ends, lie closer than the
  circle inside the section about the path is wide, the faces cross for
  certain, and neither the pipe in one piece nor the checker is run. The
  distance is the least one of the path's stretches, so sides that lean a
  few micrometres into each other are found too. Stretches
  exactly as far apart as the section is wide only touch: the pipe is built
  in one piece, as elsewhere. So is, without the checker, a sweep along a helix
  alone whose profile lies in a plane through the axis, on one side of it, and
  is lower along the axis than the pitch, or a circle as high as it: its turns
  are clear of each other or touch along a line.
- The pieces: a straight or smooth piece is swept as a pipe in one piece;
  an arc the section reaches past the centre of is the section cut along
  the arc's axis, each side turned about the axis by the arc's angle (the
  side beyond the axis turns round the other way, behind it); at a corner
  cut, a mitered joint is the corner's mitre beyond the two pieces' square
  ends (the section swept mitered along the two directions a little way
  on, within the wedge between the planes square to them at the corner),
  a rounded one the section turned about the corner. A curved piece
  between two mitered corners is cut at both corners where some point of
  the section runs along it less far than the mitres cut into it, and
  swept on its own with square ends. A hollow pipe's pieces are hollow,
  so the wall of one fills the bore of another where they overlap. The
  pieces' faces keep the pipe's names (`side<i>`, `inner<i>`, the caps at
  the path's ends; split faces numbered `#k`).
- The solid carries the information `the swept profile passes through
  itself along the path; it was built in pieces joined into one solid`
  (`Kernel::infos`, `sweeps::FOLDS_RESOLVED`); the pipe then turns the
  tight-bend warnings into notes, or shows that information when it has
  none.
- Only where the frames along the path are known exactly: a path in one
  plane (the section keeps its angle to the plane's normal), a lone
  helix, and a path in no plane made of lines and circular arcs, along
  which the section keeps its frame on a line, turns about an arc's axis
  along the arc and turns at a corner by the least rotation that takes
  the arriving direction to the leaving one (as OCCT's corrected Frenet
  frame does); for a circular section about the path (a circular pipe,
  hollow or not) the frame does not matter, so any path.
- A tight bend of another curve in a path in one plane (an ellipse, a
  spline), under a circular section (hollow or not), whose bend is
  tightest at one point inside the curve and less tight than the
  section's reach at its ends, is built from its boundary: the points
  within the section's radius of the path, the tube its rim sweeps up to
  the crease where that tube meets itself (the points as far from a point
  of the curve before the tightest point as from one after it, at the
  rim's reach), each side of the tightest point and of the path's plane
  its own face, sewn with the tubes along the rest of the path and closed
  by the end caps; a hollow pipe's bore, whose radius must be below the
  tightest bend's (else it is not built so), is its own tube inside, the
  caps rings. No boolean is needed. The surface through the centres of
  the bend lies inside such a solid: each point is held by the section at
  the point of the path nearest to it. Only where the path joins smoothly
  everywhere, nothing else folds and the path does not come back near
  itself.
- Along a path in no plane under a circular section (a tight bend of a
  helix between straight legs) the solid is built the same way from the
  whole tube less the slot round the inside of the bend where the tube
  meets itself: the slot's edge, the crease, runs through the points as
  far from two points of the path as the rim reaches, traced to its
  corners, where the other point comes to the station itself (solved
  exactly at the path's joints, where the bend jumps), and on from the
  other point back again; the tube's faces are split at the slot's ends,
  at the joints, at its corners and where the other point crosses a
  joint.
- Not built in pieces: a tight bend of other curves (a curve in no plane
  whose crease has a corner inside it, a curve that bends tightest at
  more than one point or at its end), and a corner that turns back more
  than 179°. Along such a curve the centre of the bend moves across the
  section, so no cut of the section keeps each side from folding; along a
  helix the line through it stays put only where the frames follow the
  helix's screw motion, and the surface that line sweeps touches the
  section's plane at both ends of the piece, an edge as thin as a knife
  that the kernel's union of the sides does not build reliably. The pipe
  in one piece stays, with the warnings, where it builds; where it does
  not, the pipe is refused: at a bend whose center the section reaches in
  the words of [A profile that reaches the center of a
  bend](#a-profile-that-reaches-the-center-of-a-bend), else with `the pipe
  passes through itself along its path and could not be built in pieces
  there`, its place the point where it folds, or (a corner turning back) with `the pipe's path turns right
  back at a corner, where no mitered corner can be built`, its place the
  corner.
- A piece whose corner is built neither mitred nor rounded is not joined
  with the others (its section is not carried through the corner leaning,
  which would make the piece too thin): the pipe in one piece is taken
  then, where it builds. A union of the pieces that holds less than its largest piece
  or more than all of them is not taken. Where a pipe without such folds fails in
  one piece, it is built in pieces at its corners the same way.
- With `MITCAD_TRACE_PIPE_FOLDS` set, the geometry prints the time of
  each stage of a pipe or sweep that may pass through itself on standard
  error (`pipe folds: <stage>: <ms> ms`).

Test: `geometry.pipe_folds` (each result a valid solid without crossing
faces whose volume is checked against the union of its pieces built from
OCCT's primitives, or against the sampled volume of the points within
reach of the path, as a pipe and as a sweep; a corner that turns back
refused), `pipe_tight_bends_tests` and `f3_tests` (mock kernel: the
notes).

#### A pipe along a helix whose turns overlap

Along a helix (a fixed helix, a Helix Curve) whose turns lie closer to
each other than the circle inside the section is wide (the circle's
diameter, the square's side, two thirds of the triangle's height), the
pipe's turns would pass through each other (a ribbed sleeve round the
axis rather than a pipe along the helix, a hollow one's bore filled by
the next turn's wall; the shape a [coil](#coil) refuses for the same
reason). The model refuses such a pipe at once, before the geometry: `the
helix's turns lie 4.984 mm apart, so a section of 8 mm makes the pipe's
turns pass through each other; make Section Size smaller than 4.984 mm or
the helix's pitch larger` (four turns of radius 10 rising 5 a turn). How
close the turns lie is the least distance between points of the helix
half a turn to a turn and a half apart along it (`5 cos α` there, α the
helix's angle); its places are those two points, in the middle of the
part swept, their coordinates in the `detail` only. A lone helix is
checked as far as the pipe runs along it (`extent`), a helix among other
curves along the whole path only; a square's or a triangle's corners that
may pass between the turns, turned away from them, are not refused.
Test: the unit tests in `features/pipe.rs`, `pipe_helix_turns_tests`
(mock kernel), `tools/cli/tests/pipe_helix_turns.json`
(`cli.pipe_helix_turns`).

#### A pipe's near pass

A path piece made from a 3D Equation Curve (the curve, a Move of it or a
linked projection of either, `path::equation_sources`) that comes closer
to itself than the pipe's section is wide (the diameter of the circle
inside the section) is refused in words before the geometry kernel is
asked: `the path comes within … mm of
itself, closer than the pipe's section of … mm is wide, so the pipe would
pass through itself there; make Section Size smaller than … mm or keep the
parts of the curve further apart` (the two nearest points the places, the
detail naming the curve; [the 3D Equation
Curve](sketch-3d.md#an-equation-curve-through-a-move-or-a-projection-and-a-pipes-near-pass)).
With a `partial` extent only the part the pipe covers counts: from the
section at the path's start `fraction` of the length on and, on a closed
path, `fraction2` back across the start, as the geometry kernel cuts it
(`path::swept_part`, the kernel's `swept_range`). A pass that lies beyond
the part, or that has one side beyond it, is no pipe's and does not
refuse it. Within the part the check is the whole path's (the curve
between the two sides is the part's own: the part is open unless it runs
once round a closed path), only certain passes counting: the part is
shortened by the curve's tolerance at each end, as its ends are measured
along the spline's polyline. Code: `core/model/src/features/pipe.rs`
(`refuse_near_pass` with the swept part),
`core/model/src/features/equation_curve.rs` (`spline_near_pass_in`).
Tests: the unit tests
`a_part_of_a_spline_counts_only_the_near_passes_inside_it` and
`the_swept_part_and_the_plane_crossings_are_the_kernels`,
`core/model-tests/features-curves/src/equation_curve_parts_3590_tests.rs`.

### coil

```json
{"type": "coil", "plane": "xy", "center": [0, 0], "diameter": 40,
 "helix": {"type": "revolutions_and_pitch", "revolutions": 3, "pitch": 10},
 "angle": 0, "clockwise": false, "section": "circular",
 "section_position": "on_center", "section_size": 4, "operation": "new_body"}
```

- `plane`: an origin plane, a construction plane or a planar face;
  `center` in its coordinates. The axis is the plane's normal; the coil
  starts on the plane on the side the plane's x axis points to and turns
  counter-clockwise about the normal (a right-handed helix) unless
  `clockwise` (`isClockwise` false in `.f3d` designs).
- `helix`: `revolutions_and_height`, `revolutions_and_pitch`,
  `height_and_pitch`, or `spiral` (`revolutions`, `pitch`: flat, growing
  `pitch` in radius per turn). Height and pitch are measured at the
  section's centre.
- `angle`: a cone, positive widening as it rises (not for a spiral).
- `section`: `circular`, `square`, `triangular_external` (a corner
  pointing out) or `triangular_internal`; `section_size` the diameter of
  the circle, the side of the square or the height of the triangle (its
  radial extent). `section_position`: `inside`, `on_center` (default) or
  `outside` the diameter: the section's radial extent touches the
  diameter from inside, is centred on it, or touches it from outside. The
  section lies in the plane through the axis and moves by a screw motion
  (the helix's; the volumes of the `.f3d` variant models), so the volume
  is the section's area times the path of its centroid.
- `start` and `end` (optional), each `{"transition_angle": a,
  "flat_angle": b}` as a [helix's](#helix-flat-ends): over the flat part
  the section turns without rising (the start's on the plane), over the
  transition the pitch changes linearly between zero at the outer end
  and the full pitch. Each angle is zero or more; a flat part is less
  than a full turn (a longer one would lie on itself); a spiral has none
  (an error). They come in addition to the turns of `helix`, which are
  those at the full pitch: `revolutions_and_height`'s and
  `height_and_pitch`'s `height` is the rise of those turns, and the coil
  rises `pitch * (t1 + t2) / (4 pi)` more (`t1`, `t2` the transitions in
  radians; flat parts add none). A cone's growth follows the rise
  (`tan(angle)` per unit of rise), so the flat parts keep their radius;
  the check of a section that a narrowing cone takes into the axis uses
  the whole rise. End turns that come closer to the turn beside them than
  the section's height along the axis are swept in pieces of at most a
  third of a turn and fused, as a helix's. The Coil panel leaves an end
  out when both its angles are plain zeros.
- `start_setback` and `end_setback` (optional): how far the coil is cut back
  from each of its original ends, with their flat parts and transitions, one of
  `{"angle": a}` (the angle turned), `{"arc_length": l}` (along the way of the
  section's centre), `{"fraction": f}` (of that way's whole length, 0 to 1) or
  `{"axial_distance": d}` (along the axis; not for a spiral, which does not
  rise). The turns between stay where they are, with their pitch and diameter.
  Each is zero or more; setbacks that leave nothing of the coil are an error.
- `operation` and `participants` as for extrude; mesh bodies are refused
  as participants ([Mesh bodies in surface
  operations](import-export.md#mesh-bodies-in-surface-operations)).

A circular section may be as large as the pitch (within 1e-6 mm): a closed
winding, whose turns touch along a line and stay one valid solid. Any other
section, and a coil with flat ends, must be smaller than the pitch.
Coils whose turns would overlap, or whose section reaches the axis, fail.
Faces: `side<i>`, `start`, `end`. The sides that a section's straight
edges along the axis sweep (a square's inner and outer sides, a
triangle's flat side) are exact cylinders about the axis when the coil
does not grow (no angle, not a spiral). Over a turn or more each side of
such a coil without flat ends is split every third of a turn into pieces
on that one cylinder, `side<i>#k`, as a helix's; a cut or join with the
coil merges the pieces it leaves into one face. With flat ends each side
is one face over all the turns, or in pieces where the end turns overlap.
A flat part without a transition leaves the sides within 1e-6 mm of their
cylinders where the turns do not overlap.

`whole_names` (optional): whether each piece also has the name its side had
as one face, `side<i>_whole`, numbered only where a later feature cuts the
side. A coil added without it gets `false`; an edit without it keeps the
coil's. A coil of a design saved before the option gets `true` when the
design is opened, and the design's names of its sides are settled by the
program that saved it last: one before 0.89.0 (whole sides) had the names
of whole faces, and they are written so (`F2:side0#1`, the second piece a
slot left, becomes `F2:side0_whole#1`). A later one's can be of either
kind.

`unsure_names` (optional, set when such a design is opened and the program
does not tell): the names that can be of either kind, a list of `feature`
(the one that holds them; the coil itself for appearances and other settings
outside the features) and `names`. They mean what they find now. Only where
a whole face of that name is another one, the feature warns that it is not
certain which was picked; [Auto Fix](core.md#auto-fix) keeps the one used
and takes the feature off the list, and picking another one ends it too. An
edit without `unsure_names` keeps the list.

### helix

```json
{"type": "helix", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
 "axis": "z", "pitch": 5, "revolutions": 4, "left_handed": false, "flip": false,
 "operation": "new_body"}
```

The profiles turn about the axis (a line reference, as a revolve's) while
they move along its direction (against it with `flip`): `revolutions`
turns (need not be whole) rising `pitch` each, right-handed about the
direction of travel unless `left_handed`. Every section of the result in
a plane through the axis is the profile turned there (a screw motion; a
[coil's](#coil) sections are instead fixed shapes at right angles to its
helix). A height is given as a ratio: `"<height> / <pitch>"` for
`revolutions` or `"<height> / <revolutions>"` for `pitch` (as the FreeCAD
import and the application write it). `operation` and `participants` as
for extrude; mesh bodies are refused as participants ([Mesh bodies in
surface operations](import-export.md#mesh-bodies-in-surface-operations)).
A profile longer along the axis than the pitch overlaps its next turn:
the tool is the union of the turns. With `surface`: [Surface
helices](#surface-helices). A helix as a curve for a later Sweep or Pipe
is the `helix_curve` feature ([Curve tools: Helix
Curve](sketch-3d.md#helix_curve)).

Faces: `side(<segment>)`, `start(<region>)` at the profile and
`end(<region>)` (`geometry/src/path_sweep.cpp`).

#### Helix growth and its construction

`growth` (a length, optional) widens the helix: the profiles move that
far out from the axis per turn (negative: in); a cone's angle is the
growth `pitch * tan(angle)`. `construction` says how a growth is built:

- `"mitcad"` (the default for commands): the screw motion, the profiles
  also moved out along the direction from the axis towards their centre
  (across their plane's normal when the centre is on the axis) in
  proportion to the turn. Every section in a plane through the axis is
  the profile turned there and moved out, the same for every profile
  position, growth sign and direction, so the volume of a profile in a
  plane through the axis is its area times `2 pi revolutions` times its
  centre's mean distance from the axis. A narrowing that would take the
  profiles to the axis fails.
- `"freecad"` (what the FreeCAD import writes): the construction that the
  conical and growing helices in those files have, so that they import
  exactly. The profiles follow the Frenet frame of a spiral of the same
  pitch and growth a hundred times as far from the axis. The spiral is
  raised along the axis by ten thousand times the profiles' height above
  the axis' origin when the growth is not positive (otherwise by that much
  of the origin's height); the profiles stay nearly in planes through the
  axis, and a narrowing helix whose profiles sit at the axis' origin runs
  the other way.
- `"freecad_0_21"` (what the FreeCAD import writes for files FreeCAD 0.21
  saved): the construction of the same helices in those files. The
  profiles move along that far spiral built in one piece per turn and
  raised along the axis by ten thousand times the profiles' height above
  the axis' origin (in every case), with their frame turned towards the
  same spiral lowered along the axis (an auxiliary spine taken at the same
  fraction of its length) instead of the Frenet frame. It differs from
  `"freecad"` most for a reversed narrowing helix and a left-handed growing
  one.

A growing helix always stores its construction. A command without one
gives MitCad's, or keeps the construction of the helix it edits; a
growing helix without one in a design file reads as `"freecad"`
(`HelixDef::settle_construction`). Without a growth both are the screw
motion and the field is left out unless given.

#### Helix flat ends

`start` and `end` (optional), each `{"transition_angle": a,
"flat_angle": b}`, make flat ends as a [coil's](#coil): over the
transition the pitch changes linearly between zero at the outer end and
`pitch`, and over the flat part the profiles turn without rising. They
come in addition to the `revolutions`, which are the turns at the full
pitch: the start's flat part comes first, then its transition, the turns,
the end's transition and its flat part. With ends a growth follows the
rise (the profiles move out by `growth` for every `pitch` they rise, so a
cone's growth stays `pitch * tan(angle)` and the flat parts keep their
distance from the axis), and the helix is built by MitCad's construction
(`freecad` or `freecad_0_21` with ends is an error: `a helix with flat
ends is built by MitCad's construction`). Without a growth the sides that
straight edges along the axis sweep are exact cylinders, as a
[coil's](#coil), so that a ring of the same radii can be joined to an end.

#### Helix pieces and their seams

`piece_shift` (turns, optional, at least 0 and less than a third) shifts
the seams of the pieces the helix is swept in (a third of a turn each):
the shape is the same, but a boolean that failed or left part of the
helix uncut where those seams meet the seams of the bodies' faces about
the axis can work with them moved. The `.ipt` import tries a coil as
decoded once more with `"piece_shift": 1/6` when it does not give the
file's state. Without it, a join, cut or intersection that fails, or
whose result the geometry kernel's checker finds invalid, is tried once
more with the seams shifted by a sixth of a turn, and the feature then
has a warning that says so; a helix whose boolean works is built once.

#### Threads as one B-rep

A helix of one profile (of corners, no closed curve) touching one of the
bodies' cylinders about the axis (a thread), whose turns do not overlap
and whose seams are not shifted, is built as a B-rep whose faces each run
all the turns, as the bodies stored in files keep threads: each edge of
the profile sweeps one face (a B-spline surface whose rows of poles are
the helices of the edge's poles, an exact cylinder for a straight side
along the axis), the profile at both ends closing it. A thread running
out past the end face of a body so stays a few whole faces, which a later
union with that body's surroundings takes. The booleans on such faces
work on the parts of them they meet (OCCT port patches 0591 to 0593: the
cut of a 25-turn thread and the union with its part take a few seconds
each).

A side of such a profile on a cylinder as long as the pitch (at most one,
more than one turn) makes the turns meet in one edge there, as the bodies
stored in files have them: no strip of the cylinder is left between the
turns, and a rolling ball rounds that crest. The solid holds a core
beyond that side (out to a tenth of the pitch, at most a fifth of the
room to the bodies' next cylinder beyond it; twice that at the side's
middle), so that its turns join along faces instead of touching along an
edge; along the bodies' faces on that cylinder the core lies where the
boolean changes nothing. Beyond those faces the core is cut away over the
whole helix, and the turns meet in an edge there too (a thread running
out past a blind bore's bottom into the material). For the booleans the
faces are split every third of a turn into pieces that share their
surface, and the face merge after the boolean makes each face whole
again. When the core cannot be cut away, the helix fails.

Other helices with a side on a cylinder (more profiles, closed curves,
overlapping turns, shifted seams, more than one side as long as the
pitch) are swept in pieces, a side as long as the pitch moved 0.1 µm off
its cylinder along the bodies' faces there (the shifted seams' retry),
and their straight sides along the axis made exact cylinders.

#### Surface helices

A `helix` with `surface` set makes surface bodies, as a surface
revolution does ([Surface modelling](#surface-modelling)): the profiles'
walls without their caps, and `curves` (sketch curves of one sketch,
open chains or closed loops, `{"sketch", "curves", "chain"}`) moved by
the helix's screw motion, each a new surface body:

```json
{"type": "helix", "curves": {"sketch": "F4", "curves": ["c1"]}, "surface": true,
 "axis": "z", "pitch": 5, "revolutions": 4, "operation": "new_body"}
```

A line from the axis gives a helicoid. Its faces are `F5:side(c1)`
(`Kernel::helix_sheet`, `geometry/src/surface_sweeps.cpp`: a pipe shell
of each chain along a helix with the axis as its fixed binormal, within
1e-6 mm). A surface helix is always a new body, built by MitCad's
construction (`"construction": "freecad"` or `"freecad_0_21"` or a
`piece_shift` is refused: `a surface helix is built by MitCad's
construction`). A solid helix takes no `curves`.

A surface helix takes what a solid one takes besides: a height as a
ratio (`"revolutions": "20 mm / 5 mm"` or `"pitch": "20 mm / 4"`), a
`growth` (a conical helicoid: the curves move out by the growth per turn
along the direction from the axis towards their middle) and flat ends
(`start`, `end`: the curves turn without rising over the flat parts, so a
line's helicoid ends in planar pieces). With a growth or ends the curves
are moved by the solid helix's motion (MitCad's growing screw, its rise
law with ends: `detail::screwed_wire` in `geometry/src/path_sweep.cpp`)
in one sweep without caps:

```json
{"type": "helix", "curves": {"sketch": "F4", "curves": ["c1"]}, "surface": true,
 "axis": "z", "pitch": 5, "revolutions": 4, "growth": "1 mm",
 "start": {"transition_angle": "90 deg", "flat_angle": "90 deg"},
 "operation": "new_body"}
```

A narrowing that would take the curves to the axis fails, as a solid
helix's does; a curve that starts on the axis has no room to narrow.

A surface helix of many turns follows the motion to its end, as a solid one
does ([Sweeps, pipes and helices of many
turns](#sweeps-pipes-and-helices-of-many-turns)).
Tests: `core/model-tests/features-curves/src/curve_tools_tests.rs`,
`geometry/tests/test_curve_tools.cpp` (`geometry.curve_tools`),
`geometry/tests/test_helix_many_turns.cpp` (`geometry.helix_many_turns`),
`tools/cli/tests/curve_tools.json` (`cli.curve_tools`).

### rib, web

```json
{"type": "rib", "curves": {"sketch": "F6", "curves": ["c1"]}, "thickness": 4,
 "thickness_location": "symmetric", "extent": {"type": "to_next"}, "flip": false,
 "participants": [], "extend_ends": true, "end_offset": 0, "direction": "perpendicular"}
{"type": "rib", "curves": {"sketch": "F7", "curves": ["c1", "c4", "c7"]}, "thickness": 4,
 "extent": {"type": "depth", "depth": 30}, "direction": "normal", "corners": "round"}
{"type": "web", "curves": {"sketch": "F9", "curves": ["c1", "c4"]}, "thickness": 2,
 "extent": {"type": "depth", "depth": 10}, "extend_ends": true, "draft_angle": "1.5 deg"}
```

Code: `core/model/src/features/rib.rs`; geometry
`geometry/src/rib.cpp`. Mesh bodies are refused as participants ([Mesh
bodies in surface
operations](import-export.md#mesh-bodies-in-surface-operations)).

- A rib grows from one open chain of sketch curves in the sketch plane,
  at right angles to the chain's chord, to its left (the sketch normal
  up) or with `flip` to its right; its thickness is across the sketch
  plane, `symmetric`, `side1` (along the sketch normal) or `side2`.
- A web grows from each curve along the sketch normal (against it with
  `flip`); its thickness is in the sketch plane, side 1 to the left of
  the curve. Every kind of curve makes a wall: lines and circular arcs
  exactly; an ellipse, an elliptical arc, a spline, a conic, an offset
  curve or a projected edge between its offsets by the thickness (each
  side a B-spline within 1e-7 mm of the exact offset); a closed curve
  whose ends meet smoothly (a circle, an ellipse, a closed spline) as a
  ring with no ends and no `tip` faces, side 1 on its left (inside a
  counter-clockwise circle). A spline with a corner (a knot where its
  tangent turns) makes a wall per smooth piece, mitred at the corner as
  two curves are; one whose ends meet in a corner is mitred there. A wall
  thicker than a curve's tightest bend to that side fails in words ("the
  web is thicker than one of its curves allows where it bends most", the
  place of the bend painted on hover), and so does a point among the
  curves ("a point is not a curve; a web needs curves").
- A web's walls are joined where the curves' ends meet: two walls whose
  curves share an end meet in a mitre with no notch, at any angle and for
  every `thickness_location`; at an angle so sharp that the mitre would
  reach more than half the thickness and a thickness past the corner (a
  thickness past the wall for `side1`/`side2`) it is cut off there,
  square to the corner's bisector. A run of curves joined end to end
  keeps its walls on one side, the side its first curve (in `curves`)
  gives: a curve drawn the other way round has its `side1` and `side2`
  turned. Where three or more ends meet at one point (a Y, or a T whose
  bar is two curves) the walls end square there and are joined by the
  convex hull of those ends. A curve whose end touches another curve
  between its ends (a T's stem on its bar) ends square on it, as drawn.
- `extent`: `to_next` (up to the faces of the participant bodies it
  reaches first, which must close it off; otherwise it fails) or
  `{"type": "depth", "depth": d}`. The result joins the participants (all
  bodies when left out); one that reaches none fails ("the rib does not
  touch any participant body").
- `curves` may instead be the curve of an Intersection Curve before it:
  `{"feature": "F5"}`. It must lie in one plane, which is then the sketch
  plane: its normal points the way of the curve's sketch normal it is
  most nearly parallel to. Its pieces are the curves `c1`, `c2`, ... in
  order along it (faces `side(c1)`, `wall1(c2)`, ...). A straight curve,
  or one with a point off the plane by more than the joining tolerance
  (1e-6 of its size), is refused with where; a web takes its pieces of
  every kind, as from a sketch. A 3D sketch's curves are taken in its
  sketch plane in the planar form.

#### Rib and web ends

- `extend_ends` (a rib's and a web's; absent: false, ends as drawn; the
  Rib and Web panels turn it on for a new one). A web's free ends take
  it: an end that touches no other curve of the web (a T's stem is not
  free at its bar, a corner's ends are not free); for a rib, the chain's
  two ends (an open spline's, conic's or elliptical arc's too; a ring has
  none).
- Each such end lying past a wall the curves cross (its tangent out of
  the curves meets no face of the participants, and a wall lies between
  it and the curves' middle) is cut back to that wall: the piece beyond
  is dropped and the end is not continued (a copy of a pattern where the
  room is narrower is so cut back to its walls).
- Any other such end is continued straight along its end tangent (a line
  straight on, an arc or spline by its tangent there) until the rib or
  the wall, across its whole thickness and depth, meets the participants'
  faces: the continuation fills from the end's tip up to a curved or
  slanted face with no gap, whatever the extent.
- An end that the faces close off over only part of the rib (a line
  starting on a boss's top rim, whose continuation passes over the top
  while the wall below closes it off) fills that part: the material from
  the tip up to the faces its points reach along the tangent, and nothing
  of the continuation that passes over or beside the participants; it
  says nothing. Where it passes over is found from the faces' edges and
  their outlines seen along the tangent, on any kind of face: planes,
  cylinders, cones, spheres, tori (a rounded rim) and freeform faces. At
  a sharp rim between a face the tangent runs into (the wall) and a plane
  face it runs away from (the top face), the fill goes up to the top
  face's level, its plane extended past the rim: the fill's top lies in
  the top face and meets it along the rim, with no step under the rim
  and nothing above the top face. Past a curved face it runs away from,
  the fill ends at the line along the tangent through the rim.
- An end that meets no face at all within the participants' bounds (or,
  up to the next faces, is closed off by none of them) stays as drawn,
  and the rib warns in words: "the start of the rib's curves meets no
  face of the bodies when continued along its curve; it stays where it is
  drawn", the end's point as the warning's place (a web's: "an end of the
  web's curves meets no face of the bodies ..."). An end already in the
  material adds nothing.
- `end_offset` (a length, absent: 0; with `extend_ends` only; a rib's and
  a web's): the faces each continued end stops at are moved this much
  along its tangent, positive further into them (a rib sunk into a thin
  wall), negative short of them. It never shortens the drawn curves. It
  does not move the line where the participants stop closing an end off:
  a positive offset fills further into the wall below a top edge, never
  over the top face.

#### Rib direction

`direction` (a rib's; absent or `"perpendicular"`: at right angles to the
chain's chord): `"sketch_x"` or `"sketch_y"` (the sketch plane's axes) or
`{"along": <reference>}`, a straight line, edge or axis (`"z"`,
`{"sketch": "F3", "curves": ["c2"]}`, an edge) in or parallel to the
sketch plane; `flip` turns it. A slanted line between two bosses with
`"direction": "sketch_y"` on a plane whose sketch y points down grows
straight down to the base, and with `extend_ends` its ends fill up to
both bosses' faces. Refused: a direction across the sketch plane ("the
rib's direction must lie in or parallel to its sketch plane"), one along
a straight chain's chord, and any on a web.

#### Rib Normal to Curves

`"direction": "normal"`, Normal to Curves (with `{"type": "depth"}`
only): the rib grows from each point of its curves at right angles to
them, so that its far side is the chain offset by the depth in the
sketch plane, a band of constant width along a chain with a slanted or
curved piece. The far side lies to the chain's left (the sketch normal
up, looking along the chain from its first curve) or with `flip` to its
right, and is made as the sketch's Offset makes an offset: what vanishes
at the depth is left out, and where the chain turns toward the far side
the offsets meet where they cross; where it turns away from it they meet
as `corners` says: `"sharp"` (absent: the default) runs them on to where
they cross, `"round"` joins them by an arc about the chain's corner whose
radius is the depth, so that every point of the far side is the depth
from the curves. A chain with an ellipse, an elliptical arc or a spline
is joined round, as Offset joins it. Thickness, `thickness_location`,
`extend_ends` (each end's continuation is as wide as the rib there, from
the curve's end to the far side's) and `end_offset` work as for the
other directions. With `draft_angle` the sides lean with the distance
from the curves: between a curve and its offset they are planes (lines)
or cones (arcs), about a round corner a cone; so a drafted rib takes
lines and arcs ("... takes lines and arcs: c5 is neither"), each arc's
offset must run the arc's whole length (a sharp corner that runs it on,
or an inner corner that cuts it, fails: "... the offset of c4 is cut or
runs on at a corner"), and no curve may vanish at the depth. Refused:
with `to_next` ("a rib grown Normal to Curves runs a depth"; the Rib
panel then grows it as Perpendicular to Chord and says so), `corners`
with another direction ("Corners joins the far side of a rib grown
Normal to Curves"), and a far side that falls apart at the depth ("...
fall apart where c4 vanish; give the rib a smaller depth").

#### Rib and web draft

`draft_angle` (radians or an angle expression such as `"2 deg"`; absent:
0, no draft; the panels write it only when it is not 0): both sides of
the wall lean by this angle so that it is thicker where it meets the
body, the draft of a moulded part. The thickness is measured at the
curves (Thickness Side places the wall there as without a draft); at a
distance `u` from them, the way the wall grows, each side lies
`u tan(draft_angle)` further out, so the wall is
`thickness + 2 u tan(draft_angle)` thick.

- A rib grows from its curves towards the faces it reaches, so it is
  narrowest at its curves and widens towards them; its sides are the
  curves swept along the leaned directions (planes for a straight
  chain).
- A web follows the same rule: one whose curves lie on a face of the
  participants (the material just behind the sketch plane at a curve's
  middle: drawn on the plate it stands on) is thickest at its sketch
  plane and narrows the way it grows; any other (drawn off the body and
  grown, To Next or by a depth, onto faces) is thickest at its far end
  and narrowest at its curves. A negative angle does the opposite.
- Each wall's free ends stay square to their curve, their sides leaning
  with the wall's; mitred corners and the pieces joining three or more
  walls lean with the walls and stay joined (a mitre cut off at a sharp
  corner is cut at the same share of its length at both ends of the
  wall).
- The draft is built into the tool before it joins, so To Next,
  `extend_ends` and `end_offset` are solved for the drafted wall (a
  continued end leans as the wall does) and the result does not depend
  on the faces it meets; a pattern's copies are drafted as the original.
- An angle that makes the sides meet before the wall's depth fails: "the
  draft angle closes the rib before its depth" (a web's: "... the web
  ..."), the place where they meet painted on hover; up to the next faces
  the wall runs no further than where its sides are a tenth of the
  thickness apart, and fails with "the draft angle closes the rib before
  it reaches the faces of the bodies" where no face closes it off by
  then. An angle of 90 degrees or more either way is refused ("the rib's
  draft angle must lie between -90 and 90 degrees").
- The faces keep their names (a drafted rib's `wall1`, `wall2` and `end`
  are one face per curve of the chain, as `end` is undrafted), so
  references to them keep working.

#### Rib and web faces

Faces of a rib: `side(<curve>)` along the curves, `wall1` and `wall2` (its
sides along and against the sketch normal), `tip0` and `tip1` at the
chain's start and end, `end` at the depth (Normal to Curves:
`end(<curve>)` after the curve each is the offset of and `corner(<curve>)`
after the curve before a round corner); a continued end adds `extend0`
or `extend1` along its continuation, its tip `tip0` or `tip1`. Of a web,
per curve: `wall1(<curve>)`, `wall2(<curve>)`, `tip0(<curve>)`,
`tip1(<curve>)` (also at a mitred or joined end, and on the piece joining
three or more walls, named after the first curve's end there),
`start(<curve>)` in the sketch plane and `end(<curve>)` at the depth; a
continued free end adds `extend0(<curve>)` or `extend1(<curve>)` where
its continuation is divided.

#### Ribs and webs in patterns and as one region

In a pattern with Adjust (the default), each copy of a rib or a web whose
extent is `to_next` or which has `extend_ends` is built again where it
lands, its curves and sketch plane moved: it runs to the faces there and
its ends are continued or cut back to the walls there, as the original's.
A web or rib by a depth without `extend_ends` is the tool moved.

A web without a draft is built as one region: the outlines of its walls
and of the pieces joining three or more walls are joined in the sketch
plane and grown along the normal at once (up to the next faces cut by
the bodies once), so that a dense grid (hundreds of hexagonal cells drawn
as lines, a hundred overlapping circles) takes one planar boolean instead
of a solid per wall fused with the rest. Walls whose free ends are
continued or cut back (`extend_ends`), and walls with a draft, are built
one by one and joined to that region. Each region's faces in the sketch
plane and at the depth take the `start(<curve>)` and `end(<curve>)` names
of every curve whose wall it holds.

### emboss

```json
{"type": "emboss", "profiles": [{"sketch": "F3", "region": "r{t1.g0.c0}"}],
 "face": {"body": "F2.b0", "face": "F2:side(c1)"}, "depth": 1, "mode": "raise",
 "participants": []}
{"type": "emboss", "profiles": [{"sketch": "F3", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "face": {"body": "F2.b0", "face": "F2:side(c1)"}, "depth": 1,
 "along_axis": "lift", "around_angle": "90 deg", "rotation_angle": "90 deg"}
{"type": "emboss", "profiles": [{"sketch": "F4", "region": "r{t1.g0.c0}"}],
 "face": {"body": "F1.b0", "face": "F1:side0"}, "depth": 1,
 "projection": true, "direction": {"body": "F1.b0", "edge": "E{…|…}"}}
{"type": "emboss", "profiles": [{"sketch": "F3", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "face": {"body": "F2.b0", "face": "F2:side(c1)"}, "depth": 45, "taper_angle": "10 deg"}
{"type": "emboss", "profiles": [{"sketch": "F4", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "face": {"body": "F2.b0", "face": "F2:side(c1)"}, "more_faces": ["F2:side(c2)"],
 "depth": 1, "mode": "new_component"}
```

Profiles of one sketch (a set, as an extrusion's; the glyphs of its texts
bound regions too) raised from a face by `depth` and joined, or sunk into
it and cut (`core/model/src/features/emboss.rs`). Emboss wraps or
projects flat sketch profiles; whole bodies (lofts, mirrors and combines
too) are bent round an axis by [wrap_body](#wrap_body).

- `depth`: a length greater than 0 (`the emboss depth must be greater
  than zero, got …`).
- `mode`: `raise` (the default: out of the material, joined), `sink`
  (into the material, cut), `new_body` or `new_component` (raised as for
  `raise`, the raised shape made a body of its own, `Operation::NewBody`,
  in a new component for `new_component`; the face's body is left as it
  is, and participants are refused with them, as for any new body).
- `participants`: the bodies joined or cut; empty for the face's body,
  or all bodies without a face. A raise that touches none, or a sink that
  cuts into none, fails. A mesh body is refused as a participant and as
  the face's body ([Mesh bodies in surface
  operations](import-export.md#mesh-bodies-in-surface-operations)).
- `face`: the face the profiles are raised from; what happens depends on
  the face and on `projection`, `direction` and `more_faces` (below).
- No `face`: from the sketch plane along its normal (raise) or against it
  (sink). `projection`, `direction` and `more_faces` need a face (`a
  projected emboss needs the face to project the profiles onto`).

Faces are named as an extrusion's: `side(<segment>)` the walls,
`end(<region>)` the top of a raised profile or the floor of a sunk one,
`start(<region>)` its foot on the face (inside the body after a raise).
The tool is a new solid joined or cut as the other kinds are; the body's
face is not changed in place.

#### Emboss on a planar face

The profiles are extruded along the sketch normal from the face's plane
(projected onto it when the planes are not parallel), out of the
material or into it.

#### Emboss wrapped onto a cylinder or a cone

Without `projection`, `direction` or `more_faces`, a cylindrical or
conical `face` takes the profiles wrapped onto it
(`Kernel::wrapped_emboss`, `geometry/src/emboss.cpp`). Wrap is the
default there: a projection keeps the profiles' shape as seen along the
direction, a wrap their lengths around the face.

- A cylindrical face: the sketch plane must be parallel to the axis
  (within 1e-6; `to wrap onto face …, the sketch plane must be parallel to
  the cylinder's axis`). A sketch point at distance `s` across the axis
  (from the line where the axis lies under the sketch) and `z` along it
  goes to the angle `s / r` about the axis, at `z`, from the radial
  direction towards the sketch plane (the sketch normal for a plane
  through the axis): lengths around the face are the sketch's, not
  projected ones. The profiles grow radially by `depth`: outwards on an
  outer face when raised, inwards when sunk; on a bore's wall the other
  way. A sink that reaches the axis (`the depth … mm reaches the axis of
  face …`), profiles wider than the circumference and a sketch across the
  axis fail.
- A conical face (`Kernel::face_cone`): the profiles are laid onto the
  cone by its development, the sketch laid against the cone along the
  generator under the sketch's origin. With the sketch plane parallel to
  the axis, a sketch point at
  `s` across the axis and `t` along it (from the origin's height, towards
  where the cone widens) goes to the distance `hypot(s, t + ρ0)` from the
  apex along the generator turned `atan2(s, t + ρ0) / sin α` about the
  axis (α the half angle, ρ0 the slant distance of the origin's height):
  lengths, angles and areas on the cone are the sketch's. With the sketch
  plane tangent to the cone (its normal within 1e-6 of the half angle
  from right angles to the axis, as the cone's normals are, such as a
  construction plane Tangent to the face), the plane is the development
  along the generator it touches: `s` runs round the cone across that
  generator and `t` along it (from the origin's height), so lengths
  along the generator and across it are the sketch's; a plane moved
  along such a plane's normal maps as that plane. The profiles grow
  along the cone's normals by `depth` (the top a cone of the same
  angle), out of the material when raised; on a countersink's wall the
  other way. A sketch origin past the apex (`to wrap onto face …, the
  sketch's origin must lie beside the cone, not beyond its apex`),
  profiles past the apex or around the cone, a sink that reaches the
  axis, and a sketch plane neither parallel to the axis nor tangent to
  the cone (`the sketch plane must be parallel to the cone's axis or
  tangent to the cone`) fail.

#### Wrap offsets

On a cylindrical or conical face, wrapped, `along_axis` (a length),
`around_angle` and `rotation_angle` (angles: numbers in radians, or
expressions such as `"90 deg"` or a parameter's name) move the profiles
from where the sketch puts them, before they are wrapped
(`features::emboss::WrapOffsets`, in Rust; the kernel gets the moved
frame and regions).

- `along_axis` moves the sketch along the face's axis, counted towards +Z
  of the component, or towards +Y for an axis across Z, else +X (the
  face's own axis may point either way; an extruded rod's cylinder has
  its axis against the extrusion).
- `around_angle` turns it about the axis, right-handed about that
  direction.
- `rotation_angle` turns the profiles in the sketch, counter-clockwise
  about the middle of their bounds, so that on the face they turn about
  their middle and keep their shape.
- On a cylinder the wrapped profiles move rigidly; on a cone the moved
  sketch's origin is where the development is laid against it, so Along
  Axis lays them at the new height.
- Each is left out when absent (0: the sketch's wrap) and written when
  given, 0 too. Values that are not numbers fail the feature (`the wrap's
  offset … is not a number`), and given values that are not 0 fail it
  when the profiles are not wrapped (a planar face, a projection, no
  face): `Along Axis, Around and Rotation move only profiles wrapped onto
  a cylindrical or conical face`.
- `around_angle` and `rotation_angle` warn beyond one turn as other
  one-turn angles do (`parameters::one_turn_slot`).

#### Emboss by projection

`face` any other face (a sphere, a torus, a B-spline or other free-form
face), or any face with `"projection": true`, a `direction` or
`more_faces` (`Kernel::projected_emboss`,
`geometry/src/emboss_projection.cpp`): the profiles are projected onto the
face along the sketch normal, or along `direction`.

- `direction`: a reference: an axis, a straight or circular edge, a
  sketch line, a face of revolution's axis, or a plane or planar face's
  normal; it must cross the sketch plane (`the projection direction: …`).
- `projection` is written only when true; a face that is neither planar,
  cylindrical nor conical needs neither it nor `direction`.
- Each projected region is raised from the face by `depth` along the
  face's normals (or sunk into it): its top is the region offset from the
  face, so it follows the face's curvature, and its walls stand along the
  normals on the region's boundary.
- The line through a sketch point along the direction may meet the face
  more than once (a sphere twice): each profile takes the part of the
  face nearest ahead of the sketch plane along the direction, else the
  nearest behind it.
- A profile that misses the face, falls partly off it or reaches past
  where the face turns away from the direction (a sphere's rim) fails the
  feature with an error that names its region (`the profile r{…} falls
  partly off face F1:side0 along the projection …`).

#### Emboss onto several faces

`more_faces`: further faces of the body of `face`, by name, which the
profiles are projected onto together with `face`
(`EmbossProjectSpec::more_faces`). The faces of one body share their
edges, so a projected profile may cross the edges between them (the
faces of a body revolved from a spline of several pieces): its piece of
the faces runs on across them, and it is raised from them or sunk into
them along each face's normals into one solid.

- `more_faces` implies the projection, as `direction` does: a wrap and a
  planar face take one face.
- Each face is listed once and comes from a feature before the emboss; a
  list without `face` is refused as a projection without a face. Left out
  when empty (one face).
- Each further face is followed as `face` is when the body changes
  (`EvalContext::faces_on`).
- A profile is refused, named, only when it falls partly or wholly off
  all of the faces (`the profile r{…} falls partly off faces F2:side(c1),
  F2:side(c2) along the projection …`; the person reads `… falls partly
  off the faces …`, every face painted).

#### Emboss taper

`taper_angle`: the walls tilted from where they stand without it (along
the face's normals), an angle (a number in radians, or an expression such
as `"10 deg"` or a parameter's name) strictly between -90 and 90 degrees
(`the emboss's taper angle must lie between -90 and 90 degrees, got …
deg`), signed as an extrusion's taper: positive widens the profiles away
from the face (the top, or a sink's floor, larger than the foot),
negative narrows them. Left out when absent (0: walls along the normals)
and written when given. Every kind of emboss takes it:

- a planar face or no face: the extrusion's taper (`ExtrudeSide::taper`;
  a sketch plane not parallel to the face takes none, as an extrusion's
  start plane);
- wrapped onto a cylinder or a cone (`EmbossWrapSpec::taper`): the top's
  boundary is the foot's moved within the top surface by `depth
  tan(taper)` along its normal there. On the top surface's development
  (its lengths the surface's) each edge's curve is offset by OCCT, the
  corners where neighbouring offsets meet (continued past their ends as
  far as needed), and an edge whose corners pass each other drops out,
  its neighbours meeting instead (short edges of letters). Each wall is
  ruled between its edge on the foot and its moved edge (or that corner)
  on the top. A 10 x 10 square on a cylinder of radius 25 raised 45 is 28
  around the axis and 10 along it at the top; at 10 degrees `28 + 2 * 45
  tan(10 deg)` and `10 + 2 * 45 tan(10 deg)`;
- projected (`EmbossProjectSpec::taper`): measured as the projection sees
  the profiles, the region moved so in the sketch plane by `depth
  tan(taper)`, projected onto the face and grown along its normals, the
  top that solid's far faces; the walls ruled between foot and top. On a
  plane it is an extrusion's taper.

A wrapped taper whose walls meet or vanish on the way (the top's moved
loops collapse: a slot it closes, a narrow part it eats away) is built as
an extrusion's taper of the profile laid out on the top's development,
its topology events resolved as an extrusion's (a slot fills from where
its walls meet), bent onto the surfaces: a point h up goes h / depth of
the way from the foot to the top at its parameters. The foot and the top
lie on the cylinders or cones; the walls keep their `side(<curve>)`
names. The depth stays radial at any angle (the top on the radius of the
face plus `depth`): a narrowing taper ends the feature only where nothing
of the profile is left, as an extrusion's taper (a triangle of 15 mm
sides on a cylinder of radius 50 builds to 4.515 mm at -45 degrees and
8.047 mm at -30, where its top's inradius, stretched around the axis by
(50 + depth) / 50, meets the move). Refused:

- a taper that closes the whole profile before the top
  (`KernelError::TAPER_CLOSES_EMBOSS`): `the taper closes the whole
  profile before the emboss reaches its Depth; make the Depth smaller or
  the Taper Angle closer to zero`, the top's collapse naming the region
  in the error's detail (`the taper collapses the profile r{…}: …`; with
  how far the profile reaches where the flat taper tells it) and the
  foot's edges as its places (the square above at -10 degrees: 10 - 2 *
  45 tan(10 deg) < 0 along the axis);
- one that cannot be built so: `the taper closes part of the profile on
  its way, and the geometry kernel could not build that; make the angle
  smaller`, the collapse in the error's detail, the foot's edges as its
  places.

A projected taper on a curved face whose top collapses fails (`the taper
collapses the profile: its top has other edges than its foot`; `the
tapered top of the profile could not be built`, `a tapered wall of the
profile could not be built`).

#### Emboss on a sketch on a curved face

A sketch drawn on a cylindrical or conical face, or on a general cone or
cylinder ([Sketches on round
faces](sketch-geometry.md#sketches-on-round-faces)), is
embossed without a `face`: its profiles are raised or sunk on the
sketch's face (`depth`, `mode`, `taper_angle`, and `along_axis`,
`around_angle`, `rotation_angle` moving them on the face, as on a wrap).
A `face`, `projection` or `direction` of its own is refused (`a sketch on
a curved face is embossed on that face: no face, projection or direction
of its own`). On a cylinder or cone of revolution the taper is
`Kernel::wrapped_emboss` with its `taper`.

On a general cone (straight lines through one point) or a general
cylinder (parallel straight lines):

- **Taper.** The model moves each region's loops on the development of
  the face moved by the depth along its normals (`developed::Lifted`,
  `features/developed/taper.rs`): the moved face is made of the same lines
  moved along their normals; across them the normal turns at the rate
  `nu` (per mm across a general cylinder's lines, per radian about a
  general cone's apex), so a sketch point `(x, y)` lies at `(x + h M(x),
  y)` on a moved general cylinder (`M` the integral of `nu`) and at `rho
  e(psi) + W(psi) - (0, rho0)` on a moved general cone (`W` `h` times the
  integral of `nu e'(psi)`). There the loops move by `depth tan(taper)`
  (outwards from the region: the outer loop grows, holes shrink), their
  corners where the moved neighbours meet (continued straight past their
  ends, or cut short), and come back to the face as curves on it.
  `FaceRegion::tops` carries them, one per loop curve;
  `Kernel::face_emboss` bounds the top (the face's surface moved by the
  depth) by their images and rules each wall between a loop's curve and
  its top's. A wall then leans from the face's normal by the taper angle.
  Refused in words: a taper that closes part of the profiles (`the taper
  closes part of the profiles before their top: use a smaller depth or a
  taper angle closer to zero`; the events a cylinder's taper resolves are
  not resolved here) and a depth that folds the moved face over (`the
  depth is more than the face's bend allows where the profiles lie: …`).
- **Offsets.** `along_axis`, `around_angle` and `rotation_angle` move the
  profiles in the face's development (`WrapOffsets::developed`): Rotation
  turns them about the middle of their bounds (counter-clockwise in the
  sketch), Along moves them along the sketch's y axis (the face's straight
  line through the sketch's origin, away from a cone's apex), Around
  turns them as on the cylinder or cone of revolution that fits the face
  best along that line (its normal turning at the face's rate `nu` there,
  `Ruled::turn_rate`): on a general cylinder across the lines by `around /
  nu` (that cylinder's radius times the angle), on a general cone about
  the apex by `around sin(a)`, `a = acot(|nu|)` that cone's half angle,
  right-handed about its axis counted as Along Axis counts (towards +Z,
  else +Y, else +X). A face of revolution that only its lines make (a loft
  from a circle to a point on its axis) so turns them about its axis by
  the angle. A face flat along that line is refused: `the face is flat
  along its straight line through the sketch's origin, so there is no axis
  to turn the profiles about: leave Around at 0 and move them in the
  sketch`.

#### Emboss imports and tests

The `.solidcraft` import maps the file's embosses onto it (a deboss
sinks), and the `.f3d` import the file's embosses (a negative depth
sinks; `core/import/docs/f3d-components.md`).

Tests: `core.model` (`emboss_tests`: also
`a_profile_across_two_faces_is_projected_onto_both`,
`more_faces_are_refused_twice_or_without_a_face`,
`new_body_and_new_component_leave_the_face_body_as_it_is`,
`a_wrap_moves_along_the_axis_around_it_and_turns_on_the_face`,
`a_taper_reaches_every_kind_of_emboss`), `features::emboss::tests` (the
moved frame and regions), `geometry.emboss` (`test_emboss.cpp`: a square
projected onto a sphere and onto a B-spline face, its top 1 mm off them
within 1e-6 mm; a slanted direction; the taper's square top within 1e-6
mm and its volume by the divergence theorem over its faces, sunk too; a
square projected onto a plane as the frustum;
`test_the_reported_triangle_reaches_its_depth`: the triangle above at -45
degrees to 4.5 and 4.51 mm and at -30 to 5 and 8 mm, its top on the
radius 50 + depth within 1e-6 mm, refused at 4.52, 4.55 and 8.1 mm; the
refusals), `geometry.emboss_faces` (`geometry/tests/test_emboss_faces.cpp`:
a rectangle on a side plane projected across the edge between the two
spline faces of a revolved body, refused on one face, raised and sunk 1
on both: one valid solid, its foot on both faces, its top 1 from them,
joined with and cut from the body into one valid solid; the body
unchanged), `geometry.face_rulings` (a tapered region on a lofted face,
raised and sunk), the unit tests of `developed/ruled/lifted.rs`,
`core/model-tests/sketch-text/src/sketch_general_face_4312_tests.rs`
(mock kernel: the walls' lean within 0.01 degrees on a general cone and
cylinder, Along 5 mm and Rotation 30 degrees on both, Around 10 degrees on
a loft to a point on its axis and on the general cylinder), `cli.emboss`,
`cli.emboss_projection` (a square and a text on a ball, a square on a
scaled ball's B-spline face and one partly off it, a direction onto a
box's top), `cli.emboss_wrap_offsets` (a rectangle on a rod moved along
the axis by a parameter, around it and turned, its volume kept and its
centre of mass where the offsets put it; refused on a planar face),
`cli.emboss_taper` (the square above at 0, 10 and -5 degrees, its top's
edge lengths and the volumes, -10 degrees refused, and on a block's top 5
degrees as an extrusion of the square with that taper) and
`cli.emboss_wrap_taper_depth_reported` (a reported design, each edit
previewed and made).

### knurl

```json
{"type": "knurl", "faces": [{"body": "F1.b0", "face": "F1:side0"}],
 "form": "crossed_raised", "pitch": "1 mm", "length": "10 mm", "offset": "5 mm",
 "location": "low_end"}
```

A knurled band of DIN 82 / ISO 13444 on cylindrical faces, modelled into
the geometry (Solid › Modify › Knurl, app/COMMANDS.md "Knurl").

- `faces`: cylindrical faces on the outside of their bodies (`{body,
  face}`), one or more, of one body or several, each once. Refused: none
  (`no faces selected`), a face listed twice (`a face is listed more than
  once`), a face that is not cylindrical (`the face is not cylindrical: a
  knurl goes on the round side of a shaft`) and a hole's wall (`the face
  is a hole's wall: a knurl goes on the outside of a shaft`).
- `form`: `straight` (RAA, grooves along the axis), `diagonal_left` (RBL)
  and `diagonal_right` (RBR, grooves winding as a left-hand or right-hand
  thread's, at 30 degrees to the axis), `crossed_raised` (RGE: both
  diagonal sets, raised points) and `crossed_sunken` (RGV: sunken points).
- `pitch`: across the grooves on the face, a length above 0 (the
  standard's series 0.5, 0.6, 0.8, 1.0, 1.2, 1.6 mm, or any other). The
  grooves round a face of diameter D number round(π D cos β / pitch) (β
  the grooves' angle to the axis), at least 6 and at most 2000
  (`knurl_size`; `the pitch is too coarse for the face: fewer than 6 teeth
  fit round it`, `the pitch is too fine for the face: more than 2000 teeth
  would go round it`); the pitch they give is π D cos β / N. A remark of
  the feature says so per face: `54 teeth close round the face, 1.0077 mm
  apart across the grooves`.
- The profile: developed onto the face, each groove is a 90-degree V with
  a sharp root, 0.45 × that pitch deep; each tooth keeps a flat on the
  face's own cylinder a tenth of the pitch wide. Crossed forms keep where
  both sets leave material (RGE) or where either does (RGV).
- `length`, `offset`, `location` (`high_end`, the default, left out of the
  file, or `low_end`): a band of each face as a thread's part, `length`
  (above 0) from `offset` (not negative) measured from the end the axis
  of the face's cylinder points to, or the other; without `length` the
  whole face, and then no `offset` (`a knurl over the whole face has no
  offset`). A band past the face's end is refused (`the knurl runs past
  the end of the face`).

The kernel (`Kernel::knurl`, `geometry::knurl` in
`geometry/src/knurl.cpp`) builds each face's band at once over the
developed face: the faces of one column of teeth (straight lines in the
face's parameters; the teeth's flats exact pieces of the face's
cylinder, the flanks within 1e-7 mm of their screw surfaces), the other
columns the same surfaces and curves turned round the axis, every edge
made once and shared by its two faces (no sewing). The ring of material
under the band (from 1.5 × the depth below the face) is cut out of the
body.

- Where each end of the band meets one flat face across the axis (the
  body ends with the band, or a shoulder wider than the knurl), the
  knurled body is built at once: that face takes the knurled surface's rim
  in place of the ring's circle, nothing is glued.
- A band that ends inside the face (Full Length off, or a face that runs
  on into a chamfer or a cone from its edge) is built at once too: the
  teeth's tops end on the edge of the face going on, which is split at
  their ends, so the tops and that face share the arcs between; each
  groove ends in a flat wall (named `knurl_end_low` or `knurl_end_high`)
  between the groove's flanks and the arc between two tops.
- Only where an end meets the body otherwise (no single flat face across
  the axis there) is the knurled band, closed by planar ends and a core
  cylinder, glued in the ring's place.
- A crossed knurl's cells are placed along the axis so that no corner
  lies near a band's end (no slivers).
- Material under the face that is not whole all round the band (a flat, a
  cross hole, a wall thinner than the knurl is deep) is refused: the volume
  the ring's cut took must be the whole ring's, within 1e-5. It is measured
  on the faces the cut changed (`changed_volume`), so nothing elsewhere on
  the body, a modelled thread on a stud say, takes part.

The bodies keep their ids; the knurl's faces are
`<feature>:knurl(<face>)#k`, the grooves' end walls
`<feature>:knurl_end_low(<face>)` and `<feature>:knurl_end_high(<face>)`.
The feature's tool (the preview) is the knurled bands.

Code: `core/model/src/features/knurl.rs`, `Kernel::knurl`
(`core/model-base/src/kernel.rs`), `core/ffi-kernel/src/kernel/knurl.rs`,
`core/cpp/bridge/knurl.cpp`, `geometry/src/knurl.cpp`.
Tests: `geometry.knurl`, `cli.knurls`, `cli.knurl_after_thread_reported`, `knurl_tests`
(`core/model-tests/parts`) and the Linux UI script `knurl.mitcad-ui`.

### wrap_body

```json
{"type": "wrap_body", "bodies": ["F1.b0"],
 "neutral": {"body": "F1.b0", "face": "F1:bottom"},
 "axis": {"origin": [0, 0, -50], "direction": [0, 1, 0]}, "flip": false}
```

Bodies bent round an axis parallel to a neutral face, the neutral face's
lengths kept (Solid › Modify › Wrap Body, app/COMMANDS.md "Wrap Body").
Beside [emboss](#emboss), which wraps flat sketch profiles onto a
cylinder, it bends whole bodies, whatever built them (lofts, mirrors,
combines), so that a flat tile bent round a ring's axis and repeated by
Circular Pattern about the same axis closes the ring.

- `bodies`: solids and surface bodies of the feature's component, one or
  more (a mesh body is refused as other surface operations refuse it; an
  empty body: `the body is empty: there is nothing to wrap`).
- `neutral`: a plane reference (`core/model/src/features/geom_ref.rs`): a
  planar face, an origin or construction plane or a fixed plane. Its
  lengths are kept.
- `axis`: an axis reference: an origin or construction axis, a straight
  edge, a sketch line, a fixed axis or the axis of a round face, parallel
  to the neutral face (within 1e-6 rad) and off it (more than 1e-6 mm).
  Its distance from the neutral plane is the radius R, unless `angle` is
  given.
- `flip` (default false, left out of the file): the bodies bend the other
  way, round the axis' mirror image in the neutral plane.
- `angle` (optional, left out of the file when not set; the
  panel's Bend By = Angle): the angle the bodies wrap through, a value
  (an expression such as `"360 deg"`, radians as a number), above 0 and at
  most 360 degrees (a hair over, within 1e-9, is taken as 360). R is then
  the bodies' combined extent across the axis (from the least to the
  greatest s of them all, as the remark measures it) divided by the angle;
  the axis gives only the direction and the side: the line under it on
  the neutral plane stays where it is (s = 0 there) and the centre of the
  bend is R from the plane, on the axis' side (the other with `flip`).
  Without `angle` the axis' distance from the plane is R, as before.

The map: a point at s across the axis in the neutral plane (from the line
under the axis, along `along × away`), t along the axis and h from the
plane away from the axis goes to the angle s / R about the axis at the
radius R + h, t along the axis unchanged. Lengths on the neutral plane
are the flat body's; a column of material along h is stretched by
(R + h) / R. A 20 × 10 × 2 mm plate (20 across the axis) wrapped with its
bottom as the neutral face at R = 50 mm is a 0.4 rad cylinder segment
from radius 50 to 52, 408 mm³, its bottom 200 mm² as in the flat plate.

The geometry: planar faces parallel to the neutral plane become exact
cylinders about the axis, planar faces across the axis stay in their
planes, planar faces along the axis and across the neutral plane (at one
s) are moved rigidly, and lines along the axis stay lines; every other
face and edge becomes a B-spline within 1e-7 of the body's size of its
exact image (accepted up to 1e-5 mm or 1e-6 of the size, whichever is
larger, where OCCT's approximation gets no closer), over the face's own
parameters, so its curves on the face stay. The result is checked a
valid body. A bend that fails says its step after `the body could not be
wrapped: ` (the shared map of space,
`geometry/src/space_map.cpp#mapped_solid`): `a face's bent surface could
not be fitted closely enough`, `an edge's bent curve could not be fitted
closely enough`, `an edge could not be laid onto its bent face`, `a flat
face would stand across its bent place`, `its faces could not be rebuilt
on their bent surfaces` or `its bent faces do not make a valid body`; the
error's detail has the step's numbers (the approximation's error and
tolerance, OCCT's exception, the checker's statuses and first finding)
and its places the face or edge it is about. The bodies keep their ids, their faces their names (as a
Move's do), so that later features find them through recomputes.

Refusals, each saying which input to change:

- `the axis is not parallel to the neutral face: pick an axis parallel to
  it`;
- `the axis lies on the neutral face: pick an axis off the face, as far
  from it as the radius to bend round`;
- `the body reaches the axis: move the axis farther from the neutral
  face, or pick the neutral face on the axis' side of the body` (R + h <=
  0 somewhere in a body; the body's box is painted);
- `the body would wrap past one full turn: move the axis farther from the
  neutral face` (a body wider across the axis than 2π R).

With `angle` the second refusal reads `the axis lies on
the neutral face: pick an axis off the face, on the side the bodies are
to bend towards`, the third `the body reaches the axis at the radius this
angle gives: bend through a smaller angle, or pick the neutral face on
the axis' side of the body`, and two more come first: `the angle to bend
through must be above 0 degrees and at most 360 degrees`, and `the bodies
have no width across the axis: there is nothing to bend through the
angle`.

A full turn: a body whose width across the axis is 2π R
(within 1e-9 of it: 360 degrees of one body, or the axis at exactly that
distance) goes once round. The model tells the kernel so
(`WrapBodySpec::full_turn`); the kernel takes R from its own measure of
the body's width (within 1e-6 of the model's, else it refuses: `the body
does not go once round the axis at this radius`), so that the two ends
meet exactly, and makes a solid one closed ring: the body is cut across
in two halves at the middle of its width (at 3/8, 5/8, 1/4 or 3/4 where a
plane at the middle does not divide it), each half wrapped, and the
halves joined where they meet, at the cut and at the body's two ends,
with the join's merge of faces on one surface. The ring is one valid
solid without its two end faces and without faces lying on each other;
the faces the ends and the cut parted are one face again with their
names (the bottom of a strip one whole cylinder). A surface body that
goes once round meets edge to edge, as before. Several bodies through
360 degrees each wrap through their share: the first one's start and the
last one's end meet without a gap.

A remark of the feature (the panel's message while it previews, the
status bar after OK) says through what angle the bodies wrap, from the
least to the greatest s of them all, and how many copies close a full
turn: `the bodies wrap through 60 degrees about the axis: 6 copies close
a full turn`, or, when that is not a whole number, `the bodies wrap
through 22.92 degrees about the axis: a full turn takes 15.708 copies; 16
copies close it with the axis 50.9296 mm from the neutral face` (N copies
of the width w close a turn at R = N w / 2π). With `angle` it says the
radius used instead: `the bodies wrap through 360 degrees about the axis
at a radius of 31.831 mm` (a 200 mm row).

The kernel (`Kernel::wrap_body` with `WrapBodySpec`: the foot of the axis
on the neutral plane, the axis' direction, the plane's normal away from
the axis and R; `geometry::wrap_body` in `geometry/src/wrap_body.cpp`)
carries the body through the map face for face
(`detail::mapped_solid`, `geometry/src/space_map.cpp`, as a wrapped
Emboss's taper is bent), the exact faces laid on their cylinders and
planes and the exact edges given by `LaidCurves`; the model
(`core/model/src/features/wrap_body.rs`) resolves the plane and the axis
(`wrap_frame`), measures each body's box in the wrap's coordinates
(`Kernel::wrap_extent`, the box `Kernel::wrap_body` goes by too) for the
refusals and the remark, and sets each body to its wrapped shape. The
kernel keeps a body's last wrap with the body: OK after a preview of the
same wrap takes the previewed body and does not bend it again.

Code: `core/model/src/features/wrap_body.rs`, `Kernel::wrap_body`
(`core/model-base/src/kernel.rs`), `core/ffi-kernel/src/kernel/wrap_body.rs`,
`core/cpp/bridge/wrap_body.cpp`, `geometry/src/wrap_body.cpp`,
`geometry/src/space_map.cpp`.
Tests: `geometry.wrap_body` (`test_wrap_body.cpp`: the plate above, its
bottom an exact cylinder of radius 50 and 200 mm², its top one of radius
52 and 208 mm², its ends planes, its edges along the axis lines, its
corner at 0.2 rad, the plate unchanged; a plate with a hole, its volume
2.04 times its plan's area, the hole's wall a B-spline; the refusals),
`cli.wrap_body` (`tools/cli/tests/wrap_body.json`: the plate above on the
real kernel; a plate wrapped to a sixth of a turn and closed by Circular
Pattern into one solid ring of 2400 + 40π mm³; the refusals),
`cli.wrap_ring_cut` and `cli.wrap_ring_cut_reopened` (a ring of wrapped
tiles bent again round a second axis, eight of it round that axis, a round
cut through them all, saved and opened again),
`wrap_body_tests` (`core/model-tests/parts`, the mock kernel: the spec, the
remarks, Flip
and the refusals) and `features::wrap_body::tests`.
Bend By Angle and full turns: `geometry.wrap_body` (a strip
200 across closed into a ring at R = 200 / 2π, one valid solid of
10 π ((R + 2)² - R²) mm³ with four faces, its bottom one cylinder of
2000 mm²; a row of ten hexagonal tiles joined into one body closed the
same way; two strips side by side meeting at the angle π; the refusal of
a full turn the width does not make), `cli.wrap_body_angle`
(`tools/cli/tests/wrap_body_angle.json`, the reported case: a row of ten
hexagonal tiles built with a sketch, Extrude and Rectangular Pattern,
through 360 degrees into a valid ring without planar faces and through
180 degrees into half a ring, the remarks and the refusals), and
`wrap_body_tests` (the radius, the full turn told to the kernel, the
remark, the definition saved and opened again, several bodies, the
refusals).

### patch

```json
{"type": "patch", "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}
{"type": "patch", "boundary": {"body": "F5.b0", "edges": ["E{F5:end(r{c1})|F5:side(c1)}", "..."],
 "continuity": "g1", "edge_continuity": [{"edge": "E{…}", "continuity": "g0"}],
 "points": [[10, 10, 24]]}}
{"type": "patch", "boundary": {"body": "F5.b0", "opening": {"faces": ["F3:patch(r{c1})", "F4:side(c2)"], "index": 0}}}
{"type": "patch", "boundary": {"body": "F2.b0", "opening": {"faces": ["F2:side(c1)", "F2:side(c2)", "F2:side(c3)", "F2:side(c4)"]}, "stitch": true}}
{"type": "patch", "boundary": {"body": "F2.b0", "edges": ["E{F2:side(c4)|F2:side(c1)}", "E{F2:side(c1)|F2:side(c2)}"],
 "openings": [{"opening": {"faces": ["F2:side(c1)", "F2:side(c2)", "F2:side(c3)", "F2:side(c4)"]}, "at": [[10, 0, 5]]},
              {"opening": {"faces": ["F2:side(c1)", "F2:side(c2)", "F2:side(c3)", "F2:side(c4)"], "index": 1}, "at": [[10, 0, 0]]}]}}
{"type": "patch", "boundary": {"body": "F2.b0",
 "openings": [{"opening": {"faces": ["F2:side(c1)", "F2:side(c2)", "F2:side(c3)", "F2:side(c4)"]}, "at": [[10, 0, 5], [20, 5, 5]]}],
 "sketch_curves": [{"sketch": "F3", "curves": ["c1"]}]}}
```

Fills sketch regions or a closed loop of a body's edges with new surface
bodies. Patch, [stitch](#stitch) and [thicken](#thicken) are the three
features of surface (sheet) bodies beside the [surface
modelling](#surface-modelling) families, with `add_feature` and
`edit_feature`, ordinary parameters, preview, Undo and persistence. Their
inputs are any surface bodies: patches, a loft's `surface`, a `delete_face`
that leaves the gap open, imported surfaces; mesh bodies are refused ([Mesh
bodies in surface
operations](import-export.md#mesh-bodies-in-surface-operations)). None of the
three changes the bodies it reads, but those a stitch sews or a thicken
joins, cuts or intersects. The definitions are `features/patch.rs`,
`stitch.rs` and `thicken.rs`, the kernel's inputs `crate::surfaces`, the
OCCT side `geometry/src/surfaces.cpp`.

- `profiles`: regions of one sketch, as an extrusion's (a set); each is a
  new surface body of one planar face `<feature>:patch(<region>)`, its
  normal the sketch's.
- `boundary`: a closed loop of a body's edges, one new surface body of one
  face `<feature>:patch`. The loop is one of:
  - `edges`: named edges (every edge a name without `#k` resolves to);
  - `opening`: a loop of the body's free edges (edges of one face only,
    the open boundary of a surface body, which have no names of their
    own), the `index`-th (default 0) in the kernel's geometric order of
    those whose edges bound exactly the faces named in `faces`. The
    `open_boundaries` of a body are the kernel's
    (`Kernel::open_boundaries`: each loop's faces and points along it);
  - `openings`, beside `edges` or alone: free edges as the surface
    features take them ([Free edges](#free-edges): an opening and the edge
    nearest each point of `at`, or the edges of `faces`), named and single
    free edges in one loop, so that a patch can close part of an opening
    (the fifth example: a wall of an open tube, its top and bottom free
    edges and its two corners). The kernel gets them as
    `PatchLoopSpec::openings` beside `PatchBoundary::Edges`.
- `sketch_curves`: sketch curves in the loop beside `edges` and
  `openings`, each entry `{"sketch", "curves"}` (curves of a planar or a 3D
  sketch, projected ones too, as a boundary surface takes them; `chain`
  adds the curves joined to them; not
  `reversed`), so that a line across an opening closes part of it with
  free edges (the last example: two top free edges of an open tube 20 x 10
  and a sketch line from corner to corner across its top, a triangle).
  Their order does not matter; each curve's ends must meet the ends of the
  loop's edges or of another curve within 0.01 mm (the kernel joins them
  there). The patch only passes through them (G0, as `edge_continuity`
  cannot name them); `continuity` is for the edges. The kernel gets them
  in model space as `PatchLoopSpec::curves`; the patch depends on their
  sketches.
- How the patch meets the face beside each edge: `continuity` `g0` (the
  default: through the edge), `g1` (tangent to the face) or `g2` (tangent
  and of the same curvature); `edge_continuity` sets single named edges of
  the loop otherwise. `g1` and `g2` need the one face beside the edge: an
  edge between two faces is refused with them (`unsupported: …`). `g2`
  reaches OCCT's filling as the plate's order 2 (`order_of` in
  `geometry/src/surfaces.cpp`). `points` (mm, the component's coordinates)
  are points the patch passes through.
- A loop in a plane that the patch only passes through (`g0` everywhere,
  no points) is filled by the plane; otherwise by a surface fitted to the
  edges (OCCT's `BRepFill_Filling`; see [Patch and the corner patches keep
  their tangency at sharp turns](#patch-and-the-corner-patches-keep-their-tangency-at-sharp-turns)).
- Both `profiles` and `boundary` may be given: the regions' bodies first
  (`<feature>.b0`, …), then the loop's. The body of the loop is not
  changed.
- `stitch` (default false): the loop's patch is sewn onto the body of the
  loop, as a [stitch](#stitch) of the two within 0.01 mm, instead of a new
  body: the body keeps its uid and becomes a solid where the patch closes
  it (a solid's face taken out by `unstitch` and its body removed, then
  patched with `stitch`, is a solid again), else a surface body. The
  patch's face keeps its name `<feature>:patch`.
- Refused when added, in words: neither regions nor a loop (`a patch needs
  sketch regions or a loop of edges`); `opening` with `edges` or
  `openings` (`a patch fills its edges or an opening, not both`); a loop
  without `edges`, `openings` or `opening`, also `sketch_curves` alone (`no
  edges or opening to fill selected`); `sketch_curves` with `opening` (`a
  whole opening is a loop by itself; sketch curves close a loop with
  single edges`); `reversed` curves (`the sketch curves of a patch have no
  direction`); curves their sketch does not have; points `at` without an
  `opening`; a continuity of an edge not in `edges` (`edge … has a
  continuity of its own but is not an edge of the loop`) or two
  continuities of one edge; a point that is not finite.
- Refused when computed: an opening that is not there (`body F5.b0 (from
  Stitch1) has no opening along the faces …`, or fewer of them than
  `index`: `… has 1 openings along the faces …, not 2`); edges that do not
  close up into one loop; a closed sketch curve (a loop by itself), a
  curve that meets the loop at one point only, and edges and curves that
  do not close up into one loop (`the edges and sketch curves of the patch
  do not close up into one loop`).
- In the application, Patch with sketch curves alone (no edges) says:
  "Sketch curves alone do not make a patch. Select the enclosed profile
  for a flat patch, or use Boundary Surface with Type Fill a Loop for a
  loop picked as curves." (`patchCommand` in
  `app/commands/SurfaceCommands.cpp`.)
- Patterns and mirrors copy a patch that sews nothing onto a body:
  [Patterns and mirrors of a Patch or a Boundary
  Surface](#patterns-and-mirrors-of-a-patch-or-a-boundary-surface).
- The `.solidcraft` import maps SolidCraft's patches onto it
  ([.solidcraft import](import-export.md#solidcraft-import),
  `core/import-solidcraft/docs/solidcraft.md`).

Tests: `core/model/src/surface_tests.rs` (mock kernel: bodies, names,
refusals; a loop of named and single free edges of an open tube),
`geometry/tests/test_surface_modelling.cpp`
(`test_a_patch_closes_a_loop_of_free_and_named_edges`),
`geometry/tests/test_surfaces.cpp` (`geometry.surfaces`: an open box of five
patches stitched, its opening patched and closed into a solid, a fill
through a point, the input check on), the `.solidcraft` test design
`patch-stitch-thicken` (`cli.import_solidcraft`) and
`core/import-solidcraft/src/tests.rs`.

#### Patch and the corner patches keep their tangency at sharp turns

A `patch` whose loop meets faces at `g1` or `g2`, and the corner patches of
fillets and chamfers (setback and blend corners, and the patches that close
the pieces of a face a dressup leaves between its own faces), fill their
loop with a plate surface that is approximated by a B-spline surface. Next
to a sharp turn of a tangent boundary (two tangent edges meeting in line
and bending opposite ways) that approximation can turn the face's normal
away from the face beside the edge while the plate itself stays tangent.
Where the approximation turns the plate's normal along a tangent edge by
more than a limit, the plate is approximated again with smaller patches
there (OCCT port patch 4214), as [boundary_surface](#boundary_surface)'s
fill is: 0.002 rad for `patch`; for the corner patches half of the 0.01 rad
they must meet the faces round them within. A filling that keeps its
tangency is approximated once. Test: `geometry.filling_tangent_at_joints`
(an S joint of two arcs: Patch's normal within 0.005 rad of the faces
along both arcs, the corner patches' filling within 0.01 rad).

#### Patterns and mirrors of a Patch or a Boundary Surface

A mirror, a rectangular, circular or path pattern, a Pattern at Points or a
Table Pattern of `features` that lists a `patch` that sews nothing onto a
body (sketch `profiles`, or a `boundary` loop without `stitch`) or a
[boundary_surface](#boundary_surface) copies every body the feature made,
as it made it: at each copy, each of those bodies moved (or reflected)
there is a surface body of its own, in the order the feature made them (a
patch of two regions: two bodies per copy, element after element), its
faces named after the copy (`F3:inst1(F2:patch(r{…}))`), its material and
appearance taken from the body it copies. `compute` `adjust` and
`identical` give the same copies: these features leave no tool to build
again at a copy's place.

- A Table Pattern's row that changes values the feature takes warns `…
  cannot be built again with a row's values: its copies keep its own
  sizes`, as for other features that cannot rebuild their tool.
- Pattern at Points without an `anchor` takes the middle of the boxes of
  the bodies the feature made; a scaled pattern scales about the centre of
  its first body.
- A `patch` whose `boundary` has `stitch` changes the body it fills and is
  refused, in words that point to Bodies: `Patch2 sews its patch onto the
  body it fills, which a copy of the feature cannot repeat: to copy that
  body with its patch, choose Bodies as the type and select the body`.
  Other features that make bodies but leave no tool to repeat are refused
  with `… cannot be patterned or mirrored as a feature: a … has no tool
  body to repeat; to copy what it made, choose Bodies as the type and
  select its bodies`; a feature that makes no body is refused with `… has
  no tool body` (`a hole has no tool body`).
- `bodies`, `faces` and `components` objects, the copies of solid features
  and of a surface loft, and the body a stitched patch sews are copied as
  their own sections say.

Code: `core/model/src/features/pattern.rs` (`makes_surfaces`, `made_surfaces`,
`repeat_surface_bodies`, `not_repeatable`), `table_pattern.rs`
(`warn_kept_sizes`), `point_pattern.rs` (the automatic anchor). Tests:
`core/model-tests/features-patterns/src/surface_feature_copies_4557_tests.rs`
(the mock kernel: a patch of two regions mirrored about an off-centre plane
with Adjust and Identical gives two images with the reflected boxes; circular
copies of it, two per element; an extrusion and a patch mirrored together; a
patch of an opening copied; a stitched patch refused with the words that point
to Bodies, and Bodies copying the sewn body).

### stitch

```json
{"type": "stitch", "bodies": ["F2.b0", "F4.b0", "F6.b0"], "tolerance": 0.01}
```

The bodies' faces sewn together where their edges meet within `tolerance`
(mm; 0 for the kernel's own precision, 1e-6 mm). Inputs and code: as
[patch](#patch)'s (`features/stitch.rs`).

- The first body keeps its uid and becomes the sewn body: a solid where
  the faces close up (a closed shell), else a surface body; the others are
  consumed. The faces keep their names. Faces that meet nothing stay as
  they are, in the same body.
- Only open edges (a surface body's) are sewn. Several bodies none of
  which is sewn to another, one of them closed (a solid, or a surface
  without open edges), fail with `the bodies share no open edges to sew;
  to join solids use Combine` (`KernelError::STITCH_NOTHING_SEWN`), and the
  bodies stay as they were: solids that touch or overlap, or a solid and a
  surface body that meet nowhere, are refused, not given as one body of a
  solid and pieces it does not touch. Solids are joined by `combine` with
  `"operation": "join"`.
- One body alone is no refusal, and neither are surface bodies alone whose
  edges meet nowhere (farther apart than the tolerance): they become one
  surface body of their pieces, which a design may sew to other faces with
  a later stitch.
- `keep_appearances` (default false, left out when false; the panel's
  Keep Appearances): the faces of the bodies sewn into the
  first keep their looks ([Faces keeping tool
  appearances](solid-features.md#faces-keeping-tool-appearances)).
- Refused when added: no bodies (`no bodies to stitch selected`), a body
  twice (`body … is listed more than once`), a negative tolerance (`the
  stitch tolerance must not be negative, got …`).
- The `.solidcraft` import maps SolidCraft's stitches onto it.

Tests: `core/model/src/surface_tests.rs`, `geometry/tests/test_surfaces.cpp`
(`geometry.surfaces`: an open box of five patches stitched, the stitch
tolerance (plates it cannot sew gathered into one body), two solids that
touch or overlap and a solid with a plate it does not meet refused), the
`.solidcraft` test design `patch-stitch-thicken` (`cli.import_solidcraft`),
and `cli.stitch_solids_reported` (`tools/cli/stitch-solids-reported-test.cmake`,
a reported design under `MITCAD_MITCAD_REPORTED`,
skipped without it: its Stitch of four patterned surface lofts that meet
only at corner points gathers them, its Stitch of three solids fails naming
Combine, Combine Join makes them one body and a 5 mm Fillet rounds the
junction).

### thicken

```json
{"type": "thicken", "bodies": ["F3.b0"], "thickness": 2, "symmetric": false,
 "operation": "new_body", "participants": []}
```

Each surface body becomes solids by a wall `thickness` thick along its
faces' normals (their orientations applied), against them when negative,
or half of it to each side with `symmetric`. Inputs and code: as
[patch](#patch)'s (`features/thicken.rs`).

- `faces` thickens faces of surface bodies without the rest of their
  bodies: `"faces": [{"body": "F2.b0", "face": "F2:side(c4)"}]`, beside
  `bodies` or in its place (either may be left out, not both). The picked
  faces of one body are a sheet of their own (`Kernel::faces_sheet`): they
  keep their names, normals and the edges they share, and an edge to a face
  that is not picked is a free edge with a `wall`. Each source body makes
  one new body, those of `bodies` first, then those of `faces` in the order
  they first come. A face that is gone fails the feature (`the body has no
  face …`); neither the other faces nor the whole body are taken instead.
  Refused when added: a face twice, and a face of a body that `bodies`
  lists too (`body … and its face … are both selected to thicken`).
- `operation` and `participants` are an extrusion's; a join, cut or
  intersection without `participants` works on every body but the
  thickened ones (and mesh bodies). With `new_body` (or `new_component`)
  each surface body becomes one new body holding all its solids.
- New faces: `<feature>:front(<face>)` on the side the face's normal points
  to, `<feature>:back(<face>)` on the other, `<feature>:wall(<face>)` along
  the face's free edges (`#k` several).
- A body whose faces make parts that touch only at points (two fans lofted
  from sections that meet at an inner joint of each) is thickened part by
  part, the kernel's offset taking one connected shell at a time, and the
  parts' solids are joined (parts touching at a point stay solids of their
  own); with `new_body` such a surface's parts stay one body, as the
  surface was.
- A surface lofted between two curves that start at one point has a
  degenerated edge there and thickens.
- `symmetric` offsets the faces by half the thickness first and thickens
  that; a face of the half-way offset whose surface is only C0 as a whole
  (the offset of a surface continuous in its first derivative only where
  faces meet, as a loft through two smooth sections makes it) is thickened
  on the part of its surface over the face itself, which the kernel's
  offset takes. Where a face of the half-way offset is only C0 because its
  surface's basis has knots it is smooth across to its second derivative
  all the same (within 1e-7 mm), those knots are lowered first; the
  face is cut into pieces only at the knots that stay.
- Where the half-way offset cannot be thickened, because a face of it stays
  only C0 or because it had to be cut into pieces and the wall from them
  fails, the wall is built from the surface itself: half of it to each side,
  the two joined along the surface. A loft from a trimmed edge and its
  mirrored copy, stitched where they meet at an angle, thickens so. The
  result has two `wall` faces along a free edge (`#k`), one to each side. It
  fails naming the faces where the two halves cross (`the walls on the two
  sides of the surface cross at this thickness`).
- Where the surface's free edges cross a sharp crease between two of its
  faces at an angle (a projected curve cut across a box's edges, copied with
  an Offset Surface of 0), each wall ends where its free edge does, on the
  face's normal there. On the outside of the crease a flat face square to it
  closes the corner between the two normals: no part of the solid lies past
  the free edges. On the inside each wall ends in the plane halfway between
  the two faces, and a flat face in that plane closes the step between two
  walls that get there apart (one on each side of a point where their ends
  cross). Those faces are named `<feature>:wall` (`#k`
  several). Free edges that cross every crease at a right angle need none of
  it and keep the kernel's walls. With `symmetric` the solid over such a
  surface is built from the surface to each side and joined along it; the
  two halves of a `wall` face on one plane or one extruded curve are one
  face. The same holds at a corner of the surface's outline where several
  creases end (an outline through a corner of a box), if a free edge leaves
  there at an angle and every face of the surface is flat: the kernel's offset
  gives no sound solid there, so the solid is made face by face. On the outside
  each of the creases has its flat face, on the inside a face between two
  creases ends on the line where their two halfway planes meet. Three things
  stay the kernel's: a wall's end inside a crease with a curved face, a
  straight line that can leave the normals a little (0.012 mm on a band 1 mm
  thick with flat faces, before those were made exactly); creases that only
  the arc join takes, which are rounded on their outside; and these corners
  where several creases end, where Thicken mostly fails: any of a surface with
  a curved face; those where all free edges leave at a right angle; those whose
  creases fold to both sides; and on the inside those where the walls on both
  sides of a face between two creases, or walls elsewhere, cross each other (a
  box's corner with both free edges more than 45 degrees off their creases).
- Refused when added: no bodies (`no surface bodies to thicken selected`),
  a body twice, a thickened body among the participants (`body … is
  thickened; it cannot also be a participant`), a thickness of 0 (`the
  thickness must not be zero, got 0`). Refused when computed: a solid
  (`body F2.b0 (from Extrude1) is a solid; Thicken makes surface bodies
  solid`). The kernel fails where the wall does not close up into a solid
  (faces meeting at an inside corner the wall crosses).
- A face curved more tightly than the thickness on the side the wall goes to
  fails naming the face, painted, with its smallest radius of curvature there
  and how far the wall reaches (half the thickness with `symmetric`): `face
  F4:side(c1) is curved more tightly than the thickness on that side: its
  smallest radius of curvature there is 43.1 mm, and the thickness reaches 100
  mm to that side`. The kernel offsets such a face to its mirror image past the
  center of curvature, from which a sound but wrong solid can be built. The
  radius is measured along the face's normal: at the 40 mm end of a leaning
  cone it is more than 40. A tight place that the neighboring faces trim off
  the far side does not count. A `symmetric` solid must also hold the surface
  it is made from (`the wall does not lie around the surface at this
  thickness`).
- A thickness that closes a face fails naming the face and, for a planar
  one, its width (as [offset_surface](#offset_surface)'s
  distance does): `the thickness 1.1 mm closes face F2:side(c4):
  it is 2 mm wide, …`, the face painted. That is a face whose far side has
  nothing left in the solid (a strip between two walls the thickness
  brings together, as the 2 mm bottom of a U thickened 1 mm or more
  toward its inside), and a failed wall or one the shape checker finds
  not valid where the faces' offset alone (as Offset Surface makes it)
  loses a face. A solid reaching far past the faces' box (more than 23
  times the thickness: a face left untrimmed) fails too; no solid that is
  not valid or unbounded is made.
- The `.solidcraft` import maps SolidCraft's thickens onto it.

Tests: `core/model/src/surface_tests.rs`, `geometry/tests/test_surfaces.cpp`
(`geometry.surfaces`: thickening to either side and both), the
`.solidcraft` test design `patch-stitch-thicken` (`cli.import_solidcraft`),
`core/import-solidcraft/src/tests.rs`, a U sheet whose bottom closes in
`geometry.surface_modelling` and `cli.thicken_closes_face_reported`, a half
cone, a loft through three sections and a half cylinder thickened past and
within their curvature in `cli.thicken_past_curvature_8090`, a loft from a
trimmed edge stitched to its mirrored copy in
`geometry.thicken_mirrored_loft`, bands cut across a box's edges and an
arch's by a projected curve, one of them through a corner of the box, in
`geometry.thicken_oblique_creases`, picked faces of a U sheet alone, apart
and sharing an edge in `cli.thicken_picked_faces_8192`.

#### Hiding the thickened surface bodies

A command that makes a `thicken` start to thicken a surface body
(`add_feature` of a Thicken, or an `edit_feature` that gives one a body of
`bodies` it did not thicken before) hides that body in the same undo step,
so that the view shows the solid made of it, as a sketch hides when a
feature first uses it: the body's `visible` becomes false (the `bodies`
query lists it with `"visible": false`). The body stays in the design with
its faces and their names; Undo shows it again, and `set_body_visible`
shows it.

- Which Thicken thickens which body is compared before and after the
  command, so an edit that keeps them (another thickness, the operation), a
  recompute and a reopen leave a body shown by hand shown; another Thicken
  of the body hides it again.
- A body that is hidden already, or whose visibility follows a condition
  (`visible_when`), keeps it.
- A body of which only some faces are thickened (`faces`) keeps its
  visibility, as its other faces are still to be used; one whose picked faces
  are all it has at the marker hides as one of `bodies` does.
- The `participants`, and the bodies a join, cut or intersection without
  participants works on, keep their visibility;
  deleting or suppressing the Thicken later leaves the body's visibility as
  it is.
- The `.solidcraft` import shows a thickened surface again unless the file
  names it among its hidden bodies.

Code: `DocState::follow_thicken_use` (`core/model/src/document/bodies.rs`),
called beside `follow_sketch_use` in `Document::apply_inner`; the import's
`visibility` in `core/import-solidcraft/src/lib.rs`. Tests:
`core/model-tests/features-surface/src/thicken_hides_surface_3730_tests.rs`
(a ruled surface thickened as a new body and joined to its block, undo and
redo, shown by hand through an edit, a recompute and a reopen, a second
Thicken, a hidden body and a condition).

### boundary_fill

```json
{"type": "boundary_fill", "tools": ["F2.b0", "F4.b0"], "cells": [[15, 15, 15], [5, 5, 5]],
 "operation": "new_body", "remove_tools": false}
{"type": "boundary_fill", "tools": ["F2.b0", "F4.b0", "F6.b0", "F8.b0"], "planes": ["F9", "xy"],
 "cells": [[10, 10, 15]], "operation": "new_body"}
```

Solids made of the cells that tool bodies (and planes) enclose
(`features/boundary_fill.rs`, `Kernel::boundary_cells`,
`geometry/src/boundary_fill.cpp`), with `add_feature` and
`edit_feature`, preview, Undo and persistence; the application's Boundary
Fill command makes and edits it
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Boundary Fill").

- `tools`: solids and surface bodies (untrimmed and overlapping); with
  `planes`, `tools` may be left out.
- `planes`: plane references written as Split Body's plane tool is
  (origin planes `"xy"`, construction planes `"F9"`, planar faces `{"body",
  "face"}` as their whole plane, fixed planes `{"origin", "normal"}`);
  planes alone need four or more.
- `cells`: a point inside each cell to fill, in the coordinates of the
  feature's component. Two points in one cell fill it once, with a
  warning.
- With solid tools only, the tools' faces divide space into cells; a cell
  is all of the space inside every tool that holds its point and outside
  every other tool (several solids where that space falls apart).
- With a plane or a surface body among the tools, a cell is the closed
  region around its point that the faces of all the tools and the planes
  bound together (`Kernel::boundary_regions`: the faces divided once by
  OCCT's `BOPAlgo_MakerVolume`, every part of space they close off all
  round a region, faces that close nothing off left out). A plane is cut
  to a square reaching past the box of the tools and the points (with
  planes alone, of the points where three planes cross); the pieces of
  the i-th plane are named `<feature>:plane<i>`. A point in a region the
  tools leave open fails in words, `the tools do not close off the region
  of a cell: it is open where the surfaces end; …`, its places the point
  and points along the tools' free edges where the region leaks out
  (found by dividing the faces again inside a box that closes the region
  off); a point on a face fails too (`a point of the cells lies on a face
  of the tools: pick it inside …`).
- The preview's tool (`Evaluate::preview_tool`) is every closed region,
  which the panel draws see-through.
- `operation`: `new_body` (a body per cell, in the order of the points,
  `<feature>.b<i>`), `new_component` (the same in a new component), or
  `join`, `cut` and `intersect`: the cells together are one tool that
  works on `participants` as an extrusion's tool does (none: all bodies
  of the component, the tools that stay among them; a cut that splits a
  body makes bodies of the pieces, [Body ids of a split's
  pieces](solid-features.md#body-ids-of-a-splits-pieces)).
- `remove_tools` takes the tools out of the design before the operation;
  a removed tool cannot be a participant. Without it the tools stay as
  they are.
- `keep_appearances` (default false, left out when false; the panel's
  Keep Appearances): a cell's faces keep the looks of the
  tools they are pieces of, in the new bodies or the bodies the cells
  change ([Faces keeping tool
  appearances](solid-features.md#faces-keeping-tool-appearances)).
- Names: a cell's faces are pieces of the tools' faces and keep their
  names (`F2:top`, pieces of one face side by side merged again, others
  numbered `#k`), as a boolean keeps them; the fill gives no names of its
  own.
- Refused: no tools and no planes (`no tool bodies or planes selected`),
  a tool or a plane listed twice, a plane reference that is not a plane,
  fewer than four planes alone (`planes alone close off a region only
  with four or more`), no points (`no cells picked: a point inside each
  cell to fill`), participants of a new body. Failures: a point inside no
  tool (`the point (50, 50, 50) is inside no tool body: no enclosed cell
  there`) or on a tool's boundary, a point in an open region, a mesh body
  as a tool, a join, cut or intersection that reaches no participant
  (`the filled cells do not … any participant body`).
- The `.solidcraft` import maps the file's boundary fills onto it.

#### Boundary regions query

| Query | Fields | Result |
|---|---|---|
| `boundary_regions` | `tools`, `planes`, `points` (as the feature's) | `regions` [{`point`, `min`, `max`}], `places` (one per point): `{"region": i}`, `{"on_face": true}` or `{"open": true, "gap": [...]}` |

The closed regions of tools and planes for the panel, at the timeline
marker, with points placed among them
(`core/model-api/src/boundary_regions.rs`):

```json
{"query": "boundary_regions", "tools": ["F2.b0", "F4.b0"], "planes": ["F9"], "points": [[10, 10, 15]]}
→ {"regions": [{"point": [10, 10, 15], "min": [0, 0, 5], "max": [20, 20, 25]}],
   "places": [{"region": 0}]}
```

Each region has a point inside it (its centre of mass where that is
inside), in the order of the points (x, then y, then z). The regions are
those of the faces (as with a surface or a plane among the tools) also
for solids alone, whose cell holding such a point may be larger.

Tests: `core/model/src/boundary_fill_tests.rs` (mock kernel: surfaces and
planes as tools, the open region with its gap, the refusals, solid tools
alone), `geometry.boundary_fill` (`geometry/tests/test_boundary_fill.cpp`,
OCCT: four untrimmed, overlapping surfaces and two planes enclose one
box; a surface across a solid, the chosen cell cut out; a region open on
one side; planes alone), `cli.boundary_fill`
(`tools/cli/tests/boundary_fill.json`, a plane across a body too), the
`.solidcraft` test
design `boundary-fill` (`cli.import_solidcraft`), and the panel's UI test
`tools/ui-boundary-fill-test.sh`.

### midsurface

```json
{"type": "midsurface", "body": "F1.b0"}
{"type": "midsurface", "body": "F1.b0",
 "pairs": [{"face": "F1:side1", "opposite": "F2:offset(F1:side1)"}]}
```

The mid-surface of a thin-walled solid (`body`) as a new surface body,
for analysis meshes and sheet parts: the surface halfway through each
wall, the patches trimmed and joined where the walls meet
(`core/model/src/features/midsurface.rs`). The solid is not changed. The
application's command is Midsurface in the Surface tab's Create group,
and in Solid › Create ([app/COMMANDS-3.md](../../../../app/COMMANDS-3.md),
"Midsurface").

- `body`: the solid (a body with a solid; a surface or mesh body is
  refused).
- `pairs` (optional): the walls' face pairs, each a `face` of the body
  and the `opposite` face across the wall. Left out: the walls are
  searched for.

**The walls.** Without `pairs`, from points spread over each face a line
runs into the material against the face's normal; the face it first
meets, facing back, is a candidate. A candidate pair is a wall when its
faces are parallel planes, planes at an angle of up to 20 degrees (a
tapered wall), or offsets of each other at a constant distance (coaxial
cylinders and cones, concentric spheres, any surface and its offset:
points of each projected onto the other's surface lie the same distance
into the material, the normals facing back), the material lies between
them, they face each other over some region (the footprint: the region
of the mid-surface both project onto along its normal) and the wall is
thinner than that region is wide (twice its area over its perimeter): a
shelled box's rim and its bottom, or a block's opposite sides, are no
wall. With `pairs` only the pairs given are used, without the width
rule.

**The mid-surface.** A wall's mid-surface is the plane bisecting two
planes (halfway between parallel ones), else the first face's surface
moved half the thickness into the material (a cylinder of the mean
radius). Walls on the same plane are one patch (a plate whose top a rib
splits in two). Each patch is its mid-surface cut by the solid less the
other walls' material (each wall's slab: the material between its faces
over its footprint), so that it runs on through the material where
walls meet; the patches are split where they cross, and of each the
pieces that contain part of its footprint are kept: the parts past the
other patches' surfaces fall away. A rib standing on a plate gives the
plate's mid-surface whole, under the rib too, and the rib's from it up to
the rib's top; an L bracket two patches meeting at the corner; a
shelled box five patches meeting at their mid-surfaces and running up to
the rim. The pieces share their edges: one shell when no edge has more
than two faces, else one compound of the faces (three faces on the edge
where a rib meets a plate).

**Faces and the thickness.** A patch's faces are
`<feature>:mid(<a face of the wall's first side>)` (`#k` on each where a
patch is several pieces); the first side is the larger face, whose
outward normal the patch's normal follows. Each patch keeps its wall's
thickness, measured along its normal between the two sides over the
footprint: the mean, the least and the greatest (different only for a
tapered wall).

**Warnings, painted.** Faces the search finds no opposite face for are a
warning (`3 faces of the body have no opposite face across a thin wall;
the mid-surface leaves them out`) with the faces as its places on the
solid; a face along a wall's edge or where walls meet (one touching at
least two paired faces: a rim, a rib's top, a rounding between walls) is
not listed. Picked pairs that are no wall are a warning too (`a picked
face pair is not the two opposite faces of a wall; the mid-surface leaves
it out`), both faces painted.

**Refused, in words:** a pair naming one face twice (`a face pair names
the same face twice; pick the face opposite it`), a pair listed twice, a
face name that finds no face of the body, a body without a solid
(`Midsurface needs a solid body`), a solid without a thin wall (`No thin
wall was found in the body: …`) and picked pairs none of which is a wall
(`None of the picked face pairs are the two opposite faces of a wall`,
their faces painted). The feature follows its solid: a parameter that
makes the walls thicker moves the patches and their thicknesses.

#### Midsurface patches query

| Query | Fields | Result |
|---|---|---|
| `midsurface_patches` | `uid` (a Midsurface) | `uid`, `name` and `patches`, in a geometric order, each with `face` (its faces' name), `first` and `second` (the wall's faces on either side), `thickness`, `min_thickness`, `max_thickness` (mm) and `area` (mm²; the patch's own, its extensions included) |

```json
{"query": "midsurface_patches", "uid": "F3"}
```

From the stored result, no geometry computed
(`core/model-api/src/midsurface.rs`). Empty when the feature's last build
failed; a feature that is no Midsurface is refused.

Code: `core/model/src/features/midsurface.rs`,
`core/model-commands/src/document/midsurface.rs`,
`core/model-api/src/midsurface.rs`, `core/model-base/src/kernel.rs`
(`Kernel::midsurface`, `Midsurface`, `MidsurfacePatch`),
`core/ffi-kernel/src/kernel/midsurface.rs`, `core/cpp/bridge/midsurface.cpp`,
`geometry/src/midsurface.cpp`, `app/commands/MidsurfaceCommands.cpp`.
Tests: `geometry.midsurface` (`geometry/tests/test_midsurface.cpp`: a
shelled box, a ribbed plate and an L bracket within 1e-6 mm, a tapered
wall, a tube, a picked pair, the refusals),
`core/model-tests/features-surface` (`midsurface_tests.rs`, the mock
kernel: the new body, the patches and the query, a parameter change, the
painted warning, the refusals) and `cli.midsurface` (the three cases
through the model with their areas, boxes and thicknesses, the walls made
thicker, picked pairs, a block refused).

### offset_surface

```json
{"type": "offset_surface", "body": "F2.b0", "faces": ["F2:end(r{…})"], "distance": 2, "chain": false}
```

A new surface body of the faces (every face of the body when `faces` is
left out; with `chain` also the faces joined to them through smooth edges)
moved `distance` along their normals (the faces' orientations applied;
against them when negative; 0 copies them; any other number than a finite
one is refused: `the offset distance must be a number, got …`). Faces
`<feature>:offset(<face>)`. The body is not changed. OCCT offsets the faces
as one sheet (`BRepOffset_MakeOffset`, intersecting where neighbours meet);
a face curved more tightly than the distance on that side fails, named, as
[thicken](#thicken)'s does. A distance that closes
a face fails too, naming the face and, for a planar one, its width (`the
distance 1 mm closes face F2:side(c4): it is 2 mm wide, …`): OCCT leaves
nothing of such a face (a strip between two walls the offset brings
together) and its neighbours' offsets untrimmed. So does a result with a
face reaching far past the faces' box (more than 23 times the distance:
one left untrimmed) or one the shape checker finds not valid; no body of
unbounded faces is made. Inputs, code and tests:
[Surface modelling](#surface-modelling).

### ruled_surface

```json
{"type": "ruled_surface", "body": "F2.b0", "edges": ["E{…|…}"], "openings": [],
 "face": "F2:end(r{…})", "distance": 3, "mode": "tangent", "angle": 0.5,
 "direction": [0, 0, 1], "flip": false, "corners": "mitre"}
```

A new surface body: strips `distance` wide (more than 0) off chains of the
body's edges (`edges` and the free edges of `openings` together, each run
of them joined end to end a chain, open or closed; none branches). Each
edge leaves the face beside it (`face` where an edge lies between two
faces), and the strip goes

- `normal` (the default): along that face's normal;
- `tangent`: continuing the face, square to the edge, away from it;
- `angle`: at `angle` (radians) from the face's normal (or from
  `direction` when given), turned towards the tangent mode's direction;
- `direction`: along the fixed `direction`;

and the other way with `flip`. At a sharp corner of the chain the
neighbouring strips are `mitre`d (the default: their ends lean to meet
along the corner's bisector) or joined by a `round` sector turned about the
corner. Faces `<feature>:ruled(<edge>)`, for a free edge
`<feature>:ruled(<face>)` after the face it leaves (`#k` pieces), and
`<feature>:corner(<vertex>)`; the strips are sewn into one body.

Refused: no edges (`no edges selected`), a distance of 0 or less (`the
ruled surface's distance must be greater than zero, got …`), the direction
mode without `direction` (`a ruled surface along a direction needs the
direction`), the angle mode without `angle` (`a ruled surface at an angle
needs the angle`), a direction of no length (`the direction must have some
length, got …`); the kernel fails edges that branch (three at a vertex) and
an edge between two faces without `face`. Inputs, code and tests: [Surface
modelling](#surface-modelling), [Chains of edges](#chains-of-edges).

### extend_surface

```json
{"type": "extend_surface", "body": "F3.b0", "openings": [{"faces": ["F3:side(c1)"]}],
 "distance": 2, "mode": "natural"}
{"type": "extend_surface", "body": "F3.b0", "edges": ["E{…}"], "distance": -2}
{"type": "extend_surface", "body": "F3.b0", "openings": [{"faces": ["F3:side(c1)"]}],
 "to": {"sketch": "F5", "curves": ["c1"]}, "mode": "tangent"}
```

The surface body's faces extended past free edges (`edges` by name, or
`openings`), by `distance` (mm, along the surface) or up to an object
(`to`); a negative `distance` sets the boundary back instead ([Extend: a
setback and To Object](#extend-a-setback-and-to-object)). The body keeps
its id and its faces their names: each extended face stays one face; the
faces are sewn again where they meet.

- `mode`: `natural` (the default) continues the surface (an analytic
  surface its parameter range, a B-spline its polynomials), `tangent`
  leaves the edge tangent to it (G1), `curvature` also with its curvature
  (G2; both by OCCT's `GeomLib::ExtendSurfByLength`).
- A face is extended where it is bounded by its surface's parameter range
  only (four sides, no holes), and each edge must run along a side of that
  range (`unsupported: …` otherwise), except a planar face trimmed inside
  its plane and, with `natural`, a curved face trimmed inside its
  surface's range (below). `tangent` and `curvature` refuse a curved face
  trimmed inside its range or an edge that does not run along a side of
  it. Extending a whole periodic surface onto itself fails.
- Refused: no edges (`no edges selected`); both `distance` and `to`
  (`Extend takes a distance or an object to extend up to, not both`) or
  neither (`Extend needs a distance or an object to extend up to`); a
  distance of 0 (`the extension must not be zero (a negative one sets the
  boundary back), got 0`); the body itself as the object (`a surface
  cannot be extended up to itself`); a solid (`body … is a solid; Extend
  extends surface bodies`).

Code: `core/model/src/features/extend_surface.rs`,
`geometry/src/surface_offsets.cpp`. Inputs and the family's tests: [Surface
modelling](#surface-modelling).

#### Extending a trimmed plane

A planar face trimmed inside its plane (any outline, e.g. a wall cut at a
slant) is extended past straight edges of any direction: the plane
continued away from the face up to the line `distance` from each edge and
parallel to it, joined to the face as one face (every mode alike); past a
curved edge of such a face it takes the path past trimmed boundaries
(below). The extension's sides continue the face's neighbouring edges
(their tangents at the shared vertices, as straight lines), so a face cut
at a slant keeps its outline; where the neighbour is picked too, the two
end lines meet in a mitre and the corner is filled. A side is square to its
edge where the neighbour cannot be continued: it turns back into the face
(a reflex corner) or meets the end line at less than 15 degrees, or the
strip's two sides would cross before the end line.

Tests: `geometry/tests/test_surface_modelling.cpp`
(`test_a_trimmed_plane_is_extended_round_a_corner`: two adjacent
edges of a rectangle, one larger rectangle;
`test_a_trimmed_plane_falls_back_to_square_sides`: a reflex corner and a
neighbour under the angle limit) and the ctest
`cli.extend_slanted_plane_reported` (the reported design under
`MITCAD_MITCAD_REPORTED`: its slanted edge extended by 26, four edges, the
long edges one straight edge each).

#### Extending past trimmed boundaries

With `natural`, a curved face trimmed inside its surface's parameter range
(the rounded corners of an offset shell's outer rim), or an edge that does
not run along a side of that range, is extended so: the surface is
continued as it runs (an analytic surface is itself, a B-spline or Bezier
its end spans' polynomials carried on exactly, an offset surface the
offset of its basis continued; a sphere stops at its poles, `unsupported:
extend past where the face's surface ends`), and from each point of a
picked edge a geodesic of the surface runs square to the edge for
`distance`: the new end edge goes through their ends. The face keeps its
other edges, so its trims elsewhere stay; the sides of a run of picked
edges continue the face's neighbouring edges along the surface (square to
the edge where the planar path's sides are square), and picked edges of
one face that meet at a corner meet in a mitre (an inner corner, or one of
less than 30 degrees, is `unsupported`). A planar face trimmed inside its
plane takes this path past a curved edge, in every mode (the plane
continues as itself). Faces extended along their sides and faces extended
this way are sewn together; where the far corners of two neighbouring
faces' extensions lie apart by up to 0.01 mm (two surfaces tangent along
their shared edge, each continued its own way), the sewing takes that gap.

Tests: `geometry/tests/test_surface_modelling.cpp`
(`test_a_rounded_rim_is_extended_past_its_curved_corners`: the top of a
rounded slab, its corners spheres on tilted axes trimmed inside their
parameter ranges, and the same offset outwards, extended by 3 around the
whole rim as one joined surface, at one curved corner alone with the
neighbouring rims in place, and along one straight side)
and the ctest `cli.extend_rounded_rim_reported` (the reported offset shell
under `MITCAD_MITCAD_REPORTED`, extended 5 mm past its rounded rim whole, at
one curved corner alone and along one straight side alone).

#### Extend: a setback and To Object

- **Setback** (`distance` < 0): a strip as wide is taken off each face
  along its picked edges, measured along the face's own surface (the
  surface is kept, so `mode` does not matter). From each point of a run of
  picked edges a geodesic square to the edge, into the face, ends on the
  strip's inner boundary. Two picked edges that meet have their inner
  boundaries meet at the mitre (a corner sharper than 15 degrees each way
  is refused). At a run's end, where the face's neighbouring edge comes
  into the strip at 15 degrees or more, the inner boundary runs on until it
  leaves the face (the strip ends along the neighbour); where the
  neighbour runs on beside the edge's line or turns away, the strip ends
  square to the edge. The face is split along those curves
  (`BRepAlgoAPI_Splitter`) and the pieces bordering the picked edges are
  left out; the body keeps its id, its faces their names, and its faces are
  sewn again. Refused in words: a strip as wide as the face or wider
  (`nothing of the face would be left`), one that would cut the face into
  separate pieces, an inner boundary that would fold over itself (wider
  than a curved edge allows), strips along neighbouring picked edges that
  overlap past one of them, and an inner boundary that does not reach the
  face's boundary beside the edges.
- **To Object** (`to`, without `distance`): a reference ([`GeomRef`],
  `Want::Bound`): sketch curves of a planar sketch (`{"sketch", "curves"}`
  or `{"sketch", "curve"}`), an edge (`{"body", "edge"}`), a face
  (`{"body", "face"}`), a body (`{"body"}`, its faces; not the extended
  body itself) or a plane (an origin or construction plane, a fixed plane).
  Each face is extended as a positive distance extends it, in `mode`, far
  enough to pass the object (the farthest a point of the picked edges lies
  from it, a quarter more and 1 mm, doubled up to three times while it
  does not bound every face's continuation), then cut where the object
  meets the extended face, and the piece holding the face kept.
  - Curves and edges cut it where they fall onto it along its normals
    (`BRepOffsetAPI_NormalProjection`, within the face). A curve or edge
    that lies on the face's surface already (within the tolerances) cuts
    it as it is, the splitter using its parts within the face, as the
    projection follows a curve within the face's parameters only from
    where it finds it and does not carry it across a periodic surface's
    seam. A closed curve off a cylinder that runs across the seam is
    projected, and may be refused so.
  - Faces and planes cut it where they cross it.
  - Refused in words: an object that does not meet a face's continuation,
    one that meets only part of it (the surface would run on past it
    beside it) and one that crosses the face itself; an edge that gives no
    curve (`the edge … to extend up to gives no curve on body …`).
  - The kernel's `extend_surface_to` (`ExtendTarget`: curves in model
    space, the named faces of a body, or a plane). The object is a
    reference of the feature, so moving it recomputes the extend, and a
    face or edge that is gone fails it as any missing reference does.
- Code: `core/model/src/features/extend_surface.rs`,
  `geometry/src/surface_offsets.cpp` (`setback_face`, `extend_surface_to`).
- Tests: `geometry/tests/test_extend_setback_to.cpp`
  (`geometry.extend_setback_to`: strips off a rectangle past one edge, two
  round a corner and all four; a plane cut at a slant and an L; a disc's
  rim, refused past its centre; a half cylinder's top and straight side;
  the top opening of four walls; positive distances; the rectangle up to a
  line, the line moved and off the plane, a box's faces and a plane; the
  half cylinder up to a plane and a circle on it; the walls up to a plane;
  targets too short, beside the continuation and across the face refused;
  a step whose top runs on in one line past the picked edge, its square end
  stopping above a vertex of the face and, refused as separate pieces,
  ending exactly on it; the half cylinder up to an ellipse lying on its
  continuation and a circle, both starting on the continuation) and
  `core/model-tests/features-surface/src/extend_setback_to_3666_tests.rs`
  (the mock kernel: the setback passed on, zero refused, every kind of
  object, a moved target recomputed, saving and reopening, a missing target
  failing cleanly).

### trim_surface

```json
{"type": "trim_surface", "body": "F3.b0", "tool": "F4", "offset": 2, "extend": true,
 "keep": [[50, -1, 4]]}
{"type": "trim_surface", "body": "F3.b0", "tool": {"sketch": "F5", "curves": ["c1", "c4"]},
 "direction": [0, 0, 1], "keep": [[10, 5, 0]]}
{"type": "trim_surface", "body": "F3.b0", "tool": "F4", "keep_all": true}
```

A surface body cut by `tool` and only the pieces kept that the `keep`
points (mm, the component's coordinates; at least one) pick, the piece
nearest each. With `keep_all` (no `keep` then) every piece
stays, two or more, each a sheet of its own in the same body: the pieces
share no edge, so `keep_pieces` tells them apart. Faces joined at an edge
inside a tool body stay joined, and the tool must cut at least one sheet of
the body apart: sheets that were apart before do not count. The tool is `split_face`'s
([Face features](face-features.md#face-features-in-common)):
a plane (moved `offset` along its normal), a face of any body (continued
along its surface with `extend`, the default), a body, or sketch curves,
open or closed, swept both ways along `direction` (the sketch's normal when
left out; with `extend`, open chains that do not reach across the body are
lengthened first, as `split_body`'s: [Extend Splitting Tool lengthens open
sketch curves](solid-features.md#extend-splitting-tool-lengthens-open-sketch-curves),
`TrimSurfaceDef::curve_chains`). Pieces are the faces cut apart and joined
again where their edges meet away from the tool. The body keeps its id and
its faces their names (`#k` for the pieces of one face). A preview shows the
extended tool ([The extended tool of a split or
trim](solid-features.md#the-extended-tool-of-a-split-or-trim)).

```json
{"type": "trim_surface", "body": "F5.b0", "tool": {"feature": "F6"}, "keep": [[45, 40, 5]]}
```

The tool may also be a [curve feature](sketch-3d.md#curve-features)'s
curve lying on the surface, `{"feature": "F6"}` (`features/cut_tool.rs`,
`CutTool`): the surface is cut where the curve lies, with no sweep (the
kernel's `TrimTool::OnSurface`, `geometry/src/surface_edits.cpp`: each edge
of the curve imprinted on the faces by the general fuse). The curve's
pieces are its runs that join end to end (`cut_tool::curve_chains`).

- With `extend`, an open curve is lengthened at each free end that lies
  inside a face: along its tangent there in the face's parameters, to the
  boundary of the face it ends on (a face's whole period, a cylinder's
  side, counts half a turn each way). An end on a face's edge stays.
- The curve must lie on the body within 0.01 mm (the import's geometric
  tolerance): its edges are measured at 25 places each and
  given that distance as their tolerance. Farther, the feature fails with
  `the curve does not lie on the surface: pick a curve drawn on it` (the
  place farthest off painted, the distance in the detail); a curve that
  does not part the surface with `the curve does not cut the surface
  apart: it must run across it from boundary to boundary or close on
  itself`.
- `offset` (`only a plane can be offset, not a curve feature's curve`) and
  `direction` (`a direction applies to sketch curves, not a curve
  feature's curve`) are refused with a curve, and a feature that makes no
  curve as a surface extrusion's `curves` refuses it. The curve feature is
  a reference of the trim, read on every recompute: suppressed or failed,
  it has no curve and the trim says so. No extended tool preview is drawn
  for a curve.

Refused: a solid (`body … is a solid; Trim trims surface bodies (Split Body
divides solids)`), the body as its own tool (`body … cannot trim itself`),
no keep point (`no point picks the pieces to keep`), keep points beside
`keep_all` (`keep_all keeps every piece: leave out the keep points`), a
keep point that is not finite; the kernel fails a tool that does not cut the surface apart. A
face of the body or of a tool body that lies on a cylinder, cone, sphere,
torus or revolved surface across the surface's seam line without going
round its axis (a cap cut out of a cone over its seam line) is cut the same
wherever its edges start: a cut that fails or comes out invalid is made
again with such faces on their surface turned so that the seam line lies
opposite them, the same points, before it is refused (test:
`cli.trim_cone_cap_beside_seam_reported`).
Tests of the curve tool: `curve_feature_cut_5358_tests.rs`
(`core/model-tests/features-surface`, mock kernel),
`core/model/src/features/cut_tool.rs`, `geometry.surface_modelling`
(`test_curves_on_faces_split_them`)
and the Linux UI test `tools/ui-curve-feature-tools-test.sh`. Tests of
`keep_all`: `geometry.surface_modelling`
(`test_a_trim_keeps_every_piece_as_a_sheet`), `cli.trim_keep_all_pieces`
and `tools/ui-trim-keep-all-test.sh`.
Inputs, code and tests: [Surface modelling](#surface-modelling).

### untrim_surface

```json
{"type": "untrim_surface", "body": "F8.b0", "face": "F8:end(r{…})", "holes": true,
 "outer": false, "in_place": false}
```

A face restored towards its surface: `holes` (the default) takes its holes
away, `outer` puts its outer boundary back at the surface's own bounds (a
surface without bounds, such as a plane or a cylinder, at the face's span);
at least one of them (`untrim takes the holes away, the outer boundary out,
or both`). The face may be of a solid or a surface body; the result is a
new surface body of one face, `<feature>:untrim(<face>)`. With `in_place`
the face of a surface body is untrimmed where it is: the body and the face
keep their names (a solid is refused: `body … is a solid; a face is
untrimmed in place on a surface body`). Inputs, code and tests: [Surface
modelling](#surface-modelling).

### unstitch

```json
{"type": "unstitch", "body": "F1.b0", "faces": ["F1:end(r{…})"]}
```

A body taken apart into surface bodies: each face in `faces` its own new
body (`<feature>.b0`, `.b1`, … in the order named) and the faces left one
surface body that keeps the body's id. Without `faces` every face comes
apart: the first stays the body, each other one a new body. A solid comes
apart into surfaces; the faces keep their names. A face taken out and its
body removed can be patched back into a solid ([patch](#patch)'s `stitch`).
Inputs, code and tests: [Surface modelling](#surface-modelling).

### reverse_normal

```json
{"type": "reverse_normal", "body": "F3.b0", "faces": []}
```

The surface body's faces in `faces` (every face when left out) turned over:
their normals point the other way, which decides the side
[thicken](#thicken), [offset_surface](#offset_surface) and the ruled
surface's normal mode go to. The body and the faces keep their names. A
solid is refused (its normals point out of its material: `body … is a
solid; Reverse Normal turns faces of surface bodies`). Inputs, code and
tests: [Surface modelling](#surface-modelling).

### blend_surface

```json
{"type": "blend_surface",
 "from": {"body": "F2.b0", "openings": [{"opening": {"faces": ["F2:side(c1)"]}, "at": [[10, 0, 5]]}],
          "continuity": "g1", "bulge": 0},
 "to": {"body": "F4.b0", "edges": ["E{F4:bottom|F4:side0}"], "face": "F4:side0", "continuity": "g2"},
 "stitch": false, "reverse_pairing": false}
```

A new surface body of one face `<feature>:blend` bridging the chains `from`
and `to` ([Chains of edges](#chains-of-edges); both open or both closed; a
closed pair starts the second where it is nearest the first's start).

- Each end leaves its chain through the edges (`g0`: straight towards the
  other end), tangent to the face beside it (`g1`, the default) or also
  curved as it (`g2`), with a speed of the chord between the chains times
  `1 + bulge` (`bulge` 0, the default, the plain bridge, more fuller, down
  to -0.9 flatter; less is refused: `the blend's from bulge must be -0.9 or
  more, got …`).
- The chains are sampled by length (about a station a millimetre, 16 to
  200) and the surface, cubic across (quintic with a `g2` end), is fitted
  through the stations: its edges lie within a few micrometres of the
  chains.
- `stitch` (default false): the blend is sewn onto both bodies within
  0.01 mm, into `from`'s body, which keeps its id; `to`'s body (when
  another) is consumed and no new body is made.
- `reverse_pairing` (default false): two open chains meet at the other
  corners than the automatic pairing gives (the pair of ends whose
  distances add up to less); each end keeps its own face and continuity.
  Closed chains keep their seam matching.
- A side's chain is checked as a chain of edges; its refusals start with
  `the blend's from side: …` or `the blend's to side: …`.

Inputs, code and tests: [Surface modelling](#surface-modelling).

### boundary_surface

```json
{"type": "boundary_surface", "boundary": [
   {"sketch": "F1", "curves": ["c1", "c2"], "continuity": "g1"},
   {"body": "F3.b0", "openings": [{"opening": {"faces": ["F3:side(c1)"]}}], "continuity": "g1"}]}
{"type": "boundary_surface", "u": [{"sketch": "F1", "curves": ["c1"]}, {"point": [5, 5, 10]}]}
{"type": "boundary_surface", "u": [{"sketch": "F1", "curves": ["c1"]}, {"sketch": "F1", "curves": ["c3"]}],
 "v": [{"sketch": "F1", "curves": ["c2"]}, {"sketch": "F1", "curves": ["c4"]}]}
```

A new surface body of one face `<feature>:boundary`, either a filled loop
(`boundary`, Boundary Surface's Type Fill a Loop) or a network (`u` and
`v`, Type Network). Each curve entry is one of:

- a chain of sketch curves (`sketch`, `curves`, `chain`; a planar or a 3D
  sketch, projected curves too);
- a chain of edges ([Chains of edges](#chains-of-edges): `body`, `edges`,
  `openings`, `face`);
- the curve of a feature that makes one (`feature`;
  `FeatureDef::makes_curve`: a Blend Curve, an Intersection Curve, a Helix
  Curve, an Isoparametric Curve, a Curve on Face, an Offset Curve, a
  Composite Curve, ...), named as a path names it, one entry per feature
  ([Network curves of curve features](#network-curves-of-curve-features),
  [Fill a Loop through curve features](#fill-a-loop-through-curve-features));
- a `point` (`[x, y, z]`, mm).

Forms:

- `boundary`: a closed loop of curves (one closed chain, or chains end to
  end), filled (`BRepOffsetAPI_MakeFilling`). Each meets the face beside
  its edges, or along sketch curves the sketch's plane, with its
  `continuity` (`g0`, the default, `g1`, `g2`); sketch curves that lie in a
  plane `normal_to` leave it at right angles instead ([Leaving a plane at
  right angles](#leaving-a-plane-at-right-angles)). No points. See [A loop
  through several sketches](#a-loop-through-several-sketches) and [A loop
  over the edges of several bodies](#a-loop-over-the-edges-of-several-bodies).
- `guides` (with `boundary` only): curves inside the loop that the face
  runs through without being bounded or split by them: [Guide curves of a
  loop](#guide-curves-of-a-loop).
- `u` (two or more) and `v` (none, or two or more): a network. Without `v`
  the surface is lofted through `u` in order, the first or the last of
  which may be a point (a cone-like patch); with `v` it runs through every
  curve each way (`GeomFill_Gordon`: a Coons patch of two each way), every
  `u` crossing every `v` ([Network curves](#network-curves), [A network
  whose curves run on past their crossings](#a-network-whose-curves-run-on-past-their-crossings),
  [A network of arcs and straight lines](#a-network-of-arcs-and-straight-lines)).
  No points with `v`. The outer curves (the first and the last of `u`, and
  of `v` when given) may meet a face with their `continuity` (`g1`, `g2`):
  edges the face beside them (`face` where an edge lies between two),
  sketch curves and a feature's curve the face `to_face` names (`{"body",
  "face"}`): [A network meeting faces along its outer
  curves](#a-network-meeting-faces-along-its-outer-curves); or, sketch
  curves and a feature's curve, leave the plane `normal_to` at right angles
  ([Leaving a plane at right angles](#leaving-a-plane-at-right-angles)). An
  inner curve has no continuity.

Refused when added, in words:

- both forms (`a boundary surface fills a loop or runs through a network,
  not both`); neither a loop nor two curves one way (`a boundary surface
  needs a loop of curves, or two curves or more one way`); one crossing
  curve (`the crossing curves must be two or more`);
- an entry of none or several kinds (`a boundary curve is sketch curves, a
  body's edges, a feature's curve or a point, one of them`); `curves`,
  `chain` or `portions` without `sketch` (`sketch curves of a boundary need
  their sketch`); `edges`, `openings` or `face` without `body` (`edges of a
  boundary need their body`); a feature that makes no curve;
- a point in a loop (`a boundary loop is made of curves, not points`), a
  point among the crossing curves (`the crossing curves cannot be points`)
  or one way other than first or last, or with crossing curves (`a point
  can only be the first or the last of the curves one way, without crossing
  curves`); a point that is not finite or has a continuity (`a boundary
  point has no continuity`);
- `to_face` on edges (`a face to meet is picked for sketch curves or a
  feature's curve; edges meet the face beside them`) or in a loop or on a
  guide (`a face to meet is for an outer curve of a network; a boundary
  loop meets the faces beside its edges or its sketches' planes`);
- `normal_to` beside `to_face`, on edges or a point, with `g0`, on a guide,
  or naming anything but a plane ([Leaving a plane at right
  angles](#leaving-a-plane-at-right-angles));
- in a network: a continuity or a face on an inner curve, a sketch curve or
  feature's curve with `g1` or `g2` but neither `to_face` nor `normal_to`,
  a `to_face` with `g0` ([A network meeting faces along its outer
  curves](#a-network-meeting-faces-along-its-outer-curves)); `portions`
  (`portions to keep are for the curves of a boundary loop; a network runs
  through whole curves`);
- in a loop: a feature's curve with a continuity, listed twice, or both a
  boundary curve and a guide ([Fill a Loop through curve
  features](#fill-a-loop-through-curve-features)); the guides' refusals
  ([Guide curves of a loop](#guide-curves-of-a-loop)).

The feature refers to every sketch, feature, body and face it reads: it
comes after them and is made again when they change. Patterns and mirrors
copy it: [Patterns and mirrors of a Patch or a Boundary
Surface](#patterns-and-mirrors-of-a-patch-or-a-boundary-surface).

Code: `core/model/src/features/boundary_surface.rs`,
`core/model-base/src/surface_modelling.rs` (`BoundaryCurves`),
`geometry/src/surface_fills.cpp`, `app/commands/SurfaceCommands.cpp`
(`boundarySurfaceCommand`). Tests: the subsections below and [Surface
modelling](#surface-modelling).

#### A loop through several sketches

A loop may take sketch curves of several sketches, planar and 3D, listed in
any order, one entry per sketch or more:

```json
{"type": "boundary_surface", "boundary": [
   {"sketch": "F1", "curves": ["c1"], "chain": true, "continuity": "g1"},
   {"sketch": "F3", "curves": ["c3"], "chain": true},
   {"sketch": "F2", "curves": ["c1"], "chain": true, "continuity": "g1"}]}
```

Each entry's curves are read as the runs they make: curves joined at their
ends (within the paths' join tolerance, by the curves' size) are one chain,
and the curves of a sketch the loop passes twice (two runs in one entry)
are two chains. The chains are then joined end to end in the loop's order
before the kernel fills them, whatever order they are listed in:

- Without a chain of edges, the chains must close into one loop. Refused at
  evaluation, in words: `the boundary curves do not close into a loop: a
  curve ends with no curve going on` (agents read the sketch and the point:
  `… the curves of Sketch1 end at (x, y, z) with no curve going on`), `the
  boundary curves do not make one loop: more than two of them meet at (x,
  y, z)` (where no curve cuts another), `… they close into several`.
- With one chain of edges, chains of curves that make one open path run
  along it from a free end, and the edges close the loop after them.
- Anything else (a closed chain beside others, several chains of edges,
  chains that make no one path) is passed as listed, for the kernel to join.

Each chain keeps its entry's `continuity`: `g1` against the sketch's plane
for a planar sketch's curves.

**Curves cut at their joins.** A loop of sketch curves only (no edges, no
point) cuts its curves where an end of one lies on another, not at its end,
before joining them into the loop, and its entries may have `portions` to
keep ([Curve portions and profiles across
sketches](sketch-projections.md#curve-portions-and-profiles-across-sketches),
`read_cut_loop`). A loop with a chain of edges is read without cutting.
Guides and a network's curves take no `portions` (`a guide curve is taken
whole: it keeps no portions`, `portions to keep are for the curves of a
boundary loop; a network runs through whole curves`). An arc `c4` of F2
from the end of the line `c3` of F1 to a point inside it fills to that
point; the line's tail lies outside the surface:

```json
{"type": "boundary_surface", "boundary": [
   {"sketch": "F1", "curves": ["c3"]},
   {"sketch": "F2", "curves": ["c4"]}]}
```

**The face's edges on the curves.** The kernel's fill joins the chains
where their ends lie within the same join tolerance as the model
(`join_within_model_tolerance` in `geometry/src/surface_fills.cpp`), so the
face's edges share their corners. The loop fills to one face whose edges
are the boundary curves themselves: each edge lies on its curve, along all
of it, within 0.000001 mm, with or without `g1` on the planar sketches'
entries and whichever way each curve runs. The face's surface follows the
edges as closely as the fill approximates it. The plate's G0 error is
measured before the B-spline approximation, so it may understate the
mismatch on the final surface; for each edge the kernel checks the final
pcurve against its 3D curve over their shared parameter range with OCCT's
maximum-distance checker, and the edge's tolerance covers that result. The
filled face passes OCCT's geometric validity check before it is returned.

**The fill's continuity.** `g2` along edges reaches the filling as its
order 2 (`order_of`): the filling hands its continuity on as the plate's
order 0, 1 or 2. Where the B-spline approximation of the filled plate turns
its normal by more than 0.002 rad along a `g1` or `g2` curve (next to a
joint where two tangent chains meet in line and bend opposite ways), the
plate is approximated again with smaller patches there (OCCT port patch
4214); other fills are approximated once.

In the application (app/COMMANDS.md, "Surface modelling"): Boundary Surface
is enabled by any sketch, 3D sketches too; Fill a Loop's Boundary Curves
take curves of several sketches, one entry for each sketch in the order its
first curve was picked, Tangent to Sketch Plane making the planar sketches'
entries `g1` (shown only while a planar sketch's curves are picked), Edge
Continuity shown only while Boundary Edges or Open Edges Of hold something;
editing such a feature lists all its sketches' curves. Boundary Surface's
Portions to Keep sets `portions` (app/COMMANDS.md, "Portions of curves and
profiles across sketches").

Code: `core/model/src/features/boundary_surface.rs` (`read_loop`, `runs`,
`loop_order`, `read_cut_loop`), `geometry/src/surface_fills.cpp`
(`join_within_model_tolerance`, `fill`), `app/commands/SurfaceCommands.cpp`
(`boundarySurfaceCommand`). Tests:
`core/model-tests/features-surface/src/surface_modelling_tests.rs`
(`a_boundary_loop_joins_curves_of_several_sketches_end_to_end`,
`a_boundary_loop_runs_its_curves_as_one_path_before_a_chain_of_edges`),
`core/model-tests/features-surface/src/curve_portions_3212_tests.rs`,
`geometry.surface_modelling`
(`test_a_loop_through_three_sketches_fills_to_edges_on_its_curves`: an arc
and a line of two sketches on parallel planes and a curve of a 3D sketch
over a hump, filled without continuity, with `g1`, with the line run
against the loop and with two sketches' curves ending 0.0000005 mm apart;
the checks cover the validity of the face and of a shell sewn to its
straight side, the sampled gap for each edge against its own tolerance, and
the tilt from the sketches' plane).

#### A loop over the edges of several bodies

A loop may take chains of edges of several bodies, surfaces and solids,
each an entry of its own with its own `continuity` (surfaces round a hole,
trimmed and swept on their own, filled without stitching them first,
tangent to some and only touching others):

```json
{"type": "boundary_surface", "boundary": [
   {"body": "F5.b0", "openings": [{"opening": {"faces": ["F5:side(c3)"]}, "at": [[10, 0, 15]]}]},
   {"sketch": "F6", "curves": ["c5", "c6"]},
   {"body": "F2.b0", "openings": [{"opening": {"faces": ["F2:side(c3)"]}, "at": [[10, 0, 5]]}],
    "continuity": "g1"}]}
```

- The model reads each entry as a chain of edges ([Chains of
  edges](#chains-of-edges)); a loop with two chains of edges or more is
  joined by the kernel. Each chain's edges are a working copy of its body,
  so two bodies' chains share no vertex: `join_chains_of_bodies` joins each
  end of a chain (or of a chain of sketch curves in the same loop) to the
  nearest end of another chain when they lie within 0.01 mm (Stitch's
  default tolerance, the import's geometric tolerance), the two copies'
  vertices' tolerances raised to their distance, so that the filling closes
  the loop and the face's edges share their corners.
- An end with no other chain's end that near is refused: `boundary surface:
  the loop does not close: there is a gap between two of its boundary
  edges`, both ends painted as the failure's places, and for agents
  `boundary N ends 0.05 mm from boundary M, more than 0.01 mm` (1-based, in
  the loop's order).
- Separate surfaces round a hole often lie edge on edge: a side of the hole
  is then a part of a longer free edge that runs on along a neighbouring
  surface, and another chain ends on that edge, not at its end. As Stitch
  splits such edges where the others meet them, the fill first cuts them
  (`cut_at_joins`, as a loop of sketch curves is cut): an end of a chain
  that lies on another chain within 0.01 mm, not at its end, cuts that
  chain there, and each chain keeps its part between its two joins (its
  ends that meet other ends or lie on others, and the places others end on
  it); the parts beyond are left out. The parts keep their edges' curves on
  their faces, so G1 and G2 still follow those faces. A chain with fewer
  than two joins is the gap above; one with more could close the loop more
  than one way and is refused: `boundary surface: the loop could close more
  than one way: more than two boundary edges meet one of them`, the places
  painted, and for agents `boundary N is met at M places; a loop meets each
  boundary at two`.
- Loops with one chain of edges (with or without sketch curves) and loops
  of sketch curves alone are joined by the model ([A loop through several
  sketches](#a-loop-through-several-sketches)); a closed chain among others
  is left to the filling. The bodies are not changed.

The panel (app/COMMANDS.md, "Boundary Surface over the edges of several
bodies") makes one entry of each body's picks and opens every loop whose
chains of edges are one entry per body.

Tests: `geometry/tests/test_surface_modelling.cpp`
(`test_a_loop_of_the_edges_of_several_bodies_is_filled`: four walls of a
rectangle, each a body of its own, filled through their top edges into the
flat lid; one wall 0.005 mm taller still closes, 0.05 mm taller is refused
with both ends painted; a wall's top edge at G1 and another wall's bottom
edge at G1 joined by two sketch lines at G0 fill the plane between them),
`core.boundary_bodies_reported` (`core/tests/test_boundary_bodies_reported.cpp`,
a reported design under `MITCAD_MITCAD_REPORTED`,
skipped without it: rolled back before the stitches, a boundary surface
over the separate surfaces' edges along the hole, G1 to the two swept
surfaces and G0 to the rest, is one valid face along the hole, tangent to
the swept surfaces, and the same after the design is written and read
again) and the Linux UI test ui-surface-boundary-chains (in tools/).

#### Guide curves of a loop

A loop may have `guides`: curves inside the loop that the filled face runs
through, as a bowl's depth curves inside its rim:

```json
{"type": "boundary_surface",
 "boundary": [{"sketch": "F1", "curves": ["c1", "c5", "c9", "c13", "c17", "c21", "c25"]}],
 "guides": [{"sketch": "F2", "curves": ["c3"]}, {"sketch": "F4", "curves": ["c2", "c6"]}]}
```

- The loop alone bounds the face: its edges are the loop's curves, and no
  guide bounds or splits it (the guides are the filling's free constraints,
  `BRepOffsetAPI_MakeFilling::Add(edge, GeomAbs_C0, false)`).
- A guide entry is one sketch's curves (planar or 3D), one entry per
  sketch, each curve a guide of its own, so the curves need not join each
  other or the loop (they usually end on it; `chain` adds the curves
  joined to them); or a curve feature's curve,
  `{"feature": "F8"}`, one continuous guide of all its pieces ([Fill a Loop
  through curve features](#fill-a-loop-through-curve-features)). A guide
  has no continuity, no `to_face` and no `portions`; edges and points are
  no guides.
- The face must lie within 0.01 mm (`kGuideTolerance`) of every guide and
  of the loop's curves. Refused at evaluation, in words: `the surface does
  not run through a guide curve (a guide must lie inside the loop)`, its
  detail naming the guide and its gap (`the face runs 0.0345 mm off guide
  curve 2 (c6) at its farthest, more than 0.01 mm`), its places the guide
  painted and the farthest point last; `the surface through the guide
  curves does not follow the loop closely enough`; `the loop could not be
  filled through its guide curves`.
- Refused when added: guides of a network (`guide curves are for a boundary
  loop; a network runs through its curves`), a guide of edges or a point
  (`a guide curve of a boundary loop is sketch curves or a curve feature's
  curve`), a guide sketch without curves (`a guide curve of a boundary loop
  needs its curves`), a guide with a continuity or a face (`a guide curve
  has no continuity: the surface runs through it`), `portions` on a guide,
  and a curve that is both one of the loop's and a guide (`c5 is both a
  boundary curve and a guide curve of the loop`).
- The guides are references of the feature: an edited guide sketch makes
  the face again.

In the application (app/COMMANDS.md, "Surface modelling"): Fill a Loop has
Guide Curves (`guides`, one entry per sketch in the order its first curve
was picked); editing the feature restores them. A loop of sketch curves
whose sketch has other curves joined to it (a handle beside a bowl's rim)
is picked with Chain Selection off.

Code: `core/model/src/features/boundary_surface.rs` (`read_guide`,
`BoundarySurfaceDef::guides`), `core/model-base/src/surface_modelling.rs`
(`BoundaryCurves::Loop`), `geometry/src/surface_fills.cpp` (`fill`,
`guide_edges`, `check_guided`), `app/commands/SurfaceCommands.cpp`
(`boundarySurfaceCommand`, `patchCommand`). Tests:
`core/model-tests/features-surface/src/boundary_guides_tests.rs`,
`geometry/tests/test_boundary_guides.cpp` (`geometry.boundary_guides`: a rim
of seven arcs and two crossing guide arcs filled to one valid face of seven
edges within 0.01 mm of both; the same rim without guides the flat disc; a
guide outside the loop and a point refused),
`tools/ui-surface-boundary-guides-test.sh`, and on a reported bowl design
(under `MITCAD_MITCAD_REPORTED`, never committed) `cli.boundary_guides_reported`
(`tools/cli/tests/boundary_guides_reported.json`): the bowl's rim of seven
projected arcs filled flat without guides (its region's area), and through
its four depth curves of three sketches to one face of the rim's seven
edges that hangs down to the guides' lowest point; an edit of a guide
sketch's radius makes it again deeper, and back the same; the handle's arc
outside the rim as a guide refused.

#### Fill a Loop through curve features

A loop's `boundary` and its `guides` take, beside sketch curves and chains
of edges, the curve of a feature that makes one (a Blend Curve, an
Intersection Curve, a Composite Curve, a Curve on Face, an Offset Curve,
...), named as a path names it, one entry per feature, as a network's
curves do. A bridge between two separate surfaces, their free edges tangent
(G1) and two Blend Curves between their corners:

```json
{"type": "boundary_surface", "boundary": [
   {"feature": "F5"}, {"feature": "F6"},
   {"body": "F3.b0", "openings": [{"opening": {"faces": ["F3:side(c5)"]}, "at": [[0, 5, 5]]}], "continuity": "g1"},
   {"body": "F4.b0", "openings": [{"opening": {"faces": ["F4:side(c5)"]}, "at": [[40, 5, 20]]}], "continuity": "g1"}]}
{"type": "boundary_surface", "boundary": [{"sketch": "F12", "curves": ["c9", "c10", "c11", "c12"]}],
 "guides": [{"feature": "F13"}]}
```

- Each such curve is read as its pieces in order along it
  (`EvalContext::feature_curve`, `one_feature_curve`), in space as the
  feature made them, and given to the kernel as one chain of curves: a
  boundary curve joined end to end with the loop's other chains (the loop's
  order and closing as for sketch curves and edges), a guide one continuous
  guide the face runs through, bounding and splitting nothing. The surface
  runs through such a curve (G0): it has no face beside it and no plane, so
  the kernel's fill takes it as a sketch curve at G0, and the faces beside
  the loop's edges keep their own continuity (`continuity` of each chain of
  edges).
- The feature refers to each such feature (`references`): it comes after
  it and is made again when it changes.
- Refused when added, each in words that name the input (a person reads
  which role, agents which feature): a feature that makes no curve (`a
  boundary curve of the loop is a feature that makes no curve`, `a guide
  curve of the loop is …`); a continuity on a feature's boundary curve (`a
  curve feature's curve in a boundary loop has no continuity: the surface
  runs through it`) or guide; `chain` or `portions` with it (`sketch curves
  of a boundary need their sketch`); one feature twice among the boundary
  curves or among the guides (`a curve feature is a boundary curve of the
  loop more than once`, `… a guide curve of the loop more than once`) or in
  both (`a curve feature is both a boundary curve and a guide curve of the
  loop`).
- Refused when the fill is made: a feature's curve with no pieces (`a
  boundary curve of the loop has no curve`, `a guide curve of the loop has
  no curve`) or pieces that do not join end to end, within the join
  tolerance of their size (`a boundary curve of the loop is not one
  continuous curve: its pieces do not join end to end`, the same for a
  guide; the agents' detail names the feature and the two pieces), and a
  loop that does not close. A feature's guide is held to the face as a
  sketch guide is (within 0.01 mm, `check_guided`): a guide with a sharp
  kink inside it (two lines meeting at a peak) is not one a smooth face
  follows that closely, and the fill is refused in those words; a smooth
  curve of several pieces (arcs meeting tangent) is followed.
- Sketch curves cut at their joins and their portions apply to loops of
  sketch curves alone.
- Code: `core/model/src/features/boundary_surface.rs` (`Role`,
  `BoundaryCurveRef::check`, `read`, `read_guide`, `one_feature_curve`).
  Tests: `core/model-tests/features-surface/src/boundary_loop_feature_curves_4714_tests.rs`
  (the bridge of two bodies' edges at G1 and two Blend Curves given to the
  kernel as listed, its references, save and reopen, made again when a
  blend changes to Curvature or a body moves; a Composite Curve of two
  pieces bounding a loop and another guiding it; the refusals; a Move's
  curve of two stretches apart as a guide and as a boundary curve),
  `cli.boundary_loop_feature_curves` (the geometry kernel: the
  bridge of two flat surfaces filled as one face, sewn to them and tangent
  along both edges within 0.5°, with the blends Tangent and Curvature; a
  Composite Curve of two tangent arcs, an arch, bounding a loop of five
  edges up to its top, the loop of a patch of a cylinder with an arch at
  its back too; another arch guiding a flat square up to it with four
  edges; the refusals; saved and reopened).

#### Network curves

A network's `u` and `v` take sketch curves, edges, a feature's curve and
(in `u` without `v`) a point. Edges come as Boundary Surface's Network
writes them, one entry per click in click order (app/COMMANDS.md, "Surface
Extrude's arrows and Network curves of edges"): a named edge of a solid or
a surface body `{"body": "F3.b0", "edges": ["E{…}"]}`, an open edge of a
surface body `{"body": "F2.b0", "openings": [{"opening": {"faces": [...]},
"at": [[x, y, z]]}]}` (the opening's free edge nearest the point, as in
[Chains of edges](#chains-of-edges)). Test:
`core/model-tests/features-surface/src/surface_modelling_tests.rs`
(`a_network_runs_through_single_named_and_open_edges_beside_sketch_curves`:
two named edges one way, an open edge and a sketch line across, given to
the kernel in that order, the feature referring to both bodies).

#### Network curves of curve features

```json
{"type": "boundary_surface",
 "u": [{"body": "F2.b0", "edges": ["E{F2:side(c18)|F2:side(c1)}"]},
       {"body": "F3.b0", "edges": ["E{F3:side(c18)|F3:side(c1)}"]}],
 "v": [{"feature": "F11"}, {"feature": "F12"}]}
```

- A network's curve may be the curve of a feature that makes one, one
  entry per curve. The feature refers to each such feature (`references`):
  it is evaluated after it and made again when it changes. Each is read as
  its curve's pieces in order along it (`EvalContext::feature_curve`) and
  given to the kernel as one curve; pieces that do not join end to end
  (within the join tolerance of their size) are refused in words ("a curve
  of the network is not one continuous curve"), the agents' detail naming
  the feature and its pieces. A network runs through its curves (G0), so
  no plane goes with such a curve.
- Refused: a `feature` beside sketch curves, edges or a point in one entry
  (`a boundary curve is sketch curves, a body's edges, a feature's curve or
  a point, one of them`); a feature that makes no curve (a person reads
  that a curve of the network is a feature that makes no curve, agents
  which feature). A loop and its guides take features' curves too ([Fill a
  Loop through curve features](#fill-a-loop-through-curve-features)).
- A failure of the network names a feature's curve in its agents' legend
  as `the curve of BlendCurve1` ([A network whose curves run on past their
  crossings](#a-network-whose-curves-run-on-past-their-crossings)).
- Code: `core/model/src/features/boundary_surface.rs`
  (`BoundaryCurveRef::feature`, `one_feature_curve`, `network_curve`).
  Tests: `core/model-tests/features-surface/src/boundary_network_feature_curves_3909_tests.rs`
  (two Blend Curves crossing two 3D sketch lines given to the kernel in the
  order listed, the references, save and reopen, made again when a blend or
  a line changes, the legend naming the blends, the refusals),
  `cli.boundary_network_blend_curves_reported` (the reported design: the two
  bodies' edges and the two blends previewed and committed as one face, the
  blends changed, saved and reopened).

#### A network whose curves run on past their crossings

A network with crossing curves (`u` and `v`) does not need its curves to
end on the outer curves of the other way. Before the surface is fitted,
every curve one way is met with every crossing curve (within 1e-3 mm; the
curves' extrema, their nearest points, their ends on the other curve and
their ends together) and each open curve is cut back to its first and last
crossing, an end kept where the crossing lies within 1e-3 mm of it; a
closed curve stays whole. The face then runs between the outer crossings,
through every curve; the parts of the curves beyond them are left out.
Curves of one sketch or of several are the same.

The failures say in words which kind of problem it is:

- `boundary surface: a curve one way does not meet a crossing curve (every
  curve one way must cross every curve the other way)` (`curves one way do
  not meet crossing curves` for several pairs): both curves of each pair
  are painted (points along them and the two nearest points). The detail
  names each pair by number, 1 the first listed, with the kernel's names of
  its curves, its gap and its nearest points: `curve one way 2 (c5) and
  crossing curve 2 (c7) do not meet: 0.5 mm apart at their nearest, (20,
  10, 5.5) and (20, 10, 5)`.
- `boundary surface: the curves cross, but no surface runs through them`:
  every curve meets every other, and the fit fails all the same. The
  crossings are painted; the detail gives the fit's report (`the surface
  fit stopped (reparametrization failed at reparametrization, contacts up
  to 0.0001 mm apart)`), a curve whose crossings are one point, and the
  pairs that cross more than once.

The model adds after the detail which sketch's curves the numbers are:
`(curves one way: 1 Sketch1 c1, 2 Sketch1 c2, 3 Sketch1 c3; crossing
curves: 1 Sketch2 c1, 2 Sketch3 c1)` (a chain of edges as `edges … of
F2.b0`, `free edges of F2.b0`, a feature's curve as `the curve of
BlendCurve1`, a point as `the point (x, y, z)`). The message itself names
nothing.

Code: `geometry/src/surface_fills.cpp` (`meeting_of`, `between_crossings`,
`network_surface`), `core/model/src/features/boundary_surface.rs`
(`network_legend`). Tests: `geometry.surface_modelling`
(`test_a_network_runs_between_the_outer_crossings_of_curves_that_run_on`:
three lines and two arcs on a cylinder, each running on 5 mm past the outer
curves of the other way, give one face of the cylinder between the outer
crossings, every curve within 1e-3 mm of it there;
`test_a_network_names_the_pair_that_does_not_meet`: the middle line lifted
0.5 mm off its crossing with the second arc is refused with that message,
the pair and its gap in the detail),
`core/model-tests/features-surface/src/surface_modelling_tests.rs`
(`a_network_failure_names_the_sketches_of_its_curves`).

#### A network of arcs and straight lines

A network (`u` and `v`) whose curves of one way mix arcs with straight
lines (or other polynomial curves) is built: over a block, one way an arc
on the front side, a line across the top and an arc on the back side;
crossing them an arc on the left side, a line across the top and an arc on
the right side, the arcs meeting at the corners and the lines running
between the arcs' tops. The fit (OCCT port patch 3898, `GeomFill_Gordon`
and `GeomFill_NetworkSurface`) brings a family to one degree and one knot
sequence, a line counting as a curve of weights 1; where the arcs' weights
at the crossings do not agree as the exact construction needs, every arc
gets weight 1 at its crossings (its shape kept), so that the face runs
through every curve and not only near it.

The face is refused, with `boundary surface: the curves cross, but no
surface runs through them`, when the fit's own report puts it more than
1e-3 mm off a curve (the detail: `the surface fit leaves the curves by up
to … mm`); preview, feature and reopening take the same path
(`network_surface`).

Code: `geometry/src/surface_fills.cpp` (`network_surface`),
`third_party/vcpkg-ports/opencascade/3898-geomfill-gordon-rational-network-with-polynomial-curves-and-unequal-contact-weights.patch`.
Tests: `geometry.port.3898` (OCCT alone: the reported network, arcs of three
heights across lines with unequal weights at the middle crossing),
`geometry.surface_modelling` (`test_a_network_of_arcs_and_lines_runs_through_every_curve`: the reported
network rebuilt from its measures, one valid face, its four corners the
block's side corners, every curve within 1e-3 mm of it, the same face with
the crossing curves listed the other way round).

#### A network meeting faces along its outer curves

A network (`u`, and `v` when given) may meet faces along its outer curves
(a strip of two Blend Curves bridging two solid lugs, tangent to each lug
where it leaves it). The first and the last curve of `u`, and of `v` when
there are crossing curves, take a `continuity`, `g1` (tangent) or `g2`
(tangent, and curved as the face across the curve):

```json
{"type": "boundary_surface",
 "u": [{"feature": "F5"}, {"feature": "F6"}],
 "v": [{"body": "F2.b0", "edges": ["E{F2:top|F2:side(c3)}"], "face": "F2:top", "continuity": "g1"},
       {"body": "F4.b0", "openings": [{"opening": {"faces": ["F4:side(c1)"]}, "at": [[90, 10, 10]]}], "continuity": "g2"}]}
{"type": "boundary_surface",
 "u": [{"sketch": "F1", "curves": ["c1"], "continuity": "g1", "to_face": {"body": "F3.b0", "face": "F3:side(c2)"}},
       {"feature": "F7"}],
 "v": [{"feature": "F8"}, {"feature": "F9"}]}
```

- A chain of edges meets the face beside it: its edges' one face (an open
  edge of a surface body), or `face` where an edge lies between two (a
  solid's edge).
- Sketch curves and a curve feature's curve meet the face `to_face` names:
  `body` (a solid or a surface body, of the feature's component) and
  `face`, a face that runs along the curve (within 0.01 mm, and within the
  face's bounds). The feature refers to that body.
- An inner curve has no continuity and no face: the surface runs through it
  on both sides (`an inner curve of a network has no continuity: the
  surface runs through it on both sides; only the first and the last curve
  of each way meet a face`). A point has none either. `g0` (the default,
  left out) is through the curve only; a sketch curve or feature's curve
  with `g1` or `g2` needs its face (`… meets a face with its continuity:
  pick the face it meets`), and a face goes with `g1` or `g2` only (`a face
  to meet goes with G1 or G2: a curve of a network with G0 runs through the
  curve only`).
- Instead of `to_face`, `normal_to` names a plane that the surface leaves at
  right angles: [Leaving a plane at right
  angles](#leaving-a-plane-at-right-angles).
- G3 is not offered: continuity in MitCad is G0 to G2 everywhere.

How the surface is made (`geometry/src/surface_fills.cpp`, "A network
meeting faces along its outer curves"): the surface through the curves
(Coons, Gordon, or the loft without `v`), made polynomial where it is
rational (approximated to 1e-5 mm and measured against the surface it came
from; one left more than 0.001 mm off is refused, the place painted:
`the surface through the curves is not smooth enough to be brought to a face
or a plane along an outer curve`), then corrected side by side. Where a curve
of such a network is not continuous in its second derivative as the kernel
writes it (an arc of 150 degrees or more, a corner, a chain of tangent curves)
and any curve is an arc or an ellipse, every arc and ellipse of the network
runs by its length instead, as a polynomial within 1e-8 mm, and nothing is
approximated afterwards; other networks keep their curves' own parameters. At
stations along each side that meets a face (about one a millimetre, 16 to
200), the slope across the side loses its part along the face's normal
(G1), and with `g2` the bending across is made the face's normal curvature
in that direction. The corrections, interpolated along the side, are
carried across the surface by quintic Hermite bases that are 0 with their
first two derivatives at the next curve of the side's way and beyond, as an
exact B-spline added to the surface: the surface still runs through every
curve and is as smooth across the next curve as it was. A network without
continuity is not corrected. Refused in words (the place painted, the curve
and the numbers in the detail): a face that does not run along its curve;
a crossing curve that does not leave the face as the continuity asks where
it starts on the side (a G1 side needs the crossing curves tangent to the
face there, a G2 side also curved as the face across, as a Blend Curve with
Curvature ends leaving a straight edge is), which the correction would move
off itself by more than 0.001 mm; a side left more than 0.001 rad off its
face's tangent plane, or (G2) curved across otherwise than the face by more
than 2 % (as Continuity Analysis's default).

In the application: Boundary Surface's Type Network has an **Own
Continuity** list, a row for each outer curve that meets a face
(`app/COMMANDS.md`, "Boundary Surface: a network meeting faces").

Code: `core/model/src/features/boundary_surface.rs`
(`check_network_continuity`, `CurveFaceRef`, `read_face`),
`core/model-base/src/surface_modelling.rs` (`CurveFace`,
`BoundaryCurve::Curves`'s `face`), `core/ffi-kernel/src/kernel/surface_fills.rs`
and `core/cpp/bridge/surface_fills.cpp` (`BoundaryData`'s `face_body` and
`face`), `geometry/src/surface_fills.cpp` (`meeting_faces`, `meet_side`,
`check_runs_through`, `check_met`), `app/commands/SurfaceCommands.cpp`
(`addCurveContinuity`, `loadCurveContinuity`). Tests:
`core/model-tests/features-surface/src/boundary_network_continuity_4571_tests.rs`
(the report's network of two Blend Curves and two surface bodies' open
edges, G0, G1 and G2 given the kernel, kept in the design file; feature
curves and sketch curves outside with picked faces, a loft's last curve;
refusals in words) and `cli.boundary_network_continuity_4571`
(`tools/cli/tests/boundary_network_continuity_4571.json`, the real kernel:
two walls bridged by Blend Curves, the walls' edges G1 then G2, and a strip
whose crossing curves are sketch curves with the walls' faces picked;
stitched, Continuity Analysis measures the strips' edges on the walls G1 or
better, then G2; a Tangent blend refused for G2; without continuity the
strip is G0 there); `geometry.boundary_face_long_arc` (through an arc of 159
degrees).

### match_surface

```json
{"type": "match_surface", "body": "F5.b0", "face": "F5:side(c1)", "target": "F7.b0",
 "edges": ["E{F7:bottom|F7:side2}"], "target_face": "F7:side2", "continuity": "g2"}
```

A face of a surface body (`face`; left out: the body's only face) rebuilt
against a chain of `target`'s edges (another body; [Chains of
edges](#chains-of-edges), `target_face` the face beside the chain): the
side of the face nearest the chain moves onto it, meeting the face beside
the chain through it (`g0`), tangent (`g1`) or also curved as it (`g2`, the
default), while the opposite side stays where it was. The face is resampled
with the changes fading across it (quintic blends, no change at the
opposite side) and fitted again, its slopes across held at both sides. The
face must be bounded by its surface's parameter range alone (four sides, no
holes; `unsupported: …` otherwise); a closed chain is not supported. The
body keeps its id and the face its name; its faces are sewn again within
0.001 mm (neighbours along the moved sides come apart). Refused: the body
as its own target (`body … cannot be matched to itself`), a solid (`body …
is a solid; Match Surface rebuilds a face of a surface body`). Inputs, code
and tests: [Surface modelling](#surface-modelling).

### fair_surface

```json
{"type": "fair_surface", "body": "F6.b0", "faces": ["F6:boundary"], "strength": 1, "iterations": 1,
 "keep_edges": true, "tolerance": 0.1}
```

The B-spline faces among `faces` (every face when left out) smoothed: each
step moves the inner control points `strength` (more than 0, at most 1;
default 1) of a damped bi-Laplacian step towards a net of less bending, for
`iterations` steps (1 to 1000; default 1), none farther than `tolerance` (a
parameter, mm, more than 0; no default) from where it was. The boundary row
of control points stays, so the faces keep meeting their neighbours; with
`keep_edges` (the default) the row next to it stays too, so they keep their
tangents there. Faces of other surface types are fair already and stay as
they are; a faired face must be bounded by its surface's parameter range
alone. The body keeps its id and the faces their names. A solid is
refused. Refused when added: `the fairing strength must be more than 0 and
at most 1, got …`, `the fairing takes 1 to 1000 iterations, got …`, `the
fairing tolerance must be greater than zero, got …`. The control points keep
their number; [rebuild_surface](#rebuild_surface) fits a face with fewer.

#### Imports and tests of the surface features

The `.solidcraft` import maps SolidCraft's surface blend, boundary patch,
network, match and fair to [blend_surface](#blend_surface),
[boundary_surface](#boundary_surface), [match_surface](#match_surface) and
[fair_surface](#fair_surface)
([core/import-solidcraft/docs/solidcraft.md](../../../import-solidcraft/docs/solidcraft.md)).

Tests of the surface modelling features (offset, ruled, extend, trim,
untrim, unstitch, reverse normal, blend, boundary, match, fair):
`core/model-tests/features-surface/src/surface_modelling_tests.rs` (mock
kernel), `geometry/tests/test_surface_modelling.cpp`
(`geometry.surface_modelling`, the input check on), the `.solidcraft` test
designs `surface-*` (`cli.import_solidcraft`, areas and boxes through the
OCCT kernel), `core/import-solidcraft/src/tests.rs`,
`tools/ui-surface-test.sh` and `tools/ui-surface-fill-test.sh` (the SURFACE
group on a hidden display).

### form

```json
{"type": "form", "operation": "new_body",
 "cage": {"vertices": [{"id": 1, "at": [-10, -10, -10]}, {"id": 2, "at": [-10, 10, -10]}],
          "faces": [{"id": 1, "vertices": [1, 2, 3, 4]}],
          "creases": [{"edge": [1, 2]}, {"edge": [2, 3], "sharpness": 2}],
          "corners": [5],
          "symmetry": {"origin": [0, 0, 0], "normal": [1, 0, 0]}}}
```

A Form is a body whose surface is the Catmull-Clark limit surface of an
editable control cage, made an exact B-rep: a solid when the cage is
closed, a surface body when it is open. The cage is the feature's stored
data (`add_feature`, `edit_feature`, the design file); the `form.*`
commands edit it, each one undo step, and the features after the Form
recompute. Fillets, holes, booleans and exports work on the result as on
any body. The model side is `core/subdiv` (the cage, its edits, the
subdivision and the patches, no OCCT), `core/model/src/features/form.rs`
(the feature) and `core/model-commands/src/document/forms.rs` (one edit, one
step); `docs/architecture.md`, "Forms", says how the limit surface
becomes faces.

- `vertices`: each with an `id` (from 1, each once) and its position `at`
  in millimetres in the component's coordinates.
- `faces`: each with an `id` and its `vertices` in order,
  counter-clockwise seen from outside; three or more, each once. Every
  edge (two vertices that follow each other in a face) is in one face or
  two, which run along it opposite ways; every vertex is in a face.
- `creases`: an edge by its two vertices, sharp for good without a
  `sharpness`, or sharp for that many subdivision steps (a fraction blends
  the last), which rounds it a little; `corners`: vertices that stay
  where they are.
- `symmetry` (optional): the cage stores the half on the side `normal`
  points to, its cut on the plane (vertices within 1e-6 mm of it); the
  other half is its mirror image. In the commands and queries the mirrored
  vertices and faces have the negative ids of those they mirror; a vertex
  on the plane is its own image.
- `next_vertex`, `next_face` (in the cage, written once an edit gave or
  took out an id): the ids the next new vertex and face get at least, so
  that an id that went is never given again and a later feature's
  reference to a face that is gone finds no new one. `form.set_cage`
  keeps the earlier cage's.
- `operation`: `new_body` (the default, then left out of the file),
  `join`, `cut`, `intersect` or `new_component`, with `participants` as a
  primitive's; an open cage makes a surface body and is a new body only.

The cage is checked when the definition is taken; what is wrong is said
in words (`a face of the cage has fewer than three corners`, `two faces of
the cage run the same way along an edge: ...`, `a vertex of the cage lies
on the mirrored side of the symmetry plane`, ...).

#### Form faces

The cage is subdivided once, so that a cage face of `n` corners gives `n`
quads; each quad is one face of the body, named
`<feature>:cage(<face id>)#<corner>` (`F7:cage(3)#2`), on the mirrored
half `<feature>:mirror(<face id>)#<corner>`. A reference without the
corner (`F7:cage(3)`) finds all of a cage face's faces. The names stay
while the cage is edited: a face keeps its id through moves and
extrusions, and one half of a face an edge loop splits keeps it (the
other half gets a new id). Regular quads (four quads round each corner,
no crease or corner there) are bicubic patches that are the limit
surface exactly; the others interpolate exact limit points, and every
two faces meet without a gap.

#### Form commands

| Command | Fields | Result |
|---|---|---|
| `form.create` | `primitive` (one of: `{"type": "box", "size": [x, y, z], "segments": [nx, ny, nz]}` (default 1 each), `{"type": "cylinder", "diameter", "height", "segments"` (round, default 8), `"rows"` (default 1)`}` about z with a cap at each end, `{"type": "sphere", "diameter", "segments"}` (a box cage of that many a side on the sphere, default 2), `{"type": "plane", "size": [x, y], "segments": [nx, ny]}` (facing +z: a surface body; default 1 each), `{"type": "face", "body", "face", "thickness"}` (a planar face's outline: one face, a surface body; with `thickness`, a slab standing on the face), `{"type": "cage", "cage"}` (a cage as the definition has it), `{"type": "kept_cage", "body"}` (the control cage kept with an imported body, where it is: [Forms from kept control cages](#forms-from-kept-control-cages))); `center` [x, y, z] (default the origin; a face's outline and a kept cage stay where they are); `symmetry` (optional: `"x"`, `"y"` or `"z"`, the plane through `center` square to that axis, the primitive's segments along it made even (a cylinder's round ones a multiple of four) so that vertices lie on it; or `{"origin", "normal"}`); `operation` (default `new_body`), `participants`, `name` (default the next `Form<n>`) | `uid`, `name` (`Form1`), `vertices`, `faces` (the stored half's counts), `closed`, `error` when the Form failed |
| `form.move` | `form`, `vertices`, `edges` ([a, b]), `faces` (ids in the whole cage), `by` [x, y, z], `preview` | `moved`: the stored vertices that moved; undo step `Move in Form1` |
| `form.rotate` | `form`, `vertices`, `edges`, `faces`, `axis` [x, y, z] (its direction), `origin` (default: the selection's centre), `angle` (radians, right-handed), `preview` | `moved` |
| `form.scale` | `form`, `vertices`, `edges`, `faces`, `factor` (every axis) or `factors` [x, y, z] (not zero), `center` (default: the selection's centre), `preview` | `moved` |
| `form.set_positions` | `form`, `positions` [{`vertex`, `at` [x, y, z]}] (a drag: where each vertex goes, in the whole cage), `preview` | undo step `Drag in Form1` |
| `form.extrude` | `form`, `faces`, `distance` (along the faces' normals, each vertex along the mean of its faces'; negative: inwards), `preview` | `vertices`, `faces` (the side faces on the edges round the selection); the faces moved keep their ids |
| `form.insert_loop` | `form`, `edge` [a, b], `at` (0 to 1 from a, default 0.5), `preview` | `vertices`, `faces` (the halves of the quads it split that got new ids), `edges` (the new edges across them); the loop runs across the quads on either side of the edge, from each to the one beyond its opposite edge, until it closes, meets the cage's boundary or a face that is not a quad (which takes the new vertex) |
| `form.delete_loop` | `form`, `edge` [a, b], `preview` | `removed_vertices`, `removed_faces`: the edge loop through the edge (on along the edge across at each vertex of four quads) goes, the faces either side of it become one and its vertices between two edges go |
| `form.delete_faces` | `form`, `faces`, `preview` | `removed_faces`, `removed_vertices` (those no face uses any more); the cage opens there |
| `form.fill_hole` | `form`, `edge` [a, b] (an edge of the opening: `boundary` in `form_cage`), `quads` (default false), `preview` | `faces`, `vertices` (the new ones), `closed` (whether the whole cage is closed after the fill); undo step `Fill Hole in Form1`. The opening the edge lies on (the loop of boundary edges through it) is filled with one face, or with `quads` and an even number `n` of edges round it with a grid of `a` x `b` quads (`a + b = n / 2`, `a` = `n / 4` rounded down; the corners where the opening turns most; the inner vertices on the Coons patch of its sides), as edge loops across one face would leave; an odd number of edges takes one face. The new faces run as the faces round the opening do. On a symmetric cage the mirrored opening is filled too; an opening across the symmetry plane (a face beside the plane taken out) is refused (`the opening crosses the symmetry plane: take the symmetry away to fill it`), as is an edge with a face on both sides (`a picked edge is not on an opening of the cage: ...`) and an opening that meets another at a vertex |
| `form.bridge` | `form`, `edges` ([a, b]: boundary edges of both sides), `loops` (default false: each edge stands for the whole opening it lies on, one edge a side is enough), `segments` (rows of quads across, 1 to 100, default 1), `preview` | `faces`, `vertices` (the new ones), `closed`; undo step `Bridge in Form1`. The picked edges make two runs along the boundary (two openings, or two runs of open edges, of as many edges each), joined with a strip of quads: the second side runs the other way along the strip, so that its faces run as the faces beside both sides; two openings are turned to where the joins are shortest; the rows between are straight between the joined vertices. On a symmetric cage the mirror image is bridged too, unless the bridge joins a side with its own mirror image. Refused in words: an edge not on an opening, more or fewer than two runs (`a bridge joins two openings or two runs of open edges: the picked edges make 3 apart`), sides of different lengths or an opening with a run |
| `form.crease` | `form`, `edges`, `vertices` (made corners), `sharpness` (left out or null: sharp for good; a number: that many steps; 0: smooth again, and the vertices not corners), `preview` | undo step `Crease in Form1` |
| `form.symmetry` | `form`, `plane` (null: none, the mirrored half becomes the cage's own; `"x"`, `"y"`, `"z"` through `center`, default the middle of the cage's box; or `{"origin", "normal"}`: the half on the side the normal points to is kept, the other becomes its mirror image), `center`, `preview` | refused when a face crosses the plane (`a face of the cage crosses the symmetry plane: insert an edge loop on the plane first`) |
| `form.set_cage` | `form`, `cage` (as the definition has it), `preview` | the cage replaced whole (an editor's own edit, an import), undo step `Edit Cage in Form1` |

```json
{"cmd": "form.create", "primitive": {"type": "box", "size": [40, 30, 20], "segments": [2, 2, 1]}}
{"cmd": "form.extrude", "form": "F1", "faces": [3], "distance": 10}
{"cmd": "form.fill_hole", "form": "F1", "edge": [5, 6], "quads": true}
```

Every edit but `form.create` names its Form (`"form": "F3"`) and the
vertices, edges and faces by their ids in the whole cage. On a symmetric
cage an edit keeps the halves equal: a mirrored vertex moves its stored
one by the mirror image of the motion, a vertex on the plane moves along
the plane only, and extrusions and edge loops are made on the whole cage
with their mirror images and the stored half cut from the result. An
edit is one undo step (`Extrude in Form1`, `Insert Edge Loop in Form1`,
...); one that is refused (an id the cage does not have, a cage the edit
would leave invalid) or whose Form would then fail to evaluate leaves the
document as it was. With `preview` nothing changes: the answer has
`preview`, the edited `cage` (as `form_cage` gives it) and its `limit`
mesh (as `form_limit` gives it, 3 steps), for an editor's drag.

#### Form queries

| Query | Fields | Result |
|---|---|---|
| `form_cage` | `uid` | `uid`, `name`, `vertices` [{`id`, `at`, `mirror`, `corner`}], `edges` [{`vertices` [a, b], `boundary`, `creased`, `sharpness` (a semi-sharp crease's)}], `faces` [{`id`, `vertices`, `center`, `normal`, `mirror`, `name`: the reference that finds its faces on the body, `F3:cage(2)`}], `closed`, `symmetry`, `stored`: the cage as the definition has it. The whole cage, mirrored half and all: what an editor draws and picks |
| `form_limit` | `uid` (a Form) or `cage` (a cage as the definition has it), `levels` (1 to 5, default 3) | a triangle mesh of the limit surface without the kernel: `positions` and `normals` (flat x, y, z), `triangles` (flat, three indices each, counter-clockwise seen from outside), `faces` (each triangle's cage face id), `closed` |

#### Forms from kept control cages

A control cage another program made becomes a Form's cage where it maps
onto one:

- **`.3dm` SubD objects** come in as Form features
  ([.3dm import](import-export.md#3dm-import), *SubD objects*).
- **`.f3d` Form bodies** come in as the faces the file stores, their
  cages kept beside them ([Control cages kept with imported
  bodies](#control-cages-kept-with-imported-bodies)). A kept cage maps
  onto a Form's when it is uniform: a surface of degree 3 whose control
  points are its vertices' own (no secondary points), each of weight 1,
  and whose edges all have the same knot interval. Its vertices and
  faces get the ids 1, 2, … in order, its faces are turned to run
  counter-clockwise seen from outside, its creased edges between two
  faces are creases sharp for good and its corner vertices corners.

`form.create` with `"primitive": {"type": "kept_cage", "body": "F4.b0"}`
makes an editable Form of it, where it is (`center` is not used), in the
active component (activate the body's component first); the imported
body stays as it is: the Form's surface is the Catmull-Clark limit
surface of the cage, the same as the stored faces on the cage's regular
quads but not exactly near extraordinary vertices and T-junctions, so the
import does not replace the body (hide or delete it once the Form is as
wanted). A cage that does not map is refused in words (`a control point
of the kept cage has a weight other than 1 (a rational surface), which a
Form's cage does not have`, `the kept cage has control points beside its
vertices' own, …`, `the edges of the kept cage have knot intervals that
are not all the same, …`, `the body has no control cage kept with it`).
The `.f3d` import report's `form_cages` says of each kept cage (`cage`,
the file's entry; `body`) whether it maps (`form`) and, if not, why in
words (`why`); its text, `control cage of <body>: opens as an editable
Form` or `… does not open as a Form, the body stays as stored: <why>`.

The model side is `ControlCage::form_cage` (`core/model/src/features/cage.rs`),
`Document::kept_form_cage` (`core/model-commands/src/document/kept_cages.rs`) and
`mitcad_subdiv::orient` (faces turned to run one way, used by both
imports).

#### Control cages kept with imported bodies

A body of a [base feature](solid-features.md#base) may carry `cage`, the
control cage its faces were made from (an `.f3d` file's Form body; the
`.f3d` import sets it, see `core/import/docs/f3d-fallbacks.md`, *Form
bodies and their control cages*):

```json
{"name": "Body1", "brep": {…},
 "cage": {"source": "TSpline.<uuid>.tsm", "degree": 3,
          "vertices": [{"position": [0, 0, 0], "tag": "dart"},
                       {"position": [20, 0, 0], "weight": 0.5}, …],
          "faces": [[1, 2, 0], …],
          "edges": [{"vertices": [0, 1], "knot": 2, "crease": true, "boundary": true}, …],
          "grips": [{"vertex": 2, "position": [1, 2, 3]}],
          "settings": {"end-conditions": "SUBD_CREASES"},
          "tolerance": 0.01, "geometric_tolerance": 0.001,
          "native": ["105sym 0", …]}}
```

Lengths are mm in the body's component. `vertices` are the control
vertices with their own control points (`weight` when not 1; `tag`
`dart`, `crease` or `corner` by the creased edges at them, absent when
smooth); `faces` their rings (indices into `vertices`); `edges` with the
knot interval (when not 1), `crease` and `boundary`; `grips` the
secondary control points of vertices; `settings`, the tolerances and
`native` (the source's other records, as written) what the source
declares. The cage is saved and read with the design and does not take
part in the body's evaluation (the body is its B-rep data; the cage is
not in the definition's fingerprint); where it maps onto a Form's cage it
opens as an editable Form ([Forms from kept control
cages](#forms-from-kept-control-cages)). A cage whose indices name no
vertex, whose numbers are not finite or whose knot intervals are not
positive fails the feature's check.

#### Form tests

`core/subdiv` (`core.subdiv`: limit points on a regular grid, a crease's
and a boundary's curves, the patches of a box cage, a creased box and a
pentagonal prism without gaps, regular patches exact, the edits,
symmetry, the primitives), `core/subdiv/src/orient.rs`,
`core/model/src/features/form.rs` (the mock kernel: a box cage's body and
its face names, refusals), `core/model/src/features/cage.rs` (`cargo test
-p mitcad-model cage`) and `core/model-commands/src/document/kept_cages.rs` (a
kept cage opened and edited on the mock kernel; refusals),
`core/model-tests/api/src/form_tests.rs` (the commands and queries on the
mock kernel: edits, symmetry keeping both halves equal, a crease kept,
previews, undo and redo, saved and read back; a box's top deleted and
filled with one face or with quads, two tubes' open ends bridged, a
symmetric Form filling both openings), `geometry/tests/test_form.cpp`
(`geometry.form`: patches sewn into a valid solid, rounded and cut,
written as STEP, an open set a sheet, a gap refused),
`tools/cli/tests/form.json` (`cli.form`: a box cage edited into a smooth
solid, a fillet and a hole on it, a creased edge, exported to STEP),
`core/f3d-design/src/cage.rs`, `core/import-replay/src/cages.rs` (a
decoded uniform cube cage mapped; a secondary point, a weight or uneven
knots refused), `core/dump/src/cage.rs`, `core.3dm` and the `.3dm`
import's `cli.import_3dm_subd`.

## Surface modelling

Features that make and change surface (sheet) bodies, beside
[patch](#patch), [stitch](#stitch) and [thicken](#thicken), with
`add_feature` and `edit_feature`, ordinary parameters, preview, Undo and
persistence. Their inputs are any surface bodies (and the faces of solids
where a family says so); mesh bodies are refused ([Mesh bodies in surface
operations](import-export.md#mesh-bodies-in-surface-operations)). The
kernel's methods are grouped under "Surface modelling" in `Kernel`
(`core/model-base/src/kernel.rs`), the OCCT side is
`geometry/src/surface_*.cpp`. The application has them in the SURFACE tab
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Surface modeling").

### Surface extrusions, revolutions, sweeps and lofts

The solid features with `"surface": true` (`features/surface_sweeps.rs`):
walls without caps, new surface bodies, never joined or cut (the operation
is `new_body` or `new_component`, without participants: `a surface
extrusion is a new body or a new component`).

```json
{"type": "extrude", "surface": true, "operation": "new_body",
 "profiles": [{"sketch": "F1", "region": "r{…}"}],
 "curves": {"sketch": "F1", "curves": ["c5", "c6"]},
 "extent": {"type": "distance", "distance": 15}}
{"type": "revolve", "surface": true, "operation": "new_body",
 "curves": {"sketch": "F3", "curves": ["c1"]}, "axis": "z", "extent": {"type": "full"}}
{"type": "sweep", "surface": true, "operation": "new_body",
 "curves": {"sketch": "F5", "curves": ["c1"]}, "path": {"sketch": "F6", "curves": ["c1"]}}
{"type": "loft", "surface": true, "operation": "new_body", "ruled": true, "sections": [
   {"type": "curves", "sketch": "F8", "curves": ["c1"]},
   {"type": "curves", "sketch": "F9", "curves": ["c1"]}]}
```

- `profiles`: the walls the regions' boundaries sweep: the solid feature's
  faces without its caps (`Kernel::open_faces` drops the faces
  `<feature>:start`, `end` and `mid`), so every option of the solid
  feature applies (two sides, tapers, up to an object, partial paths,
  guide rails and surfaces) and the walls keep its names,
  `<feature>:side(<segment>)`. A full revolution is a closed surface
  without caps.
- `curves`: sketch curves (of the profiles' sketch: `the curves must be of
  the profiles' sketch`; `chain` adds the curves joined to them) in chains
  of curves that meet end to end, open or closed; each curve's wall is
  `<feature>:side(<curve>)` (`#k` pieces, e.g. along the curves of a
  sweep's path). A surface extrusion's and revolution's `curves` may
  instead be a curve feature's curve ([Curves of a curve
  feature](#curves-of-a-curve-feature)). An extrusion of curves takes
  distances (one side, two sides, symmetric, through all), a taper on each
  side ([Tapers of curves' walls](#tapers-of-curves-walls)) and a start
  offset, not a start object or an end at an object; a revolution
  of curves angles, not an object; a sweep of curves a solid sweep's
  options but `frame` ([Surface sweeps with sweep
  options](#surface-sweeps-with-sweep-options))
  (`Kernel::extrude_sheet`, `revolve_sheet`, `sweep_sheet`). A 3D
  sketch's curves are taken in its sketch plane; one out of the plane
  fails the feature, naming the sketch, except in a surface extrusion
  along a `direction` of its own ([Curves out of a 3D sketch's
  plane](#curves-out-of-a-3d-sketchs-plane)).
- With both, the profiles' walls are the first new body (`<feature>.b0`),
  the curves' walls the second. Profiles of another component's sketch
  (their `link`) take the curves of that sketch with them: both lie where
  the link shows the sketch.
- A loft's curve sections (sketch curves, chains of a body's edges and
  free edges, a curve feature's curve), its points, rails and end
  conditions: [Surface lofts](#surface-lofts).
- Refused: a join, cut or intersect (`a surface extrusion is a new body or
  a new component`); a surface extrusion's `cut_scope` (`a surface
  extrusion cuts nothing`); `curves` without
  `surface` (`only a surface extrusion sweeps sketch curves; a solid one
  takes profiles`); neither profiles nor curves (`a surface extrusion needs
  profiles or sketch curves`); a thin surface extrusion (`a surface
  extrusion has no thin walls`); curves of another sketch than the
  profiles'; a curve section of a loft beside sections of another kind.

The `.f3d` import brings surface extrusions, revolutions and sweeps
(`isSolid` false) in as these; the `.solidcraft` import SolidCraft's
SurfaceExtrude, SurfaceRevolve, SurfaceSweep and SurfaceLoft.

#### Curves of a curve feature

A curve made without a sketch (a Curve on Face, an Intersection Curve, a
Helix Curve, any feature that makes a curve, `FeatureDef::makes_curve`)
is the `curves` of a surface `extrude` or a surface `revolve`, named as a
path names it, and a surface loft's `feature_curve` section
([Surface lofts](#surface-lofts)):

```json
{"type": "extrude", "surface": true, "curves": {"feature": "F7"},
 "direction": [0, 0, 1], "extent": {"type": "distance", "distance": 5},
 "operation": "new_body"}
{"type": "revolve", "surface": true, "curves": {"feature": "F7"}, "axis": "z",
 "extent": {"type": "full"}, "operation": "new_body"}
```

- The curve feature is a reference of the surface feature: the curve is
  read on every recompute (`EvalContext::feature_curve`, in the feature's
  coordinates), so the surface follows the curve when it changes, and the
  design file keeps the definition as above. Its pieces, in the curve's
  order, go to the kernel named `c1`, `c2`, ..., so the walls are
  `F9:side(c1)`, ... as a sketch curve's are.
- A surface extrusion takes it along its own `direction` only (the curve
  lies in no sketch plane, as a 3D sketch's curves out of their plane);
  each piece is swept straight along it where it lies, with the
  extrusion's distances, sides, tapers ([Tapers of curves'
  walls](#tapers-of-curves-walls)) and Flip. A surface revolution turns it
  about its `axis` as the axis is, by the revolution's angles. Profiles of
  any sketch may stand beside it (their walls a body of their own); sketch
  curves may not, as `curves` is one or the other.
- Refused in words, the agents' detail naming the feature: a feature that
  makes no curve (`the picked feature makes no curve: pick sketch curves
  or a curve feature's curve`); an extrusion without a direction (`a curve
  feature's curve lies in no sketch plane: give the direction to extrude it
  along`); a solid extrusion or revolution of it (`a solid extrusion takes
  sketch profiles: a curve feature's curve is turned into a surface only;
  make it a surface, or draw the profile in a sketch`; a closed planar
  curve feature is no solid profile), a solid loft as for every curve
  section; a `project_axis` without sketch profiles (`a curve feature's
  curve lies in no sketch plane to project the axis into: turn it about the
  axis as it is`). A curve feature that has no curve when the surface is
  made (suppressed, removed or failed) fails the surface: `the picked curve
  feature has no curve: it was suppressed, removed or failed`.

Code: `core/model/src/features/sheet_curves.rs` (`SheetCurves`,
`FeatureCurveRef`, `feature_curve_pieces`, `frame_across`),
`core/model/src/features/surface_sweeps.rs` (`check_sheet_inputs`),
`core/model/src/features/extrude.rs` (`surface_output`, `Sheet::Feature`),
`core/model/src/features/revolve.rs` (`evaluate`, `surface_output`),
`core/model/src/features/loft.rs` (`LoftSectionDef::FeatureCurve`,
`curve_loft`). Tests: `sheet_curves.rs` (the forms read and written, the
frame across a direction),
`core/model-tests/features-surface/src/curve_feature_sheets_5021_tests.rs`
(mock kernel: a Curve on Face on a cylindrical face extruded, revolved and
lofted, made again when its points change, saved and reopened, failing in
words when suppressed; an Intersection Curve and a Helix Curve likewise;
the refusals), the UI test `tools/ui-curve-feature-surfaces-test.sh`
(whose design `tools/ui-scripts/curve-feature-surfaces.json` previews the
three surfaces with the geometry kernel).

#### Curves out of a 3D sketch's plane

A surface extrusion along a `direction` of its own takes a 3D sketch's
curves that leave its sketch plane: each is extruded straight along the
direction where it lies, a wall without caps (the prism of the curve); the
sketch plane plays no part, so the direction may also lie in it.

```json
{"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
  "curves": {"sketch": "F1", "curves": ["c7"]}, "direction": [0, 0, 1],
  "extent": {"type": "distance", "distance": 3}, "operation": "new_body"}}
```

The distances run along the direction (`flip` and a second side as for
other surface extrusions of curves; a taper leans the walls across the
direction, [Tapers of curves' walls](#tapers-of-curves-walls); no end at an
object). When one or more of the listed curves leave the sketch plane, all of them are
taken in space, and `"chain": true` adds the curves joined to them at the
3D sketch's joints (construction curves left out). Curves all in the
sketch plane are taken in the planar form ([Curves of 3D sketches that
grow walls and surfaces](sketch-3d.md)). Without a `direction` a curve out
of the sketch plane fails the feature, naming the sketch (`3DSketch1's c7
does not lie in its sketch plane: …`), as do the other features that grow
from curves in their sketch's plane.

The FreeCAD import uses it for a Part extrusion of a spline in no plane: a
3D sketch holding the spline through control points fixed at its poles
(the stored curve exactly) and this extrusion along FreeCAD's direction
(`core/import-fcstd/docs/freecad.md`).

Code: `core/model/src/features/extrude.rs` (`ExtrudeDef::tool_with`),
`core/model/src/features/path.rs` (`SketchCurves::leaves_plane`),
`core/import-fcstd/src/part.rs` (`walls_of_pieces`, `spatial_splines`).
Tests: `core/model/src/spatial_plane_curves_tests.rs`
(`a_surface_extrusion_along_a_direction_takes_a_3d_sketchs_curves_out_of_its_plane`).

#### A 3D sketch's reference curves

A surface extrusion along a `direction` of its own also takes a 3D
sketch's listed reference curves: geometry the sketch takes in from
outside (an edge, another sketch's curve, the curve of an Intersection
Curve or a Helix Curve). Each is extruded straight along the direction
where its source's curve lies, as the sketch found it at its last
evaluation, wherever it lies (in the sketch plane too).

```json
{"cmd": "add_feature", "def": {"type": "helix_curve",
  "axis": {"origin": [5, 0, 0], "direction": [0, 0, 1]},
  "radius": 10, "pitch": 5, "revolutions": 4}}
{"cmd": "add_feature", "def": {"type": "spatial_sketch", "support": "xy",
  "points": [], "curves": [{"id": "c1", "type": "reference",
  "source": {"feature": "F1"}}], "constraints": []}}
{"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
  "curves": {"sketch": "F2", "curves": ["c1"]}, "direction": [0, 0, 1],
  "extent": {"type": "distance", "distance": 2}, "operation": "new_body"}}
```

A helix stays a helix: the wall is the prism of the exact helix (its curve
built on its cylinder as every helix path is). Without a `direction` a
reference curve is refused, as it is in every path: it is no path piece
(draw a curve on it).

The FreeCAD import uses it for a Part extrusion of a helix (a Part helix
from its sizes, or a helix edge alone or among other edges): a Helix
Curve about a fixed axis that is the helix exactly, the 3D sketch taking
its curve in, and this extrusion along FreeCAD's direction, the same
prism of the helix as the file's. The import's note on such walls counts
them in words and leaves out what there is none of (`walls of one helix, a
surface extrusion of a 3D sketch's curves along the direction`)
(`core/import-fcstd/docs/freecad.md`).

Code: `core/model/src/features/spatial_path.rs` (`wall_set`,
`check_wall_curves`), `core/model/src/features/path.rs`
(`SketchCurves::in_space`, `check_in_space`, `leaves_plane`),
`core/model/src/features/extrude.rs`, `core/sketch/src/spatial.rs`
(`component_reference_curve`), `core/import-fcstd/src/part.rs`
(`walls_of_pieces`, `helix_curve`, `spatial_curves`, `walls_note`).
Tests: `core/model/src/spatial_plane_curves_tests.rs`
(`a_surface_extrusion_along_a_direction_takes_a_3d_sketchs_reference_curve`).

#### Curves as drawn

An `extrude` with `surface` and `curves` takes `curves_as_drawn` (default
off): each chain of the curves runs the way its first listed curve was
drawn, whichever way it bends, so the walls' faces face as the curves run.
Off, an open chain runs so that it bends to the left about the sketch
normal and a closed one counter-clockwise (as thin walls), a straight one
as drawn. Turning a chain round turns its walls' faces over; the walls'
shape is the same either way. Refused without `surface` and `curves`:
`only a surface extrusion of sketch curves runs them as they were drawn`.
The `.FCStd` import sets it on the surface extrusion of a Part
Extrusion's splines in no plane and helices: the faces of the file's prism
face as its edges run (the reference comparison's signed volume of the sheet,
`core/import-fcstd/docs/freecad.md`).

Code: `core/model/src/features/extrude.rs` (`curves_as_drawn`),
`core/model/src/features/path.rs` (`sheet_chains`). Tests:
`core/model/src/features/path.rs` (`sheet_chains_run_as_drawn_when_asked`).

#### Tapers of curves' walls

An `extrude` with `surface` and `curves` (also `profile_curves`,
`profile_edges` or a curve feature's curve) takes `taper` where the solid
extrusion does: in a `distance` or `symmetric` extent and in each side of
`two_sides`.

```json
{"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
  "curves": {"sketch": "F1", "curves": ["c1"]},
  "extent": {"type": "distance", "distance": 20, "taper": "3 deg"},
  "operation": "new_body"}}
```

- **The shape**: at the distance `t` along a side the curve lies moved
  sideways by `t tan(taper)`, parallel to itself. A spline extruded 20 mm at
  3 degrees ends as its offset by 1.048 mm.
- **The side**: a positive taper leans an open curve's wall to the curve's
  left as it was drawn, seen against the sketch normal (an arc runs
  counter-clockwise, so its left is its centre's side); a negative one to
  its right. In a chain the first listed curve decides, whichever way the
  chain runs. A closed chain leans as the profile it bounds: outwards for a
  positive taper. `flip` and side two do not change the side. A curve that
  lies in no sketch plane is seen against the extrusion's direction.
- **The faces**: a line gives a plane and an arc a cone, exactly; any other
  curve the ruled surface between the curve and its offset, within the
  kernel's tolerance. The names stay `<feature>:side(<curve>)`. Two sides
  with a taper give each curve two faces, `#0` below the sketch and `#1`
  above it, unless both go straight on through the sketch plane (tapers of
  the same size and opposite signs).
- **Corners** of lines and arcs are where their planes and cones meet, a
  line or a conic. At a corner with another curve the walls are ruled as
  the solid extrusion's tapered walls are: where the moved curves part each
  runs on along its tangent, where they cross both end there.
- **A direction of its own** (`direction`) slants the walls along it; `t` is
  then the distance along the direction, and the curves move in planes
  parallel to the sketch's.
- **Refused in words**, the agents' detail naming the curve and the place:
  a wall that folds because its curve bends too tightly for the taper; walls
  that cross each other before the end; a curve that runs along the
  direction; curves that turn back on themselves at a corner; curves that
  rise or fall along the direction and meet at a sharp corner (smooth joints
  are taken).
- Without a taper, or with one of 0, the walls are made as before
  (`Kernel::extrude_sheet`).

Code: `core/model/src/features/extrude.rs` (`ExtrudeDef::tool_with`),
`core/model/src/features/path.rs` (`leans_left`),
`Kernel::extrude_leaning_sheet` (`core/model-base/src/kernel.rs`, with the
messages `KernelError::SHEET_TAPER_*`), `geometry/src/leaning_sheet.cpp`.
Tests: `geometry/tests/test_leaning_sheet.cpp`,
`tools/cli/tests/surface_extrude_taper_6980.json` (the reported steps
first), `core/model-tests/features-surface/src/curve_tapers_6980_tests.rs`,
`path.rs` (`a_taper_leans_to_the_left_of_the_first_curve_as_drawn`), the UI
test `tools/ui-surface-extrude-taper-test.sh`.

### Free edges

A surface body's open boundary is made of free edges (edges of one face
only), which have no names of their own (`E{a|b}` needs two faces). The
features that take free edges take them as `openings`
(`features/sheet_edges.rs`; a surface loft's `edges` section too, see
[Surface lofts](#surface-lofts)):

```json
"openings": [{"opening": {"faces": ["F3:side(c1)", "F3:side(c2)"], "index": 1},
              "faces": ["F3:side(c1)"], "at": [[10, 0, 5]]}]
```

- `opening`: a loop of free edges as [patch](#patch)'s `opening` names it:
  the `index`-th, in the kernel's geometric order
  (`Kernel::open_boundaries`), of those whose edges bound exactly `faces`.
  Left out: every opening of the body.
- `faces`: only the free edges that bound these faces; left out: all of
  the opening's.
- `at`: of those, only the edge nearest each point (mm, the component's
  coordinates; with an `opening` only); left out: all. A surface of one
  face has one loop of free edges, all bounding that face: the points pick
  some of them, as an import's picks do.

#### Free edges as paths

A path of a body's edges ([Paths](core.md#paths)) also takes free edges of
a surface body, picked by their openings as a surface loft's section of
edges picks them: `{"body": "F5.b0", "openings": [{"opening": {"faces":
[...], "index": k}, "at": [[x, y, z], ...]}]}`, an entry per opening, a
point per free edge (the edge nearest it), or without `at` every free edge
of the opening. Named `edges` of the same body may stand beside them; the
named edges and the free edges are joined end to end into the one path as
any path's edges are (the named edges listed first). A free edge's piece
is named after the face it bounds, as in a loft's section, so the sweep's
faces from it are `side(<face>)`.

- **Where:** every path whose curves are read: a Sweep's path (Surface
  Sweep's Path), guide rails and auxiliary curve, a Pipe's path, a loft's
  rails and centre line (Surface Loft's Rail), a path pattern's path of
  edges, and a construction plane or point along a path ([Free edges as
  axes and along paths](#free-edges-as-axes-and-along-paths)).
- **Written:** `edges` is left out when there are only free edges, and
  `openings` when there are none, so paths of named edges are written
  without `openings`. A turned design (`reorient`) turns the points with
  the rest.
- **Refused in words:** a path of neither (`the path has no edges`),
  openings that pick no free edges (`the path's openings pick no free
  edges of the body`), a solid's opening (`body … has no opening along the
  faces …`), a point that is not finite or points without an opening (as
  for the surface features' `openings`).

Code: `core/model/src/features/geom_ref.rs` (`PathRef::Edges`'s
`openings`), `path.rs` (`resolve_edges_on`), `sheet_edges.rs`
(`free_edge_pieces`, shared with the loft's sections). The app:
`app/COMMANDS.md`, "Free edges as paths". Tests:
`core/model-tests/features-profile/src/free_edge_path_tests.rs` (a surface
sweep along a single free edge, saved, opened again and edited to the
other edge; along a whole opening, joined end to end; a surface loft's
rail; a pipe wider than a free edge's bend; the refusals; the written form of named, free and mixed paths).

#### Free edges as axes and along paths

A straight free edge of a surface body (the rim an Unstitch or a deleted
face leaves, a trimmed surface's cut edge) is an axis, and a construction
plane or point runs along free edges.

- **The axis of a revolution or a helix** (`revolve`'s and `helix`'s
  `axis`: Surface Revolve and Surface Helix, the solid ones too): beside
  every other reference (a sketch line, an origin or construction axis, a
  straight or circular edge, a face round about an axis, a fixed axis),
  one free edge in the form a path's free edges have, without named edges:
  `{"body": "F1.b0", "openings": [{"opening": {"faces": [...]}, "at": [[x,
  y, z]]}]}`. The openings must pick exactly one free edge, a straight
  one; the axis runs along it from its start to its end as the kernel
  gives the edge (Flip or a negative angle turns the other way, as for a
  named edge). The edge is found again on every recompute, on the body as
  the feature reads it (another component's moved into its coordinates).
  Written back as read; other references keep their forms. A turned design
  (`reorient`) turns the points with the rest. Code: `AxisRef` in
  `core/model/src/features/geom_ref.rs` (`RevolveDef::axis`,
  `HelixDef::axis`).
- **Refused in words:** openings that pick several free edges (`the axis's
  openings pick more than one free edge: pick a single straight one`), a
  curved one (`the free edge picked as the axis is not straight`), none
  (`the axis's openings pick no free edge of the body`; `the axis picks no
  free edge` for an empty list), an opening the body does not have (`body
  … has no opening along the faces …`), named `edges` beside the openings
  (`an axis of open edges is one free edge, without named edges beside
  it`), a mesh body.
- **Along a path** (`construction_plane`'s and `construction_point`'s
  `along_path`, and the plane's `normal_at_point`): a path of a body's
  edges with `openings` ([Paths](construction-measure.md#paths)).

The app: `app/COMMANDS-2.md`, "Free edges as axes and along paths". Tests:
`core/model-tests/features-profile/src/free_edge_axis_tests.rs` (a surface
revolve and a surface helix about a straight rim edge of a block whose top
face was unstitched, saved, opened again and edited to the other edge;
origin axes, sketch lines, named edges and fixed axes written back as
read; the refusals; a construction point and plane along a free edge),
and the UI test of the Surface Revolve free edge
(`tools/ui-surface-revolve-free-edge-test.sh`).

### Chains of edges

Blend Surface, Boundary Surface and Match Surface take chains of a body's
edges: `body`, named `edges` and free edges of `openings` ([Free
edges](#free-edges)) that join end to end into one chain (open or
closed), and `face` (`target_face` for a match), the face beside the chain
where an edge lies between two faces (else each edge's one face; needed
for G1 and G2 only). The body may be a surface body or a solid; it is not
changed unless the feature says so.

### Sketches on general cones and cylinders

A sketch's `{"face", "body", "developed": {…}}` plane also takes a face
that is neither a cylinder nor a cone of revolution but unrolls flat, of a
solid or a surface body:

- a general cone: straight lines through one apex (a loft from an arc to a
  point);
- a general cylinder: parallel straight lines (an extruded open curve).

`Kernel::face_rulings` says how the face is made of straight lines (a
plane, a cone with its apex, a cylinder with its direction, tangent lines,
twisted, bent) and gives a curve across the lines, a point and the normal
in the face's middle. The development itself is the model's
(`core/model-base/src/developed/ruled.rs`): the length along the curve
across the lines, kept by the unrolling, and the distance along the lines.
Its frame is the face's tangent plane at the middle, `y` along the face's
line there (away from the apex, or along the lines counted towards +Z,
else +Y, else +X), `x` across it; `developed.angle` is unused. The
refusals:

- a flat face: "the sketch's face is flat, neither cylindrical nor
  conical: sketch on it as on a plane";
- a face that bends in two directions (a sphere, a torus, a free-form
  face): "the sketch's face bends in two directions, so it cannot be
  unrolled flat: …";
- straight lines that twist: "the sketch's face is made of straight lines
  but twists along them, so it cannot be unrolled flat";
- a kernel without `face_rulings`: "the sketch's face is neither
  cylindrical nor conical".

The `sketch` and `sketch_surface` queries' `surface` has `kind`
`general_cone` or `general_cylinder`, `axis` the face's line at the
origin, `radius` the face's size and a `lattice`: `{"from": [x, y], "to":
[x, y], "count": n, "points": […], "normals": […]}`, `n` by `n` sketch
points from `from` to `to`, row by row along `x`, with their points on the
face and outward normals, which the view draws between. The rays and the
curves' polylines are the model's exact map.

Features on such a sketch:

- Extrude and Emboss raise or sink the profiles along the face's normals
  (`Kernel::face_emboss`: the regions' loops as 3D curves on the face, the
  top on the face's offset surface, the walls between). A taper and
  Emboss's offsets work there too ([Emboss on a sketch on a curved
  face](#emboss-on-a-sketch-on-a-curved-face)).
- Extrude's `taper` (a `distance` extent) tilts the walls from the face's
  normals as Emboss's `taper_angle` does: positive widens the profiles
  away from the face. Extrude's taper is taken on a sketch on any curved
  face with a `distance` extent.
- Extrude's `wrap` wraps onto a cylinder or a cone only and has no
  projection, so it takes one face (Emboss's `more_faces` has no Extrude
  counterpart).
- Split Face cuts the face with bands built from the curves moved along
  the face's normals to both sides (`Kernel::ruled_bands`).
- Sweep and Pipe take the curves as 3D curves on the face, as on a
  cylinder.
- A decal's face may be a general cone or cylinder: the `decals` query's
  `surface` is `general_cone` or `general_cylinder`, its `center` and
  `angle` in the face's development as a sketch on it has it (the origin
  at the face's middle), the grid laid through the development (in pieces
  of at most 6 degrees of the face's tightest bend under the decal), once
  round a closed face at most. A face that does not unroll flat is refused
  in words (`a decal goes on a face that unrolls flat; this face bends in
  two directions`, `… twists along its straight lines`).

Tests: `core/model-tests/sketch-text/src/sketch_general_face_4290_tests.rs`,
`sketch_general_face_4312_tests.rs` (the walls' lean within 0.01 degrees
for Extrude, a decal), the unit tests of `developed/ruled.rs` and the
kernel's `geometry.face_rulings`.

## Silhouettes of free-form faces

The silhouettes of a curved face other than a cylinder, a cone or a plane
(`Kernel::face_silhouettes`, and Project of such a face) are the outline
edges a hidden line removal starts from, made without hiding anything:
the contour lines on the face where its normal is at right angles to the
view (OCCT's contour search over the face's domain, a walked line
approximated by a B-spline) and its boundary edges the contour runs
along, each once. An outline the face hides in part is one curve, not
its seen and hidden pieces.

`MITCAD_DRAWING_TRACE` prints, for a face whose outline takes 100 ms or
more, the time of the contour search and the edges made from it, with
its lines and walked points (`a curved face's outline from the kernel`);
`cli.drawing_pick_reuse_reported` prints those lines with the build's.
See also [Drawing picks asked
again](drawing-views.md#picks-kept-between-picks).

Code: `geometry/src/face_outline.cpp` (`traced_outlines`).
Tests: `test_a_free_form_faces_outline_is_its_contour_whole`
(`geometry/tests/test_face_outline.cpp`: a torus made a B-spline face,
seen slanted: its contour on the surface, the normal square to the view
along it, the parts behind its near side too), `cli.drawing_pick_reuse_reported`.

### What a drawing view draws near a click

A pick asked again on a view spends nearly all of its time in what the
view draws near the click (the trace's `drawn`):

- Each edge and edge point near a click is asked whether it lies there on
  a hidden or tangent line the view does not draw. What is asked of an
  edge's point depends on that point alone, and the ends of the edges
  that meet at a corner are one point: each place is asked once per
  click, its answer kept for the others there (a round face's, which
  depends on its outlines, is asked for each). The trace's `pick's drawn
  lines` line gives the edges and the places.
- A plain click keeps only what the view draws: the lists that decide it
  (the edges seen end on, the rims, the seams on a drawn line, and those
  edges on a line not drawn, grouped so) are looked up by a pick's body,
  edge and face, so a candidate is compared only with the picks it can
  equal. The trace's `pick among` line gives that part of the `drawn`
  time.

Code: `core/model-api/src/drawing_annotations/pick_index.rs`
(`PickIndex`), `ClickDrawn::takes`, `click_drawn` and `undrawn_asked_by`
in `core/model-api/src/drawing_annotations.rs`. Tests:
`the_index_answers_as_comparing_every_pick_did` (the index's answers
against comparing every pick), `cli.drawing_pick_reuse_reported`.

## The face merge across a closed surface

The face merge after a boolean operation joins B-spline faces across the
edge where their surface closes on itself without being periodic: OCCT
makes the surface a periodic B-spline, and port patch 2623 trims that
periodic B-spline (not the surface it started from, which lies past its
bounds), so a tab joined up to a bowl's rim keeps the rib ends merged with
the rounding. The patch makes a B-spline surface periodic on a copy: the
bodies a boolean operation reads share their surfaces with its working
copy, and the merge leaves them unchanged. A merge that fails is left out:
the result keeps the faces as the operation left them.

Code: `third_party/vcpkg-ports/opencascade/2623-shapeupgrade-unifysamedomain-trim-on-the-periodic-bspline-made.patch`
(described in `third_party/vcpkg-ports/docs/booleans-and-face-merge.md`).
Tests: `geometry.port.2623`
(`geometry/tests/port/p2623-closed-surface-merged-across-its-closure.cpp`),
`cli.extrude_replace_reported` (the reported design, under
`MITCAD_MITCAD_REPORTED`: no failed merge in the boolean trace, the rib ends
merged with the rounding after the Join).

## Thicken hides its surfaces

A command that makes a `thicken` start to thicken a surface body (`add_feature` of a
Thicken, or an `edit_feature` that gives one a body of `bodies` it did not
thicken before) hides that body in the same undo step, so that the view
shows the solid made of it, as a
sketch hides when a feature first uses it: the body's `visible` becomes
false (the `bodies` query lists it with `"visible": false`). The body
stays in the design with its faces and their names; Undo shows it again,
and `set_body_visible` shows it. Which Thicken thickens which body is
compared before and after the command, so an edit that keeps them (another
thickness, the operation), a recompute and a reopen leave a body shown by
hand shown; another Thicken of the body hides it again. A body that is
hidden already, or whose visibility follows a condition (`visible_when`),
keeps it. So does a body of which only some faces are thickened (`faces`);
one whose picked faces are all it has hides. The `participants`, and
the bodies a join, cut or intersection without participants works on,
keep their visibility; deleting or suppressing the Thicken later leaves
the body's visibility as it is. The `.solidcraft` import shows a
thickened surface again unless the file names it among its hidden bodies.

Code: `DocState::follow_thicken_use` (`core/model/src/document/bodies.rs`),
called beside `follow_sketch_use` in `Document::apply_inner`; the import's
`visibility` in `core/import-solidcraft/src/lib.rs`. Tests:
`core/model-tests/features-surface/src/thicken_hides_surface_3730_tests.rs`
(a ruled surface thickened as a new body and joined to its block, undo
and redo, shown by hand through an edit, a recompute and a reopen, a
second Thicken, a hidden body and a condition).

## Form: one edit that turns and moves

`form.transform` scales a Form's picked cage vertices, edges and faces
along x, y and z, turns them and then moves them, as one undo step
`Transform in Form1` (Edit Form's Transform, whose handles do all three):

| Command | Fields | Result |
|---|---|---|
| `form.transform` | `form`, `vertices`, `edges`, `faces` (ids in the whole cage, as `form.move`), `factors` [x, y, z] (default 1 each), `angles` [x, y, z] (radians, right-handed, default 0 each), `by` [x, y, z] (mm, default 0 each), `origin` (default: the selection's centre), `preview` | `moved`: the stored vertices that moved; undo step `Transform in Form1` |

Each picked vertex p goes to R (S (p - c)) + c + `by`, where c is `origin`
(the selection's centre when left out), S scales along the fixed x, y and
z axes by `factors`, before the turn, and R turns about the x axis by
`angles[0]`, then about the y axis by `angles[1]`, then about the z axis
by `angles[2]`, the axes fixed (R = Rz Ry Rx, as Move/Copy's Free Move).
On a symmetric cage it keeps the halves equal as the other moves do: a
mirrored vertex moves by the mirror image of the motion, and a vertex on
the symmetry plane stays on it. With `preview` the answer has the edited
`cage` and its `limit` mesh, and nothing changes. Refused in words as the
other moves: nothing picked (`nothing is selected`), an angle, a move or
an origin that is no finite number (`the turn and the move must be
finite`), and as `form.scale` a factor that is zero or no finite number
(`a scale factor must be finite and not zero`).

```json
{"cmd": "form.transform", "form": "F1", "faces": [3], "factors": [2, 1, 1], "angles": [0, 0, 0.785398], "by": [0, 0, 5]}
```

Code: `Motion::Turn` in `core/subdiv/src/edit.rs` (`transform`), the
command in `core/model-api/src/form.rs`. Tests:
`core/model-tests/api/src/form_tests.rs`
(`a_transform_turns_and_moves_as_one_step`: the top of a box cage turned
a quarter about z and moved, the preview equal to the result and
changing nothing, one undo step taken back whole, nothing picked refused;
`a_transform_scales_before_it_turns_and_moves`: the order scale, turn,
move, a zero factor refused)
and `a_turn_then_a_move_in_one_motion` in `core/subdiv` (the order x,
then y).
## Thicken's trace

With `MITCAD_TRACE_THICKEN` set (not empty), a [thicken](#thicken) says
on standard error what it offsets and how long each of its steps takes,
in lines `thicken: …`, written out as they come: the sheet (each face's
surface: its kind, a B-spline's degrees, poles, knots and continuity, the
face's range on it; and, for each edge two faces share, the largest angle
between their normals and the largest distance between the edge's curves
on them, at nine points along it), the faces put on their own ranges, the
half-way offset of a symmetric thicken, each thick offset with its join
(intersection, then arc) and what it gave (done or not, the kernel's error
number, its solids and faces), the checks of the solids, and the naming
and checks of the result. A step that does not return is the one whose
`starts` line has no `done` or `failed` line after it. Nothing else
changes.

The trace showed why a surface loft through smooth closed sections with
four rails did not thicken: its faces are tangent at the sections and
meet at creases up to 24 degrees between them, along the rails, and the
kernel's intersection join, which intersects the faces' offsets along
the whole edge where they touch at its ends, ran into the kernel's time
limit. Thicken now looks for such creases first (two faces whose normals
agree within 1 degree at both ends of their edge and are a tenth of a
radian or more apart somewhere along it; a crease sharp at one end and
tangent at the other, as a die formed transition's, is not one) and over
them joins the wall with arcs at once, rounding each crease on its
outside, the half-way offset of a symmetric thicken too. Where that gives
no sound solid it fails in words (`faces of the surface meet at creases
that run out into tangencies at both ends, and the wall could not be
joined over them`), without trying the intersection join.

The same loft, once its faces were made to meet tangentially along the
rails, thickened to one side but not symmetrically: the trace showed the
thick offset of the half-way sheet refused at once with the kernel's
error 3 (a C0 surface). Two of the loft's faces are of degree 9 across,
with one knot of multiplicity 8 (continuous in the first derivative
there), so their half-way offsets are only C0. The split of the half-way
sheet at its creases removes such a knot from a copy of the offset's
basis instead of cutting the face there (it is smooth to the second
derivative within 1e-7 mm), but leaves the offset on the basis it had.
Thicken now lowers those knots of the half-way faces' bases itself
before that split (`offset_bases_lowered`, with the split's own
tolerance), so the faces are cut only where the basis really bends.

`core.thicken_rails_reported`
(`core/tests/test_thicken_rails_reported.cpp`, the reported design under
`MITCAD_MITCAD_REPORTED`, skipped without it) thickens a surface loft
through three closed splines with four rails by 1 mm, not symmetric and
symmetric, and with two of its rails alone, with the trace on and the
kernel's time limit at 150 s.

Where free edges cross creases at an angle, the step `the walls' ends across
the sheet's creases` makes the walls' ends there exactly; a line `the walls'
ends stay the kernel's: …` says why it could not, and the kernel's solid is
kept. Where several creases end at a corner of the outline, the step `the wall
over flat faces, face by face` comes before the thick offset, and a line `the
wall is left to the kernel's offset: …` says why it gave none.

Code: `tracing_thicken`, `trace_sheet`, `ThickenStep`,
`creases_tangent_at_ends`, `offset_bases_lowered`, `with_exact_ends` and
`flat_solid` in `geometry/src/surfaces.cpp`, the ends at the creases in
`geometry/src/crease_ends.cpp`.

## A path that meets itself

A Sweep's or Pipe's `path` and a Loft's `rails` and `centerline` are
refused in words before the geometry kernel runs when the path crosses or
touches itself, and a solid Sweep or a Pipe when the part of the path it
covers passes closer to itself than the profile is wide around the path
(the Sweep's `profile_width`, under the same conditions as for a 3D
Equation Curve) or than the Pipe's section is wide. This
holds for every path: a 3D sketch's curves, a planar sketch's curves and a
chain of edges as well as a 3D Equation Curve. Its pieces are checked
against each other away from their joints, and each piece against itself;
a 3D Equation Curve's piece against itself keeps its own check, wording
and tolerance, and a helix's turns
keep the Pipe's turns check. Two parts of the path meet
when they come within 0.01 mm of each other (a 3D Equation Curve's
tolerance where it is larger) and lie further apart than that along the
path both ways round a closed one; a near pass counts only where the path
between the two parts leaves the ball of the width about their middle, so
a bend, however tight, is no near pass.

The messages (the place painted on hover, no names or coordinates in the
text; the detail names the path pieces and the points):

- `the path crosses or touches itself, so the sweep along it would cross
  itself there; change the path so that it does not` (Pipe: `the pipe
  along it`; a rail: `a rail crosses or touches itself, so the loft
  through it would cross itself there; change the rail so that it does
  not`; a center line: `the center line …; change the center line so that
  it does not`);
- `the path comes within 10 mm of itself, closer than the profile's 12 mm
  width around the path, so the sweep would pass through itself there;
  keep the parts of the path further apart or make the profile narrower
  around the path`, and for a Pipe `… closer than the pipe's section of
  12 mm is wide, so the pipe would pass through itself there; make
  Section Size smaller than 10 mm or keep the parts of the path further apart`
  (the two nearest points are the places);
- for a chained path (`"chain": true`) whose Chain Selection added curves
  to the picked ones, the advice is `Chain Selection also took the curves
  joined to the picked ones; turn it off to sweep along the picked curves
  alone` (Pipe: `to run the pipe along the picked curves alone`, Loft:
  `to follow the picked curves alone`). A fit-point spline drawn through
  the corners of lines that run between its ends is such a case: Chain
  Selection joins the lines to it into a closed loop that touches itself at
  the corners.

```json
{"type": "sweep", "profiles": [{"sketch": "F3", "region": "r{c2}"}],
 "path": {"spatial_sketch": "F1", "curves": ["c12"], "chain": true}, "operation": "new_body"}
```

While a path input of Sweep or Pipe (and Offset Curve's Source Curve) is open, the view
draws the curves Chain Selection joins to a 3D sketch's picked curves in
the input's color beside the picks (`InputDef::addedPicks`,
`spatialRouteAdded` in `app/commands/CommandSupport.cpp`; logged as
`<command> picks added by the inputs highlighted: …`).

Code: `core/model/src/features/path_meets.rs` (`crossing`, `near_pass`,
`Checked`), `path::refuse_crossing` and `refuse_meeting`, `path::chain_added`,
`refuse_path_near_pass` in `sweep.rs` and `pipe.rs`. Tests:
`core/model/src/features/path_meets_tests.rs` (crossings at joints and across
pieces, near passes, bends, the swept part, a helix and an equation curve not
checked against themselves),
`core/model-tests/features-sweep/src/path_meets_itself_5639_tests.rs` (the 3D
sketch's spline and lines: the chained Sweep refused, the spline alone built;
a planar chain that crosses itself, a planar chain and a chain of edges closer
than the section), CLI `cli.sweep_chained_loop_reported` (the reported design
with the real kernel) and the UI test `tools/ui-sketch3d-pipe-test.sh` (the
joined curves highlighted).

## Boundary Surface through curve chains

A curve entry of a [boundary_surface](#boundary_surface) network (`u`
and `v`, and the curves of a one-way surface, `u` alone) may be a chain
of curves that meet tangentially, such as a line, an arc and a line.
Each run of such curves (their ends within 1e-6 mm, their tangents within
the model's angular tolerance) becomes one curve by arc length,
continuous in its first derivative across the joins, as a Loft's
`tangent_edges` `merge` joins a run (a polynomial B-spline within 1e-8 mm
of the curves). The face stays one face through every curve, and it is
continuous in its first derivative across the joins' lines, which the
geometry kernel's offset needs: Offset Surface, Thicken and Shell take
it (a chain joined at each curve's own parameter speed, a line's length
and an arc's angle, would be tangent at its joins but only C0 in its
parameter, and so would the face). Chains whose curves meet at a corner keep it (the face is C0 there, the
curves' own geometry), and a single curve is used as it is.

When the kernel's offset refuses a face because its surface is only C0
somewhere (`BRepOffset_C0Geometry`), Offset Surface and Thicken say so:
`offset surface: the faces could not be offset: a face has a crease (its
surface is continuous only in position there), which the geometry
kernel's offset does not take` (Thicken: `thicken failed; the surface
could not be thickened: a face has a crease …`, or `… could not be offset
by half the thickness: …` for a symmetric thicken), the creased faces
painted and named in the detail. Other refusals keep their words (`a
face may be more tightly curved than the distance`).

Code: `geometry/src/surface_fills.cpp` (`curve_of`),
`geometry/src/loft_merge.cpp` (`runs_on_smoothly`,
`joined_tangent_edges`), `geometry/src/surface_offsets.cpp`
(`creased_offset_error`, `offset_surface`), `geometry/src/surfaces.cpp`
(`thick_solid`, `offset_sheet`). Tests: `geometry.boundary_tangent_chains`
(`geometry/tests/test_boundary_tangent_chains.cpp`: the reported network
is not C0, runs through its curves, offsets by 0.01 and 2 mm and thickens
by 2 mm, and that solid shells with a wall of 0.5 mm by the geometry
kernel's own wall; the one-way surface is not C0; chains with a corner
keep it and are refused for the crease),
CLI `cli.boundary_network_tangent_chains_5969` (the reported commands).

## Keep Opening: a loft of openings

```json
{"type": "loft", "operation": "new_body", "tangent_edges": "merge", "keep_opening": true,
 "end_condition": {"type": "tangent", "weight": 1},
 "sections": [{"type": "face", "body": "F2.b0", "face": "F4:split"},
              {"type": "face", "body": "F4.b0", "face": "F4:split"}]}
```

`keep_opening` (left out: false) makes a solid loft between two faces of
one opening each hollow, as two sketch rings are ([Hollow lofts and holes
left out](#hollow-lofts-and-holes-left-out)): the faces' outer boundaries
are lofted into the outside, their openings into a passage through it, and
the passage is cut out of the outside. Without it a face lofts its outer
boundary, solid across its opening ([Loft sections](#loft-sections)), as
lofts saved before it do. A tube split in two whose one half is turned
about an outer edge of the split, lofted from one split face to the other,
so bridges the bend with a passage all the way through.

- **Sections:** exactly two, each a `face` (`section 1: keeping the
  opening needs a face of a body`; `sections 1, 2 and 3: keeping the
  opening needs exactly two sections`), each planar with one opening; the
  kernel names the face that is not (`section 2: keeping the opening needs
  a planar face`, `section 2: the face has no opening to keep`, `section
  2: the face has more than one opening; keeping the opening needs one`),
  so an earlier edit that fills or splits an opening fails the loft there
  instead of filling it.
- **Ends:** both free, or `tangent` (to the faces next to the section, no
  `face` of its own) at the first or the last section; any other
  combination is refused (`keeping the opening takes free ends or a
  tangent end at one of them`). A Tangent end continues the outer walls
  across the outer boundary and the opening's walls across the opening:
  the loft leaves (or arrives) tangent to both. Each point's takeoff is
  `weight` times the distance from that point to its corresponding point
  on the other section (not the mean distance between the sections'
  corresponding vertices that a face loft's Tangent end takes), and the
  free end's rule ([Loft end conditions](#loft-end-conditions)) is
  measured the same way; so two faces turned about an edge they share loft
  into the faces' shape scaled from that edge at every place along the
  loft, and the passage stays inside the walls all the way. `ruled` goes
  with free ends.
- **Not with:** `surface` (`a surface loft has no opening to keep`),
  `closed`, `rails` or `centerline` (`keeping the opening needs an open
  loft without rails or a center line`).
- **An edge the faces share:** where both sections run along one edge (the
  edge a half was turned about), the loft has no side face there: the
  caps meet along the edge, and nothing reaches out past it. The passage
  must stay inside the walls between the sections, else the loft fails
  (`the loft's opening runs through its outer wall between the sections`).
- **Faces:** `side(E{…})` after the first section's edges, the outer
  boundary's and the opening's (none for a shared edge), and the caps
  `start(<face>)` and `end(<face>)`, each a ring of the face's outline and
  opening. The source bodies stay as they are.

The panel's Loft has **Keep Opening** below **Profiles**
([app/COMMANDS.md](../../../../app/COMMANDS.md#lofts-keep-opening-mitcad5928)).
Code: `LoftDef::check_keep_opening` (`core/model/src/features/loft.rs`),
`opening_loft`, `only_hole` and `cut_opening` in `geometry/src/loft.cpp`,
`SkinSection::walls` in `geometry/src/loft_skin.hpp` (`end_rows`,
`with_corners`, `far_end`, `collapsed` in `loft_skin.cpp`). Tests:
`core.model-tests.features-sweep` (`loft_keep_opening_5928_tests.rs`, mock
kernel: the option reaches the kernel with free and Tangent ends in either
order, kept through saving and loading and an earlier change, left out
when off; the refusals), `geometry.loft_keep_opening` (a tube split and
turned 28 and 40 degrees about the shared edge: free and Tangent ends, both
orders, one valid hollow solid of the expected volume, no face along the
shared edge, the passage open and the walls tangent; filled without the
option; the source bodies unchanged; the refusals).

## Exact sides along lines and arcs

A Sweep (perpendicular, without a frame the user picks, twists, tapers,
end scales or guides) or a Pipe along a smooth path in no plane that
runs straight somewhere (a Blend Curve's straight end) carries its frames
along the path, and the geometry kernel approximates every side of such a
sweep as a B-spline surface, also where the path is a line or an arc. Each
side along a straight or circular piece of the path is then put on the
surface the profile edge sweeps there exactly: along a line a cylinder (a
circle square to it), a plane
(a line) or the edge's extrusion surface; along an arc a torus (a circle
centred on the path), a cylinder, cone or plane (a line) or the edge's
surface of revolution. Only the sides along spline pieces of the path
keep their B-spline surfaces. The body has one side per piece of the
path and profile edge, as before, with the same names; later booleans and
roundings meet the analytic surfaces. A side whose built surface lies
farther than twice the sweep's tolerance (0.2 µm) from the exact one, or
whose body does not check valid on it, stays as built; with
`MITCAD_SWEEP_TRACE` set a `sweep-trace:` line on standard error says
which and why. Along a path in a plane, a helix, and in the other frame
modes the kernel builds those sides exact already, or the frame turns
the profile along them. Surface Sweep does the same for its sheets (see
[Surface Sweep: exact sides](#surface-sweep-exact-sides)).

```json
{"type": "sweep", "profiles": [{"sketch": "F6", "region": "r{c2}"}],
 "path": {"feature": "F7"}, "operation": "new_body"}
```

(F7 a Composite Curve of a line, a Blend Curve and a line in no plane:
the sides along the lines are cylinders, the Blend Curve's a B-spline.)

Code: `geometry/src/exact_pipe_sides.cpp` (`exact_piece_sides`, called by
`sweep` and `pipe` in `path_sweep.cpp`), `exact_surfaces` in
`geometry/src/canonical.cpp` (sides closed round their profile's circle,
`Around`). Tests: `geometry.sweep_straight_ends` (`test_exact_sides`: a
circle and a square along a line, an arc and a blend in no plane, the
surface types and face counts, a cylinder cut across the line, and Pipe)
and CLI `cli.sweep_exact_sides_reported` (the reported design).

## Loft matching points and connection lines

A `loft` (solid or `"surface": true`) has two fields for how its sections
meet and how it runs through them, and its preview reports the loft's
connection lines.

- `matching`: which point of each section meets which point of the next.
  Each match is `{"points": [...]}`, one point on every section that is
  not a point, in the sections' order: a sketch point (`{"sketch": "F3",
  "point": "p5"}`), a vertex, a construction point or a fixed point
  (`{"point": [x, y, z]}`), each on its section within 0.01 mm. The points
  of one match meet along one line of the loft. Each section is split
  where a match's point lies inside one of its edges, and the sections are
  matched from the first match's points, each running the same way round as
  the one before it (seen from section to section, so sections may go round
  a ring, `closed` or not), between each two neighbouring points by arc
  length, as rails match them (nothing bends the loft towards the
  points). Free ends make the smooth
  piecewise surfaces through three or more sections and a ruled one
  between two; end conditions still apply. Refused with rails (`a loft
  matches its sections by its rails or by matching points, not both`: the
  rails already say which points meet), with a wrong number of points
  (`matching point 1: it needs a point on each of the 2 sections that are
  not points, in their order`), along a center line (`unsupported: …`: the
  kernel's sweep along it matches the sections' edges itself, whatever
  edges and starts it is given), and by the kernel for a point off its
  section (`matching point 1 does not lie on the second profile`), two
  matches at one place, and matches that lie in another order round a
  section than round the first.
  - Open sections (a surface loft's curves or edges that do not close):
    nothing goes round, and the points say which ends meet. Two matches or
    more by their order along the sections: a section on which they lie in
    the opposite order is turned round, any other order is refused (`the
    matching points lie in another order along the second section than
    along the first section`). One match at an end of the sections joins
    those ends. One match between the ends keeps the automatic pairing of
    the ends, turned round by `reverse_pairing`; otherwise
    `reverse_pairing` changes nothing beside matching points. The stretches
    before the first point and after the last one are matched by arc
    length too. A point within 0.01 mm of an end is that end, and an end
    meets an end (`matching point 1 is at an end of the first section and
    between the ends of the second section; an end of a section meets an end
    of the next`).
  - A ruled loft through more than two sections, or a closed one: the
    sections matched at the points, straight from each to the next, a face
    per edge and span as without them.
  - A hollow loft, and one with `keep_opening`: each match lies on both
    outer outlines or on both openings (`matching point 1 joins the outer
    outline of one profile to the opening of the other` otherwise). The
    outside and the opening are matched on their own, one without matches
    as without the field; an opening that then runs through the outer wall
    is refused as before.
- `inner_tangency`: the indices into `sections` (from 0) of inner
  sections the loft runs through at right angles to their plane, tangent
  to the section's normal: at every point of such a section the loft's own
  derivative across it is turned onto the normal (its part along the
  normal kept), towards the next section. The section must lie in a plane
  (a sketch profile, a planar face, curves of a planar sketch); a chain of
  a body's edges, a curve feature's curve or 3D sketch curves are refused
  (`section 2: tangency at an inner section needs a section that lies in a
  plane`), so are the first and the last section (`tangency at inner
  sections: section 1 is not an inner section; the first and the last take
  end conditions`), a section listed twice, a ruled loft (it runs straight
  from section to section, so its direction at a section is given), a loft
  along a center line (`unsupported: …`: the kernel's sweep along it takes
  no direction at a section), and by the kernel a non-planar face and a
  loft that runs back through the section. Along rails the rails carry the
  loft through its inner sections: it crosses a section at right angles
  where every rail does (within 5e-7 rad), and is then built as without
  the field and checked (within 1e-6 rad all along the section); else no
  loft through the rails can, and the rail is named (`the first rail
  crosses the second profile 12.3 degrees off a right angle; a loft along
  rails crosses a profile at right angles only where every rail does`).

```json
{"type": "loft", "operation": "new_body",
 "sections": [{"type": "profile", "sketch": "F1", "region": "r{c1}"},
              {"type": "profile", "sketch": "F3", "region": "r{c1}"},
              {"type": "profile", "sketch": "F5", "region": "r{c1}"}],
 "matching": [{"points": [{"sketch": "F1", "point": "p2"},
                          {"sketch": "F3", "point": "p4"},
                          {"sketch": "F5", "point": "p2"}]}],
 "inner_tangency": [1]}
```

The preview of a loft (`preview`, its feature being added or edited)
reports `preview_lines`: the loft's connection lines, the edges of the
built loft that run from section to section (between side faces, a side's
seam too), not those on a section (its caps' and the sections' own edges,
within 0.01 mm of a section), each 17 points from one end to the other in
the component's coordinates. They are made for the open command's preview
only (`Evaluate::preview_lines`), never in a plain recompute; the Loft and
Surface Loft panels draw them while they are open.

Code: `core/model/src/features/loft.rs` (`LoftMatch`, `check_matching`,
`check_inner_tangency`, `kernel_matches`, `connection_lines`),
`Kernel::loft_connections` (`core/model-base/src/kernel.rs`),
`geometry/src/loft.cpp` (`loft_connections`, the crossing planes),
`geometry/src/loft_skin.cpp` (matching at the points through
`match_at_points` and `match_along_rails`, the ruled loft's sections through
`matched_at_points`, the crossing derivatives in `skin_surfaces`, the rails'
directions at a crossed section in `rail_directions`) and
`geometry/src/skin.cpp` (inner derivatives of `EndInterpolation` and
`HermiteInterpolation`). Tests:
`core/model-tests/features-sweep/src/loft_matching_4669_tests.rs` and
`geometry.loft_matching`.

## Surface Sweep: exact sides

A perpendicular surface sweep of sketch curves (`"surface": true` with
`curves`) along a smooth path in no plane gets its
sides along the path's straight and circular pieces on the surfaces the
curves sweep there exactly, as a solid Sweep's (see
[Exact sides along lines and arcs](#exact-sides-along-lines-and-arcs)):
a circle centred on the path a cylinder along each line and a torus along
each arc, a line a plane along a line and a plane, cylinder or cone about
an arc's axis, any other curve its extrusion or revolution surface. The
sides along spline pieces (a Blend Curve) keep their B-spline surfaces.
The sheet has one side per piece of the path and curve, with the names it
had (`<feature>:side(<curve>)#k`). A side whose built surface lies farther
than twice the sweep's tolerance (0.2 µm) from the exact one stays as
built, and so does every side where the sheet with them would not check
valid, a face's area or boundary would move past what the fit explains
(the checks that hold a sheet's open edges in place; a sheet has no volume
to check); `MITCAD_SWEEP_TRACE` names them. Unchanged: the parallel
orientation, paths in one plane and straight paths. (A surface sweep of
`profiles` is the solid Sweep's walls and has their exact sides already.)

```json
{"type": "sweep", "surface": true, "operation": "new_body",
 "curves": {"sketch": "F6", "curves": ["c1"]}, "path": {"feature": "F7"}}
```

(F7 a Composite Curve of a line, an arc and a Blend Curve in no plane,
c1 a circle about the path's start: a cylinder, a torus and a B-spline.)

Code: `pipe_of` and `exact_sheet_sides` in
`geometry/src/surface_sweeps.cpp`, calling `exact_piece_sides`
(`geometry/src/exact_pipe_sides.cpp`). Test:
`geometry.surface_sweep_exact_sides` (a circle and an open polyline along
a line, an arc and a blend in no plane: the surface types along each
piece, the face count and names; the parallel orientation and a path in
one plane as before).

### flatten

```json
{"type": "flatten", "body": "F2.b0", "faces": ["F2:side(c1)", "F4:side(c2)"],
 "cut_edges": ["E{F2:side(c1)|F4:side(c5)}"],
 "seam_edge": {"body": "F2.b0", "openings": [{"opening": {"faces": ["F2:side(c1)"]},
                                               "at": [[-30, 0, 0]]}]},
 "seam_position": 0, "placement": "on_xy_plane"}
```

Faces of a body laid flat as one net, for paper templates
and models: a new surface body whose faces lie in one plane, one flat face
`<feature>:flat(<face>)` for each source face, at its own size and without
any allowance (no thickness, no K-factor). The source body is not changed,
and the net follows it.

| Input | Meaning |
| --- | --- |
| `body` | A surface body, or a solid. |
| `faces` | The faces, the first one the one the others are laid beside; every face when left out. |
| `cut_edges` | Edges between the faces where the net is cut open instead of folded. One between no two of the faces changes nothing. |
| `seam` | Where a face that closes round its axis is opened: a point (a vertex, a sketch point, a construction or fixed point) on it, as [References to geometry](core.md#references-to-geometry) names it. Not an edge. |
| `seam_edge`, `seam_position` | The same point as a place on one edge instead: a path of a single named edge, or of a single free edge by its `openings` (a cone surface's base edge has no name), and the share of its length from its start, 0 to 1 (0.5 when left out, an expression allowed). |
| `placement` | `keep_in_place` (default): in the plane of the first face, a curved one's the plane that touches it along the straight line its development starts at; `on_xy_plane`: in the XY plane, seen from above as from outside the body, the lower left corner of the net's box at the origin. |

- **Each face:** a flat face as it is; a cylindrical or conical one (an
  oblique cone too) by the development of
  [Cylindrical and conical faces laid flat](import-export.md#cylindrical-and-conical-faces-laid-flat),
  a cone to its tip a sector whose radius is the slant height and whose arc
  is as long as the base circle.
- **The seam:** without `seam` a face that closes round its axis opens at
  its own seam. With it the face opens along its straight line through the
  point, with no gap, and its own seam is gone. The point must lie on such a
  face within 0.01 mm, and not at a cone's tip.
- **Joined faces:** the faces stay joined across the edges they share. A
  straight edge is a fold, and a curved one joins only faces that go on
  smoothly into each other there. The folds are lines of the net's DXF
  ([The folds of a flattened body](import-export.md#the-folds-of-a-flattened-body)).
- **Refused in words**, with the place painted: a face curved two ways, or
  curved but on no cylinder or cone; edges along which the faces cannot stay
  joined (a closed box: name some as `cut_edges`); faces that share no edge
  that is not cut; faces that would lie over each other, never split without
  being asked; a seam's point on no closed face, at a cone's tip, or where
  the cut would take a piece off the face.

Code: `core/model/src/features/flatten.rs`, `Kernel::flatten_faces`
(`core/model-base/src/kernel.rs`), `geometry/src/flatten.cpp` (the layout
and the body), `detail::flat_face` in `geometry/src/sheet_develop.cpp` (one
curved face, its outline edge by edge). Tests: `geometry.flatten`,
`core/model-tests/features-surface/src/flatten_6260_tests.rs`,
`cli.flatten_net`, and the UI test `tools/ui-flatten-test.sh`.

### Leaving a plane at right angles

A [boundary_surface](#boundary_surface) may leave a plane at right angles
along curves that lie in it: the half of a symmetric part leaves its mirror
plane squarely, so that the half and its mirror image join without a crease.
The curve's entry names the plane in `normal_to` and has a `continuity` of
`g1` or `g2`:

```json
{"type": "boundary_surface",
 "u": [{"sketch": "F1", "curves": ["c1"], "continuity": "g1", "normal_to": "xz"},
       {"sketch": "F3", "curves": ["c1"]}]}
{"type": "boundary_surface", "boundary": [
   {"sketch": "F7", "curves": ["c4"], "continuity": "g1", "normal_to": "xz"},
   {"sketch": "F8", "curves": ["c4"]}]}
```

- **The plane:** an origin plane, a construction plane (`"F2"`) or a planar
  face (`{"body", "face"}`), as a mirror's `plane`. The surface refers to it
  and is made again when it moves.
- **The curve:** in a network, the first or the last of `u`, or of `v`, that
  is sketch curves or a feature's curve; in a loop, an entry of sketch
  curves, in place of their sketch's plane. It must lie in the plane within
  0.01 mm.
- **`g1` and `g2`:** with either the surface and its mirror image have one
  tangent plane along the curve and the same curvature across it, as a
  surface square to a plane bends alike on both sides of it. In a network
  without `v`, `g2` also evens the pace of the surface's lines across the
  curve, so that they join their images with their second derivative too;
  with `v` the crossing curves set that pace. In a loop both make the same
  surface.
- **Refused when added, in words:** `normal_to` beside `to_face` (`a curve of
  a boundary surface meets a face along it or a plane at right angles, not
  both`), on edges or a point (`a plane to leave at right angles is picked for
  sketch curves or a feature's curve; edges meet the face beside them`), with
  `g0` (`a plane to leave at right angles goes with G1 or G2: with G0 the
  surface runs through the curve only`), on an inner curve or a guide (they
  have no continuity). `to_face` takes no plane.
- **Refused when made, in words**, with the place painted: a curve off its
  plane; a crossing curve that does not leave the plane at right angles; a
  surface that cannot leave it so (one that lies in the plane, or goes over to
  its other side).

How it is made (`geometry/src/surface_fills.cpp`): a network as in [A network
meeting faces along its outer
curves](#a-network-meeting-faces-along-its-outer-curves), the slope across the
side keeping only its part along the plane's normal, and with `g2` without
`v` the bending across losing its part along it; checked within 0.001 rad at
every station. A loop is filled tangent to the strip swept from the curves
along the plane's normal, and checked half way along each curve (0.05 rad: the
fill is an approximation).

In the application: Boundary Surface's Own Continuity (Type Network), a row's
Meets set to Normal to Plane, and its Normal to Plane list (Type Fill a Loop):
`app/command-notes/boundary-normal-plane.md`.

Code: `core/model/src/features/boundary_surface.rs`
(`BoundaryCurveRef::normal_to`, `read_normal_to`),
`core/model-base/src/surface_modelling.rs` (`NormalPlane`),
`geometry/src/surface_fills.cpp` (`side_correction`, `check_square`,
`square_strip`, `check_square_fill`). Tests: `geometry.boundary_normal_plane`,
`core/model-tests/features-surface/src/boundary_normal_plane_6981_tests.rs`,
`cli.boundary_normal_plane_6981` (the report's splines mirrored and stitched:
the seam a crease without `normal_to`, smooth with it) and the UI test
`tools/ui-boundary-normal-plane-test.sh`.

### rebuild_surface

```json
{"type": "rebuild_surface", "body": "F6.b0", "faces": ["F6:blend"], "tolerance": 0.02,
 "degree": 5, "spans_u": 24, "spans_v": 1, "continuity": "g2"}
```

B-spline faces of a surface body fitted again within a tolerance, with fewer
control points or with a chosen degree and spans. A blend, a
fill or an import can have a control point net far denser than its shape
needs; [fair_surface](#fair_surface) moves control points and keeps their
number. The body keeps its id, the faces their names, and the body's faces
are sewn again.

| Input | Meaning |
| --- | --- |
| `body` | A surface body. A solid is refused. |
| `faces` | The faces; every face when left out. Faces of other surface types stay as they are. |
| `tolerance` | The farthest a rebuilt face may lie from the face it was, a parameter (mm, more than 0; no default). |
| `degree`, `spans_u`, `spans_v` | The degree both ways (2 to 7) and the spans along U and V (1 to 200 each): all three, or none of them. Left out: automatic, the fewest control points found that stay within the tolerance. |
| `continuity` | What a face keeps along its edges, so that it meets its neighbours as before: `g0` its edges, `g1` (default) also its tangent plane there, `g2` also its curvature across them. |

- **The fit:** by least squares over the face's own parameters, its corners
  held, and for `g1` and `g2` the derivatives across its edges. A face that
  closes on itself keeps its curvature across the seam, whatever
  `continuity` says. A crease inside a face stays a crease.
- **Automatic** tries one span of degree 1 and 2, and spans of degree 3 and 5
  from the fewest up, each way on its own, and takes the pair with the
  fewest control points that passes the comparison. The spans of a way are
  equally long (between creases), not placed where the shape bends
  abruptly, so a blend along sketch splines, whose bend changes abruptly at
  their points, takes more of them. Often the edges decide the number, not
  `tolerance`: they are held closer, see the comparison.
- **The comparison** is between the two faces, not at the fitted points
  alone: between the knots of both, from each to the other. Along the edges
  the gap may be 0.0005 mm at most (less with a smaller tolerance), so that
  the body can be sewn, and what `continuity` asks must hold there.
- **Faces that stay:** in the automatic way a face for which no fewer
  control points will do stays as it is, when another face is rebuilt or
  when it has the fewest already.
- **Refused in words**, with the face painted: a trimmed face (one not
  bounded by the four sides of its own surface), as a fit keeps only those
  sides; no face with fewer control points within the tolerance; a chosen
  degree and spans that leave the tolerance or do not keep the edges.
  Refused when added: a tolerance that is not more than 0, only some of
  `degree`, `spans_u` and `spans_v`, and values out of their ranges.

A preview of a `rebuild_surface` that succeeds reports under `rebuilt_faces`
what became of each face, in the body's order:

```json
[{"face": "F6:blend", "outcome": "rebuilt", "before": [81, 6], "after": [21, 6],
  "deviation": 0.0004, "at": [36.0, 26.0, 40.0]}]
```

`outcome` is `rebuilt`, `other_surface` (not a B-spline face), `fewest` (no
face has fewer control points) or `none_within` (fewer do not stay within
the tolerance or do not keep the edges); `before` and `after` are the control
points along U and V, the same for a face that stayed; `deviation` is the
largest distance found between the two faces (mm), and `at` where it is.

Code: `core/model/src/features/rebuild_surface.rs`,
`Kernel::rebuild_surface` (`core/model-base/src/kernel.rs`),
`geometry/src/rebuild_surface.cpp`. Tests: `geometry.rebuild_surface` (the
reported blend at each continuity, in a sewn body, closed on itself, a
chosen net, the refusals), `core/model-tests/features-surface/src/rebuild_surface_6976_tests.rs`,
`cli.rebuild_surface` (`tools/cli/rebuild-surface-test.py`: the reported
design, its control points in the STEP file before and after, G2 to both
sheets once stitched), and the UI test `tools/ui-rebuild-surface-test.sh`.

## Surface sweeps with sweep options

A surface sweep of `curves` or of `profile_curves` takes `guide_rail`,
`guide_rail2`, `profile_scaling`, `rail_point`, `guide_surfaces`,
`twist_angle`, `taper_angle` and `end_scale` as a solid [Sweep](#sweep)
does: the same laws, the same rules of what goes together and the same
refusals. Round a whole closed path it takes a twist that closes, and none of
the other variations ([Twists round a closed
path](#twists-round-a-closed-path)).

```json
{"type": "sweep", "surface": true, "operation": "new_body",
 "curves": {"sketch": "F3", "curves": ["c1"]}, "path": {"sketch": "F1", "curves": ["c1"]},
 "guide_rail": {"sketch": "F2", "curves": ["c1"]}}
```

- Several chains of curves are placed as one profile is: one place on the
  path for all of them.
- A closed chain sweeps the walls that the solid sweep of the area inside it
  has, without the caps.
- An open chain is turned, moved and sized along the path as the solid sweep
  does its profile, on both sides of the curves when they lie inside the
  path.
- `taper_angle` of an open chain: the curves are offset square to
  themselves by `s tan(taper)` at the distance `s` along the path, a
  positive angle outwards. Outwards is away from the area between the chain
  and the straight line that joins its ends (a channel opens); a straight
  line leans away from the path.
- `taper_angle` of an open chain round a corner of the path: the taper
  carries on as the path's length does, as a [solid
  sweep's](#sweep-taper-angle), and the walls on both sides of the corner
  end in the plane that halves it. Outside the corner they are the solid
  sweep's walls, the corner's section run on to the plane. Inside it the
  walls before the corner meet the plane where they have leaned less, and
  the walls after it where they have leaned more: a flat step in the plane
  joins them, zero wide at the path and wider away from it (by about `2 u
  tan(turn / 2) tan(taper)` at the distance `u` inside the corner). A solid
  sweep, whose runs are fused, has its steps there where a run's end shows.
- Refused for an open chain, beside what a solid sweep refuses: the taper of
  a straight line that runs through the path (`the Taper Angle has no side
  to lean the open curves to: …`). Round corners it is refused as a solid
  sweep's: a path that turns back on itself, a taper that closes the curves,
  and runs that cannot be joined, as where a run between two corners is too
  short for the walls inside both.
- Faces are `<feature>:side(<curve>)`, `#k` where a curve's wall is in
  pieces (the runs of the path, the walls and steps at a corner, a taper on
  both sides of the curves).
- A `frame` is refused with curves; a [fixed binormal](#a-fixed-binormal)
  turns the curves as it does a solid sweep's profile, with none of these
  options. A sweep of [fixed curves](#fixed-curves-of-a-surface-sweep) takes
  the end scale alone of these options.

Code: `sweep_sheet` in `geometry/src/surface_sweeps.cpp`, `swept_walls` in
`geometry/src/path_sweep.cpp`. Tests: `geometry.surface_sweep_options`,
`core/model-tests/features-sweep/src/surface_sweep_options_6975_tests.rs`,
`cli.surface_sweep_options_6975`, and the panel's UI test
`tools/ui-surface-sweep-options-test.sh`.

#### A profile that reaches the center of a bend

A perpendicular sweep's profile, or a pipe's section, may end exactly on
the axis of a circular arc of the path (within 1e-6 mm, as a Revolve's
profile may touch its axis): with an edge along the axis, a corner or a
point of a curve on it. Along that arc it is turned about the arc's axis,
whole: an edge on the axis stays put and sweeps no face, a point on it is a
tip. The solid is the one Revolve makes of the same profile about that axis
by the arc's angle, joined with what is swept along the rest of the path.
The profile does not pass through itself there, so nothing is noted, and a
pipe has no tight-bend warning. A profile that ends short of the axis by
more is swept as any other; one that reaches past it by more is [built in
pieces](#a-profile-that-passes-through-itself).

Where a sweep or pipe is not built and its profile reaches the center of a
bend of the path (to it or past it), the refusal says so with the numbers,
its place the path in that bend:

- a sweep: `the sweep could not be built: the profile reaches 163.06 mm
  towards the center of a bend of the path with radius 32.61 mm, at a curve
  of Sketch6`. With a twist, a taper, an end scale, a guide rail or a point
  as a profile, the copies of the profile along the path are measured as
  they are turned and sized (above, a profile that grows five times);
- a pipe along its whole path: `the pipe could not be built: the path bends
  with radius 3 mm at a curve of Sketch1; the pipe needs at least 5 mm; make
  Section Size smaller than 6 mm`; along a part of it, as a sweep, with `its
  section reaches …, at a curve of Sketch1; make Section Size smaller`.

The `detail` for agents also has what failed, the curve's place among the
curves of the swept path and more digits. A sweep or pipe that the geometry
kernel does not build where no such cause is found keeps `the profile could
not be swept along the path`; its places are then where the profile meets
the path and where the path starts. Tests:
`geometry.sweep_profile_on_bend_axis`, `f3_tests` and
`pipe_tight_bends_tests` (mock kernel), `cli.sketch3d_pipe` and
`cli.sweep_profile_on_bend_axis_reported` (a reported design under
`MITCAD_MITCAD_REPORTED`).

#### A chained path that ends along the profile

A profile moved along a curve in its own plane sweeps no solid. A sweep's
`path` with `"chain": true` therefore leaves out the curves Chain Selection
added at an end of an open path that lie in the profile's plane and stay
within the outer outline of one of its areas (on it and in its holes too):
an arc that leaves a tube's end face at its rim, where a projected section
of the face ends as well, is swept alone. The path is then the one the other
curves make, in its direction too, and the preview's `sweep_path` tells the
profile's place on it. The curve listed in `curves` always stays, and so
does a run of curves that goes on past the profile (a leg of a path with the
profile at its corner). It holds for every solid and surface sweep of
regions, of curves that close and of a body face, with a guide rail and
guide surfaces too; the design keeps the path as it was given.

A sweep's Join that touches no body says why where that is known, after
`the sweep does not touch any participant body`:

- `: one end of the path runs in the profile's own plane, where the profile
  sweeps no solid; leave that curve out of the path`, or for curves Chain
  Selection added `… . Chain Selection also took the curves joined to the
  picked ones; turn it off to sweep along the picked curves alone` (the
  path's end is the place);
- `: the nearest one is 45 mm away from it`: how far the swept solid lies
  from the nearest body it could join.

A Join the geometry kernel does not build along a path that ends along the
profile says `the sweep along this path could not be built: one end of the
path runs in the profile's own plane, …`, with the kernel's own words in the
`detail`. Code: `core/model/src/features/path_on_profile.rs`. Tests:
`path_on_profile_7408_tests` (mock kernel),
`cli.sweep_ring_along_rim_arc_7408` and `cli.sweep_tube_ends_reported` (a
reported design under `MITCAD_MITCAD_REPORTED`).

#### Varied sweeps that pass through themselves

A sweep with a twist, a taper, an end scale, guide rails or (with a twist) a
point as a profile is lofted through copies of the profile. It passes
through itself exactly where two of the copies meet, which the check of the
finished solid does not tell (a body turned inside out is valid), so the
copies are looked at before anything is lofted:

- in a bend of the path whose center a copy reaches past (by more than 1e-6
  mm), at the copies or between them, no cut helps. The sweep is lofted in
  one piece and is kept or refused (below), with the profile as it is turned
  and sized there. A profile that only touches the center is lofted and says
  nothing. A profile that leans to the path folds sooner than it reaches the
  center;
- where a curve of the path comes back to itself, the loft is cut at a copy
  on the way, each piece lofted through the same copies, and the pieces are
  joined when they overlap. The material they share counts once, and the
  sweep notes `the swept profile passes through itself along the path; it was
  built in pieces joined into one solid`. Pieces that only come near each
  other are not used: the sweep in one piece stays. Curves of the path that
  bend differently are lofted apart and joined anyway;
- at a corner of the path too sharp for the profile (two copies next to each
  other meet) and where the pieces do not join, the sweep is lofted in one
  piece too, and is kept or refused.

A sweep that passes through itself in one piece is never given without a
word. This holds for every sweep, also those of the sections below, and for the
walls of open curves ([Surface sweeps of curves that
fold](#surface-sweeps-of-curves-that-fold)):

- where the kernel's check calls the solid valid and its volume is positive,
  it is kept, as saved designs hold such bodies, whose fold can be a sliver at
  an end cap. The feature warns `the sweep passes through itself: the profile
  reaches 21 mm towards the center of a bend of the path with radius 20 mm, at
  a curve of Sketch6`, or where no bend's center is reached `the sweep passes
  through itself along its path and could not be built in pieces there`. The
  warning's place is the path there;
- where the solid is not valid, is turned inside out or is not made, the sweep
  is refused with the same place: in the words of [A profile that reaches the
  center of a bend](#a-profile-that-reaches-the-center-of-a-bend), or with the
  second sentence above.

A sweep narrowed to a point without a twist is kept or refused in the same
way where the profile reaches past the center of a bend. Any sweep or pipe
whose solid comes out turned inside out is refused.

A solid loft along a center line is kept or refused so too: [Folds of lofts
along a center
line](#folds-of-lofts-along-a-center-line-and-of-sweeps-along-a-helix).

A design saved with such a sweep or loft opens with its body and the warning
on the feature, or with the refusal there and the bodies before it as they
were. A sweep whose copies stay clear of the
bends' centers and of each other is built as before.

Code: `geometry/src/bend_reach.cpp` (`keep_folded`, `fold_refusal`),
`geometry/src/varied_folds.cpp` (`fold_in_bend`, `crossings_between`),
`lofted_sweep` and `curved_taper_sweep` in `geometry/src/path_sweep.cpp`.
Tests: `geometry.sweep_varied_folds`, `geometry.sweep_profile_on_bend_axis`
and `cli.sweep_profile_on_bend_axis_reported` (a reported design under
`MITCAD_MITCAD_REPORTED`).

#### Sweeps in a frame of their own that pass through themselves

Along guide surfaces, with the frame `frenet`, `auxiliary` or `binormal`, with
a fixed `binormal`, and along a path in no plane with other curves than lines
and arcs, the profile's copies are looked at as the kernel places them along
the path. Where the profile reaches past the center of a bend of the path the
sweep passes through itself, and it is

- built in pieces joined into one solid, with the note `the swept profile
  passes through itself along the path; it was built in pieces joined into
  one solid`, where the frame keeps the profile's angle to the plane of the
  path or the profile is a circle about the path: the same solid as without
  the frame, [built in the same
  way](#a-profile-that-passes-through-itself);
- built in one piece elsewhere, and where the pieces do not make one solid: it
  is kept with a warning where that is a sound solid and refused where it is
  not ([the words](#varied-sweeps-that-pass-through-themselves)). A profile
  that leans to the path (as about a constant binormal that is not square to
  it, or along an auxiliary curve by the fraction of its length) can fold
  sooner than it reaches the center; the warning or the refusal is then `the
  sweep passes through itself along its path and could not be built in pieces
  there`.

A sweep with such a frame to a point as a profile is kept or refused likewise,
its profile narrowed as it is there. A profile that stays clear of the bends'
centers is swept as before. A design saved with such a sweep opens with its body
and the warning, or with the refusal on the Sweep and the bodies before it as
they were. A pipe is built and warns of the bend itself, as a Flex item does
where its route bends too tightly.

Code: `geometry/src/framed_copies.cpp` (`framed_profile`, where the copies
lie), `fold_in_bend` in `geometry/src/varied_folds.cpp`, and
`swept_in_its_frame` and `in_one_piece_folded` in
`geometry/src/pipe_folds.cpp` (`UnfoldedSweep::fold` is what the caller tells).
Test: `geometry.sweep_framed_folds`.

#### Folds of lofts along a center line and of sweeps along a helix

A solid loft along a center line (not parallel), without a frame or with the
frame `frenet`, `auxiliary` or `constant_binormal`, whose section reaches past
the center of a bend of the center line passes through itself, which the check
of the finished solid does not always tell. It is looked for at the sections
square to the center line and, on copies of the outline as the kernel blends
and places them, between the sections, so also in a bend with the sections on
the straight legs beside it.

- **Built, with a warning**, where the kernel's check takes the solid as valid
  and its volume is positive: `the loft passes through itself: a section
  reaches 25 mm towards the center of a bend of the path with radius 20 mm`,
  its place the center line there. Sections that lean can run backwards
  before they reach the center; the warning is then `the loft passes through
  itself along its center line`. The fold can be a sliver at an end cap, and
  saved designs are drawn on such lofts, so they open with the bodies they had.
- **Refused** where the solid is not made, is invalid or is turned inside out:
  `the loft could not be built: a section reaches 25 mm towards the center of a
  bend of the path with radius 20 mm`, or for sections that lean the words of
  the warning, with the same place. The kernel's check is what tells the two
  apart: it takes a circle that grows past the center round one arc as valid,
  and calls bars that cross each other beside a bend invalid.

Two circles start at the same place round the center line, wherever their
sketches start them, and stay as wide between them as they are. Other outlines
that start at places turned against each other round the center line narrow a
little between them, as the kernel blends them; the reach told is that of the
blended section. A loft whose sections stay clear of the
centers is built as before, without a warning. Copies that lie in no plane (a
blend of sections that lean differently) are not judged.

Along a path that is one helix the profile moves as a screw about the helix's
axis. Where it runs backwards depends on how it lies:

- in a plane through the axis, from the axis on: one that reaches past the axis
  passes through itself, one that only touches it is swept;
- square to the path, from the center of the helix's bend on, farther than the
  axis (for a radius r and a rise of 2 pi c a turn at (r^2 + c^2) / r from the
  path): one that reaches past the axis and not that far is swept, without a
  word, one that reaches farther passes through itself;
- level, square to the axis, nowhere: a twisted column is swept however wide
  its profile is.

One that passes through itself is kept with a warning where it is a sound solid,
and refused where it is not
([the words](#varied-sweeps-that-pass-through-themselves)): with the reach and
the radius past the center of the helix's bend, and as `the sweep passes through
itself along its path and could not be built in pieces there` short of it.

A design saved with a sweep or a loft that is refused opens with the refusal on
the feature; the bodies before it are as they were.

Code: `fold_between_sections` in `geometry/src/framed_copies.cpp`,
`along_centerline` and `along_bends` in `geometry/src/loft.cpp`;
`swept_resolving_folds` and `passes_through_itself` in
`geometry/src/pipe_folds.cpp`. Tests: `geometry.framed_loft_folds`, and
`geometry.default_frame_folds` and `geometry.sweep_varied_folds` without a
frame; `core.joint_delete_keeps_body_reported` (a reported design under
`MITCAD_MITCAD_REPORTED`).

#### Folds of a sweep whose profile leans to the path

A profile whose plane is not square to the path keeps its angle to it. In a
bend it turns about the bend's axis, and its points go on through its plane
only up to the foot of the perpendicular from that axis to the plane; past the
foot they run backwards. A profile that leans in the plane of the bend reaches
the foot before the center of the bend: leaning by an angle a round an arc of
radius R, the foot lies R cos a along the profile, which is R cos^2 a towards
the center. A sweep whose profile reaches past the foot (by more than 1e-6 mm)
passes through itself, which the check of the finished solid does not tell. It
is not built in pieces, as a square profile past the center is: at the ends of
the bend the pieces would end in knife edges. In one piece it is kept with a
warning where it is a sound solid, and refused where it is not, its place the
path in the bend ([the words](#varied-sweeps-that-pass-through-themselves)):

- short of the center `the sweep passes through itself along its path and could
  not be built in pieces there`, warning and refusal alike;
- past the center with the reach and the bend's radius.

This holds in the default frame along arcs and along any curve in one plane, and
for a profile narrowed to a point; in the other frames the [profile's
copies](#sweeps-in-a-frame-of-their-own-that-pass-through-themselves) tell it. A
profile that stays short of the foot is swept as before.

Code: `Unfolder::past_foot` and `Unfolder::find_bends` in
`geometry/src/pipe_folds.cpp`, `tipped_sweep` in `geometry/src/path_sweep.cpp`.
Test: `geometry.default_frame_folds`.

#### Surface sweeps of curves that fold

A surface sweep of a closed chain of curves with a guide rail, guide surfaces, a
twist, a taper or an end scale takes the walls of the solid sweep of the area
the chain bounds. Where that solid passes through itself in one piece the
feature has the same warning or refusal, with the path's curve named.

The walls of an open chain are looked at too, with a guide rail, a twist, a
taper or an end scale, and with none of these options:

- where the curves reach past the center of a bend of the path, the surface is
  kept and the feature warns in the solid sweep's words (`the sweep passes
  through itself: the profile reaches 60 mm towards the center of a bend of the
  path with radius 35.6 mm, at a curve of Sketch2`). Where its walls are not a
  sound sheet it is refused in the words of [A profile that reaches the center
  of a bend](#a-profile-that-reaches-the-center-of-a-bend): a straight line
  swept without a twist along such a bend;
- where walls swept with one of these options pass through each other away from
  the bends, as along a path that crosses itself, the feature warns `the sweep
  passes through itself along its path and could not be built in pieces there`.
  An open chain bounds no area, so its walls between the copies are compared,
  not the copies.

Not looked at: an open chain with guide surfaces, a fixed binormal or the
parallel orientation, and one swept with no option along a lone helix.

Code: `swept_walls` and `open_walls` in `geometry/src/path_sweep.cpp`,
`sweep_sheet` in `geometry/src/surface_sweeps.cpp`, `WallTriangles` and
`fold_of_curves` in `geometry/src/varied_folds.cpp`. Tests:
`geometry.sweep_tight_bends`, `geometry.framed_loft_folds`,
`surface_sweep_options_6975_tests` (mock kernel).

## Loft sections matched at their corners

A `loft` without `rails`, `matching` or a `centerline` finds for itself
which points of its closed sections meet. The kernel's matching sends rays
from each section's centre, which cannot work for a thin curved strip: its
centre lies beside it. MitCad matches the sections at their corners instead
where the centre of one of them lies outside it, or where the kernel's
matching fails (`geometry/src/loft_corners.cpp`, `pair_at_corners`):

- A corner is a vertex where the section turns by more than one degree.
  The section with the fewest corners has every one of them matched; each
  other section as many of its own, in order round it, those that lie
  nearest and turn alike once the section is laid on its neighbour (plane
  on plane, centre on centre, each by its own length round). The sketches'
  axes, and how a rim is divided where it runs on smoothly, do not matter.
- A section with more corners keeps them: the others are cut as far along,
  so the loft has one more side there. Between corners the sections are
  related by arc length, so that the sides beside a cut which every section
  runs through smoothly are tangent along it.
- Sections of as many edges each, with their corners at the same places
  round them, loft edge for edge, of their own edges.
- It applies to solids and surfaces, sections of curves, end conditions,
  `ruled` and `closed`. Everything else is matched as before.

Where the kernel's matching fails and a section has no corner to match, the
loft is refused: `the first profile and the second profile could not be
matched with each other; add matching points to say which places on them
meet, or choose profiles of a more similar shape` (`section` for a surface).

Tests: `geometry.loft_strips` (three strips on tilted planes with sketch
axes of their own, in both orders: as many edges each, a split rim, an end
of two segments, `keep`, surface, ruled, curves, the refusal),
`cli.loft_strips` (preview, commit and recompute).

## Form: an edge or loop slid

`form.slide` moves an edge of a Form's cage, or a chain or loop of edges
that meet, towards the next edges without a change of the cage's
connectivity (Edit Form's Slide Edge):

| Command | Fields | Result |
|---|---|---|
| `form.slide` | `form`, `edges` ([a, b], ids in the whole cage: one edge, or one chain or loop), `by` (-0.99 to 0.99: the part of the way to the next edge), `preview` | `moved`: the stored vertices that moved; undo step `Slide Edge in Form1` |

A positive `by` slides over the faces on the left of the first edge, going
from its a to its b and seen from outside; a negative one over the faces
on its right. The other edges take the first one's direction along the
chain. Each vertex of the edges goes the part `by` of the way along its
own edge of the cage that leads away on that side, so a loop on a curved
or uneven cage follows it, which no single move does. Every way is read
from the cage before the slide. Faces, ids, creases and corners stay.

On a symmetric cage the halves stay equal: a mirrored edge slides its
stored one, a loop through both halves slides as one, edges picked
together with their mirror images count once, and a vertex on the
symmetry plane slides along the plane only.

Refused in words, with nothing changed:

- `by` outside its range (`an edge slides at most 0.99 of the way to the
  next edge, so that no face collapses`);
- edges that branch or do not meet (`the picked edges do not meet: pick
  one edge, or one chain or loop of edges`);
- no face on that side, as at the end of an open cage;
- a vertex with no edge leading away on that side (the ring round a
  cylinder's cap) or with more than one (the outside of a corner);
- two picked edges that would slide into each other over one face, and an
  edge that would leave the symmetry plane or land on it.

```json
{"cmd": "form.slide", "form": "F1", "edges": [[9, 10], [10, 11]], "by": 0.25}
```

Code: `slide_edges` in `core/subdiv/src/slide.rs`, the command in
`core/model-api/src/form.rs`. Tests: `core/subdiv/src/slide.rs` (a loop on
an uneven cage both ways, one edge, each refusal, a symmetric cage) and
`a_loop_slides_as_one_step` in `core/model-tests/api/src/form_tests.rs`
(the preview equal to the edit, one undo step).

### Sweeps, pipes and helices of many turns

The kernel approximates each swept side in pieces along the path, 100 for
each of its curves unless it is asked for more. A helix needs up to four a
turn, and where the pieces run out the last one takes all the turns that are
left. So a path that makes more than some six turns along one curve gets 16
pieces a turn, for:

- a Helix, solid or `surface`, without a growth or flat ends, by its
  `revolutions`;
- a Sweep, solid or surface, and a Pipe along a Helix Curve, one with a
  growth too, or along any other curve that winds as often, by the turns the
  path's frame makes. (A sweep with a twist, a taper, an end scale or guide
  rails is lofted through copies of its profile instead.)

Where the sides of such a sweep still lie off the motion, the feature fails
instead of keeping the wrong shape: a helix whose sides lie more than
0.0001 mm off with `the helix is too long for this profile: use fewer
revolutions`, a sweep or pipe whose sides lie more than 0.001 mm off with
`the path has too many turns for this profile: shorten the path or give it
fewer turns`.

Code: `allow_turns` and `frame_turns` in `geometry/src/spine.cpp`. Test:
`geometry/tests/test_helix_many_turns.cpp` (`geometry.helix_many_turns`:
solid helices of 33.3 and 38.5 turns, a surface helix of 38.5, a sweep and a
pipe along a Helix Curve of 120, their corners at the end where the motion
puts them).

## Closed paths in older designs

A `sweep` round a whole closed path has one face to each segment of its
profile and curve of its path: round a circle or an ellipse `F5:side(c1)`.
Before MitCad 0.97 such a side could be two faces, `F5:side(c1)#0` and
`F5:side(c1)#1`, cut where the path crosses the profile's plane again, as a
rule half way round. That was so where the path closes at the profile and its
two ends lie on either side of the profile's plane by a rounding; a path that
closes on the plane itself had one face to a side then too. The solid is the
same.

`older_start` (optional, `true` or left out): such a side is two faces. A
design saved before 0.97 gets it on every solid sweep when it is opened, so
that later features find the faces and edges they name. It stays through edits
that leave it out, saves, copies and scripts; `false` in an `edit_feature`
takes it off, and what names one of the two faces may then find another part
of the side or nothing. It changes nothing on an open path, or with the
`parallel` orientation, twist, taper, an end scale, guide rails or guide
surfaces.

The design file lists these sweeps (`sweeps_with_older_start`, `["F5"]`; an
empty list when a design has solid sweeps and none is one). In a design
without the list that was saved last by 0.97 or later, or by a program that
writes no statistics (`mitcad-cli`), no sweep is one.

```json
{"type": "sweep", "profiles": [{"sketch": "F4", "region": "r{c1}"}],
 "path": {"sketch": "F3", "curves": ["c1"]}, "operation": "new_body",
 "older_start": true}
```

### Implementation of the older start

<!-- mcp: internal -->

`SweepDef::older_start` (`core/model/src/features/sweep.rs`, with
`settle_start`), set by `core/model/src/file/sweep_starts.rs`; the file lists
those sweeps at its top level. `SweepSpec` takes it to `older_range`
(`geometry/src/path_sweep.cpp`), which has the swept part start where it did
while `Spine::crossings` missed the crossing where a path closes. Tests:
`sweep_starts_7741_tests` (`core.model.features-sweep`),
`geometry.swept_ring_ball` and `cli.revolve_join_swept_ring_reported`.
