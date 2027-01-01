<!-- SPDX-License-Identifier: MIT -->
# The fillet build stopped by a cancel (5210)

mitcad#5210, a follow-up of mitcad#4965 (the slow rounding of
`cli.f3d_edit_reported`, `core/import/docs/f3d-performance.md`). Back to
the [port's README](../README.md). The defeaturing's own stop is
[3818](defeaturing-stopped-by-a-cancel-3818.md)'s.

## Overview

MitCad builds every fillet and chamfer in a progress range whose user
break is the operation's cancel request (`detail::build` in
geometry/src/util.hpp, `geometry::CancelSource`): the Fillet panel's
Cancel, the app's Stop, and an import item's time or a definition's share
of it (`TimeLimit`, mitcad#3614). OCCT's `BRepFilletAPI_MakeFillet::Build`
and `BRepFilletAPI_MakeChamfer::Build` took that range and ignored it:
`ChFi3d_Builder::Compute` asked no user break. A cancelled build ran on to
its end, and only then did MitCad throw it away. In a bundle check's run of
`cli.f3d_edit_reported` the last build of a rounding definition that gave
way (51 edges, failing after 18.8 s) went on some 16 s after its item had
been taken, beside the final bodies' comparison.

## 5210: the build asks its range

### 5210-chfi3d-fillet-build-stopped-by-a-user-break

- The walks. `BRepBlend_Walking` keeps, per thread, the progress scope
  whose user break stops the walks (`SetUserBreakScope`, `UserBreak`).
  Its walk asks before every section, as do the walks rolling on an edge
  (`BRepBlend_SurfRstLineBuilder`, `BRepBlend_RstRstLineBuilder`); asked
  to stop, a walk returns not done (`Perform`, `Continu`, `Complete`), as
  a walk that failed, and its stripe fails.
- The build. `ChFi3d_Builder::Compute` takes a range (by default none) and
  names its scope for the walks while it runs; a build without an
  indicator of its own, run inside another, keeps the outer one's. It asks
  before each stripe, after the stripes, before the corners, before each
  corner and before the reconstruction, and `PerformSetOfSurf` asks too, so
  that the retries of failed stripes end at once. Asked to stop, it returns
  not done and without a result. The range advances one step per stripe,
  one for the corners and one for the reconstruction (MitCad's import
  watchdog sees the progress, mitcad#82).
- The API. `BRepFilletAPI_MakeFillet::Build` and
  `BRepFilletAPI_MakeChamfer::Build` pass their range to `Compute`; a
  fillet stopped so tries nothing else (no rounding over slot mouths,
  [1210](fillet-corners.md#1210-brepfilletapi-rounding-over-slot-mouths-touching-the-top-along-a-crest)).
- DRAW: `mitcadblendbreak seconds result object rad1 ed1 ...` builds as
  `mitcadblend` in a range whose user break is asked for once the seconds
  have passed (never when negative) and prints the build's time, its
  questions for a user break, the longest time between two of them, the
  time after the last, and when the break was answered.

Without a user break nothing changes: the same steps run in the same
order. A build stopped in its stripes leaves its input as it was (its
sub-shapes and their tolerances).

Two stretches still asked nothing: a corner's ways of being made (in the
wavy plate below, 0.5 to 1 s each) and the reconstruction of the result (a
third of the twelve prisms' build below); a break there was answered when
they ended. [5237](#5237-chfi3d-fillet-corners-and-reconstruction-stopped-by-a-user-break)
makes them ask too.

## The lab case

`5210-fillet-build-stopped-by-a-user-break` (OCCT lab, cases/): twelve
prisms 10 high in one compound, each over a closed wavy B-spline outline
(radius 20, 40 lobes of 0.4), their 24 rims rounded with 0.5 in one build.
Unbroken: built in 4.0 to 4.6 s on the lab's nodes, 24,291 questions for a
user break, the longest time between two 0.12 s (an approximation of one
walked line and the storing of its surface), the reconstruction's 1.3 to
1.4 s after the last. With a break asked for 1 s in: answered at 1.087 s,
the build returned at 1.09 s, not done, without a result, the input
compound's tolerances, checkshape and sub-shapes as before. Before the
patch the same build ran to its end.

The shared case set (382 cases, 16.12.2026) against the chain without the
patch differs only in this case and in 3638-offset-arc-join-volume (its
edge order and default-precision volume vary from run to run). OCCT's
blend and chamfer groups (754 cases): nothing fixed, broken or changed.

A probe of a wavy plate (a sine of 0.5 over 200 mm extruded 20, its four
long edges rounded with 0.5): 2.9 s, the corners at the ends of the wavy
edges about 0.9 to 1.0 s each without a question.

## 5237: the corners and the reconstruction ask too

### 5237-chfi3d-fillet-corners-and-reconstruction-stopped-by-a-user-break

mitcad#5237. Where the two stretches spent their time (found in the lab
by questions marked with their place):

- The wavy plate's corners: not in a corner's surface intersections but in
  one of the ways the corner is tried before `PerformOneCorner`, the pivot
  about a crease (`PerformPivotAboutCreaseAtEnd`): its check whether the
  cut of the blend by the face at the end leaves that face
  (`ChFi3d_CutLeavesFace`) projects up to 900 points on the blend's
  surface, each a global projection on a long B-spline, 0.5 to 0.9 s per
  corner. The section of the whole solid it makes in other cases
  (`BRepAlgoAPI_Section`) asked nothing either.
- The twelve prisms' reconstruction: the rebuilding of the faces
  (`TopOpeBRepBuild`) took under 0.1 s; the coding of the regularities
  between the new faces (`SetRegul`, 48 contact edges, each checked for
  tangency and continuity along it) 0.7 to 1.0 s, then the same-parameter
  pass over the new faces some 0.1 s per face group.

What the patch does:

- `Message_ThreadUserBreak` (new in TKernel): the progress scope whose user
  break stops what an algorithm taking a range runs on its thread through
  others that take none (`SetScope`, `Scope`, `UserBreak`, the `Sentry`
  naming a scope while it lives), and `Indicator()`, a progress indicator
  asking that scope from any thread, for a range handed to an algorithm
  that takes one. With no scope named, `UserBreak` is false and nothing
  changes. 5210's `BRepBlend_Walking::SetUserBreakScope` and `UserBreak`
  are this scope, so that the toolkits below the fillets can ask it.
- `ChFi3d_Builder::Compute` names its scope with the `Sentry`. Stopped, it
  gives the input's vertices, edges and faces back the tolerances they had
  when it started (the data structure shares them; the corners and the
  reconstruction raise some) and clears its result.
- The corners: `PerformFilletOnVertex` asks between the ways a corner is
  tried (a break fails the corner, and `Compute` asks before the next one);
  `Extrema_GenExtPS::Perform` asks before it projects (not done, as a
  projection that found nothing, so that loops of projections end at
  once); `IntWalk_PWalking` and `IntWalk_IWalking` ask before every point
  of a walk (not done; the walk's existing exit for a line that does not
  arrive); the section of the solid in the crease pivot gets a range
  asking the scope.
- The reconstruction: `TopOpeBRepBuild_Builder::Perform` asks between its
  steps, `BuildEdges` between its curves and `BuildFaces` between its
  surfaces; `Compute` asks after the builder and after the merge of the
  solids, `SetRegul` (fillets and chamfers) between the regularities, and
  `Compute` between the new faces it makes same-parameter and after them.
- DRAW: `mitcadblendbreakat corners|reconstruction seconds result object
  rad1 ed1 ...`, `mitcadblendbreak` with the seconds counted from when the
  build's progress reaches its corners or its reconstruction (one step per
  contour, one for the corners, one for the reconstruction).

The lab case `5237-fillet-corners-and-reconstruction-stopped-by-a-user-break`
(OCCT lab, cases/): the wavy plate and the twelve prisms. Unbroken, both
built; the longest time between two questions 0.07 to 0.09 s for the plate
(0.6 to 0.9 s before) and 0.06 s for the prisms (1.07 s before, the
regularities). A break 0.25 s into the plate's corners (0.55 s in) was
answered 0.002 to 0.009 s later and the build returned 0.004 to 0.011 s
after the break; 0.5 s into the prisms' reconstruction (in `SetRegul`)
answered 0.002 to 0.005 s later; 0.02 s into it (in the rebuilding of the
faces) 0.011 s later; each time not done, without a result, the input's
tolerances, checkshape and sub-shapes as before. Before the patch the
command does not exist and the stretches ran to their ends.

The shared case set (383 cases, 16.12.2026) against the chain without the
patch differs only in this case and in 3638-offset-arc-join-volume (its
edge order and default-precision volume vary from run to run, as noted
under 5210). OCCT's blend and chamfer groups (754 cases): nothing fixed,
broken or changed, 670 the same, 37 failing both ways, 47 skipped.

## 5376: the rounding over slot mouths and the joins across notches ask too

### 5376-chfi3d-fillet-build-approximations-plates-projections-and-slot-mouth-retry-stopped-by-a-user-break

mitcad#5376. In a bundle check's `cli.f3d_edit_reported` (bundle-dev-1007,
with 5210 and 5237), one of the two rounding definitions of a 62-edge
fillet that gave way at their share still built 1.1 s after the item was
taken: its rounding of 51 edges in the body's order (the retry after the
listed order's build had failed at two corners) came back from the kernel
1.1 s after the cancel, without a mark of its own (the kernel's build was
cut short, `detail::build` threw `Cancelled` when it returned). The other
definition's same build, cancelled 0.9 s further into it, came back at
once. So the stretch lay inside that build, which asked nothing for at
least a second; the trace said no more, and the design's body is not in
the lab. What the lab showed, on the lip of port test 1210 (its rim
rounded with 2.5; the computation fails at the eight slot mouths in 0.1 s,
and the rounding over slot mouths, port patch 1210, takes 2 to 3 s more):

- The rounding over slot mouths ran after `Compute` had returned, in no
  scope: a break asked for there waited until the build's end.
- Inside it, its rounding of the body with the slabs cut out (a whole
  `Compute`) spent 0.3 s joining the blends across the slabs' notches
  (`ChFi3d_JoinAcrossNotches`, one of the passes after the stripes, before
  the corners) without a question: a break there was answered 0.4 to 0.6 s
  late (a sweep of breaks every 0.1 s over the build).

What the patch does:

- `BRepFilletAPI_MakeFillet::Build` names its range's scope as the
  thread's for the whole build (`Message_ThreadUserBreak::Sentry`);
  `Compute` gets the whole range, its progress as before.
  `BuildOverSlotMouths` asks before it starts, before each mouth and around
  the result's check, gives its booleans (the cut, the splits, the commons,
  the fuses) ranges asking the scope, and its inner rounding, built
  without a range, keeps the scope. Asked to stop, it builds nothing and
  the build is not done.
- `ChFi3d_JoinAcrossNotches` asks before each end and each candidate for
  its other end (the ends joined so far stay joined); `Compute` asks after
  the joins and after the tight corners' passes, before the rides.
- Also asking now, though no lab case shows them long:
  `AdvApprox_ApproxAFunction` before each piece of an approximation (the
  walked blends' surfaces, projected curves; not done, as an approximation
  that failed), the plate of a corner of four or more roundings
  (`PerformMoreThreeCorner`, GeomPlate solved in a range asking the scope;
  plates of six- and eight-sided apexes took 0.04 to 0.08 s whole), and
  `BRepAlgo_NormalProjection` before each face and each projected curve.
- `BuildOverSlotMouths` leaves the body as it was, whether it builds or
  not (mitcad#5493, see below). Its booleans run in their default,
  destructive mode and set the tolerances of their arguments' vertices and
  edges in place: on the body a whole construction raised 274 of the
  lip's tolerances, and one broken in its cut set 96 of them lower again.
  The bundle check's run of `geometry.port.5376` (bundle-dev-1018) found
  it: the tolerances, taken after the unbroken build, differed after each
  broken one. They now run on a copy of the body (below).

### mitcad#5493: a build that succeeds leaves the input as it was too

The first version of this patch put the body's tolerances back only when
the construction built nothing; a construction that built kept what its
booleans had set in the body (274 of the lip's tolerances raised), as its
result shared those sub-shapes. Running the booleans non-destructive
(`SetNonDestructive`) kept the input as it was, but the lab case
4679-rim-over-slot-mouths-on-a-rounded-lip then counted 155 faces instead
of 141. Why, in the OCCT lab: the result was the same. Both results have
155 faces, 371 edges and 218 vertices by location, the same volume and
area, and the fuse at the construction's end gave 155 faces in both
modes. DRAW's `nbshapes` counts shapes by their TShape, without their
location (`BRepTools_ShapeSet`), and the case's eight fins are one shape
at eight locations (DRAW's `copy` shares the shape). The destructive
booleans raised the tolerances of the fins' shared vertices and edges in
place, so the faces kept from the fins stayed one TShape at several
locations: 141 TShapes. A non-destructive boolean makes a vertex or edge
of its own for each located occurrence whose tolerance it raises, and so
a face of its own for each: 155 TShapes. (In lab runs with one boolean
non-destructive at a time, the common of the body and the slabs gave
155, the cut, the slabs' cut and the fuse 141; those runs started from a
body an earlier run had already changed, so they show which boolean
splits the sharing rather than exact counts of changed tolerances.)
Not the copied sub-shapes' tolerances and not a shared edge lost, but
the sharing of the fins' faces across their locations.

The patch now runs the construction's booleans, still destructive, on a
copy of the body (`CopyKeepingInstances`): each TShape copied once
(`EmptyCopy`, which keeps an edge's curves on curves and surfaces, a
vertex's point and a face's surface; a vertex's points on curves and
surfaces and a face's natural restriction copied by hand), used at every
location and in every orientation the body uses it, sharing only the
geometry with the body. OCCT's `BRepBuilderAPI_Copy` would not do: it
makes a TShape for each location, as the non-destructive booleans do.
The booleans build on the copy what they built on the body. The result
shares the copy's sub-shapes; the history gives each face, edge and
vertex of the body left as it was its copy as its image (`Modified`), so
the names a face had before stay with it. The tolerance keeper of the
first version is gone: nothing of the body is changed any more.

(The computation itself, where it succeeds, left the tolerances it raised in
the input until port patch [8253](opencascade-patch-tests.md#8253), W-253:
the result has copies of those shapes now, and an input whose tolerance goes
back gets its edges' curves back with it, here and where a build is stopped.
The construction's inner rounding works on this copy and goes on sharing.)

The lab case `5493-fillet-slot-mouths-unbroken-build-leaves-the-input-as-it-was`
(OCCT lab, cases/): lab case 4679's lip, its rim rounded with 2.5 by a
plain blend. Built and valid, 141 faces by TShape and 155 by location,
the same volume taken; every tolerance of the input (296 of its
vertices, edges and faces) as it was after the build (274 changed on the
chain without the patch), its sub-shapes and checkshape as before; the
history gives 51 of the input's 59 faces an image in the result (the
other 8 deleted) and every one of the result's 155 faces an origin in
the input, as on the chain without the patch. Lab case 4679 keeps its
141 faces, and lab case 5376 is as before (every break answered, the
input as it was).

The shared case set (414 cases, 18.12.2026) against the chain without
the patch differs in 5376's and this ticket's cases (as above), in
3638-offset-arc-join-volume (varying from run to run, as noted under
5210), in timings only in 4990-gusset-wall-foot-and-chamfer-rounding-against-the-file
and 5400-gear-both-side-faces-seconds, in
5449-run-on-piece-past-the-end-cut-before-its-singular-section (port
patch 5449 is not in this chain: its long approximation asks before
each of its pieces with this patch, 5842 questions against 126 without)
and in fillet-wall-run-on, whose reference log a stopped run had cut
short (the slot's results equal another chain's whole reference log).
OCCT's blend and chamfer groups (754 cases): nothing fixed, broken or
changed, 672 the same, 35 failing both ways, 47 skipped.

With no scope named, the code that asks for a break changes nothing.

The lab case `5376-fillet-slot-mouth-retry-and-notch-joins-stopped-by-a-user-break`
(OCCT lab, cases/): the lip. Unbroken: built, valid, in 2.4 s, the longest
time between two questions 0.025 s (0.43 s with the joins asking nothing).
Breaks asked for 0.05, 0.15, 0.25, 0.4, 0.7, 1.0, 1.4 and 1.8 s after the
computation's end (`mitcadblendbreakat reconstruction`): each answered
within 0.015 s and the build back within 0.005 s of the answer, not done,
no result, the input's tolerances, checkshape and sub-shapes as before
(every vertex's, edge's and face's tolerance compared with those before
the unbroken build, after it and after the breaks).
Before the patch the build asked 210 times in 2.6 s, nothing in its last
2.5 s (the whole construction over the mouths): no break asked for there
was answered, and each build ran to its end and was built.

The shared case set (400 cases, 17.12.2026) against the chain without the
patch differs only in this case, in 3638-offset-arc-join-volume (varying
from run to run, as noted under 5210) and in 5237's case, whose twelve
prisms' unbroken build now asks at least every 0.2 s (the longest time
between two questions 0.12 s; without the patch over 0.2 s in that run,
the walked lines' approximations asking nothing). OCCT's blend and chamfer
groups (754 cases): nothing fixed, broken or changed, 672 the same, 35
failing both ways, 47 skipped.

MitCad's side (geometry/src/dressup.cpp, `MITCAD_DRESSUP_TRIES`): a kernel
rounding stopped by a cancel marks when its build last asked for a user
break and was answered no, when it was first answered yes, where its
progress stood each time (which contour, its corners, its reconstruction
or after it) and when it came back, and a try left while the cancel was
asked for says so (`left by an exception (cancelled)`), so that the next
check's trace names the stretch if one is still long.

## Reports and tests

- Port test `geometry/tests/port/p5210-fillet-build-stopped-by-a-user-break.cpp`
  (ctest `geometry.port.5210`), OCCT alone: the lab case's twelve prisms,
  their rims rounded unbroken (built), then with a break asked for 0.5 s
  in: the build returns within 0.5 s of the break (times
  `MITCAD_TEST_TIME_SCALE`), not done, and the input as it was.
- MitCad: the two fillet builds that called `Build()` without the range
  (the node valleys' rounding in geometry/src/node_dressup.cpp, the groove
  end's in geometry/src/groove_end.cpp) now build through `detail::build`
  like the others.
- Port test `geometry/tests/port/p5237-fillet-corners-and-reconstruction-stopped-by-a-user-break.cpp`
  (`geometry.port.5237`), OCCT alone: the wavy plate rounded unbroken
  (built, the longest time between two questions within 0.3 s), then with
  a break asked for 0.25 s after its corners begin, and the twelve prisms
  with a break 0.5 s into their reconstruction (both found by the build's
  progress): each build returns within 0.3 s of the break (times
  `MITCAD_TEST_TIME_SCALE`), not done, and the input as it was (its faces,
  validity and the tolerances of its vertices, edges and faces).
- Port test `geometry/tests/port/p5376-fillet-slot-mouth-retry-and-notch-joins-stopped-by-a-user-break.cpp`
  (`geometry.port.5376`), OCCT alone: the lip of port test 1210, its rim
  rounded with 2.5 unbroken (built over the slot mouths, the longest time
  between two questions within 0.3 s), then with breaks asked for 0.05 and 0.7
  s after the computation's end (found by the build's progress), inside the
  rounding over slot mouths: each build returns within 0.3 s of the break
  (times `MITCAD_TEST_TIME_SCALE`), not done, and the input as it was (its
  faces, validity and every tolerance, compared
  with those before the unbroken build, after it and after each break).
  Since mitcad#5493 the unbroken build leaves every tolerance as it was
  too (compared right after it), and its history gives each of the
  input's faces that is not deleted an image in the result, and each face
  of the result an origin in the input.
