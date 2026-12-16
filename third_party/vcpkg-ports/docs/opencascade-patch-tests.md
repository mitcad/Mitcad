<!-- SPDX-License-Identifier: MIT -->
# The port patches' tests

The regression test of each OCCT port patch and the before/after proof of
it: one section per patch, headed by its number, holding the patch's
`Test:` paragraph. The patch's header describes the change itself (case,
cause, condition, origin) and points here. vcpkg hashes every file of the
port folder, so a test note or a proof sentence kept in a patch rebuilt
OCCT on every machine; this document lies outside the port, and a change
to it changes nothing there (mitcad#2133).

`tools/occt-port-proof.py` reads each section's `Test:` paragraph: the
ctests it names (`geometry.port.0011`, or `(ctests geometry.a.b, c and d)`)
and the test functions (`test_...`) whose failure counts for the patch;
every `test_...` word in the paragraph is such a function, so a paragraph
names other patches' tests by their cases, not by their functions. A
sentence "The test needs the later patch NNNN too" (or "the later patches
NNNN and MMMM") makes the chain mode carry those patches in both states
(mitcad#2310). Each named function must run alone: a suite part registers
it with `guarded("<name>", ...)` (check.hpp), an executable of its own
selects it by name (test_only.hpp), and no other label of the part may
contain a named label.
`--update-tests` rewrites the paragraph's sentence on the proof from the
tool's last run; that run's table is
[opencascade-before-after.md](opencascade-before-after.md).
A patch whose proof has not run yet says so with the sentence "The
before/after proof (`tools/occt-port-proof.py <number>`) is still to run."
in its Test paragraph or in a paragraph after it (the lab's results):
`--unproven` takes such a section, and `--update-tests` replaces that
sentence with the proof's result where the Test paragraph has no proof
sentence of its own (mitcad#4321).

A new patch gets a section here, in number order: the heading
`## <number>`, a line linking the patch, and one paragraph starting with
`Test:` that names the test (or `Test: none, because ...`). Its header does
not repeat it; it has the paragraph pointing here that the other headers
have instead.

The paragraphs below were moved from the patch headers unchanged on
2026-11-20 (mitcad#2133), as they stood after the proof runs of mitcad#2121;
the in-chain results of mitcad#2121's later runs (53 more patches shown
failing without their patch at its place, and the `Test: none` paragraphs
of 0012 and 1664) were written into them afterwards.

## 0001

[0001-cmake-keep-build-use-vcpkg-explicit.patch](../opencascade/0001-cmake-keep-build-use-vcpkg-explicit.patch)

Test: none, because this is one of vcpkg's own build changes of the port
(patches 0001 to 0005 come from vcpkg's opencascade port, otherwise
unchanged): it changes only which third-party libraries OCCT's build takes
from vcpkg, not what OCCT computes, so no geometry test can fail without
it; the port's build is its check (mitcad#1986).

## 0002

[0002-cmake-load-exported-package-dependencies.patch](../opencascade/0002-cmake-load-exported-package-dependencies.patch)

Test: none, because this is one of vcpkg's own build changes of the port
(patches 0001 to 0005 come from vcpkg's opencascade port, otherwise
unchanged): it changes only how OCCT's build finds its third-party
packages, not what OCCT computes, so no geometry test can fail without it;
the port's build is its check (mitcad#1986).

## 0003

[0003-image-remove-freeimage-msvc-autolink.patch](../opencascade/0003-image-remove-freeimage-msvc-autolink.patch)

Test: none, because this is one of vcpkg's own build changes of the port
(patches 0001 to 0005 come from vcpkg's opencascade port, otherwise
unchanged): it changes only which library MSVC links OCCT's image code
with, not what OCCT computes, so no geometry test can fail without it; the
port's build is its check (mitcad#1986).

## 0004

[0004-cmake-add-additional-path-extraction-for-OpenCASCADE.patch](../opencascade/0004-cmake-add-additional-path-extraction-for-OpenCASCADE.patch)

Test: none, because this is one of vcpkg's own build changes of the port
(patches 0001 to 0005 come from vcpkg's opencascade port, otherwise
unchanged): it changes only where OCCT's installed CMake package finds its
install prefix, not what OCCT computes, so no geometry test can fail
without it; the port's build is its check (mitcad#1986).

## 0005

[0005-drop-bin-letter.patch](../opencascade/0005-drop-bin-letter.patch)

Test: none, because this is one of vcpkg's own build changes of the port
(patches 0001 to 0005 come from vcpkg's opencascade port, otherwise
unchanged): it changes only how OCCT's libraries are named and where their
debug files go, not what OCCT computes, so no geometry test can fail
without it; the port's build is its check (mitcad#1986).

## 0006

[0006-shapeupgrade-unifysamedomain-seam-search-by-vertex.patch](../opencascade/0006-shapeupgrade-unifysamedomain-seam-search-by-vertex.patch)

Test: none, because the patch changes only the time the merge takes: the
removed edges are looked up by vertex and tried in the same order as
before, so every result is stock OCCT's and no result can fail without it,
and its gain shows only on bodies of hundreds of pieces across a seam
(mitcad#1986).

## 0007

[0007-brepcheck-analyzer-no-search-in-face.patch](../opencascade/0007-brepcheck-analyzer-no-search-in-face.patch)

Test: geometry/tests/port/p0007-checker-no-search-in-face.cpp (ctest
geometry.port.0007), test_small_face_is_valid and
test_face_of_forty_thousand_edges_within_eight_seconds: a face of one wire
of 40 000 edges is valid and checked without geometric controls within 8 s
(tens of seconds with the search). It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 0008

[0008-brepcheck-wire-seam-edges-once-per-face.patch](../opencascade/0008-brepcheck-wire-seam-edges-once-per-face.patch)

Test: geometry/tests/port/p0008-wire-closure-many-holes.cpp (ctest
geometry.port.0008): a plate of 2 025 round holes and a cylinder's side
with 96 holes (its seam found once) are valid, a wire of the holed side's
bottom circle alone is still not closed, and a plate of 3 600 holes of 24
edges each (86 404 edges) is checked within 10 s with topological checks
only (BRepCheck_Analyzer with its geometric controls off; going through all
edges of the face for each wire is quadratic).

## 0009

[0009-bopalgo-face-face-adaptors-once-per-face.patch](../opencascade/0009-bopalgo-face-face-adaptors-once-per-face.patch)

Test: none, because the patch changes only the time the booleans take:
each pair's context gets a shallow copy of the adaptor it built for itself
before, so every intersection is stock OCCT's and no result can fail
without it; the booleans of geometry.suite.boolean run through it
(mitcad#1986).

## 0010

[0010-brepblend-surfrst-line-on-both-restrictions.patch](../opencascade/0010-brepblend-surfrst-line-on-both-restrictions.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_concave_rounding_rolls_on_a_strips_far_edge,
test_rounding_beside_a_round_corner_ends_inside_its_faces,
test_rounding_rolls_beside_a_round_corner,
test_rounding_rolls_on_a_bevel_edge_round_the_corners,
test_roundings_on_a_low_step and test_roundings_over_several_narrow_faces:
roundings whose ball rolls on an edge of a face (a restriction) beside
other faces; without the patch they fail or come out wrong. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py). (The
rib's top edge rounded wider than its top, named before, succeeds without
the patch.)

## 0011

[0011-chfi3d-fillet-edge-overflow.patch](../opencascade/0011-chfi3d-fillet-edge-overflow.patch)

Test: geometry/tests/test_fillet_overflow.cpp (the roundings over a narrow
face of mitcad#121); geometry/tests/port/p0011-edge-overflow-start.cpp
(ctest geometry.port.0011): a block with a step 2 high whose top edge and
foot are each rounded with 3 (the contact leaves the step's face along the
whole edge: built, valid, the step's face consumed), with 1.9 (inside the
face, as stock), and a bar 2 x 2 whose edge is rounded with 5, wider than
both its faces (no ball touches a face: fails, as stock).

## 0012

[0012-chfi3d-closed-stripe-end-on-vertex.patch](../opencascade/0012-chfi3d-closed-stripe-end-on-vertex.patch)

Test: none, because no small body was found that reaches the branch at
the port's tip (mitcad#2121). It needs a closed stripe whose first common
point on a side is a vertex while the walk ends its last one, at the
same point one period on, without that vertex. The case it was written for, the foot of a round
step rounded higher than the step, the ball rolling on the closed top rim
(geometry/tests/test_fillet_overflow.cpp,
test_closed_roundings_roll_on_a_rim), starts on the rim's vertex, where
the seams of the step's side and of the foot meet, and builds without the
patch at the tip (shown 2026-11-20 by tools/occt-port-proof.py): the end
there is taken for the vertex too, or the start is not, since later
patches handle a closed rolling stripe starting on a seam vertex (0152)
and make a closed stripe's end the vertex where its contact runs along a
face's edge (0321). A rim whose vertex lies off the spine's start puts
neither end on a vertex. A search run on 2026-11-21 (OCCT at the tip,
ChFi3d_Builder_0.cxx with and without the patch) found none either: 504
bodies, the foot of a step 0.5 or 1 high and 5, 8.5 or 20 in radius on a
plate rounded with 0.6 to 1.2, the step a cylinder whose seam stood at 0
to 180 degrees, or a prism of a circle of two or three arcs whose
vertices lay 0.5 to 3.14 radians apart, all build valid with and without
the patch.

## 0013

[0013-chfi3d-overflow-across-faces-and-overlapping-roundings.patch](../opencascade/0013-chfi3d-overflow-across-faces-and-overlapping-roundings.patch)

Test: geometry/tests/port/p0013-overflow-across-faces.cpp (ctest
geometry.port.0013): a block bevelled 2 along its top front edge, both
bevel edges rounded with 5 (each fits on the bevel, the two overlap on it):
one rounding tangent to the top and the front, the bevel gone (without the
overlapping stripes computed again: not built); bevelled 1 the same; a
block's corner cut off by two strips narrower than the rounding (the second
0.75 wide or a sliver of 0.001), the first strip's top edge or the edge
between the strips rounded with 5 over both: the block's corner rounded.
The boundary: the bevel 4 wide rounded with 1, two blends as stock.

## 0014

[0014-chfi3d-contact-along-face-edge.patch](../opencascade/0014-chfi3d-contact-along-face-edge.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_contacts_along_the_far_edge_of_a_face: a step 3 high whose foot and
top edge are rounded or chamfered with 3 (its side exactly as wide as the
contact distance), and a boss's front edges ending at its corners. It
fails without the patch at its place in the chain: OCCT with the patches
before it, without and with this one (shown 2026-11-20 by
tools/occt-port-proof.py --in-chain, with the declarations of 0030, 0031,
0170, 0180, 0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the
MitCad code uses).

Benchmark cases (mitcad#2273): geometry/tests/test_fillet_bench_cases.cpp,
fillet/l-block-inside-consumed and chamfer/l-block-inside-consumed: an
L-block's inside edge rounded with 7 or chamfered with 7, the blend's
contacts on the far edges of both its faces, which it consumes; checked
against the exact volume and area with OCCT's dressup alone and with
MitCad's (any known failure named there with why). Not a proof of
this patch: their failure without it is not shown.

## 0015

[0015-brepblend-surfrst-smaller-step-on-failed-reframing.patch](../opencascade/0015-brepblend-surfrst-smaller-step-on-failed-reframing.patch)

Test:
geometry/tests/port/p0015-rolling-walk-halves-a-step-off-the-far-branch.cpp
(ctest geometry.port.0015), test_rounding_rolls_round_a_wide_steps_rim: a
round step 0.5 high and 100 in radius on a plate, its foot rounded with
0.6, the ball rolling on the step's top rim all round: built, valid, the
exact volume, the step's side gone. The walk's steps of 4.5 to 9 degrees
start the solver, from the previous section, nearer the ball on the far
side of the rim (its centre 99.41 from the axis against 100.59), whose
plate contact under the step cannot be reframed. The second rounding of
geometry/tests/test_fillet_overflow.cpp's
test_second_rounding_rolls_on_the_first_ones_contact_line rolls inside
its rim, where such a start drifts towards the right ball, and so never
came here. test_rounding_rolls_round_a_narrow_steps_rim, the boundary: the
step 8.5 in radius, whose steps start by the right ball. It fails without
the patch at its place in the chain: OCCT with the patches before it,
without and with this one (shown 2026-11-20 by tools/occt-port-proof.py
--in-chain, with the declarations of 0030, 0031, 0170, 0180, 0260, 0320,
0330, 0531, 1662, 1701 carried, which add API the MitCad code uses).

## 0016

[0016-chfi3d-rounding-rolls-on-anothers-contact-line.patch](../opencascade/0016-chfi3d-rounding-rolls-on-anothers-contact-line.patch)

Test: geometry/tests/test_fillet_roof_slab.cpp (geometry.fillet_roof_slab);
geometry/tests/port/p0016-ride-on-overlap.cpp (ctest geometry.port.0016): a
plate 1 thick whose two top rims are rounded with 0.8, convex (the balls
cannot make one rounding over the top): built, valid, the top consumed;
the same with the slot's floor rims, concave; and a plate 2 thick (0.8
fits: two roundings as stock).

## 0017

[0017-chfi3d-contact-along-face-edge-ends-at-vertices.patch](../opencascade/0017-chfi3d-contact-along-face-edge-ends-at-vertices.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_corner_rounding_beside_a_rounded_top_edge_is_cut_by_the_top: a
corner's rounding whose contact runs along an edge of the face it rolls
on, ending at that edge's vertices. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py, reverted together with 0050, which
changes the same lines). (The boss chamfered as high as its front, named
before, succeeds without the patch.)

## 0018

[0018-chfi3d-corner-where-the-end-face-is-split-in-one-plane.patch](../opencascade/0018-chfi3d-corner-where-the-end-face-is-split-in-one-plane.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_corner_where_the_end_face_is_split_in_one_plane: It fails without the
patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0019

[0019-chfi3d-undone-moresurfdata-corner-fails.patch](../opencascade/0019-chfi3d-undone-moresurfdata-corner-fails.patch)

Test: none, because no synthetic body reaches the case (mitcad#1986). Its
corner needs a stripe whose last two surface data both meet the face at the
end, one with a side reduced to a point where its contact leaves its face
near the spine's end. With a probe at each of PerformMoreSurfdata's early
returns, none returned without its corner in the geometry tests, in OCCT's
blend and chamfer DRAW groups, or in 170 sizes of the pipe and rod cut by
an inclined end plane (test_fillet_overflow's body, which reaches
PerformMoreSurfdata: slopes 0.2 to 1.5, rounding radii 2 to 4, the rod's
split from 3 to 9, close to the plane too): each built its corner. The case
is verified on the stored model only.

## 0020

[0020-chfi3d-crash-fixes.patch](../opencascade/0020-chfi3d-crash-fixes.patch)

Test: geometry/tests/port/p0020-crash-fixes.cpp (ctest geometry.port.0020),
for two of the three faults. The corner curve parallel to the seam: a
chamfer and a rounding of 2 of the arc where a lug's top meets its bore's
wall, the lug ending or starting on the bore's seam (the prolongation of
the lug's end on the wall runs along the seam; the extrema in
PerformOneCorner's split of the prolongation are parallel): valid, the
blend's section turned through the lug's sweep within 1e-6; a segmentation
fault without the patch. A lug away from the seam, the boundary case,
builds the same with and without it. PerformMoreSurfdata's neighbour face:
the pipe and rod cut by an inclined end plane (test_fillet_overflow's
body), the junction rounded with 3 after another contour: after the other
junction (the first stripe's surface data at that index another blend's),
valid, the two adding what each adds alone, invalid without the patch;
after a box's edge in the same compound (the first stripe with one surface
data), valid, the junction's section between the end planes and the box
edge's loss within 1e-9, a segmentation fault without the patch. Each was
shown with TKFillet built without the patch, and without its
PerformMoreSurfdata change alone.

## 0021

[0021-chfi3d-corner-of-contour-closed-at-sharp-vertex.patch](../opencascade/0021-chfi3d-corner-of-contour-closed-at-sharp-vertex.patch)

Test: geometry/tests/test_fillet_kernel.cpp (ctest
geometry.suite.fillet_kernel), test_contour_closed_at_a_sharp_corner: It
fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py,
reverted together with 0503, which changes the same lines).

## 0022

[0022-chfi3d-round-edges-asked-for-near-tangent.patch](../opencascade/0022-chfi3d-round-edges-asked-for-near-tangent.patch)

Test: geometry/tests/test_fillet_kernel.cpp (ctest
geometry.suite.fillet_kernel), test_ridge_between_faces_at_a_small_angle:
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py,
reverted together with 0860, which changes the same lines).

Benchmark case (mitcad#2273): geometry/tests/test_fillet_bench_cases.cpp,
fillet/nearly-flat-ridge: a ridge between faces meeting at 179 degrees
rounded with 180; checked against the exact volume, area and volume
removed with OCCT's fillet alone and with MitCad's (any known failure named
there with why). Not a proof of this patch: its failure without it
is not shown.

## 0023

[0023-chfi3d-meeting-point-of-periodic-contact-lines.patch](../opencascade/0023-chfi3d-meeting-point-of-periodic-contact-lines.patch)

Test:
geometry/tests/port/p0023-meeting-point-of-periodic-contact-lines.cpp
(ctest geometry.port.0023), test_roundings_meet_near_a_shallow_corner: a
plate's outline turning by 10 degrees from a line into an arc of radius
40, both top edges rounded with 2, the arc's edge added first and then
the line's: valid, no self-interference (BOPAlgo_ArgumentAnalyzer), the
two roundings' volume, and the line's rounding running on up to the near
crossing (points it removes 4 to 10 back from the vertex are outside the
result; met at the far crossing, 13.7 back, the arc's torus runs on there
and leaves them inside). The arc's stripe first puts its periodic trace
first, the crossings sorted along it with the near one first, so the far
one, nearer the trace's end 47 degrees past the vertex, replaced it.
test_roundings_meet_at_the_only_crossing, the boundary: the plate only 10
long, the line's contact ending before the far crossing, the same checks.
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0024

[0024-chfi3d-order-of-periodic-kpart-surfaces.patch](../opencascade/0024-chfi3d-order-of-periodic-kpart-surfaces.patch)

Test: geometry/tests/test_fillet_ends.cpp (ctest
geometry.suite.fillet_ends), test_closed_rounding_across_slots: fail
without the patch and pass with it (run against the port before and after
it, mitcad#1986).

## 0025

[0025-chfi3d-end-cut-by-faces-around-a-cylinder-corner.patch](../opencascade/0025-chfi3d-end-cut-by-faces-around-a-cylinder-corner.patch)

Test: geometry/tests/test_fillet_ends.cpp (ctest
geometry.suite.fillet_ends), test_rounding_ending_in_a_cylinder_corner:
It fails without the patch at its place in the chain: OCCT with the
patches before it, without and with this one (shown 2026-11-20 by
tools/occt-port-proof.py --in-chain, with the declarations of 0030, 0031,
0170, 0180, 0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the
MitCad code uses).

## 0026

[0026-chfi3d-onsame-end-cut-by-several-faces.patch](../opencascade/0026-chfi3d-onsame-end-cut-by-several-faces.patch)

Test: geometry/tests/test_fillet_ends.cpp (ctest
geometry.suite.fillet_ends),
test_rounding_ending_where_its_face_turns_into_a_wall,
test_rounding_ending_where_its_second_face_turns_into_a_wall: fail without
the patch and pass with it (run against the port before and after it,
mitcad#1986).

## 0030

[0030-standard-failed-allocation-throws.patch](../opencascade/0030-standard-failed-allocation-throws.patch)

Test: geometry/tests/test_allocation.cpp (ctest
geometry.suite.allocation), test_collection_allocation_throws,
test_caught_failure_is_out_of_memory: It fails without the patch: the test
does not build without it (shown 2026-11-20 by tools/occt-port-proof.py,
reverted together with 0031, which changes the same lines).

## 0031

[0031-osd-threadpool-failed-allocations-to-launching-thread.patch](../opencascade/0031-osd-threadpool-failed-allocations-to-launching-thread.patch)

Test: geometry/tests/test_allocation.cpp (ctest
geometry.suite.allocation), test_failures_are_counted_per_thread: It fails
without the patch: the test does not build without it (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0032

[0032-ncollection-containers-intact-when-allocation-fails.patch](../opencascade/0032-ncollection-containers-intact-when-allocation-fails.patch)

Test: geometry/tests/test_allocation.cpp (ctest
geometry.suite.allocation), test_collections_intact_after_failure: It
fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0033

[0033-brepcheck-edge-curve-adaptor-per-context.patch](../opencascade/0033-brepcheck-edge-curve-adaptor-per-context.patch)

Test: geometry/tests/port/p0033-edge-checked-in-its-faces-at-once.cpp
(ctest geometry.port.0033). An edge, a planar cubic B-spline of 23 spans,
kept as the edge of five extrusions of it; in each of 2000 rounds a new
BRepCheck_Edge in the parallel mode checks it in the first face, then in
the four others on four threads at once, each evaluating the edge at 21
parameters in 21 spans, so that every evaluation rebuilds the adaptor's
cache. test_edge_of_many_spans_checked_in_its_faces_at_once: every
context is BRepCheck_NoError (without the patch the threads rebuild the
one cache under each other and a context is InvalidCurveOnSurface);
test_edge_of_many_spans_checked_one_face_after_another (the sequential
mode) and test_edge_of_one_span_checked_in_its_faces_at_once (a cache
built once and only read) are the boundary cases, valid with and without
the patch. The old witness, geometry/tests/test_sweeps.cpp
(geometry.suite.sweeps.1, test_helices_on_cylinders), meets the race in
some runs only. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0034

[0034-osd-signal-handler-recursive-mutex.patch](../opencascade/0034-osd-signal-handler-recursive-mutex.patch)

Test: none that the before/after proof can run, because every line the
patch changes lies in OSD_signal.cxx's Windows branch (SIGWntHandler,
CallHandler and the handlers' setup under `#ifdef _WIN32`), which OCCT
compiles on Windows only; the proof tool builds and runs on Linux
(mitcad#2310). On Linux and macOS OCCT's signal handling is the POSIX
branch, which has no THE_SIGNAL_MUTEX, so no test there can fail without
the patch: geometry/tests/port/p0034-raised-signal-reaches-occts-exception.cpp
(ctest geometry.port.0034) passes with and without it there, at the tip and
at its place in the chain (shown 2026-11-20 by tools/occt-port-proof.py and
its --in-chain mode). The ctest is the patch's test on Windows, where the
port's build runs it (the Windows ctests of the release build):
test_raised_segv_is_the_operations_error and
test_raised_sigill_is_the_operations_error, a signal SIGWntHandler hands
to CallHandler (the nested lock) raised inside an operation is the
operation's error, not std::system_error;
test_raised_sigfpe_is_the_operations_error, the boundary case (raise
passes _FPE_EXPLICITGEN, which SIGWntHandler handles under its one lock),
holds with and without the patch;
test_raised_segv_on_another_thread_after_one_was_handled, the mutex is
free again after a handled signal: a new thread installs the handlers and
its signal is its operation's error within 30 s.

## 0050

[0050-chfi3d-kpart-end-runs-into-end-face.patch](../opencascade/0050-chfi3d-kpart-end-runs-into-end-face.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_runs_into_the_faces_at_its_ends: It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py).

## 0051

[0051-chfi3d-rolling-on-across-surfdatas.patch](../opencascade/0051-chfi3d-rolling-on-across-surfdatas.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_rolls_on_a_bevel_edge_round_the_corners: It fails without
the patch at its place in the chain: OCCT with the patches before it,
without and with this one (shown 2026-11-20 by tools/occt-port-proof.py
--in-chain, with the declarations of 0170, 0180, 0260, 0320, 0330, 0531,
1662, 1701 carried, which add API the MitCad code uses).

## 0052

[0052-chfi3d-rolling-start-beside-tangent-face.patch](../opencascade/0052-chfi3d-rolling-start-beside-tangent-face.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_rolls_beside_a_round_corner: It fails without the patch at
its place in the chain: OCCT with the patches before it, without and with
this one (shown 2026-11-20 by tools/occt-port-proof.py --in-chain, with
the declarations of 0170, 0180, 0260, 0320, 0330, 0531, 1662, 1701
carried, which add API the MitCad code uses).

## 0053

[0053-chfi3d-corner-after-overflow-onto-face-beyond.patch](../opencascade/0053-chfi3d-corner-after-overflow-onto-face-beyond.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_rolls_beside_a_round_corner,
test_rounding_beside_a_round_corner_ends_inside_its_faces: It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-20 by
tools/occt-port-proof.py --in-chain, with the declarations of 0170, 0180,
0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the MitCad code
uses).

## 0054

[0054-chfi3d-contact-along-a-part-of-a-face-edge.patch](../opencascade/0054-chfi3d-contact-along-a-part-of-a-face-edge.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_contact_runs_along_a_part_of_the_walls_top_edge: It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-20 by tools/occt-port-proof.py
--in-chain, with the declarations of 0170, 0180, 0260, 0320, 0330, 0531,
1662, 1701 carried, which add API the MitCad code uses).

## 0055

[0055-chfi3d-kpart-blend-cut-by-face-beyond.patch](../opencascade/0055-chfi3d-kpart-blend-cut-by-face-beyond.patch)

Test: geometry/tests/port/p0055-kpart-blend-cut-by-face-beyond.cpp (ctest
geometry.port.0055): a block's top edge rounded with 3 past a round hole of
radius 2 through its side face whose top lies 1.5 under the edge (the
contact leaves the side across the hole's rim and comes back), and the same
hole through the top: built, valid, the blend cut by the hole's wall; the
hole 4 under the edge (no gap) as stock. The case is complete with 0057
(the gaps next to a closed spine's start, filled in order): the test fails
without 0055 and still with 0055 alone, and passes from 0057 on.

## 0056

[0056-chfi3d-corner-cutting-the-last-two-walked-pieces.patch](../opencascade/0056-chfi3d-corner-cutting-the-last-two-walked-pieces.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_between_rod_and_pipe_ends_at_an_inclined_top,
test_rounding_between_rod_and_pipe_ends_at_an_inclined_bottom: It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted
together with 0550, which changes the same lines).

## 0057

[0057-chfi3d-kpart-gaps-in-order-across-closed-lines.patch](../opencascade/0057-chfi3d-kpart-gaps-in-order-across-closed-lines.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rim_rounding_over_blind_holes_is_cut_by_them,
test_rim_rounding_over_notches_is_cut_by_them: It fails without the patch
at its place in the chain: OCCT with the patches before it, without and
with this one (shown 2026-11-20 by tools/occt-port-proof.py --in-chain,
with the declarations of 0170, 0180, 0260, 0320, 0330, 0531, 1662, 1701
carried, which add API the MitCad code uses).

## 0058

[0058-chfi3d-rounding-rolls-on-a-convex-far-edge.patch](../opencascade/0058-chfi3d-rounding-rolls-on-a-convex-far-edge.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow), test_rounding_rolls_on_a_bevels_far_edge,
test_concave_rounding_rolls_on_a_strips_far_edge: Its failure without the
patch is still to be shown: the patch does not revert at the port's tip
without the more than 40 later patches that change the same lines (tried
2026-11-20 by tools/occt-port-proof.py).

## 0059

[0059-chfi3d-kpart-blend-cut-by-the-face-at-the-end.patch](../opencascade/0059-chfi3d-kpart-blend-cut-by-the-face-at-the-end.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_at_a_groove_end_is_cut_by_the_top: It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-20 by tools/occt-port-proof.py
--in-chain, with the declarations of 0170, 0180, 0260, 0320, 0330, 0531,
1662, 1701 carried, which add API the MitCad code uses).

## 0060

[0060-shapefix-intersecting-edges-once-per-face.patch](../opencascade/0060-shapefix-intersecting-edges-once-per-face.patch)

Test: geometry/tests/test_shapefix.cpp (ctest geometry.suite.shapefix),
test_holes_repaired_as_before (the results stock OCCT 8.0.1 gave, on faces
of many holes) and test_apply_again_as_apply
(ShapeBuild_ReShape::ApplyAgain, which the patch adds: it does not build
without it). The repair's time has no bound yet. It fails without the
patch: the test does not build without it (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 1050, which changes the
same lines).

## 0070

[0070-chfi3d-kpart-cut-to-end-where-the-narrow-face-vanishes.patch](../opencascade/0070-chfi3d-kpart-cut-to-end-where-the-narrow-face-vanishes.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_at_a_groove_end_consumes_the_wall: It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-20 by tools/occt-port-proof.py
--in-chain, with the declarations of 0170, 0180, 0260, 0320, 0330, 0531,
1662, 1701 carried, which add API the MitCad code uses).

## 0071

[0071-chfi3d-kpart-cut-by-several-faces-beyond.patch](../opencascade/0071-chfi3d-kpart-cut-by-several-faces-beyond.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_over_a_slot_is_cut_by_its_faces: the rounding built, cut by
the slot's sides and top. The test needs the later patch 0073 too: its
face count, the pieces over the slot one face, is 0073's (at 0071's place
the rounding is built and its volume right with 0071, but it is in more
faces; without 0071 it is not built at all, mitcad#2696), so in the chain
the patch is shown with 0073 carried, or together with it where it builds
on its lines. Its failure without the patch is still to be shown: the
patch does not revert at the port's tip without the more than 40 later
patches that change the same lines (tried 2026-11-20 by
tools/occt-port-proof.py).

## 0072

[0072-chfi3d-kpart-cuts-on-closed-spines.patch](../opencascade/0072-chfi3d-kpart-cuts-on-closed-spines.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_chamfer_round_a_ring_past_the_side_is_cut_by_it;
geometry/tests/test_dressup.cpp (ctest geometry.suite.dressup),
test_dressups_of_circles_built_as_rings. The test needs the later patches
0073 and 0146 too: the ring chamfer's face count, its pieces one cone
across the closed spine's start, is theirs (at 0072's place the chamfer
is built, valid and its volume right with 0072, but it is in more faces;
without 0072 it is not built, mitcad#2696), so in the chain the patch is
shown with 0073 and 0146 carried. Its failure without the patch is still
to be shown: the patch does not revert at the port's tip without the more
than 40 later patches that change the same lines (tried 2026-11-20 by
tools/occt-port-proof.py).

## 0073

[0073-chfi3d-kpart-pieces-over-a-hole-are-one-face.patch](../opencascade/0073-chfi3d-kpart-pieces-over-a-hole-are-one-face.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow), test_rounding_over_a_hole_is_cut_by_it,
test_rim_rounding_past_a_side_is_cut_by_it,
test_rounding_over_a_slot_is_cut_by_its_faces: the blend's pieces over the
cut one face (the count of faces). It fails without the patch at its place
in the chain: OCCT with the patches before it, without and with this one
(shown 2026-11-20 by tools/occt-port-proof.py --in-chain, with the
declarations of 0170, 0180, 0260, 0320, 0330, 0531, 1662, 1701 carried,
which add API the MitCad code uses).

## 0074

[0074-chfi3d-walked-blend-cut-by-the-face-at-the-end.patch](../opencascade/0074-chfi3d-walked-blend-cut-by-the-face-at-the-end.patch)

Test: geometry/tests/port/p0074-walked-blend-cut-at-the-end.cpp (ctest
geometry.port.0074): an inside corner between a plate's side N and a
block's side whose top edge is rounded with 2 (made a surface of
revolution, so that the corner's blend is walked), the corner's arc rounded
with 3: N's contact leaves N across the top before the arc ends; built,
valid, the blend ending in a point on the top's edge, the fill exact
(without the patch: invalid). Nearby radii (3 and 2, 2 and 1.5) built so
too; the boundary: the plate rising above the top, no cut, as stock.

## 0075

[0075-blendfunc-constrad-rolling-ball-section.patch](../opencascade/0075-blendfunc-constrad-rolling-ball-section.patch)

Test: geometry/tests/test_fillet_rolling_ball.cpp (ctest
geometry.suite.fillet_rolling_ball),
test_rounding_rolling_on_a_rim_past_its_face_is_a_rolling_ball and
test_rounding_rolling_on_a_skew_edge_is_a_rolling_ball: every point of the
blend at the radius from the curve of the ball's centre (OCCT's sections
missed it by up to 0.014). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 1390, 1520, 1523, 1760,
which change the same lines). (The tilted rod and cone tests named before
succeed without the patch.)

## 0076

[0076-chfi3d-extension-rolls-on-the-faces-own-surface.patch](../opencascade/0076-chfi3d-extension-rolls-on-the-faces-own-surface.patch)

Test: none that fails without it, because no body was found whose result
the patch changes beyond the checks' tolerances: the synthetic test below,
written for it, passes without the patch at the port's tip (reverted
together with 0240) and at its place in the chain (shown 2026-11-20 by
tools/occt-port-proof.py and its --in-chain mode; mitcad#2121,
mitcad#2310). The patch changes where ChFi3d_BuildPlane continues the walk
past the spine's end on a cylinder, cone, sphere or torus: on the face's
own surface instead of the plane tangent to it at the crossing. The two
continuations differ by the gap between the sections where the pieces
meet, 0.03 in the header's case (a rounding of 3 round a chamfered bar,
with 0075's rolling ball), which made the face builder drop part of a
planar face. The sphere cap below was built so that the blend's cut on
the flat face is made of the extension's sections, whose centres on the
tangent plane would leave the circle the ball's centre runs on by up to
0.057; yet without the patch its result is valid and its cuts lie within
2e-4 of the ball's radius from that circle, as with it. Why the
extension's sections there come out on the circle without the patch was
not traced (it needs a run that logs which continuation the walk takes
there). The header's chamfered
bar was not rebuilt as a synthetic body (its dimensions are not recorded
beyond the radius), so the patch stays without a proof. The test stays as
the patch's case:
geometry/tests/port/p0076-extension-rolls-on-the-faces-own-surface.cpp
(ctest geometry.port.0076),
test_cut_of_the_extension_past_the_sphere_is_a_rolling_ball: a cap of a
sphere of radius 5 on a plate, cut by a flat face leaning over the plate,
its foot rounded with 2 (walked): at both ends the sphere contact leaves
the sphere across the cap's edge past the spine's end (at 5.8 degrees)
before the plate contact reaches the flat face (13.2), so the blend's cut
on the flat face is made of the extension's sections; valid with its
tolerances raised to the tests' 1e-6 (the cap's edge on the trimmed
sphere keeps 1e-7 for a curve 1.17e-7 off), and the
cuts and the blend lie within 2e-4 of the ball's radius from the circle
its centre runs on (on the tangent plane the extension's centre leaves
that circle by up to 0.057).
test_cut_before_the_sphere_edge_is_a_rolling_ball, the boundary: the flat
face leaning further, the plate contact reaching it first, the cut made
of sections on the sphere face. (The tests of
0075 to 0077 in geometry/tests/test_fillet_rolling_ball.cpp round closed
edges, whose blends have no ends and never come here.)

## 0077

[0077-chfi3d-walk-past-the-spine-ends-before-a-singular-section.patch](../opencascade/0077-chfi3d-walk-past-the-spine-ends-before-a-singular-section.patch)

Test: none that fails without it, because no test was found that the patch
decides (mitcad#2121, mitcad#2310). The tests written with 0075 to 0077,
geometry/tests/test_fillet_rolling_ball.cpp (ctest
geometry.suite.fillet_rolling_ball),
test_rounding_between_a_plate_and_a_tilted_rod_is_a_rolling_ball,
test_rounding_of_a_tilted_rods_top_is_a_rolling_ball and
test_rounding_between_a_plate_and_a_tilted_cone_is_a_rolling_ball, round
closed edges, whose blends have no spine ends, so the cut past an end
never applies to them; they pass without the patch at its place in the
chain (shown 2026-11-20 by tools/occt-port-proof.py --in-chain), and at
the port's tip, reverted together with the ten later patches that change
its lines, OCCT does not build. The header's case, a rounding round a cone and
a cylinder on one axis whose walk ran on 15 past the end on a circle of
radius 17 and failed with "Failed approximation", gives no dimensions
beyond those, and the chamfer of a reported design it names is a corpus
case, which a test here may not hold; neither was rebuilt as a synthetic
body. OCCT's DRAW case blend/complex B4, which the patch must leave
valid, is its boundary in the port's DRAW runs.

## 0090

[0090-chfi3d-double-interference-at-vertex-kind.patch](../opencascade/0090-chfi3d-double-interference-at-vertex-kind.patch)

Test: geometry/tests/test_chamfer_kernel.cpp (ctest
geometry.suite.chamfer_kernel),
test_chamfer_pieces_meeting_at_a_vertex_of_the_edge_they_reach: It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-20 by
tools/occt-port-proof.py --in-chain, with the declarations of 0170, 0180,
0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the MitCad code
uses).

## 0091

[0091-topopebrepbuild-point-uses-within-array.patch](../opencascade/0091-topopebrepbuild-point-uses-within-array.patch)

Test: geometry/tests/port/p0091-point-uses-counted-within-the-points.cpp
(ctest geometry.port.0091). With 0090 no body makes an index outside the
points, so the test builds the data structure itself: two points (one
used by an edge interference, one by none), an edge, a curve without
geometry and one interference of kind POINT with the index INT_MAX, then
calls BuildEdges. test_curve_support_outside_the_points,
test_edge_geometry_outside_the_points and
test_edge_support_outside_the_points, one per patched increment: it
returns without an error, keeps the used point and removes the other
(without the patch the increment reaches 8 GB past the array, a
segmentation fault that run_operation turns into an error);
test_curve_geometry_outside_the_points (the increment OCCT checked) and
test_all_indices_within_the_points are the boundary cases. The old
witness, geometry/tests/test_chamfer_kernel.cpp
(geometry.suite.chamfer_kernel,
test_chamfer_pieces_meeting_at_a_vertex_of_the_edge_they_reach), passes
without this patch as 0090 removed the bad index. It fails without the
patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0100

[0100-brepoffset-faces-vanishing-within-the-offset.patch](../opencascade/0100-brepoffset-faces-vanishing-within-the-offset.patch)

Test: geometry/tests/test_shell_vanishing.cpp (geometry.suite part of
mitcad#172); geometry/tests/port/p0100-offset-vanishing-face.cpp (ctest
geometry.port.0100): a block with its bottom front edge chamfered 0.5
shelled inwards from its open top by 1 (the strip vanishes: valid, the
cavity that of the plain block, its neighbours' offsets meeting) and by 0.2
(the strip stays, as stock), with the intersection and arc joins; the same
with a vertical edge chamfered, and the closed offset inwards; a slab
whose top face is a C0 B-spline ridge (not flat: the offset replaces a flat
one with its plane), refused before the vanishing faces are
sought (BRepOffset_C0Geometry), as stock.

## 0110

[0110-shapeupgrade-unifysamedomain-chain-not-concatenated.patch](../opencascade/0110-shapeupgrade-unifysamedomain-chain-not-concatenated.patch)

Test: geometry/tests/port/p0110-unify-chain-not-concatenated.cpp (ctest
geometry.port.0110): a shell of two coplanar squares sharing an edge, the
first one's bottom two B-spline pieces in line 2e-6 apart at a vertex of
tolerance 1.5e-6 (the curves do not join): the unification merges the
faces and the collinear sides and keeps the pieces as their edges, valid
(stock: it throws); with the vertex's tolerance 1e-5, the pieces merged
into one edge.

## 0120

[0120-brepcheck-face-wire-boxes-of-conics-past-their-range.patch](../opencascade/0120-brepcheck-face-wire-boxes-of-conics-past-their-range.patch)

Test: geometry/tests/port/p0120-wire-boxes-of-arcs-past-their-range.cpp
(ctest geometry.port.0120),
test_arc_holes_past_their_range_classified_as_fast_as_exact_ones: the
bound, 900 holes of arcs ending 4e-15 past 2*PI classified within six times
the time of the same holes ending at 2*PI (a ratio of about 1; about 25
without the patch, 5.1 s against 0.21 s). The statuses:
geometry/tests/test_large_bodies.cpp (ctest geometry.suite.large_bodies),
test_wires_of_arcs_past_their_range_are_classified (the same without the
patch).

## 0121

[0121-brepcheck-shell-orientation-edges-listed-once-per-face.patch](../opencascade/0121-brepcheck-shell-orientation-edges-listed-once-per-face.patch)

Test: geometry/tests/port/p0121-shell-orientation-many-edges.cpp (ctest
geometry.port.0121): the orientation of a plate with 81 holes is right and
a reversed face is still found, as below the threshold; a plate of 19 881
holes is checked within 2 s (the search of each face, quadratic, about 7 s).

## 0130

[0130-chfi3d-rounding-vanishing-at-a-tangent-end.patch](../opencascade/0130-chfi3d-rounding-vanishing-at-a-tangent-end.patch)

Test: geometry/tests/port/p0130-vanishing-end-tolerance.cpp (ctest
geometry.port.0130): a block cut to a vault of radius 10 springing
tangentially from its walls (rounded with 2 at the corners), the vault's
end rounded with 1: the rounding vanishes at the springing, removing 4.86
(without the patch: 5.12, the walk's end left short of the vertex); the
vault 10.00001 and 10.0001 (0.0014 and 0.0045 rad off tangency): the same,
within 1e-4, every tolerance within the hundredth of the radius (without
the patch 10.0001 is invalid). The boundary: 10.001 (0.014 rad), a corner
of its own, as before.

## 0140

[0140-chfi3d-contact-along-a-closed-face-edge.patch](../opencascade/0140-chfi3d-contact-along-a-closed-face-edge.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_chamfer_as_wide_as_a_step_ring and
test_chamfer_as_wide_as_a_lug_in_a_bore: the step ring's inner rim
chamfered by the ring's width (a whole circle with the counterbore's seam
at its vertex, two arcs with the seam there or turned away) and a lug's
top arc in a bore chamfered by the top's width, its ends away from the
bore's seam: built, valid, the exact volume, the ring (the lug's top)
gone; the cases as the patch came with them (mitcad#2310: the cases added
later, the turned whole circle, the fillets, the lug's ends on the seam
and the p-curves' fit, need 0144 and 0147 and are their tests). It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, with the declarations of 0170, 0180,
0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the MitCad code
uses).

## 0141

[0141-chfi3d-onsame-end-second-contact-beyond-the-edge.patch](../opencascade/0141-chfi3d-onsame-end-second-contact-beyond-the-edge.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_chamfer_of_a_rib_cut_by_its_sides:
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py,
reverted together with 0282, which changes the same lines).

## 0142

[0142-chfi3d-kpart-cut-by-faces-beyond-that-grow.patch](../opencascade/0142-chfi3d-kpart-cut-by-faces-beyond-that-grow.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow),
test_chamfer_of_a_boss_beyond_a_plate_corner: a boss's foot under a
plate's rounded corner chamfered past the plate's outline, the boss as
long as the chamfer or longer with its seam away from the gap, and as
long as the chamfer with its seam in the gap: built, valid, the exact
volume; the cases as the patch came with them (mitcad#2310: the longer
boss with its seam in the gap, the p-curves' fit and the cone as one face
need 0145 and 0146 and are their test; the post beyond a square plate,
named here before, came with 0480 and 0481 and is theirs). It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, with the declarations of 0170, 0180,
0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the MitCad code
uses).

## 0143

[0143-chfi3d-chamfer-corner-beyond-the-common-face.patch](../opencascade/0143-chfi3d-chamfer-corner-beyond-the-common-face.patch)

Test: geometry/tests/port/p0143-chamfer-corner-beyond-the-common-face.cpp
(ctest geometry.port.0143): a second geometry to test_chamfer_overflow.cpp's
hexagon, a square prism under a disc, the edges where its walls meet the
disc's underside chamfered 2, wider than the underside near the corners:
built, valid, exact volume, each corner cut by the disc's cylinder where
the chamfers' intersection meets it, with the cylinder's seam away from the
corners and on a corner's diagonal; chamfers of 0.8, whose contacts cross
on the underside, as stock.

## 0144

[0144-chfi3d-closed-contact-split-at-the-edges-vertex.patch](../opencascade/0144-chfi3d-closed-contact-split-at-the-edges-vertex.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_step_ring_rim_blends_past_the_seam
(the step ring's cases in every form, as since 0144 to 0147; renamed by
mitcad#2310, which gave 0140's own cases a function of their own, its
cases as in the run below): It fails without the patch at its place in the chain: OCCT
with the patches before it, without and with this one (shown 2026-11-20 by
tools/occt-port-proof.py --in-chain, with the declarations of 0170, 0180,
0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the MitCad code
uses).


## 0145

[0145-chfi3d-kpart-pieces-in-their-faces-periods.patch](../opencascade/0145-chfi3d-kpart-pieces-in-their-faces-periods.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow),
test_boss_foot_chamfer_across_its_seam (the boss's cases as they are since
0145 and 0146; renamed by mitcad#2310, which gave 0142's own cases a
function of their own, its cases as in the run below): It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py, reverted together with
0481, 0581, 0650, which change the same lines).

## 0146

[0146-chfi3d-kpart-pieces-one-face-round-a-closed-spine.patch](../opencascade/0146-chfi3d-kpart-pieces-one-face-round-a-closed-spine.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow),
test_boss_foot_chamfer_across_its_seam (the boss's cases as they are since
0145 and 0146; renamed by mitcad#2310, which gave 0142's own cases a
function of their own, its cases as in the run below): It fails without the patch
at its place in the chain: OCCT with the patches before it, without and
with this one (shown 2026-11-20 by tools/occt-port-proof.py --in-chain,
with the declarations of 0170, 0180, 0260, 0320, 0330, 0531, 1662, 1701
carried, which add API the MitCad code uses).


## 0147

[0147-chfi3d-onsame-end-prolonged-along-a-seam.patch](../opencascade/0147-chfi3d-onsame-end-prolonged-along-a-seam.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_lug_in_a_bore_blends_on_its_seam
(the lug's cases in every form, as since this patch; renamed by
mitcad#2310, which gave 0140's own case a function of its own, its cases
as in the run below):
It fails without the patch at its place in the chain: OCCT with the
patches before it, without and with this one (shown 2026-11-20 by
tools/occt-port-proof.py --in-chain, with the declarations of 0170, 0180,
0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the MitCad code
uses).


## 0148

[0148-chfi3d-chamfer-as-wide-as-a-ledge-along-a-line-and-an-arc.patch](../opencascade/0148-chfi3d-chamfer-as-wide-as-a-ledge-along-a-line-and-an-arc.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow),
test_chamfer_as_wide_as_a_ledge_along_a_line_and_an_arc: It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted together
with 0321, 0322, 0440, 1560, which change the same lines).

## 0149

[0149-chfi3d-end-snapped-onto-a-closed-edges-vertex-on-a-periodic-face.patch](../opencascade/0149-chfi3d-end-snapped-onto-a-closed-edges-vertex-on-a-periodic-face.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_chamfer_as_long_as_a_boss: It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted
together with 1110, 1560, 1730, which change the same lines).

## 0150

[0150-chfi3d-onsame-corner-beside-a-split-face.patch](../opencascade/0150-chfi3d-onsame-corner-beside-a-split-face.patch)

Test: geometry/tests/test_fillet_results.cpp (ctest
geometry.suite.fillet_results), test_slot_end_beside_a_split_side: It
fails without the patch at its place in the chain: OCCT with the patches
before it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, with the declarations of 0170, 0180,
0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the MitCad code
uses).

## 0151

[0151-chfi3d-corner-on-an-end-face-split-in-one-plane.patch](../opencascade/0151-chfi3d-corner-on-an-end-face-split-in-one-plane.patch)

Test: geometry/tests/test_fillet_results.cpp (ctest
geometry.suite.fillet_results), test_rounding_ends_on_a_pads_split_foot:
It fails without the patch at its place in the chain: OCCT with the
patches before it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, with the declarations of 0170, 0180,
0260, 0320, 0330, 0531, 1662, 1701 carried, which add API the MitCad code
uses).

## 0152

[0152-chfi3d-closed-rolling-start-on-a-seam-vertex.patch](../opencascade/0152-chfi3d-closed-rolling-start-on-a-seam-vertex.patch)

Test: geometry/tests/test_fillet_results.cpp (ctest
geometry.suite.fillet_results),
test_closed_rounding_rolling_from_a_seam_vertex: It fails without the
patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted together
with 0173, 1230, 1370, 1430, 1580, which change the same lines).

## 0153

[0153-chfi3d-roundings-meeting-on-one-contact-line.patch](../opencascade/0153-chfi3d-roundings-meeting-on-one-contact-line.patch)

Test: geometry/tests/test_fillet_results.cpp (ctest
geometry.suite.fillet_results), test_plate_edges_rounded_to_a_full_round;
geometry/tests/test_fillet_occt_cases.cpp (ctest
geometry.fillet_occt_cases),
test_box_top_full_round_with_rounded_vertical_edges. It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-23 by tools/occt-port-proof.py
--in-chain, with the declarations of 0170, 0180, 0260, 0320, 0330, 0531,
1662, 1701 carried, which add API the MitCad code uses).

Benchmark cases (mitcad#2273): geometry/tests/test_fillet_bench_cases.cpp,
fillet/slab-half-round, fillet/hole-waist, fillet/boss-s-curve and
chamfer/block-ridge: two roundings or chamfers whose contact lines on the
face between their edges are one line, the face vanishing (a block's top
rounded to a half cylinder or chamfered to a ridge, a hole's two rims
rounded to its waist, a boss's rim and root rounded into an S); checked
against the exact volume and area with OCCT's dressup alone and with
MitCad's (any known failure named there with why). Not a proof of
this patch: their failure without it is not shown.

## 0160

[0160-chfi3d-walked-blend-over-a-rounded-rim.patch](../opencascade/0160-chfi3d-walked-blend-over-a-rounded-rim.patch)

Test: geometry/tests/port/p0160-walked-blend-over-a-rounded-rim.cpp (ctest
geometry.port.0160): a block's edge rounded with 3 past a hole whose rim is
rounded with 0.5, and past a wider hole whose rim is rounded with 1, the
contact on the top crossing the hole's mouth: built, valid, the rim cutting
the blend (the body less the ball's corner region); a hole whose mouth
stays behind the contact, as stock.

## 0170

[0170-brepblend-surfrst-rolling-ball-and-pivot.patch](../opencascade/0170-brepblend-surfrst-rolling-ball-and-pivot.patch)

Test: geometry/tests/test_fillet_rolling_ball.cpp (ctest
geometry.suite.fillet_rolling_ball),
test_rounding_rolling_on_a_skew_edge_is_a_rolling_ball: the ball touching
the near side and rolling on the far top edge, skew to the rounded edge.
The test needs the later patch 0171 too: the ball's turn about the far
edge's end is 0171's (at 0170's place the rounding misses the ball by
0.0088 there with 0170 too, and at 0171's place the test passes, mitcad#2696),
so in the chain the patch is shown with 0171 carried, or together with it
where it builds on its lines. Its failure without the patch is still to be
shown: the patch does not revert at the port's tip without the more than
40 later patches that change the same lines (tried 2026-11-20 by
tools/occt-port-proof.py).

The rim case of the same file,
test_rounding_rolling_on_a_rim_past_its_face_is_a_rolling_ball, rolls the
ball on a rim with 0170 as well, but its rounding is valid only once 0172
cuts it at the lens's tips (at 0170's and 0171's places it is invalid and
misses the ball by 0.012, mitcad#2696); 0172's own test is
geometry.port.0172, so the rim case is not named for 0170.

## 0171

[0171-chfi3d-rolling-ball-turns-about-a-vertex.patch](../opencascade/0171-chfi3d-rolling-ball-turns-about-a-vertex.patch)

Test: geometry/tests/test_fillet_rolling_ball.cpp (ctest
geometry.suite.fillet_rolling_ball),
test_rounding_rolling_on_a_skew_edge_is_a_rolling_ball: the ball's turn
about the edge's end. Its failure without the patch is still to be shown:
the patch does not revert at the port's tip without the more than 40 later
patches that change the same lines (tried 2026-11-20 by
tools/occt-port-proof.py).

The concave turn case of the same file,
test_rounding_rolling_on_an_edge_into_a_concave_turn, ends in the same
turn, but before it the ball meets the next edge ahead of the vertex,
which is 0390's (at 0171's place the rounding misses the ball by 0.0026
there, mitcad#2696): it is 0390's test, shown at 0390's place, and not
named for 0171.

## 0172

[0172-chfi3d-rolled-blend-cut-by-the-face-at-the-end.patch](../opencascade/0172-chfi3d-rolled-blend-cut-by-the-face-at-the-end.patch)

Test: geometry/tests/port/p0172-rolled-blend-cut-at-the-end.cpp (ctest
geometry.port.0172): a round pocket cut into a post off its axis, its floor
a lens between the pocket's wall and the post's rim narrower than the
radius, the floor's edge at the wall rounded with 2.5 and 2 (the ball
touching the wall and rolling on the rim): built, valid, the lens consumed,
the blend cut by the post's side at each tip; a pocket within the post,
its floor wide enough for the ball all round, as stock.

## 0173

[0173-chfi3d-stripe-computed-again-with-occt-inverse-where-rolling-walk-fails.patch](../opencascade/0173-chfi3d-stripe-computed-again-with-occt-inverse-where-rolling-walk-fails.patch)

Test: geometry/tests/port/p0173-occt-inverse-second-solver.cpp (ctest
geometry.port.0173): a sheet of a plate 10 x 20 with a round hole of radius
3 whose rim comes within 3e-5, 2.5e-5 (size 1) or 1.5e-5 (size 0.5) of the
plate's edge, a conical wall of polynomial B-splines on the rim and a side
wall hanging from that edge; the rim's near half rounded with 0.5: the
ball rolls on the plate's edge with the side wall and back; built, valid,
the area as at wider gaps (without the patch: not built). The boundary:
gaps of 5e-5 and 1e-4, built with the rolling equations alone.

## 0180

[0180-chfi3d-chains-stop-where-the-edges-turn.patch](../opencascade/0180-chfi3d-chains-stop-where-the-edges-turn.patch)

Test: geometry/tests/test_fillet_chains.cpp (ctest
geometry.suite.fillet_chains), test_contour_stops_at_a_drafted_crease,
test_selected_edges_past_a_turn_stay_one_contour,
test_mitcad_fillet_stops_at_a_drafted_crease. They use the option the
patch adds and do not build without it. Its failure without the patch is
still to be shown: the patch does not revert at the port's tip without the
more than 40 later patches that change the same lines (tried 2026-11-20 by
tools/occt-port-proof.py).

The closed chain case, test_contour_round_a_closed_chain_stops_where_it_turns
in geometry/tests/test_fillet_chain_loops.cpp, uses the option too, but
its contour ends only with 0840 (at 0180's place it does not end within
the test's 30 s, mitcad#2696): it is 0840's test, shown at 0840's place,
and not named for 0180.

## 0190

[0190-chfi3d-consumed-face-round-a-closed-stripe.patch](../opencascade/0190-chfi3d-consumed-face-round-a-closed-stripe.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_closed_rounding_consumes_an_earlier_rounding_over_a_rounded_rim: It
fails without the patch at its place in the chain: OCCT with the patches
before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 0260, 0320,
0330, 0531, 1662, 1701 carried, which add API the MitCad code uses).

## 0200

[0200-chfi3d-walked-blend-about-a-standing-contact.patch](../opencascade/0200-chfi3d-walked-blend-about-a-standing-contact.patch)

Test: geometry/tests/test_fillet_results.cpp (ctest
geometry.suite.fillet_results),
test_top_rounded_past_a_corner_of_the_balls_radius,
test_closed_top_rounded_past_four_corners,
test_pocket_floor_rounded_past_its_corners: It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py).

## 0210

[0210-chfi3d-mitred-ends-at-a-short-sharp-edge.patch](../opencascade/0210-chfi3d-mitred-ends-at-a-short-sharp-edge.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners), test_two_roundings_mitred_at_a_short_edge:
It fails without the patch at its place in the chain: OCCT with the
patches before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 0260, 0320,
0330, 0531, 1662, 1701 carried, which add API the MitCad code uses).


## 0211

[0211-chfi3d-end-cut-by-a-periodic-face-across-its-seam.patch](../opencascade/0211-chfi3d-end-cut-by-a-periodic-face-across-its-seam.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners),
test_rounding_cut_by_a_cylinder_across_its_seam;
geometry/tests/test_fillet_occt_cases.cpp (ctest
geometry.fillet_occt_cases),
test_axis_edge_rounded_up_to_the_pole_of_a_partial_revolve. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0220

[0220-shapeupgrade-unifysamedomain-seams-half-a-period-apart.patch](../opencascade/0220-shapeupgrade-unifysamedomain-seams-half-a-period-apart.patch)

Test: geometry/tests/port/p0220-coaxial-cylinders-seams-half-a-turn-apart.cpp
(ctest geometry.port.0220): test_seams_half_a_turn_apart_merge fuses a
cylinder of radius 10 with its seam at +x and a cylinder or revolved ring
of the same radius on it with its seam at -x (made upwards or downwards,
revolved about +z or -z, either argument first: sixteen cases) and merges
the result with ShapeUpgrade_UnifySameDomain: each one valid solid of the
bodies' volume with one face on the cylinder of radius 10;
test_seams_together_merge does the same with both seams at +x (no half
circle between them; merged with and without the patch). It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py). The join in
geometry/tests/test_boolean.cpp
(test_join_merges_coaxial_cylinders_whatever_their_seams) passes without
it.

## 0230

[0230-chfi3d-contact-in-the-adjacent-face-period.patch](../opencascade/0230-chfi3d-contact-in-the-adjacent-face-period.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_chamfer_of_a_flange_under_teeth:
a flange's top circle chamfered past the strip between the circle and the
teeth, its contact running on into the teeth's faces and round the root
roundings' cylinders; without the patch the result is invalid. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py). (The lug
in a bore with its seam turned, named before, succeeds without the patch.)

## 0240

[0240-chfi3d-extension-on-the-faces-own-surface-away-from-its-seam.patch](../opencascade/0240-chfi3d-extension-on-the-faces-own-surface-away-from-its-seam.patch)

Test: geometry/tests/test_fillet_results.cpp (ctest
geometry.suite.fillet_results), test_extension_rolling_on_past_a_seam: It
fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0241

[0241-chfi3d-roundings-meeting-across-a-notch.patch](../opencascade/0241-chfi3d-roundings-meeting-across-a-notch.patch)

Test: geometry/tests/port/p0241-roundings-meeting-across-a-notch.cpp (ctest
geometry.port.0241): the rim of a half-round bay of radius 10 in a plate (a
concave wall) broken at its deepest point by a notch 0.1 deep and 0.34
wide, both arcs rounded with 0.3: built, valid, one torus face across the
notch, the volume of the whole rim rounded and the notch cut after; a
notch 1 deep as stock (two torus faces, the same volume). The disc's
convex rim: test_fillet_results.cpp.

## 0250

[0250-chfi3d-walk-on-along-a-face-of-the-spine.patch](../opencascade/0250-chfi3d-walk-on-along-a-face-of-the-spine.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_rounding_round_a_chamfered_box_walks_on_along_its_rounded_corners,
test_top_rounding_larger_than_the_rounded_corners_walks_round_them: It
fails without the patch at its place in the chain: OCCT with the patches
before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with 0260, 0270, 0271, 0320 and the
declarations of 0330, 0531, 1662, 1701 carried, which add API the MitCad
code uses).

## 0260

[0260-chfi3d-fillet-carried-across-a-notch-in-its-rim.patch](../opencascade/0260-chfi3d-fillet-carried-across-a-notch-in-its-rim.patch)

Test: geometry/tests/port/p0260-contour-carried-across-a-notch.cpp (ctest
geometry.port.0260): a D of radius 20 whose rim is broken by a tapered
notch 0.25 deep and 0.57 wide, one arc given and rounded with 0.5: one
contour carried, built, valid, the volume of both arcs given and of the
whole rim rounded with the notch cut after; a notch 2 wide (wider than the
ball): nothing carried, one contour.

## 0270

[0270-chfi3d-roundings-meeting-on-one-contact-line-of-a-face-going-on.patch](../opencascade/0270-chfi3d-roundings-meeting-on-one-contact-line-of-a-face-going-on.patch)

Test: geometry/tests/test_fillet_results.cpp (ctest
geometry.suite.fillet_results),
test_rib_rounded_to_a_full_round_out_of_a_plate,
test_rib_rounded_to_a_full_round_out_of_a_ring,
test_slot_rounded_to_a_full_round_into_a_floor;
geometry/tests/test_fillet_occt_cases.cpp (ctest
geometry.fillet_occt_cases),
test_box_top_full_round_with_rounded_vertical_edges. The suite part of
test_fillet_results.cpp runs each test alone with MITCAD_TEST_ONLY since
mitcad#2310 (its tests were not guarded before, so a run alone ran them
all, and at the patch's place 0271's test failed). It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-23 by tools/occt-port-proof.py
--in-chain, with the declarations of 0320, 0330, 0531, 1662, 1701 carried,
which add API the MitCad code uses).

## 0271

[0271-chfi3d-roundings-cut-by-each-other-where-their-contacts-cross.patch](../opencascade/0271-chfi3d-roundings-cut-by-each-other-where-their-contacts-cross.patch)

Test: geometry/tests/port/p0271-roundings-cut-where-contacts-cross.cpp
(ctest geometry.port.0271): a block 20 x 12 x 10 whose long sides are
concave arcs of radius 20, the top 5.8 wide in the middle, both top edges
rounded with 4 (and 5 wide, rounded with 4 and 3): built, valid, the top in
two pieces, the body that of each edge rounded alone, the two in common
(without the patch: not built). The boundary: rounded with 2.8, the
contacts apart, the top one face, as stock.

## 0280

[0280-chfi3d-onsame-end-where-the-face-at-the-end-turns-tangentially.patch](../opencascade/0280-chfi3d-onsame-end-where-the-face-at-the-end-turns-tangentially.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners),
test_rounding_ending_where_the_top_turns_into_a_rim: It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-21 by tools/occt-port-proof.py
--in-chain, with the declarations of 0320, 0330, 0531, 1662, 1701 carried,
which add API the MitCad code uses).

## 0281

[0281-chfi3d-walk-round-the-vertex-past-a-short-edge.patch](../opencascade/0281-chfi3d-walk-round-the-vertex-past-a-short-edge.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners),
test_walk_round_the_corner_past_a_short_edge: It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py, reverted together with
0290, 0720, 1580, 1581, which change the same lines).

## 0282

[0282-chfi3d-end-cut-past-the-bounds-of-the-faces-at-the-end.patch](../opencascade/0282-chfi3d-end-cut-past-the-bounds-of-the-faces-at-the-end.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners),
test_rounding_cut_by_faces_past_their_bounds: It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py).

## 0283

[0283-chfi3d-standing-end-piece-one-face-with-the-one-before.patch](../opencascade/0283-chfi3d-standing-end-piece-one-face-with-the-one-before.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners), test_rounding_one_face_up_to_the_hole: It
fails without the patch at its place in the chain: OCCT with the patches
before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 0320, 0330,
0531, 1662, 1701 carried, which add API the MitCad code uses).

## 0290

[0290-chfi3d-walk-round-the-vertex-through-a-face-met-at-a-point.patch](../opencascade/0290-chfi3d-walk-round-the-vertex-through-a-face-met-at-a-point.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners),
test_walk_round_the_corner_through_a_face_met_at_a_point: It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted together
with 1580, 1581, which change the same lines).

## 0291

[0291-chfi3d-end-past-the-spine-where-a-contact-ran-off-its-face.patch](../opencascade/0291-chfi3d-end-past-the-spine-where-a-contact-ran-off-its-face.patch)

Test: geometry/tests/test_fillet_corners.cpp (the tapering strip on a wall
turning into its tangent plane); geometry/tests/port/p0291-end-past-the-spine.cpp
(ctest geometry.port.0291): the same body mirrored, its top's edge with the
wall rounded with 1: built, valid, the same volume removed as from the
body itself; the cut plane lifted 0.75 at the wall so that the top stays
at least 1.1 wide (the contact of 1 stays on it) as stock.

## 0300

[0300-chfi3d-prolonged-end-edge-across-the-opposite-faces-seam.patch](../opencascade/0300-chfi3d-prolonged-end-edge-across-the-opposite-faces-seam.patch)

Test: geometry/tests/test_fillet_results.cpp (ctest
geometry.suite.fillet_results),
test_rib_foot_rounded_across_the_rods_seam. The suite part runs each test
alone with MITCAD_TEST_ONLY since mitcad#2310 (its tests were not guarded
before, so a run alone ran them all, and at the patch's place 0670's test
failed). It fails without the patch at its place in the chain: OCCT with
the patches before it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, with the declarations of 0320, 0330,
0531, 1662, 1701 carried, which add API the MitCad code uses).

## 0320

[0320-chfi3d-where-a-fillet-stops.patch](../opencascade/0320-chfi3d-where-a-fillet-stops.patch)

Test: geometry/tests/test_fillet_kernel.cpp (ctest
geometry.suite.fillet_kernel), test_where_a_fillet_stops: it reads the
stage the patch adds and does not build without it. It fails without the
patch at its place in the chain: with the patches before it, the test
calls a function the patch adds (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, with the declarations of 0531, 1662,
1701 and the declarations and new functions of 0330 carried, which add API
the MitCad code uses, the patch's own declarations in the state before it,
which those use).

## 0321

[0321-chfi3d-closed-rounding-consuming-its-face-ends-at-the-vertex.patch](../opencascade/0321-chfi3d-closed-rounding-consuming-its-face-ends-at-the-vertex.patch)

Test: geometry/tests/test_fillet_kernel.cpp (ctest
geometry.suite.fillet_kernel), test_fin_sides_rounded_one_after_the_other:
a fin's sides rounded one after the other, the second rounding's contacts
running along the whole edges the first one left, up to the block, its
stripe ending at those edges' vertices; without the patch the second
rounding fails.
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py,
reverted together with 0322, 0440, 1560, which change the same lines).
(The rim rounded as wide as its ledge, named before, succeeds without the
patch.)

## 0322

[0322-chfi3d-open-stripe-end-at-the-vertex-of-the-edge-its-contact-runs-along.patch](../opencascade/0322-chfi3d-open-stripe-end-at-the-vertex-of-the-edge-its-contact-runs-along.patch)

Test: geometry/tests/test_fillet_kernel.cpp (ctest
geometry.suite.fillet_kernel), test_fin_sides_rounded_one_after_the_other:
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py,
reverted together with 0440, 1560, which change the same lines).

## 0330

[0330-chfi3d-which-corner-a-fillet-fails-at.patch](../opencascade/0330-chfi3d-which-corner-a-fillet-fails-at.patch)

Test: geometry/tests/test_fillet_kernel.cpp (ctest
geometry.suite.fillet_kernel), test_which_corner_a_fillet_fails_at: it
reads the corner the patch adds and does not build without it. It fails
without the patch at its place in the chain: with the patches before it,
the test does not build without the API the patch adds (shown 2026-11-21
by tools/occt-port-proof.py --in-chain, with the declarations of 0531,
1662, 1701 carried, which add API the MitCad code uses).

## 0331

[0331-chfi3d-rounding-rolled-on-a-straight-edge-exactly.patch](../opencascade/0331-chfi3d-rounding-rolled-on-a-straight-edge-exactly.patch)

Test: geometry/tests/test_fillet_kernel.cpp (ctest
geometry.suite.fillet_kernel), test_rounding_rolled_on_a_straight_edge:
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0340

[0340-chfi3d-onsame-end-cut-by-the-face-of-the-edge-the-ball-rolls-on.patch](../opencascade/0340-chfi3d-onsame-end-cut-by-the-face-of-the-edge-the-ball-rolls-on.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners),
test_rounding_cut_by_the_face_of_the_edge_it_rolls_on: It fails without
the patch at its place in the chain: OCCT with the patches before it,
without and with this one (shown 2026-11-21 by tools/occt-port-proof.py
--in-chain, with the declarations of 0531, 1662, 1701 carried, which add
API the MitCad code uses).

## 0341

[0341-chfi3d-rolling-blend-walked-again-across-a-seam-past-its-ends.patch](../opencascade/0341-chfi3d-rolling-blend-walked-again-across-a-seam-past-its-ends.patch)

Test: geometry/tests/port/p0341-rolled-walk-across-a-seam.cpp (ctest
geometry.port.0341): 0340's rod with a ridge, the ridge's end rounded with
5, the rod's seam at 45 degrees on either side of the top, between the
lens's tip and the point where the ball comes tangent to the ridge's side:
built, valid, the material added that of the rod with its seam underneath
(without the patch: not built). The boundary: the seam at 90 degrees,
beyond the tangency, as 0340 builds it.

## 0342

[0342-chfi3d-rounding-rolled-on-past-its-edge-cut-by-the-faces-at-the-ends.patch](../opencascade/0342-chfi3d-rounding-rolled-on-past-its-edge-cut-by-the-faces-at-the-ends.patch)

Test: geometry/tests/test_fillet_corners.cpp (the ear on a boss);
geometry/tests/port/p0342-rolled-on-past-its-edge.cpp (ctest
geometry.port.0342): a second geometry, a rectangular ear on a flat wall
(not a boss), its top a strip narrower than the radius between the wall
and a chamfer on its outer edge, the top's edge with the wall rounded:
built, valid, the blend cut by the ear's sides; a radius the strip holds
as stock. The port test's case is complete with 0431 (the OnSame end of a
blend rolling on an edge that ends with it): it fails without 0342 and
still with 0342 alone, and passes from 0431 on.

## 0350

[0350-chfi3d-regularity-only-where-the-faces-are-tangent.patch](../opencascade/0350-chfi3d-regularity-only-where-the-faces-are-tangent.patch)

Test: geometry/tests/test_fillet_overflow.cpp (ctest
geometry.suite.fillet_overflow),
test_box_roundings_keep_their_tangent_edges_and_take_a_draft,
test_boss_top_rounded_after_its_foot_rounded_as_high_as_it: It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0351

[0351-chfi3d-closed-chain-consuming-a-face-all-round.patch](../opencascade/0351-chfi3d-closed-chain-consuming-a-face-all-round.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_wall_foot_round_a_stepped_pocket:
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0352

[0352-chfi3d-contact-on-a-face-beyond-at-an-acute-angle.patch](../opencascade/0352-chfi3d-contact-on-a-face-beyond-at-an-acute-angle.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow),
test_chamfer_as_wide_as_a_flange_with_a_rounded_rim,
test_wall_foot_round_a_stepped_pocket: It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 0360

[0360-bopalgo-wiresplitter-tangent-edges-measured-at-one-distance.patch](../opencascade/0360-bopalgo-wiresplitter-tangent-edges-measured-at-one-distance.patch)

Test: geometry/tests/test_boolean.cpp (ctest geometry.suite.boolean),
test_split_by_curves_tangent_at_a_vertex: It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py).

## 0380

[0380-chfi3d-chamfer-end-where-the-face-at-the-end-is-tangent-to-both-faces.patch](../opencascade/0380-chfi3d-chamfer-end-where-the-face-at-the-end-is-tangent-to-both-faces.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_chamfer_of_a_rounded_crease. The
test needs the later patch 0381 too: the two came in one change, and the
test's face count and wall-section check are 0381's (at 0380's place the
test fails on the face count with 0380 too, and at 0381's place it passes
with 0381 and fails without it), so in the chain the patch is shown with
0381 carried (mitcad#2310). It fails without the patch at its place in the
chain: OCCT with the patches before it, without and with this one (shown
2026-11-23 by tools/occt-port-proof.py --in-chain, with 0381 carried in
both states, which the test needs, and the declarations of 0531, 1662,
1701 carried, which add API the MitCad code uses).

## 0381

[0381-chfi3d-chamfer-guide-deformed-by-a-hundredth-of-its-distance-at-most.patch](../opencascade/0381-chfi3d-chamfer-guide-deformed-by-a-hundredth-of-its-distance-at-most.patch)

Test: geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_chamfer_of_a_rounded_crease: It
fails without the patch at its place in the chain: OCCT with the patches
before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 0531, 1662,
1701 carried, which add API the MitCad code uses).


## 0390

[0390-chfi3d-rolling-ball-touches-the-next-edge-before-the-vertex.patch](../opencascade/0390-chfi3d-rolling-ball-touches-the-next-edge-before-the-vertex.patch)

Test: geometry/tests/test_fillet_rolling_ball.cpp (ctest
geometry.suite.fillet_rolling_ball),
test_rounding_rolling_on_an_edge_into_a_concave_turn: It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-21 by tools/occt-port-proof.py
--in-chain, with the declarations of 0531, 1662, 1701 carried, which add
API the MitCad code uses).

## 0391

[0391-brepblend-rstrst-rolling-ball-on-two-edges.patch](../opencascade/0391-brepblend-rstrst-rolling-ball-on-two-edges.patch)

Test: geometry/tests/test_fillet_rolling_ball.cpp,
test_rounding_resting_on_the_edges_of_both_faces_is_a_rolling_ball (ctest
geometry.suite.fillet_rolling_ball): a ring whose section is a house, its
inner wall off the axis, its ridge rounded with 3 so that both roof faces
are narrower than the ball's contacts: the ball rests on both eaves, each
tangent to it (before, that start was refused and the rounding missed the
eaves by 1.2). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0400

[0400-chfi3d-rounding-vanishing-at-its-end-stops-at-the-vertex.patch](../opencascade/0400-chfi3d-rounding-vanishing-at-its-end-stops-at-the-vertex.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_vanishing_where_its_faces_come_tangent_short_of_the_end (ctest
geometry.suite.fillet_corners): a valley's floor rounded with 1 up to the
vertex where its sides come tangent, the sides' curves exact and shifted by
2e-4 (the end then within the vertex's tolerance, not at it): both built
with a point at the vertex, the shifted one's volume within 2e-3 of the
exact one's. It fails without the patch at its place in the chain: OCCT
with the patches before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 0531, 1662,
1701 carried, which add API the MitCad code uses).


## 0401

[0401-chfi3d-end-cut-across-the-seam-line-of-a-periodic-face.patch](../opencascade/0401-chfi3d-end-cut-across-the-seam-line-of-a-periodic-face.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_cut_by_a_cylinder_whose_seam_starts_at_the_vertex (ctest
geometry.suite.fillet_corners): a gable's ridge rounded where it ends on a
cylinder whose seam starts at the corner's vertex: the volume removed that
of the same body with the seam a quarter turn away, within 1e-6 (before, an
invalid body without its floor). It fails without the patch at its place
in the chain: OCCT with the patches before it, without and with this one
(shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with the
declarations of 0531, 1662, 1701 carried, which add API the MitCad code
uses).


## 0410

[0410-chfi3d-rounding-ending-in-the-face-it-runs-into.patch](../opencascade/0410-chfi3d-rounding-ending-in-the-face-it-runs-into.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_ending_in_the_face_it_runs_into (ctest
geometry.suite.fillet_corners): a vault's end rounded with the radius of the
block's corner roundings: one contour, built, the volume removed the region
the ball sweeps away, the corner roundings keeping their faces below the
springing (before, the corner failed). It fails without the patch at its
place in the chain: OCCT with the patches before it, without and with this
one (shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with the
declarations of 0531, 1662, 1701 carried, which add API the MitCad code
uses).


## 0420

[0420-chfi3d-kpart-round-a-closed-edge-on-a-face-with-a-stepped-seam.patch](../opencascade/0420-chfi3d-kpart-round-a-closed-edge-on-a-face-with-a-stepped-seam.patch)

Test: geometry/tests/test_fillet_kernel.cpp,
test_boss_rim_rounded_across_a_stepped_seam (ctest
geometry.suite.fillet_kernel): the end circle of a cylinder built as two
bosses whose seams lie at an angle, merged into one face whose seam runs in
steps: one contour, valid, the volume removed as on a reference body whose
seam does not run in steps, within 1e-6. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 0430

[0430-chfi3d-rounding-rolls-before-another-roundings-face.patch](../opencascade/0430-chfi3d-rounding-rolls-before-another-roundings-face.patch)

Test: geometry/tests/port/p0430-rolls-before-another-roundings-face.cpp
(ctest geometry.port.0430): a window through a wall 3.54 thick, its end a
strip 0.5 wide and a face at 0.35, -0.35 or -10 degrees to it, its two
vertical edges there rounded with 2: built, valid, the rounding beside the
strip rolling on its far edge, the material exact; strips on both sides
(one past a sliver of 0.003): both roll (without the patch: not built).
The boundary: rounded with 1.5, the contacts apart, built as before.

## 0431

[0431-chfi3d-rolled-onsame-end-at-the-end-of-its-contact-curve.patch](../opencascade/0431-chfi3d-rolled-onsame-end-at-the-end-of-its-contact-curve.patch)

Test: none, because what the patch changes is a rounding error, not a
geometric condition. The blend rolling on an edge ends where that edge
ends, on the face at the end, and its contact curve on its other face is
bounded there, so the face at the end crosses that curve exactly at its
last parameter; IntCurveSurface finds the crossing within a few 1e-15 to
either side of it, and only a crossing past the end was dropped. Which
side it lands on comes from the arithmetic: the window of
geometry/tests/test_fillet_corners.cpp,
test_roundings_roll_before_each_others_faces (with 0430: its end's two
vertical edges rounded with 2, the end 3.54 wide, the rounding beside the
strip rolling on the strip's far edge), reaches this crossing and lands
inside the range: it passes with this patch and 1332, which changes the
same lines, reverted together, as the port's before/after run showed
(mitcad#1986). A crossing set past the end on purpose cannot be made
either: the curve's end comes from the walk and its approximation, within
1e-7 to 1e-4 of the exact section, so a face tilted to cross it a
nanometre past its end crosses it anywhere within those tolerances. A
body that failed without the patch would fail by chance, and lose it with
any change to the walk.

## 0432

[0432-chfi3d-roundings-crease-over-a-narrow-common-face.patch](../opencascade/0432-chfi3d-roundings-crease-over-a-narrow-common-face.patch)

Test: geometry/tests/port/p0432-roundings-crease-over-a-narrow-face.cpp
(ctest geometry.port.0432): a second geometry to geometry.fillet_corners'
lipped rim, a square rim (lines meeting at 90 degrees) whose lip's inner
bottom edges are rounded with 4 over a ring 1 wide and a 45-degree
chamfer: built, valid, the ends of each crease vertices, the volume exact;
a ring 5 wide as stock.

## 0440

[0440-chfi3d-contact-along-a-chain-of-edges-of-a-consumed-strip.patch](../opencascade/0440-chfi3d-contact-along-a-chain-of-edges-of-a-consumed-strip.patch)

Test: geometry/tests/test_chamfer_overflow.cpp,
test_chamfer_consuming_a_strip_along_a_chain_of_edges (ctest
geometry.suite.chamfer_overflow): the foot of a boss on a slab chamfered (or
rounded) by 2, as wide as the slab's top round the boss, with the top's far
edge whole and split, and the split on either side. It fails without the
patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted together
with 1560, which changes the same lines).

## 0450

[0450-chfi3d-rounding-face-turning-tangentially-into-the-end-face.patch](../opencascade/0450-chfi3d-rounding-face-turning-tangentially-into-the-end-face.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_ending_where_its_face_turns_tangentially_into_the_end_face
(ctest geometry.suite.fillet_corners): roundings whose face turns
tangentially into the face at the end, at several angles and spine lengths,
where the walk to that edge runs past the spine's end. It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted together
with 0802, 0932, 1020, 1430, 1580, which change the same lines).

## 0460

[0460-chfi3d-onsame-end-on-an-edge-of-a-consumed-corner-face.patch](../opencascade/0460-chfi3d-onsame-end-on-an-edge-of-a-consumed-corner-face.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_foot_rounding_ending_on_a_rounding_of_its_radius (ctest
geometry.suite.fillet_corners): the end feet of a boss rounded with 2, the
radius of the foot roundings beside them, the end section that rounding's
end arc. It fails without the patch at its place in the chain: OCCT with
the patches before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 0531, 1662,
1701 carried, which add API the MitCad code uses).


## 0480

[0480-geomint-open-line-parts-beyond-its-vertices.patch](../opencascade/0480-geomint-open-line-parts-beyond-its-vertices.patch)

Test: geometry/tests/test_chamfer_overflow.cpp,
test_chamfer_of_a_post_beyond_a_square_plate (ctest
geometry.suite.chamfer_overflow): a post's foot chamfered past a square
plate's outline, the post's seam at several angles and the plate turned by
1e-8 (its sides then nearly parallel to the seam): valid, the volume of the
chamfer's ring less its parts beyond the sides (the turned plate fails
without this patch by the test's documentation). Another caller:
geometry/tests/test_fillet_corner_cases.cpp,
test_rounding_end_prolonged_across_a_seam (ctest
geometry.fillet_corner_cases), whose volumes move by 1e-6 mm3 when the
intersection is split. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0481

[0481-chfi3d-kpart-gap-across-a-closed-spines-start-split-there.patch](../opencascade/0481-chfi3d-kpart-gap-across-a-closed-spines-start-split-there.patch)

Test: geometry/tests/test_chamfer_overflow.cpp,
test_chamfer_of_a_post_beyond_a_square_plate (ctest
geometry.suite.chamfer_overflow): the post's foot chamfered past the plate's
outline with the post's seam in a gap between the plate's sides (the spine's
start there): valid, the volume of the chamfer's ring less its parts beyond
the sides (every seam in a gap fails without this patch by the test's
documentation). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 0581, 0650, which change
the same lines).

## 0490

[0490-chfi3d-onsame-end-on-a-trimmed-face-past-its-bounds.patch](../opencascade/0490-chfi3d-onsame-end-on-a-trimmed-face-past-its-bounds.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_ending_at_a_trimmed_cone_past_its_rim (ctest
geometry.suite.fillet_corners): a plate on a conical foot, its bottom edge
rounded with 3 up to the foot, the side's contact meeting the trimmed cone
only above its rim. It fails without the patch at its place in the chain:
OCCT with the patches before it, without and with this one (shown
2026-11-21 by tools/occt-port-proof.py --in-chain, with the declarations
of 0531, 1662, 1701 carried, which add API the MitCad code uses).


## 0500

[0500-chfikpart-fillet-between-coaxial-surfaces-of-revolution.patch](../opencascade/0500-chfikpart-fillet-between-coaxial-surfaces-of-revolution.patch)

Test: geometry/tests/test_fillet_rolling_ball.cpp,
test_rounding_between_coaxial_cylinder_and_cone_is_a_torus (ctest
geometry.suite.fillet_rolling_ball): roundings between a cylinder and a
cone, and between two cones, about one axis: each one torus face (the ball's
sweep about the axis; OCCT walked it as a B-spline before); another caller:
geometry/tests/test_fillet_cutouts.cpp,
test_rounding_over_flats_is_the_poles_with_the_flats_cut_again (ctest
geometry.suite.fillet_cutouts), MitCad's fillet of the pole with flats built
by the kernel itself, with no note. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 0501

[0501-chfi3d-kpart-cut-round-a-cut-out-under-an-overhanging-rim.patch](../opencascade/0501-chfi3d-kpart-cut-round-a-cut-out-under-an-overhanging-rim.patch)

Test: geometry/tests/test_fillet_rolling_ball.cpp,
test_rim_rounding_below_a_ledge_over_flats_is_cut_round_them (ctest
geometry.suite.fillet_rolling_ball): a post with flats under an overhanging
rim, its rounding below the ledge cut round each flat on a circle of one
edge or two, the torus one face, against the post rounded without flats and
the flats cut after; another caller: geometry/tests/test_fillet_cutouts.cpp,
test_rounding_over_flats_is_the_poles_with_the_flats_cut_again (ctest
geometry.suite.fillet_cutouts), MitCad's fillet of the pole with flats built
by the kernel itself, with no note. It fails without the patch at its
place in the chain: OCCT with the patches before it, without and with this
one (shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with the
declarations of 0531, 1662, 1701 carried, which add API the MitCad code
uses).


## 0502

[0502-chfi3d-kpart-cut-by-the-end-face-over-a-gap.patch](../opencascade/0502-chfi3d-kpart-cut-by-the-end-face-over-a-gap.patch)

Test: geometry/tests/test_fillet_rolling_ball.cpp,
test_thin_rim_rounding_wider_than_the_rim_is_cut_by_the_pocket_and_the_caps
(ctest geometry.suite.fillet_rolling_ball): a thin rim's outer edge rounded
wider than the rim, cut where its round cap meets it before the contact on
the top comes back over the pocket, against the outer wall rounded alone
with the ring it loses taken off the rim outside the caps. It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 0531, 1662,
1701 carried, which add API the MitCad code uses).


## 0503

[0503-chfi3d-two-roundings-meeting-on-an-edge-within-its-tolerance.patch](../opencascade/0503-chfi3d-two-roundings-meeting-on-an-edge-within-its-tolerance.patch)

Test: geometry/tests/port/p0503-corner-ends-within-curves-spread.cpp
(ctest geometry.port.0503): a slot through a chamfered boss whose chamfer's
lower edges are rounded, the creases' curve on the cone turned 2e-7 off the
plane's within a tolerance of 1e-4: the corners are the two roundings'
intersections, valid, with the exact body's volume change (stock: plates
of no width); with the curves exact and the boss's roundings 1e-6 larger
than the walls' (ends about 4e-7 apart on both creases, the curves' spread
nought): a plate as before, or no result.

## 0510

[0510-boptools-pcurve-into-the-period-inside-a-face-spanning-many.patch](../opencascade/0510-boptools-pcurve-into-the-period-inside-a-face-spanning-many.patch)

Test: geometry/tests/test_multi_turn_faces.cpp (ctest
geometry.multi_turn_faces),
test_cross_hole_through_a_thread_whose_edges_run_many_turns,
test_cut_across_a_thread_whose_major_cylinder_is_stored_as_a_cone,
test_merge_after_a_cut_across_a_multi_turn_thread and
test_second_cut_across_a_thread_whose_faces_run_many_turns: cuts across
threads whose faces and edges run many turns: valid results that remove
the tools' material (without the patch the section curves lay a period or
more outside the faces, and the cuts removed nothing). It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py). (The boxes of 1
mm cut across a 32-turn thread, named before, succeed without the patch.)

## 0511

[0511-inttools-fclass2d-every-copy-on-a-face-spanning-many-periods.patch](../opencascade/0511-inttools-fclass2d-every-copy-on-a-face-spanning-many-periods.patch)

Test: geometry/tests/test_multi_turn_faces.cpp (ctest
geometry.multi_turn_faces),
test_cross_hole_through_a_thread_whose_edges_run_many_turns,
test_cut_across_a_thread_whose_major_cylinder_is_stored_as_a_cone and
test_second_cut_across_a_thread_whose_faces_run_many_turns: cuts across
threads whose faces and edges run many turns: the parts of the section
curves inside the faces are kept (without the patch they were classified
outside and the cuts removed nothing). It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py). (The box cuts across the 32-turn
thread, named before, succeed without the patch.)

## 0512

[0512-intcurvesurface-quadric-roots-sampled-by-knot-spans.patch](../opencascade/0512-intcurvesurface-quadric-roots-sampled-by-knot-spans.patch)

Test: geometry/tests/test_multi_turn_faces.cpp,
test_cross_hole_through_a_thread_whose_edges_run_many_turns (ctest
geometry.multi_turn_faces): a cross hole of radius 1 through the threaded
hole at mid-height: each helix edge crosses it twice where it passes the
hole, several times within a few turns: the cut checks the helices'
crossings with the hole (the curve was sampled every two thirds of a turn
before, and found one crossing of each such pair or none). It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0530

[0530-chfi3d-chamfer-guide-keeps-to-its-edges-at-the-blends-beside.patch](../opencascade/0530-chfi3d-chamfer-guide-keeps-to-its-edges-at-the-blends-beside.patch)

Test: none, because no test here reaches the patch's code. The patch
changes the guide of a walked chamfer between two chamfers made as cones
(ChFiKPart): a chain of edges joined at slight angles (1.4 degrees), arcs
between curved stretches, where ChFi3d_PerformElSpine made the stretch's
guide take the cones' end tangents and bent it up to 0.11 mm off its edge
over 16.6 mm. The fin test written with it,
geometry/tests/test_chamfer_overflow.cpp (ctest
geometry.suite.chamfer_overflow), test_chamfer_wider_than_a_fin_side_strip,
is 0531's case (a fin whose side strip is narrower than its tip's
chamfer): at 0530's place it fails with 0530 too, and with 0531 carried
in both states it passes without 0530 (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, mitcad#2310), so it does not show
the guide's bend. The case the patch was made for is a
reported design's chamfer, which a test here may not hold. A synthetic
body for it would be a plate whose top outline runs arc, curved stretch
(a B-spline), arc, the joints kinked by about 1.4 degrees so that the
three edges still form one chain, chamfered along the chain by a quarter
of a millimetre: the stretch's chamfer width in its middle against the
distance would show the bent guide. Such a body has not been built and
run yet, so the patch stays without a proof.

## 0531

[0531-chfi3d-chamfer-wider-than-a-narrow-face-cut-by-the-faces-beyond.patch](../opencascade/0531-chfi3d-chamfer-wider-than-a-narrow-face-cut-by-the-faces-beyond.patch)

Test: geometry/tests/test_chamfer_overflow.cpp,
test_chamfer_wider_than_a_fin_side_strip (ctest
geometry.suite.chamfer_overflow): the fin's tip edge chamfered wider than
its side strip, the guide kept to its edges where the foot's chamfer is
beside it: the volume removed that of the chamfer's sections less the part
inside the foot's chamfer extended. It fails without the patch at its
place in the chain: with the patches before it, the test does not build
without the API the patch adds (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses). NF on B's location:
test_chamfer_of_a_sloped_boss_top_moved in the same file, a sloped boss
top's chamfer on the body moved by a location the same as on the body as
made (before, the moved body's chamfer failed by the signal). The guide of
no length: none yet beside OCCT's DRAW cases above.


## 0540

[0540-chfi3d-rounding-running-on-into-an-earlier-roundings-tube.patch](../opencascade/0540-chfi3d-rounding-running-on-into-an-earlier-roundings-tube.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_running_on_into_an_earlier_roundings_tube (ctest
geometry.suite.fillet_corners): a cut-back side's foot rounded with the
radius of the rounding at its end, the floor edges as circles and as
B-splines: the end grows up to the section the two tubes share. Another
caller: geometry/tests/test_fillet_end_overflow.cpp,
test_wall_foot_ending_at_a_sliver (ctest geometry.fillet_end_overflow), the
same end across a sliver. It fails without the patch at its place in the
chain: OCCT with the patches before it, without and with this one (shown
2026-11-21 by tools/occt-port-proof.py --in-chain, with the declarations
of 1662, 1701 carried, which add API the MitCad code uses).


## 0550

[0550-chfi3d-end-over-pieces-where-the-end-faces-edge-is-in-two.patch](../opencascade/0550-chfi3d-end-over-pieces-where-the-end-faces-edge-is-in-two.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_ending_over_pieces_where_the_cap_edge_is_in_two (ctest
geometry.suite.fillet_corners): a bar on a cylinder, its concave edge
rounded with 3 on over the side's roundings and chamfers to the cap, the end
over two pieces of the cap's edge. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 0560

[0560-boptools-pcurve-checked-at-its-own-copy-in-the-face.patch](../opencascade/0560-boptools-pcurve-checked-at-its-own-copy-in-the-face.patch)

Test: geometry/tests/test_multi_turn_faces.cpp,
test_second_cut_across_a_thread_whose_faces_run_many_turns (ctest
geometry.multi_turn_faces): box cuts on the result of a cross hole through
the threaded hole, whose pieces of the thread's cylinders end well short of
their surfaces' first period: the section curves are put into the piece's
range and the cuts remove the boxes' material (before, the copy was checked
at twice the shift, the box cut removed nothing and its result was invalid).
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0580

[0580-chfi3d-kpart-contact-along-a-concave-edge-off-its-face.patch](../opencascade/0580-chfi3d-kpart-contact-along-a-concave-edge-off-its-face.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_ending_at_a_block_flush_with_its_contact (ctest
geometry.suite.fillet_corners): a pocket rounded over ribs up to blocks
whose sides lie where the rounding touches the ceiling, the contact past the
end along the block's concave edge: the volume added against the rounding's
section. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0581

[0581-chfi3d-roundings-joined-across-a-rib-with-square-sides.patch](../opencascade/0581-chfi3d-roundings-joined-across-a-rib-with-square-sides.patch)

Test: geometry/tests/port/p0581-joined-across-square-ribs.cpp (ctest
geometry.port.0581): a pocket's ceiling rounded with 8 along two walls
broken by ribs 1 thick standing out 6 (one rib on each wall, the other, or
both): built, valid, one cylinder along each wall, the material that of the
rounding's section along the walls and beyond the ribs' ends (without the
patch: invalid). The boundary: no ribs, as before.

## 0590

[0590-shapeupgrade-unifysamedomain-wire-repeating-itself-given-up.patch](../opencascade/0590-shapeupgrade-unifysamedomain-wire-repeating-itself-given-up.patch)

Test: geometry/tests/test_sweeps.cpp,
test_helix_slivers_within_the_bodies_faces (ctest geometry.suite.sweeps.2):
a nut threaded past its bore's bottom, intersected with the cylinder inside
the bore: the merge after it ends (before, it went back and forth over the
same seams without end). Its ctest timed out without the patch on
2026-11-20, but the run of the named test alone selected no test (the
runner's MITCAD_TEST_ONLY matches the guarded() label, not the function's
name; tools/occt-port-proof.py now maps one to the other). It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0591

[0591-adaptor3d-bspline-samples-within-the-adaptors-range.patch](../opencascade/0591-adaptor3d-bspline-samples-within-the-adaptors-range.patch)

Test: geometry/tests/test_multi_turn_faces.cpp,
test_face_on_a_part_of_a_multi_turn_surface_sampled_within_it (ctest
geometry.multi_turn_faces): the bound it checks: the samples of a face on a
third of a turn of a 32-turn flank are the knot spans within the face's
range, those of the whole face its knots times its degree as before (without
the patch the part had the whole surface's samples). It fails without the
patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0592

[0592-shapeupgrade-unifysamedomain-planarity-once-per-surface.patch](../opencascade/0592-shapeupgrade-unifysamedomain-planarity-once-per-surface.patch)

Test: none, because the patch's only effect is speed: the face merge tests
each surface for planarity once instead of once per neighbouring face, with
the test's own results, and no count of that work is observable from outside
the merge. geometry/tests/test_multi_turn_faces.cpp,
test_merge_after_a_cut_across_a_multi_turn_thread (ctest
geometry.multi_turn_faces) checks that the merge after a box cut across a
32-turn thread keeps the cut's result: valid, the same volume and faces.

## 0593

[0593-extrema-genextps-grid-of-very-many-knot-spans-sampled-evenly.patch](../opencascade/0593-extrema-genextps-grid-of-very-many-knot-spans-sampled-evenly.patch)

Test: geometry/tests/test_multi_turn_faces.cpp,
test_projection_onto_a_multi_turn_surface_works_on_a_bounded_grid (ctest
geometry.multi_turn_faces): the bound it checks: the first projection onto a
32-turn flank evaluates fewer than 100000 grid nodes (44 x 6000 without the
patch), and each point 0.05 off the surface projects back onto its foot
within 1e-7. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0600

[0600-chfi3d-onsame-end-cut-along-its-side-by-the-face-at-the-end.patch](../opencascade/0600-chfi3d-onsame-end-cut-along-its-side-by-the-face-at-the-end.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_cut_along_its_side_by_the_face_at_an_onsame_end (ctest
geometry.suite.fillet_corners): a plate with an overhanging tongue, the
tongue's edge rounded with 1 so that its contact runs off it: the OnSame end
cut along its side by the face beyond, against a tongue wide enough for the
contact; and
test_rounding_walked_again_past_an_onsame_end_generated_by_its_edge, the
same rounding with 0.3. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 0900, 0990, 1311, which
change the same lines).

## 0620

[0620-chfi3d-contact-off-its-face-before-the-end-rolls-on-the-edge.patch](../opencascade/0620-chfi3d-contact-off-its-face-before-the-end-rolls-on-the-edge.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_rolls_on_the_far_edge_of_a_floor_narrowing_before_the_end
(ctest geometry.suite.fillet_corners): a wall on a floor that narrows before
the end, its foot rounded with 1: the volume added against the full
rounding's section and the rolling ball's. Another caller:
geometry/tests/test_fillet_occt_cases.cpp,
test_cone_edge_rounded_from_its_apex_on_a_partial_revolve (ctest
geometry.fillet_occt_cases), a contact on a cone's rim not taken for an edge
the ball rolls on. It fails without the patch at its place in the chain:
OCCT with the patches before it, without and with this one (shown
2026-11-21 by tools/occt-port-proof.py --in-chain, with the declarations
of 1662, 1701 carried, which add API the MitCad code uses).


## 0650

[0650-chfi3d-kpart-cut-by-a-long-chain-of-faces-beyond.patch](../opencascade/0650-chfi3d-kpart-cut-by-a-long-chain-of-faces-beyond.patch)

Test: geometry/tests/test_chamfer_overflow.cpp,
test_chamfer_of_a_flange_under_teeth (ctest
geometry.suite.chamfer_overflow): a flange under a ring of 12 teeth, its rim
chamfered a little past the teeth's roots and exactly up to them, by
distance and angle and by two distances, its top circle in one edge or two:
the volume against the revolved section less the teeth extended down. It
fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0651

[0651-chfi3d-walk-from-a-seam-and-extension-ending-where-it-fails.patch](../opencascade/0651-chfi3d-walk-from-a-seam-and-extension-ending-where-it-fails.patch)

Test: geometry/tests/test_fillet_kernel.cpp,
test_rounding_walked_past_its_end_across_a_seam (ctest
geometry.suite.fillet_kernel): a cylinder under two tilted planes, one arc
of its top rounded with 1, its end where the cylinder's seam lies, so that
the walk past that end starts on the seam: the stripe is made. It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses).


## 0670

[0670-chfi3d-standing-ball-sphere-in-a-gap-between-pieces.patch](../opencascade/0670-chfi3d-standing-ball-sphere-in-a-gap-between-pieces.patch)

Test: geometry/tests/test_fillet_results.cpp,
test_bowl_topped_boss_rounded_past_corners_of_the_balls_radius (ctest
geometry.suite.fillet_results): a boss topped by a steep bowl, its top's
outline rounded with 0.2 past corners of the ball's radius: each corner one
face on the ball's sphere, its area the spherical triangle's. The suite
part runs each test alone with MITCAD_TEST_ONLY since mitcad#2310 (its
tests were not guarded before, so a run alone ran them all, and at the
patch's place 0690's test failed). It fails without the patch at its place
in the chain: OCCT with the patches before it, without and with this one
(shown 2026-11-23 by tools/occt-port-proof.py --in-chain, with the
declarations of 1662, 1701 carried, which add API the MitCad code uses).

## 0671

[0671-chfi3d-kpart-chamfer-cut-across-its-width-by-faces-beyond-at-both-ends.patch](../opencascade/0671-chfi3d-kpart-chamfer-cut-across-its-width-by-faces-beyond-at-both-ends.patch)

Test: geometry/tests/test_chamfer_overflow.cpp,
test_chamfer_of_a_groove_end_wall (ctest geometry.suite.chamfer_overflow): a
groove's end wall chamfered past its flanks at three reaches: the volume
removed that of the chamfer's wedge within the groove carried on past the
wall, and one edge between the chamfer and the top through MitCad's chamfer.
It fails without the patch at its place in the chain: OCCT with the
patches before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses).

## 0680

[0680-shapeupgrade-unifysamedomain-faces-round-a-period-without-winding.patch](../opencascade/0680-shapeupgrade-unifysamedomain-faces-round-a-period-without-winding.patch)

Test: geometry/tests/test_helical_joins.cpp,
test_merge_of_a_ring_cut_through_from_end_to_end (ctest
geometry.helical_joins): two slabs of four quarters with treads on their
rim: the rim merged into one face without a seam, valid;
test_merge_of_a_whole_ring, the boundary case: a whole ring merged into one
face with a seam as before; test_stair_joined_with_its_stringers: the rim's
560 pieces merged. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0690

[0690-chfi3d-end-on-a-face-along-the-line-of-its-seam.patch](../opencascade/0690-chfi3d-end-on-a-face-along-the-line-of-its-seam.patch)

Test: geometry/tests/test_fillet_results.cpp,
test_bar_top_rounded_into_a_bore_along_its_seam (ctest
geometry.suite.fillet_results): a bar's top edge rounded where the bar
meets a tube's bore at its seam, as fused and copied. It fails without the
patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted together
with 1850, which changes the same lines).

## 0691

[0691-chfi3d-onsame-end-on-a-tangent-face-the-crossing-nearest-the-corner.patch](../opencascade/0691-chfi3d-onsame-end-on-a-tangent-face-the-crossing-nearest-the-corner.patch)

Test: geometry/tests/test_fillet_results.cpp,
test_recess_rim_rounded_up_to_a_rib_across_it (ctest
geometry.suite.fillet_results): a disc's recess crossed by a rib, its rim
rounded. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 0910, which changes the
same lines).

## 0692

[0692-chfi3d-kpart-contact-end-within-a-vertex-tolerance-at-the-vertex.patch](../opencascade/0692-chfi3d-kpart-contact-end-within-a-vertex-tolerance-at-the-vertex.patch)

Test: the rib's edges with the cone carried 2e-5 past their vertices
(geometry test_fillet_results); the result is the exact body's.

## 0700

[0700-chfi3d-blends-cut-by-a-narrow-face-they-roll-over.patch](../opencascade/0700-chfi3d-blends-cut-by-a-narrow-face-they-roll-over.patch)

Test: geometry/tests/test_fillet_pierced.cpp,
test_rounding_over_a_cap_notched_by_it,
test_rounding_over_a_cap_notched_by_it_with_the_caps_edges and
test_rounding_pierced_by_a_cap (ctest geometry.suite.fillet_pierced): a
corner rounded over a cap of a ball standing out of it, the cap notching the
rounding (with and without the cap's edges with the wall rounded too) and
poking through it: the volume and the cap's area left against the plain
corner's rounding with the ball fused to it. It fails without the patch at
its place in the chain: OCCT with the patches before it, without and with
this one (shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with
the declarations of 1662, 1701 carried, which add API the MitCad code
uses).


## 0720

[0720-chfi3d-face-at-the-end-passed-wholly-beyond-is-consumed.patch](../opencascade/0720-chfi3d-face-at-the-end-passed-wholly-beyond-is-consumed.patch)

Test: geometry/tests/test_fillet_corner_cases.cpp,
test_rounding_past_an_end_piece_it_consumes (ctest
geometry.fillet_corner_cases): a bar with a tilted rod standing out of its
end, its top front edge rounded with 14 past the end's corner piece: valid,
the volume removed against the bar's and the rod's within the rounding's
corner. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0721

[0721-chfi3d-onsame-prolonged-edge-own-curve-on-both-surfaces.patch](../opencascade/0721-chfi3d-onsame-prolonged-edge-own-curve-on-both-surfaces.patch)

Test: geometry/tests/test_fillet_corner_cases.cpp,
test_rounding_end_prolonged_across_a_seam (ctest
geometry.fillet_corner_cases): a post with a rib under a chamfer cone, the
rib's side rounded with 0.5 along the cone just short of the cone's seam and
turned away from it, the post a cylinder or a spline: the same cone face,
and on the cylinder the same volume removed. Other callers:
geometry/tests/test_fillet_occt_cases.cpp,
test_meridian_edge_rounded_to_the_pole_of_a_partial_revolve and
test_throat_chamfer_ends_along_a_circle_keep_their_tolerance (ctest
geometry.fillet_occt_cases). It fails without the patch at its place in
the chain: OCCT with the patches before it, without and with this one
(shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with the
declarations of 1662, 1701 carried, which add API the MitCad code uses).


## 0740

[0740-chfi3d-end-face-split-round-the-vertex-pieces-of-one-surface.patch](../opencascade/0740-chfi3d-end-face-split-round-the-vertex-pieces-of-one-surface.patch)

Test: geometry/tests/test_fillet_results.cpp,
test_bar_top_rounded_into_a_bore_split_round_the_corner (ctest
geometry.suite.fillet_results): a bar across a ring of two layers, the
upper notched over the bar and the notch filled again (the bore's wall in
three pieces round each end of the bar's top edges), as copied (each piece
on its own surface): the bar's top edges rounded. It fails without the
patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0741

[0741-chfi3d-kpart-contact-end-at-a-vertex-on-the-edge-to-the-spines-end.patch](../opencascade/0741-chfi3d-kpart-contact-end-at-a-vertex-on-the-edge-to-the-spines-end.patch)

Test: geometry/tests/test_fillet_results.cpp,
test_recess_rim_rounded_up_to_a_rib_across_it (ctest
geometry.suite.fillet_results): the rib's edges with the cone stopped 2e-5
short of their vertices with the slopes; the result is the exact body's.
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0742

[0742-chfi3d-guide-past-an-open-end-along-the-end-edges-own-curve.patch](../opencascade/0742-chfi3d-guide-past-an-open-end-along-the-end-edges-own-curve.patch)

Test: geometry/tests/test_sweeps.cpp,
test_thread_roots_rounded_up_to_the_nuts_faces (ctest
geometry.suite.sweeps.3): a ring's bore threaded from below the ring to
above it, the thread's root rounded up to the ring's faces: valid, the
vertices within 1e-3, the volume added that of the section the ball fills
turned over the ring's height, and each face's gain that section turned
through the angle the root rises across it. It fails without the patch at
its place in the chain: OCCT with the patches before it, without and with
this one (shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with
the declarations of 1662, 1701 carried, which add API the MitCad code
uses).

## 0750

[0750-chfi3d-thread-crest-rounded-on-both-edges-cut-by-the-ends.patch](../opencascade/0750-chfi3d-thread-crest-rounded-on-both-edges-cut-by-the-ends.patch)

Test: geometry/tests/port/p0750-thread-crest-rounded-on-both-edges.cpp
(ctest geometry.port.0750): a thread of radius 28.5 to 30.2, pitch 3, its
crest 0.81 wide, its B-spline faces cut down to the faces, between the
planes z = 3 and 6 or 9; both crest edges rounded with 0.8: built, valid,
the crest gone, one turn of the blend taking off its section swept round
the axis (the port before this patch: not built). The boundary: rounded
with 0.6, the crest kept between two blends.

## 0770

[0770-chfi3d-rolling-on-an-edge-into-the-end-vertex-where-it-vanishes.patch](../opencascade/0770-chfi3d-rolling-on-an-edge-into-the-end-vertex-where-it-vanishes.patch)

Test: geometry/tests/test_fillet_lens_overflow.cpp,
test_rounding_rolling_into_a_vertex_where_it_vanishes (ctest
geometry.fillet_lens_overflow): a block on a post as wide as the block, the
post's foot rounded with 10: valid, its quarters alike, the material added
between the torus within 30 degrees of the block's axis and the whole torus.
It fails without the patch at its place in the chain: OCCT with the
patches before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses).


## 0771

[0771-chfi3d-contour-stops-where-the-rounding-vanishes.patch](../opencascade/0771-chfi3d-contour-stops-where-the-rounding-vanishes.patch)

Test: geometry/tests/test_fillet_lens_overflow.cpp,
test_chain_through_points_where_the_rounding_vanishes (ctest
geometry.fillet_lens_overflow): after the post's foot, the block's bottom
outline rounded with 1 through the points where the foot's rounding
vanishes: valid, the two points kept, its quarters alike. Another caller:
geometry/tests/test_fillet_occt_cases.cpp,
test_crossing_cylinders_rounded_through_their_near_tangent_points (ctest
geometry.fillet_occt_cases). It fails without the patch at its place in
the chain: OCCT with the patches before it, without and with this one
(shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with the
declarations of 1662, 1701 carried, which add API the MitCad code uses).


## 0772

[0772-chfi3d-stripes-joined-across-a-corner-of-the-solid.patch](../opencascade/0772-chfi3d-stripes-joined-across-a-corner-of-the-solid.patch)

Test: geometry/tests/test_fillet_lens_overflow.cpp,
test_roundings_joined_across_a_corner (ctest geometry.fillet_lens_overflow):
a bulge on a housing's rounded corner, its foot rounded with 20, the edges
given in both orders: valid, the junctions at the height of the blend within
1e-4, nothing beyond the first side above the top, the material added alike
on both sides of the corner's bisector. It fails without the patch at its
place in the chain: OCCT with the patches before it, without and with this
one (shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with the
declarations of 1662, 1701 carried, which add API the MitCad code uses).


## 0790

[0790-chfi3d-tangent-end-face-cuts-the-blend-back-along-the-stripe.patch](../opencascade/0790-chfi3d-tangent-end-face-cuts-the-blend-back-along-the-stripe.patch)

Test: geometry/tests/test_sweeps.cpp,
test_thread_crest_rounded_down_to_a_run_out (ctest geometry.suite.sweeps.3):
a post whose thread runs out along a straight cut, its lower crest rounded
down to the run-out: valid, one small face on the run-out's flank plane
where it cuts the rounding a turn back, the crest left sharp from there down
to the run-out against the helix's length. It fails without the patch at
its place in the chain: OCCT with the patches before it, without and with
this one (shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with
1662 and the declarations of 1701 carried, which add API the MitCad code
uses).


## 0800

[0800-chfi3d-onsame-cap-points-in-one-period-of-a-stored-cylinder.patch](../opencascade/0800-chfi3d-onsame-cap-points-in-one-period-of-a-stored-cylinder.patch)

Test: geometry/tests/port/p0800-onsame-cap-points-turns-apart.cpp (ctest
geometry.port.0800): test_cap_points_two_turns_apart, the post with a rib
under a chamfer cone, its cylinder trimmed two turns below its basis's
parameters, the rib's side whose cap runs toward smaller u rounded with
0.5 up to it: valid, the cone's face and the volume removed as on the plain
post (without the patch the points stay a period apart and the box of the
cap's intersection holds a tenth of the cap at either end); and
test_cap_points_one_turn_apart, the boundary, the cylinder one turn down,
which the one-period shift already handled. It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py). The earlier test,
geometry/tests/test_fillet_crest_corners.cpp,
test_end_on_a_cylinder_stored_turns_down (ctest
geometry.fillet_crest_corners), rounds the rib's other side, whose cap
runs toward larger u and lies in that box: it passes without the patch.

## 0801

[0801-chfi3d-tangent-faces-within-ten-times-the-edge-tolerance.patch](../opencascade/0801-chfi3d-tangent-faces-within-ten-times-the-edge-tolerance.patch)

Test: geometry/tests/port/p0801-tangent-faces-edge-tolerance.cpp (ctest
geometry.port.0801): two coplanar faces whose curves of one edge lie 6.5
tolerances apart are tangent (stock: no, 1.5 tolerances), 7.5 tolerances
apart they are not; within 1.4 tolerances and the 0.001 floor as before.

## 0802

[0802-chfi3d-contact-on-its-own-edge-near-a-vertex-passes-it.patch](../opencascade/0802-chfi3d-contact-on-its-own-edge-near-a-vertex-passes-it.patch)

Test: none, because no synthetic body reaches the case (mitcad#1986): its
contact meets the spine's own edge only through the stored bodies'
micrometre deviations at the walk's steps there. A probe in
ChFi3d_OwnEdgeNearVertex found no case in the geometry tests, in OCCT's
blend and chamfer DRAW groups, or in a synthetic analogue of the thread: a
plate whose top runs tangentially into a cylinder of radius 2 (the crest's
rounding and the flank), cut by a plane 1.7 to 8 degrees from the top along
a line that crosses their tangent edge at 10 to 60 degrees, the cut's two
edges rounded with 0.5 as one contour (the blend 0.015 wide at the vertex
for 1.7 degrees). With the edge's p-curve on the cylinder moved by 10 or 20
micrometres (its tolerance raised to match), the rounding fails without
reaching the case. Verified on the stored bodies only.

## 0803

[0803-chfi3d-onsame-cap-leaving-the-prolongation-tangentially.patch](../opencascade/0803-chfi3d-onsame-cap-leaving-the-prolongation-tangentially.patch)

Test: geometry/tests/test_fillet_crest_corners.cpp,
test_groove_crest_rounded_up_to_its_floors (ctest
geometry.fillet_crest_corners): a shaft with a thread cut as a groove whose
floor's and ceiling's rims are circles 2 micrometres inside the shaft, a
crest edge rounded with 0.3 up to them: valid, the volume of the section
along the edge. It fails without the patch at its place in the chain: OCCT
with the patches before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses).


## 0820

[0820-chfi3d-stripes-joined-across-a-corner-one-face-each.patch](../opencascade/0820-chfi3d-stripes-joined-across-a-corner-one-face-each.patch)

Test: geometry/tests/test_fillet_lens_overflow.cpp,
test_joined_roundings_one_face_each (ctest geometry.fillet_lens_overflow):
the housing of 0772's test, the joined blend one face per edge (the first's
with the cut by the first side, the second's with the cuts by the corner's
rounding and the second side, sharing an edge from the first side's
junction), in both orders of the edges. It fails without the patch at its
place in the chain: OCCT with the patches before it, without and with this
one (shown 2026-11-21 by tools/occt-port-proof.py --in-chain, with the
declarations of 1662, 1701 carried, which add API the MitCad code uses).


## 0821

[0821-chfi3d-lens-rounded-on-both-edges-s-shaped-section.patch](../opencascade/0821-chfi3d-lens-rounded-on-both-edges-s-shaped-section.patch)

Test: geometry/tests/port/p0821-lens-rounded-on-both-edges.cpp (ctest
geometry.port.0821): a key of radius 5.19 on a shaft of radius 25, the
key's end a lens 0.54 high, both lens edges rounded with 2: built, valid,
no face on the lens's plane, the convex blend's contact ending on the key's
sides, the material added alike on both sides (without the patch: not
built). The boundary: the lens's convex edge alone rounded with 0.2, the
lens kept.

## 0822

[0822-chfi3d-rounding-rolling-on-both-edges-into-a-lens-end.patch](../opencascade/0822-chfi3d-rounding-rolling-on-both-edges-into-a-lens-end.patch)

Test: geometry/tests/test_fillet_lens_overflow.cpp,
test_lens_end_rolling_on_both_edges (ctest geometry.fillet_lens_overflow): a
key on a shaft whose side is split near the key's other end, that end's
convex arc rounded with 2, the split at two heights: valid, the contacts'
ends within 1e-3, no face left on the lens's plane, a face past each split
ending in a point at the lens's end, the material removed alike on both
sides within 1e-3 mm3. It fails without the patch at its place in the
chain: OCCT with the patches before it, without and with this one (shown
2026-11-21 by tools/occt-port-proof.py --in-chain, with the declarations
of 1662, 1701 carried, which add API the MitCad code uses).


## 0840

[0840-chfi3d-contour-never-takes-its-own-edge-again.patch](../opencascade/0840-chfi3d-contour-never-takes-its-own-edge-again.patch)

Test: geometry/tests/test_fillet_chain_loops.cpp,
test_contour_round_a_closed_chain_stops_where_it_turns (ctest
geometry.fillet_chain_loops): a plate whose top outline turns twice: the
contour from a selected edge takes the outline's four edges once each
(without the patch the contour does not end within the test's 30 s);
test_mitcad_fillet_round_a_closed_chain_ends, MitCad's fillet of three of
them. It fails without the patch at its place in the chain: OCCT with the
patches before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses).


## 0860

[0860-chfi3d-contour-runs-on-into-a-near-tangent-edge-asked-for.patch](../opencascade/0860-chfi3d-contour-runs-on-into-a-near-tangent-edge-asked-for.patch)

Test: geometry/tests/test_fillet_near_tangent_contour.cpp,
test_contour_runs_on_into_a_near_tangent_edge (ctest
geometry.fillet_near_tangent_contour): a block whose top meets a wall along
three edges, the first between faces 0.05 radian apart: the contour started
from the second edge is one contour of the three, valid, with the volume of
the one started from the first. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 0861

[0861-chfi3d-contact-at-the-vertex-where-the-blend-vanishes-cuts-the-own-edge.patch](../opencascade/0861-chfi3d-contact-at-the-vertex-where-the-blend-vanishes-cuts-the-own-edge.patch)

Test: geometry/tests/test_fillet_near_tangent_contour.cpp,
test_blend_thinner_than_the_vertex_tolerance (ctest
geometry.fillet_near_tangent_contour): the same block with the vertex
between the first two edges at a tolerance of 0.02, above the blend's half
width there: valid, no part of the second edge left. It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-21 by tools/occt-port-proof.py
--in-chain, with the declarations of 1662, 1701 carried, which add API the
MitCad code uses).


## 0870

[0870-chfi3d-contact-off-a-narrow-face-across-its-tangent-edge-keeps-its-surface.patch](../opencascade/0870-chfi3d-contact-off-a-narrow-face-across-its-tangent-edge-keeps-its-surface.patch)

Test: geometry/tests/test_fillet_tangent_overflow.cpp (ctest
geometry.fillet_tangent_overflow): a block whose top's edge with an arc
wall is rounded with 6, the front edge rounded with 3 (its contact on the
top's flat part, 2 wide in the middle, runs off across the rounding's
tangent edge and comes back): the rounding's faces within 1e-3 of the
ball's path along the whole edge. Fails without the patch (0.171 off: the
ball rolled on over the rim), passes with it (mitcad#1986).

## 0871

[0871-chfi3d-stripe-end-curve-follows-a-run-walked-again.patch](../opencascade/0871-chfi3d-stripe-end-curve-follows-a-run-walked-again.patch)

Test: geometry/tests/port/p0871-closing-curve-after-a-kept-face.cpp (ctest
geometry.port.0871): the block above, the chain started from the front
edge and from the right arc: one valid solid, every tolerance within the
walk's 1e-4, the same volume; the boundary, a hole of radius 9 leaving the
strip 5 wide (no run), as before. Before the patch the first two fail
(4.33 and 174, the second not valid).

## 0880

[0880-chfi3d-start-across-a-strip-the-ball-cannot-touch.patch](../opencascade/0880-chfi3d-start-across-a-strip-the-ball-cannot-touch.patch)

Test: geometry/tests/test_fillet_strip_start.cpp,
test_rounding_along_a_strip_the_ball_cannot_touch (ctest
geometry.fillet_strip_start): a ring's notch with a strip 5 micrometres wide
at one corner, the strip's edge rounded with the notch: valid, the strip
gone, the rounding's face as large as the sharp corner's within 1e-6 and the
material removed as there within 1e-4, both corners at once as each alone.
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0890

[0890-chfi3d-onsame-end-across-a-sliver-at-the-vertex.patch](../opencascade/0890-chfi3d-onsame-end-across-a-sliver-at-the-vertex.patch)

Test: geometry/tests/test_fillet_end_overflow.cpp,
test_wall_foot_ending_at_a_sliver (ctest geometry.fillet_end_overflow): a
wall cut from a half-cylinder's rounded end, its foot rounded up to a sliver
the cut's end face leaves: valid, the sliver consumed, the volume the result
without the sliver has, with the material beyond the cut, within 1e-7. It
fails without the patch at its place in the chain: OCCT with the patches
before it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses).


## 0891

[0891-chfi3d-bridge-over-a-gap-round-a-closed-spine-and-across-its-start.patch](../opencascade/0891-chfi3d-bridge-over-a-gap-round-a-closed-spine-and-across-its-start.patch)

Test: geometry/tests/test_fillet_end_overflow.cpp (ctest
geometry.fillet_end_overflow), test_disc_rim_over_a_rounded_hole_mouth: a
disc's bottom rim rounded over a hole whose mouth is rounded wider than
the ball reaches: built. Fails without the patch (no result), passes with
it (mitcad#1986).

## 0900

[0900-chfi3d-walked-onsame-piece-generated-by-the-spine-edges.patch](../opencascade/0900-chfi3d-walked-onsame-piece-generated-by-the-spine-edges.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_walked_again_past_an_onsame_end_generated_by_its_edge (ctest
geometry.suite.fillet_corners): a plate with an overhanging tongue whose
left edge, rounded with 0.3, is rounded with 1 so that its last piece is
walked again past its OnSame end: every face of the result on a surface no
face of the body has is generated by the edge or by one of its vertices.
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0901

[0901-chfi3d-cap-intersection-ends-where-the-walk-first-passes-the-end.patch](../opencascade/0901-chfi3d-cap-intersection-ends-where-the-walk-first-passes-the-end.patch)

Test: geometry.port.0901
(geometry/tests/port/p0901-cap-line-cut-where-it-first-passes-the-end.cpp):
the roof slab of test_fillet_eave.cpp, 20 to 30 long every 0.1, the tip's
edge, the eave's end edge and the slope's top edge on the end face rounded
with 0.9 and with 1.0 (the three blends cut each other at the tip, their
caps walked): every result one valid solid, on Linux and on Windows.
Without the patch (reverted at the port's tip) 9 and 5 of the 101 slabs
came out invalid on Linux, which of them hanging on the walk's rounding
noise; with the point rule alone, the slab 28.0 long rounded with 1.0 on
Windows.

## 0902

[0902-chfi3d-rounding-vanishing-where-its-contact-crosses-onto-a-tangent-face.patch](../opencascade/0902-chfi3d-rounding-vanishing-where-its-contact-crosses-onto-a-tangent-face.patch)

Test: none, because no synthetic body reached its failure (mitcad#1986).
Tried with the patch's code traced and with the patch reverted: the tower
on a slab of test_fillet_vanishing_own_edge.cpp (the tower's corner 0.2 to
0.8, its foot 1.5 to 5, the rounding 0.1 to 0.8, the foot's torus 0 to
0.001 off the side; 231 bodies) and the vanishing cases of
test_fillet_corners.cpp reach ChFi3d_ContactOntoTangentFaceAtEnd, but each
builds alike without the patch (the material taken within 1e-5 of it): the
next piece's walk between the tangent faces failed only on the design's
faces a few micrometres off. Verified on the stored design's bodies
(core/import/docs/f3d-rounds-3.md, a bar's rim and notch walls rounded
with 0.86).

## 0903

[0903-chfi3d-rolling-contact-crossing-onto-the-next-spine-face-goes-on.patch](../opencascade/0903-chfi3d-rolling-contact-crossing-onto-the-next-spine-face-goes-on.patch)

Test: none, because no synthetic body reached its case (mitcad#1986).
Tried with the patch's code traced: none of the OCCT-only geometry tests'
bodies (43 programs) nor 198 variants of their dimensions has a contact
leave its face onto a face along the spine before the spine's end; a step
over a floor split into a strip beside it (the step's foot rounded, the
ball rolling on the step's top edge) does, but its stripe fails with and
without the patch. Verified on the stored design's bodies
(core/import/docs/f3d-rounds-3.md, a bar's rim and notch walls rounded
with 0.86).

## 0904

[0904-chfi3d-rounding-rolled-on-past-one-end-along-a-line-or-circle.patch](../opencascade/0904-chfi3d-rounding-rolled-on-past-one-end-along-a-line-or-circle.patch)

Test: none, because no synthetic body reached its failure (mitcad#1986).
Tried with the patch's code traced and with it switched off: about 35
bodies of the OCCT-only geometry tests (test_fillet_corners, _kernel,
_eave, _lens_overflow, _rolling_ball and the port tests of 0011, 0013,
0342 and 0430) and variants of their dimensions roll to a face at the end
(ChFi3d_RolledToFaceAtEnd), but each builds alike without the patch.
Earlier tries (an ear on a tube whose top narrows to a point under a
chamfer, a chamfer edge with a kink) failed in the blend's approximation
or turned concavely. Verified on the stored design's bodies
(core/import/docs/f3d-rounds-3.md, a bar's rim and notch walls rounded
with 0.86).

## 0905

[0905-chfi3d-ball-turning-about-a-vertex-of-the-edges-it-rolls-on.patch](../opencascade/0905-chfi3d-ball-turning-about-a-vertex-of-the-edges-it-rolls-on.patch)

Test: none, because no synthetic body reached its failure (mitcad#1986).
Tried with the patch's code traced and with it switched off: about 100
bodies of the OCCT-only geometry tests and variants of their dimensions
(lens overflows, rolling balls, concave creases, the eave, the rolled end
cut) take one of its three changes (the walk back not completed forward,
only the reached end extended, a turn's transition from its neighbour),
and each builds alike without it. Verified on the stored design's bodies
(core/import/docs/f3d-rounds-3.md, a bar's rim and notch walls rounded
with 0.86).

## 0906

[0906-chfi3d-next-overflow-start-where-the-first-walk-fails.patch](../opencascade/0906-chfi3d-next-overflow-start-where-the-first-walk-fails.patch)

Test: none, because no synthetic body reached its failure (mitcad#1986).
Tried with the patch's code traced and with the retry switched off: the
plates and slots whose rims ride on each other (test_fillet_ride_corners,
_ride_against, the eave's end strip and the port tests of 0016) take the
next overflow start many times, and variants of their dimensions too, but
each builds alike without the retry (the stripes are built by the ride
when it is not made). Verified on the stored design's bodies
(core/import/docs/f3d-rounds-3.md, a bar's rim and notch walls rounded
with 0.86).

## 0907

[0907-brepblend-pivot-released-where-a-step-lands-on-the-tangency.patch](../opencascade/0907-brepblend-pivot-released-where-a-step-lands-on-the-tangency.patch)

Test: none, because no synthetic body reached its failure (mitcad#1986).
Tried with the patch's code traced and with the patch reverted: the
release within the tolerance is taken only on test_fillet_rolled_end_cut's
body with its slot 1.06 to 1.15 times as wide (31 of 103 variants), whose
rim rounding fails with and without the patch; no other of the OCCT-only
geometry tests' bodies has a step land on the tangency. Verified on the
design's replayed body only, a few micrometres off the stored one
(core/import/docs/f3d-rounds-3.md).

## 0908

[0908-chfi3d-overflow-start-sampled-finer-where-none-is-found.patch](../opencascade/0908-chfi3d-overflow-start-sampled-finer-where-none-is-found.patch)

Test: none, because no synthetic body reached its case (mitcad#1986).
Tried with the patch's code traced: about 100 bodies of the OCCT-only
geometry tests and variants of their dimensions sample the spine finely
where the coarse samples find no start, but no fine sample found one; a
step over a floor split into a strip wide enough for the ball's contact
along 0.4 of a spine 20 long, between two coarse samples, fails with and
without the patch. Verified on the design's replayed body only
(core/import/docs/f3d-rounds-3.md).

## 0909

[0909-chfi3d-rounding-vanishing-a-hair-short-of-the-vertex-it-rolls-into.patch](../opencascade/0909-chfi3d-rounding-vanishing-a-hair-short-of-the-vertex-it-rolls-into.patch)

Test: none, because no synthetic body reached its failure (mitcad#1986).
Tried with the patch's code traced and with it switched off: a lens end
rolling on both edges (test_fillet_lens_overflow), the port test of 0341
and 44 variants of test_fillet_rolled_end_cut's slot reach
ChFi3d_RollsIntoVertex, and each builds alike without the patch: their
walks reach the vertex. Verified on the design's replayed body only, where
the contacts met 0.005 before the vertex (core/import/docs/f3d-rounds-3.md).

## 0910

[0910-chfi3d-onsame-cap-from-the-contacts-point-on-the-prolonged-edge.patch](../opencascade/0910-chfi3d-onsame-cap-from-the-contacts-point-on-the-prolonged-edge.patch)

Test: geometry.port.0910
(geometry/tests/port/p0910-onsame-cap-at-the-contacts-crossing.cpp):
a pin of radius 3 on a wedge-shaped top whose sides are tangent to it,
1.1 rad from +x, its foot rounded with 0.3 and 0.5 up to the sides (the
blend nearly tangent to the face at the end, the cap rising slowly from
its edge): valid, one torus, the material added within 1.5e-5 of the
exact ring's (6.1e-6 and 3.1e-6); without the patch (reverted at the
port's tip) 6.6e-5 and 3.5e-5 off. The sides 0.7 rad from +x, rounded with
0.5, are the control (exact within 1e-7 either way). The original case's
cap crossing the edge (a wire intersecting itself) hangs on a contact
curve 1.3e-6 off its face; no synthetic body reproduced that crossing.

## 0911

[0911-chfi3d-onsame-end-where-the-face-at-the-end-goes-on-tangentially.patch](../opencascade/0911-chfi3d-onsame-end-where-the-face-at-the-end-goes-on-tangentially.patch)

Test: geometry/tests/test_fillet_tangent_end_face.cpp,
test_rounding_cut_by_a_face_going_on_tangentially_from_the_pin (ctest
geometry.fillet_tangent_end_face): a pin standing out of a wedge whose sides
are tangent to it, its foot rounded along its arc on the wedge's top: valid,
one torus, the material added the ring at the foot within the sides' planes
within 1e-6 (4.514 against 4.764 and invalid without the patch by its
documentation). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 1560, which changes the
same lines).

## 0920

[0920-chfi3d-radius-law-of-the-callers-along-a-contour.patch](../opencascade/0920-chfi3d-radius-law-of-the-callers-along-a-contour.patch)

Test: geometry/tests/test_dressup.cpp, test_fillet_spline_radius (ctest
geometry.suite.dressup): a block's edge rounded with a B-spline radius: the
material removed is 1 - pi/4 times the integral of the radius squared along
the edge, and each cross-section misses 1 - pi/4 times the radius there
squared, within 2e-3 (without the patch the contour has no radius). It
fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0930

[0930-chfi3d-rounding-riding-anothers-contact-line-against-it.patch](../opencascade/0930-chfi3d-rounding-riding-anothers-contact-line-against-it.patch)

Test: geometry/tests/test_fillet_ride_against.cpp,
test_rims_turning_opposite_ways_lower_first and
test_rims_turning_opposite_ways_upper_first (ctest
geometry.fillet_ride_against): a disc 2.5 thick whose rims' circles turn
opposite ways, rounded with 1.5 on both rims in either order: valid, the
volume the section's revolution has within 1e-6 (invalid without the patch
by its documentation). It fails without the patch at its place in the
chain: OCCT with the patches before it, without and with this one (shown
2026-11-21 by tools/occt-port-proof.py --in-chain, with the declarations
of 1662, 1701 carried, which add API the MitCad code uses).


## 0931

[0931-chfi3d-seam-run-on-to-a-corners-cut-past-its-end.patch](../opencascade/0931-chfi3d-seam-run-on-to-a-corners-cut-past-its-end.patch)

Test: geometry/tests/port/p0931-seam-run-on-to-a-corners-cut.cpp (ctest
geometry.port.0931): a roof whose ridge runs into a rod standing on it, the
rod's seam a B-spline curve on the line through the ridge's end at +y or at
-y, the ridge rounded with 1: valid, the material removed the blend's
section along the ridge less the rod within 1e-6; without the patch the
result is invalid and its volume about 213 mm3 off. The boundary cases
build the same with and without the patch: the seam away from the ridge,
and the seam left a line (which OCCT's own way prolongs).
geometry/tests/test_fillet_seam_run_on.cpp (ctest
geometry.fillet_seam_run_on), the rod sewn from a cylinder face whose seam
lies away from its surface's u = 0, fails without the patch as well.

## 0932

[0932-chfi3d-walk-cut-before-a-singular-section-ends-there.patch](../opencascade/0932-chfi3d-walk-cut-before-a-singular-section-ends-there.patch)

Test: none, because no synthetic body reaches a case where the patch
changes the result (mitcad#1986). Its condition (an end of the walk cut by
0077, on no arc) is reached at the walk's start by
test_fillet_lens_overflow's key rounded on both edges of its lens, and by a
plate whose top runs tangentially into a cylinder, cut by a plane 1.7 to 8
degrees from the top and the cut's edges rounded with 0.5; there the walk
is not taken up again, and the results are the same without the patch (56
sizes compared). A probe found no walk cut at its last end with that end
open (the design's case) in the geometry tests, in OCCT's blend and chamfer
DRAW groups, or in 81 sizes of a boss on a plate with a rod at its foot
whose own foot is rounded (the design's small torus). Verified on the
design's replayed body only.

## 0933

[0933-chfi3d-ends-joined-over-a-narrow-face-that-pokes-through-the-blend.patch](../opencascade/0933-chfi3d-ends-joined-over-a-narrow-face-that-pokes-through-the-blend.patch)

Test: geometry/tests/test_fillet_pierced.cpp,
test_post_foot_rounded_over_two_caps and
test_thin_post_foot_rounded_over_two_caps (ctest
geometry.suite.fillet_pierced): a post on a plate, the edge round its foot
broken by two caps that poke through its rounding of 0.5, posts of radius 1
and 0.8: valid, the rounded post with the caps fused within 2e-5 mm3, both
caps' lenses (invalid without the patch by its documentation). It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0940

[0940-chfi3d-rounding-over-a-narrow-face-cut-by-the-face-beyond-its-concave-edge.patch](../opencascade/0940-chfi3d-rounding-over-a-narrow-face-cut-by-the-face-beyond-its-concave-edge.patch)

Test: geometry/tests/test_fillet_narrow_cut.cpp,
test_key_rounded_up_to_end_walls (ctest geometry.fillet_narrow_cut): a key
in a spherical hollow, cut off by end walls before its side runs out, its
top edge rounded with 2: valid, the material taken off the corner outside
the rounding's cylinder inside the hollow within 1e-6 mm3 (invalid without
the patch by its documentation); test_key_rounded_over_its_side_in_a_hollow
and test_key_rounded_over_a_lower_side are the boundary cases, which build
without the patch as well. It fails without the patch at its place in the
chain: OCCT with the patches before it, without and with this one (shown
2026-11-21 by tools/occt-port-proof.py --in-chain, with the declarations
of 1662, 1701 carried, which add API the MitCad code uses).


## 0941

[0941-chfi3d-kpart-chain-crossings-in-the-period-after-the-gaps-start.patch](../opencascade/0941-chfi3d-kpart-chain-crossings-in-the-period-after-the-gaps-start.patch)

Test: geometry/tests/test_chamfer_overflow.cpp,
test_chamfer_of_a_boss_beyond_a_slanted_plate_corner (ctest
geometry.suite.chamfer_overflow): a boss under a plate corner with a slanted
side, its foot chamfered past the corner, the boss's seam at 120, 150, 180
and 300 degrees, 13 and 15 long: valid, the boss with the chamfer's cone cut
by the plate's outline within 1e-8 relative (invalid without the patch for
the seams from 120 to 180 degrees by its documentation; 300 degrees the
boundary case). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0942

[0942-shapefix-intersecting-wires-cut-reported-only-where-cut.patch](../opencascade/0942-shapefix-intersecting-wires-cut-reported-only-where-cut.patch)

Test: geometry/tests/test_shapefix.cpp, test_arcs_meeting_in_two_wires
(ctest geometry.suite.shapefix): a planar face of two wires whose arcs of
one circle meet end to end at a vertex the wires share, at three placements:
the repair of intersecting wires returns with nothing to repair (it never
returns without the patch by its documentation). Its ctest timed out
without the patch on 2026-11-20, but the run of the named test alone
selected no test (the runner's MITCAD_TEST_ONLY matches the guarded()
label, not the function's name; tools/occt-port-proof.py now maps one to
the other). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0950

[0950-chfi3d-roundings-consuming-the-face-between-them-meet-on-one-contact-edge.patch](../opencascade/0950-chfi3d-roundings-consuming-the-face-between-them-meet-on-one-contact-edge.patch)

Test: geometry/tests/test_fillet_consumed_strip.cpp (ctest
geometry.fillet_consumed_strip): windows in a ring wall 3 thick, each
window's floor and ceiling rounded with 1.5 on both edges: built, the
material taken within 2e-3 of the section's. Fails without the patch
(not done), done with it (mitcad#1986).

## 0951

[0951-chfi3d-rounding-ending-at-a-step-back-of-its-wall-closes-with-a-torus.patch](../opencascade/0951-chfi3d-rounding-ending-at-a-step-back-of-its-wall-closes-with-a-torus.patch)

Test: geometry/tests/test_fillet_step_end.cpp (ctest
geometry.fillet_step_end): a block's edge rounded up to a vertex where its
wall steps back by micrometres, the step below or above the edge, one rim
or both, as built or mirrored: valid, one quarter torus per rounding's
end, the material taken that of the rim's section. These fail without the
patch (invalid, or 2100 taken) and pass with it; the cases with the
body's faces in the reverse order and the second rounding run on across
the step pass only with 0962 (mitcad#1986).

## 0960

[0960-projlib-projection-boundary-bisection-stops-at-adjacent-parameters.patch](../opencascade/0960-projlib-projection-boundary-bisection-stops-at-adjacent-parameters.patch)

Test: geometry/tests/test_projection_boundary.cpp,
projection_crossing_plane_bounds (ctest geometry.projection_boundary): a
segment's normal projection onto a bounded plane, its parameters offset by
1 and by 1e6 so that no representable parameter lies at either crossing of
the plane's edges: the bracket ends at adjacent parameters and the
projected points lie on the plane. Without the patch the projection's
constructor does not return (DichExactBound). It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py).

## 0961

[0961-chfi3d-rounding-vanishing-where-its-walk-stopped-on-its-own-edge.patch](../opencascade/0961-chfi3d-rounding-vanishing-where-its-walk-stopped-on-its-own-edge.patch)

Test: geometry/tests/test_fillet_vanishing_own_edge.cpp,
test_rounding_vanishing_where_its_faces_come_tangent (ctest
geometry.fillet_vanishing_own_edge): the tower on a slab flush with its
side, the foot's torus moved 0.0002 to 0.001 off the side within its
edges' tolerance, the side's edge rounded with 0.3 up to the vertex where
the three faces are tangent: valid, the blend ending in a point there, the
vertices' tolerances below 0.01, the material taken within 0.5 % of the
exact body's; the port's notes record the fillet failing without the
patch. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 0962

[0962-chfi3d-step-end-torus-cut-on-its-direct-frame-and-only-at-a-recess.patch](../opencascade/0962-chfi3d-step-end-torus-cut-on-its-direct-frame-and-only-at-a-recess.patch)

Test: geometry/tests/test_fillet_step_end.cpp (ctest
geometry.fillet_step_end): test_rounding_ends_at_a_step_back_of_its_wall
with the body's faces in the reverse order (the shape invalid or the
fillet failing before), and test_second_rounding_runs_on_across_the_step
(the cylinder run on to the first rounding's torus, no torus of its own).
It fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 0970

[0970-chfi3d-chain-past-a-wall-corner-tighter-than-the-ball-vertex-blend-and-torus.patch](../opencascade/0970-chfi3d-chain-past-a-wall-corner-tighter-than-the-ball-vertex-blend-and-torus.patch)

Test: geometry/tests/test_fillet_tight_corner.cpp (ctest
geometry.fillet_tight_corner): a block's bottom outline rounded with a
radius larger than its vertical corners' rounding, the front wall square
to the bottom or leaning: valid, the vertex blend and torus at each
corner. Fails without the patch, passes with it (mitcad#1986).

## 0980

[0980-chfi3d-rounding-across-slight-creases-of-its-faces-at-one-section.patch](../opencascade/0980-chfi3d-rounding-across-slight-creases-of-its-faces-at-one-section.patch)

Test: geometry/tests/test_fillet_concave_crease.cpp,
test_rounding_over_a_concave_crease_of_its_side (ctest
geometry.fillet_concave_crease): a box's top front edges rounded with 1
and 0.5 where the front turns outward by 3 and 5 degrees about a slanted
crease, the edges given either way: valid, no edge tolerance above 1e-4,
the material taken within 0.5 % of the two edges' sections; the port's
notes record the fillet failing at a vertex without the patch. It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-21 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses). It covers StartSol's turn
about the crease only: the other four changes (StopChainsAtTurns, the
guide's stretch, KinkIntoEndFace, PerformSetOfSurfOnElSpine) have no
synthetic test, as no synthetic body reproduced the creases' micrometre
jumps at one section; they are verified on the design's body only (left,
mitcad#1986).


## 0990

[0990-chfi3d-rolled-end-cut-by-the-faces-at-the-end-past-the-balls-tangency.patch](../opencascade/0990-chfi3d-rolled-end-cut-by-the-faces-at-the-end-past-the-balls-tangency.patch)

Test: geometry/tests/test_fillet_rolled_end_cut.cpp (ctest
geometry.fillet_rolled_end_cut): a slot's end wall over a groove, the
groove's rim on the wall's strip rounded with 10 (rolling on the strip's
top edges), cut by the notch walls at both ends: built and valid. Fails
without the patch, passes with it (mitcad#1986).

## 1000

[1000-chfi3d-chamfer-across-a-slight-concave-crease-over-a-narrow-face-grown-faces-continued.patch](../opencascade/1000-chfi3d-chamfer-across-a-slight-concave-crease-over-a-narrow-face-grown-faces-continued.patch)

Test: geometry/tests/port/p1000-chamfer-across-a-concave-crease.cpp
(ctest geometry.port.1000): a prism's top of a plane and the extrusion of
a straight B-spline meeting at a concave crease of 2 or 4 degrees, the
chain of its edges with the front chamfered by 1: built, valid, the
chamfer's triangle along the chain (without the patch's crease change: not
built, the chamfer taken for a blend rolling on the crease). The boundary:
no crease, as stock. The narrow-face and grown-face changes have no port
test of their own (the design's body only).

## 1001

[1001-chfi3d-guide-stretch-only-where-the-spine-turns-at-the-vertex.patch](../opencascade/1001-chfi3d-guide-stretch-only-where-the-spine-turns-at-the-vertex.patch)

Test: none, because no synthetic body reached its failure (mitcad#1986).
The stretch this patch drops fails the walk where the next edge's analytic
piece starts a hair past a vertex of tangent edges, as the design's faces
split it. Tried with the patch's code traced and with the patch reverted:
the tower on a slab of test_fillet_vanishing_own_edge.cpp (0961's
synthetic case; the tower's corner 0.2 to 0.8, its foot 1.5 to 5, the
rounding 0.1 to 0.8, the foot's torus 0 to 0.001 off the side; 231 bodies)
and a bore with a round pocket at its rim drop the stretch, but each
builds alike with it (the material taken within 1e-5). Verified on the
design's replayed and stored bodies only, where the rounding fails with
0980 and without 1001.

## 1010

[1010-chfi3d-kpart-closed-rim-gap-round-to-its-own-first-edge.patch](../opencascade/1010-chfi3d-kpart-closed-rim-gap-round-to-its-own-first-edge.patch)

Test: geometry/tests/test_chamfer_rim_cutout.cpp,
test_rim_chamfered_over_a_pocket (ctest geometry.chamfer_rim_cutout): a
disc's rim of radius 85 in two arcs split where a pocket from below breaks
through its wall 1 under the top, chamfered 1 on the top and 2 down the
wall, either arc first and the seam at either corner: valid, the material
taken within 1e-6 of the body's part outside the chamfer's revolved
section, the pocket's ceiling cut back to 84.5 from the axis; the two-arc
chamfers fail without the patch (the port's notes). The rim as one closed
edge, which builds without the patch as well, is the boundary case beside
it. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1011

[1011-chfi3d-intersection-at-end-across-the-end-faces-seam-in-one-period.patch](../opencascade/1011-chfi3d-intersection-at-end-across-the-end-faces-seam-in-one-period.patch)

Test: none, because no synthetic body reached its case (mitcad#1986).
Tried with the patch's code traced: 1080 plates with a bore of radius 20
whose top rim is rounded with 0.5 or 1 where a round pocket (radius 3 or
6, 0.3 to 5 deep) cuts into it, before or after the pocket, the bore's
seam put at a pocket's side and 0.003 and 0.03 rad either side of it, and
the pocket's top rim rounded with 1 or 0.5. None shifts an end into the
other end's period: OCCT's contour runs on from the pocket's top edge
tangentially along its edges with the torus and the bore, so the torus is
never the face at the end. Earlier tries (a bore's rim cut by a pocket or
a slot, the pocket's or slot's rim rounded up to the torus) built or
failed alike with and without the patch. Verified on the design's replayed
and stored bodies only, where the seam end's rounding gives a body of
1e12 mm3 without it.

## 1020

[1020-chfi3d-kink-into-a-face-going-on-smoothly-into-the-end-face-also-at-a-pieces-start.patch](../opencascade/1020-chfi3d-kink-into-a-face-going-on-smoothly-into-the-end-face-also-at-a-pieces-start.patch)

Test: geometry/tests/test_fillet_crease_into_end_walls.cpp,
test_drafted_peg_rounded_into_a_block (ctest
geometry.fillet_crease_into_end_walls): a square peg drafted by 3, 4 and 5
degrees hanging from a plate into a block whose walls go on from its sides
at the creases and whose vertical corners are rounded with 0.4, the peg's
corner edges given either way and rounded with 0.5: valid, the block's
corner cylinders from its foot up past the creases, the material taken
within 1e-3 mm3 of the peg rounded alone with the block carried on up into
it; the port's notes record the fillet failing with 0980 and without this
patch. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1030

[1030-geomfill-guide-trihedron-ac-second-derivative-of-the-binormal.patch](../opencascade/1030-geomfill-guide-trihedron-ac-second-derivative-of-the-binormal.patch)

Test: geometry/tests/test_sweeps.cpp, test_sweep_frames (ctest
geometry.suite.sweeps.3): an 8 x 2 bar swept 50 along a line and turned a
quarter turn by an auxiliary spine, with curvilinear equivalence
(GuideTrihedronAC, this patch) and without it (the plane rule,
GuideTrihedronPlan, the other caller, unchanged): the volume 800 within
1e-7 and the end cap's extents the turned bar's. Without the patch the
curvilinear sweep held 784.9. It fails without the patch (shown 2026-11-20
by tools/occt-port-proof.py).

## 1040

[1040-shapeupgrade-unifysamedomain-signed-angle-to-a-reversed-axis.patch](../opencascade/1040-shapeupgrade-unifysamedomain-signed-angle-to-a-reversed-axis.patch)

Test: geometry/tests/test_merge_reversed_axis.cpp,
test_sector_behind_with_its_axis_reversed and
test_sector_ahead_with_its_axis_reversed (ctest
geometry.merge_reversed_axis): a quarter of a cylinder fused with a sector
before or after it mirrored top to bottom (its axis down, its frame
indirect), either first: the merge valid, one cylindrical face, the volume
kept. Without the patch the two faces stay apart wherever the other face's
X direction lies behind the reference face's (the sector behind with the
quarter first, the sector ahead with the sector first); the other two
orders, whose angle lies between 0 and pi, are the boundary cases the
patch leaves as they were. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1050

[1050-shapefix-self-intersecting-wire-edges-read-once.patch](../opencascade/1050-shapefix-self-intersecting-wire-edges-read-once.patch)

Test: geometry/tests/port/p1050-self-intersecting-wire-many-edges.cpp
(ctest geometry.port.1050): one crossing of a closed wire is split into 4
new edges at one vertex, two crossings far apart are both split (the edges
are read again after the first fix), a polygon without crossings is left as
it is, and a wire of 6 000 edges with one crossing is fixed within 6 s
(reading each pair's edges by number from the sequence grew with the cube
of the edges).

## 1060

[1060-chfi3d-under-anothers-ball-not-past-its-other-face.patch](../opencascade/1060-chfi3d-under-anothers-ball-not-past-its-other-face.patch)

Test: geometry/tests/test_fillet_corner_past_wall.cpp,
test_roundings_run_past_the_corner_with_occt_alone (and, through MitCad's
fillet, test_roundings_run_past_the_corner_by_name; ctest
geometry.fillet_corner_past_wall): a wall with a slot whose floor is flush
with a ledge's top, the slot floor's edge and the ledge's edge along the
wall rounded with 1 at the convex corner left sharp: valid, the material
added and each rounding's face against the two quarter cylinders running
on past the corner into each other. Without the patch 0700 drops the
ledge's stripe and its rounding is missing. It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py, reverted together with
1726, which changes the same lines).

## 1070

[1070-brepmesh-delabella-exact-signs.patch](../opencascade/1070-brepmesh-delabella-exact-signs.patch)

Test: geometry/io/tests/test_io.cpp (test_nearly_cocircular_planes,
mitcad#846: the face with the concave arc meshed at every radius of the
sweep; it crashed without the patch).

## 1080

[1080-brepmesh-delabella-exact-signs-in-place.patch](../opencascade/1080-brepmesh-delabella-exact-signs-in-place.patch)

Test: none, because its only effect is speed: the signs, and so the
triangulations, are 1070's, which test_nearly_cocircular_planes
(geometry/io/tests/test_io.cpp, ctest geometry.io) checks, and no test
bounds Delabella's time (cli.perf_holes_mesh's limit catches only a plane
gone to BRepMesh's default insertion, not the factor of two this patch
saves).

## 1081

[1081-brepmesh-face-checker-wire-boxes.patch](../opencascade/1081-brepmesh-face-checker-wire-boxes.patch)

Test: none for its time, because its only effect is speed and no test
bounds the checker's time (cli.perf_holes_mesh's limit catches only a
plane gone to BRepMesh's default insertion). The crossings it must keep
finding are checked by test_face_checker_wire_boxes
(geometry/io/tests/test_io.cpp, ctest geometry.io): a square with 64 holes
apart has no crossing segments, and with two holes that overlap each other
exactly their two edges cross.

## 1082

[1082-brepmesh-delabella-cocircular-start-beyond-any-contour-edge.patch](../opencascade/1082-brepmesh-delabella-cocircular-start-beyond-any-contour-edge.patch)

Test: geometry/io/tests/test_io.cpp, test_rectangular_planes (ctest
geometry.io; and cli.perf_holes_mesh, no plane of the design redone): a 10
mm cube, a 5 mm cube placed as the perf_holes design's notch walls and
four rectangles of the sweep that failed, meshed by both of the view's
Delabella tiers: every plane triangulated, its triangles covering its
boundary, none made again. Without the patch the test fails where long
double has 53 bits (MSVC, ARM) and passes with 64 (GCC and Clang on
x86-64), so its before/after run needs such a platform or a build whose
long double has 53 bits (mitcad#1986).

## 1090

[1090-chfi3d-sharp-edge-limited-only-by-a-common-point-on-it.patch](../opencascade/1090-chfi3d-sharp-edge-limited-only-by-a-common-point-on-it.patch)

Test: geometry/tests/test_chamfer_sharp_corner.cpp,
test_convex_and_concave_bevel_at_a_sharp_edge (ctest
geometry.chamfer_sharp_corner): both ends of a bracket, either edge first,
and the floor's whole top face: the corner within the bevels' reach, a few
thousand triangles at most, the ends' volumes equal; one end fails without
the patch (the port's notes). It fails without the patch (shown 2026-11-20
by tools/occt-port-proof.py, reverted together with 1801, 1803, which
change the same lines).

## 1100

[1100-chfi3d-two-corner-common-points-at-a-vertex-of-the-pivot.patch](../opencascade/1100-chfi3d-two-corner-common-points-at-a-vertex-of-the-pivot.patch)

Test: geometry/tests/test_dressup_takes_face.cpp,
test_tray_corner_with_occt_alone (ctest
geometry.suite.dressup_takes_face): a tray's corner chamfered and rounded
with OCCT's dressups alone, which failed in
TopOpeBRepDS_DataStructure::Point without the patch; and test_tray and
test_tray_rounded_all_round through MitCad's dressups: the tray's four
edges at their size, the volumes exact. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 1110

[1110-chfi3d-first-end-snapped-onto-a-closed-edges-vertex-on-a-periodic-face.patch](../opencascade/1110-chfi3d-first-end-snapped-onto-a-closed-edges-vertex-on-a-periodic-face.patch)

Test: geometry/tests/test_dressup_takes_face.cpp,
test_hole_rim_with_occt_alone (ctest geometry.suite.dressup_takes_face): a
blind hole's rim chamfered and rounded with 2 by OCCT alone, valid and
with the exact volume, failing without the patch (the port's notes); and
test_hole_rim_at_its_size through MitCad's dressups: at their size, no
info, the volumes within 1e-6. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py, reverted together with 1560, 1730,
which change the same lines).

## 1120

[1120-chfi3d-guide-wholly-past-an-end-of-the-spine-is-its-straight-extension.patch](../opencascade/1120-chfi3d-guide-wholly-past-an-end-of-the-spine-is-its-straight-extension.patch)

Test: geometry/tests/test_chamfer_end_against_chamfer.cpp,
test_chamfer_of_a_chain_ending_against_a_chamfer (ctest
geometry.chamfer_end_against_chamfer): a plate's chain chamfered from one
diagonal with OCCT alone: one contour of five edges, valid and closed,
symmetric about the plate's plane, the volume removed pinned; it fails
without the patch in TopoDS_Builder::Add (the port's notes). The other
caller: test_facade_chamfers_ending_against_a_chamfer, the same through
MitCad's chamfer and a corner of two chamfers. It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py, reverted together with
1440, 1601, 1790, which change the same lines).

## 1130

[1130-brepoffset-offsets-tangent-past-the-end-keep-the-branch-along-the-crease.patch](../opencascade/1130-brepoffset-offsets-tangent-past-the-end-keep-the-branch-along-the-crease.patch)

Test: geometry/tests/test_shell_loft_to_circle.cpp,
test_occt_shells_of_octagon_lofts and
test_occt_shells_of_a_square_loft_to_a_circle_of_radius_20 (ctests
geometry.shell_loft_to_circle.octagon_24_5_seam_0, octagon_24_5_seam_22_5,
octagon_21_7_seam_0, octagon_21_7_seam_22_5 and square_20):
octagon-to-circle lofts of radii 24.5 and 21.7, the seam on a side and on
a corner, shelled 0.5 to 3 mm with both ends removed, and a square to a
circle of radius 20 shelled 0.5 to 2 mm, with OCCT alone: valid single
solids, both ends open, the walls the thickness within 1e-6 mm; the port's
notes record every OCCT-only case failing without the patch. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted
together with 1190, 1480, which change the same lines).

## 1140

[1140-chfi3d-cut-to-end-past-the-vertex-along-a-tangent-edge.patch](../opencascade/1140-chfi3d-cut-to-end-past-the-vertex-along-a-tangent-edge.patch)

Test: geometry/tests/test_fillet_corners.cpp (ctest
geometry.suite.fillet_corners):
test_step_foot_rounded_where_a_bar_rounding_tangent_to_the_floor_ends_it,
the step beside the rounded bar (failing without the patch), and
test_step_foot_on_a_rounding_ended_by_a_rounding_tangent_to_it, beside a
notch rounded tangent to the block's rounding, both against the block
alone rounded less what lies in the bar's profile; and
test_tab_top_rounded_up_to_its_side_roundings_tangent_to_a_curved_wall, a
tab's top rounded concave up to its side roundings tangent to a curved
wall, against the material under the rounding's torus within the tab's
outline.

## 1160

[1160-brepoffset-images-meeting-along-a-tangential-edge-meet-where-they-cross-its-offset.patch](../opencascade/1160-brepoffset-images-meeting-along-a-tangential-edge-meet-where-they-cross-its-offset.patch)

Test: geometry/tests/test_offset_loft_circle_seam.cpp,
test_square_to_a_circle_seam_on_a_side and
test_octagon_to_a_circle_seam_on_a_side (ctest
geometry.offset_loft_circle_seam): a square to a circle of radius 15
offset 0.5 to 3 mm and of radius 14.142 offset 2 mm, the octagon to a
circle of radius 21.7 offset 0.5 to 3 mm, the seam on a side, closed
inward offsets with OCCT alone: valid single solids, the walls the
thickness within 1e-6 mm, the volume within bounds from the areas. The
port's notes record every case but radius 15 at 0.5 mm failing without the
patch (that one is the boundary case). It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 1170

[1170-chfi3d-cut-to-end-past-the-vertex-along-faces-meeting-on.patch](../opencascade/1170-chfi3d-cut-to-end-past-the-vertex-along-faces-meeting-on.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_round_a_corner_cut_by_a_wall_standing_across_it (ctest
geometry.suite.fillet_corners): a block lowered on one side of a wall
across its rounded corner, against the lower block alone rounded on the
far side of the wall's plane (failing without the patch).

## 1180

[1180-brepoffset-extended-edge-keeps-a-pcurve-on-its-curve-where-reprojection-fails.patch](../opencascade/1180-brepoffset-extended-edge-keeps-a-pcurve-on-its-curve-where-reprojection-fails.patch)

Test: geometry/tests/port/p1180-extended-edge-keeps-its-curve-on-a-face.cpp
(ctest geometry.port.1180): an edge from (0, 0, 0) to (10, 0, 0) made of
the line v = 0 on the plane z = 0 trimmed to u from -2 to 12 and on a
B-spline surface over u from -4 to 14, extended by ExtentEdge.
test_curve_kept_where_the_surfaces_part_beyond_the_edge: the B-spline is
that plane from u = 0 on and a ramp before it, so the rebuilt curve's
first point lies 0.485 mm off it and the projection fails; the extended
edge stays same-parameter with its tolerance 1e-7, its curve on the
B-spline on the 3D curve within 1e-6 mm over the edge's range.
The boundaries: test_curve_projected_where_the_surfaces_agree (the
B-spline flat, the projection succeeds) and
test_curve_not_kept_where_the_surfaces_part_within_the_edge (the ramp
ending at u = 5: not kept, the edge not left exact). It fails without the
patch (shown 2026-11-20 by tools/occt-port-proof.py). The loft offsets in
geometry/tests/test_offset_loft_circle_seam.cpp
(test_square_to_a_circle_of_radius_20_seam_on_a_side) pass without it.

## 1190

[1190-brepoffset-offsets-tangent-inside-keep-the-branch-and-its-continuation.patch](../opencascade/1190-brepoffset-offsets-tangent-inside-keep-the-branch-and-its-continuation.patch)

Test: geometry/tests/test_shell_loft_to_circle.cpp, test_occt_lean_in
(ctests geometry.shell_loft_to_circle.lean_in_8, lean_in_10 and
lean_in_14_1): a square to circles of radii 8, 10 and 14.1 shelled 0.5 to
3 mm with both ends removed, the volume against the one-end shells and the
closed offset; and geometry/tests/test_offset_loft_circle_seam.cpp,
test_lean_in_seam_on_a_side (ctest
geometry.offset_loft_circle_seam_lean_in): walls leaning in towards the
circle, closed inward offsets with OCCT alone, invalid with 1130 and 1160
alone, valid single solids of the seam-on-a-corner loft's volume with this
patch. The vertex tolerance:
test_octagon_to_a_circle_of_radius_24_5_seam_on_a_side. It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted together
with 1480, which changes the same lines).

## 1200

[1200-brepoffset-c2-extension-across-a-tangential-side.patch](../opencascade/1200-brepoffset-c2-extension-across-a-tangential-side.patch)

Test: geometry/tests/test_offset_loft_circle_seam.cpp,
test_square_to_a_circle_of_radius_20_seam_on_a_side at 3 mm and
test_octagon_to_a_circle_of_radius_24_5_seam_on_a_side at 1 and 2 mm
(ctest geometry.offset_loft_circle_seam): edges within 0.001 mm, the
volume that of the seam-on-a-corner loft's offset within 1e-5 (3e-5 for
the octagon); the port's notes record the square at 3 mm failing without
the patch on the edges. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1210

[1210-brepfilletapi-rounding-over-slot-mouths-touching-the-top-along-a-crest.patch](../opencascade/1210-brepfilletapi-rounding-over-slot-mouths-touching-the-top-along-a-crest.patch)

Test: geometry/tests/port/p1210-slot-mouths-on-a-rounded-lip.cpp (ctest
geometry.port.1210): a lip of radius 93.5, its lower outer edge rounded
with 5, eight fins 1.5 thick standing out 1.5 round it, each one's top a
cylinder of radius 0.75 whose crest touches the rim at one point; the rim
rounded with 2.5: built, valid, one solid, taking off the rounding's
section round the rim and at most 5 % more (without the patch: not
built). The boundary: rounded with 0.5 and 0.7, smaller than the fins'
tops: not a mouth, OCCT's corners as before.

## 1220

[1220-chfi3d-ball-pivots-about-a-crease-at-the-end.patch](../opencascade/1220-chfi3d-ball-pivots-about-a-crease-at-the-end.patch)

Test: geometry/tests/test_fillet_corners.cpp,
test_rounding_pivots_about_a_crease_over_a_sliver (ctest
geometry.suite.fillet_corners): a bar with a concave arc meeting it with a
small overlap and its rim rounded, the end face's outline rounded (no
result without the patch).

## 1230

[1230-chfi3d-rolls-before-a-blend-curving-away-as-fast-as-the-ball.patch](../opencascade/1230-chfi3d-rolls-before-a-blend-curving-away-as-fast-as-the-ball.patch)

Test: geometry/tests/test_fillet_roll_over_blend.cpp,
test_rounding_rolls_on_the_far_edges and
test_rounding_rolls_on_the_far_edges_other_version (ctest
geometry.fillet_roll_over_blend): the cases fillet-roll-over-blend and
fillet-roll-over-blend-2, the inner rim rounded with OCCT alone: valid, of
the expected volume and faces, within 2 um of the stored body round the
rim; the port's notes record it failing without the patch. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted
together with 0173, 1370, 1430, 1580, which change the same lines). The
test reads a stored case (MITCAD_GEOMETRY_CASES), not a synthetic body: a
synthetic test is still wanted (mitcad#1986).

## 1240

[1240-chfi3d-short-end-walked-on-until-both-contacts-leave.patch](../opencascade/1240-chfi3d-short-end-walked-on-until-both-contacts-leave.patch)

Test: geometry/tests/test_fillet_step_corner.cpp,
test_synthetic_corner_occt (ctest geometry.fillet_step_corner): a
synthetic step corner rounded with OCCT alone at 0.5, 0.75 and 1 against
the body of planes (without the patch 0.75 folds at the top vertex and 1
is invalid); and test_synthetic_corner, the same through MitCad's fillet,
also after its floor is rounded. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py, reverted together with 1430, 1580,
which change the same lines).

## 1270

[1270-shapefix-shell-closed-shell-found-as-faces-are-added.patch](../opencascade/1270-shapefix-shell-closed-shell-found-as-faces-are-added.patch)

Test: none, because its only effect is speed: the shell is found closed at
the same face as before (the same test of the edges used an odd number of
times, kept as the faces are added), and no test bounds the time. Its
results are those of the face merge's tests and of
geometry.join_many_bodies (the union of a reported design's 257 bodies,
MITCAD_MITCAD_REPORTED), whose results are OCCT's without the patch.

## 1280

[1280-bopalgo-stick-vertices-of-face-pairs-by-an-index.patch](../opencascade/1280-bopalgo-stick-vertices-of-face-pairs-by-an-index.patch)

Test: geometry/tests/port/p1280-stick-vertices-many-bodies.cpp (ctest
geometry.port.1280): the union of 48 stars of 40 square pyramids whose
apexes meet (37 440 VV interferences, about 600 000 pairs of faces) and two
overlapping boxes is valid, 1921 solids with the volume of its parts, its
intersections within 25 s (the scan of every interference for each pair of
faces grew with their square: 49 s without the patch, 7.5 s with it); a row of 12 touching boxes, each pierced by
a cylinder, is one valid solid with the volume of its parts;
geometry/tests/test_join_many_bodies.cpp (results).

## 1281

[1281-brepclass3d-edge-faces-mapped-only-where-the-line-meets-an-edge.patch](../opencascade/1281-brepclass3d-edge-faces-mapped-only-where-the-line-meets-an-edge.patch)

Test: none, because its only effect is speed: the edge-to-faces map is
made the first time it is read instead of for every point, the
classification the same, and no test bounds its time. Its results are
those of geometry.classifier_far_plane and geometry.join_many_bodies,
OCCT's without the patch.

## 1282

[1282-brepclass3d-face-intersectors-made-beside-each-other.patch](../opencascade/1282-brepclass3d-face-intersectors-made-beside-each-other.patch)

Test: geometry/tests/test_classifier_pool_joins.cpp (joins with the
classifier's intersectors made beside each other, on several threads at
once, mitcad#1553). The speed itself: none, because the gain is the
machine's cores (a parallel loop over the faces); no bound holds on a
machine with one.

## 1283

[1283-intcurvesface-only-points-in-range-classified.patch](../opencascade/1283-intcurvesface-only-points-in-range-classified.patch)

Test: none, because its only effect is speed: the points kept are the same
(those in the segment's range, now the only ones classified), and no test
bounds the time. Its results are those of geometry.classifier_far_plane
and geometry.join_many_bodies, OCCT's without the patch.

## 1284

[1284-bopalgo-buildersolid-solid-edges-mapped-once-for-its-holes.patch](../opencascade/1284-bopalgo-buildersolid-solid-edges-mapped-once-for-its-holes.patch)

Test: none, because its only effect is speed: the solid's edges are mapped
once for all the holes tried in it instead of once per hole, the holes
placed the same, and no test bounds the time. Its results are those of
geometry.join_many_bodies (76 shells, the cavities placed), OCCT's without
the patch.

## 1285

[1285-brepclass3d-point-classified-along-fixed-lines-once-the-segments-run-out.patch](../opencascade/1285-brepclass3d-point-classified-along-fixed-lines-once-the-segments-run-out.patch)

Test: geometry/tests/test_classifier_far_plane.cpp,
test_point_in_the_plane_of_a_far_face and test_block_with_the_two_cavities
(ctest geometry.classifier_far_plane): a thin pointed cavity whose bottom
face, last in its shell, lies in the plane of a box-shaped cavity's bottom
beyond its point: points of that bottom classify IN the pointed cavity's
solid (OUT without the patch), points inside it OUT, and the checker
accepts the block (BRepCheck_SubshapeNotInShape without the patch); and
test_point_in_the_plane_of_a_flat_shell and test_cut_by_a_flat_shell, the
boundary of the fixed-line rule: points in a flat shell's plane outside it
classify OUT, and a pocketed block cut by it keeps its volume. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1290

[1290-chfi3d-cut-to-end-past-the-vertex-not-on-a-face-closed-round-its-axis.patch](../opencascade/1290-chfi3d-cut-to-end-past-the-vertex-not-on-a-face-closed-round-its-axis.patch)

Test: geometry/tests/test_fillet_tangent_end_face.cpp,
test_rounding_of_a_pin_on_a_plate_end_round_most_of_it (ctest
geometry.fillet_tangent_end_face): the pin on a plate's end whose seam
runs along a side at V2: valid, one torus,
the material added within 1e-6 of the ring at the foot within the sides'
planes (without the patch: not valid, two tori).

## 1300

[1300-chfi3d-concave-crease-beyond-judged-at-the-edge.patch](../opencascade/1300-chfi3d-concave-crease-beyond-judged-at-the-edge.patch)

Test: geometry/tests/test_fillet_fin_top_creases.cpp (ctest
geometry.fillet_fin_top_creases; with patch 1301; without this patch the
rounding fails on both contours).

## 1301

[1301-chfi3d-walk-ends-where-a-contact-reaches-the-next-analytic-piece.patch](../opencascade/1301-chfi3d-walk-ends-where-a-contact-reaches-the-next-analytic-piece.patch)

Test: geometry/tests/test_fillet_fin_top_creases.cpp, the rounding of a
reported fin's top across creases of 1.4 and 2.2 degrees: built and closed,
the stored body after it on the result within 0.01 mm (with patch 1300
alone the result has an edge on one face only).

## 1302

[1302-chfi3d-narrow-parts-pieces-generated-by-their-spine-edges.patch](../opencascade/1302-chfi3d-narrow-parts-pieces-generated-by-their-spine-edges.patch)

Test: geometry/tests/test_fillet_fin_top_creases.cpp, a reported fin's top
chamfered over side strips narrower than the chamfer: every chamfer face is
generated by a contour edge (five of ten without the patch).

## 1310

[1310-chfi3d-kpart-blend-runs-past-the-end-where-the-end-face-goes-on-tangentially.patch](../opencascade/1310-chfi3d-kpart-blend-runs-past-the-end-where-the-end-face-goes-on-tangentially.patch)

Test: geometry/tests/test_fillet_fin_end.cpp, the reported fin's top
rounded up to its end face: about the fin's end the result lies on the
stored body within 0.002 mm both ways (0.011 off without the patch).

## 1311

[1311-chfi3d-onsame-end-walked-on-past-the-end-of-an-extruded-stretch.patch](../opencascade/1311-chfi3d-onsame-end-walked-on-past-the-end-of-an-extruded-stretch.patch)

Test: geometry/tests/test_fillet_fin_end.cpp, the reported fin's end
rounded along its sides on the body MitCad builds: the rounding builds,
closed, and the stored body after it lies on the result within 0.01 mm
round the end (the rounding fails without the patch).

## 1320

[1320-blend-walking-vanishing-end-keeps-the-walk-parameter.patch](../opencascade/1320-blend-walking-vanishing-end-keeps-the-walk-parameter.patch)

Test: geometry/tests/test_fillet_vanishing_side.cpp, the reported plate's
sides rounded on the body MitCad builds: the result is valid and its faces
lie on the stored body after the rounding within 0.01 mm (invalid without
the patch, the faces' wires crossing at both vanishing ends).

## 1330

[1330-chfi3d-onsame-prolongation-along-a-seam-not-split-at-its-start.patch](../opencascade/1330-chfi3d-onsame-prolongation-along-a-seam-not-split-at-its-start.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the boss's foot rounded
with 1, 3 and 6 with the cylinder's seam at either vertex and on the body
MitCad's sketch and extrusions build (MITCAD_GEOMETRY_CASES): valid, the
material added as the exact ring between the sides within 1e-6 of it.

## 1331

[1331-chfi3d-onsame-opposite-contact-ending-on-the-prolonged-edge-cuts-it.patch](../opencascade/1331-chfi3d-onsame-opposite-contact-ending-on-the-prolonged-edge-cuts-it.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the plate's top edge
rounded with 1, 3 and 6 with the cylinder's seam at either vertex and on
the body MitCad's sketch and extrusions build (MITCAD_GEOMETRY_CASES):
valid, the material removed as the exact one within 1e-6 of it.

## 1332

[1332-chfi3d-periodic-contact-end-kept-at-its-end-of-a-whole-period.patch](../opencascade/1332-chfi3d-periodic-contact-end-kept-at-its-end-of-a-whole-period.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the boss's foot rounded
with 1, 3 and 6 on the body MitCad's sketch and extrusions build
(MITCAD_GEOMETRY_CASES): valid, the material added as the exact one within
1e-6 of it.

## 1340

[1340-chfi3d-rounding-rides-on-a-part-of-another-contact.patch](../opencascade/1340-chfi3d-rounding-rides-on-a-part-of-another-contact.patch)

Test: geometry/tests/test_fillet_boss_foot_rim.cpp, test_seam_on_the_top,
test_seam_at_the_foot_end and test_seam_below_the_top (ctest
geometry.fillet_boss_foot_rim): bars with a coaxial boss (height 2 with
radius 1, 2.5 with 1.25), the cylinder's seam on the top, at either end of
the foot and below the top, the boss's foot and rim rounded: valid and
closed, the volume continuing the smaller radii's within 2e-5 mm3, the
cylinder's area that of the bar's top from the rim's contact on; the
port's notes record the fillet failing without the patch, and the smaller
radii, which build without it, are the boundary cases. It fails without
the patch at its place in the chain: OCCT with the patches before it,
without and with this one (shown 2026-11-21 by tools/occt-port-proof.py
--in-chain, with the declarations of 1662, 1701 carried, which add API the
MitCad code uses).


## 1350

[1350-chfi3d-rounding-over-a-slight-concave-crease-cut-by-the-face-beyond.patch](../opencascade/1350-chfi3d-rounding-over-a-slight-concave-crease-cut-by-the-face-beyond.patch)

Test: geometry/tests/test_fillet_fin_top_creases.cpp,
test_transitions_cut_by_their_pieces, on the case `fin-top-chamfer-rounding`
of MITCAD_GEOMETRY_CASES (with 1351 and 1352).

## 1351

[1351-chfi3d-splitkpart-last-end-keeps-its-pieces-as-the-first.patch](../opencascade/1351-chfi3d-splitkpart-last-end-keeps-its-pieces-as-the-first.patch)

Test: geometry/tests/test_fillet_fin_top_creases.cpp,
test_transitions_cut_by_their_pieces (with 1350 and 1352).

## 1352

[1352-chfi3d-kpart-past-end-piece-one-face-with-the-end-piece.patch](../opencascade/1352-chfi3d-kpart-past-end-piece-one-face-with-the-end-piece.patch)

Test: geometry/tests/test_fillet_fin_top_creases.cpp,
test_transitions_cut_by_their_pieces (with 1350 and 1351): the rounding has
the stored body's faces.

## 1370

[1370-chfi3d-roll-over-a-sliver-past-the-seam-of-the-other-contacts-face.patch](../opencascade/1370-chfi3d-roll-over-a-sliver-past-the-seam-of-the-other-contacts-face.patch)

Test: geometry/tests/test_fillet_roll_over_blend.cpp,
test_rounding_turns_past_the_seam and
test_rounding_turns_past_the_seam_other_version (ctest
geometry.fillet_roll_over_blend): the cases fillet-roll-over-seam and
fillet-roll-over-seam-2, the rim rounded with OCCT alone against the
stored body after it; the port's notes record it failing without the
patch. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py). The test reads a stored case
(MITCAD_GEOMETRY_CASES), not a synthetic body: a synthetic test is still
wanted (mitcad#1986).

## 1380

[1380-chfi3d-concave-chain-through-a-corner-tighter-than-the-ball-closed-by-the-corner-s-own-ball.patch](../opencascade/1380-chfi3d-concave-chain-through-a-corner-tighter-than-the-ball-closed-by-the-corner-s-own-ball.patch)

Test: geometry/tests/test_fillet_three_face_corner.cpp,
test_radius_of_the_reported_design and test_other_radii (ctest
geometry.fillet_three_face_corner): a synthetic rod and wall as the
case's, rounded with 3, 2 and 4: at 3 the corner's points, the strip's and
the triangle's areas and the material added are the stored body's; the
port's notes record each failing without the patch. It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-21 by tools/occt-port-proof.py
--in-chain, with the declarations of 1662, 1701 carried, which add API the
MitCad code uses).

## 1381

[1381-chfi3d-wide-surface-of-a-trimmed-surface-is-its-basis.patch](../opencascade/1381-chfi3d-wide-surface-of-a-trimmed-surface-is-its-basis.patch)

Test: geometry/tests/test_fillet_three_face_corner.cpp,
test_rounding_over_a_trimmed_torus (ctest
geometry.fillet_three_face_corner): the case fillet-trimmed-torus, the
replay's body before its key's top is rounded: valid and closed; the
port's notes record its ends failing without the patch. It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py). The test reads a
stored case (MITCAD_GEOMETRY_CASES), not a synthetic body: a synthetic
test is still wanted (mitcad#1986).

## 1390

[1390-blendfunc-constrad-centre-picks-the-ball-where-the-mid-point-lies-on-the-guides-axis.patch](../opencascade/1390-blendfunc-constrad-centre-picks-the-ball-where-the-mid-point-lies-on-the-guides-axis.patch)

Test: geometry/tests/test_fillet_ball_twice_arc.cpp, a pocket whose floor
meets concave arcs of 0.4, rounded with 0.8 (and 0.79999, 0.80001) by
OCCT's fillet alone and by MitCad's, and the reported body (a case of
MITCAD_GEOMETRY_CASES): the rounding builds at exactly 0.8, valid, without
MitCad's 0.1 % smaller retry, and on the pocket it lies within 1e-4 mm of
the roundings at 0.79999 and 0.80001 (6e-6 mm measured). Without the
patch OCCT's fillet is not done at 0.8 (one faulty contour).

## 1400

[1400-chfi3d-convex-and-concave-roundings-crossing-before-a-smooth-common-end-overlap.patch](../opencascade/1400-chfi3d-convex-and-concave-roundings-crossing-before-a-smooth-common-end-overlap.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the plate's top edge
and the boss's foot rounded together with 1, 3 and 6 (and with the boss's
top edge) on the synthetic bodies with the cylinder's seam at either
vertex and on the body MitCad's sketch and extrusions build
(MITCAD_GEOMETRY_CASES): OCCT's fillet reports the overlap with the two
faulty contours (an invalid result without the patch);
geometry/tests/test_chamfer_sharp_corner.cpp, the floor and wall case
with a sharp edge, still built together.

## 1401

[1401-chfi3d-vanishing-end-on-a-periodic-faces-seam-kept-in-the-contacts-period.patch](../opencascade/1401-chfi3d-vanishing-end-on-a-periodic-faces-seam-kept-in-the-contacts-period.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the plate's top edge
and the boss's foot rounded together with 1 (the convex one first, the
concave one on its result, as MitCad's fillet and OCCT's fillet one after
the other build them) on the synthetic bodies and on the case of
MITCAD_GEOMETRY_CASES: valid, the volume the one after the other gives;
36 checks fail without the patch.

## 1402

[1402-chfi3d-end-walked-into-a-vanishing-end-taken-for-it-at-any-radius.patch](../opencascade/1402-chfi3d-end-walked-into-a-vanishing-end-taken-for-it-at-any-radius.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the plate's top edge
and the boss's foot rounded together with 3 and 6 on the synthetic bodies
and on the case of MITCAD_GEOMETRY_CASES: no face of the result smaller
than 1e-3 mm2; 24 checks fail without the patch.

## 1410

[1410-geomfill-constrainedfilling-field-not-judged-where-it-vanishes.patch](../opencascade/1410-geomfill-constrainedfilling-field-not-judged-where-it-vanishes.patch)

Test: geometry/tests/test_fillet_ball_twice_arc.cpp, test_case_body (ctest
geometry.fillet_ball_twice_arc): the case ball-twice-arc-rounding, the
body MitCad builds and the stored state, rounded at 0.79999, 0.8 and
0.80001: the area of the B-spline faces round each 0.4 arc the same within
1e-3 mm2 (the two endings differ by 0.06), the material added at 0.8
within 1e-3 mm3 of that at both radii beside it; without the patch the
area differs at one arc or the other (the port's notes). It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py). The test reads a
stored case (MITCAD_GEOMETRY_CASES), not a synthetic body: a synthetic
test is still wanted (mitcad#1986). The synthetic pocket of
test_pocket_floor_rounded checks the material added only.

## 1420

[1420-chfi3d-strip-edge-rolled-on-past-its-end-cut-by-a-transition-piece.patch](../opencascade/1420-chfi3d-strip-edge-rolled-on-past-its-end-cut-by-a-transition-piece.patch)

Test: geometry/tests/test_fillet_fin_end_strips.cpp, on the case
`fin-end-strips` of MITCAD_GEOMETRY_CASES.

## 1430

[1430-chfi3d-ball-rolled-on-a-convex-edge-into-the-end-face-cut-from-its-turn.patch](../opencascade/1430-chfi3d-ball-rolled-on-a-convex-edge-into-the-end-face-cut-from-its-turn.patch)

Test: geometry/tests/test_fillet_end_edge_turn.cpp, on the case
`notch-lip-corners` of MITCAD_GEOMETRY_CASES.

## 1440

[1440-chfi3d-walk-guided-along-the-balls-centres-where-the-spine-folds.patch](../opencascade/1440-chfi3d-walk-guided-along-the-balls-centres-where-the-spine-folds.patch)

Test: geometry/tests/test_fillet_acute_turn.cpp,
test_rounding_round_the_foot (ctest geometry.fillet_acute_turn): a
synthetic plate, rail and end wall rounded at radii 1, 1.5 and 1.9: valid,
closed, the walked face on the ball; the port's notes record one faulty
contour at each radius without the patch. test_reported_body does the same
on the case acute-concave-turn. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py, reverted together with 1601, 1790,
which change the same lines).

## 1460

[1460-chfi3d-end-crossing-of-a-periodic-edge-taken-in-the-edges-period.patch](../opencascade/1460-chfi3d-end-crossing-of-a-periodic-edge-taken-in-the-edges-period.patch)

Test: geometry/tests/test_fillet_end_reversed_faces.cpp, test_pieces_alike
(ctest geometry.fillet_end_reversed_faces): the case
fillet-end-on-reversed-faces, the piece of each body about the end (9
faces) rounded: both closed and valid, with as many faces, the same volume
and on each other within 1e-5 mm; without the patch MitCad's piece is
invalid and 0.51 mm3 short (the port's notes). It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py). The test reads a stored
case (MITCAD_GEOMETRY_CASES): a synthetic body needs an edge curve whose
range runs past its period's end with a non-periodic p-curve beside it, as
the import's bodies come (left, mitcad#1986).

## 1470

[1470-chfi3d-periodic-contact-endpoints-snapped-before-splitting.patch](../opencascade/1470-chfi3d-periodic-contact-endpoints-snapped-before-splitting.patch)

Test: geometry/tests/test_fillet_boss_foot_rim.cpp, test_seam_on_the_top,
test_seam_at_the_foot_end and test_seam_below_the_top (ctest
geometry.fillet_boss_foot_rim), their seven configurations: valid, closed,
the volume within 2e-5 mm3 and the areas as for 1340. Without the patch
two of them come out invalid on macOS (an unorientable torus face, a wrong
volume), so its before/after run needs that platform (mitcad#1986). The
neighbours: geometry.fillet_ride_against and the periodic-seam and
crossing-contact cases of geometry.suite.fillet_results.

## 1480

[1480-chfi3d-and-brepoffset-use-current-occt-apis.patch](../opencascade/1480-chfi3d-and-brepoffset-use-current-occt-apis.patch)

Test: none, because it is a build-only port change: it removes an unused
binding, names GC_MakeSegment2d instead of its deprecated alias and copies
a returned knot array before reparametrising it, with the same results;
its check is the warning-free build of the three translation units
(third_party/vcpkg-ports/docs/compiler-compatibility-1480.md), not a
geometric test.

## 1490

[1490-chfi3d-walk-back-to-the-spines-first-end-stepped-by-its-own-stretch.patch](../opencascade/1490-chfi3d-walk-back-to-the-spines-first-end-stepped-by-its-own-stretch.patch)

Test: geometry/tests/test_fillet_mitre_same_radius.cpp,
test_vertical_edge_through_the_mitre (ctest
geometry.fillet_mitre_same_radius): a box's top edges rounded with 1 at
each corner, then the vertical edge and the mitre with 1, each edge given
first, each way round, on the box and on the box mirrored about its middle
height so that its vertical edges run down: valid, the material taken the
vertical edge's rounding and the mitre's corner less the ball's eighth
within 1e-4; the port's notes record three corners of the mirrored box
failing without the patch, the unmirrored box is the boundary case. It
fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1500

[1500-chfi3d-convex-chain-into-a-mitre-of-tighter-roundings-closed-by-their-balls-torus.patch](../opencascade/1500-chfi3d-convex-chain-into-a-mitre-of-tighter-roundings-closed-by-their-balls-torus.patch)

Test: geometry/tests/test_fillet_convex_mitre.cpp,
test_vertical_edge_into_the_mitre, test_top_mitre_alone and
test_corner_face_named (ctest geometry.fillet_convex_mitre): a block on a
plate, its foot rounded with 1.5 and its top with 2.5, each vertical edge
rounded with 3, 4 and 6, each way round: valid, one torus of area rk phi
(rho pi / 2 + rk), the material taken at the top corner the formula's
within 1e-4; the block with only its top rounded, rounded with 3; MitCad's
fillet names every face and edge. The port's notes record each part
failing without the patch. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1520

[1520-blendfunc-constrad-ball-staying-put-between-tubes-walked-in-the-guides-normal-plane.patch](../opencascade/1520-blendfunc-constrad-ball-staying-put-between-tubes-walked-in-the-guides-normal-plane.patch)

Test: geometry/tests/test_fillet_stationary_ball.cpp,
test_top_rim_through_the_mitres and test_both_rims_on_the_half_lid (ctest
geometry.fillet_stationary_ball; with 1521): a lid of 23 cut by a plane,
the flat side's edges rounded with 1 and its top rim rounded with 1
through both corners' mitres, and the lid's half with its cone and post,
both rims rounded: valid, each corner one new face on the ball's sphere
within 1e-4, the top corner's area pi / 2 + asin(1 / 22) within 2e-3; the
port's notes record each rounding failing without 1520 and 1521. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted
together with 1523, 1760, which change the same lines).

## 1521

[1521-chfi3d-ball-staying-put-at-a-plane-walked-its-point-contact-along-no-edge.patch](../opencascade/1521-chfi3d-ball-staying-put-at-a-plane-walked-its-point-contact-along-no-edge.patch)

Test: geometry/tests/test_fillet_stationary_ball.cpp,
test_top_rim_through_the_mitres and test_both_rims_on_the_half_lid (ctest
geometry.fillet_stationary_ball; with 1520): the lid's top rim rounded
through both corners' mitres, the ball touching the top at one point:
valid, each corner one new face on the ball's sphere within 1e-4; the
port's notes record each rounding failing without 1520 and 1521. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1522

[1522-chfi3d-walked-blend-split-only-where-its-contacts-meet.patch](../opencascade/1522-chfi3d-walked-blend-split-only-where-its-contacts-meet.patch)

Test: geometry/tests/test_fillet_stationary_ball.cpp (each corner one face,
the case's result with the stored body's faces).

## 1523

[1523-blendfunc-constrad-ball-staying-put-between-tubes-within-a-tolerance.patch](../opencascade/1523-blendfunc-constrad-ball-staying-put-between-tubes-within-a-tolerance.patch)

Test: geometry/tests/port/p1523-still-ball-tolerance.cpp (ctest
geometry.port.1523): half a lid of radius 23 whose flat side's edges are
rounded with 1, the rounding along its top replaced by a fitted B-spline
tube whose section's radius ripples by 6e-6 or 1e-5; the top rim rounded
with 1 through the mitres, where its ball stays put: built, valid, taking
off what it takes off on the unrippled tube (without the patch: not
built). The boundary: the tube fitted without a ripple, as before.

## 1530

[1530-chfi3d-walk-onto-a-tight-tangent-face-at-the-end-rolls-on-cut-to-a-point.patch](../opencascade/1530-chfi3d-walk-onto-a-tight-tangent-face-at-the-end-rolls-on-cut-to-a-point.patch)

Test: geometry/tests/test_fillet_tight_tangent_end.cpp,
test_ends_cut_by_the_rims (ctest geometry.fillet_tight_tangent_end): the
case hub-foot-tight-rim-ends, its nine edges rounded with 1: valid and
closed, the material added the stored body's within 0.5 %, on the stored
body and back within 0.01 mm about both holes, its four ends at vertices
of the result within 0.01 mm; the port's notes record the contour failing
without the patch. The checks of each end's face, which 1540 added to the
same function, are its own test function since mitcad#2310 (at 1530's
place the test failed with 1530 too, on the end face's area). It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, with the declarations of 1662, 1701
carried, which add API the MitCad code uses). The test reads a stored case
(MITCAD_GEOMETRY_CASES): OCCT's fillet cannot make the earlier roundings
of a hole's rim that touches the hub, so no synthetic body has been built
(left, mitcad#1986).

## 1540

[1540-chfi3d-tight-tangent-end-walked-and-cut-pieces-one-face.patch](../opencascade/1540-chfi3d-tight-tangent-end-walked-and-cut-pieces-one-face.patch)

Test: geometry/tests/test_fillet_tight_tangent_end.cpp,
test_end_faces_as_stored (ctest geometry.fillet_tight_tangent_end): on the
case hub-foot-tight-rim-ends rounded as for 1530, each end's face has the
stored body's area within 1 %, and the result the stored body's faces
(a function of its own since mitcad#2310; before, these checks were part
of 1530's test function). It fails without the patch (shown 2026-11-23 by
tools/occt-port-proof.py, reverted together with 1700, which changes the
same lines).

## 1560

[1560-chfi3d-rim-contact-split-where-it-runs-along-a-foot-roundings-edge.patch](../opencascade/1560-chfi3d-rim-contact-split-where-it-runs-along-a-foot-roundings-edge.patch)

Test: geometry/tests/test_fillet_rim_down_to_foot.cpp
(geometry.fillet_rim_down_to_foot).

## 1570

[1570-chfi3d-point-end-on-an-edge-at-the-vertex-runs-the-seam-on.patch](../opencascade/1570-chfi3d-point-end-on-an-edge-at-the-vertex-runs-the-seam-on.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the plate's top edge
picked at its other side (y = -25) rounded with 1, 3 and 6, alone and with
the boss's top edge, on the synthetic bodies and on the body MitCad's UI
builds from a slot and a circle (MITCAD_GEOMETRY_CASES): valid, the
material removed as the exact one within 1e-6 of it.

## 1571

[1571-chfi3d-kpart-cut-end-on-a-periodic-face-in-the-period-of-its-other-end.patch](../opencascade/1571-chfi3d-kpart-cut-end-on-a-periodic-face-in-the-period-of-its-other-end.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the plate's top edge
picked at its other side rounded with 1, 3 and 6 on the synthetic body
whose seam runs up at the side picked first (y = 25).

## 1572

[1572-chfi3d-kpart-cut-piece-on-the-end-edge-one-face-with-its-rest.patch](../opencascade/1572-chfi3d-kpart-cut-piece-on-the-end-edge-one-face-with-its-rest.patch)

Test: geometry/tests/test_fillet_boss_tangent.cpp, the plate's top edge
picked at its other side: the rounding of that edge one face named after
it.

## 1580

[1580-chfi3d-blend-run-on-past-the-end-over-both-faces-cut-by-the-faces-round-the-end.patch](../opencascade/1580-chfi3d-blend-run-on-past-the-end-over-both-faces-cut-by-the-faces-round-the-end.patch)

Test: geometry/tests/test_fillet_torus_side_ends.cpp, test_reported_body
(ctest geometry.fillet_torus_side_ends): on the stored case
`fillet-torus-side-ends` of MITCAD_GEOMETRY_CASES, the six edges rounded
with 5, valid and closed, on the stored body within 0.01 mm; documented to
fail without this patch (the corners fail). No synthetic body: the corner
patch is the end of an earlier rounding fading tangentially into the wall,
which OCCT's fillet does not make. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 1581

[1581-chfi3d-end-cut-on-a-face-the-way-round-inside-it.patch](../opencascade/1581-chfi3d-end-cut-on-a-face-the-way-round-inside-it.patch)

Test: geometry/tests/test_fillet_torus_side_ends.cpp, test_reported_body
(ctest geometry.fillet_torus_side_ends): on the stored case
`fillet-torus-side-ends` of MITCAD_GEOMETRY_CASES; documented to fail
without this patch (the tip's rounding 0.27 mm off the stored body). No
synthetic body, as for 1580. It fails without the patch (shown 2026-11-20
by tools/occt-port-proof.py).

## 1590

[1590-chfi3d-tight-corners-at-a-cylinders-rim-and-at-an-obtuse-wall-closed-by-the-rims-ball.patch](../opencascade/1590-chfi3d-tight-corners-at-a-cylinders-rim-and-at-an-obtuse-wall-closed-by-the-rims-ball.patch)

Test: geometry/tests/test_fillet_tight_rim_corner.cpp (ctest
geometry.fillet_tight_rim_corner):
test_tube_cut_face_rounded_past_its_rims (the four tori, the strips and
triangles on the rim's ball),
test_block_bottom_past_corners_with_an_obtuse_wall (the obtuse wall at 15
and 30 degrees, its corner faces on the corner's ball) and
test_reported_body (the stored case `tube-rim-tight-corners`); each
documented to fail without this patch. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 1600

[1600-chfi3d-walk-ends-at-the-next-analytic-piece-only-where-both-contacts-reach-it.patch](../opencascade/1600-chfi3d-walk-ends-at-the-next-analytic-piece-only-where-both-contacts-reach-it.patch)

Test: geometry/tests/test_fillet_still_ball_corners.cpp (ctest
geometry.fillet_still_ball_corners): test_d_block, a D-shaped block's top
rim rounded first and the wall's edges after it with 1 on a cylinder of 5,
0.2 on 5 and 2 on 8, each way round (without this patch the rounding
throws, or with 2 on 8 is invalid); and test_reported_body on the stored
case `fillet-opening-still-corners`. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 1601

[1601-chfi3d-two-stripes-meet-at-the-section-of-an-earlier-roundings-ball-that-stays-put.patch](../opencascade/1601-chfi3d-two-stripes-meet-at-the-section-of-an-earlier-roundings-ball-that-stays-put.patch)

Test: geometry/tests/test_fillet_still_ball_corners.cpp (ctest
geometry.fillet_still_ball_corners), test_reported_body: the case
`fillet-opening-still-corners` of MITCAD_GEOMETRY_CASES (a stored body,
skipped without it), the opening's wall rounded as one loop: built,
valid, the ball's face at each corner. Fails without the patch (no
result), passes with it; a synthetic case of its own is still to be
written (mitcad#1986).

## 1610

[1610-chfi3d-standing-ball-section-where-the-normal-planes-pass-forwards.patch](../opencascade/1610-chfi3d-standing-ball-section-where-the-normal-planes-pass-forwards.patch)

Test: geometry/tests/test_fillet_groove_rim_corners.cpp (ctest
geometry.fillet_groove_rim_corners): test_synthetic_leg, a leg's groove
rim rounded with 0.5, every new face on the ball's envelope within 1e-5
mm, and test_reported_body on the stored case `groove-rim-corners`;
without this patch both roundings fail (twisted sections). It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1611

[1611-chfi3d-two-corner-cut-on-a-periodic-pcurve-not-cut-to-its-period.patch](../opencascade/1611-chfi3d-two-corner-cut-on-a-periodic-pcurve-not-cut-to-its-period.patch)

Test: geometry/tests/test_fillet_groove_rim_corners.cpp (ctest
geometry.fillet_groove_rim_corners): test_synthetic_leg, each corner of
0.5 a piece of the ball's sphere (without this patch the leg's upper
corner is filled with a plate 0.37 mm off the envelope), and
test_reported_body on the stored case `groove-rim-corners` (156 faces; 157
without it). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1620

[1620-chfi3d-ball-turned-about-a-crease-at-its-end-vertex-into-the-end-face.patch](../opencascade/1620-chfi3d-ball-turned-about-a-crease-at-its-end-vertex-into-the-end-face.patch)

Test: geometry/tests/test_fillet_crease_end_corner.cpp (ctest
geometry.fillet_crease_end_corner): test_cut_cylinder_rims_at_30_degrees
and test_cut_cylinder_rims_at_45_degrees, a cylinder cut at a crease with
a block below the cut face, its rims rounded with 1.5: valid, the horn
tori of area R^2 (pi / 2 - psi) (pi / 2 - 1) (invalid without the patch);
the boundary test_cut_cylinder_rims_without_the_block, the tori cut by the
cut face as before; and test_reported_body on the stored case
`tube-end-crease-corners`. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1640

[1640-chfi3d-ride-on-a-contact-line-the-other-way-its-side-on-the-face-and-its-corners.patch](../opencascade/1640-chfi3d-ride-on-a-contact-line-the-other-way-its-side-on-the-face-and-its-corners.patch)

Test: geometry/tests/test_fillet_ride_corners.cpp (ctest
geometry.fillet_ride_corners): test_plate_end_face_rims (the boundary:
builds without the patch too), test_plate_end_face_rims_and_corners,
test_plate_all_edges and test_slab_end_face_pair, the plate 1.3 thick and
the roof slab's end face rounded with 1, each valid with the removed
volume of the roundings' sections; documented to fail without the patches
1640 to 1642 but for the first. The test needs the later patches 1641 and
1642 too: the three came in one change and the test with them, the slab's
end face pair is 1641's test, and the plate's end face consumed between
rides that end in corners is the case 1642 was written for (at its place
the test fails with 1640 too, mitcad#2310), so in the chain the patch is shown
with 1641 and 1642 carried, or together with them where they build on its
lines. It fails without the patch and 1641 at their place in the chain:
OCCT with the patches before them, without and with these (shown
2026-11-23 by tools/occt-port-proof.py --in-chain, with 1642 carried in
both states, which the test needs, and the declarations of 1662, 1701
carried, which add API the MitCad code uses; 1641 builds on the patch's
lines, so the patch is shown together with it).

## 1641

[1641-chfi3d-rider-ending-where-the-line-ends-on-the-arc-from-its-vertex.patch](../opencascade/1641-chfi3d-rider-ending-where-the-line-ends-on-the-arc-from-its-vertex.patch)

Test: geometry/tests/test_fillet_ride_corners.cpp, test_slab_end_face_pair
(ctest geometry.fillet_ride_corners): the roof slab's end face's two edges
along a slope rounded with 1 (and 0.9), the underside's rounding riding on
the slope's contact line and ending on the line's end on the eave's edge;
the material taken 14.029 against 14.019 of the roundings' union. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1642

[1642-chfi3d-face-consumed-between-rides-with-corners-at-both-ends.patch](../opencascade/1642-chfi3d-face-consumed-between-rides-with-corners-at-both-ends.patch)

Test: none, because the case the branch is for builds right at the port's
tip without it, and the branch's condition has no other shape than that
case. geometry/tests/test_fillet_ride_corners.cpp,
test_plate_end_face_rims_and_corners and test_plate_all_edges, round the
plate's end face rims and its vertical edges with OCCT's fillet alone: the
end face goes and the volume is right without the patch too, as the
port's before/after run showed (mitcad#1986). The branch needs a strip F
between two rims whose roundings meet on one line (a ride that is no part
ride) with a line's end at a corner's point inside F, that is the edge of
F at that end rounded too. That edge's rounding has its contact on F
crossing the line ridden on, and the corners at both its ends (with the
rim below and with the rider above) cut it at that same crossing: a
trapezoid end face, slanted end edges, other radii or only one end edge
rounded (the other end then on an arc, which the code before the branch
cuts) all give that same configuration. Since 1642, later patches treat
this contact cut to one point and the corners' points there (1652, which
makes the two points one, 1655 and the corner patches up to 1781), and
one of them takes F away; which one was not traced. A body that shows the
branch would need a strip whose end edge's contact on F is not cut to one
point by the corners at its ends, which this configuration does not
allow.

## 1650

[1650-chfi3d-rounding-of-an-edge-another-rolls-on-all-along-dropped.patch](../opencascade/1650-chfi3d-rounding-of-an-edge-another-rolls-on-all-along-dropped.patch)

Test: geometry/tests/test_fillet_eave.cpp, test_eave_long_edges (ctest
geometry.fillet_eave): the eave's two long edges rounded with 0.9 and 1,
no face left on the eave, the material taken 25.2 times the tip's
rounding's section within 1e-5 (fails without the patches 1650 to 1653);
and geometry.fillet_roof_slab (test_slab) at 0.9 and 1. It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1651

[1651-chfi3d-corner-of-a-rolling-blend-and-a-blend-on-the-face-it-consumes.patch](../opencascade/1651-chfi3d-corner-of-a-rolling-blend-and-a-blend-on-the-face-it-consumes.patch)

Test: geometry/tests/test_fillet_eave.cpp, test_eave_all_edges (ctest
geometry.fillet_eave): the eave's four edges rounded with 0.9 and 1, the
end edges' blends meeting the tip's where their contacts reach the obtuse
edge, the material taken within 1e-4 of the removal sets' union (fails
without the patch). It fails without the patch at its place in the chain:
OCCT with the patches before it, without and with this one (shown
2026-11-21 by tools/occt-port-proof.py --in-chain, with the declarations
of 1662, 1701 carried, which add API the MitCad code uses).


## 1652

[1652-chfi3d-contact-cut-to-one-point-by-the-corners-at-both-ends.patch](../opencascade/1652-chfi3d-contact-cut-to-one-point-by-the-corners-at-both-ends.patch)

Test: geometry/tests/test_fillet_eave.cpp,
test_end_face_strip_and_eave_end (ctest geometry.fillet_eave): an end
face's two edges along the slope and the eave's end edge at 0.7, 0.9 and
1, the end edge's contact cut to one point by both corners; valid, the
material taken between the largest single rounding's and the sum (invalid
without the patch). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1653

[1653-chfi3d-three-blends-cut-by-each-other-where-one-rolls-on-the-consumed-faces-edge.patch](../opencascade/1653-chfi3d-three-blends-cut-by-each-other-where-one-rolls-on-the-consumed-faces-edge.patch)

Test: geometry/tests/test_fillet_eave.cpp, test_tip_corner_of_three (ctest
geometry.fillet_eave): the tip's edge, the eave's end edge and the slope's
top edge on the end face, the three blends cut by each other meeting at
one point; valid, the material taken within 2e-3 of the removal sets'
union (an invalid sliver without the patch). It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py, reverted together with
1657, 1659, which change the same lines).

## 1654

[1654-chfi3d-plate-of-a-corner-with-a-rider-oriented-from-a-stripe-riding-on-no-line.patch](../opencascade/1654-chfi3d-plate-of-a-corner-with-a-rider-oriented-from-a-stripe-riding-on-no-line.patch)

Test: geometry/tests/port/p1654-plate-of-a-ride-corner-oriented.cpp
(ctest geometry.port.1654): test_plate_of_a_corner_with_a_rider, the roof
slab's 21 edges rounded with 0.8 by OCCT's fillet alone in the body's edge
order: valid, every face of a positive area (the plate's face the wrong
way round without the patch); and test_corners_without_riders, the
boundary, the same at 0.5, where nothing rides. It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py). The earlier test,
geometry/tests/test_fillet_roof_slab.cpp, test_slab (ctest
geometry.fillet_roof_slab), rounds the slab through the MitCad facade,
whose shape healing of a result BRepCheck rejects can turn the plate's
wire round: it passes without the patch.

## 1655

[1655-chfi3d-roundings-consuming-a-face-whose-edges-are-all-rounded-meet-on-one-contact-edge.patch](../opencascade/1655-chfi3d-roundings-consuming-a-face-whose-edges-are-all-rounded-meet-on-one-contact-edge.patch)

Test: geometry/tests/test_fillet_rib_full_round.cpp (ctest
geometry.fillet_rib_full_round): test_full_round and test_full_bevel, a
rib 2, 1.5 and 4 wide whose four top edges are rounded (and bevelled) by
half its width: one valid closed solid, no face left on top, the exact
volume within 1e-6 mm3. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1656

[1656-chfi3d-curve-left-by-a-stripe-cut-to-nothing-in-the-period-of-the-corner-surface.patch](../opencascade/1656-chfi3d-curve-left-by-a-stripe-cut-to-nothing-in-the-period-of-the-corner-surface.patch)

Test: geometry/tests/test_fillet_roof_slab.cpp, test_slab (ctest
geometry.fillet_roof_slab): the roof slab rounded on all its edges with
0.7, 0.8 and 1.1, valid and closed (the torus's face built over the other
part of the torus, area -2.68 at 0.8, without the patch). It fails without
the patch (shown 2026-11-20 by tools/occt-port-proof.py, reverted together
with 1659, which changes the same lines).

## 1657

[1657-chfi3d-corner-of-three-curves-marched-the-way-keeping-inside-the-contacts.patch](../opencascade/1657-chfi3d-corner-of-three-curves-marched-the-way-keeping-inside-the-contacts.patch)

Test: geometry/tests/test_fillet_roof_slab.cpp, test_slab (ctest
geometry.fillet_roof_slab): the roof slab rounded on all its edges with
1.1, valid and closed (both blends' wires crossing themselves without the
patch). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1658

[1658-chfi3d-the-rounding-whose-contact-lies-nearer-its-edge-rides-a-ride-of-no-width-drops-the-rider.patch](../opencascade/1658-chfi3d-the-rounding-whose-contact-lies-nearer-its-edge-rides-a-ride-of-no-width-drops-the-rider.patch)

Test: geometry/tests/test_fillet_roof_slab.cpp, test_slab (ctest
geometry.fillet_roof_slab): the roof slab rounded on all its edges with
0.862 and 0.865, valid and closed, its volume against the roundings' union
(a jump of 2 without the patch). The test needs the later patch 1659 too:
the two came in one change with the radii 0.862 and 0.865, whose end
edge's face crossed itself without 1659 (at 1658's place the rounding
fails with 1658 too, mitcad#2310), so in the chain the patch is shown with
1659 carried, or together with it where it builds on its lines. It fails
without the patch at its place in the chain: OCCT with the patches before
it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain, with 1659 carried in both states,
which the test needs, and the declarations of 1662, 1701 carried, which
add API the MitCad code uses).

## 1659

[1659-chfi3d-corner-of-three-cut-by-each-other-where-a-stripe-is-cut-at-a-ride-line-at-both-ends.patch](../opencascade/1659-chfi3d-corner-of-three-cut-by-each-other-where-a-stripe-is-cut-at-a-ride-line-at-both-ends.patch)

Test: geometry/tests/test_fillet_roof_slab.cpp, test_slab (ctest
geometry.fillet_roof_slab): the roof slab rounded on all its edges with
0.862 and 0.865 (the obtuse edge's rounding dropped by 1658), valid and
closed (the end edge's face a sliver whose wire crossed itself without the
patch). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1661

[1661-brepfill-trim-shell-corner-each-seam-ends-where-it-crosses-the-other-side.patch](../opencascade/1661-brepfill-trim-shell-corner-each-seam-ends-where-it-crosses-the-other-side.patch)

Test: geometry/tests/test_pipe_square_section.cpp (ctest
geometry.pipe_square_section): test_stirrup, the closed stirrup of lines
and arcs with slight kinks between them: a valid solid within 0.2 % of the
circle's area times the path's length. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py). Also test_four_lines and
test_kink, an 8 mm circle swept along the sine wave as 4 lines crossed
with the bent arc and along two splines meeting at a kink of 1 degree: the
section square to the path within 0.01 degrees at 20 points and the volume
within 0.1 % (58.8 degrees and -23.9 % before the patches 1661 and 1662);
they succeed without this patch alone.


## 1662

[1662-brepoffsetapi-pipe-shell-mitred-corners-from-a-ten-thousandth-radian.patch](../opencascade/1662-brepoffsetapi-pipe-shell-mitred-corners-from-a-ten-thousandth-radian.patch)

Test: geometry/tests/test_pipe_square_section.cpp (ctest
geometry.pipe_square_section): test_four_lines and test_kink (with 1661),
and test_stirrup, whose kink of 0.12 degrees is a mitred corner since this
patch: a valid solid within 0.2 % of the circle's area times the path's
length. It fails without the patch: the test does not build without it
(shown 2026-11-20 by tools/occt-port-proof.py).

## 1663

[1663-brepfill-trim-shell-corner-mitre-along-the-bisector-plane-where-the-sides-intersection-breaks-up.patch](../opencascade/1663-brepfill-trim-shell-corner-mitre-along-the-bisector-plane-where-the-sides-intersection-breaks-up.patch)

Test: geometry/tests/test_pipe_square_section.cpp
(geometry.pipe_square_section: the pipes mitred square to their paths).

## 1664

[1664-brepfill-sweep-sides-extended-past-a-corner-as-the-prisms-of-their-end-sections.patch](../opencascade/1664-brepfill-sweep-sides-extended-past-a-corner-as-the-prisms-of-their-end-sections.patch)

Test: none, because no body reaches the patch's case at the port's tip
and passes with it (mitcad#2121). A port test written for this patch
(not kept: an 8 mm circle swept with OCCT alone along its own
interpolated crossing of the sine wave kinked 3 degrees and the arc
bending 0.3 mm) does not reach its case.
With every patch applied (2026-11-20) the corrected frame's sweep has a
null side face at the corner and crashes in
BRepFill_TrimShellCorner::PerformByIntersection (with the section halved
as well), and the constant binormal's boundary is no valid solid (two
edges of invalid range); both fail the same way at 1663 without the patch.
MitCad's own path of that case (geometry/tests/test_pipe_square_section.cpp,
test_small_kinks, "kink of 3 degrees, nearly planar") does reach it: its
mitre with the circle in one edge is no valid shape, and with the section
halved the trim along the intersection fails and the mitre along the
bisector plane makes a valid pipe. That test passes without the patch
too: MitCad's pipe tries rounded corners where the mitre is not sound,
and test_ten_lines' corners are between lines, where the patch leaves
OCCT's extension.


## 1665

[1665-bopds-paves-of-an-edge-whose-blocks-do-not-chain.patch](../opencascade/1665-bopds-paves-of-an-edge-whose-blocks-do-not-chain.patch)

Test: geometry/tests/test_pipe_square_section.cpp, test_stirrup (ctest
geometry.pipe_square_section): the closed stirrup of lines and arcs whose
turns at slight kinks overran the intersection's array: a valid solid
within 0.2 % of the circle's area times the path's length. Its ctest
failed without the patch on 2026-11-20, but the run of the named test
alone selected no test (the runner's MITCAD_TEST_ONLY matches the
guarded() label, not the function's name; tools/occt-port-proof.py now
maps one to the other). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1666

[1666-brepfill-trim-shell-corner-round-along-the-bisector-plane-where-the-sides-intersection-breaks-up.patch](../opencascade/1666-brepfill-trim-shell-corner-round-along-the-bisector-plane-where-the-sides-intersection-breaks-up.patch)

Test: geometry/tests/test_pipe_square_section.cpp
(geometry.pipe_square_section: the pipes with rounded corners).

## 1670

[1670-chfi3d-end-crossing-on-the-next-edge-of-the-faces-common-boundary.patch](../opencascade/1670-chfi3d-end-crossing-on-the-next-edge-of-the-faces-common-boundary.patch)

Test: geometry/tests/test_fillet_end_past_split_edge.cpp,
test_end_past_split_edge (ctest geometry.fillet_end_past_split_edge): a
flange's foot rounded with 6.5, 7 and 8 past an end cap 2 short of its
tip: one valid closed solid, every edge on two faces, the exact volume; 7
and 8 left a free edge without the patch, 6.5 (the boundary) built before
it too. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1680

[1680-chfi3d-corner-join-face-classifier-set-up-once-per-face.patch](../opencascade/1680-chfi3d-corner-join-face-classifier-set-up-once-per-face.patch)

Test: none, because the patch changes only the time of the join across a
corner (each face's bounds, projection and explorer set up once, the same
answers for every point); the fillet and chamfer tests of geometry
(geometry.suite.fillet_*, geometry.fillet_*) check that the results are
unchanged, and the gain (on a threaded design's join) is below what a
bound in a test of seconds can tell on a loaded machine.

## 1690

[1690-brepblend-line-points-read-by-index-in-constant-time.patch](../opencascade/1690-brepblend-line-points-read-by-index-in-constant-time.patch)

Test: geometry/tests/test_kernel_repeated_work.cpp,
test_blend_line_keeps_order_and_addresses (ctest
geometry.kernel_repeated_work): the line's points in order and at their
addresses through appends, prepends, inserts and removals. The speed
itself: none, because the patch changes no result
(geometry.fillet_consumed_strip and
geometry.offset_loft_circle_seam_lean_in give stock OCCT's results), and
its gain is below what a bound in a test of seconds can tell on a loaded
machine.

## 1691

[1691-intcurvesurface-surface-polyhedra-made-once-per-face.patch](../opencascade/1691-intcurvesurface-surface-polyhedra-made-once-per-face.patch)

Test: geometry/tests/test_kernel_repeated_work.cpp
(geometry.kernel_repeated_work: the intersections with the kept polyhedra
are those made without them). The speed itself: none, because the gain (a
third of a closed offset's time) is below what a bound in a test of
seconds can tell on a loaded machine.

## 1695

[1695-inttools-wline-decomposition-reads-no-point-past-the-line-ends.patch](../opencascade/1695-inttools-wline-decomposition-reads-no-point-past-the-line-ends.patch)

Test: geometry/tests/test_dressup_consumes_face.cpp, the chains part
(ctest geometry.dressup_consumes_face.chains): its third row, a concave
two-distance chamfer of 0.99 of the strip's width along a tangent chain
over a cylinder strip, whose reference boolean read past the walking
line's ends (a crash in a release build, Standard_OutOfRange in a debug
build). Without the patch the chains part crashed (exit -11). It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1696

[1696-chfi3d-narrow-face-try-refused-by-its-analytic-pieces-walks-no-guide-past-the-spine.patch](../opencascade/1696-chfi3d-narrow-face-try-refused-by-its-analytic-pieces-walks-no-guide-past-the-spine.patch)

Test: geometry.fillet_consumed_strip (the fillet within 15 s, the same
volume and checks as before); tools/ui-fillet-chain-remark-test.sh.

## 1700

[1700-chfi3d-walked-end-runs-on-over-the-flat-stretch-beyond-a-curved-wall.patch](../opencascade/1700-chfi3d-walked-end-runs-on-over-the-flat-stretch-beyond-a-curved-wall.patch)

Test: geometry/tests/test_fillet_wall_run_on.cpp, test_reported_body
(ctest geometry.fillet_wall_run_on): on the stored case
`fillet-wall-run-on` of MITCAD_GEOMETRY_CASES, the outer foot rounded with
3 by OCCT's fillet alone: valid, the flat stretches gone, the foot on the
plate that of a ball on the plate and the curved side continued by its
polynomial within 0.01 mm, the volume a little under the run-on over the
flat stretch's plane (by at most a twentieth of the material added);
documented to fail without this patch.
No synthetic body: a U of cubic B-spline sides went another way at its
ends (invalid with and without the patch). It fails without the patch
(shown 2026-11-20 by tools/occt-port-proof.py).

## 1701

[1701-chfi3d-contact-of-no-length-joined-with-none-and-blends-in-no-solid-no-result.patch](../opencascade/1701-chfi3d-contact-of-no-length-joined-with-none-and-blends-in-no-solid-no-result.patch)

Test: geometry/tests/test_fillet_rib_full_round.cpp,
test_cube_rounded_within_a_hair_of_half_its_side (ctest
geometry.fillet_rib_full_round): the cube of 10 rounded on its twelve
edges with 4.9998 returns (before the patch it ran into the test's time
limit), either not done or one valid solid with the exact shape's volume,
never the cube as done. It fails without the patch: the test does not
build without it (shown 2026-11-20 by tools/occt-port-proof.py).

## 1703

[1703-chfi3d-regular-limit-normal-at-singular-end.patch](../opencascade/1703-chfi3d-regular-limit-normal-at-singular-end.patch)

Test: geometry/tests/test_fillet_lens_overflow.cpp (ctest
geometry.fillet_lens_overflow):
test_rounding_rolling_into_a_vertex_where_it_vanishes and
test_chain_through_points_where_the_rounding_vanishes, the block-on-post's
vanishing vertex: valid, its end points, the four quarters' volumes and
the symmetry. The rank-deficient end normal showed only on Apple Silicon;
the failure without the patch is to be shown on a macOS arm64 build (on
x86-64 the end normal is regular and the test passes either way).

## 1710

[1710-chfi3d-overlapping-chains-judged-by-the-spine-edges-their-blends-are-on.patch](../opencascade/1710-chfi3d-overlapping-chains-judged-by-the-spine-edges-their-blends-are-on.patch)

Test: geometry/tests/test_fillet_top_chains.cpp, test_reported_body (ctest
geometry.fillet_top_chains): on the stored case `fillet-wall-run-on` of
MITCAD_GEOMETRY_CASES, the fin top's outer and inner chains rounded with
0.5 by OCCT's fillet alone: valid, taking what the two chains take alone
within a thousandth; documented to fail without the patch
(Failure_Overlap). The same function also rounded the foot (1711 and
1728) until mitcad#2310 gave that part a function of its own, and the
test's executable runs each function alone with MITCAD_TEST_ONLY since
then (before, a run alone ran them all, and at the patch's place the
later patches' cases crashed it). It fails without the patch at its place
in the chain: OCCT with the patches before it, without and with this one
(shown 2026-11-23 by tools/occt-port-proof.py --in-chain).

## 1711

[1711-chfi3d-corner-parse-meeting-an-edge-twice-fails.patch](../opencascade/1711-chfi3d-corner-parse-meeting-an-edge-twice-fails.patch)

Test: none, because no small body reaches the parse's repeat. The parse
starts from the face that the first stripe's surfdata at the vertex
holds on its second side (SurfIndex FACE2) and goes on round the vertex
with ChFi3d_cherche_edge, which leaves Enext as it was where the face has
no edge at the vertex not met yet. An edge is met twice only where that
starting face is a face at the vertex that is not a face of the stripe's
own edge: the stripe's end leans on a face beyond one its blend consumed,
which the run-on of patch 1700 makes (a rounding of 3 over a curved wall's
flat stretch lower than the radius). Every face round the vertex then
takes the parse once at most, and it stops short. Tried by reading the
code (mitcad#2121), not by runs: a box corner of three roundings, whose
stripes' ends lean on the faces of their own edges, so the parse closes;
a corner with a face narrower than the radius, whose stripe would lean
on the face beyond only through the overflow and ride routes (0013, the
tangent rides of 1720-1729, the corners of three stripes of 1781), which
reach the corner by other code first, so a small body there cannot be
said to reach the repeat. Patch 1700 itself has no synthetic body (a U
of cubic B-spline sides went another way at its ends), and at the port's
tip the reported body's corner no longer reaches the repeat either:
geometry.fillet_top_chains (the stored case `fillet-wall-run-on` of
MITCAD_GEOMETRY_CASES, the top's chains with the foot's rounding of 3: the
fillet returns, valid; then part of test_reported_body, since mitcad#2310
test_outer_arm_ends_with_the_foot) passes without the patch
(shown 2026-11-20 by tools/occt-port-proof.py). The patch stays as a guard:
without it such a parse reads past a stripe's surfdata and does not
return.

## 1720

[1720-chfi3d-rounding-rides-tangent-on-an-earlier-roundings-blend.patch](../opencascade/1720-chfi3d-rounding-rides-tangent-on-an-earlier-roundings-blend.patch)

Test: geometry/tests/test_fillet_tangent_ride.cpp (ctest
geometry.fillet_tangent_ride): test_wall (2.9, 2.5 and 2.127 wide),
test_tower_foot (2.9, 2.5 and 2.2) and test_step (1.45 and 1.3 high), each
in both orders: valid, the volume of the section within a millionth;
without the patch the wall's result has more material and the other two
fail. The test's executable runs each function alone with
MITCAD_TEST_ONLY since mitcad#2310 (before, a run alone ran them all, and
at the patches' places in the chain the later patches' cases failed). It
fails without the patch at its place in the chain: OCCT with the patches
before it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain).

## 1721

[1721-chfi3d-rounding-rides-tangent-on-an-earlier-roundings-blend-part-of-the-way.patch](../opencascade/1721-chfi3d-rounding-rides-tangent-on-an-earlier-roundings-blend-part-of-the-way.patch)

Test: geometry/tests/test_fillet_tangent_ride.cpp (ctest
geometry.fillet_tangent_ride): test_narrowing_wall (either edge slanting,
either end narrow) and test_falling_step, each in both orders: valid, the
volume of the two roundings made one after the other within a millionth
(the wall's result 0.45 mm3 more without the patch). It fails without the
patch at its place in the chain: OCCT with the patches before it, without
and with this one (shown 2026-11-23 by tools/occt-port-proof.py
--in-chain).

## 1722

[1722-chfi3d-tangent-ride-ending-at-a-corner-with-one-more-rounding.patch](../opencascade/1722-chfi3d-tangent-ride-ending-at-a-corner-with-one-more-rounding.patch)

Test: geometry/tests/test_fillet_tangent_ride.cpp, test_wall_end_corners
(ctest geometry.fillet_tangent_ride): the wall 2.5 wide with an end's edge
rounded too (0.5 or 1, either side, one or both ends), a prism and a box,
both orders: valid, the volume within a millionth; and
geometry.fillet_top_chains, test_tower_top on the stored case
`fillet-wall-run-on` (without the legs' edges). Both functions held
1723's cases too until mitcad#2310 gave those functions of their own, and
both executables run each function alone with MITCAD_TEST_ONLY since then.
It fails without the patch at its place in the chain: OCCT with the
patches before it, without and with this one (shown 2026-11-23 by
tools/occt-port-proof.py --in-chain).

## 1723

[1723-chfi3d-tangent-ride-corner-of-three-blends.patch](../opencascade/1723-chfi3d-tangent-ride-corner-of-three-blends.patch)

Test: geometry/tests/test_fillet_tangent_ride.cpp,
test_end_corners_of_three_blends (ctest geometry.fillet_tangent_ride): the
end edges rounded past the ride's point (1.2 and 1.5 beside the rounding
of 2, 1.7 beside the rounding of 1), prism and box, both orders: valid, the
volume within a millionth; and geometry.fillet_top_chains,
test_tower_top_with_the_legs and test_thirteen_sets on the stored case
`fillet-wall-run-on` (functions of their own since mitcad#2310; in the run
below the first two were cases of 1722's functions, run with them). It
fails without the patch (shown 2026-11-20 by tools/occt-port-proof.py,
reverted together with 1781, which changes the same lines).

## 1724

[1724-chfi3d-tangent-ride-between-two-crossings.patch](../opencascade/1724-chfi3d-tangent-ride-between-two-crossings.patch)

Test: geometry/tests/test_fillet_tangent_ride.cpp,
test_tower_behind_the_back_edge (ctest geometry.fillet_tangent_ride): a
half-cylinder tower 2.3 and 2.5 from the plate's back edge, its foot
rounded with 2 and the edge with 1, both orders: valid, the volume of the
two made one after the other within a millionth (the fillet failed without
the patch). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 1725, 1727, 1728, 1729,
which change the same lines).

## 1725

[1725-chfi3d-tangent-ride-between-two-crossings-of-a-closed-rider.patch](../opencascade/1725-chfi3d-tangent-ride-between-two-crossings-of-a-closed-rider.patch)

Test: geometry/tests/test_fillet_tangent_ride.cpp,
test_tower_behind_a_rounded_rim (ctest geometry.fillet_tangent_ride): the
plate's corners rounded in plan so that the back edge's rounding is a
closed contour, the tower 2.3 and 2.5 from it at the middle and 3 off it,
both orders: valid, the volume within a millionth (the fillet failed
without the patch). It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1726

[1726-chfi3d-under-anothers-ball-only-where-its-own-ball-is-found.patch](../opencascade/1726-chfi3d-under-anothers-ball-only-where-its-own-ball-is-found.patch)

Test: geometry/tests/test_fillet_top_chains.cpp, test_pit_beside_the_foot
(ctest geometry.fillet_top_chains): on the stored case
`fillet-wall-run-on`, the fin's foot rounded with 3 and the pit's edge
with 5 in one fillet: valid, the pit's cylinder of 5 in the result, the
volume of the two made alone within 0.01 mm3 (without the patch the pit's
rounding was left out); and test_sets and test_thirteen_sets with and
without the pit's edges. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1727

[1727-chfi3d-ride-onto-the-corner-at-the-other-stripes-other-end.patch](../opencascade/1727-chfi3d-ride-onto-the-corner-at-the-other-stripes-other-end.patch)

Test: geometry/tests/test_fillet_top_chains.cpp, test_inner_arm_ends
(ctest geometry.fillet_top_chains): on the stored case
`fillet-wall-run-on`, both inner arm ends built together, valid, the
ride's ends on the plate at the foot's end and on the top's prolonged
edge. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 1728, 1729, which change
the same lines).

## 1728

[1728-chfi3d-ride-on-the-other-stripe-at-an-end-where-the-face-between-narrows-to-nothing.patch](../opencascade/1728-chfi3d-ride-on-the-other-stripe-at-an-end-where-the-face-between-narrows-to-nothing.patch)

Test: geometry/tests/test_fillet_top_chains.cpp (ctest
geometry.fillet_top_chains): test_outer_arm_ends_with_the_foot, both
outer arm ends (the foot's rounding and the top's edges) valid with the
ride's ends where the walk puts them (the 0.5's ends at the exact end on
the foot's line; a part of 1710's test function in the run below, a
function of its own since mitcad#2310), and
test_whole_fillet1, the design's whole rounding valid within 4 mm3 of the
stored body's with every vertex within 0.05 (the ride approximated by the
guide's parameter left 0.4 to 1.1 mm, mitcad#2075); both on the stored case
`fillet-wall-run-on`. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py, reverted together with 1729, which changes the
same lines).

## 1729

[1729-chfi3d-end-inside-the-stretch-another-blend-takes-away-fails.patch](../opencascade/1729-chfi3d-end-inside-the-stretch-another-blend-takes-away-fails.patch)

Test: geometry/tests/test_fillet_top_chains.cpp, test_one_inner_arm (ctest
geometry.fillet_top_chains): on the stored case `fillet-wall-run-on`, one
inner arm's foot rounded and the other's not, with the top's edges: never
done and not valid (done but invalid, the plate's wire open, without the
patch); and geometry.suite.fillet_corners, the two roundings mitred at a
short edge (0210) still build. It fails without the patch (shown
2026-11-20 by tools/occt-port-proof.py).

## 1730

[1730-chfi3d-kpart-contact-end-at-a-vertex-only-within-its-own-tolerance.patch](../opencascade/1730-chfi3d-kpart-contact-end-at-a-vertex-only-within-its-own-tolerance.patch)

Test: geometry.port.1730
(geometry/tests/port/p1730-contact-end-at-a-vertex-within-its-own-tolerance.cpp):
test_chamfer_crossing_an_arc_beside_a_wide_vertex_stays_on_it and
test_rounding_crossing_an_arc_beside_a_wide_vertex_stays_on_it: a 10
cube made of two halves fused at x = 5, the far end W of the arc S
between the two tops of tolerance 0.7, the front's top edge chain
chamfered or rounded with 0.5: one analytic piece per edge, the contact
on the top crossing S 0.5 from the spine's vertex V there, inside S
(without the patch both pieces' ends were drawn to V, 0.5 <= 0.7): valid,
a vertex at the crossing, none at V, the exact volume.
test_crossing_an_arc_beside_a_vertex_under_the_distance: the boundary, W
of tolerance 0.45, the same result.
test_chamfer_and_rounding_ending_beside_a_wide_vertex: the same at the
spine's end of a plain cube, where the corner builds the end anew (a
witness that such ends stay as they were). Also cli.f3d_edit_reported
(the reported design's Chamfer3 on the kernel's Fillet1 result). It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1760

[1760-blendfunc-constrad-ball-beyond-its-support-walked-in-the-guides-normal-plane.patch](../opencascade/1760-blendfunc-constrad-ball-beyond-its-support-walked-in-the-guides-normal-plane.patch)

Test: geometry/tests/test_fillet_ball_beyond_support.cpp, a block drafted
by 2.5 degrees, its corners rounded with 3, its top's rim rounded with 4,
6 and 8 (without the patch 6 failed and 4 was invalid) and on both sides
of the corners' radius (2.985 to 3.015: 3.005 and 3.015 were invalid), by
OCCT's fillet alone.

## 1770

[1770-chfi3d-start-of-a-rounding-along-a-knife-edge.patch](../opencascade/1770-chfi3d-start-of-a-rounding-along-a-knife-edge.patch)

Test: geometry/tests/test_fillet_knife_edge.cpp (ctest
geometry.fillet_knife_edge): test_two_cylinders, two cylinders tangent to
each other rounded at their knife edge with 1 and 5 (no start without the
patch), seams on the edge and arcs through three points, each mirrored,
the exact volume within 1e-6 relative; test_reported_knife_edge and
test_with_ordinary_edges; and the boundary test_radius_too_large (25
fails). Also geometry.suite.dressup, test_fillets_of_knife_edges. It fails
without the patch (shown 2026-11-20 by tools/occt-port-proof.py).

## 1780

[1780-chfi3d-convex-and-concave-roundings-crossing-before-ends-joined-by-a-sharp-edge.patch](../opencascade/1780-chfi3d-convex-and-concave-roundings-crossing-before-ends-joined-by-a-sharp-edge.patch)

Test: geometry/tests/test_fillet_linked_ends.cpp: the block's foot and top
rounded together with 2 and 0.5 at front faces 1.5 and 2 high: OCCT's
fillet reports the overlap with the four contours (an invalid result
without the patch); the rounding of the foot on the result of the top's
rounding is valid (its front face's wire not closed without the patch);
MitCad's fillet of both is valid and equals that result. At 3 high the
contacts do not cross and the roundings are built together as before.

## 1781

[1781-chfi3d-corners-of-three-stripes-before-corners-of-two.patch](../opencascade/1781-chfi3d-corners-of-three-stripes-before-corners-of-two.patch)

Test: geometry/tests/test_fillet_top_chains.cpp, test_whole_fillet1: the
whole of Fillet1 on the case `fillet-wall-run-on` of
MITCAD_GEOMETRY_CASES in the listed order and with the top's 0.5 right
after the foot's 3: every vertex within 0.05 and the same volume (without
the patch 0.66 and 0.14 mm3 apart).

## 1790

[1790-chfi3d-corner-where-a-knife-edge-runs-on-along-its-line-refused.patch](../opencascade/1790-chfi3d-corner-where-a-knife-edge-runs-on-along-its-line-refused.patch)

Test: geometry/tests/test_fillet_knife_chain.cpp: the block with the bite,
the knife edge and the square edge on its line in one fillet with 1 and 3:
not done, the corner failed at the vertex on the bite's end plane with the
message above (before the patch: done, a valid body 6611 mm3 larger than
the expected one at 1); the knife edge alone valid with the exact volume;
MitCad's fillet of the chain valid with the exact volume.

## 1800

[1800-chfi3d-analytic-line-round-the-period-outside-a-blends-domain-passed-over.patch](../opencascade/1800-chfi3d-analytic-line-round-the-period-outside-a-blends-domain-passed-over.patch)

Test: cli.fcstd_bend_reported (tools/cli/fcstd-bend-reported-test.cmake),
the reported bent guide imported with its bend radius set to 32: every
feature rebuilds and the body stays within its two pads' ends (before: the
rounding at a pad's end reached 3.8 beyond it). No body built from OCCT's
primitives alone reproduced the line round the period: it depends on the
input's last bits.

## 1801

[1801-chfi3d-corner-set-back-past-a-short-sharp-edge-walks-over-its-vertex.patch](../opencascade/1801-chfi3d-corner-set-back-past-a-short-sharp-edge-walks-over-its-vertex.patch)

Test: geometry.fillet_corner_walk_over_vertex
(geometry/tests/test_fillet_corner_walk_over_vertex.cpp) with the case
fillet-corner-walk-over-vertex of MITCAD_GEOMETRY_CASES, and
cli.fcstd_bend_reported (tools/cli/fcstd-bend-reported-test.cmake), the
reported bent guide with its bend radius set to 20, 24, 25, 30 and 32.

## 1802

[1802-brepblend-walk-whose-first-point-lies-on-a-restriction-ends-there.patch](../opencascade/1802-brepblend-walk-whose-first-point-lies-on-a-restriction-ends-there.patch)

Test: geometry.fillet_corner_walk_over_vertex (the case's second body) and
cli.fcstd_bend_reported (the bend radius set to 24).

## 1803

[1803-chfi3d-border-from-a-point-walked-onto-leaves-it-at-no-set-angle.patch](../opencascade/1803-chfi3d-border-from-a-point-walked-onto-leaves-it-at-no-set-angle.patch)

Test: cli.fcstd_bend_reported, the reported bent guide with its bend
radius set to 24.5 and 25 exported as STL at deviations 0.0005, 0.002, 0.01
and 0.05 mm with an angle of 10 degrees.

## 1804

[1804-brepmesh-polygons-crossing-at-a-cusp-of-a-wire-untangled.patch](../opencascade/1804-brepmesh-polygons-crossing-at-a-cusp-of-a-wire-untangled.patch)

Test: cli.fcstd_bend_reported, the reported bent guide with its bend
radius set to 24.5, 25 and 32 exported as STL at deviations from 0.0005 to
0.05 mm with angles of 10 degrees, and at 0.002 mm with 5 degrees and at
0.0005 and 0.002 mm with 2 degrees.

## 1810

[1810-hlr-polygonal-hiding-pass-in-parallel-through-a-grid-of-the-hiding-faces.patch](../opencascade/1810-hlr-polygonal-hiding-pass-in-parallel-through-a-grid-of-the-hiding-faces.patch)

Test: geometry.port.1810 (geometry/tests/port/p1810-polygonal-hiding-in-
parallel.cpp): a frame of 970 bodies seen almost along its rows, every
kind of visible and hidden line, of all the bodies and of each, equal to
the last bit and in the same order to the walk over every shell written
out with the algorithm's public parts (stock OCCT's Hide), and the pass
in less than half the walk's time (0.04 s against 0.45 s; stock OCCT's
pass takes the walk's time and fails that bound); one body, and a view of
none.

## 1820

[1820-stepcafcontrol-sub-shape-names-skip-what-the-reader-left-unresolved.patch](../opencascade/1820-stepcafcontrol-sub-shape-names-skip-what-the-reader-left-unresolved.patch)

Test: geometry.port.1820 (geometry/tests/port/p1820-step-sub-shape-names-
unresolved-bound.cpp): a box as a MANIFOLD_SOLID_BREP of a named product,
one face with a second FACE_BOUND whose bound is an entity not in the
file, read through STEPCAFControl_Reader with sub-shape names: stock OCCT
crashes; with the patch it is one valid solid of 1000 mm3 with six faces
under the product's name. geometry.io reads the same text with
read_step_structured.

## 1830

[1830-chfi3d-end-cut-across-the-faces-beside-a-tangent-face.patch](../opencascade/1830-chfi3d-end-cut-across-the-faces-beside-a-tangent-face.patch)

Test: geometry.port.1830 (geometry/tests/port/p1830-end-cut-across-a-tangent-face.cpp),
the half-disc block against the half-cylinder wall rounded and chamfered
with 0.5, 1 and 3: one valid solid each, the added volume that of the
section cut by both cylinders continued within 1e-5; the wall's top rounded
with 3 only at its edges, the side plane crossed: as before.

## 1840

[1840-tkopengl-lines-wider-than-a-pixel-in-a-core-profile-drawn-as-quads.patch](../opencascade/1840-tkopengl-lines-wider-than-a-pixel-in-a-core-profile-drawn-as-quads.patch)

Test: none in geometry/tests, because the defect exists only in a
core-profile context, which the OCCT-only tests do not create. The test
is app.ui-macos-selection-look (tools/ui-scripts/selection-look.mitcad-ui,
its view-line-width steps): it reads the macOS view's pixels back, a
selected edge at least 3 logical pixels wide at Normal and wider at
Thick, a sketch line at least 2 (less the driver's half pixel). Checked
with OCCT alone in a core profile (Mesa llvmpipe, OpenGL 4.5 core):
widths 4 and 6 drawn 4 and 6 pixels wide (1 without the patch), width 1
unchanged, a dashed line of width 4 dashed, a line on a shaded face at
its depth drawn over it and one under the face hidden.

The quad's depth along the segment (mitcad#3035): app.ui-macos-sketch-solid-edges
(tools/ui-scripts/sketch-solid-edges.mitcad-ui, its expect-view-line-solid
steps) reads the macOS view's pixels along each edge of two fully
constrained rectangles on a dark background, whose curves are drawn over
their wider halos at the same depth: every edge solid in the curves'
colour in the 3D view, while the sketch is edited and after Finish Sketch.
Before the change the quads' ends took the depth of the segment's ends
half the width beyond them, the curve lay behind its halo along half of
each segment and showed dashed there (the halo between the dashes of its
copy through the bodies, GitHub mitcad/Mitcad#1043). The same steps run on
Linux (tools/ui-sketch-solid-edges-test.sh), whose compatibility profile
draws lines with glLineWidth and is not changed by the patch.

The fragment's depth from the pixel and the segment (mitcad#3119): the
same test, with Sketches Through Bodies off and with the profiles not
filled as well. With the quads' ends at the line's depth the curves along
the model's X axis were solid on macOS, while the first one along its Y
axis failed (200 of 283 pixels not in the curves' colour, runs of up to
69 pixels): the depth the rasterizer interpolates over the curve's quad
and over its halo's differed by rounding, and the curve lost where its
halo's rounded nearer. With the depth set in the fragment stage every
edge is solid in every state.

## 1850

[1850-chfi3d-rounding-wider-than-a-walls-top-rolls-on-its-inner-edge-cut-by-the-slope-past-its-end.patch](../opencascade/1850-chfi3d-rounding-wider-than-a-walls-top-rolls-on-its-inner-edge-cut-by-the-slope-past-its-end.patch)

Test: geometry.port.1850
(geometry/tests/port/p1850-rounding-wider-than-a-walls-top-rolls-on-its-inner-edge.cpp):
test_rounding_wider_than_the_top_rolls_on_its_inner_edge: a plate whose
floor lies 4 below the top of a wall 2 wide along its outer side, the
top's end edges chamfered with 3 (slopes of 45 degrees), the wall's
outer top edge rounded with 2.5: the side over the top crosses the inner
wall (no ball touches it) and reaches the floor within 2r = 5 (without
the patch the ball on the outer wall and the floor took the wall away);
valid, in the middle the wall kept below the ball's arc rolling on the
inner top edge and gone above it, and the volume of a slab there exact;
the ends rolled on past the spine's ends and cut by the slopes.
test_rounding_wider_than_the_top_beside_a_high_inner_wall: the boundary,
the inner wall 6 high (past 2r, the floor beyond the ball's reach, where
the start rolled on the inner top edge before the patch too): the same
rounding. It fails without the patch (shown 2026-11-20 by
tools/occt-port-proof.py).

## 1860

[1860-chfi3d-torus-corner-with-unequal-sides-runs-on-to-where-the-smaller-blend-crosses-it.patch](../opencascade/1860-chfi3d-torus-corner-with-unequal-sides-runs-on-to-where-the-smaller-blend-crosses-it.patch)

Test: geometry.fillet_unequal_torus_corner.

## 1870

[1870-brepblend-approximation-solves-sections-on-the-walked-ball.patch](../opencascade/1870-brepblend-approximation-solves-sections-on-the-walked-ball.patch)

Test: geometry.port.1870
(geometry/tests/port/p1870-approximation-keeps-the-walked-ball.cpp),
test_foot_of_a_wide_low_step_rolled_on_its_rim and
test_foot_of_a_wider_low_step_rolled_on_its_rim: a plate with a round step
0.2 high, its foot rounded with 0.4 at the step's radii 100 and 200 and
with 1 at 200: one valid solid, its tolerances within 1e-4, the rolling
ball's volume within 1e-5, the step's side gone; the radius 50 as before.
On the port's tip before the patch the three wide cases failed and the
radius 50 built (mitcad#2161). Its failure without the patch is still to
be shown in the port's before/after run (mitcad#1986).

## 1805

[1805-chfi3d-corner-of-one-rounding-sets-back-along-its-concave-edges-only.patch](../opencascade/1805-chfi3d-corner-of-one-rounding-sets-back-along-its-concave-edges-only.patch)

Test: geometry.fillet_rib_foot_corner (test_rounding: a rib bridging an
open channel, its end's edge with its underside rounded at its foot on the
rim; without the patch its plate reaches 0.015 out of the body and the flat
past the rib loses a piece), cli.fcstd_bend_reported (every feature's
status ok at every radius).

## 2031

[2031-tkopengl-window-less-egl-context-draws-into-its-default-fbo-not-the-back-buffer.patch](../opencascade/2031-tkopengl-window-less-egl-context-draws-into-its-default-fbo-not-the-back-buffer.patch)

Test: none in geometry/tests, because the defect needs a window-less EGL
context of a driver that refuses GL_BACK there, which the OCCT-only tests
do not create. Checked with the reproducer above on NVIDIA 580.178.04
(Wayland EGL display, OpenGL 4.6 compatibility): without the patch the
error after SetWindow and both messages at the first frame and after a
resize; with it no error, the 4-sample scene FBO made at both sizes. In
MitCad on a headless GNOME Shell Wayland compositor on the same GPU, the
messages are gone and the view draws.

## 2140

[2140-brepoffset-crease-fading-into-a-smooth-face-keeps-its-branch-alone.patch](../opencascade/2140-brepoffset-crease-fading-into-a-smooth-face-keeps-its-branch-alone.patch)

Test: geometry/tests/port/p2140-crease-fading-into-a-smooth-face.cpp (ctest
geometry.port.2140), test_y_tube_shelled_inwards_with_its_ends_open: the
Y tube made of OCCT primitives (a cylinder and two quarter tori, fused),
shelled 2 mm inwards with its three ends open, Intersection join: one valid
solid, the wall 2 mm thick by points in the trunk, in both arms and under
the crotch, the volume that of the tube less the same tube of radius 8;
and geometry/tests/test_y_tube_crotch.cpp (ctest geometry.y_tube_crotch),
the same through MitCad's sweep, mirror and shell. It fails without the
patch (shown 2026-11-23 by tools/occt-port-proof.py).

## 2141

[2141-chfi3d-trace-of-the-walk-of-a-rounding.patch](../opencascade/2141-chfi3d-trace-of-the-walk-of-a-rounding.patch)

Test: none, because the patch only adds a trace and changes no result;
geometry/tests/test_y_tube_crotch.cpp --probe sets the variable round the
fillets it tries.

## 2142

[2142-chfi3d-no-start-on-a-section-narrower-than-a-vanishing-end.patch](../opencascade/2142-chfi3d-no-start-on-a-section-narrower-than-a-vanishing-end.patch)

Test: geometry/tests/test_y_tube_crotch.cpp (ctest geometry.y_tube_crotch),
test_crotch_rounded_6 and test_crotch_rounded_50: the Y tube's crotch
rounded with 6 and 50, one valid solid without a note or a smaller
radius, ending at both vanishing ends, passing the crotch's middle at the
ball's lowest point. It fails without the patch (shown 2026-11-23 by
tools/occt-port-proof.py).

## 2143

[2143-brepoffset-apex-cut-only-where-its-construction-has-a-solution.patch](../opencascade/2143-brepoffset-apex-cut-only-where-its-construction-has-a-solution.patch)

Test: geometry/tests/test_y_tube_crotch.cpp (ctest geometry.y_tube_crotch),
test_shell_after_rounding_6 and test_shell_after_rounding_50, and
cli.y_tube_crotch_reported. It fails without the patch (shown 2026-11-23
by tools/occt-port-proof.py).

## 2170

[2170-bopalgo-wiresplitter-vertex-met-a-period-apart.patch](../opencascade/2170-bopalgo-wiresplitter-vertex-met-a-period-apart.patch)

Test: geometry/tests/port/p2170-vertex-met-a-period-apart.cpp (ctest
geometry.port.2170), test_face_touching_itself_a_period_apart_rebuilt and
test_face_touching_itself_a_period_apart_cut: a cylinder's face without a
seam, built from scratch, whose outer wire passes one vertex at u = 0 and
at u = 2 pi and whose triangular hole touches it there, split by the
boolean's face builder from its own edges (one face of two wires) and
with a section line across it (two faces), in every order of the edges:
valid faces holding the face's area. The reported join of 31 bodies
(geometry.join_holds_inputs, from MITCAD_MITCAD_REPORTED) is one valid
body holding every body. Its failure without the patch is still to be
shown in the port's before/after run (mitcad#1986).

## 2050

[2050-brepoffset-intersection-round-a-periodic-curve-trimmed-over-its-edges-across-the-origin.patch](../opencascade/2050-brepoffset-intersection-round-a-periodic-curve-trimmed-over-its-edges-across-the-origin.patch)

Test: geometry/tests/test_shell_boss_on_corner.cpp,
test_boss_on_a_rounded_corner (ctest geometry.shell_boss_on_corner): the
plate 75 x 50 x 10 rounded 15 with the cylinder of radius 15 and 10 high on
a corner's axis, also with the radius and centre the reporter's sketch
solved to (14.999999999999996, 4e-15 off) and with the merged face's seam
where the cylinder meets the plate's side (as the reporter's design has
it), shelled 2 mm inside and outside with the cylinder's top and the
plate's bottom open, and offset 2 mm inward closed, with OCCT alone: valid
shapes of the volumes from the areas of the rounded rectangles and circles
within 1e-6. The reporter's design, with and without its roundings, is
shelled by tools/cli/shell-reported-test.cmake (never committed, read from
MITCAD_MITCAD_REPORTED). It fails without the patch (shown 2026-11-21 by
tools/occt-port-proof.py).

## 2228

[2228-chfi3d-rounding-whose-contact-line-folds-walked-in-pieces-the-twisted-one-filled-between-its-neighbours.patch](../opencascade/2228-chfi3d-rounding-whose-contact-line-folds-walked-in-pieces-the-twisted-one-filled-between-its-neighbours.patch)

Test: geometry.port.2228
(geometry/tests/port/p2228-contact-line-folding-at-crests.cpp),
test_wave_top_edge_rounded_past_its_crests: the band 24 wide and 10 high
between two sine waves (amplitude 8, wavelength 30), made with OCCT alone,
its walls bending at the crests with 2.85 mm, its upper top edge rounded
with OCCT's fillet at 2.5, 3, 5 and 8.5: done, one valid solid, the volume
(OCCT's Gauss-Kronrod integration; its default rule with an accuracy gave
the band 15382.3, not 14400) falling as the radius grows, by more than
half the corner's section (1 - pi / 4) r^2 along the edge and less than
r^2 along it; at 2.5 that section along the edge within 0.2 %. Without the
patch 3, 5 and 8.5 fail (the walk stops at the first cusp). Also geometry.fillet_wave_crests (the
same band through MitCad's fillet, one edge and both top edges; its
`--probe` traces OCCT's fillet at each radius) and cli.wavy_fillet_reported
(the reported STEP model and the other program's `.f3d` result, from
MITCAD_MITCAD_REPORTED). Its failure without the patch is still to be shown
in the port's before/after run (mitcad#1986).

## 2291

[2291-chfi3d-tight-rim-corner-obtuse-by-the-walls-normal-at-the-ball.patch](../opencascade/2291-chfi3d-tight-rim-corner-obtuse-by-the-walls-normal-at-the-ball.patch)

Test: geometry/tests/port/p2291-tight-rim-corner-obtuse-at-the-ball.cpp
(ctest geometry.port.2291),
test_top_rounded_past_a_cut_out_rim_whose_axis_lies_in_the_top: a block
whose top meets a concave quarter cylinder of radius 10, its axis in the
top's plane, the end face's edge with the cylinder rounded with 2 and then
its edge with the top with 3, with OCCT alone: valid, free of
self-interference, no face under 0.01 mm2, the corner's faces on the
surface the first rounding's own ball sweeps within 5e-4 mm and on the
ball by the centre along their normals within 2e-3 mm (the faces fitted
within 1e-4, the normals' error times rk = 2) (before, a torus running back over the
first rounding and a face of 0.0063 mm2);
test_top_rounded_with_the_rims_radius_stays_clean, the boundary (2 for
both): valid and clean with and without the patch. The reporter's design
is opened by tools/cli/fillet-tight-rim-corner-reported-test.cmake (never
committed, read from MITCAD_MITCAD_REPORTED). In the OCCT lab
(2026-11-23, its case 2291-cut-out-rim-corner) the same rounding by the
chain without the patch was invalid and self-interfering (4383.637326
mm3), with it valid and free of self-interference (4355.522879 mm3); the
lab's other 33 cases did not change. Not yet shown failing without the
patch by tools/occt-port-proof.py.

## 2284

[2284-brepgprop-gauss-joints-of-a-faces-pcurves-integrated.patch](../opencascade/2284-brepgprop-gauss-joints-of-a-faces-pcurves-integrated.patch)

Test: geometry/tests/port/p2284-joints-of-a-faces-pcurves-integrated.cpp
(ctest geometry.port.2284), test_joint_apart_along_v_integrated,
test_pcurve_off_its_edge_closed_in_space and test_closed_loops_unchanged:
half a cylinder of radius 10 and height 10, built from scratch, one of
whose edges' pcurves on its side face is changed by 1e-6 mm (the edge's
and its vertices' tolerances 1e-5 mm): valid bodies whose volume about
their middle and about points 100 mm away along X, Y and Z agrees within
1e-9 relative and equals pi R^2 H / 2 within 1e-9. The side line's pcurve
at u = pi ending 1e-6 short of the top: without the patch the volume
moves by 4.2e-7 relative along Y (the strip the joint leaves out). The
top arc's pcurve moved 1e-6 above its 3D curve: closing the joints alone
moved it by 4.2e-7 (the patch's first form, in the bundle check); the
ribbon to the 3D curve takes the strip away again. The half cylinder as
built keeps its volume. geometry.suite.fillet_corners,
test_two_roundings_mitred_at_a_short_edge: the patch's first form (the
joints alone) measured 16.0707129 mm3 removed against 16.0693324 from
booleans, past the test's 5e-5. The reported ring's
common with the union (geometry.join_holds_inputs, from
MITCAD_MITCAD_REPORTED) is within 1e-6 of the ring both ways and its
volume about each of three points within 1e-9 of the ring's.
geometry.fillet_tight_rim_corner, test_reported_body: each of the stored
bodies before and after the rounding and OCCT's rounding moves by at most
1e-3 mm3 with the point it is integrated about (without the patch 0.087,
0.132 and 0.144 mm3, shown in the OCCT lab's case 2284-tube-rim-volumes).
Its failure without the patch is still to be shown in the port's
before/after run (mitcad#1986).

## 2229

[2229-chfi3d-cap-leaving-the-end-face-across-a-tangent-edge-cut-by-the-face-beyond.patch](../opencascade/2229-chfi3d-cap-leaving-the-end-face-across-a-tangent-edge-cut-by-the-face-beyond.patch)

Test: geometry.port.2229
(geometry/tests/port/p2229-cap-leaving-the-end-face-across-a-tangent-edge.cpp),
test_cap_leaving_the_end_face_across_a_tangent_edge: the stepped block
rounded with 5 on eleven edges (by MitCad's rounding; OCCT's own fillet
does not build that body), its back's bottom edge chamfered with 4.5 and
4.9 by OCCT alone: one valid solid of the body's volume less its common
part with the bevel's wedge, the flat end faces of the exact shape's
areas; test_cap_wholly_across_a_tangent_edge, the chamfer of 5 (its cap
the chord of the band's edge, the end face gone), the same checks;
test_bevel_end_cut_by_the_half_balls, the chamfer of 5.5 and 7 (the end
cut by the half balls and the band, the patch's ChFi3d_ComputeCurves
part: each end's arc on a ball, a piece of a circle whose ends were found
in reverse order, trimmed the long way round the circle before, the
bevel's and the balls' wires crossing themselves), the same checks;
test_rounding_end_across_the_end_faces_lens, the rounding of 6 (its end
across the end face's lens between two crossings of one edge, the
patch's PerformIntersectionAtEnd crossing part: the face dropped before,
four edges in one face, volume 0) and of 7, the same checks;
test_cap_within_the_end_face, the chamfer of 4, as before;
test_rounding_as_wide_as_both_faces, the rounding and the chamfer of
exactly 10, the width of the bottom and the back (mitcad#2329: the
contacts touch each face at one point, the patch's SplitKPart and
ChFi3d_FilDS part), the same checks with the volume within 1e-6 and no
face under 0.01 mm2. Also geometry.suite.dressup_takes_face (the stepped
block's dressups of 10 through MitCad, and a ball swept over a square,
built from OCCT's primitives, its bottom and back ending in half circles,
rounded with 7 and 10). The
reported designs: cli.fillet_exact_reported (github-566, never
committed). In the OCCT lab (case 2329-ball-as-wide-as-both-faces: the
ball-swept square and a stand-in of the stepped block's end, a ball swept
over its end face's region) the rounding of 10 failed without the
patch's touch part ("StartSol echec": no domain on either face, no start
for the walk) and with it is one valid solid of the exact volume
(561.3195 of 561.3205 and 297.73099 of 297.73097 by vprops), the
shared cases and OCCT's blend and chamfer groups unchanged. Without the patch the probe of mitcad#2229 showed the invalid
shape 0.0036 mm3 short and end faces of area -0.69 (4.5) and -2.57 (4.9),
and at 5 a valid shape 0.058 mm3 short with end faces of area -3.06; with
the patch's first part 4.5 and 4.9 came out valid and exact (the end faces'
corner pieces 0.124 and 0.0043 mm2). Its failure without the patch is
still to be shown in the port's before/after run (mitcad#1986).
## 2306

[2306-chfi3d-corner-of-four-chamfers-meeting-in-a-plane-closed-by-a-planar-face.patch](../opencascade/2306-chfi3d-corner-of-four-chamfers-meeting-in-a-plane-closed-by-a-planar-face.patch)

Test: geometry/tests/test_fillet_bench_cases.cpp (ctest
geometry.fillet_bench_cases), test_chamfer_octahedron_all_edges: the
octahedron |x| + |y| + |z| <= 10 with all twelve edges chamfered sqrt(6),
four chamfers meeting at each vertex, by OCCT's chamfer alone and by
MitCad's Chamfer: one valid closed solid each, the volume 2752/3 and the
area 64 sqrt(3) + 192 sqrt(2) + 96 within 1e-6. On the port's tip without
the patch both paths failed, every corner's plate not done (the case's
known failures named mitcad#2306 until this patch). And
geometry/tests/port/p2306-corner-of-planar-chamfers-and-reversed-solid.cpp
(ctest geometry.port.2306): test_octahedron_chamfered_all_round_forward_solid
and test_octahedron_chamfered_all_round_oriented_solid, the octahedron
chamfered as a forward solid and as the reversed solid
BRepLib::OrientClosedSolid makes of its sewn shell, one valid solid of 26
planar faces, the volume and area exact within 1e-9;
test_reversed_box_blended_as_the_box, a box as a reversed solid around
its shell facing in, one edge chamfered 1 (995), a corner's three edges
chamfered and rounded 1, valid, with the faces, volumes and areas of the
box given forward. In the OCCT lab (DRAW's `chamf` and `blend`, the lab's
case 2306-octahedron-chamfer) the chain without the patch fails the
octahedron; with the corner part alone the reversed octahedron came out
invalid with the volume 490.67 and the reversed box's results invalid
with negative volumes; with both parts all are valid and exact. Its
failure without the patch is still to be shown in the port's before/after
run (mitcad#1986).

## 2272

[2272-brepblend-walk-ending-on-both-restrictions-takes-a-closed-guides-end-only-near-it.patch](../opencascade/2272-brepblend-walk-ending-on-both-restrictions-takes-a-closed-guides-end-only-near-it.patch)

Test: geometry/tests/test_fillet_nozzle_dome_junction.cpp (ctest
geometry.fillet_nozzle_dome_junction), test_foot_across_the_dome_edge: a
nozzle of radius 15 on a dome that runs on into a tube, its foot across the
circle where they meet, at four angles about the axis, rounded with 1.5 by
the kernel's fillet alone and by MitCad's, picked by either edge of the
foot's chain: one valid solid at the exact size without a note, the
material added the same at every angle; and cli.fillet_nozzle_dome_reported,
the reporter's design. Before the patch the kernel's fillet failed by the
tube edge at every angle and by the dome edge at one (the probe run of
mitcad#2272); with its first change alone, by the tube edge across the
seams (bundle-dev-132). The OCCT lab case 2272-nozzle-foot-on-dome-edge
fails without the patch (n0m, n0u by both edges, n270 by one half of its
chain) and builds every pick with it; the lab case 2272-nozzle (the
reporter's body before its copies' roundings, as .brep) fails without the
patch on the original nozzle by both edges and builds every edge of all
four feet with it. Its failure without the patch is still to be shown in
the port's before/after run (mitcad#1986).

## 2300

[2300-brepblend-no-twist-at-a-section-of-no-width.patch](../opencascade/2300-brepblend-no-twist-at-a-section-of-no-width.patch)

Test: geometry/tests/test_fillet_loft_rim.cpp (ctests
geometry.fillet_loft_rim.kernel_merge and kernel_keep): the rim between a
loft's side and a cylinder pulled from its end face, joined and split where
its rounding vanishes as MitCad's fillet gives it to the kernel, every
piece rounded with 2, 5 and 10 by the kernel's fillet alone, each build on
a copy of its own: done and valid (with patch 2301). In the OCCT lab (DRAW's
`blend` on the bodies `test_geometry_fillet_f_n fillet_loft_rim --probe` wrote) the chain
without the patch fails the top convex piece of the Merge loft with 5
("adjustment by reprocessing the non-written points"); with it the piece
builds. Its failure without the patch is still to be shown in the port's
before/after run (mitcad#1986).

## 2301

[2301-chfi3d-contact-end-on-an-arc-not-taken-at-a-crossing-farther-away.patch](../opencascade/2301-chfi3d-contact-end-on-an-arc-not-taken-at-a-crossing-farther-away.patch)

Test: geometry/tests/test_fillet_loft_rim.cpp (ctests
geometry.fillet_loft_rim.kernel_merge and kernel_keep, with patch 2300; and
the parts of MitCad's fillet, owner_merge, owner_keep, radii_merge,
pulls_merge, pulls_keep): the rim split where its rounding vanishes, every
piece rounded by the kernel's fillet alone, done and valid. In the OCCT lab
(the case 2300-loft-rim: the split bodies as .brep, each piece alone and
all at once with 2, 5 and 10, each on a freshly restored body) the chain
with 2300 but without this patch gives the Merge loft's top piece with 5
and its bottom piece with 10 invalid (BRepCheck_NotClosed, the second
contact's interference 0 to 0); with it every Merge build and every Keep
build with 5 and 10 is valid. The Keep loft's top and bottom pieces with 2
need patches 2303 and 2302 as well (mitcad#2390). Its failure
without the patch is still to be shown in the port's before/after run
(mitcad#1986).

## 2302

[2302-brepblend-walk-end-on-a-restriction-in-the-period-of-the-walk.patch](../opencascade/2302-brepblend-walk-end-on-a-restriction-in-the-period-of-the-walk.patch)

Test: geometry/tests/test_fillet_loft_rim.cpp (ctests
geometry.fillet_loft_rim.kernel_keep and radii_keep, with 2 mm): the Keep
loft's rim split where its rounding vanishes, its bottom convex piece
rounded with 2 by the kernel's fillet alone and by MitCad's fillet, done
and valid. In the OCCT lab (the case 2300-loft-rim, keep_r2_e7 and
keep_r2_all) the chain without the patch fails that piece ("PerformSurf :
Failed approximation!": the walk's end on the loft's periodic face a period
off its points before); with it the piece builds valid. Its failure without
the patch is still to be shown in the port's before/after run
(mitcad#1986).

## 2303

[2303-chfi3d-no-split-of-a-blend-at-a-minimum-of-noise-in-its-vanishing-end.patch](../opencascade/2303-chfi3d-no-split-of-a-blend-at-a-minimum-of-noise-in-its-vanishing-end.patch)

Test: geometry/tests/test_fillet_loft_rim.cpp (ctests
geometry.fillet_loft_rim.kernel_keep and radii_keep, with 2 mm): the Keep
loft's rim split where its rounding vanishes, all its pieces rounded at
once with 2 by the kernel's fillet alone and by MitCad's fillet, done and
valid. In the OCCT lab (the case 2300-loft-rim) the chain without the
patch crashes on the top convex piece with 2 (keep_r2_e11: a segmentation
fault in ChFi3d_CutConsumedFaces, after ChFi3d_FilDS read the spine past
its end at a sliver SplitSurf cut off), refuses all the pieces at once
with 2 (keep_r2_all, Failure_Overlap at the slivers' crossing), and gives
the bottom piece with 5 a sliver face (keep_r5_e7: 7 faces); with it all
of them build valid, keep_r5_e7 with 6 faces. Its failure without the
patch is still to be shown in the port's before/after run (mitcad#1986).

## 2365

[2365-chfi3d-kpart-cut-across-the-seam-of-a-holes-wall-under-the-blend.patch](../opencascade/2365-chfi3d-kpart-cut-across-the-seam-of-a-holes-wall-under-the-blend.patch)

Test: geometry/tests/port/p2365-counterbore-seam-under-rounding.cpp (ctest
geometry.port.2365): a block chamfered along its bottom with two
counterbores through the chamfer, each 1 mm from an end face, both walls'
seams towards +y, the chamfer's edges with the end faces rounded with 2 by
OCCT's fillet alone: test_each_end_edge_alone_as_its_mirror_image and
test_both_end_edges_as_mirror_images, valid solids whose two ends are each
other's mirror images (each end takes 28.0273 mm3, a grid of points round
the rim the same at both ends). In the OCCT lab (the case
2365-counterbore-seam-under-rounding) the chain without the patch takes
26.8059 mm3 at y = 20, with 17 faces against 14 at y = -20 (both edges:
22144.9018 mm3 and 18 faces); with it 22171.7075 mm3 and 14 faces at each
end alone, 22143.6803 and 15 together; the lab's other 45 cases unchanged.
The reported design: cli.fillet_counterbore_seam_reported (GitHub #635).
Its failure without the patch is still to be shown in the port's
before/after run (mitcad#1986).

## 2383

[2383-brepoffset-crease-split-in-several-edges-trimmed-once-and-oriented-in-each-face.patch](../opencascade/2383-brepoffset-crease-split-in-several-edges-trimmed-once-and-oriented-in-each-face.patch)

Test: geometry/tests/port/p2383-crease-split-in-several-edges.cpp (ctest
geometry.port.2383): a cone standing on a ring with notches cut up from the
ring's top through its wall, shelled 2 mm inside with Sharp corners by
OCCT's thick solid alone, the boss top and the foot open:
test_box_notch_floor_in_the_ring_top (a box notch, the body's axes up) and
test_round_notches_one_and_five (one and five notches of the reported
shape, the axes down as a revolve's): one valid solid each time, the wall
2 mm behind each notch, five notches adding five times the wall one adds.
MitCad's shell on the same bodies: geometry.shell_notched_cone; the
reported design: cli.shell_sharp_reported (GitHub #642). In the OCCT lab
(the case 2383-cone-notch-on-ring-top) the chain without the patch gives
both an invalid solid (the box notch with the axes up: 315757 mm3, the
offset shell in two; five notches: 344949 mm3), with it valid solids of
50882.6 and 53054.3 mm3 (that without notches, 49807.6, plus five times
what one notch adds, 649.3). Its failure without the patch is still to be
shown in the port's before/after run (mitcad#1986).

## 2384

[2384-intwalk-walk-end-put-on-a-boundary-within-a-room-scaled-to-the-parameter-range.patch](../opencascade/2384-intwalk-walk-end-put-on-a-boundary-within-a-room-scaled-to-the-parameter-range.patch)

Test: geometry/tests/port/p2384-walk-end-on-a-boundary-at-any-parameter-scale.cpp
(ctest geometry.port.2384),
test_arc_length_loft_section_reaches_the_tangent_points,
test_arc_length_loft_joined_to_its_mirror_image and
test_unit_parameter_loft_unchanged: MitCad's loft from a circle of radius
170 at z = 315 to one of radius 85 at z = 0 centred at x = 225 (its side
parametrized by arc length) and its mirror image about x = 0: the section
of the two sides ends on both points where they are tangent, (0, 170, 315)
and (0, -170, 315), within 1e-6 mm, and the kernel's union is one valid
solid of the union's volume (twice the loft's half at x >= 0) reaching
x = -310 and 310; the kernel's own loft of the same circles gives both as
before. Also geometry.mirror_loft_join (MitCad's join, alone and with the
design's end extrusions) and the reporter's design in cli.shell_reported
(GitHub mitcad/Mitcad#641). In the OCCT lab (the case
2384-loft-mirror-join, MitCad's loft and its mirror image as B-rep files)
the chain without the patch gives a section of 4 edges ending 0.004288 mm
from (0, -170, 315) and a fuse of 3 faces, the loft's volume and x from
-171.9; with it 5 edges ending on both points and a fuse of 5 faces,
27 047 300 mm3, x -310.9 .. 310.9, valid. The 44 other shared cases are
unchanged. OCCT's boolean group (4093 cases) against the chain without
the patch: none fixed or broken, 3304 the same, 786 skipped, 2 failing
with and without it (bsection/B6, volumemaker/E5), and periodicity/A2 OK
with a changed log: a box made periodic, planar faces only (which never
reach PutToBoundary, called by the parametric surfaces' intersection),
its twin faces listed in another order (a centroid at x 12.0455 for
12.9545, the mirror about 12.5).

## 2415

[2415-brepoffset-seam-only-where-the-face-has-it-twice-and-an-intersection-chain-kept-whole.patch](../opencascade/2415-brepoffset-seam-only-where-the-face-has-it-twice-and-an-intersection-chain-kept-whole.patch)

Test: geometry/tests/port/p2415-seam-only-where-the-face-has-it-twice.cpp
(ctest geometry.port.2415): a disk with an arm whose flat sides are tangent
to it, the disk's seam on one tangent line, shelled 2 and 1 mm inside with
Sharp corners by OCCT's thick solid alone: test_seam_on_tangent_line_plain
(the disk's top open) and test_seam_on_tangent_line_boss_and_rims (a boss
on the arm's end, its top open, the disk's rims rounded 3 mm, as GitHub
#642's second design has it): one valid solid each time, of the volume the
same body gives with its seam at +x, the arm's side on the seam with its
wall. MitCad's shell on the same body: geometry.shell_seam_on_tangent_edge;
the reported designs: cli.shell_sharp_reported (GitHub #642's second
design, Sharp 2 and 1 mm with the boss top open; GitHub #645's loft cut to
a slot, closed 2 mm, the patch's second part, which no synthetic body
reproduces yet). In the OCCT lab (the case
2415-seam-on-tangent-edge-and-slot-loft) the chain without the patch gives
for the plain body a valid solid of 147950 mm3 at 2 mm (36384.7 with the
seam at +x) and no result for the boss body (43304.5 with the seam at +x);
with it the volumes of the seam at +x; #645's split body's closed offset
1 and 2 mm inside, Sharp and Rounded, gives no shape without the patch and
valid solids of 79844.0 and 68937.2 mm3 with it. The lab's shared set (45
cases) shows no other change (the five-notch body of
2383-cone-notch-on-ring-top keeps 53054.3 mm3); OCCT's blend and chamfer
groups are the same (670 same, none fixed or broken), the offset and
thrusection groups break and fix none, their 19 "changed results" the same
values in another order or differences at round-off (the same cases change
between two runs of the chain without the patch). It fails without the
patch (shown 2026-12-07 by tools/occt-port-proof.py).

## 2418

[2418-brepoffset-crease-turning-inside-its-edge-joined-across-the-tangency-and-a-vanishing-tip-cut.patch](../opencascade/2418-brepoffset-crease-turning-inside-its-edge-joined-across-the-tangency-and-a-vanishing-tip-cut.patch)

Test: geometry/tests/port/p2418-crease-turning-from-concave-to-convex.cpp
(ctest geometry.port.2418): GitHub #641's three-way pipe built from MitCad's
loft (its side parametrized by arc length) and the kernel's cylinders,
union, mirror and fillet, shelled 5 and 2 mm inside with its three ends open,
Sharp, by OCCT's thick solid alone (tolerance 1e-6, as MitCad's Shell):
test_pipe_crotch_sharp_5 and _2 (the crease between the lofts tangent at
both ends) and test_pipe_crotch_rounded_5 (the crotch rounded 20 by the
kernel's fillet, the rounding vanishing at the top circle): one valid solid
of the volume measured with patches 2418 and 2433 (within 1e-5: 2522285.2,
1019549.1 and 2512531.0 mm3; the lab's bodies, built in DRAW from the
stored loft and cylinders, give volumes 0.04 to 0.1 % apart, and the
reported design 2511954.5 and 2520204.5 in MitCad against the lab's
2512228.5 and 2521317.4: different bodies, not a change of the result, as
the lab's case with patch 2433 after 2418 gives its values unchanged),
points half the wall inside
the loft's side and the top cylinder in the solid, a millimetre past the
wall in the cavity. The reported design: cli.shell_reported
(shell_reported641.json, Sharp 5 mm with and without Fillet5). In the OCCT
lab (the case 2418-pipe-shell) the chain without the patch gives no thick
solid Sharp for any of the three bodies at 5 mm, nor for the reported and
the unrounded ones at 2 mm; with it valid solids of 2.51223e6, 1.01575e6
(reported), 2.52132e6, 1.0185e6 (unrounded) and 2.5131e6 mm3 (the kernel's
fillet), Rounded unchanged (2.5118e6). The lab's shared set (48 cases) shows
no other change; OCCT's blend and chamfer groups are the same (none fixed,
broken or changed); the offset group fixes none, lists compshape A3 as
broken (a known problem, BAD in its log: its TODO line) and 18 "changed
results" that are not the patch's: the case 2418-offset-group-samples runs
those 19 cases alone, with the same results with and without the patch.
It fails without the patch in the OCCT lab at its place in the chain, as
it does not come out alone at the port's tip (2 December 2026,
mitcad#2833: the lab case's results before and with it as above, and the
kernel's fillet body at 2 mm gives no thick solid before it either,
1015349.7 mm3 with it, in
[opencascade-before-after.md](opencascade-before-after.md)); with its
ctest the failure is still to be shown in the port's before/after run
(tools/occt-port-proof.py).

## 2433

[2433-brepoffset-face-vanishing-beside-a-removed-face-closed-by-it.patch](../opencascade/2433-brepoffset-face-vanishing-beside-a-removed-face-closed-by-it.patch)

Test: geometry/tests/port/p2433-face-vanishing-beside-a-removed-face.cpp
(ctest geometry.port.2433): a box 40 x 30 x 20, its top edges rounded 2 mm,
shelled inside with the top open and Sharp corners by OCCT's thick solid
alone, 3 and 4 mm (test_rounded_top_open_wall_thicker_than_rounding): one
valid solid of the body's volume less the cavity (40 - 2w) x (30 - 2w) x
(20 - w), the corner the rounding fills in the wall. In the OCCT lab (the
case 2433-rounded-top-open) the chain without the patch gives no result for
the rounded box at 3 and 4 mm; with it 10010.9 and 12618.9 mm3, valid, and
every other line of the case the same (the sharp box at 1 to 4 mm; the
rounded box at 1 and 2 mm Sharp and at any wall Rounded, and GitHub #645's
split body with its top open at 1 to 3 mm: no result or invalid, before and
after). The lab's shared set (49 cases with this one) shows no other change;
OCCT's offset group breaks and fixes none (662 same, 130 failing in both),
its 21 "changed results" the same values in another order (16) or
differences at round-off (5; the masses of offset/shape_type_a/A1, 2e-4
apart, come out so in a run of another chain without this patch too). The port's before/after run (mitcad#1986, 26.11.2026) shows its test failing without the patch (with 2462 and 2463 reverted too): the thick solid is not done.

## 2463

[2463-brepoffset-arc-join-face-vanishing-beside-a-removed-face.patch](../opencascade/2463-brepoffset-arc-join-face-vanishing-beside-a-removed-face.patch)

Test: geometry/tests/port/p2463-arc-join-face-vanishing-beside-a-removed-face.cpp
(ctest geometry.port.2463): a box 40 x 30 x 20, its top edges rounded 2 mm,
shelled inside with the top open and Rounded corners (the arc join) by
OCCT's thick solid alone, 3 and 4 mm (test_rounded_top_open_arc_join): one
valid solid of the body's volume less the cavity (40 - 2w) x (30 - 2w) x
(20 - w), the corner the rounding fills in the wall. In the OCCT lab (the
case 2433-rounded-top-open) the chain without the patch gives no result for
the rounded box Rounded at 3 and 4 mm; with it 10010.9 and 12618.9 mm3,
valid, and every other line the same. The lab's shared set (49 cases)
shows no other change. OCCT's blend, chamfer and offset groups break
nothing (1334 same, 167 failing in both), their 18 "changed results" the
same values in another order; offset/compshape/A3 (an arc-join thick solid
with two faces removed, marked OCC23068) came out right in that run, but it
gives the right volume (3.0764e+06) or a wrong one from run to run on one
build (3 runs in 8 wrong with 2462 too), and neither patch's code runs on
it (no face vanishes there): noise, not a fix. The port's before/after run (mitcad#1986, 26.11.2026) shows its test failing without the patch (with 2462 reverted too): the thick solid is not done.

## 2462

[2462-brepoffset-wall-strip-at-a-removed-face-met-tangentially.patch](../opencascade/2462-brepoffset-wall-strip-at-a-removed-face-met-tangentially.patch)

Test: geometry/tests/port/p2462-wall-strip-at-a-removed-face-met-tangentially.cpp
(ctest geometry.port.2462): a box 40 x 30 x 20, its top edges rounded 2 mm,
shelled inside with the top open by OCCT's thick solid alone, 1 and 1.5 mm,
Sharp and Rounded (test_top_open_wall_no_thicker_than_rounding): one valid
solid of the body's volume less the cavity computed from the inner
roundings (3822.835 and 5502.710 mm3 in the OCCT lab, within 1e-6 of it),
a point in the wall under the top's edge in it, one past the strip and one
in the inner rounding's quarter not. In the OCCT lab (the case
2462-top-open-met-tangentially, a fresh copy of the body per run) the chain
without the patch gives no result Sharp and an invalid solid Rounded for
the box at 1 mm, and no result for GitHub #645's body with its top open at
1 and 2 mm; with it one valid solid each (3822.8; 9595.7 and 18284.9 mm3,
Rounded 9595.6 and 18284.9); the box at 2 mm and the body at 3 mm give no
result before and after. The case 2433-rounded-top-open differs in the
same lines (its loft's Rounded runs, after its failed 3 mm runs on the same
body, come out invalid there). The lab's shared set (50 cases) shows no
other change. OCCT's blend, chamfer and offset groups: 1334 same, 167
failing in both, 18 "changed results" the same values in another order,
and offset/compshape/A3 wrong in that run (see 2463: it flips from run to
run). The port's before/after run (mitcad#1986, 26.11.2026) shows its test failing without the patch (alone): the thick solid is not done.

offset/shape_type_a/A1 (a shell offset 0.01, complete intersection, arc
join; no face removed) showed another set of face areas and volume in the
group's end script in a bundle's check (0.598031 and 0.0709646 for 0.597674
and 0.0709518). Those are OCCT's coarse default measures; on one build with
the patch they come out as either set from run to run (4 runs: two of
each), with the faces in another order, while the precise measures are the
same in every run (both large faces 0.5978470 mm2, the volume 0.0709586,
the test's 0.0709583): run-to-run noise of the coarse integration, the
same shape, neither a correction nor a regression.

## 2457

[2457-brepoffset-spindle-torus-enlarged-up-to-its-apexes-and-no-shape-reported.patch](../opencascade/2457-brepoffset-spindle-torus-enlarged-up-to-its-apexes-and-no-shape-reported.patch)

Test: geometry/tests/port/p2457-spindle-torus-enlarged-up-to-its-apexes.cpp
(ctest geometry.port.2457, mitcad#3044), each of the patch's two changes
alone, as only this patch makes them at the port's tip. (1) OCCT's
enlargement of an offset face (BRepOffset_Tool::EnLargeFace with the
offset's defaults) on a spindle torus of major radius 0.6 and minor 1.4,
the reported body's: the outer quarter (v from 3pi/2 to 2pi) runs from the
apex at v = 4.26948 to 6.75442, a valid face with one degenerated edge
(test_spindle_torus_outer_quarter_stops_at_the_apex), a band of its inner
part (v from 2.2 to 3.0) from the apex at 2.01371 to 3.54832, one
degenerated edge (test_spindle_torus_inner_band_stops_at_the_apex), the
outer quarter of the torus' offset surface by 0.2 from its own apex at
4.32799 (test_offset_spindle_torus_stops_at_its_own_apex), and a ring torus
(major 2, minor 1) as before, from 4.24115
(test_ring_torus_enlarged_as_before). (2) Offsets whose unwinding keeps no
shell are not done with BRepOffset_UnknownError: a plate 10 x 10 x 1 with
its top moved 2 mm down, past its bottom, every other face at 0
(test_plate_top_moved_past_its_bottom_not_done), and OCCT's own
offset/shape_type_i/B8, a torus of radii 10 and 10 over v from 0 to 45
degrees offset 1 mm, was the second such case. Since mitcad#4387 the
case also accepted the offset done as a valid solid of the exact volume
11 463.134 by Pappus, which it builds once the offset of a face on such a
torus is the torus of the offset minor radius; with patch 4307 in the
chain (mitcad#4307) it is expected done, valid, within 1e-4 of that volume
(test_torus_band_offset_done_since_4307): the plate alone shows the
unwinding keeping no shell at the port's tip, and done with a null shape
is wrong. In
the OCCT lab at the port's tip, 2457 reverted alone by hand in a slot
holding the whole chain (the chain without it does not apply: 2494 is
rebased onto it), the case 3044-spindle-torus-enlarged-to-its-apexes gives
without the patch the outer quarter from 4.24115, past the apex, with no
degenerated edge, the inner band from 1.65168, the offset surface's quarter
from 4.24115, the ring the same (4.24115), and success with a null shape
for the plate, the B8 torus and the reported body with its inner torus
moved 3 mm; with it the values above and "not done" for all three (3
December 2026). The face on the offset surface is invalid in that DRAW
check with and without the patch (its edges carry no 3D curve), so the
test checks only its range. Its ctest is still to be shown with and without
the patch in the port's before/after run (tools/occt-port-proof.py).

Test: tools/cli/offset-face-shell-roundings-reported-test.cmake (the cli
test cli.offset_face_shell_roundings_reported, the reported design of
GitHub #678 by its content id under MITCAD_MITCAD_REPORTED, skipped
without it): Offset Face 2 mm on one straight inner rounding (15698.12
mm3), the inner torus alone (17144.75 mm3 with patch 2459) and three faces without the
torus (21170.71 mm3) build, and so do all four faces and the torus with
Tangent Chain (23801.198 mm3, valid, with patch 2418 before this one; on
the chain without 2418 one edge of that result is out of tolerance, see the
patch's notes). No synthetic body reproduces the effect of
the spindle torus' enlargement on a whole offset yet (the enlargement
itself is the ctest above): a body revolved from a quarter of a
spindle torus' section (the lab case 2457-spindle-torus-quarter) offsets
the same with and without the patch. In the OCCT lab (the case
2457-shell-roundings-offset, the reported body exported from the design)
the chain without the patch gives no result for the four faces, the torus
or the top plane moved (no offset of that body gives one: the outer top
plane moved 0.5 mm neither); with it the body closes, 23808.40 mm3, one
edge invalid (a tolerance of 2.9 mm). The lab's shared set (52 cases with
these two) shows no other change. OCCT's groups blend, chamfer and offset
(26.11.2026, on the branch's chain): none broken, blend and chamfer the
same. Where the patch acts was traced (a line printed wherever it stops a
spindle torus, makes a face at an apex or reports no shape): 14 offset
cases, every one the same with and without it (offset/faces_type_i D6, J9,
K2, K4, K8 and shape_type_i F7, F9 OK; faces_type_i C3, C7, D2, D3, D4 and
shape_type_i B8, F6 failing either way, the last two now FAILED, not done,
where they were BAD, an empty result). Its 17 to 20 "changed results"
(compshape A2, A5 to A7, faces_type_a A5, A8, A9, shape_type_a A1 to A4, A6
to A9, B1, B2, B4 to B6) are none of these: the same result volume and the
same face areas in another face order (offset/shape_type_a/A8: centres at
1e-16 and two mirror faces swapped), and two runs of the chain without the
patch differ from each other in the same way. compshape/A3 (OCCT's own
TODO ?OCC23068, a failure it expects at times) comes out 1.43293e+07 mm3
and invalid without the patch too (in one of two runs; with it in one of
three), the patch not acting in it. It passes without the patch in the
OCCT lab at the port's tip: the later patch 2631 closes the reported body
the same way without it (23808.40 mm3, one edge invalid, as on the chain
up to 2631 without this patch, while on the chain up to 2539 without it
the offset gives no result), so at the tip the lab case does not single
this patch out; at its place in the chain it fails without the patch (no
result for the four faces, the torus or the top) and passes with it (2
December 2026, mitcad#2833, in
[opencascade-before-after.md](opencascade-before-after.md)). The cli test
moves the faces 2 mm, as the lab case, so at the tip it passes without the
patch too (its moves were not run in MitCad without the patch; the lab
case gives the same 23808.40 mm3 either way); the ctest above is the one
that singles the patch out there (mitcad#3044).

## 2459

[2459-bopalgo-defeaturing-adjacent-face-extension-limit.patch](../opencascade/2459-bopalgo-defeaturing-adjacent-face-extension-limit.patch)

Test: `cli.offset_face_shell_roundings_reported`, the torus-only move.
On macOS the original 74.59 mm extension discarded an original planar
face when removing the curved wall. The shorter 4.66 mm extension leaves
one valid solid with 81 faces and no free edges. The exported solid has
a volume of 17144.746375 mm3, against 17144.746331 mm3 from the ring's
independent cross-section calculation. An isolated build of the patched
library and its CLI callers passes all the reported face selections in
sequence. The regression keeps the volume tolerance, the topological
name checks and the original expectations for the other selections.

## 2488

[2488-brepoffset-arc-join-tubes-and-corners-between-faces-of-different-offsets.patch](../opencascade/2488-brepoffset-arc-join-tubes-and-corners-between-faces-of-different-offsets.patch)

Test: geometry/tests/port/p2488-arc-join-between-faces-of-different-offsets.cpp
(ctest geometry.port.2488): a box 60 x 40 x 20 offset 2 mm outward with the
arc join and its bottom at 5 mm (SetOffsetOnFace) by OCCT's offset alone,
its top open (a thick solid) and whole (test_box_bottom_thicker_rounded):
one valid solid of 20000 + 1780 pi / 3 and of 72800 + 2396 pi / 3 mm3 (the
tubes along the bottom's edges from 5 mm down to 2 mm out, the bottom's
corners eighths of an ellipsoid); a wedge whose leaning side meets the
bottom at corners that are not square (test_wedge_corner_not_square): one
valid solid, the faces round those corners at the bottom's 5 mm, the left
side at its 2 mm. In the OCCT lab (the case 2488-own-offsets-rounded) the
chain without the patch gives every face the bottom's 5 mm (the box open
37759.6 and whole 101948.0 mm3, the cylinder with its side at 4 mm 23327.3
and whole 67766.2, the wedge's left side at 5 mm); with it 21864.0,
75309.1, 19957.5 and 61026.4 mm3 (the expected volumes), all valid, the
wedge's left side at 2 mm, and the lines without a rounding between
different offsets (the box inside, the box without own offsets) the same.
The lab's shared set (53 cases with this one) shows no other change; OCCT's
offset group breaks and fixes none (681 same, 131 failing in both), its one
"changed result" the mass of offset/shape_type_a/A1 at round-off, as noted
under 2433. It fails without the patch: the test does not build without it
(shown 2026-12-07 by tools/occt-port-proof.py).

## 2494

[2494-brepoffset-rounding-of-chained-sides-vanishing-beside-a-removed-face.patch](../opencascade/2494-brepoffset-rounding-of-chained-sides-vanishing-beside-a-removed-face.patch)

Test: geometry/tests/port/p2494-rounding-of-chained-sides-vanishing-beside-a-removed-face.cpp
(ctest geometry.port.2494), OCCT's thick solid alone, the top open, 3 mm
inside, Sharp and Rounded: a box 40 x 30 x 20 with its top edges rounded
2 mm, one rounding's edge on the top split by a vertex (a rounding of five
edges; test_box_rounding_of_five_edges), and a slot 50 x 20, 15 high, its
top edges rounded 2 mm (walls meeting tangentially;
test_slot_walls_met_tangentially): one valid solid of the body's volume
less the body offset inside with sharp edges up to the top (10010.9 and
9327.8 mm3 in the OCCT lab). In the OCCT lab (case
2494-chained-rounding-and-seam-run, a fresh copy per run) the chain without
the patch gives no result for the box (Sharp and Rounded) and for the slot
Sharp (Rounded 9327.8 mm3 before and after), no result Rounded for GitHub
#645's loft without its rounding at 1, 2 and 3 mm (now 9576.7, 18526.8 and
26868.3 mm3, as Sharp before and after) and no result for the loft with its
rounding at 3 mm Sharp (now 26653.3 mm3); the loft with its rounding at
3 mm Rounded gives no result before and after. Of the lab's shared set (54
cases) 2433-rounded-top-open and 2462-top-open-met-tangentially differ in
the same lines (the loft at 3 mm Sharp now built; 2433's loft Rounded at 1
and 2 mm, after its failed 3 mm run on the same body, now valid), nothing
else. OCCT's blend, chamfer and offset groups against the chain without
the patch: 1352 same, 167 failing in both, none fixed, broken or changed;
offset/compshape/A3 right in that run (it flips from run to run, see 2463).
Rebased onto 2457 and 2488 (line offsets only): the same shared cases differ
in the same lines (54 run), and the groups give 1353 same, 167 failing in
both, nothing fixed, broken, changed or random.
The port's before/after run (mitcad#1986, 26.11.2026) shows both its tests
failing without the patch (alone): the thick solid is not done.

## 2535

[2535-brepoffset-arc-join-wall-across-vanishing-faces-to-a-chain-of-cap-edges.patch](../opencascade/2535-brepoffset-arc-join-wall-across-vanishing-faces-to-a-chain-of-cap-edges.patch)

Test: geometry/tests/port/p2535-arc-join-wall-chain-across-a-vanishing-rounding.cpp
(ctest geometry.port.2535), OCCT's thick solid alone, the top open, 3 mm
inside, Rounded: a box 40 x 30 x 20 with its top edges rounded 2 mm, the
edge where one long rounding meets its wall split by a vertex
(test_wall_of_two_edges_to_the_rounding), and the same with that edge and
the rounding's edge on the top split at different places
(test_chains_on_both_sides_of_the_rounding): one valid solid of the body's
volume less the box offset inside with sharp edges up to the top (10010.9
mm3 in the OCCT lab). In the OCCT lab (case
2535-wall-chain-across-vanishing-rounding, a fresh copy per run) the chain
without the patch gives for the first box Rounded a "valid" solid of absurd
volume, for the second no result, and for GitHub #645's loft with its
rounding at 3 mm Rounded no result; with the patch 10010.9, 10010.9 and
26653.3 mm3, as Sharp before and after. Of the lab's shared set (55 cases)
2433-rounded-top-open, 2462-top-open-met-tangentially and
2494-chained-rounding-and-seam-run differ only in that loft's Rounded run at
3 mm (now built), nothing else. OCCT's blend, chamfer and offset groups
against the chain without the patch: 1353 same, 167 failing in both,
nothing fixed, broken, changed or random. It fails without the patch
(shown 2026-12-07 by tools/occt-port-proof.py).

## 2539

[2539-hlr-polygonal-hiding-by-faces-seen-edge-on.patch](../opencascade/2539-hlr-polygonal-hiding-by-faces-seen-edge-on.patch)

Test: geometry/tests/port/p2539-polygonal-hiding-within-the-hiding-triangle.cpp
(ctest geometry.port.2539), OCCT's polygonal hidden-line removal alone
(HLRBRep_PolyAlgo with OCC28784's projector): a flat triangular sliver seen
almost edge on and a plate whose long top edge runs along it at a shallow
angle, almost in its plane, in the coordinates the reported view's
triangulation had (test_sliver_along_an_edge): no part of the edge left of
the sliver hidden, and 130.8 mm of it seen there. In the OCCT lab the chain
without the patch hides 130.8 mm of that edge (case 2539-sliver-along-edge),
130.8 mm of the reported upper shaft's outline beside the collar half alone
at 1:2 and 1:5 (2539-shaft-collar-pair) and 109.6 mm of the shafts'
outlines in the reported bodies at 1:2 and 1:5, none at 1:1 and 1:10
(2539-shaft-ends); with the patch none in all three. Of the lab's shared set
(62 cases) only these three differ. OCCT's hlr group is not in the lab's
suite. It fails without the patch (shown 2026-12-07 by
tools/occt-port-proof.py). Reported design:
tools/cli/drawing-shaft-outlines-reported-test.py
(cli.drawing_shaft_outlines_reported), GitHub #765's drawing at 1:1, 1:2,
1:5 and 1:10 with and without hidden edges, and (mitcad#2676, GitHub #729)
the drawing made from the Browser of that design as a component: its front
Base View and Projected Views to the right and below placed at the four
scales, and placed at 1:1 then rescaled to 1:2 and 1:5, every long line
drawn seen at 1:1 drawn without a gap at the other scales.

## 2542

[2542-brepoffset-crease-split-at-a-sphere-pole-cut-there.patch](../opencascade/2542-brepoffset-crease-split-at-a-sphere-pole-cut-there.patch)

Test: geometry/tests/port/p2542-crease-split-at-a-sphere-pole-cut-there.cpp
(ctest geometry.port.2542), OCCT's thick solid alone, the ends open, 2 mm
inside, Sharp: a box 120 x 96 x 60 with a groove of radius 5 on each long
side ending at z = 32 in a flat end (test_box_flat_ended_groove) and in a
quarter sphere whose pole lies on the side's edge
(test_box_ball_ended_groove), checked against the body less the cavity of
the points 2 mm or more inside every kept face (by hand: 73605.4 and
73565.0 mm3), and GitHub #720's body made of primitives (test_report_body)
against the closed offset 2 mm inside with the ends kept (74600.0 mm3). In
the OCCT lab (case 2542-channel-meets-groove) the chain without the patch
gives a valid but 3158.7 mm3 short wall for the flat end (the grooves' walls
missing) and invalid shapes for the ball end and the report's body (the
side's offset a disc); with it 73605.4, 73565.1 and 74599.8 mm3, valid; the
report's body at 3 mm 110813.0 (closed offset 110814.0). Of the lab's shared
set (56 cases) only 2542-channel-meets-groove differs. OCCT's blend,
chamfer and offset groups against the chain without the patch: 1353 same,
167 failing in both, nothing fixed, broken, changed or random. (An earlier
run of the patch showed offset/shape_type_a/A1 changed within its
tolerance and offset/compshape/A3 random: A1 gives 0.0709518 or 0.0709646
from run to run in one session with the patch's new paths not taken at
all.)
Reported design: tools/cli/shell-sharp-reported-test.cmake
(cli.shell_sharp_reported), GitHub #720's design at its marker, both round
ends removed, 2 and 3 mm inside, Sharp (shell_sharp_reported591.json).
It fails without the patch (shown 2026-12-07 by tools/occt-port-proof.py,
reverted together with 2968, which changes the same lines).

## 2623

[2623-shapeupgrade-unifysamedomain-trim-on-the-periodic-bspline-made.patch](../opencascade/2623-shapeupgrade-unifysamedomain-trim-on-the-periodic-bspline-made.patch)

Test: geometry/tests/port/p2623-closed-surface-merged-across-its-closure.cpp
(ctest geometry.port.2623), OCCT's face merge alone with B-spline faces
joined, as the booleans' SimplifyResult: the outer half of a ring revolved
from the exact rational circle of radius 3 round (10, 0, 0) (a surface of
revolution closed in v, not periodic), cut to y >= 0 so that two of its
faces meet at the circle's start
(test_faces_merged_across_the_closure_of_a_surface_of_revolution): one
valid face on the trimmed periodic B-spline, 4 faces, the volume
(pi (10 + 4 / pi) 9 pi / 2, 500.68 mm3) within 1e-3; and a half tube of
radius 10 and height 10 whose side is a rational B-spline closed in u, not
periodic (test_input_bspline_not_made_periodic_in_place): merged into 4
faces with the input's side surfaces not periodic afterwards. In the OCCT
lab (case 2623-closed-surface-merged-across-its-closure, the same bodies
made in DRAW) the chain without the patch throws on the ring
("Standard_ConstructionError: Geom_RectangularTrimmedSurface::V parameters
out of range", the reported design's message) and makes both of the
tube's input side faces' surface periodic; with the patch the ring merges
into 4 valid faces of 500.7 mm3, one on a periodic B-spline, and the
tube's input surfaces stay not periodic. Of the lab's shared set (58
cases) only this case differs. OCCT's heal and offset groups against the
chain without the patch: 2327 same, 174 failing in both, nothing fixed,
broken or changed; offset/compshape/A3 random (as in 2542's run).
Reported design: tools/cli/extrude-replace-reported-test.cmake
(cli.extrude_replace_reported), GitHub #674's design, the reporter's Join
of the tab on the rim up to the body: no failed merge in the boolean
trace, the rib ends still merged with the rounding
(extrude_replace_reported674.json). It fails without the patch (shown
2026-12-07 by tools/occt-port-proof.py).

## 2582

[2582-chfi3d-whole-rims-rounded-closing-a-cap-to-a-pole-or-taking-every-face-away.patch](../opencascade/2582-chfi3d-whole-rims-rounded-closing-a-cap-to-a-pole-or-taking-every-face-away.patch)

Test: geometry/tests/port/p2582-whole-rims-at-their-radius.cpp
(ctest geometry.port.2582), OCCT's fillet alone, each result one valid
solid of the exact volume (Pappus) within 1e-8 relative:
test_cylinder_rim_closed_to_a_pole (a cylinder 5 x 10, its top rim
rounded with 5: one sphere face about (0, 0, 5), area 50 pi, no face at
the top, the bottom a whole disc), test_both_rims_a_ball (then the bottom
rim: two hemispheres of one sphere, 500 / 3 pi), test_rim_in_two_arcs
and test_boss_on_a_plate (the second geometries: the rim in two half
arcs, the patch's ChFi3d_SpineWholeCircle over several edges, and a boss
on a plate), test_annulus_four_rims_a_torus (annuli 40 / 20 and 30 / 10,
10 high, their four rims rounded with 5 in one go: four toroidal faces of
radii 15 or 10 and 5 about the axis, 2 pi^2 R 25),
test_annulus_rounding_ridden_on_both_sides (both bottom rims and the top's
outer one: the bottom outer rounding met by another on both its faces,
the patch's ChFi3d_FilDS part) and, the boundaries,
test_near_and_part_roundings_unchanged (the cylinder's rim and the
annulus's four rims at 4.99, the bottom outer rim with both top rims at
5). In the OCCT lab (case 2582-whole-rims-at-their-radius) the chain
without the patch gives the cylinder invalid (773.498012 mm3, the cap kept
beside the hemisphere), fails the ball, the annuli and the cube of
mitcad#1922 (no result), gives the boss on a plate invalid (2507.321699)
and the three rims invalid (3206.591696), the rim in two arcs 1e-4 mm3
over (walked); with it each is exact and valid (the cube 523.630190, its
exact shape's 523.6302); the boundaries and a cylinder under a spherical
cap (not covered, it fails either way) the same. Of the lab's shared set
(57 cases) only 2582-whole-rims-at-their-radius differs. OCCT's groups
blend, chamfer and offset against the chain without the patch: 1353 same,
167 failing in both, nothing fixed, broken, changed or random.
Designs: tools/cli/tests/fillet_whole_rims.json (cli.fillet_whole_rims:
GitHub #741's three designs made from commands, at their size without a
note), tools/cli/fillet-whole-rims-reported-test.cmake
(cli.fillet_whole_rims_reported: the reporter's designs by their content
ids under MITCAD_MITCAD_REPORTED, skipped without them), and
tools/cli/tests/p9_warnings.json (cli.p9_warnings: the dome on a boss
built at its size; the capped boss too since mitcad#2666; the sliver
warning on a frustum under the cap). It fails without the patch in the OCCT
lab at the port's tip, the patch taken out alone (2 December 2026,
mitcad#2833: the lab case's results without and with it as above, the
capped boss of mitcad#2666 not built without it either, in
[opencascade-before-after.md](opencascade-before-after.md)); with its
ctest the failure is still to be shown in the port's before/after run
(tools/occt-port-proof.py).

Test: mitcad#2666 (the same patch, the same file and ctest: a whole rim
between a cylinder of the ball's radius and a sphere about its axis, the
ball's sphere touching the sphere
at its point on the axis): test_capped_boss_rim_closed_to_the_pole (a
boss 5 x 12 under a cap of radius 10 through its rim at 10, the rim
rounded with 5: 25 pi (15 - sqrt 75) + 250 / 3 pi, the only spherical face
the hemisphere about (0, 0, 15 - sqrt 75), area 50 pi; the same with the
rim in two arcs and with the cap's sphere turned 60 degrees),
test_capped_boss_both_rims (then the bottom rim: two hemispheres),
test_dish_and_bore_bottom (a dish cut into a boss's top, a convex rim
with the ball outside the sphere; a blind bore's spherical bottom, a
concave rim) and, the boundary, test_capped_boss_near_unchanged (4.99,
walked, a disc left). In the OCCT lab (case 2666-capped-rim-to-the-pole)
the chain without the patch fails the capped boss, its rim in two arcs,
the boss on a plate, the dish and the bore (StartSol at the sphere's pole)
and gives the turned cap invalid (910.272119, the cap kept); with it each
is exact and valid; 4.99 the same (760.168988). Shared set (64 cases):
only 2582-whole-rims-at-their-radius and this case differ. OCCT's groups
blend and chamfer: 670 same, 37 failing in both, 47 skipped, nothing
fixed, broken, changed or random.

## 2631

[2631-brepoffset-intersection-piece-nearest-to-its-edge-kept.patch](../opencascade/2631-brepoffset-intersection-piece-nearest-to-its-edge-kept.patch)

Test: geometry/tests/port/p2631-intersection-piece-nearest-to-its-edge-kept.cpp
(ctest geometry.port.2631), OCCT's offset of the body alone (Skin, the
intersection join, the boss's wall its own offset, every other face 0): a
boss drafted 2 degrees (radius 3 at its foot, 10 high, its seam at +x) on a
plate with one rib 0.9 thick and 7 high, its sides drafted 1 degree, at 0,
90, 141 and 261 degrees (test_rib_beside_drafted_boss), and a shelled box
with the boss on its floor, two ribs up to its walls, a short rib and a
drafted hole, as GitHub #767's Boss1 (test_box_with_ribs); the wall moved
0.6 out and 0.6 in, each checked against the same body built with the
boss's cone grown or shrunk 0.6 along its normal (its radius by 0.6 /
cos 2 degrees). In the OCCT lab (case 2631-drafted-boss-ribs-wall-out) the
chain without the patch gives, out, no shape at 0 and 261 degrees, the boss
and rib alone (267.20 mm3) at 90, an invalid shape at 141 and 21 degrees,
and for the box a solid without its cavity (43814.00 mm3); with it 3582.43
mm3 at every angle (upright sides 3584.96) and 13501.40 for the box, the
volumes of the grown bodies; inward 3375.83 and 13307.90 with and without
it. Of the lab's shared set (63 cases) only 2631-drafted-boss-ribs-wall-out
differs. OCCT's offset group against the chain without the patch: 682 same,
130 failing in both, nothing fixed or broken; offset/shape_type_a/A1
changed within its tolerance (0.0709586 to 0.0709518), the run-to-run
variation noted under 2542.
Reported design: tools/cli/offset-face-boss-ribs-reported-test.cmake
(cli.offset_face_boss_ribs_reported), GitHub #767's design at its end, the
boss's wall 0.6 out (previewed and committed) and 0.6 in, each against the
design with Boss1 made as wide as the moved wall
(offset_face_boss_ribs_reported.json). It fails without the patch (shown
2026-12-07 by tools/occt-port-proof.py).

## 2713

[2713-chfi3d-rounding-end-taking-a-narrow-face-away-ended-on-the-faces-beyond.patch](../opencascade/2713-chfi3d-rounding-end-taking-a-narrow-face-away-ended-on-the-faces-beyond.patch)

Test: geometry/tests/port/p2713-rounding-end-on-the-faces-beyond-a-narrow-face.cpp
(ctest geometry.port.2713), OCCT's fillet alone on a block 30 x 8 x 40 with
a recess 3 deep (45 degree sides, end walls at z 5 and 35) over a pocket of
its floor's size whose vertical corners are rounded with 2, the four
concave edges between the end walls and the slopes rounded with 3:
test_each_corner_alone (each corner one valid solid with the block's
faces, the four adding the same volume within 1e-7; at the corner at
(5, 1, 5) the pocket's corner cylinder grown up to y = 1 + 3 sqrt 2 - 2
and its wall x = 5 up to y = 3 sqrt 2 - 3, within 1e-6) and
test_four_at_once (the four at once valid, the block's faces, four times
one corner's volume within 1e-7). In the OCCT lab (case
2713-pocket-corner-rounding) the chain without the patch gives the
synthetic corner invalid (5725.079 mm3 against the block's 5740.301) and
the four invalid (5644.877); with it 5747.468 and 5768.971, valid, the
block's 21 faces. On the reported design's dumped body (809 faces, the
file's own state before the rounding) the chain without the patch gives
one corner invalid (open, unorientable, two shells, 811 faces) and fails
the eight; with it each corner valid with 809 faces adding 7.1674 to
7.1677 mm3, and the eight valid, 809 faces, 57.340465 mm3 against the
stored 57.340536. Of the lab's shared set (68 cases) only
2713-pocket-corner-rounding differs. OCCT's groups blend and chamfer
against the chain without the patch: 670 same, 37 failing in both, 47
skipped, nothing fixed, broken, changed or random; offset: 682 same, 130
failing in both, 1193 skipped, nothing fixed, broken or changed, one
random (offset/compshape/A3, BAD in the reference run, OK in this one; the
offset does not reach the fillet's code). Design:
geometry.fillet_corners_in_time_case (the dumped case of
MITCAD_GEOMETRY_CASES, MitCad's fillet: one corner and the eight at once,
the input's faces; the one corner's changed surface and the file's within
0.01 mm of each other, mitcad#2877, as the volume a corner adds is finer
than the whole bodies' integrals measure; the eight the file's volume
within 1e-5). It fails without the patch in the OCCT lab at its place in
the chain, as it does not come out alone at the port's tip (2 December
2026, mitcad#2833: the lab case's results before and with it as above, in
[opencascade-before-after.md](opencascade-before-after.md)); with its
ctest the failure is still to be shown in the port's before/after run
(tools/occt-port-proof.py).

Test: mitcad#2726 (the patch extended to the general corner): three more tests
in the same file, each rounding one corner at a time and the four at once
with 3, each result valid with the body's faces, the corners adding the
same volume and the four four times one corner's (within 1e-7, 1e-6 for
the variable rounding): test_two_faces_beyond (the 2713 recess over a
pocket whose corners are cut by two facets each, the chords of the radius
2 arc: the end wall's, the facets' and the wall's edges grown up to the
rounding's cylinder, 3 sqrt 2 - 1, 6 + 3 sqrt 2 - x - sqrt 2 sqrt(9 -
(z - 8)^2) and 3 sqrt 2 - 3, within 1e-6), test_faces_beyond_meeting_neither
(all four sides of the recess sloped, the pocket's corners rounded with 1.5
or cut by two facets of that arc: the faces beyond meet only the pocket's
walls; the grown edges on the rounding's cylinder within 1e-6 and the
slopes' feet kept from 5 + 3 / sqrt 2 on) and test_variable_rounding (the
2713 block, the corners rounded 3 at their ends and 2.6 at their middles:
the corner cylinder and the wall grown, below a rounding of 3's heights).
In the OCCT lab (case 2726-end-on-faces-beyond-more-kinds) the chain
without the patch, which is also the patch's first version for these (it
took one face beyond meeting both faces the rounding rolls on, constant
roundings): facets one corner invalid (two shells, 27 faces), the four
fail; four slopes and facets one corner invalid (29 faces), the four
invalid (7448.677 mm3); variable one corner invalid (23 faces), the four
invalid (7660.233); four slopes over the rounded corners valid (23
faces, 5522.2887, the four 5529.7719: PerformIntersectionAtEnd manages
that one). With the extension all valid with the input's faces: facets
5751.5392 and 5773.9801 (input 5744.0589, 25 faces), four slopes and
facets 5524.4162 and 5531.9405 (5521.9081, 27), variable 5746.4878 and
5765.0483 (5740.3009, 21), four slopes over the rounded corners the same
as without (5522.2887 and 5529.7719, 23). Added to 1e-7: facets 7.4803082
a corner, the four 29.9212328; slopes 2.4944053 and 9.9776212; slopes and
facets 2.5080961 and 10.0323842; variable 6.1869030 and 24.7476120. The
2713 case is unchanged (the synthetic corner 5747.468 and the four
5768.971, the design's corner 139652.954 and the eight 139703.127, as with
the first version). Of the lab's shared set (71 cases) only the two cases
of the patch differ. OCCT's groups blend and chamfer against the chain
without the patch: 670 same, 37 failing in both, 47 skipped, nothing
fixed, broken, changed or random; offset: 681 same, 130 failing in both,
1193 skipped, nothing fixed or broken, one random (offset/compshape/A3,
as before) and one changed (offset/shape_type_a/A1, its second volume
0.0709646 in the reference run and 0.0709518 in this one: the slot's
previous run on another branch's chain without this change gave 0.0709518
as well, with its two pieces listed in the other order; the offset
reaches only ChFi3d::DefineConnectType and ChFi3d::IsTangentFaces, not
the changed file).

## 2714

[2714-chfi3d-closed-contact-along-an-arc-of-its-faces-boundary-and-inside-it.patch](../opencascade/2714-chfi3d-closed-contact-along-an-arc-of-its-faces-boundary-and-inside-it.patch)

Test: geometry/tests/port/p2714-hole-rim-under-a-notch.cpp (ctest
geometry.port.2714), OCCT's chamfer alone: a plate 20 x 20 x 6, a block 4
high on half of it whose wall has a half-round notch of radius 3 about the
z axis, a hole of radius 1.5 and depth 4 on that axis, the hole's top rim
chamfered with 1.5 (the contact on the floor along the notch's foot for
half the circle, inside the floor for the rest), with the block placed so
that the rim's seam is at an end of the notch's arc
(test_rim_seam_at_an_end_of_the_arc), in its middle
(test_rim_seam_in_the_middle_of_the_arc) and inside the floor
(test_rim_seam_inside_the_floor), each plain and with the contours
stopped at turns as MitCad's chamfer builds it: one valid solid, the
volume 3200 - 31.5 pi within 1e-9, one face more than the body, no
boolean difference with the body less the cone frustum either way; the
boundary test_narrower_chamfer_unchanged (1.49, its contact inside the
floor all round, the volume by Pappus). And
geometry/tests/test_chamfer_far_edge_touch_case.cpp (ctest
geometry.chamfer_far_edge_touch_case), the import's dumped case
chamfer-far-edge-touch-at-once of MITCAD_GEOMETRY_CASES, skipped without
it: a design's base with 31 edges chamfered 1.5 at once, six of them
such hole rims, through MitCad's chamfer: it builds, with the stored
state's volume within 1e-6. In the OCCT lab (case
2714-hole-rim-under-a-notch) the chain without the patch fails the three
placings and the six rims of the design's base, at once and the first
alone; with it each placing is exact and valid (3101.039831 mm3, 13
faces, no boolean difference) and the six rims build valid; the 1.49
chamfer is the same either way (3101.250947). The 31 edges at once with
the contours stopped at turns build in 0.2 s, valid, 157512.96032 mm3
against the stored state's 157512.96061, the same 782 faces, both boolean
differences with it empty. Of the lab's shared set (67 cases) only
2714-hole-rim-under-a-notch differs. OCCT's groups against the chain
without the patch: blend and chamfer 670 same, 37 failing in both, 47
skipped; offset 682 same, 131 failing in both; nothing fixed, broken,
changed or random. It fails without the patch (shown 2026-12-07 by
tools/occt-port-proof.py).

## 2715

[2715-bopalgo-removefeatures-gap-closed-by-the-faces-beyond-the-adjacent-ones.patch](../opencascade/2715-bopalgo-removefeatures-gap-closed-by-the-faces-beyond-the-adjacent-ones.patch)

Test: geometry/tests/port/p2715-overhang-removed-walls-rise-to-the-faces-beyond.cpp
(ctest geometry.port.2715), OCCT's defeaturing and face extension alone:
test_slot_ceiling_removed_with_its_overhang (a block 40 x 20 x 20 with a
slot cut from below at one end, x -1 to 10, y 5 to 15, up to z = 8, its
inner end a half cylinder of radius 5 whose face runs from -90 to 90
degrees about +x, across the cylinder's parameter origin; the slot's
ceiling deleted: done without the feature's warning, valid, 14000 - 250 pi
mm3 within 1e-6, 10 faces, no face left at z = 8) and
test_whole_round_extension_seam_opposite_the_face (a face on a cylinder of
radius 5 from -90 to 90 degrees extended by 20: one seam, at x = -5,
opposite the face). In the OCCT lab (case 2715-overhang-slot, the same
block made in DRAW) the chain without the patch does not remove the
ceiling; with it the removal is valid, 13214.601837 mm3, 10 faces. The
reported delete (case 2715-delete-two-face-gap, the file's own state
before it from MITCAD_GEOMETRY_CASES delete-two-face-gap): without the
patch not removed, with it valid, 53335.658244 mm3 as the file's state
after it, 194 faces with the file's areas and extents (MitCad's geometry
case test of the same folder checks the same). Shared set
(71 cases): only these two cases differ. OCCT's groups against the
chain without the patch: blend and chamfer 670 same, 37 failing in both,
47 skipped; offset 682 same, 130 failing in both, offset/compshape/A3
random (as in earlier runs); boolean (with the grid removefeatures) 3305
same, 2 failing in both, 786 skipped; nothing fixed, broken or changed.
It fails without the patch in the OCCT lab at its place in the chain, as
it does not come out alone at the port's tip (2 December 2026,
mitcad#2833: both cases' results before and with it as above, in
[opencascade-before-after.md](opencascade-before-after.md)); with its
ctest the failure is still to be shown in the port's before/after run
(tools/occt-port-proof.py).

## 2751

[2751-brepoffset-input-check-of-a-located-face-in-its-surfaces-frame.patch](../opencascade/2751-brepoffset-input-check-of-a-located-face-in-its-surfaces-frame.patch)

Test: geometry/tests/port/p2751-input-check-of-a-located-face.cpp
(ctest geometry.port.2751), OCCT's thick solid alone, 2 mm inside with the
flat top open, the intersection and the arc join: a hemisphere of radius
10 made about the origin and placed about (30, 0, 0) by a location, moved,
and turned 45 degrees and moved (test_hemisphere_placed_by_a_location),
each one valid solid of 2/3 pi (10^3 - 8^3) within 1e-6 relative, as the
hemisphere built about (30, 0, 0) gives (checked beside it, before and
after). MitCad's Shell: geometry/tests/test_shell_pattern_copy.cpp (ctest
geometry.shell_pattern_copy), a rod of radius 11, 35.5 long, its rim
rounded with 11 into a dome, and its copies at 120 and 240 degrees placed
as a circular pattern that joins nothing places them (a location on the
rod's own faces), shelled 2 mm inside with the flat end open, Sharp and
Rounded (test_shell_of_a_pattern_copy_placed_by_a_location): each one
valid closed solid of the exact wall, pi (11^2 - 9^2) 24.5 + 2/3 pi
(11^3 - 9^3), as the rod itself gives. In the OCCT lab (case
2751-located-lobes) the chain without the patch refuses every body placed
by a location ("Degenerated normal on input data"): the lobe turned 120
degrees, two lobes fused with the second turned, and the moved and the
turned hemisphere; with it each gives what the same body built in place
gives (4339.59 mm3 the lobe, 1022.06 the hemisphere), and the bodies built
in place are the same before and after. Of the lab's shared set (72 cases)
only 2751-located-lobes differs. OCCT's offset group (its offsets and
thick solids) against the chain without the patch: 683 same, 130 failing
in both, 1193 skipped, nothing fixed, broken or changed. It fails without
the patch (shown 2026-12-07 by tools/occt-port-proof.py).

## 2768

[2768-chfi3d-rounding-end-at-a-crease-of-its-wall.patch](../opencascade/2768-chfi3d-rounding-end-at-a-crease-of-its-wall.patch)

Test: geometry/tests/port/p2768-concave-rounding-past-a-crease-falling-back.cpp
(ctest geometry.port.2768), OCCT's fillet alone with the contours stopped at
turns through the selected edge, as MitCad rounds: GitHub #845's fin (its
solved profile extruded 97.79 along x) joined onto its revolved hub, the
root of the fin's outer wall on the hub's torus rounded with 0.3, 1.5875
and 3 (test_fin_root_rounded_over_the_crease): one contour of 3 edges (the
wall's root and the tip's root in two pieces), one valid solid, the added
volume within the corner's section bounds and going with the square of the
radius, no face under 0.001 mm2, the corner where the wall's root met the
crease gone, the largest tolerance under 0.04 times the radius (the gap
where the ball passes over the crease); and a wall on a floor whose side
turns by 3 degrees, its root edge before the turn rounded with 1
(test_wall_root_at_a_crease): concave, the contour stops at the turn and the
plane beyond cuts the rounding (as before); convex, it runs on into the next
root edge, the volume that of both edges' corners. In the OCCT lab (case
2768-fin-root-rounding) the chain without the patch fails every radius of
the fin (blend's own chain: "PerformSurf : Failed processing!"; with the
contour stopped at the turn, mitcadblend: "IntersectionAtEnd : Trying to
intersect with NULL face" at 1.5875, "Failed to find face" at 0.3 and 0.02);
with it 482980.1160 from 482942.5541 at 1.5875 (14 faces, valid, no face
under 0.001), 482943.9355 at 0.3, 483072.6085 at 3; the convex wall's
rounding (2 edges) has the volume of OCCT's own chain, 9503.7744. Of the
lab's shared set (74 cases) only 2768-fin-root-rounding differs. OCCT's
blend and chamfer groups (754 cases: 670 same, 37 failing in both, 47
skipped) and offset group (683 same, 130 failing in both) against the chain
without the patch: nothing fixed, broken or changed.
Reported design: tools/cli/fillet-exact-reported-test.cmake
(cli.fillet_exact_reported), GitHub #845's design, the root rounded with
0.0625 in, previewed and added (fillet_exact_reported845.json). It fails
without the patch in the OCCT lab at its place in the chain, as it does
not come out alone at the port's tip (2 December 2026, mitcad#2833: the
lab case's results before and with it as above, before it by OCCT's own
blend as the contour stopped at turns comes with the patch, in
[opencascade-before-after.md](opencascade-before-after.md)); with its
ctest the failure is still to be shown in the port's before/after run
(tools/occt-port-proof.py).

## 2770

[2770-brepoffset-equal-cylinders-joined.patch](../opencascade/2770-brepoffset-equal-cylinders-joined.patch)

Test: geometry/tests/port/p2770-branch-ends-where-the-offsets-touch-again.cpp
(ctest geometry.port.2770), OCCT's thick solid (Skin, the intersection
join, tolerance 1e-6) 2 mm inside with the three end caps removed, of two
primitive cylinders along the reported design's lines, fused and their
faces merged: radius 12.7, the second ending on the first's axis, the axes
88 degrees apart, the seams in the plane of the axes on the sides facing
each other (test_equal_cylinders_joined_sharp_inside), and the second of
radius 12.573 (test_smaller_branch_joined_sharp_inside); each checked
against the body's volume less the same cylinders 2 mm smaller in radius,
fused, and for points 1 and 3 mm under the outside above and below the
junction. In the OCCT lab (case 2770-equal-pipes-joined) the chain without
the patch gives no shape for the equal cylinders, both for the pipes as
MitCad sweeps them and for the primitive cylinders; with it 25804.90 mm3,
valid, the body less the bore. The smaller branch (25710.47 mm3 swept,
25710.50 primitive), the seams through the points where the cylinders touch
(25804.90) and the branch square to the first (24271.90) are the same with
and without it. Of the lab's shared set (74 cases) only
2770-equal-pipes-joined differs. OCCT's offset group against the chain
without the patch: 682 same, 130 failing in both, nothing fixed or broken;
offset/shape_type_a/A1 changed within its tolerance (0.0709518 to
0.0709586), the run-to-run variation noted under 2542. The blend and
chamfer groups: 670 same, 37 failing in both, nothing changed.
MitCad's Shell on the same body: geometry/tests/test_shell_equal_pipes_joined.cpp
(ctest geometry.shell_equal_pipes_joined), the pipes made by MitCad's Pipe
and joined, Shell Inside 2 mm Sharp with the three ends open, for equal
sizes and the 25.146 mm branch. With MitCad's own pipes the branch's wall
measures 25716.44 mm3 (cli.shell_equal_pipes_joined), its body less its
bore as the geometry test checks; the lab's rebuild of the swept pipes
gives 25710.47, the equal pipes 25804.90 in both. (The 25710.47 is DRAW's
`vprops` without an epsilon, a fixed Gauss rule; with 1e-9 the lab's wall
measures 25716.44 as well: see 2850.)

## 2800

[2800-brepoffset-turned-over-piece-of-a-crease-and-seam-met-on-its-second-pcurve.patch](../opencascade/2800-brepoffset-turned-over-piece-of-a-crease-and-seam-met-on-its-second-pcurve.patch)

Test: geometry/tests/port/p2800-overlapping-pieces-of-a-periodic-crease-merged.cpp
(ctest geometry.port.2800), test_rib_side_past_the_seam: OCCT's offset of
the body alone (Skin, the intersection join, the boss's wall its own
offset, every other face 0), the plate of section 2631 with one rib at 9,
10 and 350 degrees, the wall moved 0.6 in, each checked against the same
body built with the cone shrunk 0.6 along its normal (3375.83 mm3 in DRAW).
In the OCCT lab (case 2800-boss-wall-in-rib-past-the-seam) the chain
without the patch gives invalid shapes (3387.53, 3386.47 and 3419.81 mm3),
with it 3375.83 at each; the rib at 8 and 352 degrees stays as it was
(163.50, invalid; no shape), another fault (the seam's end moving onto the
rib's top). Of the lab's shared set (75 cases) only that case and
2631-drafted-boss-ribs-wall-out (its rib10-in, now 3375.83 and valid)
differ. OCCT's offset group against the chain without the patch: 683 same,
130 failing in both, nothing fixed, broken or changed.
It fails without the patch (shown 2026-12-07 by tools/occt-port-proof.py,
reverted together with 3442, 3576, which change the same lines).

## 2850

[2850-brepoffset-equal-cylinders-joined-arc-join.patch](../opencascade/2850-brepoffset-equal-cylinders-joined-arc-join.patch)

Test: geometry/tests/port/p2850-offsets-touching-at-a-vertex-share-it.cpp
(ctest geometry.port.2850), OCCT's thick solid (Skin, the arc join,
tolerance 1e-6) 2 mm inside with the three end caps removed, of the
primitive cylinders of section 2770, fused and their faces merged: radius
12.7, the seams beside the junction as MitCad's
(test_equal_cylinders_joined_rounded_inside) and through the points where
the cylinders touch (test_equal_cylinders_seams_through_touching_points_rounded_inside),
and the second of radius 12.573 (test_smaller_branch_joined_rounded_inside);
each one valid solid, less than the Sharp wall (the body less the same
cylinders 2 mm smaller in radius, fused) by 1 to 100 mm3, the faces off the
body 2 mm from its outside, and points 1 and 3 mm under the outside above
and below the junction. In the OCCT lab (case
2850-equal-pipes-joined-rounded, volumes with vprops' epsilon) the chain
without the patch gives no shape for the equal cylinders (swept as MitCad
sweeps them, and primitive with either seam, and the branch square to the
first); with it 25781.95 mm3 (24249.0 square), valid, 2 mm thick. The
smaller branch (25693.63) is the same with and without it. Of the lab's
shared set (76 cases) only that case and 2770-equal-pipes-joined (its
equal_rounded, now 25781.953 and valid) differ. OCCT's offset group
against the chain without the patch: 683 same, 130 failing in both,
nothing fixed, broken or changed. MitCad's Shell: geometry.shell_equal_pipes_joined
(test_equal_pipes_shelled_rounded_inside, test_smaller_branch_shelled_rounded_inside)
and cli.shell_reported (shell_reported829.json, the reporter's design,
Sharp 25804.9 and Rounded 25781.953 mm3).
The lab's volumes: DRAW's `vprops` without an epsilon (a fixed Gauss
rule) gives the smaller branch's Sharp wall 25710.47 and its body 90401.9;
with 1e-9 they are 25716.44 and 90411.4, as MitCad measures them
(geometry/analysis's volume_properties): section 2770's control differed
by the lab's integral, not by its geometry.
It fails without the patch (shown 2026-12-10 by tools/occt-port-proof.py).

## 2698

[2698-brepoffset-kept-offset-on-the-cap-closed-where-the-vanishing-offset-meets-it.patch](../opencascade/2698-brepoffset-kept-offset-on-the-cap-closed-where-the-vanishing-offset-meets-it.patch)

Test: geometry/tests/port/p2698-kept-offset-on-the-cap.cpp
(ctest geometry.port.2698), OCCT's thick solid alone, 2 mm inside, Sharp,
top and bottom open, the faces in the plane z = 8 at a wall of their own
(SetOffsetOnFace) of 7.99 and exactly 8, a flange's height: a vase
revolved about z on a flange 8 high (test_vase_flange_top_as_thick_as_the_flange,
by hand 58878.851092 and 58889.873391 mm3 by Pappus), the vase with five
pockets cut up from the flange's top, its faces unified
(test_notched_vase_flange_top_as_thick_as_the_flange: valid, heavier at 8
by less than the flange's inside 0.01 high), and a plate 60 x 40 x 8 with a
block on it, four flat sides vanishing (test_plate_four_sides_as_high_as_its_top_is_thick,
by hand 19904 and 19920 mm3); at 8 a point in the flange 0.005 above the
bottom is wall. In the OCCT lab (case 2698-flange-wall-to-opening) the
chain without the patch gives all three bodies at 8 invalid
(BRepCheck_BadOrientationOfSubshape: the cap and the flange top's offset
without their edges to the vanished side), at 7.99 valid; with it every
body valid at both thicknesses, at the volumes by hand (58889.873391,
19920.000000; the notched vase 70321.471725 and 70347.352012). Of the lab's
shared set (65 cases) only 2698-flange-wall-to-opening differs. OCCT's
offset group against the chain without the patch: 683 same, 130 failing in
both, nothing fixed, broken, changed or random.
MitCad's shell: geometry/tests/test_shell_own_thickness_to_opening.cpp
(geometry.shell_own_thickness_to_opening), the vase and the plate with the
flange top in a row of its own: volumes, the inside of the flange top's
wall at 8 - own, and since mitcad#3891 no note at 8 (the faces whose inside
the flange top's wall fills lie within it; before, noted as left solid).
Reported design: tools/cli/shell-sharp-reported-test.cmake
(cli.shell_sharp_reported), GitHub #800's design (triage card 710) at
7.99, previewed, set to exactly 8 and recomputed
(shell_own_thickness_reported710.json).

A chain of vanishing faces (mitcad#2914, the same patch): the vase with the
flange's outer top corner chamfered 1, the chamfer and the side under it
both vanishing at 8 (test_chamfered_vase_flange_top_as_thick_as_the_flange,
by hand the vase's wall less the chamfer's ring of 176 pi / 3 mm3:
58694.544323 and 58705.566622 mm3; 13 faces at 7.99, 12 at 8, the side's
inside gone; at 8 the point in the flange is wall), and the chamfered vase
with the five pockets (test_notched_chamfered_vase_flange_top_as_thick_as_the_flange).
In the OCCT lab (case 2914-chamfered-flange-wall-to-opening) the chain
without the extension gives both at 8 invalid (BRepCheck_SelfIntersectingWire
on the flange top's offset; the side's offset kept with no height), at 7.99
valid; with it both valid at both (58705.566622; the notched 70137.166577
and 70163.047048). The case's third body, the vase with that edge rounded 1
instead, was invalid at 7.99 and at 8 before and after the 2914 extension;
since mitcad#2936 it is valid (below).
Of the lab's shared set (78 cases) only 2698-flange-wall-to-opening (as
above) and 2914-chamfered-flange-wall-to-opening differ from the chain
without the patch. OCCT's offset group against it: 681 same, 130 failing
in both, nothing fixed or broken, offset/compshape/A3 random and
offset/shape_type_a/A1 changed by 1e-4 of its mass (the arc join, which the
extension leaves alone; three runs of A1 in one session give 0.0709518,
0.0709646 and 0.0709518: noise between runs).
MitCad's shell on the chamfered vase: geometry.shell_own_thickness_to_opening
(test_chamfered_vase_flange_top_as_thick_as_the_flange).

A ring turned inside out (mitcad#2936, the same patch): the vase with the
flange's outer top edge rounded 1, the side and the rounding taking the
top's own wall (faces met smoothly take one offset), the top's offset
turned inside out between the side's offset and the cone's
(test_rounded_vase_flange_top_as_thick_as_the_flange: by hand 61971.698247
and 61993.696541 mm3, 12 faces, a point between the side's and the cone's
offsets in the wall). In the OCCT lab (case
2936-rounded-flange-chain-wall-to-opening, the own wall on the top alone
and on the whole chain) the chain without the extension gives it invalid
at 7.99 and 8 (BRepCheck_BadOrientationOfSubshape, 3152 mm3 light at 7.99);
with it valid at both at the volumes by hand. Of the lab's shared set (79
cases) only 2936-rounded-flange-chain-wall-to-opening,
2914-chamfered-flange-wall-to-opening (its rounded body) and
2698-flange-wall-to-opening (as before) differ from the chain without the
patch. MitCad's shell on the rounded vase: geometry.shell_own_thickness_to_opening
(test_rounded_vase_flange_top_as_thick_as_the_flange).

## 2858

[2858-chfi3d-meeting-point-of-two-periodic-contact-lines.patch](../opencascade/2858-chfi3d-meeting-point-of-two-periodic-contact-lines.patch)

Test: geometry/tests/port/p2858-meeting-point-of-two-periodic-contact-lines.cpp
(ctest geometry.port.2858), OCCT's chamfer alone on GitHub #912's start
face: the prism (10) of a line from (-9, -9) to (14, -8), an arc of radius
12 about (14, 4) round to (2, 4), an arc of radius 5 about (-3, 4) to
(0, 0) and an arc of radius 9 about (0, -9) to (-9, -9), its four bottom
edges chamfered 1 in each of the 24 orders
(test_start_face_chamfer_in_every_order): each one valid solid of 10
faces, the same volume; and the line and the radius 9 arc alone in both
orders (test_line_and_arc_in_both_orders): valid, the same volume. In the
OCCT lab (case 2858-start-face-chamfer-orders, the same prism built in
DRAW) the chain without the patch gives, with the line or the radius 12
arc first, a result with a self-intersecting wire on the radius 9 arc's
bevel (5625.380 mm3, invalid), and valid 5630.140 mm3 with the radius 5 or
radius 9 arc first; with the patch every order is valid, 5630.140 mm3 (the
prism 5678.18 mm3). Every subset of the four edges at 0.5, 1 and 2 builds
valid, except the radius 9 arc alone at 1 and 2 ("compute of chamfer
failed", its bare end against the radius 5 arc's wall), with and without
the patch. Of the lab's shared set (77 cases) only that case differs.
OCCT's blend and chamfer groups (754 cases: 670 same, 37 failing in both,
47 skipped) against the chain without the patch: nothing fixed, broken or
changed.
MitCad: geometry.chamfer_two_region_extrude (the extrusion of the two
adjoining regions and of the one region of that outline, each chamfered on
its start face with its tangent chain: valid, the same volume) and
cli.chamfer_two_region_extrude (the reported case rebuilt from its four
curves, with the one-region control). Their failure without the patch was
shown by bundle-dev-206's check (the chamfer of both constructions
invalid).

## 2878

[2878-chfi3d-kpart-end-not-cut-to-a-point-on-a-rounded-edge.patch](../opencascade/2878-chfi3d-kpart-end-not-cut-to-a-point-on-a-rounded-edge.patch)

Test: geometry/tests/port/p2878-kpart-end-not-cut-to-a-point-on-a-rounded-edge.cpp
(ctest geometry.port.2878), OCCT's fillet alone on a boss standing on a
wall drafted 2 degrees (its top tilted 2 degrees, its side turned 10
degrees in plan and drafted 3 degrees), the wall's vertical edge beyond
the boss rounded 25: the side's and the top's edges against the wall
rounded 10 (test_side_and_top_against_the_wall) and with the top's edge
along the side (test_with_the_tops_edge_along_the_side): each one valid
closed shell, adding the material the same roundings add to the body with
the wall's edge kept sharp (where the corner was built right before the
patch) within 0.5 mm3. In the OCCT lab (case 2878-boss-on-drafted-wall,
the same body built in DRAW, with OCCT's blend and with mitcadblend) the
chain without the patch gives both roundings with the wall's edge rounded
as two shells, not valid (the "three" one with a free edge), adding
40300 and 36100 mm3 instead of 6600 and 4800; with it they are valid, one
shell, and add what the sharp wall's do (6600 and 4700 to 4800 mm3 as
DRAW prints them). Of the lab's shared set (89 cases) only that case
differs. OCCT's blend and chamfer groups against the chain without the
patch (754 cases: 670 same, 37 failing in both, 47 skipped): nothing
fixed, broken, changed or random.
MitCad: the reported part's Fillet6 (sixteen edges round the boss, on the
part's own history state before it: an open body of two shells in 0.1 s
before, valid in 0.14 s after) and Fillet8 come in parametric in the
import lab, each matching its history state within 3.8e-7 mm.

## 2933

[2933-chfi3d-chamfer-end-section-at-reflex-vertex.patch](../opencascade/2933-chfi3d-chamfer-end-section-at-reflex-vertex.patch)

Test: geometry/tests/port/p2933-chamfer-end-section-at-reflex-vertex.cpp
(ctest geometry.port.2933), OCCT's chamfer alone on 2858's prism, the
bottom edge along the radius 9 arc alone: at 1, 1.5, 2 and 3 one valid
solid of eight faces, the prism less the wedge between the bevel and the
two faces from the section through the reflex vertex (0, 0) to the line's
wall, integrated in the test (test_arc_edge_alone_ends_at_its_section);
at 0.5 the radius 5 arc's cylinder still cuts the bevel, seven faces and
less taken away than that wedge (test_arc_edge_at_half_cut_by_the_wall).
In the OCCT lab (case 2933-chamfer-end-section-at-reflex-vertex, the same
prism built in DRAW) the chain without the patch fails the chamfer at 1,
1.5, 2 and 3 ("compute of chamfer failed"; PerformOneCorner's "cap not
written") and the fillet of the same edge at 1 and 2; with it the chamfers
are valid, 5671.380, 5663.180, 5652.060 and 5621.830 mm3 (the wedge by
integration 5671.381, 5663.184, 5652.059, 5621.828), and the fillets valid
(5675.220 and 5666.660 mm3, eight faces). 0.5 (5676.480 mm3) and the arc
with the radius 5 arc (5630.140 and 5490.580 mm3 at 1 and 2) are the same
before and after. Of the lab's shared set (81 cases) only that case
differs. OCCT's blend and chamfer groups against the chain without the
patch (754 cases: 670 same, 37 failing in both, 47 skipped): nothing
fixed, broken, changed or random. The offset group is not affected: TKOffset uses only
ChFi3d's package functions, not the builder the patch changes.
MitCad: geometry.chamfer_two_region_extrude (arc_edge_alone: MitCad's
chamfer of that edge by name at 1 and 2 on the extrusion of the two
regions and of the one region, valid, eight faces, no note, the integrated
volume).

## 2934

[2934-inttools-line-end-at-a-pole-keeps-the-lines-own-angle.patch](../opencascade/2934-inttools-line-end-at-a-pole-keeps-the-lines-own-angle.patch)

Test: geometry/tests/port/p2934-line-end-at-a-pole-keeps-the-lines-own-angle.cpp
(ctest geometry.port.2934), OCCT alone on GitHub #914's two bowls (a cubic
Bezier from the axis at the origin to (50, 50), a line across the top and
the axis, revolved about +Z in the XZ plane and about +Y in the XY plane):
the walls' face/face intersection is two lines whose curves on both walls
stay within the walls' parameter ranges at 201 points each
(test_walls_crossing_through_both_poles), and the fuse, the common part
and the cut both ways are one valid solid each, of 2 V - I, I and V - I
with V = 56250 pi and I = 15267.1139 (test_fuse_common_cut_of_the_bowls).
In the OCCT lab (case 2934-perpendicular-bowls, the same bowls built in
DRAW) the chain without the patch gives a general fuse of 7 faces and 2
solids, an empty common part, a fuse and a cut of the first bowl as it was
(176714.59 mm3); with it 8 faces and 3 solids, the common part 15267.11,
the fuse 338162.06, the cut 161447.47 either way round, all valid. The
line with x > 0 started on the second wall at u = 6.486787 (0.2036 past its
seam) without the patch and starts at 6.283184 with it; its curves and the
other line's stay within both walls' ranges. Of the lab's shared set (81
cases) only that case differs. OCCT's boolean group (4093 cases) against
the chain without the patch: none fixed, broken or changed, 3305 the same,
786 skipped, 2 failing with and without it (bsection/B6,
volumemaker/E5).
Time (after the chain with 2933, suspected of slowing fillets in
publish-dev-220): the patched function is reached only from a boolean's
line decomposition, never from a fillet or chamfer. With a trace in the lab
it was reached 13 times in the 81 shared cases (the 2384 loft and mirror
join 8, the 2418 pipe shell 4, the bowls 1), at a pole only in the bowls,
and not once in OCCT's blend and chamfer groups (754 cases; their CPU
39.4 s without the patch, 39.1 s with it, no case slower by more than 1.5
times and 0.5 s). The patch now returns before any evaluation unless the
point lies on a boundary of the other surface's parameters, where a pole
is. The shared cases' CPU in four interleaved runs (without, with,
without, with: 153.3, 161.0, 138.5, 187.0 s; the 33 fillet and chamfer
cases among them 65.7, 68.0, 61.1, 74.0 s) varied as much between runs of
the same build as between the two, with the machine's other jobs running.
MitCad: geometry.perpendicular_revolve_combine (Join, Cut both ways and
Intersect of MitCad's revolves, each one valid closed solid whose faces
all mesh, of the integrated volume; union + common = both bodies, cut +
common = the target) and cli.perpendicular_revolve_combine_reported (the
reporter's design: Combine1 as saved, Join, then Cut, Cut with Keep Tools
and Intersect).

## 2979

[2979-bop-crossings-near-the-closing-vertex-of-a-closed-edge.patch](../opencascade/2979-bop-crossings-near-the-closing-vertex-of-a-closed-edge.patch)

Test: geometry/tests/port/p2979-crossings-near-the-closing-vertex-of-a-closed-edge.cpp
(ctest geometry.port.2979), OCCT alone on prisms of three closed outlines,
each the clamped cubic B-spline the sketch solver makes of a closed fitted
spline (poles and knots as the solver gave them), the booleans run as
MitCad runs them (non-destructive, parallel, no inversion check, merged):
the 1 mm plate's side x a notch 0.48 across at its closing point is two
lines (test_notch_section_at_the_closing_point), the notch's cut one valid
solid of five faces and its common part one of four
(test_notch_cut_at_the_closing_point), a boss 0.48 across whose side is
0.000001 inside the outline there joins the plate into one valid solid
(test_boss_joined_at_the_closing_point), a 3.8 mm pad turned 45 degrees,
its corner 0.000001 inside the small prism's outline there, one of eight
faces (test_pad_joined_at_the_closing_point), and a boss 150 across
0.000001 inside the tall prism's outline there one valid solid
(test_tangent_boss_joined_at_the_closing_point). In the OCCT lab (case
2979-rebuilt-outlines, the same shapes built in DRAW) the chain without
the patch gives no section line, no solid of the cut, a common part of
three faces (the whole notch), no solid of the boss's join, two solids of
the pad's join and of the tangent boss's; with it as above. The cases
2979-closing-point and 2980-closing-point-options (MitCad's own shapes:
the plate, the plate hollowed, the two prisms) and 2980-pad-located (the
pad's join on the exact shapes MitCad's union got, read from binary
BREP) differ the same way; of the lab's 84 other shared cases none
differs. OCCT's boolean group against the chain without the patch: none
fixed, broken or changed, 3305 the same, 786 skipped, 2 failing with and
without it; its blend and chamfer groups: none fixed, broken or changed,
670 the same, 47 skipped, 37 failing with and without it. With the third
change applied to every edge (not only to closed ones) three roundings of
the shared set changed volume by 1e-8 and a chamfer case's invalid result
became a failure; it stays with the closed edges. With the second change
comparing against the confusion length in fuzzy runs too, mitcad#964's pad
(case 2979-caliper-pad-join: MITCAD_GEOMETRY_CASES caliper-pad028, whose
join MitCad retries with a fuzzy value of 1e-5) came out of the 1e-5 fuzzy
union as two solids (9263.22 mm3) instead of one (9322.48), failing
geometry.suite.boolean (and, most likely, the reported FreeCAD file whose Pad006 face a sketch lost); the
fuzzy value is now the length there, and the case is the same with and
without the patch (the boolean group again 3305 the same, none changed).
On the chain with 2970, 2972, 2878 and 2971 (3 December 2026) the first
change, then made inside math_FunctionRoots for every caller, broke ten
of OCCT's 2D wire offsets (offset/wire_closed_* and offset/wire_unclosed_*,
e.g. wire_closed_inside_0_005/D2: 34 vertices and edges instead of 31)
and changed four results; without it the offset group was unchanged. It
moved to IntStart_SearchOnBoundaries, the boundary search that needs it.
With that, OCCT's blend, chamfer, offset, draft and boolean groups against
the chain without the patch: none fixed, broken or changed, 4754 the same,
180 failing with and without it, 2032 skipped. Of the lab's 100 shared
cases six differ: the four above, and mitcad#3037's
3037-boss-crossing-near-closing-vertex and its rebuilt variant (a boss
crossing a closed outline 1e-4 before its closing vertex): an invalid join
becomes valid, its volume (161284.299) that of the same join turned 10
degrees, the case's reference.
The second change keeps a floor of `Precision::PConfusion()` on the
parameter tolerance, and a later patch that narrows the same test must keep
it too: the tangent boss (case 2979-rebuilt-outlines, boss_tangent) crosses
the tall prism's outline 8e-6 mm from its closing vertex, 1e-6 from the
boss's own seam vertex. On the vertex (as here) the vertex keeps its place
and grows to 8.3e-6, and the join is valid. Taken apart (a test with no
floor: in bundle-dev-296, the draft of mitcad#3037's patch narrowing the
test to the edge's resolution of the confusion length alone), the three
vertices were merged into one moved 4e-6 off the closing point, the side
face's wire did not close and the join was invalid (geometry.port.2979,
cli.closing_point_pad_boss_join). With that narrowing floored at
`Precision::PConfusion()` the 2979 cases and mitcad#3037's own two cases
all pass in the lab.
MitCad: cli.closing_point_notch_boss (the plate three times from one
sketch: the notch cut, the plate hollowed and the notch cut, the plate
hollowed and the boss joined, each one body of the expected volume) and
cli.closing_point_pad_boss_join (the pad joined by Combine: one body of
eight faces, its area without the pad's foot; the tangent boss joined by
the Cylinder feature: one body) and cli.closing_point_hole_seam
(mitcad#3153: holes 0.00001 and 0.000001 mm inside the closing point and
a notch 0.0001 mm clear of it, each one body of the expected volume).

## 2970

[2970-chfi3d-rounding-runs-on-over-a-notch-in-its-loop.patch](../opencascade/2970-chfi3d-rounding-runs-on-over-a-notch-in-its-loop.patch)

Test: geometry/tests/port/p2970-rounding-over-a-notch-in-a-ring-rim.cpp
(ctest geometry.port.2970), OCCT alone on a half ring (a torus of 30 by 8
about z, cut at z = 0) with a boss below its flat face beside the torus's
seam and a notch of 0.7 cut into its outer rim: the outer rim's two edges,
and each one alone (the other in its chain), rounded with 0.8 give one
valid solid that takes away the section between the flat face, the torus
and the ball swept round z less what of it the notch had taken (38.3822,
integrated in the test, within 0.002;
test_outer_rim_rounded_over_the_notch); with the notch's edge and the
inner rim one valid solid taking 61.0362, and a point just inside the rim
above the face outside (test_both_loops_with_the_notch).
In the OCCT lab (case 2970-notched-ring-rim-rounded, the same body built
in DRAW) the chain without the patch fails every one of these at the
notch's vertex; with it they are valid, the same with `blend` and
`mitcadblend`; the inner rim alone is the same before and after. Of the
lab's shared set (84 cases) only that case differs. OCCT's blend, chamfer
and offset groups against the chain without the patch (2760 cases): none
fixed, broken or changed, 1352 the same, 167 failing in both, 1240
skipped, 1 random (offset/compshape/A3, OK with the patch).
MitCad: cli.fillet_notched_ring_rim (the body built with MitCad's torus,
split, join and cut, both loops of the flat face rounded with 0.8 in one
fillet: ok, one body, 18892.4517 mm3, the integrated volume; MitCad
measured 18892.4518).

## 2972

[2972-chfi3d-contour-stops-at-the-selected-edges-in-a-tangent-chain.patch](../opencascade/2972-chfi3d-contour-stops-at-the-selected-edges-in-a-tangent-chain.patch)

Test: geometry/tests/port/p2972-contour-stops-at-the-selected-edges-in-a-tangent-chain.cpp
(ctest geometry.port.2972), OCCT's fillet alone: a block 30 x 20 x 10
with its vertical edges rounded 1.3, the bottom edge at x = x0 rounded
alone with StopChainsAtTurns and StopChainsAtEndsOf: one contour of one
edge, a valid solid of 11 faces, the volume taken away the exact face
end's (the corner square less the rounding's circle carried along the edge
past both vertices) within 1e-4, with 0.5 at the origin and 1 m from it;
with 0.000025 1 m from it built and valid; without StopChainsAtEndsOf the
contour runs round the loop (8 edges); the straight top rim edge of a
slot's opening does not stop at its rounded ends (4 edges). The option is
API the patch adds: the test does not build without it. MitCad's own
tests: geometry/tests/test_fillet_selected_end_in_chain.cpp (ctest
geometry.fillet_selected_end_in_chain, the same block with MitCad's fillet
and acid-5's bottom) and test_dressup.cpp's tangent chain tests.
In the OCCT lab (case 2972-round-ends-in-tangent-chain, the same block,
the slot, and test_dressup.cpp's block 60 x 40 x 20 with corners of 5,
its top front edge rounded 3 and 4.8): every rounding builds valid, of 11
faces, the volume taken away the exact face end's within 1.2e-5 (0.5,
3 and 4.8); the slot's contour keeps its 4 edges; the chain without the
patch has no mitcadblendends. On MitCad's stage-4 body of acid-5
(exported, the top loop rounded 1.29 and the bevel of 0.00002 ending flat)
the bottom edge at x = 1000 rounded 0.000025 builds valid (22 faces);
without the stop its contour of 7 edges fails, the failure acid-5 stage 5
reported. Of the lab's shared set (84 cases) the 2972 case differs, and
2800-boss-wall-in-rib-past-the-seam and 2934-perpendicular-bowls, whose
reference output was empty (the reference build of the chain collided
with another branch's run of it; the patch changes nothing without the
call, and both cases call no fillet with it). OCCT's blend and chamfer
groups against the chain without the patch: 670 the same, 37 failing with
and without it, 47 skipped, none fixed, broken or changed.

## 2971

[2971-draft-free-form-extruded-faces.patch](../opencascade/2971-draft-free-form-extruded-faces.patch)

Test: geometry/tests/port/p2971-draft-free-form-extruded-faces.cpp
(ctest geometry.port.2971), OCCT alone: a closed C2 cubic spline through
eight points (the CAD acid tests' bracelet outline, by chord length)
extruded 25 up, its side drafted 3 degrees about the bottom plane outward
and inward with BRepOffsetAPI_DraftAngle: done, valid, three faces, of
the volume of the outline's offset swept up (25 A + or - L t 25^2 / 2 +
pi t^2 25^3 / 3). Without the patch Add refuses the side.
In the OCCT lab (case 2971-spline-side-draft, the same prism and the
prism with its top edge rounded with 3 and four pins, both written by
MitCad): the side drafted both ways (189 499 and 179 149 mm3), the
rounding removed with removefeatures (it stayed without the patch's
BRepLib::ExtendFace part), the side drafted 3 degrees outward and the top
edge rounded again with 3, each valid.
OCCT's offset, blend, chamfer and draft groups against the chain without
the patch (after 2970 and 2972): 1448 the same, 178 failing with and
without it, 1246 skipped, none fixed or broken; one changed result,
offset/shape_type_a/A1 (OK both ways, 0.0709586 -> 0.0709518). That
case, and offset/compshape/A3 (OK -> BAD in an earlier run, the same in
this one), run BRepOffset alone, which reaches neither Draft_Modification
nor BRepLib::ExtendFace (only BOPAlgo_RemoveFeatures calls it), and each
alternates on one build within one DRAW process: A1 0.0709518 and
0.0709646 on alternate runs, A3 a valid 3.0764e+06 and an invalid
1.43293e+07 (OCCT marks A3 with a random TODO, `?OCC23068`).
MitCad: geometry.draft_free_form (the bracelet's side drafted with its
rounding made again; a cone's side drafted into holes cut near its rim)
and the CAD acid tests acid-2 (all eight stages) and acid-7 (stages 1 to
5).

## 3080

[3080-draft-vertex-placement-on-parallel-and-closed-curves.patch](../opencascade/3080-draft-vertex-placement-on-parallel-and-closed-curves.patch)

Test: geometry/tests/port/p3080-draft-vertex-on-parallel-and-closed-curves.cpp
(ctest geometry.port.3080), OCCT alone: a cone frustum (radius 25 at
z = 0, 10 at z = 50) fused with a boss of radius 1.2, 2.4 high, whose side
is 1e-5 past the top rim, the cone's side drafted 3 degrees about z = 0
with BRepOffsetAPI_DraftAngle: not done, no failure (without the patch a
SIGSEGV in Extrema_ExtCS::Points); a closed cubic spline through eight
points extruded 2 up, a hole of radius 0.145 cut beside its closing point,
the hole's faces taken away with BRepAlgoAPI_Defeaturing and the side
drafted 3 degrees inward: valid, three faces, within 1e-4 of the volume of
the extrusion drafted without the hole.
In the OCCT lab (case 3080-draft-closing-point-and-parallel-vertex, the
two bodies before the draft written by MitCad from the stress corpus's
items): the cone refused ("Impossible vertex recomputation") instead of
crashing; the spline body valid, 17.732 mm3 (invalid, 17.696, without the
patch). The shared regression set: 100 cases, only this one differs.
OCCT's blend, chamfer, offset and draft groups against the chain without
the patch: 1447 the same, 179 failing with and without it, 1246 skipped,
none fixed or broken; one changed result, offset/shape_type_a/A1 (OK both
ways, 0.0709518 -> 0.0709586), the BRepOffset case that alternates on one
build (see 2971 above), which reaches no Draft_Modification.
MitCad: geometry.draft_past_features (a boss over a cone's rim, a boss a
drafted cylinder's side runs in under, a notch and a hole that break out
through a drafted side, a notch a widening draft would close) and the
stress corpus's 374 draft items: 235 built as the corpus expects (124 on
dev 7ed17ff8a8), none crashing in the draft.
## 3038

[3038-chfi3d-rounds-and-chamfers-left-by-2970.patch](../opencascade/3038-chfi3d-rounds-and-chamfers-left-by-2970.patch)

Test: geometry/tests/port/p3038-torus-rim-and-tangent-edge-chamfers.cpp
(ctest geometry.port.3038), OCCT alone: the upper half of a torus of 500
by 0.5, each rim of its flat face and both together chamfered 0.1 across
the face and 0.05 down the tube (test_torus_rims_chamfered); with
SetTangentEdges, the edge between a rounding and the face it runs into
chamfered on a cylinder of 1.5 by 4 rounded 0.15 (0.3 and 0.15, and 0.1
equal; without the option the edge is not taken), a cone frustum of 2 to
1 by 3 rounded 0.1 (0.2 and 0.1), and a sphere of 1200 cut at z = 720
rounded 96 (192 and 60 on the rounding, 192 and 96 past it onto the
sphere). Each one valid solid taking the exact section's volume swept
round z (the arcs as polygons of 4000 sides) within 1e-4 of it. The option
is API the patch adds: the test does not build without it.
In the OCCT lab (case 3038-torus-rim-and-tangent-edge-chamfers, the same
bodies in DRAW, mitcadchamf for the option) every chamfer is valid and
within 1e-5 of the exact volume (inner rim 7.902219 against 7.902284,
sphere past the rounding 30113464 against 30113447); without the patch the
inner rim, both rims together and every tangent edge fail. Of the lab's
shared set (100 cases, on the chain with 2878 and 2971) only that case
differs. OCCT's blend, chamfer and offset groups against the chain
without the patch (2760 cases): none fixed, broken or random, 1352 the
same, 167 failing in both, 1240 skipped, and one "changed result",
offset/shape_type_a/A1, which is no change: its own checkprops gives
0.0709586 with and without the patch (the test's reference 0.0709583);
the compared "Mass" lines after it in its log are other tests' output
(an offset group run alone had no change at all).
MitCad: cli.chamfer_across_rounding (a cylinder's rounded top rim and a
sphere cap's rounded rim chamfered with MitCad's chamfer, which sets the
option: ok, one body each, the exact volumes).

## 3038b

[3038b-chfi3d-tangent-edge-chamfer-start-into-each-face.patch](../opencascade/3038b-chfi3d-tangent-edge-chamfer-start-into-each-face.patch)

Test: geometry/tests/port/p3038-torus-rim-and-tangent-edge-chamfers.cpp
(ctest geometry.port.3038), its sphere cases: a sphere of 1200 cut at
z = 720 rounded 96 (the exact torus since 4174), the rim's tangent edge
chamfered 192 and 60 on the rounding and 192 and 96 past it, each one
valid solid within 1e-4 of the exact volume. Without the patch both were
not done in the Windows build of 0.87.0-rc1 (the first section's guess on
the flat outward, past the face); with it 10932693.02 and 30113447.24
against 10932692.97 and 30113447.03.

## 3037

[3037-boolean-near-seams-and-tangency.patch](../opencascade/3037-boolean-near-seams-and-tangency.patch)

Test: geometry/tests/port/p3037-boolean-near-seams-and-tangency.cpp
(ctest geometry.port.3037), OCCT alone: the upper half of a torus 1000 mm
across with a tube 1 mm across and a notch 0.12 mm across standing on its
flat, its side tangent to the seam's half plane: a valid cut, and a common
part of 8.32e-4 mm3, as with the torus turned 1 degree
(test_notch_on_the_torus_seam); the upper half of a torus 60 mm across
with a tube 16 mm across and a hole 1.9 mm across tangent inside its outer
edge at the seam's vertex: a valid cut, and a common part of 9.6019 mm3, as
with the torus turned 10 degrees (test_hole_tangent_at_the_torus_seam_vertex);
a plate 1 mm thick from a closed cubic outline 2100 mm around over [0, 1]
and a boss 0.48 mm across on its top overhanging the outline's tip by 1e-5
and 1e-6 mm: the fuse one valid solid of both volumes, as with both turned
10 degrees (test_boss_crossing_the_outline_before_its_closing_vertex).
MitCad's own: geometry/tests/test_seam_booleans.cpp (ctest
geometry.seam_booleans, the same three with MitCad's Cut and Join).
In the OCCT lab (cases 3037-notch-on-torus-seam,
3037-hole-tangent-at-torus-seam, 3037-boss-crossing-near-closing-vertex on
the stress corpus's shapes and 3037-boss-crossing-near-closing-vertex-rebuilt
on the rebuilt outline) the chain without the patch gives an empty common
part for the notch and the hole and an invalid fuse for the boss overhanging
by 1e-5 (BRepCheck_NotClosed on the plate's side face); with it the values
above, all valid. Of the lab's shared set (99 cases) these four differ, and
2415-seam-on-tangent-edge-and-slot-loft, whose seam variant's thick solid
with the arc join (1 mm) gives 18704.4 mm3, its variant with the seam away
from the tangent line's volume, where it gave 18705.1; and the cases of
mitcad#2979 and mitcad#2980 at a spline plate's closing point
(2979-closing-point, 2979-rebuilt-outlines, 2980-closing-point-options),
where the notch cut and the boss joined at the closing point now give one
solid where they gave none, the hollow plate's notch is valid, and the
hollow plate's boss keeps its two shells.
After patch 2979 in the chain (which makes the same on-pave test in each
edge's parameter, floored at `Precision::PConfusion()`), this patch's
on-pave narrowing keeps that floor too: without it, in bundle-dev-296, the
tangent boss of 150 on the tall prism lost its join (geometry.port.2979,
cli.closing_point_pad_boss_join). With the floor, of the lab's shared set
(100 cases) against the chain with 2979 and without this patch three
differ: the two torus cases (the notch and the hole now cut) and
2415-seam-on-tangent-edge-and-slot-loft as above; the boss cases and all of
mitcad#2979's and mitcad#2980's cases give what 2979 alone gives (every one
valid, the tangent boss one solid). OCCT's boolean group against that chain:
3305 the same, 2 failing with and without it, 786 skipped, none fixed,
broken or changed.

## 2993

[2993-chfi3d-guide-straight-past-an-end-span-on-the-spines-extension.patch](../opencascade/2993-chfi3d-guide-straight-past-an-end-span-on-the-spines-extension.patch)

Test: geometry/tests/port/p2993-guide-straight-past-an-end-span-on-the-spines-extension.cpp
(ctest geometry.port.2993), OCCT's chamfer alone on GitHub #978's plate (60
x 50, 10 thick, an opening of an elliptical arc, two arcs of radius 6 and a
line; the arcs meet the ellipse at 7.59 degrees): the start face's eight
edges and the opening's four (from the left arc and from the ellipse) at
0.1, 0.3, 0.5 and 1, and the face at 2 (test_start_face_and_opening_rim,
test_start_face_at_two): one valid solid of 18 (14) faces, the volume taken
away that of the bevels (d²/2 times the edges' length, d³/6 times the angle
the opening's curves turn through, less d³/3 at each outline corner, d³/3
tan(φ/2) more at each of the opening's two concave corners) within 2e-3 d.
In the OCCT lab (case 2993-elliptic-opening-start-face-chamfer, the plate
built in DRAW) the chain without the patch fails the face and the rim at
0.1, 0.3, 0.5 and 1 (at 1 the rim builds only from the ellipse), "compute of
chamfer failed" (the ellipse's stripe: "PerformSurf : Fail of
approximation!"); with it they are valid (the face 20450.757, 20437.423,
20410.768, 20285.940 and 19787.632 mm3 at 0.1, 0.3, 0.5, 1 and 2; the
formula's 20450.757, 20437.423, 20410.768, 20285.941, 19787.634). The
ellipse's edge alone at 0.1 (failing) and the straight chain alone at 3
(invalid) are the same with and without it.
Two earlier forms were too wide. The first ran every guide on a spine with
a tangent extension straight and moved fillet-wall-run-on's tower (volume
+0.0025 mm3; its corner of three blends 0.0021 and 0.0029 mm off the stored
body, which test_fillet_top_chains holds within 0.001). The second (the end
span on the extension, no length rule) passed the lab but in
bundle-dev-283 and bundle-dev-290 changed a corpus design's chamfer along a
fin's top chains (its chamfer faces 0.17 mm2 smaller) so that a rounding
after it built only on the file's stored state (f3d.corpus_designs); in the
lab, on that chamfer's dumped input body, its guides end in spans of 1.5
and 45 against a hundredth of their lengths, 0.22 and 1.3. It also moved
fin-end-rounding (7969.919803 to 7969.918437) and fin-end-strips
(7969.024896 to 7969.025617). Now (end span shorter than a hundredth of
the guide, the stretch PerformSetOfSurfOnElSpine adds at each end) the
chamfer's guides are not touched, and of the lab's shared set (100 cases)
only the plate's case differs; the fin-end cases are as without the patch
to the last digit. OCCT's blend, chamfer and draft groups against the chain
without the patch (867 cases: blend 431 same, 15 failing in both, 29
skipped; chamfer 239, 22, 18; draft 96, 11, 6): nothing fixed, broken,
changed or random. Again on the chain with 3080 and 3038 before it: of the
lab's shared set (101 cases, with 3038-torus-rim-and-tangent-edge-chamfers)
only the plate's case differs, and blend and chamfer (754 cases: 670 same,
37 failing in both, 47 skipped) are unchanged.
Offset, draft and boolean code does not reach the patch: outside TKFillet
only DRAW's commands use ChFiDS_Spine, ChFiDS_ElSpine or the ChFi3d builders
(ChFi3d_PerformElSpine is a builder function, not one of the ChFi3d
package's functions TKOffset calls).
MitCad: geometry.chamfer_elliptic_opening (MitCad's extrusion of the plate
and Chamfer of its start face with the tangent chain at 0.3 and 1: one
valid solid of eighteen faces, the outline's bevel d inside the plate and
the opening's d outside the opening on the start face, the top face with
its opening as extruded, the volume) and cli.chamfer_elliptic_opening (the
reported design's sketch rebuilt, extruded and chamfered at 0.3, edited to
1 and back to 0.3).
## 3115

[3115-seam-crossed-by-a-feature-taken-away-merge-and-draft.patch](../opencascade/3115-seam-crossed-by-a-feature-taken-away-merge-and-draft.patch)

Test: geometry/tests/port/p3115-features-taken-away-at-a-seam.cpp
(ctest geometry.port.3115), OCCT alone: a cylinder of 20 by 60 with a 4.8
pad turned 45 degrees whose corner is 1e-5 past the top rim at the seam,
and a cone frustum of 3 to 0.5 by 1000 with three holes in its top and a
0.12 pad 1e-6 past its rim at the seam, the features taken away with
BRepAlgoAPI_Defeaturing: valid, tolerance under 1e-6 (0.229 without the
patch), three faces, cutting the plain body out of the body gives the pad
(the whole body without the patch) and the plain body less the body the
holes; a cone frustum of 1000 to 400 by 2000 whose hole of 96 broke out
1e-5 past its rim at the seam, the hole taken away and the side drafted 3
degrees with BRepOffsetAPI_DraftAngle: valid, of the drafted frustum's
volume ("Impossible edge recomputation" without the patch).
In the OCCT lab (case 3115-closed-circle-chain-at-a-seam, the three
bodies): the cylinder's plain body at 1e-7 (0.23 without the patch) and
its stand-out region the pad, 110.592 (75508.8, the whole body, without
it); the cone's hole taken away and drafted, valid (refused without it);
the cone with pad and holes, built so, the same both ways. Case
3115-stress-bodies-features-taken-away (MitCad's own bodies of the
cylinder's and the cone's design, written before the draft): without the
patch the plain bodies at 0.23 and 4.4e-4, the cylinder's stand-out region
the whole body and the cone's cut-out region the whole body (11257.4);
with it 1e-7 and 1.8e-7, the pad (110.592, 0.001728) and the holes
(0.009425). The shared regression set: 102 cases, only these two differ.
Since bundle-dev-302 the exact circle is taken only where the circle
through three points of the first edge leaves an edge of the chain by more
than its tolerance (putting every closed chain on it moved
cli.offset_face_shell_roundings_reported's volume by 4e-6, past its
expectation); the cases above give the same results with that rule.
On the chain with 2979, 3037 and 2993 before it (bundle-dev-308): the
shared regression set, 102 cases, only the two 3115 cases differ, with the
values above; OCCT's draft, blend and chamfer groups against that chain
without 3115: 766 the same, 48 failing with and without it, 53 skipped,
none fixed or broken.
OCCT's draft and heal groups against the chain without
the patch: 1741 the same, 55 failing with and without it, 1056 skipped,
none fixed or broken.
MitCad: geometry.draft_hollows_and_seams (the cylinder's pad drafted and
joined again, of the drafted frustum's volume plus the pad; the cone with
pad and holes refused as narrowing to a point; the cone's hole refused as
closed by the widening draft).

## 3163

[3163-chfi3d-corner-of-two-chamfers-across-tangent-edges.patch](../opencascade/3163-chfi3d-corner-of-two-chamfers-across-tangent-edges.patch)

Test: geometry/tests/port/p3163-corner-of-two-chamfers-across-tangent-edges.cpp
(ctest geometry.port.3163), OCCT alone: a block of 60 by 40 by 25 whose
top's outer loop is rounded 2, the four edges between the top and the
roundings chamfered with SetTangentEdges 4 across the top and 2 down the
rounding (test_block_loop); a shim of 4 by 3 by 2 rounded 0.15, chamfered
0.3 and 0.15, and a plate of 1000 by 200 by 1 rounded 0.2, chamfered 0.4
and 0.2 (test_shim_and_plate_loops): each one valid solid taking away
within 1e-5 of the exact volume (each edge's section between the bevel's
chord, the top and the rounding's arc, along the edge between the mitre
planes of its corners); two adjacent edges of the block: one valid solid
(test_block_two_edges). SetTangentEdges is port patch 3038's, earlier in
the chain; without 3163 every case fails ("compute of chamfer failed").
In the OCCT lab (case 3163-rounded-top-loop-chamfers, the same bodies in
DRAW, mitcadchamf for the option): the loop takes 425.242288 on the block
(exact 425.242288), 0.166111 on the shim (0.166111), 56.649036 on the plate
(56.649037), two adjacent edges one valid solid; without the patch the
two edges and every loop fail; one edge alone is the same (88.763955). Of
the lab's shared set (103 cases) only that case differs. OCCT's blend and
chamfer groups against the chain without the patch (754 cases): none
fixed, broken, random or changed, 670 the same, 37 failing in both, 47
skipped. A pocket in the top across one chamfer's contact on the top (a
DRAW exploration): the walk over the top's whole surface is refused there
and the stripe walked within the face as before (that loop still fails).
MitCad: cli.chamfer_rounded_top_loop (the block, the shim and the plate
built and chamfered with MitCad's Chamfer, which sets the option: ok, one
body each, the exact volumes).

## 3165

[3165-chfi3d-end-cut-across-a-seam-running-a-period-up.patch](../opencascade/3165-chfi3d-end-cut-across-a-seam-running-a-period-up.patch)

Test: geometry/tests/port/p3165-sphere-cap-notch-rounding-beside-the-seam.cpp
(ctest geometry.port.3165), OCCT alone: a sphere of 25 cut flat at z = 15
with a notch of 2.4, 20 deep, and a sphere of 2 cut at z = 1.2 with a notch
of 0.19, 1.6 deep, each centred on the flat face's rim with its near side
1e-5 from the sphere's seam; the notch's edge on the flat face rounded with
2 and 0.22 (wider than the notch). Each is one valid solid, and the volume
it takes away is within 5e-4 of the volume taken with the notch turned
0.3 rad away from the seam (7.88693 against 7.88672; 0.0081689 against
0.0081686).
In the OCCT lab (case 3165-sphere-cap-notch-rounding-beside-the-seam, the
same bodies, mitcadblend): with the patch both are valid and take 7.887
and 0.008169, as away from the seam; without it both are invalid (the
seam kept from 0.6307 to 6.9267 on its circle, taking -1374 and -0.9085).
Of the lab's shared set (104 cases) only that case differs. OCCT's blend
and chamfer groups against the chain without the patch (754 cases):
nothing fixed, broken, random or changed; 670 the same, 37 failing in
both, 47 skipped.
MitCad: cli.fillet_notch_beside_sphere_seam (the two bodies with MitCad's
sphere, box cut and cylinder cut, the notch's edge rounded with Fillet: ok,
with the volumes).

## 3056

[3056-chfi3d-overflow-section-near-its-faces.patch](../opencascade/3056-chfi3d-overflow-section-near-its-faces.patch)

Test: geometry/tests/port/p3056-overflow-section-near-its-faces.cpp
(ctest geometry.port.3056), OCCT alone: a fin 0.54 wide (a lens between a
cylinder of 25 about z and one of 5.185 bulging 0.54 out of it, z 21.43 to
41.43) on a ring of 23.955 to 25 up to z 40.92, the fin's top edge along
its outer side rounded with 2, the ring's inner wall parallel to the axis
and tilted 9e-8 and 1e-6 rad about x: each one solid with four faces more,
valid once healed with ShapeFix_Shape (as MitCad's dressup heals), taking
0.7 to 0.9 mm3 away, the tilted ones within 1e-4 of the parallel one.
In the OCCT lab (case 3056-fin-on-ring-rounding, the same bodies in DRAW)
without the patch the tilted walls fail and the parallel one builds (12
faces, 6613.900 to 6613.120 mm3); with it all three build alike. On the
import's dumped body (case 3056-fin-on-thread, 87 faces) the rounding
fails without the patch and builds with it (91 faces, 0.800 mm3 taken
away, valid once healed), as on the file's stored body (397 to 401 faces,
0.8 mm3) with and without it. Of the lab's shared set (110 cases, with
these two and 3056-round-corner-plate and 3056-wave-band-top) only the two
fin cases differ: geometry.suite.fillet_overflow's plate beside a round
corner (rounded with 5, 523.6550 and with its tab 942.7960 mm3) and the
reported wave band's top edges rounded with 8.7 build as without the
patch. (The patch's first form, a contact within its own face's box
enlarged by the ball's diameter, failed the plate in the lab and, in
bundle-dev-320, that suite test and cli.wavy_fillet_reported.) OCCT's
blend and chamfer groups against the chain without the patch (754 cases:
670 same, 37 failing in both, 47 skipped): nothing fixed, broken, changed
or random.
MitCad: f3d.sweep_carried (item 137 of the design it reads: the fin's
rounding parametric and verified on the replay's body, mitcad#3056),
geometry.suite.fillet_overflow and cli.wavy_fillet_reported unchanged.

## 3304

[3304-chfi3d-end-cut-and-corner-across-a-stripe-split-at-a-seam.patch](../opencascade/3304-chfi3d-end-cut-and-corner-across-a-stripe-split-at-a-seam.patch)

Test: geometry/tests/port/p3304-rim-rounded-beside-a-seam.cpp
(ctest geometry.port.3304), OCCT alone, the roundings built as MitCad's
Fillet builds them (StopChainsAtTurns, CarryChainsAcrossNotches): a sphere
of 25 cut flat at z = 15 with a notch of 2.4 (rounded 2) and a sphere of 2
cut at z = 1.2 with a notch of 0.19 (rounded 0.22), the notch centred on
the rim, its near side 1e-5 from the seam, the rim alone and the rim with
the notch's edge; the upper half of a torus of 30 and 8 with a notch of
0.95 on the outer rim, the notch's edge alone and both rims with it
(rounded 0.8). Each is one valid solid, the volume taken within 5e-4 of
the notch turned 0.3 rad away (the torus' notch's edge alone within 2e-3
of 0.48134: with the notch away it is invalid, before the patch too).
In the OCCT lab (case 3304-sphere-and-torus-rim-rounded-beside-the-seam,
the same bodies, mitcadblend): without the patch every body beside the
seam is invalid (the sphere's rim taking 19.26 but invalid, its loop
4.807e4, the small sphere's loop 23.85, the torus' notch's edge 1.858e4,
its loop -2625); with it all are valid and take 19.26, 26.74, 0.01936,
0.02697, 0.4813 and 61.32, as away from the seam (19.27, 26.75, 61.31).
Of the lab's shared set (111 cases) only that case differs. OCCT's blend
and chamfer groups against the chain without the patch (754 cases):
nothing fixed, broken, random or changed; 670 the same, 37 failing in
both, 47 skipped. On the chain with 3056 under it the case and the 3056
cases give the same results.
MitCad: cli.fillet_rim_beside_sphere_and_torus_seam (the sphere's loop
and the torus' notch's edge and loop with MitCad's sphere, torus, box cut,
cylinder cut and Fillet: ok, with the volumes taken from the lab's bodies)
and cli.chamfer_rim_beside_sphere_seam (the sphere of 50's loop chamfered
4 across and 2 down, the notch 1e-5 clear of the seam: ok, taking the
lab's 412.257, as with the notch away; the stress corpus' sphere-cap
chamfers that mitcad#3305 traced to the corner beside the seam).

## 3305

[3305-chfi3d-under-anothers-ball-only-inside-its-other-contact.patch](../opencascade/3305-chfi3d-under-anothers-ball-only-inside-its-other-contact.patch)

Test: geometry/tests/port/p3305-square-notch-rounded-past-its-walls.cpp
(ctest geometry.port.3305), OCCT alone: a block of 60 by 40 by 25 with a
square notch of 4.8 by 4.8, 12.5 deep, centred on the top's +y edge (side
walls 2.4 long), the top's eight edges rounded (BRepFilletAPI_MakeFillet)
with 2.4, 2.8 and 3.5. Each is one valid solid taking the mitred
rounding's volume within 1e-6 of it (204.8 R^2 (1 - pi/4) - 4 R^3 (5/3 -
pi/2): 247.8534, 336.1534, 521.9513).
In the OCCT lab (case 3305-square-notch-rounded-past-its-walls, the block
with mitcadblend and with OCCT's blend, and the stress corpus' spline
outline with a notch of 150 rounded 70 and 90): with the patch the block
builds with 2.8 and 3.5 and takes 336.153 and 521.951; without it both
fail ("StripeEdgeInter : fillets have too big radiuses"), as does blend
with 2.8. The lab's interpolated spline outline builds with and without
the patch (it is not MitCad's fitted spline). Of the
lab's shared set (112 cases) only that case differs. OCCT's blend and
chamfer groups against the chain without the patch (754 cases): nothing
fixed, broken, random or changed; 670 the same, 37 failing in both, 47
skipped.
MitCad: cli.fillet_square_notch_past_its_walls (the block of 60 by 40 by
25 rounded 2.8 and the stress corpus' block of 4 by 3 by 2 with a notch of
0.36 rounded 0.21: ok, with the mitred volumes) and
cli.fillet_square_notch_spline_past_its_walls (mitcad#3038's
cli.fillet_square_notch_refused_at_once turned round: the spline outline
with a notch of 150 rounded 90 came out ok with the patch in the bundle
check; ok, taking 11170595.17 from 3000630119.837, within 1e-6; the lab's
interpolated outline takes 11015547 from its own body).

## 3172

[3172-blend-walk-end-on-a-seam-and-offset-cap-split-by-a-notch.patch](../opencascade/3172-blend-walk-end-on-a-seam-and-offset-cap-split-by-a-notch.patch)

Test: geometry/tests/port/p3172-notched-plate-rim-and-cap.cpp (ctest
geometry.port.3172), OCCT alone: the 1 mm spline plate of p2979 (closing at
(500, 0)) with a notch of 0.24, 0.5 deep, centred on the outline at
(0, -110). Its top loop (the rim's two edges and the notch's edge) rounded
with 0.28 as MitCad rounds (contours stopped at turns, carried across
notches): one valid solid; in a box of 6 mm about the notch nothing lies in
it and not in the plate's rounding less the notch, or the other way
(within 1e-6 mm3 either way), and in a box of 10 mm about the seam the same
against the plate's rounding. Chamfered 0.4 across the top and 0.2 down:
one valid solid, the same as the plate's chamfer about the seam. A box
1000 x 600 x 10 with a square notch (4.8 x 2.4, 5 deep) and with a round
one (2.4) at its top's front edge, hollowed with walls 2 inward, the top
removed, sharp joins: one valid solid each, of the volume worked out by
hand within 1e-6 of it (1251162.24 and 1251120.8201).
In the OCCT lab (case 3172-notched-plate-rim-and-hollow, the same bodies
in DRAW, mitcadblend and mitcadchamf, and a box plate 1 thick with the
plate's notch hollowed 0.2): without the patch the plate's rounding and
chamfer and the three hollows fail; with it all build as above (the
hollows 1251162.2400, 1251120.8201 and 1251.120820, as worked out by
hand). Of the lab's shared set (113 cases) only that case differs. OCCT's
blend, chamfer and offset groups against the chain without the patch
(2760 cases): nothing fixed or broken; 1351 the same, 167 failing in
both, 1240 skipped, and offset/shape_type_a/A1 (its volume one of three
values from run to run in the lab's earlier runs of other chains) and
offset/compshape/A3 (random) differ. (Run on the chain before 3304 and
3305; on the chain with them, the case gives the same results.)
MitCad: cli.notched_plate_top_loop_dressups (the plate from MitCad's
sketch with the notch at (0, -110): Fillet of the top face's loop with
0.28, the same volume as the plate rounded first and notched after;
Chamfer 0.4 x 0.2, within the notch's own edge's chamfer of the plate
chamfered first).

## 3171

[3171-intcurvesurface-quadric-roots-next-to-an-end.patch](../opencascade/3171-intcurvesurface-quadric-roots-next-to-an-end.patch)

Test: geometry/tests/port/p3171-quadric-roots-next-to-an-end.cpp
(ctest geometry.port.3171), OCCT alone, on patch 2979's plate (its outline
rebuilt from the solver's poles and knots, extruded 1): the outline at the
top against the cylinder of a notch 0.48 across, its side 0.0001 and
0.00001 mm clear of the closing point and on the other side of it, two
crossings each, on the cylinder, within 5e-4 of the curve's start (end);
the notch cut (as MitCad's boolean) and the side drafted 3 degrees in and
out (0.0001 clear), in (0.00001 and 0.36 clear): one valid solid of five
faces each, the notch's wall vertices within 1e-6 of its cylinder; the
notch on the other side drafted in: not done, without a failure.
In the OCCT lab (case 3171-draft-notch-at-closing-point, the plate and the
plate hollowed of 2979-closing-point, cut and drafted in DRAW): without the
patch the drafts with the notch 0.00001, 0.0001 and 0.36 mm clear, in and
out, and on the hollowed plate are invalid, their notch walls' vertices 5
to 6 micrometres off the cylinder, the notch on the other side drafted out
invalid (17 micrometres); 1 mm clear valid. With it every one is valid at
0 micrometres; the other side drafted in is refused both ways (the drafted
seam runs into the notch). The plate's top outline against the notch's
cylinder (DRAW's intersect, GeomAPI_IntCS) at the three places: no
crossing without the patch, two with it. Of the lab's shared set (114 cases) only that
case differs. OCCT's blend, chamfer, offset, draft, boolean and lowalgos
groups against the chain without the patch: 4971 the same, 200 failing in
both, 2142 skipped, none fixed or broken; offset/shape_type_a/A1 is OK
both ways with the same checked volume (0.0709586, OCCT's reference
0.0709583), only the group's closing plain Gauss sums differ (its volume
0.0709646 to 0.0709518, one face's area 0.598031 to 0.597674, the faces
exploded in another order).
MitCad: cli.closing_point_draft_seam (the plate rebuilt from its sketch's
points, the notch 0.0001 and 0.00001 mm clear of the closing point and A's
notch on the plate hollowed, each side drafted 3 degrees: status ok, one
body of five faces on the plate, the volumes with the notch kept).

## 3296

[3296-hlr-polygonal-segments-of-a-triangulation-past-the-estimate.patch](../opencascade/3296-hlr-polygonal-segments-of-a-triangulation-past-the-estimate.patch)

Test: geometry/tests/port/p3296-polygonal-segments-past-the-estimate.cpp
(ctest geometry.port.3296), OCCT alone: an HLRAlgo_PolyInternalData of a
fan of 4000 triangles that share only its centre node, each with two
corners of its own (8001 nodes, 10002 segments set aside), linked by
UpdateLinks: all 12000 sides linked as segments of their own, the segment
array the caller holds grown to them, every node still a node whose first
segment is one of them, each segment two corners of its one triangle.
Without the patch the last 1998 segments are written past the array: the
check of its size fails, or the run crashes on the nodes it overwrote.
MitCad: cli.drawing_base_view_reported.<drawing> (the reported staircase's Base View
in its own drawing and in one of its component: placed, with a scale, its
Front view drawn; before, the placement was refused with "drawing view:
SIGSEGV ..." on Linux).

## 3427

[3427-chfi3d-chamfer-guide-piece-of-a-notch-as-wide-as-its-radius.patch](../opencascade/3427-chfi3d-chamfer-guide-piece-of-a-notch-as-wide-as-its-radius.patch)

Test: geometry/tests/port/p3427-cone-rim-and-round-notch-chamfered.cpp
(ctest geometry.port.3427), OCCT alone: a cone frustum of 25 to 10 over
50, a round notch (a cylinder of radius 1.2, 10 deep) centred on its top's
rim 0.3 rad away from the cone's seam, the rim (two edges, split at the
seam's vertex) and the notch's edge on the top chamfered 2 across the top
and 1 down (BRepFilletAPI_MakeChamfer, SetTangentEdges as MitCad's). One
valid solid taking the exact mitre's volume within 1e-6 of it (the whole
cone's rim chamfered, then the notch and its countersink cone cut out by
booleans: 57.8738).
In the OCCT lab (case 3427-cone-rim-and-round-notch-chamfered, the cone
built in DRAW with the notch 0.3 rad away from the seam and beside it):
away from the seam the rim and the notch's edge chamfered 2 across and 1
down give one valid solid of 50951.742249 with mitcadchamf and chamf,
the exact mitre 50951.742244; without the patch both fail
(Geom_BSplineCurve::Segment). Beside the seam it fails with and without
the patch, and the notch's edge alone and the rim alone are the same both
ways (case 3427-cylinder-rim-and-round-notch-chamfered: on a cylinder of
radius 10 the same chamfer builds exactly with and without the patch,
beside the seam too; case 3427-diagonal-chamfer-ending-against-a-chamfer,
patch 1120's plate, and case 3427-block-edge-variable-rounding the same
both ways). Of the lab's shared set (122 cases) only the cone case
differs. OCCT's blend and chamfer groups against the chain without the
patch (754 cases, on the first form, which built every guide wholly past
an end in order, and again on the final form): nothing fixed, broken or
changed; 670 the same, 37 failing in both, 47 skipped. That first form
failed MitCad's
test_chamfer_end_against_chamfer (patch 1120's diagonal with the two edges
beyond it, through the facade) in the bundle check; the patch now takes
only an end edge whose curve is periodic.

## 3425

[3425-chfi3d-variable-radius-past-a-reflex-vertex-at-its-end-radius.patch](../opencascade/3425-chfi3d-variable-radius-past-a-reflex-vertex-at-its-end-radius.patch)

Test: geometry/tests/port/p3425-square-notch-variable-radius-past-its-walls.cpp
(ctest geometry.port.3425), OCCT alone: a block of 4 by 3 by 2 with a
square notch of 0.36 by 0.36, 1 deep, centred on the top's +y edge (side
walls 0.18 long), the top's eight edges rounded (BRepFilletAPI_MakeFillet,
each edge (0, R), (0.5, 2 R), (1, R)) with 0.18 to 0.36, 0.21 to 0.42 and
0.25 to 0.5: each one valid solid of 18 faces, tolerances within 1e-4,
taking the lab's volume within 1e-5 (0.24726032, 0.33537065, 0.4739053;
volumes integrated to 1e-9, as the lab's case); a constant 0.21 takes the
mitred rounding's volume within 1e-6 (14.36 R^2 (1 - pi/4) - 4 R^3 (5/3 -
pi/2)); a box of 40 by 20 by 10 with three parallel edges rounded from end
to end (1 to 3, 3 to 1.5, 2) keeps OCCT's law and the volume another
application built with OCCT stores (7882.294333, within 1e-7).
In the OCCT lab (case 3425-variable-square-notch): without the patch the
block builds only with 0.21 to 0.21 and 0.21 to 0.3 (0.20562684 both
ways: OCCT's law kept, its run past the walls' ends no lower than 0.13);
every other law, the block of 2400 by 1600 by 1000 (notch 190, 110 to
220), the block of 1000 by 200 by 1 (notch 0.48 and 0.6 deep, 0.28 to
0.56) and the spline outline of 2 by 3 (notch 0.29, 0.17 to 0.34) fail;
with it each is one valid solid. The block of 1000 by 200 by 1 with its
notch 0.5 deep fails both ways (the walls' roundings, 0.56 at their
middle, are deeper than the walls). The boxes of 40 and 50 take
7882.294334 and 9852.867917 both ways. Of the lab's shared set (122
cases) only that case differs. OCCT's blend and chamfer groups against the
chain without the patch (754 cases): nothing fixed, broken or random; 669
the same, 37 failing in both, 47 skipped, and blend/complex/E2 (a law of
15, 20 and 5 on one edge, its run past an end below 2.5) OK both ways,
its area 1.22197e+06 to 1.22201e+06 (OCCT's reference 1.22091e+06).
(The first version of the patch, the law of the given radii alone on
every prolonged spine, changed 80 cases of the variable radius groups by
up to 0.8 %, and MitCad's import of another application's box with
variable roundings came out 1.2e-4 off its stored volume.)
MitCad: cli.fillet_square_notch_variable_past_its_walls (the block of 4 by
3 by 2 with the notch of 0.36, its top's loop rounded with the variable set
0.21 / 0.42 at the middle / 0.21: ok, taking 0.33537065 from 23.9352).

## 2968

[2968-brepoffset-branch-past-a-seam-added-only-where-new.patch](../opencascade/2968-brepoffset-branch-past-a-seam-added-only-where-new.patch)

Test: geometry/tests/port/p2968-ruled-loft-in-a-ball-seam-across-a-crease.cpp
(ctest geometry.port.2968), OCCT alone: a ruled loft from a 40 x 40 square
at z 0 to the same square turned 45 degrees about z at z 100, cut by a
ball of radius 55 centred at (0, 0, 50), faces on one surface merged (14
faces), offset 1 inside with sharp joins (BRepOffset_MakeOffset, Skin,
tolerance 1e-6), the ball's seam turned about z to 0, 10, 20 and -10
degrees: each done, one valid shell of 14 faces, every face of the offset
1 from the body (within 1e-4), the four volumes within 1e-5 of each other.
Without the patch the turns 0 and 10 (the seam across the edge between a
twisted face and the ball's patch at the top corner on +x) are not done.
In the OCCT lab (case 2968-ruled-loft-in-a-ball-seam-across-a-crease): the
same four turns, without the patch 0 and 10 not done, 20 and -10 126561.0
mm3; with it all four 126561.0 mm3, valid. Of the lab's shared set (128
cases) only that case differs. OCCT's offset group against the chain
without the patch (2006 cases): nothing fixed, broken or random; 682 the
same, 130 failing in both, 1193 skipped, and offset/shape_type_a/A1 (the
complete intersection, arc join) OK both ways, its volume 0.0709518 before
and 0.0709586 with the patch (OCCT's reference 0.0709583).

The defeaturing part (BOPAlgo_RemoveFeatures, mitcad#2968 round 11): the
same file's test_roundings_taken_away_at_once builds the loft cut by the
ball (seam turned 20 degrees, clear of the edges), rounds its sixteen edges
between the ball's corner patches and the twisted faces 1 mm
(BRepFilletAPI_MakeFillet), and takes the sixteen roundings away at once
(BRepAlgoAPI_Defeaturing): valid, 14 faces and as many edges as the body
before the roundings, its volume within 1e-6, and the offset 1 inside done,
valid, its volume within 1e-5 of the body's own offset. In the OCCT lab
(case 2968-roundings-of-a-ruled-loft-in-a-ball-taken-away): without the
patch 34 faces and 107 edges and the offset not done; with it 14 faces, 36
edges, 144 171.000 mm3, offset 126 561.0 mm3, valid. Of the shared set (154
cases) only this case and 2968-ruled-loft-in-a-ball-seam-across-a-crease
differ. OCCT's blend, chamfer and offset groups against the chain without
the patch (2 760 cases): nothing fixed, broken, changed or random; 1 353
the same, 167 failing in both, 1 240 skipped. In MitCad's Shell
(geometry.shell_twisted_tower, acid-9 stage 5 with the ball's seam along
x): the cavity route builds the shell; in the lab the same steps give one
valid solid, the cavity 1 mm from every face. With the seam turned 20
degrees the offset of the tower without its roundings, its top moved out,
is still not done, with or without this part of the patch (the closed
offset is done).

## 3426

[3426-chfi3d-chamfer-across-a-hole-beside-its-edge.patch](../opencascade/3426-chfi3d-chamfer-across-a-hole-beside-its-edge.patch)

Test: geometry/tests/port/p3426-chamfer-across-a-hole-beside-its-edge.cpp
(ctest geometry.port.3426), OCCT alone (BRepFilletAPI_MakeChamfer, two
distances across the top and down the side): a closed spline outline of 30
extruded 25 with holes of 3.2 at x = -26.8 (y = -4.8, 0, 4.8), 10 deep, the
one at y = -4.8 breaking the outline, chamfered 1.5/0.75, 3.2/1.6 (the
contact through the holes' centres, the bevel joined over the breaking
hole) and 3.6/1.8; the outline at a fifteenth of the size with holes of
0.24 chamfered 0.24/0.12; a sphere of 4 cut at z = 1.2 with holes of 0.32
and a round notch on its rim chamfered 0.32/0.16. Each is one valid solid
whose volume is that of the same chamfer of the body without the holes,
less the holes, within a ten-thousandth of what the bevel takes. Without
the patch each chamfer fails ("PerformSurf Not Implemented" where the
contact reaches a rim).
In the OCCT lab (case 3426-chamfer-across-holes-beside-the-edge, those
bodies with mitcadchamf, plus 2/2, the small outline moved 10000 along x,
the outline of 30 with a square notch of 3.8 on the top's edge and the
outline of 1200 with holes of 130 and a notch of 150 chamfered 128/64):
every one valid and pierced, every one failed without the patch. Of the
lab's shared set (122 cases with this one) two others differ, both now exact: 3172's chamfer at
the plate's round notch (the plate's chamfer less the notch, 0.0219 mm³
off before) and 3304's sphere cap chamfered 4/2 with a notch away from the
seam (385.50 taken, the plain cap's chamfer less the notch; 412.26 before).
OCCT's blend and chamfer groups against the chain without the patch (754
cases): nothing fixed, broken or changed; 670 the same, 37 failing in both,
47 skipped.

## 3433

[3433-chfi3d-rim-piece-shorter-than-a-step-between-a-seam-and-a-notch.patch](../opencascade/3433-chfi3d-rim-piece-shorter-than-a-step-between-a-seam-and-a-notch.patch)

Test: geometry/tests/port/p3433-cone-rim-rounded-beside-its-seam.cpp
(ctest geometry.port.3433), OCCT alone: cone frustums (BRepPrimAPI_MakeCone,
the seam at +x) with a round notch centred on the top's rim, its near side
1e-4 along the rim from the seam, the top's outer loop rounded as MitCad's
Fillet does (StopChainsAtTurns, CarryChainsAcrossNotches): 2 to 1 over 3
with a notch of 0.12 radius, 1 deep, rounded 0.1 and 0.14, and 3 to 0.5 over
1000 with a notch of 0.06 radius, 0.5 deep, rounded 0.07. Each is one valid
solid whose volume taken (in a box about the top) is within 1e-5 of the same
rounding with the notch turned 0.3 rad away (0.0065991, 0.0129386,
0.003236). Without the patch each is an invalid solid.
In the OCCT lab (case 3433-rim-sliver-between-seam-and-notch, mitcadblend):
those three, the tall frustum with the notch 1e-5 clear (valid before too)
and rounded 0.05, and the frustum of 1000 to 400 over 2000 with a notch of
48 radius 2e-5 clear rounded 56: each valid with the volume of the notch
turned away (886100.1 on the large one), each invalid without the patch but
the 1e-5 one; the spline plate with the notch 2e-5 and 1e-4 from its
closing point (rounded 0.28, chamfered 0.4/0.2) and the cone chamfered
beside its seam fail with and without it. Of the lab's shared set (136
cases with this one) no other case differs. OCCT's blend and chamfer groups
against the chain without the patch (754 cases): nothing fixed, broken or
changed; 670 the same, 37 failing in both, 47 skipped.

mitcad#3573 (chamfers, and the join over a notch beside an end carried
across the seam): the same test, test_cone_rim_and_notch_chamfered_beside_the_seam:
a frustum of 25 to 10 over 50 with a notch of 1.2 (10 deep) centred on the
top's rim, its near side 1e-4, 0.1 and 0.5 clear of the seam, the rim and
the notch's edge chamfered 2 across the top and 1 down
(BRepFilletAPI_MakeChamfer with SetTangentEdges): one valid solid each
whose volume taken is within 1e-6 of the exact mitre's (the whole rim
chamfered, the notch and its countersink cut). Without the patch each
fails (0.5: an invalid solid). In the OCCT lab (case
3573-cone-notch-chamfer-and-hollowed-items-beside-the-seam): the notch 6e-4
past the seam and 1e-5 to 0.5 clear and 3 clear give the exact 50951.7422,
each failing without the patch but the 3 clear one (0.5: invalid,
51163.97); 1 clear stays an invalid solid. The stress cones hollowed first:
S7588's rounding beside the seam one valid solid with no
self-intersection taking 0.01294 (invalid without the patch), S4353's
failing with and without it (the notch opens the void; the rounding is
wider than the notch's wall above it). Of the lab's shared set (142 cases
with this one) four others differ, each as expected:
3433-rim-sliver-between-seam-and-notch (its roundings as before),
3427-cone-rim-and-round-notch-chamfered (the notch beside the seam now
built, 50951.742263, the exact mitre), 3470-cone-torus-and-plate-rims-chamfered-beside-the-seam
(S9922, S4304, S4776, S5790 failed, now valid with the exact volumes
50951.74224, 8962.454543, 3260911503, 573597090.7) and
3470-cone-rim-chamfered-alone-across-the-notch (the rim alone beside the
seam, invalid before and after, its volumes changed by up to 18). With the
check of the join on all joins (not kept) 2970's ring, 3172's plate and
3304's sphere cap had changed and 3433's plate with the notch away became
invalid. OCCT's blend and chamfer groups against the chain without the
patch (754 cases): nothing fixed, broken or changed; 670 the same, 37
failing in both, 47 skipped.

mitcad#3616 (the end piece up to twice the blend's width, first a quarter
of it): the same test, test_cone_rim_and_notch_chamfered_within_a_width_of_the_seam
(the chamfer above with the notch 0.7, 1.0 and 1.6 clear: the exact
mitre's volume within 1e-6),
test_cone_rim_and_notch_rounded_within_a_width_of_the_seam (the same
frustum's top loop rounded as MitCad's Fillet does, 1 with the notch 0.3,
0.5 and 0.8 clear and 2 with it 0.7, 1.0 and 1.6 clear: one valid solid
each taking within 1e-5 what the notch turned 0.3 rad away takes) and
test_variable_piece_past_the_seam_kept (a cylinder of 20, 80 tall, a notch
of 2.4 whose near side is 6 clear of the seam, the rim's piece from the
seam to the notch rounded from 2.8 to 5.6 halfway and back, the notch's
edge 2.8: one valid solid taking 220.841 within 1e-4). Traced in the lab:
the corner at the notch's near vertex reaches back about a width (the
bevels' contacts on the top cross 1.6 back along the rim from the notch's
vertex, rounded 1 0.87, rounded 2 1.6), so with the notch clear of the
seam by more than the quarter width but less than that reach, the
crossing lay on the analytic piece before the seam, the corner took it
round the end piece's period and the end piece's face ran round the whole
cone (a contact circle of radius 8 on the top, a self-intersecting wire):
an invalid solid each, with and without the patch. A sweep of the notch
from 0.1 to 5 clear (chamfered 2/1, rounded 1 and 2) and a notch of 3 (0.3
to 3 clear): before, the chamfer failed from 0.7 to 1.6 clear, rounded 1
from 0.3 to 0.8 and rounded 2 from 0.7 to 1.6 (the same for the gaps
between); now each of the 59 items is one valid solid with the volume of
the notch turned away (50951.7422, 51002.5464, 50981.3956 left; the notch
of 3: 50774.2777, 50825.5968, 50802.5543). The end piece's contacts are
now also checked against the analytic piece's at three points inside:
without that, 3484-variable-rim-beside-cylinder-seam's rim with the notch
away (the variable radius on the 6 long piece past the seam) took the
constant radius' 208.2 instead of 220.841. In the OCCT lab (case
3616-cone-notch-blend-within-a-width-of-the-seam, the nine items above,
each invalid before). Against the patch before this change, of the lab's
shared set (148 cases with this one) these differ:
3573-cone-notch-chamfer-and-hollowed-items-beside-the-seam (1 clear now
valid with the exact 50951.7422), 3427-cone-rim-and-round-notch-chamfered
and 3470-cone-rim-chamfered-alone-across-the-notch (the rim chamfered
alone with the notch away: 2 and 3 across invalid before, now valid,
50954.3304 and 50929.4575 against the boolean estimate's 50954.5397 and
50929.4104; 1.3 and 1.5 across 50973.1274 and 50967.6930, 0.020 and 0.065
off the estimate where they were 0.050 and 0.110 off; the loop with both
edges 50951.742282 for 50951.742249, the exact 50951.742263),
3574-variable-rim-loop-with-seam-vertex (the loop rounded with a constant
84: one face fewer, the piece past the seam on the torus's face, the
largest edge tolerance 1e-4 for 1e-6, valid with the same volume both
ways), 3484-variable-rim-beside-cylinder-seam (the constant rims with the
notch away 208.193 for 208.192 and 0.0878301 for 0.0878309) and
3433-rim-sliver-between-seam-and-notch (the large frustum's relative
difference to the notch away 2.02e-10 for 5.04e-10);
3638-offset-arc-join-volume lists its edges in another order run to run
(an offset case, no blend). OCCT's blend and chamfer groups against the
chain without the patch (754 cases): nothing fixed, broken or changed; 670
the same, 37 failing in both, 47 skipped.

## 3383

[3383-chfi3d-contact-on-an-edge-past-a-cut-away-extension-no-longer-on-it.patch](../opencascade/3383-chfi3d-contact-on-an-edge-past-a-cut-away-extension-no-longer-on-it.patch)

Test: geometry/tests/port/p3383-variable-rim-rounding-past-a-shallow-notch.cpp
(ctest geometry.port.3383), OCCT alone: a cylinder of radius 600 and 2400
tall, a notch (a cylinder of 70 from z = 1800 up through the top) centred
on the top's rim, and the top's loop (the rim and the notch's edge) rounded
with each edge's law (0, 84), (0.5, 168), (1, 84) (BRepFilletAPI_MakeFillet):
for the stress corpus' two notch centres (a corner 0.04 before the side's
seam line) and the notch turned 30 mm away from the seam, each one valid
solid with tolerances within 0.01, taking 14010370.8 within 1e-3; the rim
alone one valid solid taking 13284541.8 (its tolerances within 1.1: the
notch's wall cuts it with edges of 1.05, as a constant radius does); the
loop with a constant 84 takes 5618685.8 as before. Without the patch the
variable loop is invalid (a wire crossing itself, an unorientable shell,
edge tolerances of 1744) and the rim alone fails.
In the OCCT lab (case 3383-variable-rim-rounding-past-a-shallow-notch): the
same bodies, without the patch the loop invalid for the three notch
centres (2537897953 left of 2709832284, tolerances 1e4) and the rim alone
not built; with it each one valid solid (2695821913 left, tolerances within
1e-3), the rim alone 2696547742, the constant loop 2704213598 both ways. Of
the lab's shared set (136 cases, on the chain with 3426) five differ: that
case; 3428-square-notch-chamfer-on-mitcad-outline, whose chamfers across
100 and 128 failed and are one valid solid with the patch;
3482-square-notch-chamfer-volumes-on-mitcad-outline, whose chamfers across
100, 110 and 128 failed and are one valid solid each, taking 1.0003 to
1.0004 times the swept estimate; 3484-variable-rim-beside-cylinder-seam,
whose variable rims with the notch 1e-5 over or clear of the seam were
inside-out solids (cylinders of 20, 1.5 and 0.5) and are valid, taking
493.555, 0.20822 and 0.00771178 (2.37 times the constant radius' 208.192,
0.0878313 and 0.00325299 each, as the law r to 2r takes), the rims with
the notch away taking 220.841 and 0.0937873 instead of 220.853 and
0.0937924 (valid both ways); and 3425-variable-square-notch, whose spline
outline rounded from 0.17 to 0.34 takes 0.15184427 instead of 0.15184425
(valid both ways). OCCT's blend and chamfer groups against the chain
without the patch (754 cases): nothing fixed, broken, random or changed;
670 the same, 37 failing in both, 47 skipped.
MitCad: cli.fillet_variable_rim_over_shallow_notch and
cli.fillet_variable_rim_over_shallow_notch_turned (the two items with
MitCad's commands: the rounding ok taking the same volume, the body valid,
the three holes after it ok, the turned body's volume kept).

## 3443

[3443-brepoffset-section-across-a-closed-sides-seam-beside-a-notch.patch](../opencascade/3443-brepoffset-section-across-a-closed-sides-seam-beside-a-notch.patch)

Test: geometry/tests/port/p3443-notched-spline-plate-hollowed-beside-its-seam.cpp
(ctest geometry.port.3443), OCCT alone: the 1 mm spline plate of p2979 and
p3172 (closing at (500, 0), its side closed but not periodic) with a notch
(a cylinder of 0.24 from z = 0.5 to 1) whose axis lies 0.24 along the
outline from the closing point, its near side 0.0001 from it; hollowed with
BRepOffsetAPI_MakeThickSolid::MakeThickSolidByJoin (walls 0.2 inward, Skin,
sharp joins, the top removed, as MitCad's Shell). One valid solid, the same
as the walls built by hand by booleans (the notched plate less the outline
offset 0.2 inward from z = 0.2 up, less a cylinder of 0.44 about the
notch's axis from z = 0.3 up) to 1e-6 both ways in boxes 10 across at the
notch, at each fitted point and on the floor.
In the OCCT lab (case 3443-notched-spline-plate-hollowed-beside-its-seam):
the same, 0.000000 in each box; without the patch the thick solid is not
done. Of the lab's shared set (136 cases) three others differ:
3442-offset-top-beside-a-closed-sides-seam builds (the hole 1e-3 from the
seam: one valid solid of five faces, before no shape), and
2457-spindle-torus-quarter and 2800-boss-wall-in-rib-past-the-seam give no
shape where they gave wrong ones (bodies of no volume, valid by the check;
an invalid body). OCCT's offset group against the chain without the patch:
nothing fixed or broken (twice, on the first form and the final one: 682
and 681 the same, 130 failing in both, 1193 skipped); the changed result
(offset/shape_type_a/A1, OK both ways, 0.0709586 to 0.0709518) is DRAW's
default integration, 0.0709586 both ways at 1e-9; the one counted random
on the final run, offset/compshape/A3 (its TODO names OCC23068 as a random
failure), comes out right or wrong from run to run in one session with
the patch and with its BRepAlgo_Loop change taken out (wrong in 3 of 5),
which is the only part of the patch on its way.

## 3385

[3385-brepfilletapi-chamfer-says-where-it-fails.patch](../opencascade/3385-brepfilletapi-chamfer-says-where-it-fails.patch)

Test: geometry/tests/test_overhanging_boss_words.cpp (ctest
geometry.overhanging_boss_words, test_chamfer_says_where_the_kernel_stops):
the stress corpus' closed spline plate (through (500, 0) to (329, -65.7),
1 thick) with a boss of radius 0.24 overhanging its rim by 0.000001 mm at
the outline's closing point, the top's loop chamfered 0.4 across the top
and 0.2 down through MitCad's facade: one valid solid, or refused in the
words of where the chamfer's computation stopped, never "the distance may
be too large for the edges". The patch only adds accessors (the
computation is unchanged): without it MitCad's chamfer_failure does not
compile, so there is no before/after run of the test; OCCT's own blend and
chamfer groups cannot change.

## 3482

[3482-chfi3d-walked-piece-keeps-its-start-inside-the-face-on-a-closed-spine.patch](../opencascade/3482-chfi3d-walked-piece-keeps-its-start-inside-the-face-on-a-closed-spine.patch)

Test: geometry/tests/port/p3482-square-notch-chamfer-on-a-fitted-outline.cpp
(ctest geometry.port.3482), OCCT alone: MitCad's closed fitted-spline
outline (the solver's clamped cubic B-spline through eight points, closing
at +X) extruded 1000, a square notch 150 wide and 500 deep centred on its
edge at +Y (side walls 75.97 long), the top's loop (five edges) chamfered
100/50 and 128/64 (BRepFilletAPI_MakeChamfer, SetTangentEdges as MitCad's).
Each is one valid solid taking the bevel's triangle times its centroid's
path along the top's loop within 2e-3 (in the lab 3e-4 to 4e-4 over it).
Without the patch both fail at the corner of the rim's and the -x side
wall's bevels ("failed intersection of tangency lines on common face").
In the OCCT lab (cases 3428-square-notch-chamfer-on-mitcad-outline and
3482-square-notch-chamfer-volumes-on-mitcad-outline, mitcadchamf): 100,
110 and 128 across, which failed, are valid, taking 15859836, 19127708 and
25747104 (the notched body 3000630119.5, Gauss-Kronrod); 76 and 90 as
before (90 takes 12888444), and so the notch at -Y and DRAW's interpolated
outline with 128. Stress item S4659 (the same body with three holes
of 130 at x = -1072, 400 deep) chamfered 128/64 is one valid solid holding
the notched body's chamfer less the holes (2960091780.4 against
2960091779.8). Of the lab's shared set (135 cases with this one) four
others differ: 3383's variable rim roundings past a shallow notch (S5855,
S5945, the notch turned, and the rim alone), invalid before, are valid
(the rim alone with an edge tolerance up to 10); 3484's variable rim
roundings over or beside the cylinder's seam, invalid before, are valid,
and its rims away from the seam take 5e-5 less (220.841 for 220.853 on the
cylinder of 20); 3425's spline-2 rounding takes 1.3e-7 more; 3227's
drafted notched prism's rim piece rounded alone, an invalid result with
vertices hundreds of mm away before, is now refused (Standard_ConstructionError
after the line is cut back; mitcad#3227, unsolved either way). Each of those
walks on past its spine's end came round onto the spine's own edge, the
cause this patch takes away. OCCT's blend and chamfer groups against the
chain without the patch (754 cases): nothing fixed, broken or changed; 670
the same, 37 failing in both, 47 skipped.
## 3442

[3442-brepoffset-offset-face-beside-a-closed-sides-seam.patch](../opencascade/3442-brepoffset-offset-face-beside-a-closed-sides-seam.patch)

Test: geometry/tests/port/p3442-offset-top-beside-a-closed-sides-seam.cpp
(ctest geometry.port.3442), OCCT alone, on patch 3171's plate (its outline
rebuilt from the solver's poles and knots, extruded 1): a hole 0.48 across
and 0.5 deep from the top centred (499.75999, 0) and (499.7599, 0), its
wall crossing the outline 0.0001 and 0.001 mm beside the side's seam, cut
as MitCad's boolean; the top offset 0.4 as MitCad's Offset Face
(BRepOffset_MakeOffset, Skin, sharp joins, tolerance 1e-6): done, one
valid solid of five faces, the hole's wall (a cylinder) and floor (z = 0.5)
kept, the top at z = 1.4. No volume there: OCCT's integration over this
plate's spline side gave the plate 161284 mm³ by default and 143960
adaptively in the lab.
In the OCCT lab (case 3442-offset-top-beside-a-closed-sides-seam, the same
plate in DRAW), on the chain with port patch 3443 before it: without the
patch the hole 0.0001 mm beside the seam gave a valid solid of two faces
(a wrong body); with it one valid solid of five faces. 0.001 mm is one
valid solid of five faces both ways (3443's trim; before 3443 it gave no
shape without this patch). 0.00001 mm gives no shape both ways (the cut
merges the top's seam vertex with the hole's crossing, its notes), the
hole straddling the seam a valid solid both ways. Of the lab's shared set
(139 cases) two other cases differ: 2418-pipe-shell's unrounded pipe 2 mm
inward Sharp, 1018496.259 to 1018495.543 mm³ by DRAW's default integration
(valid both ways; integrated adaptively, case
3442-pipe-shell-crotch-sharp-volume, 1019549.133 on both chains: noise),
and 3384-neck-thinner-than-twice-the-wall's offset 0.2 inside, done and
invalid before, not done now (MitCad refuses both). OCCT's offset group
against the chain without the patch (before 3443 came in, with this
patch's own trim): 1062 the same, 166 failing in both, 1193 skipped, none
fixed or broken (offset/compshape/A3 marked random).
MitCad: cli.closing_point_offset_top_hole (the plate rebuilt from its
sketch's points, the hole 0.0001 and 0.001 mm beside the seam, each top
offset 0.4: status ok, one body of five faces each, the plate's volume
times 1.4 less the hole's 0.48 diameter over 0.9 mm, as MitCad measures).

## 3384

[3384-brepoffset-connected-intersection-of-an-edge-without-an-image.patch](../opencascade/3384-brepoffset-connected-intersection-of-an-edge-without-an-image.patch)

Test: geometry/tests/port/p3384-neck-thinner-than-twice-the-wall.cpp
(ctest geometry.port.3384): a 10 x 10 x 1 plate with a neck lofted on its
top by MitCad's loft, from a 0.4 x 0.4 square at z 1 to a circle of
diameter 0.4 at z 1.4 with tangent edges merged (as a new loft from the
panel or MCP takes it; without the merge the side across the circle's
start is two faces and the offset goes another way), joined by OCCT's fuse
with faces on one surface merged (11 faces), offset 0.24 inside with sharp
joins (BRepOffset_MakeOffset, Skin, tolerance 1e-6): no exception, not
done, with BRepOffset_CannotExtentEdge. Without the patch the offset
crashes the test (a segmentation fault in BRep_Tool::IsClosed; no crash
handlers are installed). MitCad: geometry.shell_neck_thinner_than_the_wall,
the same plate and neck through MitCad's Join and Shell 0.24 with no face
removed: built by the cavity, one valid solid of 52.929 mm3 (within 0.01),
the plate hollow and the neck solid, the body unchanged; without the patch
the shell's first offset crashes it. (The same plate and neck through the
model on a build before the patch, the crash caught by the handler of
mitcad#2968: the first offset crashed and the cavity built 52.929 mm3.)
In the OCCT lab (case 3384-neck-thinner-than-twice-the-wall: the 10 x 10
piece round the neck of the stress corpus item's body): offset 0.24 inside
with sharp joins, without the patch OSD_SIGSEGV (address 0x60), with it not
done ("Can not extent edge"); the rounded join at 0.24 (done, invalid) and
sharp joins at 0.2 (done, invalid) and 0.3 (done, valid) the same both ways.
Of the lab's shared set (131 cases, one of them added during the run
without a reference result yet) only that case differs.
OCCT's offset group against the chain without the patch (2006 cases):
nothing fixed, broken or random; 681 the same, 131 failing in both, 1193
skipped, and offset/shape_type_a/A1 (the complete intersection, arc join)
OK both ways, its volume 0.0709586 before and 0.0709518 with the patch
(OCCT's reference 0.0709583): the same two volumes the proof of patch
2968 records the other way round, and the patch changes nothing on an
offset that is done (its lines are reached only where the offset crashed
or raised before).
(The lab runs were on the chain before patch 3426, which changes only the
blends.)

## 3578

[3578-chfi3d-full-round-of-closed-chains-meeting-on-one-contact-line.patch](../opencascade/3578-chfi3d-full-round-of-closed-chains-meeting-on-one-contact-line.patch)

Test: geometry/tests/port/p3578-full-round-of-closed-chains.cpp
(ctest geometry.port.3578), OCCT alone: a stadium plate (straight runs of
150 joined by half circles of 45) and a box 150 x 90 x 40 whose upright
edges are rounded with 20 first, both 40 thick, their top and bottom
outlines rounded with 20 (a full round): one valid closed solid each,
every edge between two faces, no side face left, the volume the core's
prism plus the half disc of 20 swept along the core's outline within 1e-6
relative; 0.1 % smaller (19.98), valid. With MitCad's dressup:
geometry/tests/test_fillet_full_round_closed_chain.cpp (ctest
geometry.fillet_full_round_closed_chain): the same bodies at 20 with no
note or information (before, built 0.1 % smaller with an info).
In the OCCT lab (case 3578-full-round-of-closed-chains): without the patch
both full rounds are invalid (the shells open along the meeting line, the
stadium's 10 faces right and its volume 699241.741204 the exact one), with
it valid with the same faces and volumes; at 19.98 the same both ways.
Of the lab's shared set (142 cases) only that case differs; OCCT's blend
and chamfer groups against the chain without the patch: nothing fixed,
broken or changed (670 the same, 37 failing in both, 47 skipped).

## 3576

[3576-brepoffset-edge-image-vanishing-inside-a-notchs-offset.patch](../opencascade/3576-brepoffset-edge-image-vanishing-inside-a-notchs-offset.patch)

Test: geometry/tests/port/p3576-closed-offset-of-notched-plate-beside-its-seam.cpp
(ctest geometry.port.3576), OCCT alone: the 1 mm spline plate of p3443
(closing at (500, 0), its side closed but not periodic) with a notch (a
cylinder of 0.24 from z = 0.5 to 1) beside the closing point, its near side
0.00001 and 0.0001 from it (the stress corpus' S0705 and S8631), the side
undrafted and drafted 3 degrees either way; offset by -0.24 with
BRepOffsetAPI_MakeOffsetShape::PerformByJoin (Skin, sharp joins, as
MitCad's closed Shell's cavity). One valid solid each, the same as the
cavity built by hand (the plate without the notch, drafted alike, offset
alike, less a cylinder of 0.48 about the notch's axis from z = 0.26 up) to
1e-6 both ways in boxes 10 across round the outline, undrafted at the notch its volume
there to 1e-6 (the booleans of the cavity with the one by hand at the notch,
which share faces cut at the seam, are not reliable), its faces 0.24 from the body's to 1e-6, and the
body less it one valid solid. In the OCCT lab (case
3576-closed-offset-of-notched-plate-beside-its-seam): the same, 0.000000 in
each box, the faces 0.2400000 apart (drafted outward 0.2399996); without
the patch the offset is not done at either place, drafted or not.
Of the lab's shared set (142 cases) no other case differs.
OCCT's offset group against the chain without the patch: nothing fixed or
broken (682 the same, 130 failing in both, 1193 skipped); the changed
result (offset/shape_type_a/A1, OK both ways, 0.0709518 to 0.0709586) is
the one section 3443 found to be DRAW's default integration.
With its ctest the failure is still to be shown in the port's before/after
run (tools/occt-port-proof.py).
Drafted outward on the chain with patch 3459 (the drafted side periodic),
the offset was a valid solid of two faces, nothing at the boxes and its
faces 0 from the body's (mitcad#3626: geometry.port.3576 failed on dev from
bundle-dev-460; the chain without 3459 and the chain with 3433's earlier
form and without 3382 were checked in the lab: 3459 alone makes the
difference). With the arcs' middles taken by length in TrimOverOrigins, the
lab's case gives at both places, undrafted and drafted 3 degrees either
way, 0.000000 in each box and the faces 0.2400000 apart, the hollow valid.

## 3382

[3382-bop-seam-edge-along-a-tools-face-within-tolerance.patch](../opencascade/3382-bop-seam-edge-along-a-tools-face-within-tolerance.patch)

Test: geometry/tests/port/p3382-tool-along-a-seam-within-tolerance.cpp
(ctest geometry.port.3382), OCCT alone: a cylinder 1200 mm across and 2400
tall, its top edge rounded with 60 mm, and a hole 140 mm across and 600
deep from z = 1800 at x = 529.9999999, leaving a wall of 1e-7 mm on the
side's seam: a valid cut of one solid, its common part 9177423.81 mm3, as
with the hole turned 10 degrees (test_hole_along_the_seam_of_a_rounded_cylinder);
a plate 1 mm thick from a closed cubic outline 2100 mm around over [0, 1]
and a notch 0.48 mm across and 0.5 deep centred on the outline beside the
closing point, which lies 1.4e-6 mm inside it: a valid cut of one solid,
its common part 0.0450919 mm3, as with the notch moved 1e-5 mm off the
closing point (test_notch_across_the_closing_point_of_a_spline_plate).
MitCad's own: geometry/tests/test_invalid_boolean_words.cpp (ctest
geometry.invalid_boolean_words), MitCad's Cut of the same hole, refused in
words before, built now and leaving what the turned hole leaves.
In the OCCT lab (case 3382-hole-and-notch-along-a-seam-within-tolerance)
the chain without the patch gives an invalid cut and no common part for the
hole on the seam, for the notch as placed on the stored plate
(3037-spline-plate.brep) and for it on the rebuilt plate; with it all three
are valid, 9177423.813 and 0.0450919 mm3, the values of the hole turned 10
degrees and of the notch moved 1e-7 or 1e-5 mm off the closing point. The
notch on the rebuilt plate with the closing point 1e-6 mm outside it (its
side clear of the seam) was valid but took out the whole notch (0.0904779
mm3) and is invalid with the patch: the face/face step finds no section
line beside the seam there (mitcad#3620: MitCad's Cut refused it in words;
valid and built since port patch 3638, section 3638).
Of the lab's shared set
(131 cases) only this case and 3157-hole-along-cylinder-seam-under-rounding
differ, whose hole on the seam is valid now. The check after the
face/face step takes pave blocks of different arguments only since
bundle-dev-434, whose f3d.corpus_designs failed with it taking any: a
design's dent hole of two coincident drills was cut whole, the import
took that definition and the circular pattern of it could not be cut
(C-Pattern3, R-Pattern1 fell back); with the narrower check the dent's
cut is as without the patch and the seam cases are unchanged (of the
lab's shared set, then 137 cases, the same two differ; the groups as below). OCCT's boolean, blend and chamfer groups against the chain without the patch: 3975 the same, 39 failing both ways, 833 skipped, none fixed, broken or changed.

## 3500

[3500-chfi3d-variable-radius-walk-on-a-short-wall-past-a-reflex-vertex.patch](../opencascade/3500-chfi3d-variable-radius-walk-on-a-short-wall-past-a-reflex-vertex.patch)

Test: geometry/tests/port/p3500-square-notch-variable-radius-on-cylinders.cpp
(geometry.port.3500), OCCT alone, with MitCad's laws (the rim one contour
through the seam, its law over the contour's abscissa as dressup.cpp's
add_variable gives it; each notch edge (0, R), (0.5, 2 R), (1, R)): a
cylinder of 1 by 1000 with a square notch of 0.12, 0.5 deep, centred on the
rim at +y, its top's loop rounded 0.05 to 0.07 (one valid solid of 12 faces
within 1e-4, taking 0.0025212773) and its notch's edges rounded 0.07 to
0.14 (10 faces, 0.00063853683); a cylinder of 3 by 4 with a notch of 0.36,
1.5 deep, its notch's edges rounded 0.21 to 0.42 (10 faces within 1e-4,
0.017240447); the two whole loops as the stress items have them, 0.07 to
0.14 and 0.21 to 0.42 (12 faces within 1e-4, 0.0079225739 and 0.21391826;
on this chain after 3383); volumes within 1e-5.
In the OCCT lab (case 3500-variable-square-notch-cylinders, on the chain
with 3433 and 3383): without the patch the thin cylinder fails each way (the
walk drags at its start) and the 3 by 4 cylinder takes the same volumes with
its corners' tolerances at 0.0177 (the notch) and 0.07 (the loop); with it
as above. Of the lab's shared set (137 cases)
only 3425-variable-square-notch also differs: its block of 2400 by 1600 by
1000 keeps its volume with its largest tolerance 1.58e-4 (8.0e-5 before),
the block of 1000 by 200 by 1 (notch 0.6 deep) and the spline outline of 2
come within 1e-4, and the block with the notch 0.5 deep (no rounding exists)
gives an invalid solid instead of failing.
OCCT's blend and chamfer groups against the chain without the patch (754
cases, on the chain with 3433 and 3383 and before them alike): nothing
fixed, broken or changed; 670 the same, 37 failing in both, 47 skipped.
MitCad: cli.fillet_square_notch_variable_cylinders (the two cylinders'
notches and loops, as the stress items without their holes and placement:
ok, with the lab's volumes) and
cli.fillet_square_notch_variable_hollowed (the hollowed block: one body,
the back face taken away by MitCad's rounding over narrow faces).

## 3574

[3574-chfi3d-variable-radius-law-without-swings-and-run-on-cut-at-a-regular-section.patch](../opencascade/3574-chfi3d-variable-radius-law-without-swings-and-run-on-cut-at-a-regular-section.patch)

Test: geometry/tests/port/p3574-variable-rim-loop-with-seam-vertex.cpp
(ctest geometry.port.3574), OCCT alone: patch 3383's body (a cylinder of
radius 600 and 2400 tall, a notch, a cylinder of 70 from z = 1800 up
through the top, on the top's rim) with the notch turned 0.3 rad round the
axis from where its corner meets the side's seam line, on either side of
it, so that the cylinder's seam vertex lies on the rim and the rim is two
edges; the top's loop (the rim and the notch's edge) rounded with each
edge's law (0, 84), (0.5, 168), (1, 84) (BRepFilletAPI_MakeFillet): each
one valid solid with tolerances within 0.01, taking 13313753.9 within
1e-3; the rim alone one valid solid each way taking 12377378.3 (its
tolerances within 1.1: the notch's wall cuts it with edges of 1.05, as a
constant radius does with 1.03); the loop with a constant 84 takes
5618685.8 as before. Without the patch the loop with the notch after the
seam fails, with the notch before it is an inside-out body with edge
tolerances up to 1000, and the rim alone fails both ways.
In the OCCT lab (case 3574-variable-rim-loop-with-seam-vertex): the same
bodies; without the patch the loop not built (after the seam) and invalid
(before it: -4031898 left of 2709832284, tolerances 1e3), the rim alone
not built either way; with it each loop one valid solid (2696518530 left,
tolerances 1e-4), the rim alone 2697454906 (tolerances 1e1, the 1.05
above), the constant loop 2704213598 both ways. Of the lab's shared set
(139 cases, on dev's chain with 3383) only that case differs.
OCCT's blend and chamfer groups against the chain without the patch (754
cases): nothing fixed, broken, random or changed; 670 the same, 37 failing
in both, 47 skipped.

## 3470

[3470-chfi3d-chamfer-of-a-cone-rim-and-notch-beside-the-seam.patch](../opencascade/3470-chfi3d-chamfer-of-a-cone-rim-and-notch-beside-the-seam.patch)

Test: geometry/tests/port/p3470-cone-rim-chamfered-beside-the-seam-and-across-a-notch.cpp
(ctest geometry.port.3470), OCCT alone: a cone frustum of 25 to 10 over
50 and a round notch (a cylinder of radius 1.2, 10 deep) centred on its
top's rim, the body cut with SimplifyResult as MitCad's cut. (1) The
notch's axis 0.12001 rad from the cone's seam (its near side just past the
seam's end, the stress corpus' place), at 1 and 40 times the size: the rim
and the notch's edge chamfered 2 across the top and 1 down
(BRepFilletAPI_MakeChamfer, SetTangentEdges as MitCad's), one valid solid
taking the exact mitre's volume within 1e-6 of it (the notched body's
common with the whole rim's chamfer, less the notch's countersink cone).
(2) The notch 0.3 rad away from the seam, the rim alone chamfered 1.5, 2
and 3 across and 1 down: one valid solid each, the whole rim's chamfer
less the notch within 1e-6. Without the patch (1) fails and (2) is invalid
(2 and 3) or 0.1 too large (1.5).

MitCad: cli.chamfer_cone_rim_and_notch_beside_the_seam (stress item
S9922's commands: the cone, the notch over the seam's end, the top's loop
chamfered 2 and 1 with the top as reference: status ok, 50951.7422).

In the OCCT lab (cases 3470-cone-torus-and-plate-rims-chamfered-beside-the-seam
and 3470-cone-rim-chamfered-alone-across-the-notch, DRAW's mitcadchamf,
the exact volumes by booleans): S9922, S4304, S4776 and S5790 failed and
build exactly (50951.74224, 8962.454543, 3260911503, 573597090.7); S2371's
body as cut fails both ways (OCCT's cut of its notch is wrong, the notch
reaching above the top builds exactly both ways); S2546 (half torus)
fails and S6390 (spline plate, rim alone) is invalid both ways. The rim
alone with the notch away: 1.1 the same, 1.2 fails both ways, 1.3 and 1.5
exact (before 0.05 and 0.11 too large), 2 and 3 exact and valid (before
invalid); beside the seam invalid both ways. The 3427 case's notch beside
the seam (the rim and the notch's edge) builds exactly (50951.742263, the
exact mitre 50951.742248). Of the lab's shared set (126 cases) only these
three cases differ. OCCT's blend and chamfer groups against the chain
without the patch (754 cases): nothing fixed, broken or changed; 670 the
same, 37 failing in both, 47 skipped.

## 3597

[3597-draft-side-extruded-off-the-pull-direction.patch](../opencascade/3597-draft-side-extruded-off-the-pull-direction.patch)

Test: geometry/tests/port/p3597-draft-side-extruded-off-the-pull-direction.cpp
(ctest geometry.port.3597), OCCT alone with BRepOffsetAPI_DraftAngle: a
cylinder of radius 10 about z between the planes square to a direction
tilted 15 (44) degrees about x through (0, 0, 45) and (0, 0, 15), its side
drafted 3 degrees about the upper plane both ways: valid, of the volume of
its elliptic section's offset swept along the direction (H A +- L t H^2 / 2
+ pi t^2 H^3 / 3, the perimeter L integrated) within 1e-3; tilted 46
degrees: Add refuses it (the bound, just outside). The reported arm (a
base 70 wide, straight sides tangent to a tip arc of 14.5, 55 high, the
part above a plane sloped 15 degrees cut away), one straight side drafted 7
degrees about the sloped plane: the tip and the other side taken along,
valid, symmetric in x (-35 to 35, both straight sides of one area), no
cylinder left, 112786 mm3. Without the patch Add refuses the cylinder (the
tilted one, and the arm's tip through the side's tangent chain).
In the OCCT lab (case 3597-draft-sides-about-a-sloped-top): without the
patch every draft about the sloped plane is refused (the tip cylinder;
the tilted cylinders were added after that run, and NewSurface's axis
check refuses them the same way); with it the arm's sides and tip
drafted 7 degrees about the sloped face both ways are valid (112786 and
143680 mm3, x bounds 35 and 37.111, side areas 2646.83 and 2691.91, the
same with the sides and tip, the sides, one side or the tip selected), the
sloped pocket's four walls drafted about its floor (726474 and 719538 mm3)
and the slope across the arm (125592 and 163010 mm3) valid, a round boss
cut by a sloped plane drafted about it valid (its seam on the drafted
cylinder; invalid before the seam's curves were put at its first and last
u), the tilted cylinders of the test as above, and the controls along the
extrusion (about the bottom, about the uncut prism's flat top, the arm as
a block's common part with the prism) unchanged; a block whose top edge is
rounded, its side drafted about a plane tilted 15 degrees (the rounding
runs across the pull), refused before and after. Of the lab's shared set
(147 cases) only 3638-offset-arc-join-volume also differs: the same edge
lengths listed in another order (an offset, which reaches no draft code).
OCCT's draft group against the chain without the patch (113 cases): 96
the same, 11 failing in both, 6 skipped; nothing fixed, broken or changed.
MitCad: geometry.draft_about_sloped_top (the reported arm drafted with the
tangent chain and with the sides and tip selected, symmetric with the
lab's volumes; one side without the tangent chain refused in words; the
controls along the extrusion, the arm cut from a block, the sloped pocket;
a rod across the pull and a cone tilted 15 degrees refused in words).

## 2992

[2992-brepblend-walk-turning-about-a-still-point-of-the-edge-gets-its-transitions.patch](../opencascade/2992-brepblend-walk-turning-about-a-still-point-of-the-edge-gets-its-transitions.patch)

A part of mitcad#2992: the w of the reported wrapped lettering rounds at
0.1 and 0.2, not yet at 0.25, and the t not at all (the patch's header
names both open faults and their causes). In the OCCT lab (cases
2992-wrapped-letter-lines, the w and t raised on a rod with the outline's
lines laid as lines as MitCad's wrapped emboss lays them;
2992-wrapped-letter-rims, the same with every piece a curve;
2992-rim-faults, the faults on blocks of their own), the whole top rim
of each rounded with 0.1, 0.2 and 0.25, before the patch and with it:

| Case | Before | With the patch |
|---|---|---|
| w on the rod, lines, 0.1 / 0.2 | no result (the notch flats' walks drag) | valid, 192.0060 / 191.5690 |
| w on the rod, lines, 0.25 | no result | built, not valid (walls beside one notch flat open) |
| w on the rod, curves, 0.1 | built, not valid (kink pieces turned over) | valid, 192.0060 |
| w on the rod, curves, 0.2 / 0.25 | no result (domain error at the kinks) | valid 191.5690 / not valid as above |
| flat w, 0.1 / 0.2 / 0.25 | no result | valid, 182.8590 / 182.4310 / 182.1110 |
| the w's valleys on a block, 0.1 / 0.25 | no result, absurd volumes | valid, 127.8340 / 127.4090 |
| t on the rod | 0.1 valid, 0.2 not valid, 0.25 no result | unchanged |
| flat t | 0.1 valid, 0.2 a segmentation fault caught in the corner, 0.25 no result | unchanged |

The causes: the walks across the w's 0.73 and 0.86 degree concave kinks
turn the ball about the crease's edge with its contact standing still
(on the rod the contact's foot creeps by 1e-3 of the other contact's
speed, whose sense gave the line a wrong transition); the notch flats'
walks started within the classification's tolerance of the arc (on the
rod 6.6e-5 mm of guide, more than the walk's ten guide tolerances) and
never reached it. The wider bounds apply only to a surface narrower than
half the radius: up to one radius they also took a plate's side 2 high
beside a rounding of 3, the walk ran on over its top edge and the
rounding came out one face instead of three
(geometry.suite.fillet_overflow,
test_corner_rounding_beside_a_rounded_top_edge_is_cut_by_the_top; lab
case 2992-corner-beside-a-rounded-top-edge, the same with and without the
patch). Of the lab's shared set (149 cases) only the 2992 cases differ,
and 3638-offset-arc-join-volume, whose edge order varies from run to run
(it differed in one run and not in two runs of the same build). OCCT's
blend and chamfer groups against the chain without the patch (with the
earlier bounds of one radius): 670 the same, 37 failing both ways, 47
skipped, none fixed or broken.

The MitCad test is cli.fillet_wrapped_text_reported (the reported design's
w and both t's rounded with 0.25, saved and recomputed), skipped until the
reporter's archive is stored under `github-995/` of MITCAD_MITCAD_REPORTED;
with this patch it still fails on the w and the t's (the t: patch 3680; the w
at 0.25: patch 3749).

## 3599

[3599-brepoffset-face-of-smooth-edges-loops-made-of-their-images.patch](../opencascade/3599-brepoffset-face-of-smooth-edges-loops-made-of-their-images.patch)

Test: geometry/tests/port/p3599-face-of-smooth-edges-in-the-loops.cpp
(geometry.port.3599), OCCT alone, BRepOffsetAPI_MakeThickSolid's
MakeThickSolidByJoin by -2 (Skin, sharp joins, as MitCad's Shell inside):
the plate 80 x 80 x 20 whose corners are cut so that each cut is rounded
with 10 top and bottom in one torus (the corner's cylinder of 40 less the
torus (40, 10) at z = 10 cut away), its four end faces open: one valid
solid, the same volume with rounded joins, and the body less it the
cavity built by hand (the same plate 16 high from z = 2 with the torus
(40, 8)) to 0.001 mm3; a box 40 x 30 x 20 whose bottom edges are rounded
with 4, its top open: one valid solid, the body less it the box 36 x 26 x
18 from (2, 2, 2) with its bottom edges rounded 2 to 0.001 mm3; and points
in the walls and the hollow. MitCad: geometry.shell_full_round_ends_open
(the reported feature sequence through MitCad's Fillet and Shell, and the
exact plate as a stored body).
In the OCCT lab (case 3599-face-of-smooth-edges-thick): without the patch
neither thick solid is done with sharp joins (the inside of the wall in
three shells open along the top's edges, every shell dropped by the
unwinding); with it the plate's wall is 17661.90 mm3 (the rounded join's)
and the box's 6799.21, both valid. Of the lab's shared set (146 cases, the
slot with 3500 against the chain without it) only this case and 3500's and
3425's fillet cases differ, and 3638-offset-arc-join-volume lists its
edges in another order (rounded joins, which the patch does not reach;
topology and volume the same). OCCT's offset group against the chain
without the slot's patch: nothing fixed or broken (681 the same, 130
failing in both, 1193 skipped); offset/shape_type_a/A1 is the default
integration's change noted at 3576, and offset/compshape/A3 (marked as a
possible failure by OCCT) fails at random in the lab's reference builds
too. (Those runs were of the patch before its guard against offsets of
their own; the guard only leaves more offsets as the chain without the
patch builds them.) With the guard, the lab's closed offsets of
cli.shell_rim_of_no_width's block (40 x 30 x 20, top edges rounded 2; the
top pushed out by 0.5 or 2.5, the roundings in by 2 or 2.5) are the same
as without the patch, and the plate and the box as above.
With its ctest the failure is still to be shown in the port's before/after
run (tools/occt-port-proof.py).

## 3375

[3375-chfi3d-stripe-ending-where-its-two-faces-meet-again.patch](../opencascade/3375-chfi3d-stripe-ending-where-its-two-faces-meet-again.patch)

Test: geometry/tests/port/p3375-fin-side-rounded-tip-to-tip-after-concave-top.cpp
(ctest geometry.port.3375), OCCT alone: a cylinder of radius 25 (z 18.432
to 47.361) whose top edge is rounded with 5, a fin of radius 5.18535 on its
side bulging 0.538 out, its top at 41.432; the top's inner edge rounded
with 2 as MitCad rounds it (StopChainsAtTurns), then the convex edge that
rounding leaves along the fin's side with 1.25 and 1.5: one contour of 5
edges from tip to tip, valid, 0.05344 and 0.07224 mm3 taken away. Without
the patch the contour holds 3 edges and the corner fails at the vertex
near one tip ("Failed to find edge"). In the OCCT lab (case
3375-fin-convex-after-concave): before the patch radius 1, 1.25, 1.5 and 2
give no result; with it 1, 1.25 and 1.5 are valid (0.03673, 0.05344 and
0.07224 mm3 taken away) and 2 is built but not valid (its ends at the tips,
mitcad#3375). Radius 1 is not in the test: in the release build of the
bundle checks (bundle-dev-522 and 525) its end's corner on the nut's
cylinder leaves that face's wire crossing itself (BRepCheck: a
self-intersecting wire, the face unorientable), where the lab's build gives
it valid; that is the usual corner of one face at the end, which the patch
does not change. Of the lab's shared set
(151 cases) only the 3375 case differs, and 3638-offset-arc-join-volume,
whose edge order varies from run to run; without the patch's condition
that both edges have one convexity, 2300-loft-rim and
2390-loft-rim-keep-deflections lost results (a rim split where its faces
come tangent). OCCT's blend and chamfer groups against the chain without
the patch: 670 the same, 37 failing both ways, 47 skipped, none fixed or
broken.

## 3689

[3689-chfi3d-ball-rolls-on-a-cliff-before-tangent-faces-beyond.patch](../opencascade/3689-chfi3d-ball-rolls-on-a-cliff-before-tangent-faces-beyond.patch)

Test: geometry/tests/port/p3689-ball-rolls-on-a-cliff.cpp (ctest
geometry.port.3689), OCCT alone: a knob revolved about z (a tube, a
flange chamfered 2.5 at its foot and 3 at its top rim, its side rounded
with 10 into the top chamfer and with 1 into the foot chamfer, a
counterbore of radius 4 leaving a top ring 0.5 wide); the counterbore's
rim rounded with 1: valid, one solid, the faces the body had (the ring
replaced by the rounding), no plane left at the top, both chamfers' cones
kept, the volume taken away that of the ball rolling on the ring's outer
edge (3.2757274, revolved section integrated) within 1e-2 relative.
In the OCCT lab (case 3689-rim-rolls-on-sharp-far-edge, the same knob in
DRAW): without the patch the rounding is valid but takes away 41.75 with 9
faces (the ring, the chamfer's strip and part of the rounding of 10), with
it 3.28 with 10 faces (the body before it 1437.53; the stored design's
state before the item 1437.528, after it 3.2757 less). Of the lab's shared
set (152 cases) only that case differs, and 3638-offset-arc-join-volume,
whose edge order varies from run to run (two runs of the same build gave
both orders). OCCT's groups against the chain without the patch: blend 431
the same, 15 failing both ways, 29 skipped; chamfer 239 the same, 22
failing both ways, 18 skipped; none fixed, broken or changed.

The MitCad test is the design's line in f3d.corpus_designs
(`tools/cli/f3d-designs/b73d0e72.txt`, content id b73d0e72 under
MITCAD_F3D_BACKUP): its 19 items parametric, its inputs read, its body the
stored one within 1e-4 (+0.0053 %); before the patch item 10 fell back
(41.75 mm³ taken away against the file's 3.2757).

mitcad#3990 extended the patch (a cliff kept across concave edges, and the
side rolling on the cliff where the ball past it touches no face). Its test
is the second function of the same port test,
`test_flange_rim_rolls_on_the_side_edge`: a post revolved about z (a
flange 1 thick of radius 6.95, the post of radius 5.95 widening to 7.5
1.1 above it, the post's foot chamfered 1 so that the flange keeps no top);
the flange's bottom rim rounded with 2: valid, one solid, the faces the
body had (7), the flange's side gone, the post's wall and the cone kept,
the volume taken away that of the ball rolling on the side's top edge
(20.70215, revolved section integrated) within 1e-3 relative. In the OCCT
lab (case 3990-flange-rim-rolls-on-chamfer-edge): without the patch's
extension 89.949 taken away with 6 faces (the side and the cone gone), with
it 20.7020 with 7 (the stored design's state before the item 935.193, after
it 20.7021 less). Of the lab's shared set (207 cases) only that case, 3689's
and 3638-offset-arc-join-volume (its edge order varies, above) differ from
the chain without the patch. OCCT's groups against the chain without the
patch: blend 431 the same, 15 failing both ways, 29 skipped; chamfer 239
the same, 22 failing both ways, 18 skipped; none fixed, broken or changed.
The design's line in f3d.corpus_designs (content id 52b938d4 under
MITCAD_F3D_BACKUP): its 26 built items parametric (an occurrence and a
fastener skipped), its inputs read, its bodies the stored ones within 1e-4;
before, item 17 fell back (32.33 mm³ taken away by a ring, the file's
20.7021).

The bundle check of that extension failed four tests; OCCT lab, dev's
chain with the extension: geometry.suite.fillet_overflow's boss on a ring
(6.73 filled against 21.13), geometry.suite.fillet_corners' and
geometry.port.0430's two strips with a sliver of 0.003 (7.386 taken away
against 2.914), and geometry.suite.fillet_results' seam-vertex disc
(20.702 against 89.95). The first three came from the cliff kept across
a concave edge feeding the rule for a ball touching a face further on;
the patch takes the touching ball there now (`cliffTurned`), and the lab
gives 21.13, 2.914 (both slivers) and the one-strip windows as on dev,
the flange 20.7020. The fourth is the flange's own geometry: its test
(patch 0152's) now expects the stored design's result, 20.7021 taken away
and the faces the body had.

## 3680

[3680-chfi3d-two-corner-of-ends-on-walls-either-side-of-a-short-piece.patch](../opencascade/3680-chfi3d-two-corner-of-ends-on-walls-either-side-of-a-short-piece.patch)

The t's foot corner of mitcad#2992's wrapped lettering (MitCad Cloud
report #1324 at text height 20, GitHub #995 at 15): the roundings of the
hook and of the foot meet at a convex corner of 73 degrees, set back 1.38
radii along both edges, past the hook's last curve piece (0.29 long on the
cap at height 20, 0.22 at 15). The patch's header gives the two forms of
the corner and their causes.

Test: geometry/tests/port/p3680-two-corner-across-a-short-pieces-joint.cpp
(ctest geometry.port.3680), OCCT alone: the t built as MitCad's wrapped
emboss builds it (its outline on the rod of radius 50 and on the cylinder
of radius 55, the walls ruled between them), its top cap's rim rounded as
MitCad rounds an end face; at height 20 with 0.23 (cut on the last piece
alone), 0.24 and 0.25, at height 15 with 0.1, 0.2 and 0.25 (the foot's
rounding starting by rolling on the hook's edges): each one valid solid,
the volume taken away over r² within 0.5 % (height 20) and 1 % (height 15)
of the smallest radius's (the rim's length times (1 - π/4) r², the corners
adding less).

In the OCCT lab (case 3680-wrapped-t-foot-corner; the cases 2992-* carry
the same t and the flat one), the rounded rim's volume and validity:

| Case | Without the patch | With it |
|---|---|---|
| height 20, 0.23 | 163.7040, valid | the same |
| height 20, 0.24 | no result (the stripes' edges intersect) | 163.6610, valid |
| height 20, 0.25 | 165.9590, not valid | 163.6160, valid |
| height 20, 0.3 | no result | 163.3660, valid |
| height 15, 0.1 | 92.2870, valid | the same |
| height 15, 0.2 | 93.4138, not valid (more than the letter, 92.3558) | 92.0817, valid |
| height 15, 0.22 / 0.25 / 0.3 | no result ("Failed to get p-curve of edge") | 92.0245 / 91.9285 / 91.7417, valid |
| flat t (height 15), 0.2 | a segmentation fault caught in the corner | 87.6949, valid |
| flat t, 0.25 | no result | 87.5482, valid |
| 2992-rim-faults' foot block, 0.2 / 0.25 | 9.0659 / 9.0377, not valid | 9.1502 / 9.1241, valid |

The volume taken away over r² (height 20: 9.149, 9.149, 9.152, 9.133 at
0.23, 0.24, 0.25, 0.3; height 15: 6.88, 6.85, 6.85, 6.84, 6.82 at 0.1, 0.2,
0.22, 0.25, 0.3) stays as the rim's rounding gives it, with no corner left
over or filled twice. From 0.35 at height 20 the corner still fails, as
without the patch (another form of the corner, not taken up here).

Of the lab's shared set (157 cases) only the 2992 cases and
3680-wrapped-t-foot-corner differ (as above), and 3638-offset-arc-join-volume,
whose edge order varies from run to run (no fillet in it; run again on the
patched build it gave the reference's values), and
3459-drafted-free-form-rims, whose reference log was cut short (its lines
missing on the reference only). OCCT's blend and chamfer groups against
the chain without the patch: 670 the same, 37 failing both ways, 47
skipped, none fixed, broken or changed.

The MitCad test is cli.fillet_wrapped_text_reported: report #1324's
design (its one design under `cloud-1324/` of MITCAD_MITCAD_REPORTED), each
t's end face rounded with 0.25, saved and recomputed, beside GitHub #995's
w and t's (its archive under `github-995/`). Both are skipped until the
designs are stored there; the w of GitHub #995's design at 0.25 is still
not valid (patch 2992's header; patch 3749 builds it).

## 3484

[3484-chfi3d-bevel-corner-beside-a-torus-seam.patch](../opencascade/3484-chfi3d-bevel-corner-beside-a-torus-seam.patch)

Test: geometry/tests/port/p3484-rim-and-notch-wall-beside-a-torus-seam.cpp
(ctest geometry.port.3484), OCCT alone: the upper half of a torus of 30
and 8 with a notch of 0.95, 4 high, on its outer rim, its near side 1e-5
over the torus' seam or 2e-5 clear of it; the outer rim and the notch
wall's edge on the torus beside the seam rounded 0.8, and with the inner
rim too: one valid solid each, the volume taken away within 2e-4 of the
same body with the notch turned 0.3 rad away. In the OCCT lab (case
3484-rim-and-notch-wall-rounded-beside-a-torus-seam), without the patch
each of the four is invalid (38.5348 and 38.5346 taken; with both rims an
inside-out solid, -15389.7: the corner at the notch's vertex filled); with
it 38.5176, 61.1716, 38.5174 and 61.1714 (away 38.5159 and 61.1699). Of
the lab's shared set (156 cases) only that case and
3304-seam-items-left-after-the-rim-fix (its torus row with the wall's edge
now valid, 61.1716) differ, besides 3638-offset-arc-join-volume, whose
edge order varies from run to run, and 3459-drafted-free-form-rims, whose
cached reference log was cut short (its results in the slot all valid).
OCCT's blend and chamfer groups against the chain without the patch: 670
the same, 37 failing both ways, 47 skipped; none fixed, broken or changed.

## 3306

[3306-chfi3d-chamfer-across-tangent-edges-on-through-a-seam-vertex.patch](../opencascade/3306-chfi3d-chamfer-across-tangent-edges-on-through-a-seam-vertex.patch)

Test: geometry/tests/port/p3306-chamfer-across-tangent-edges-through-a-seam-vertex.cpp
(ctest geometry.port.3306), OCCT alone: a cylinder of radius 60, 100 high,
its top's rim rounded 6, a square notch 14 wide reaching 4 into the top
centred on the rim at +Y; the edge between the top and the rounding
(tangent all along) chamfered 2 across the top and 1 down the rounding
(SetTangentEdges), the cylinder's seam at +X, at -Y and under the notch:
each one valid solid taking away the bevel's section revolved outside the
notch's slab (31.4997 mm3, by strips) within 2e-3. Without the patch the
first two (the rim two edges meeting at the seam's vertex) fail: a corner
at that vertex (PerformMoreThreeCorner, "an edge met twice"); the third
(one edge) built before.
In the OCCT lab (case 3306-rim-chain-chamfer-through-the-seam-vertex, the
same bodies in DRAW): with the patch 31.5211, 31.5190 and 31.5153 taken
away (relative 6.8e-4, 6.1e-4 and 5.0e-4 against the exact volume);
without it the first two fail. Of the lab's shared set (154 cases) only
that case differs, and 3638-offset-arc-join-volume, whose edge order
varies from run to run, and 3459-drafted-free-form-rims, whose reference
run was stopped part way (its log without its last results; roundings
only, which the patch does not touch: myTangentEdges is set for chamfers
alone). OCCT's blend and chamfer groups against the chain without the
patch: 670 the same, 37 failing both ways, 47 skipped, none fixed, broken
or changed.

The stress corpus' items this was found with (S2940, S3424, S8782,
S9245 on a fitted outline, S4926 on a cylinder: the top's loop round a
notch after the rim's rounding, chamfered) need more than this patch: the
notch's short sides between the rim's bevel and the back's (shorter than
the bevel is wide, ending at the rounding's tangent edge) still fail in
OCCT alone (mitcad#3306).

## 3749

[3749-chfi3d-walk-past-a-spline-face-again-on-its-tangent-run-on.patch](../opencascade/3749-chfi3d-walk-past-a-spline-face-again-on-its-tangent-run-on.patch)

The wrapped w at 0.25 of GitHub #995's design, left open by patch 2992
(mitcad#3749): the bundled font's w raised 5 on a rod at text height 15,
its top rim rounded whole. Each lower notch ends in a flat 0.044 long
between walls meeting it at concave corners of 76 degrees; the rounding
along the next wall is prolonged past its vertex, to be cut by the flat's
rounding. That walk ran a span past the wall's B-spline surface (the bound
patch 2992 gives it), where the quadratic piece's polynomial has curled
back (0.25 off its tangent), and its contact on the cap ended 0.237 below
the flat at every radius: from 0.24 short of the flat rounding's contact
(the radius below the flat), so the two roundings did not cross, the
corner was filled, and the walls beside the right-hand flat came out open.
The patch's header gives the change and where it applies (ends OnSame
only).

Test: geometry/tests/port/p3749-walk-on-a-spline-face-run-on-along-its-tangents.cpp
(ctest geometry.port.3749), OCCT alone: the w built as MitCad's wrapped
emboss builds it (its outline on the rod of radius 50 and on the cylinder
of radius 55, the walls ruled between them), its top cap's rim rounded as
MitCad rounds an end face, with 0.22, 0.24, 0.25 and 0.3: each one valid
solid, the volume taken away over r² within 0.5 % of 0.22's (the rim's
length times (1 - π/4) r², the corners adding little).

In the OCCT lab (the same w as the cases 2992-wrapped-letter-lines and
2992-wrapped-letter-rims), the rounded rim's volume, validity and faces:

| Radius | Without the patch | With it |
|---|---|---|
| 0.22 | 191.4460, valid, 84 faces | the same |
| 0.24 | 191.5090, not valid (walls open), 85 faces | 191.3120, valid, 84 faces |
| 0.25 | 191.4370, not valid (walls open), 85 faces | 191.2410, valid, 84 faces |
| 0.3 | -10882000, not valid, 85 faces | 190.8400, valid, 84 faces |

The volume taken away over r² is 14.58 at each radius (the body
192.1520). The t at height 20 (case 3680-wrapped-t-foot-corner's) is
unchanged: valid to 0.32 (163.2530); from 0.35 its foot corner still
fails ("Failed to get p-curve of edge"), as without this patch
(mitcad#3749).

A first version walked every face on a B-spline or Bezier surface on the
run-on surface: eight more cases of the shared set changed their volumes
by up to 3e-6, and 3527-rounded-twisted-loft-offset ran out of time (the
loft's side roundings, which run 4 mm past the loft's domain at its end
faces and are cut there, came out a little different, and the offset
inside the rounded body no longer ended). A second walked again wherever
a contact ran past its surface's domain, which still left the loft case
running out of time; the patch walks again only at ends OnSame. Of the
lab's shared set (168 cases) only the two 2992 cases differ (the w at
0.25 now valid, 191.2410), and 3638-offset-arc-join-volume, whose edge
order varies from run to run (no fillet in it). The lab case of this
patch, 3749-wrapped-w-notch-flat, rounds the same w with 0.22, 0.24, 0.25
and 0.3 (the values above). OCCT's blend and chamfer groups against the
chain without the patch: 670 the same, 37 failing both ways, 47 skipped;
none fixed, broken or changed.

The t at height 20 from 0.35 (mitcad#3749's last item, not changed by this
patch): at the foot corner the two roundings' contacts on the cap cross
(so PerformTwoCornerAcrossJoint of patch 3680 is not tried), but in
PerformTwoCornerbyInter one of the two roundings' ends on its wall is not
on the pivot edge (the walls' common edge at the corner): the corner falls
to PerformMoreThreeCorner, where the foot rounding's piece at the vertex
has no contact curve on the face it shares with the hook's rounding
(Calcul_C2dOnFace gives none) and the corner fails ("Failed to get
p-curve of edge"). Building it needs a two-corner for contacts that cross
on the cap with one end off the pivot, as 3680 continues the foot
rounding's regular piece to the pivot where its start rolls on the hook's
edges. (Traced further in [3814](#3814): the corner does reach patch 3680's
corner across the joint, whose foot rounding, continued by its surface's
extension, passes the hook rounding's end on the pivot 1.03e-3 away, over
ten tolerances; and the t's right-angled corners at 0.35 were not valid
either. Port patch 3814 builds both.)

The MitCad test is cli.fillet_wrapped_text_reported (GitHub #995's w and
t's and report #1324's t's, each rounded with 0.25, saved and recomputed),
which runs once the reported designs are stored under `github-995/` and
`cloud-1324/` of MITCAD_MITCAD_REPORTED.

## 3561

[3561-font-fallback-face-of-every-unicode-subset.patch](../opencascade/3561-font-fallback-face-of-every-unicode-subset.patch)

Test: geometry/tests/port/p3561-font-fallback-face-of-every-unicode-subset.cpp
(ctest geometry.port.3561), test_arabic_fallback_face_inside_the_array,
OCCT alone: the subsets of a Latin letter, a Hangul syllable, a CJK
ideograph and U+0628 ARABIC LETTER BEH each inside Font_FTFont's array of
fallback faces, the array one entry per subset (four); the bundled font
(Droid Sans, without Arabic letters) loaded from memory and asked for the
Arabic letter with the fallback faces on: its own face unchanged, the
Arabic entry a fallback face of its own, the letter taken from it where it
has the letter (Windows) and from the font's own face where the system has
no Arabic fallback font (Linux), the other subsets' entries untouched, the
Latin letter after it from the font's own face. Without the patch the index
check fails (the Arabic subset's index is the array's length, three) and
the test stops before the lookup that read past the array. The
before/after proof (`tools/occt-port-proof.py 3561`) is still to run.
In the OCCT lab (case 3561-arabic-letter-in-a-latin-font: text2brep of
U+0628 and an O in Liberation Sans, and of the O alone): on Linux, which
has no Arabic fallback alias, the same with and without the patch (built,
2 and 1 faces, areas 25.6034 and 16.9711; without it the read past the
array happened not to crash there). Of the lab's shared set (164 cases)
none differs because of the patch: 3638-offset-arc-join-volume's edge
order varies from run to run, and 3459-drafted-free-form-rims's reference
result was an interrupted earlier run (three results, no end), the slot's
the same as three other references' full results.
MitCad: geometry.text_bundled_missing_letter (Windows: the bundled font's
Arabic letter with the outlines and advance of the same text in Times New
Roman, not the bundled font's missing glyph; before the patch, without
mitcad#3514's workaround, the outlines crashed in FT_Get_Char_Index).

## 3757

[3757-brepblend-step-leaving-a-face-over-a-cut-out.patch](../opencascade/3757-brepblend-step-leaving-a-face-over-a-cut-out.patch)

Test: geometry/tests/port/p3757-thin-torus-rim-beside-a-notch.cpp
(ctest geometry.port.3757), OCCT alone: the upper half of a torus of 500
and 0.5 with a notch of 0.06, 1 high, on its outer rim, its near side 0.4
from the torus' seam; the outer rim rounded 0.05, alone, with the notch's
edge on the flat face, and with the inner rim too: one valid solid each,
the volume taken away within 2e-4 of the same body with the notch turned
0.3 rad away. In the OCCT lab (case 3757-thin-torus-rim-beside-a-notch),
without the patch the rim alone fails at both of the notch's vertices and
the other two are invalid solids (1.9962 and 3.98797 taken); with it they
are valid (1.99556, 1.99566, 3.98743). The rows with the notch 1e-5 and
2e-5 clear of the seam fail with and without the patch (traced in
[fillet-thin-torus-rim-beside-a-notch-3757.md](fillet-thin-torus-rim-beside-a-notch-3757.md#not-solved)).
Of the lab's shared set (166 cases) one more row changes: the chamfered
thin torus S2546 of case 3470-cone-torus-and-plate-rims-chamfered-beside-the-seam
fails without the patch and is valid with it (1217.02002, near the notch
0.05690337841 against the exact 0.05690337403); 3638-offset-arc-join-volume's
edge order varies from run to run. MitCad: cli.chamfer_thin_torus_rims_and_notch_beside_the_seam
(S2546's commands: ok, the lab's volume within 1e-5).
The before/after proof (`tools/occt-port-proof.py 3757`) is still to run.

## 3708

[3708-chfi3d-plate-rounded-top-then-bottom-at-half-its-thickness-past-corners-of-that-radius.patch](../opencascade/3708-chfi3d-plate-rounded-top-then-bottom-at-half-its-thickness-past-corners-of-that-radius.patch)

Test: geometry/tests/port/p3708-plate-rounded-top-then-bottom.cpp (ctest
geometry.port.3708), OCCT alone: a 60 degree wedge of radius 120 whose
corners are rounded with 10, 20 thick; the same at 0.7; a box 150 x 90 x
20 whose upright edges are rounded with 10: each one's top outline rounded
with half the thickness, then the bottom outline of that result: one valid
closed solid, no side face left, the volume the full round's within 1e-6
relative (134345.840740, 46080.623374, 249020.643277), as with both
outlines in one fillet. In the OCCT lab (case
3708-plate-rounded-top-then-bottom): without the patch the second rounding
fails on all three ("Path failed", status 2), with it the volumes above.
Of the lab's shared set (162 cases, the chain up to 3306) only that case
differs, and 3638-offset-arc-join-volume, an offset with no rounding
whose edge order (and once its volume, 0.0709518 against 0.0709646) varies
from run to run on the same build (two runs with the patch gave both
orders and 0.0709646). OCCT's groups against
the chain without the patch: blend 431 the same, 15 failing both ways, 29
skipped; chamfer 239 the same, 22 failing both ways, 18 skipped; none
fixed, broken or changed. Lab case 3708-reported-fillet1-unchanged: a
reported design's whole Fillet1 (the body of the geometry case
fillet-wall-run-on, 62 edges in one build in both orders, and five splits
into two passes) gives the same results with and without the patch, in
the same time (about 7 s for one build); the patch's code is not reached
there.

The MitCad test is geometry/tests/test_fillet_wedge_full_round.cpp (ctest
geometry.fillet_wedge_full_round): the wedge at both sizes, its top face
rounded, then its bottom face, and both in one fillet, at the exact
radius with no note or information, the flat faces' areas the core's.

## 3755

[3755-draft-closed-rim-whole-turn-and-seam-within-its-tolerance.patch](../opencascade/3755-draft-closed-rim-whole-turn-and-seam-within-its-tolerance.patch)

Test: geometry/tests/port/p3755-draft-closed-rim-and-seam-within-tolerance.cpp
(ctest geometry.port.3755), OCCT alone: the stress body (a closed fitted
spline through eight points, clamped as a sketch keeps it, extruded 1000;
its top rim rounded with 64; a hole of radius 75, 500 deep, centred
1124.99999 out on x, cut with the fuzzy value 1e-3 and merged), the
rounding and then the hole taken away with BRepAlgoAPI_Defeaturing and the
rims' pieces joined (ShapeUpgrade_UnifySameDomain on edges, the seam's two
vertices kept), the side drafted 3 degrees about z = 0: valid, one solid,
the volume of the prism drafted alike (within 1e-5); the pieces not joined:
valid, that volume within 1e-4; the joined body with its seam edge's
tolerance set to 3e-5 (the seam line 4.75e-5 off the closing point at
z = 0, beyond 3e-5 + 1e-5, the bound just outside): the seam projected;
not valid before patch 4499, and since 4499 (which moves the projection by
the side's period) valid with the drafted prism's volume (within 1e-3);
without the patch valid with no volume.
The second geometry, the hole centred 1125.00001 out (its wall 1e-5
outside the closing point): joined, drafted valid with the drafted
prism's volume. Without the patch the joined body drafts valid with no
volume (its rims 5e-5 long), and with only the first change invalid (the
seam's one p-curve), as the pieces do. The before/after proof
(`tools/occt-port-proof.py 3755`) is still to run. In the OCCT lab (case
3755-draft-closed-edge-and-leaning-seam, the same bodies in DRAW): without
the patch the joined body drafts valid with volume 6.7e-15, the pieces and
the second geometry invalid; with it all valid (2.86299e9, the pieces
2.86288e9), and the drafted joined body with the hole's region cut again
and its rim rounded again with 64 one valid solid. Of the lab's shared set
(165 cases) only 3638-offset-arc-join-volume differs besides, whose edge
order varies from run to run. OCCT's draft group (113 cases) is the same
with and without the patch (96 alike, 11 failing both ways, 6 skipped).
MitCad: geometry.draft_hole_on_seam (the stress body through MitCad's own
extrude, fillet, cut and draft: one valid solid, the hole and the rounding
kept).

## 3638

[3638-bop-section-line-beside-a-seam-within-tolerance.patch](../opencascade/3638-bop-section-line-beside-a-seam-within-tolerance.patch)

Test: geometry/tests/port/p3638-section-line-beside-a-seam-within-tolerance.cpp
(ctest geometry.port.3638), OCCT alone, every boolean non-destructive as
MitCad runs it: the plate of 3382's test (1 mm thick from the closed
cubic outline 2100 mm around over [0, 1], closing at (500, 0)) and the
notch 0.48 mm across and 0.5 deep centred on the outline beside the
closing point, placed so that the closing point lies 1e-6 mm outside it:
a valid cut of one solid removing 0.0450919 mm3 within 1e-6 of what the
notch 1e-5 mm off removes, measured in a box about the closing point, and
the notch's common part with the plate the same
(test_notch_with_the_closing_point_just_outside); the same for the
notch's places 4e-6, 3e-6, 2e-6, 1.5e-6, 7e-7, 5e-7, 2e-7 and 0 mm outside
and 1e-6, 3e-6 and 1e-5 mm inside the closing point
(test_notch_places_about_the_closing_point).
MitCad's own: geometry/tests/test_invalid_boolean_words.cpp (ctest
geometry.invalid_boolean_words, test_notch_past_the_closing_point), MitCad's
Cut of the notch 1e-6 mm past the closing point, refused in words since
mitcad#3620, built now and removing what the notch 1e-5 mm off removes.

In the OCCT lab (lab case 3638-notch-places-cut-non-destructively: a fresh
plate per place, cut and common non-destructively), the chain without the
patch: 4e-6, 2e-6 and 1.5e-6 mm outside invalid (the right volume),
1e-6 and 7e-7 mm outside invalid removing 0.0871419 mm3 (the common part
0.0811450), 5e-7 mm outside valid with the whole notch taken out
(0.0904779, nine faces), 1e-6 mm inside no solid; 1e-5, 2e-7 and 0 mm
outside and the stress corpus's 1.4e-6, 3e-6 and 1e-5 mm inside right.
With the patch every place, 3e-6 mm outside too, is a valid cut of one
solid and five faces removing 0.0450919 mm3, its common part 0.0450919.
Each of the patch's five steps switched off alone (lab switches, not in
the patch; measured with the first, wider versions of steps 1 and 2):
without the walk's border, 1e-6 and 7e-7 mm outside invalid (0.0871419)
and 1e-6 mm inside no solid; without the seam's distance, 5e-7 to 4e-6 mm
outside invalid (the section a second edge beside the seam); without the
seam split's 3D test, 1.5e-6 to 4e-6 mm outside no solid (the side
face's main piece lost) and 1.4e-6 and 3e-6 mm inside the common part
the whole notch (0.0904779); without the check in MakeBlocks, 5e-7 mm
outside the whole notch taken out. The fifth, the distances cleared with
the data structure, matters to a pave filler run again: in DRAW
(bfillds reused) the 1e-6 place after the 1e-5 one took the earlier
run's distance and was invalid, alone it was right. With the narrowed
steps 1 and 2 every place is right again (the same 0.0450919 mm3).

Steps 1 and 2 were narrowed after bundle-dev-570, whose
cli.wavy_fillet_reported failed with the patch and dev's fillet patches
3680, 3484 and 3306 together (each alone passed: the patch in
bundle-dev-562 and 566, the fillet patches in 567 and 569): the reported
wave band's Fillet1 (radius 8.7) fell back, its first definition failing
at a three-edge corner inside OCCT's fillet ("Geom_BSplineSurface: Weights
values too small") and its second cut short at the item's time. The
first versions took the walk's finer border on every bound (OCCT's
fillets intersect their blend surfaces through this walk) and recorded
the distance of every analytic shortcut of the edge/face intersector
(MitCad's fillet strategies run booleans). OCCT's plain fillet of the
.f3d's stored body at 8.7 (single edges, the failing corner's three
edges, larger sets) gives the same result with and without the walk
step, so the failing combination was not reproduced in DRAW; the
narrowing takes both steps back to what the ticket's case needs (the
walk on a closed direction's bound, the distance of a seam). The bundle
check decides.

Of the lab's shared set (164 cases on the chain with dev's fillet
patches, this patch's three among them) five differ from the chain
without the patch: 3638-notch-places-cut-non-destructively and
3638-notch-with-the-closing-point-just-outside (the places above valid
and right, the latter cutting in sequence and destructively);
3382-hole-and-notch-along-a-seam-within-tolerance, whose notch on the
rebuilt plate with the closing point 1e-6 mm outside it is valid now
(0.0450919 mm3; invalid with 0.0811450 before); 3037-notch-on-torus-seam,
still valid with its three faces, whose common part integrates (at the
case's default precision) to 8.31864e-4 mm3 instead of 8.31866e-4 (its
section runs along the torus's seam, where the walk's border is now the
torus's resolution, 2e-10 in u, instead of 1e-9; integrated to 1e-10 the
common part is 8.3186382e-4, and a numerical integration of the exact
common volume gives 8.318636e-4, the change goes towards it); and
3638-offset-arc-join-volume (OCCT's offset/shape_type_a/A1: the same
shape, valid, 10 faces, 15 edges, 9 vertices, the same precise volume
0.07095860 and area 1.36335, its edges in another order, which the
volume at vprops' default precision follows: 0.0709518 or 0.0709646 from
run to run). A first version of the MakeBlocks check,
refusing every existing edge a section ends on away from its vertices,
split the dish of 2666-capped-rim-to-the-pole into six faces and moved a
volume of fillet-slot-mouths by 0.0056 mm3; a second one, refusing every
edge running on off the faces, broke OCCT's boolean/volumemaker B1, B2,
G7, G8 and H1 (their results failing bopcheck: sections ending 1e-5 mm or
so inside an edge of a sphere or a plane, which OCCT takes whole and
fuses the section's end vertex into); the check as patched (only an edge
the edge/face step found within the section's tolerance of the other
face) leaves all of them as they were.
OCCT's boolean, blend, chamfer and offset groups against the chain
without the patch (6853 cases, on the chain with dev's fillet patches):
4657 the same, 169 failing both ways, 2026 skipped, none fixed or
broken; offset/shape_type_a/A1 stays OK, its checkprops volume (vprops
to 1e-4) 0.0709518 instead of 0.0709586 (OCCT's 0.0709583): the result
is the same (case 3638-offset-arc-join-volume above), its edges in
another order, which the integration to 1e-4 follows. MitCad's join
test's premise (a nut fused into a threaded carriage of a reported
design, which OCCT cannot fuse) gave no solid with the earlier version
of the patch, as without it.
Before publishing (the branch merged with dev, port patch 3561 in its
chain too): the lab's shared set, 166 cases, the same five differ as
above and nothing else; OCCT's blend and chamfer groups against the
chain without the patch (755 cases): 670 the same, 37 failing both ways,
47 skipped, none fixed, broken or changed.

## 3788

[3788-chfi3d-rim-stripe-ending-at-a-torus-seam-beside-a-notch.patch](../opencascade/3788-chfi3d-rim-stripe-ending-at-a-torus-seam-beside-a-notch.patch)

Test: geometry/tests/port/p3788-torus-rim-rounded-beside-a-notch-at-the-seam.cpp
(ctest geometry.port.3788), OCCT alone: the upper half of a torus of 500
and 0.5 with a notch of 0.06, 1 high, on its outer rim, its near side
1e-5 and 2e-5 clear of the torus' seam (the notch's near vertex merged with
the seam's); the outer rim rounded 0.05, alone, with the notch's edge on
the flat face, and with the inner rim too; and the upper half of a torus
of 1.8 and 0.6 with a notch of 0.07 1e-5 over the seam, both rims and the
notch's edge rounded 0.06: one valid solid each, the volume taken away
within 2e-4 of the same body with the notch turned 0.3 rad away. In the
OCCT lab (case 3788-thin-and-small-torus-rim-beside-the-seam), without the
patch the thin tori fail ("an edge met twice") and the small torus over
the seam fails alone and is an invalid solid with the notch's edge
(5.41693) and with both rims (-0.782789 taken); with it all are valid
(the thin tori 1.99557, 1.99566, 3.98744, with the notch 0.4 from the seam
1.99556, 1.99566, 3.98743; the small torus 0.0135746, 0.0137266, 0.0206999,
0.0206997 with the notch away). The small torus rounded 0.084 with the
notch 1e-4 clear fails without the patch and is valid with it, taking
0.0437211 as with the notch 1e-2 clear before and after the patch, 2.7e-4
more than the reference (the rims rounded first, the notch cut afterwards:
0.0434492, which the notch 0.2 or more from the seam takes); traced in
[fillet-torus-rim-beside-a-notch-at-the-seam-3788.md](fillet-torus-rim-beside-a-notch-at-the-seam-3788.md#not-solved-the-small-torus-rounded-0084-beside-the-seam),
not solved. Of the lab's shared set (174 cases) the rows of
3304-seam-items-left-after-the-rim-fix (the small torus over the seam
valid, 0.0207; 1e-4 clear valid, 0.0437211; the thin torus clear valid,
3.98745) and 3757-thin-torus-rim-beside-a-notch (its rows 1e-5 and 2e-5
clear valid, as above) change; 3638-offset-arc-join-volume's edge order
varies from run to run. OCCT's blend and chamfer groups: no difference
(754 cases). MitCad: cli.fillet_thin_torus_rims_and_notch_beside_the_seam
(S7982's commands: ok, the lab's volume 1229.71438) and
cli.fillet_small_torus_rims_and_notch_over_the_seam (S3652's commands:
ok, the lab's volume 6.3707592).
The before/after proof (`tools/occt-port-proof.py 3788`) is still to run.

## 3814

[3814-chfi3d-corner-ends-on-the-pivot-a-little-apart-met-at-one-point.patch](../opencascade/3814-chfi3d-corner-ends-on-the-pivot-a-little-apart-met-at-one-point.patch)

Test: geometry/tests/port/p3814-corner-ends-on-the-pivot-a-little-apart.cpp
(ctest geometry.port.3814), OCCT alone: the bundled font's t raised 5 on a
rod of radius 50 at text height 20 (as in geometry.port.3680), the top
cap's whole rim rounded with 0.3, 0.35, 0.4 and 0.45: one valid solid
each, the volume taken away over r^2 within 1e-2 of 0.3's. (The two edges
of the stem's top right corner alone with 0.35, checked in the test's
first form, are not valid with or without the patch on the chain with 3782
and 3798 in this test's placement: that rounding's other end, stopped
at the concave vertex where the stem meets the bar, gets a vertex of
tolerance 7.2e-5 that does not cover its end section's edge
(BRepCheck_InvalidPointOnCurve); with the t turned 0.006 rad about the
axis, as the lab case has it, valid. Not traced further.)

The cause. A ball touching the cap (radius R = 55 about the rod's axis)
and a wall across the axis touches the wall at R - r from the axis; a ball
touching the cap and a wall along the axis at sqrt((R - r)^2 - r^2). At a
corner between two such walls the two roundings' contacts on the walls
reach the pivot (the walls' common edge) about r^2 / 2(R - r) apart: 0.82e-3
at 0.3, 1.12e-3 at 0.35, 1.47e-3 at 0.4, 1.86e-3 at 0.45. Up to ten
tolerances (1e-3 at the default 1e-4) the corners took them for one point.
- The t's three right-angled convex corners (the stem's top, the bar's
  right end top and bottom), mitre corners (both stripes' ends AllSame),
  went to PerformTwoCornerbyInter's corner of a big and a small blend,
  which cuts the small by the big's blend and adds an edge as short as the
  gap on the face at the end: at 0.35 the corners' faces came out
  unorientable (BRepCheck_UnorientableShape, three faces with wires of bad
  orientation), the body not valid; the two edges of the stem's top right
  corner alone the same (valid at 0.3, not at 0.35). At 0.4 and 0.45 that
  route happened to give valid corners.
- The foot corner (73 degrees after the hook's last piece, 0.29 long on the
  cap) is patch 3680's corner across the joint: the foot's rounding starts
  by rolling on the hook's edges, and its regular piece is continued to the
  pivot by its surface's extension, taken where the extension's contact
  passes the hook rounding's end on the pivot within ten tolerances. That
  contact crosses the pivot (within 5e-6) 1.03e-3 from that end at 0.35
  (1.34e-3 at 0.4, 1.70e-3 at 0.45, 2.10e-3 at 0.5): the corner across the
  joint returned without a change, and PerformTwoCorner, after dropping the
  hook's last piece and the rolling piece, fell to PerformMoreThreeCorner
  (the foot rounding's regular piece starts where the rolling piece ended,
  on no edge), which failed ("Failed to get p-curve of edge"). That is
  mitcad#3749's "one rounding's end on its wall is off the walls' common
  edge".

The patch meets both at one point of the pivot whose tolerance covers the
gap, where the gap is within a hundred tolerances (0.01 at the default):
the mitre corner where the blends' intersection from their contacts'
crossing on the common face to their contacts' closest points on the pivot
is found (as within ten tolerances, the gap added to the point's tolerance
and both ends to its box), the corner across the joint where the extension's
contact crosses the pivot within ten tolerances and that crossing lies
within a hundred tolerances of the hook rounding's end (the point's
tolerance covering the gap, as it covered the projection's distance).
Corners whose stripes end OnSame (whose kneecap is built where the
intersection fails) are unchanged.

In the OCCT lab (case 3814-wrapped-t20-foot-corner-from-035: the t of
3680-wrapped-t-foot-corner at height 20, its top rim rounded with 0.3 to
0.5): without the patch 0.3 valid (163.3660), 0.35, 0.4 and 0.45 fail;
with it 0.35, 0.4 and 0.45 valid (163.0730, 162.7340, 162.3510, the volume
taken over r^2 within 0.6 % of 0.3's). 0.5 fails with and without the patch,
elsewhere: the walk of the rounding along the foot's lower end, continued
backwards past the foot's lower vertex for its corner there, drags at its
start (ComputeData: "the walk drags", the stripe not computed); not
traced further. Of the lab's shared set (176 cases) three more differ:
3304-seam-items-left-after-the-rim-fix and
3788-thin-and-small-torus-rim-beside-the-seam, whose small torus (1.8 and
0.6) has a notch of 0.07 rounded 0.06 over its seam: the notch's mitre
corners have their ends on the pivot 5.6e-3 and 6.7e-3 apart and now meet
at one point (valid with and without the patch; the volumes taken change by
at most 3e-7, 0.0207 to 0.0206997, 0.0206997 to 0.0206999, 0.0137266 to
0.0137267, 0.0206999 to 0.0207001); and 3638-offset-arc-join-volume, whose
edge order varies from run to run (no fillet in it). The same again on the
chain with patches 3527, 3780 and 3725 before this one (178 cases).

On the chain with 3798 and 3782 too, the one-point corner first applied
to chamfers as well: 3784-half-torus-rim-chamfered-wide-across-beside-the-seam
came out not valid (its five chamfered loops and rims, the volumes the
same) and the stem corner's two edges of the port test's first form not
valid (above). The patch now meets the ends at one point for roundings
only (both stripes on fillet spines). Of the lab's shared set (183 cases)
then only the own case, 3304, 3788 (as above) and 3638 differ;
3817-web-strip-cusps (the link of geometry.fillet_web_pocket_cusps, whose
right strip is not valid) is the same with and without the patch. OCCT's
blend and chamfer groups against the chain without the patch: 670 the
same, 37 failing both ways, 47 skipped, none fixed, broken or changed
(before the chamfers were left out, chamfer/dist_angle_complex/C1 and
chamfer/dist_dist_complex/C1, expected to fail as OCC22909, were computed).

The MitCad test is cli.fillet_wrapped_text_reported (GitHub #995's w and
t's and report #1324's t's at 0.25), which runs once the reported designs
are stored under `github-995/` and `cloud-1324/` of MITCAD_MITCAD_REPORTED;
cli.fillet_small_torus_rims_and_notch_over_the_seam (volume 6.3707592
within 1e-5) is within its tolerance after the change of 2e-7.

GitHub #995's design, stored since 8.12.2026: its w still fails with this
patch and 3749 (bundle-dev-613: "the rounding along edge
E{F4:end(r{t1.g8.c0})|F4:side(t1.g8.c0)#32} stops part of the way: the
geometry kernel's walk between the two faces fails"; the 33rd wall of the
w's outline is, in the font's order, the one after its second lower notch's
flat, where 3749 walks again). The lab's w of 3749-wrapped-w-notch-flat,
turned about the rod's axis to 15 places round it and rounded with 0.25,
is valid (191.2410, 84 faces) everywhere but across the rod's seam (the w
centred at 0 and +-0.05 rad: not valid, 86 and 87 faces); the design's w
lies at about 0.26 to 0.49 rad from the X axis (its developed sketch at
-0.6727 rad, the glyphs' advances), away from the seam, so that is not
its cause. Its cause needs the design's body (mitcad-cli export of
`wrapped_text.mitcad` to BREP, then the w's end face's rim in DRAW);
cli.fillet_wrapped_text_reported stays disabled until then.

mitcad#3885 (follow-up): the lab's case 3885-wrapped-w-as-built-on-the-rod
builds the w as MitCad's wrapped emboss does (the outline's lines as lines
in the cylinders' parameters, the base edges' 3D curves approximated at
5.5e-6, each top edge's 3D curve the base's with its poles moved out along
the radii, the walls ruled per loop), at the shared case's place and at the
design's (0.92 to 1.14 rad of the emboss's cylinders, 75.39 up the rod),
alone and joined to a rod: every rounding of its rim with 0.25 and 0.3 is
valid on dev's chain (84 faces alone, 86 on the rod). The construction
alone does not reproduce the refusal. cli.fillet_wrapped_text_reported, enabled
again and reading both reports' archives, wrote the design's body when the
w failed (bundle-dev-627). In it the w's rim (40 edges) fails in the lab as
in MitCad (one contour of one edge, walking failure, status 2); every rim
edge but that one rounds valid. That edge is the top edge of the w's left
lower notch flat, 0.048 mm long, and its curve is an ellipse with radii
56.06 and 55.53 whose centre lies 1.06 mm off the rod's axis, where the
emboss built an arc of radius 55 (the right notch's twin edge is that
circle). An earlier Fillet's conversion of its B-spline faces and edges to
analytic ones (geometry/src/canonical.cpp) had taken OCCT's nearest fit
(GeomConvert_CurveToAnaCurve, smallest gap), which along so short an arc
can be an ellipse touching the circle. The same body with that edge an
exact arc of radius 55 about the axis (its range across its circle's
origin or not) rounds valid with 0.22, 0.25 and 0.3 (955 faces). Fixed in
MitCad, not in OCCT: canonical.cpp takes an ellipse only where no circle
lies within the edge's own tolerance (geometry.canonical_short_arc); no
port patch.

## 3527

[3527-brepoffset-offset-of-a-rounded-twisted-loft.patch](../opencascade/3527-brepoffset-offset-of-a-rounded-twisted-loft.patch)

Test: geometry/tests/port/p3527-rounded-twisted-loft-offset-inside.cpp
(ctest geometry.port.3527), OCCT alone: a regular hexagon 50 across its
flats lofted (BRepOffsetAPI_ThruSections, solid, not ruled, 1e-6, no
compatibility check) through 25 copies along 90 mm up z, turned 120 degrees
and scaled to 2, one side edge rounded with 4, offset closed 0.5 and 2
inside, and all six rounded, offset 2 inside with the top removed (sharp
joins, Skin, tolerance 1e-6): each done, one valid shell (one solid for the
thick solid), tolerances at most 5 % of the offset, the volumes within
0.5 % of 436743.0, 386486.0 and 51551.6 mm3. Without the patch none is
done. In the OCCT lab (case 3527-rounded-twisted-loft-offset): the same
three, without the patch none, with it those volumes, valid; at 1 and 3 mm
the open wall 26249.4 and 75897.6, valid. Before publishing (the branch
merged with dev of 8.12.2026, port patch 3638 in its chain): of the lab's
shared set (174 cases) only that case differs, and
3638-offset-arc-join-volume, the same shape (faces, edges, vertices,
volume, area and edge lengths alike) with its edges listed in another
order. OCCT's blend, chamfer and offset groups against that chain without
the patch (2760 cases): nothing fixed, broken, random or changed; 1353 the
same, 167 failing in both, 1240 skipped. offset/shape_type_a/A1 (the
complete intersection, arc join), whose volume both 3638 and this patch
change, is OK and the same both ways (0.0709586, OCCT's reference
0.0709583). On the chain of 7.12.2026, without 3638, it was OK both ways
too, its volume 0.0709518 without this patch and 0.0709586 with it.

Round 2 (the bottom rim rounded too, mitcad#3527's reported design):
test_rounded_cup_rim_offset_inside in the same port test, OCCT alone: the
hexagon lofted neither turned nor scaled and turned 120 degrees, its side
edges rounded 4 and its bottom rim 2, split where it is not smooth
(ShapeUpgrade_ShapeDivideContinuity, C1, 1e-6) as MitCad's Shell splits
it, its top removed and offset inside (sharp joins): the straight cup at
1 and 2 mm 16958.1 and 33099.7 mm3, the twisted one at 2 and 3 mm 51482.3
and 75829.7, each within 0.5 %, one valid solid, tolerances at most 5 % of
the wall. MitCad's own tests: geometry.shell_twisted_sweep (the reported
settings and Tangent Chain off now must build) and
cli.shell_twisted_sweep_reported (the reported settings). In the OCCT lab
(case 3527-rounded-twisted-cup-rim-offset) without the patch only the
straight cup at 1 mm is done (16898.7, valid), with it the four volumes above, valid. Each change was turned off
alone in the lab on the cases it touched (the lab's runs of 8.12.2026).
The shared set (183 cases) against dev's chain of 8.12.2026 without the
patch: only these differ: 2457-shell-roundings-offset, valid 23801.20 mm3
for the four faces, the torus and the top where it was invalid (23808.40,
two edges not same-parameter); this patch's two cases, done where they
were not; and 3638-offset-arc-join-volume, the same shape (topology,
volume and area at 1e-9) with its edges listed in another order, which
moves the volume at vprops' default precision (0.0709646 against
0.0709518). OCCT's blend, chamfer and offset groups against that chain
without the patch (2760 cases): nothing fixed, broken or changed; 1352
the same, 167 failing in both, 1240 skipped, and offset/compshape/A3
(OCCT's own TODO ?OCC23068, a failure it expects at times) BAD in this
run where it was OK without the patch. offset/shape_type_a/A1 is OK and
the same both ways.

## 3780

[3780-chfi3d-chamfer-stopped-at-the-ends-of-its-edges-beside-a-rounded-rim.patch](../opencascade/3780-chfi3d-chamfer-stopped-at-the-ends-of-its-edges-beside-a-rounded-rim.patch)

Test: geometry/tests/port/p3780-chamfer-run-on-to-the-pivot-beside-a-rounded-rim.cpp
(ctest geometry.port.3780), OCCT's chamfer alone: a cylinder of radius 60,
240 high, its top's rim rounded 6, a square notch 14 wide and 60 deep with
its back at y = 46; the top's edges chamfered across the top and half that
down with SetTangentEdges, StopChainsAtTurns and StopChainsAtEndsOf. The
rim and the notch's sides at 2 and 1 and at 0.5 and 0.25: one valid solid
each, the volume taken away within 1e-4 of the rim's bevel alone less,
past the notch's back, the region above each side's bevel plane; the whole
loop at 2 and 1 and at 12 and 6: one valid solid each. The option is API
the patch adds: the test does not build without it. MitCad's own test:
geometry/tests/test_chamfer_selected_end_beside_rounded_rim.cpp (ctest
geometry.chamfer_selected_end_beside_rounded_rim, the rim and the sides
with MitCad's chamfer, Tangent Chain off, against the same construction).
In the OCCT lab (case 3780-rounded-cylinder-notch-chamfered-to-the-edges-ends,
mitcadchamfends, the notch's back at y = 46 or 53): without the patch all
10 rows fail; with it 7 build one valid solid each: back 46 the rim and
sides at 0.5 and 0.25 (1.5483 taken) and 2 and 1 (49.6819; the
construction above 49.6817), the loop at 1 and 1 (35.0090), 2 and 1
(66.3486) and 12 and 6 (8142.0633), back 53 the loop at 1 and 1
(28.0090) and 2 and 1 (52.3486). Not solved: with the back at 53 the
notch's sides are 0.54 long on the top. The rim and the sides alone (0.5
and 2) now pass the corner at the tangent edge but fail at the notch's
inner corners, where the side's bevel is cut by the back wall: the
crossing of the side's and the rim's contacts on the top lies behind the
side's start. At 12 and 6 (the stress corpus item's proportions) the side's
bevel touches the top nowhere: its piece lies on the rounding and the
wall, so the corner with the rim finds contacts on the rounding that do
not cross, and the inner corner with the back's bevel no common face;
the bevels swallow each other there, which the two-corner does not build.
Of the lab's shared set (171 cases) only this case differs, and
3638-offset-arc-join-volume, whose edge order varies from run to run.
OCCT's blend and chamfer groups: 670 the same, 37 failing with and
without the patch, 47 skipped, none fixed, broken or changed.
The before/after proof (`tools/occt-port-proof.py 3780`) is still to run.

Again on the chain with 3781 (8.12.2026): the same 7 of 10. Where the
back at 53 stops building, by size (lab case
3780-rounded-cylinder-notch-short-sides-by-size, mitcadchamfends): the
rim alone is valid at 0.5 and not valid from 2 (its end on the wall's
plane reaches in front of the notch's back, where it would need a face
of its own on that plane, as under 3781); the sides alone and the sides
with the back build valid up to 3; the sides with the back fail from 4,
a two-corner at each inner corner (from 4 on, the side's contact on the
top lies past the rim's tangent edge along the whole side, on the
rounding); the rim and the sides build at 0.25 and fail from 0.5, at
each inner corner (OneCorner, no cap: the crossing of the rim's and the
side's contacts on the top lies in front of the notch's back, so the
corner at the tangent edge and the side's end against the back wall
depend on each other); the whole loop builds at 2 and 3 and fails from 4,
two-corners at the tangent edge and at the inner corners. The stress
corpus' item (12 and 6 at this scale) is beyond each of these thresholds:
its bevels are 22 times as wide as the sides are long, the side's bevel
touches the top nowhere, and the rim's and the back's bevels overlap in
front of the notch without a vertex in common. Building it needs blends
cut by each other beyond their own contours and end faces on an extended
face's surface, which the corner computations do not make.

The general case behind it (8.12.2026, round 4; no patch change): a
prism 20 high over a triangle whose 60 degree apex is cut off by an edge
1 long, the top's whole loop chamfered d across and d/2 down (lab case
3780-truncated-tip-prism-chamfer-consuming-the-tip). The tip edge's
bevel is consumed on the top once d passes the tip's distance from the
apex, 0.866: there the two long edges' bevels meet each other before
the tip's, and the tip's bevel is left as a triangle below the top,
bounded by the point where the three bevel planes meet. With OCCT's own
`chamf` and with mitcadchamfends alike, d = 0.5 and 0.8 build one valid
solid each and d = 0.9, 1, 2 and 4 fail, so the limit is OCCT's and
plain planes reach it; the rounded rim of the stress item is not its
cause. The result such a set needs has two stripes that share no vertex
cut by each other (the long edges' bevels, from the top down to the
three planes' point) and each stripe's end cut by two curves (a long
edge's bevel by the other long edge's and by the tip's), while a
stripe's end in ChFiDS_Stripe carries one curve and the corner
computations only intersect stripes that meet at a vertex. The stress
item is the same case on a curved rim: there the point where the rim's,
the side's and the back's bevels meet lies roughly 6 below the top at
full size (an estimate taking the rim's bevel as a cone), the side's
bevel is a triangle-like face bounded by the back's and the rim's
bevels and the wall, and the back's bevel meets the rim's directly on
the top. With the notch's sides left out, the rim and the back alone at
1, 4 and 12 (back at 53) still give invalid shapes on this chain.

## 3725

[3725-brepoffset-shell-offsets-at-a-closed-sides-seam.patch](../opencascade/3725-brepoffset-shell-offsets-at-a-closed-sides-seam.patch)

Test: geometry/tests/port/p3725-shell-offsets-at-a-closed-sides-seam.cpp
(ctest geometry.port.3725), OCCT alone: (1) a closed periodic cubic spline
through (1200, 0), (909, 606), (0, 720), (-909, 606), (-1200, 0),
(-789, -526), (0, -880), (789, -526) extruded 1000, a 150 x 150 notch 500
deep at +Y, the top's outer loop chamfered 128 across the top and 64 down
the side (the band two faces ending at the side's seam), offset by -77;
(2) the 1 mm plate of p3442 with the hole 0.48 across and 0.5 deep centred
at (499.75999, 0) breaking through its leaning side beside the seam, its
top offset 0.4 as MitCad's Offset Face does, offset by -0.24. Both with
BRepOffsetAPI_MakeOffsetShape::PerformByJoin (Skin, sharp joins, tolerance
1e-7, as MitCad's closed Shell's cavity). Each offset one closed valid
shell (the band's 12 faces, the hole's one solid of five faces, the grown
hole's floor at 0.26), its solid valid and smaller than the body, every
face at the wall's distance from the body's faces (1e-3, 1e-6). In the
OCCT lab (cases 3587-shell-offsets-at-a-seam, the bodies MitCad's Shell
gets, and 3725-shell-offsets-at-a-seam-synthetic, the test's bodies):
without the patch the band's offset is 11 faces and no valid shell and the
hole's none; with it as above, the faces 77.000000 (76.99995 in the
synthetic band) and 0.240000 from the body's. Of the lab's shared set (159
cases) only those two cases change, and 3638-offset-arc-join-volume, whose
edge order varies from run to run (the same edges, volume and area to
1e-8); 3459-drafted-free-form-rims' run on the chain without the patch
ended before its last results on its node. OCCT's blend, chamfer and
offset groups against the chain without the patch: nothing fixed or broken
(1351 the same, 167 failing both ways, 1240 skipped; offset/compshape/A3
random; offset/shape_type_a/A1 OK both ways, its default-precision volume
0.0709518 against 0.0709586, DRAW's default integration as section 3443
found).
With its ctest the failure is still to be shown in the port's before/after
run (tools/occt-port-proof.py).

## 3798

[3798-chfi3d-variable-rounding-vanishing-where-its-radius-is-zero.patch](../opencascade/3798-chfi3d-variable-rounding-vanishing-where-its-radius-is-zero.patch)

Test: geometry/tests/port/p3798-variable-rounding-vanishing-where-its-radius-is-zero.cpp
(ctest geometry.port.3798), OCCT's fillet alone: an oval boss (half
circles of radius 5 about (0, 0) and (20, 0) joined by lines 20 long, 10
high), the radius sin^2(pi u) of the fraction u of the contour's length
given at sixteenths of each edge. Its rim's half circle at x < 0 stopped
at both its ends with StopChainsAtVanishingEnds: a contour of one edge,
one valid solid of seven faces, both ends on it; the whole rim stopped at
(0, 5, 10): an open contour of four edges, not periodic, one valid solid
of ten faces, the vertex on it; without the option the rim is one closed,
periodic contour of four edges. The option is API the patch adds: the test
does not build without it. MitCad's own test:
geometry/tests/test_fillet_variable_zero_end.cpp (ctest
geometry.fillet_variable_zero_end: a block's edge, a cylinder's rim and the
oval's half circle alone and whole rim 0 -> 1 -> 0, with Fillet's sets).
In the OCCT lab (case 3798-variable-rounding-vanishing, mitcadevol): the
block's edge 0 -> 1 -> 0 (1998.18, seven faces) and the cylinder's rim
(3136.67, four faces) build with and without the patch; with it the half
circle alone (2784.02, seven faces), the whole rim 0 -> 1 -> 0 (2779.79,
ten faces) and 0 -> 1 -> 0.5 -> 0 (2780.43, ten faces) build one valid
solid each, which without it fail (no mitcadevol; the half circle alone ran
on round the rim and the whole rim's periodic walk dragged at the zero);
the rim as a closed contour fails both ways. Of the lab's shared set (178
cases) only this case differs, and 3638-offset-arc-join-volume, whose
volume varies from run to run; 3784-half-torus-rim-chamfered-wide-across-
beside-the-seam (an open case of mitcad#3784) gave no result within the
lab's time limit on either side. The code is reached only through the new
call, so OCCT's own DRAW groups were not run.
It fails without the patch: the test does not build without it (shown
2026-12-10 by tools/occt-port-proof.py).

## 3782

[3782-chfi3d-rim-contour-ending-in-a-sliver-past-a-seam-vertex.patch](../opencascade/3782-chfi3d-rim-contour-ending-in-a-sliver-past-a-seam-vertex.patch)

Test: geometry/tests/port/p3782-half-torus-rim-sliver-at-the-seam-chamfered.cpp
(ctest geometry.port.3782), OCCT alone: the upper half of a torus of 1.8
and 0.6 with a notch of 0.07, 0.3 deep, on its outer rim, its near side
1e-5 past the torus' seam (the rim's last edge a sliver of 7.5e-6); the
flat face's outer loop chamfered 0.12 across and 0.06 down the torus, 0.06
across and 0.12 down, and with the notch 1e-5 before the seam 0.12 across:
one valid solid each, its volume within 1e-4 of the same body's with the
notch 1e-3 clear of the seam.

In the OCCT lab (case 3782-half-torus-rim-sliver-at-the-seam-both-orders):
without the patch the first three rows fail; with it they are one valid
solid each (6.3402, 6.3369, 6.3402; with the notch 1e-3 clear 6.34023 and
6.3369). The case of mitcad#3756
(3756-half-torus-rim-sliver-at-the-seam-chamfered) changes from failed to
valid for its gap 1e-5 row; its gap 2e-5 row (0.06 across) stays valid.
Of the lab's shared set (174 cases) nothing else changes but
3638-offset-arc-join-volume, an offset case that varies run to run (its
edges' order, and once its volume in the fifth digit), on the chain up to
3757 and again on the chain with 3708, 3749, 3755 and 3638 before this
patch. On dev's chain with port patch 3788 (180 cases) the 3784 case
changes too (below). OCCT's blend and chamfer groups against the chain
without the patch (754 cases, on the chain up to 3757 and on dev's chain
with 3788): nothing fixed, broken or changed; 670 the same, 37 failing in
both, 47 skipped.
MitCad: S3204's own run is still to be made on a build with the patch
(the bundle's stress run).

How it was traced (`MITCAD_TRACE_FILLET_WALK` and temporary dumps):

1. The rim's guide (`ChFi3d_PerformElSpine`) is the long edge and the
   sliver concatenated, its last span the sliver's 7.5e-6. The circle's
   B-spline is rational, so its end is extended by
   `GeomLib::ExtendCurveToPoint` from that span's derivatives: past the
   spine's end the guide ran off the rim (7.5 away at the end of its 0.084
   extension, its speed up to 350). The walk of 0.12 across stopped at the
   seam with 49 points whose approximation reached only 3.6 (3d) and 9.0
   (2d), "no orientation of the piece"; 0.06 across took 7126 points.
   With the sliver left out of the guide's curve the same walk is
   approximated within 4.8e-6.
2. The walk stops where the torus contact crosses the seam of the torus'
   big face at z = 0.06 (the notch's cylinder crosses the seam at z =
   0.035: below it the sliver borders a face of its own). The piece past
   the seam ends on the notch's cut 2.8e-5 later; all its sections lie
   within the classification's tolerance of the face's boundary, and its
   walk drags. Keeping a two-section walk of it (tried, not kept: it also
   needs the walk's last-first-step rule to accept a point on the boundary
   and the guide-vertex correction of `CorrectExtremityOnOneRst` not to
   take the end back to the seam) gave one solid with a self-intersecting
   rim chamfer face: the corner's mitre meets the torus contact at a
   grazing angle 1.24e-4 before the seam, and the seam's vertex lies
   between the mitre's end and the stripe's end. Ending the stripe at the
   seam on the notch's cut (the earlier rounds' proposal for the spline
   plate, mitcad#3576) without cutting the seam lost the torus face's seam
   and inner rim (an open shell); with the seam cut at the same point
   (`ChFiDS_CommonPoint::SetSeamArc`) the result is valid.
3. With port patch 3788 on the chain (its thin tori: the notch's near
   vertex merged with the seam's, the spine ending at the seam), the
   end rule also ended those stripes at the seam, before patch 3788's
   piece past the seam was walked, and their roundings failed
   (geometry.port.3788, cli.fillet_thin_torus_rims_and_notch_beside_the_seam).
   The rule now needs the spine's last (first) edge to be the sliver
   itself, no longer than the walk's 3d tolerance; lab case
   3788-thin-and-small-torus-rim-beside-the-seam is valid in every row
   with both patches. With the rules on roundings too, that case's small
   torus with the notch 1e-5 clear took 0.0437216 against 0.0437211 (the
   notch near the seam 0.0437211), and so did 3304-seam-items-left-after-
   the-rim-fix's same body; the guide's rule also changed bodies whose
   guide ends a hair past a vertex inside the spine (3304's small torus
   over the seam, 0.0207 to 0.0206997). Both rules now apply to chamfers
   only, the guide's at the spine's own end edges only: those cases are
   as without the patch.
4. Lab case 3784-half-torus-rim-chamfered-wide-across-beside-the-seam
   (mitcad#3784's torus items chamfered beside the seam) runs past the
   lab's 900 s without the patch; with it, it finishes: the 1e-3 rows and
   the large torus's rows (S4426, S9537) are valid; S1558 (both rows) and
   S7577 are invalid solids, left to mitcad#3784.

Not solved: the notch 2e-5 clear of the seam chamfered 0.12 across (failed
before, an invalid solid now; the stretch past the seam is 3.8e-5), and
the notch 1e-5 before the seam chamfered 0.06 across (fails with and
without the patch; the stretch past the seam, 8.7e-4, is walked as a piece
of its own and a later walk drags); with the notch 1e-3 before the seam the
loop chamfered 0.12 across fails too (with the patch; not traced), so the
test's control for the mirrored row is the notch 1e-3 past the seam. The
spline plate of
3433-rim-sliver-between-seam-and-notch and
3739-seam-and-notch-edge-one-boundary is left as it was: its side's surface
is not periodic, and the same rule there gave invalid solids instead of
the failures, so it applies to periodic surfaces only.
The before/after proof (`tools/occt-port-proof.py 3782`) is still to run.

## 3784

[3784-chfi3d-half-torus-rim-chamfer-beside-the-seam.patch](../opencascade/3784-chfi3d-half-torus-rim-chamfer-beside-the-seam.patch)

Test: geometry/tests/port/p3784-half-torus-rim-chamfered-wide-across-beside-the-seam.cpp
(ctest geometry.port.3784), OCCT alone, each cut followed by the face and
edge merge as MitCad's booleans make it: the upper half of a torus of 1.8
and 0.6 with a notch of 0.07, 0.3 deep, on its outer rim, its near side
2e-5 clear of the torus' seam, the flat face's outer loop, alone and with
the inner rim, chamfered 0.12 across the flat face and 0.06 down the torus;
and the upper half of a torus of 30 and 8 with a notch of 0.95, 4 deep,
1e-5 over the seam at the rim, both rims and the notch's edge chamfered
1.6 across and 0.8 down: one valid solid each, its volume within 1e-5 of
the same body's with the notch 1e-3 clear of the seam. MitCad:
cli.chamfer_small_torus_rims_notch_beside_the_seam_wide_across (S1558's
commands: ok, the lab's volume 6.31196556) and
cli.chamfer_big_torus_rims_notch_over_the_seam_wide_across (S4426's
commands: ok, the lab's volume 18702.8678).

In the OCCT lab (case 3784-half-torus-rim-chamfered-wide-across-beside-
the-seam), on the chain with 3782 and without this patch, the small torus'
rows are invalid solids (the loop 6.34148, with the inner rim 6.31360,
after three holes 6.33428); with it they are valid, 6.34023, 6.31197 and
6.33208, as with the notch 1e-3 clear (6.34023, 6.31197). The big torus'
rows (the loop, with the inner rim, turned 17 degrees about x and 31 about
z, and the notch 1e-3 clear) are valid with and without the patch. Of the
lab's shared set (177 cases) nothing else changes but
3638-offset-arc-join-volume, whose edges' order varies from run to run.
OCCT's blend and chamfer groups against the chain without the patch (754
cases): nothing fixed, broken or changed; 670 the same, 37 failing in
both, 47 skipped. (On the chain up to 3788 and 3782; after dev's 3527,
3780 and 3725 came in before 3782, the case of this patch and those of
3782 and 3780 gave the same results again.) On dev's chain with 3782 as
merged (its seam-end rule for chamfers only, where the spine's last edge
is the sliver) and 3798: the shared set (183 cases) differs only in this
patch's case and 3638-offset-arc-join-volume (its volume varies from run
to run); the blend and chamfer groups (754) are unchanged; the port test's
big torus also with the notch's cylinder seam turned to -y (as
gp_Ax2(foot, z) makes it), valid with the same volume. In bundle-dev-613
its big torus rows failed beside an earlier patch 3814 that also met
chamfer corners at one point of the pivot; 3814 leaves chamfers as they
were since, and with that 3814 added to dev's chain this patch's case,
the big torus rows with either seam and 3788's case are all valid as
without it.

How it was traced (`MITCAD_TRACE_FILLET_WALK` and temporary dumps of the
data structure's point interferences): the rim's walk ends where its
contact on the torus crosses the seam, (2.397, 0, 0.0599), 1.75e-5 of the
spine short of its end, and patch 3782 takes that point onto the notch's
cut on the torus, 3.8e-5 away. The result's torus face kept the rim's two
edges, the cut's stretch from the notch's vertex up to that point and the
contact line, and lost the cut's stretch above the point; the notch's wall
kept its strip under the chamfer. The cut got two point interferences,
both REVERSED: at w 0.0393 (the stripe's end) and at w 0.9607 (the
stripe's start on the notch's far side). With the notch 1e-3 clear the
walk itself ends on the same edge at w 0.0393, FORWARD; with the notch
1e-5 clear (3782's case) the cut on the torus' big face runs from the far
side down to the seam (REVERSED in the face) and its end's REVERSED is
right. The transition patch 3782 set came from the edge's tangent as it
runs in the face; the data structure reads it along the edge's own
parameter.

The first deviation of S4426 and S9537 (the notch over the seam) was not
traced on their own: in the lab they build with patch 3782 alone, as with
this patch. The before/after proof (`tools/occt-port-proof.py 3784`) is
still to run.

## 3844

[3844-brepoffset-shell-offset-of-a-closed-chamfer-band-at-a-sides-seam.patch](../opencascade/3844-brepoffset-shell-offset-of-a-closed-chamfer-band-at-a-sides-seam.patch)

Test: geometry/tests/port/p3844-shell-offset-closed-chamfer-band-at-a-seam.cpp
(ctest geometry.port.3844), OCCT alone: the closed periodic cubic spline
of p3725 through (1200, 0), (909, 606), (0, 720), (-909, 606), (-1200, 0),
(-789, -526), (0, -880), (789, -526) extruded 1000, without p3725's notch,
its single top edge chamfered 128 across the top and 64 down the side (four
faces: the side, the band one closed B-spline face with its seam at the
side's seam, the bottom and the top), offset inside by 10, 30, 77 and 90
with BRepOffsetAPI_MakeOffsetShape::PerformByJoin (Skin, sharp joins,
tolerance 1e-7, as MitCad's closed Shell's cavity), and by 77 with the
complete intersection. Each offset one closed valid shell of four faces,
its solid valid and smaller than the body, every face at the wall's
distance from the body's faces (1e-3). MitCad's own test:
tools/cli/tests/shell_closed_chamfer_band_at_a_seam.json (ctest
cli.shell_closed_chamfer_band_at_a_seam: the body with MitCad's sketch,
extrude and chamfer, Shell 77 inside with no face removed, expected ok).
In the OCCT lab (case 3844-shell-offset-closed-chamfer-band-at-a-seam, the
test's body and offsets): without the patch no result at 10, 30, 77 and 90,
and three faces without the band (46.063 to 77 from the body's) with the
complete intersection; with it four faces, valid, every face 9.999999 to
10.000000 (30.000000, 77.000000, 90.000000) from the body's. Of the lab's
shared set (183 cases) only that case and
3725-shell-offsets-at-a-seam-synthetic (its band without the notch: none,
now four faces, valid, 77.000000) change, and 3638-offset-arc-join-volume,
whose edge order varies from run to run, and
3784-half-torus-rim-chamfered-wide-across-beside-the-seam, no result within
the lab's time limit on either side. OCCT's blend, chamfer and offset
groups against the chain without the patch: nothing fixed or broken (1352
the same, 167 failing both ways, 1240 skipped; offset/compshape/A3
random).
With its ctest the failure is still to be shown in the port's before/after
run (tools/occt-port-proof.py).
## 3816

[3816-chfi3d-rim-rounding-across-a-torus-seam-consuming-a-notch-edge.patch](../opencascade/3816-chfi3d-rim-rounding-across-a-torus-seam-consuming-a-notch-edge.patch)

Test: geometry/tests/port/p3816-torus-rim-rounding-across-the-seam-consuming-a-notch-edge.cpp
(ctest geometry.port.3816), OCCT alone: the upper half of a torus of 1.8
and 0.6 with a notch of 0.07, 1.2 high, on its outer rim, its near side
1e-4, 1e-3, 1e-2 and 0.05 clear of the torus' seam, both rims and the
notch's edge on the flat face rounded 0.084 as MitCad's Fillet does: one
valid solid each, the volume taken away within 2e-5 of the same body with
the notch turned 0.3 rad away. In the OCCT lab (case
3816-small-torus-rim-consuming-a-notch-edge-at-the-seam), without the
patch each position is valid but takes 0.0437211 (the outer rim and the
notch's edge 0.0289012); with it 0.0434492 to 0.0434493 (0.0286293 to
0.0286294), the notch turned away 0.0434495 (0.0286296) both ways, the rims
rounded first and the notch cut afterwards 0.0434492. Of the lab's shared
set (180 cases) the rows of the same body in
3304-seam-items-left-after-the-rim-fix (0.0437211 to 0.0434507) and
3788-thin-and-small-torus-rim-beside-the-seam (0.0437211 to 0.0434493, the
outer rim and the notch's edge 0.0289012 to 0.0286294) change, and
3638-offset-arc-join-volume, whose edge order varies from run to run.
OCCT's blend and chamfer groups against the chain without the patch:
nothing fixed or broken (754 cases: 670 the same, 37 failing both ways,
47 skipped). The first version of the patch also left out the contact
check for chamfers: bundle-dev-614's
cli.chamfer_thin_torus_rims_and_notch_beside_the_seam timed out (the
thin torus' join over the notch tried, its walk 300 to 550 s in DRAW
before it failed, the result the same exact mitre, 1217.02002, so the
shared set's results did not show it). Chamfers keep the check; that
body then takes 80 to 150 ms in DRAW, the roundings of this section and
3788's thin torus (1.6 s) unchanged, the groups as above.
MitCad: cli.fillet_small_torus_rims_and_notch_edge_consumed_beside_the_seam
(the commands of two stress corpus items: ok, the lab's volume 6.3507242).
With its ctest the failure is still to be shown in the port's before/after
run (tools/occt-port-proof.py).

## 3843

[3843-draft-vertex-at-a-tangent-edge-not-encoded.patch](../opencascade/3843-draft-vertex-at-a-tangent-edge-not-encoded.patch)

Test: geometry/tests/port/p3843-draft-vertex-at-a-tangent-edge-not-encoded.cpp
(ctest geometry.port.3843), OCCT alone: a tooth on a plate made with
booleans (a trapezoid in the y-z plane, its bottom on the plate's top
y = b, sides at 30 degrees and a flat top 0.266 higher, extruded along x
from -h to h, fused with a plate below y = b and with the cylinder of
radius 1 about the x line through (b - 0.6, 5), whose arc above the flat
top is tangent to the sides; the faces of one surface merged), so that the
edges between the arc and the sides carry no coded regularity; its end
face at x = h drafted 45 degrees about y = b, pulled up, for the three
sizes a reported knob's shaft gave it ((b, h) = (-1.6, 1.52), (-1.3, 1.82),
(-1.01, 2.07)): valid, one solid, 0.075 taken away each; the same with
the regularities encoded first: valid, the same volume. In the OCCT lab
(case 3843-draft-tooth-tangent-top, the same bodies in DRAW): with the
patch every size drafts valid; without it the corner vertex at the arc's
end went where the drafted plane's ellipse meets the side's plane (no
intersection, the nearest points 1.1e-5 off the edge) and the draft of
the first size was not valid (the other two came out valid by chance);
the encoded bodies draft valid both ways. Of the lab's shared set (183
cases) only this case differs, and 3638-offset-arc-join-volume, whose
edge order varies from run to run, and 3784-half-torus-rim-chamfered-
wide-across-beside-the-seam, which gives no result within the lab's time
limit (its reference run was cut short). OCCT's draft group (113 cases)
is the same with and without the patch (96 alike, 11 failing both ways, 6
skipped).
The knob's own bodies before its Draft1 (the shaft 6.5 and 7.08 mm), in
DRAW: not valid without the patch (BRepCheck_SelfIntersectingWire), valid
with it, 0.075 taken away; at the file's own size valid both ways.
MitCad: cli.f3d_reported_linked_sketch_curves (the knob's shaft 6.5 mm
rebuilds with no failed feature; 7.08 mm, whose Fillet1 stayed open,
too with patch 3863, mitcad#3863).
The before/after proof (`tools/occt-port-proof.py 3843`) is still to run.

## 3879

[3879-brepoffset-outward-offset-of-a-closed-chamfer-band-at-a-sides-seam.patch](../opencascade/3879-brepoffset-outward-offset-of-a-closed-chamfer-band-at-a-sides-seam.patch)

Test: geometry/tests/port/p3879-outward-offset-closed-chamfer-band-at-a-seam.cpp
(ctest geometry.port.3879), OCCT alone: the body of p3844 (the closed
periodic cubic spline through (1200, 0), (909, 606), (0, 720), (-909, 606),
(-1200, 0), (-789, -526), (0, -880), (789, -526) extruded 1000, its single
top edge chamfered 128 across the top and 64 down the side: the side, the
band one closed B-spline face with its seam at the side's seam, the bottom
and the top) offset outside by 10, 30, 77 and 90 with
BRepOffsetAPI_MakeOffsetShape::PerformByJoin (Skin, sharp joins, tolerance
1e-7, as MitCad's closed Shell with an outside thickness), and by 77 with
the complete intersection. Each offset one closed valid shell of four
faces, its solid valid and larger than the body, every face at the wall's
distance from the body's faces (1e-3). MitCad's own test:
tools/cli/tests/shell_outside_closed_chamfer_band_at_a_seam.json (ctest
cli.shell_outside_closed_chamfer_band_at_a_seam: the body with MitCad's
sketch, extrude and chamfer, Shell 77 outside with no face removed,
expected ok with eight faces).
In the OCCT lab (case 3879-outward-offset-closed-chamfer-band-at-a-seam,
the test's body and offsets): without the patch no result at 10, 30, 77, 90
and 77 with the complete intersection; with it four faces, valid, every
face 10.000000 (30.000000, 77.000000, 90.000000, 77.000000) from the
body's. The inward offsets of 3844-shell-offset-closed-chamfer-band-at-a-seam
are as they were. Of the lab's shared set (189 cases) only that case and
2418-pipe-shell (the thick solids of the reporter's pipe, Sharp at 5 and 2:
volumes 2521317.371 to .475, 1018495.543 to .526, 2513104.826 to .935,
1015349.740 to .722, at most 4e-8 relative, the same faces, valid; the
edge/edge walk's step check alone makes it, a crossing found at a slightly
other parameter) change, and 3638-offset-arc-join-volume, whose edge order
varies from run to run. With the least extension also at concave edges
offset inwards, 3384-neck-thinner-than-twice-the-wall changed too (at 0.2
a shell of four faces and no volume round the neck where there was no
result), so it is taken only at convex edges offset outwards.
OCCT's offset, boolean, blend and chamfer groups against the chain without
the patch (the edge/edge step is every boolean's): nothing fixed or broken
(4658 the same, 169 failing both ways, 2026 skipped).
With its ctest the failure is still to be shown in the port's before/after
run (tools/occt-port-proof.py).
The edge/edge step check first asked every grown step to keep clear of
the box; where a curve runs close beside a box (within its tolerance
of it, the box not thin) that held the walk to steps of the distance,
and geometry.offset_loft_circle_seam_lean_in ran over 18 minutes on
Windows (0.85.0-rc2; 288 s without the patch on the same machine at the
same time). Now only a step longer than the box is thick in some
direction is checked (it alone can pass over the box): the lean-in cases
as fast as without the patch, geometry.port.3879 unchanged at every wall.
A check only of steps moving more than twice the distance they were grown
for was tried and is not enough: the offset at wall 10 was not done.

## 3781

[3781-chfi3d-contact-past-a-short-edge-to-the-other-stripes-prolongation.patch](../opencascade/3781-chfi3d-contact-past-a-short-edge-to-the-other-stripes-prolongation.patch)

Test: geometry/tests/port/p3781-chamfer-contact-past-a-short-notch-side.cpp
(ctest geometry.port.3781), OCCT's chamfer alone: MitCad's closed
fitted-spline outline (the solver's clamped cubic through the stress
items' eight points) extruded 25, the top's rim rounded 1.6, a 3.8
square notch 12.5 deep centred on the outline at +Y (its sides on the top
0.32 long); the rim's two pieces and the notch's back chamfered 3.2
across the top and 1.6 down with SetTangentEdges and StopChainsAtTurns:
one valid solid, a vertex where the back's contact (the back less 3.2)
meets each wall's plane, no vertex of the side left, and the top's edge
on each wall's plane running from that contact to the rim's (12.900 to
13.224). The same at the small items' size (2 tall, rim 0.12, notch 0.29,
sides 0.027 long, 0.24 and 0.12) is printed, not checked: there the
rim's end section on the +x side ends 0.0085 off the wall's plane, its
point not on the side's line, and the patch leaves it (still invalid).
(Port patch 3916 made it valid by holding the C2 approximation of a
chamfer's guide to a thousandth of its smallest distance, below the 1e-3
of ChFi3d_ApproxByC2, for chamfers under 1; it was taken out of the chain
again, mitcad#3951: on a design's chamfer of 0.263 at 45 degrees along a
tangent chain of four edges, the tighter guide, 2.6e-4, made the
chamfer's walk between its two faces fail at its size, where the chain
with 1e-3 builds it and matches the file's faces within 0.01. Its
replacement, port patch 4140, keeps that chamfer building and makes the
small size valid again: section 4140.)
No volume check: the volume integration on the spline faces wanders by
more than the bevels' differences (tens of mm3 on the pieces of the
exact construction). MitCad:
cli.chamfer_spline_rim_and_notch_back_past_short_sides (S9245's commands:
ok).
The pass is narrow: the edge between two distinct planar faces, the cut's
point as stored on the edge's line, the prolongation a straight curve
along that line from the vertex, guarded against exceptions. A first
version without those conditions also met the small size's +x side
(gluing the point onto the line with a vertex tolerance of 0.05) and was
in the bundle where geometry.overhanging_boss_words (a plate with a boss
overhanging its rim, its top's loop chamfered and rounded) crashed; that
crash was not reproduced in DRAW (the plain chamfer and fillets of that
body behave as without the patch), and the conditions were added in
case it came from the pass meeting something else. The narrowed version
still crashed it (bundle-dev-616, and the branch alone; the crash's
place not shown), while cli.wavy_fillet_reported passed on the branch
alone. Since then the prolongation must also end at a stripe's point
(an OnSame corner's), and the pass replaces the interferences with new
ones instead of changing them in place, in case another list holds the
same ones. The crash itself (it failed again in bundle-dev-621): the pass
read every shape of the DS, and TopOpeBRepDS_DataStructure::Shape gives
a null shape for one the DS no longer keeps, whose ShapeType()
dereferences nothing, in every chamfer or fillet whose DS has such a
shape, matched or not (none of the lab's cases or OCCT's groups had
one). Such shapes are skipped now; the 3781 case and OCCT's groups as
before.
In the OCCT lab (case
3781-spline-rim-and-notch-back-chamfered-past-the-short-notch-sides,
mitcadchamfsel): without the patch the rim with the back (3.2 and 1, and
0.24) builds invalid shapes; with it one valid solid at 3.2, 2, 1 and
0.5, the small size still invalid. The rim alone stays invalid (its end would need a new face on
the wall's plane facing the other way). The lab's shared set (177 cases)
ran on a first version that also failed the corner where no
prolongation met such a cut: three cases differed, this one,
3638-offset-arc-join-volume (whose edge order varies from run to run)
and 3756-rounded-cylinder-loop-round-a-notch-chamfered, whose rim's arcs
alone past the notch's back at 53 (2 and 1) went from an invalid shape to
a failure. That failure also broke three of OCCT's tolblend_simple
cases, which cut a little past an edge's end and build; it was taken
out (no change where no prolongation meets the cut), which leaves those
arcs as before. OCCT's blend and chamfer groups on the patch as it is
(narrowed): 670 the same, 37 failing with and without the patch, 47
skipped, none fixed, broken or changed.
The lab's chain had 3781 right after 3780; dev has since put 3527 and
3725 (BRepOffset, other files) between them.
The before/after proof (`tools/occt-port-proof.py 3781`) is still to run.

## 3887

[3887-chfi3d-knife-edge-plane-cylinder-ball-on-the-faces-side.patch](../opencascade/3887-chfi3d-knife-edge-plane-cylinder-ball-on-the-faces-side.patch)

Test: geometry/tests/port/p3887-knife-edge-plane-cylinder-ball-on-the-faces-side.cpp
(ctest geometry.port.3887), OCCT alone: a block 8 x 2 x 4.75 with a
quarter-round pocket of radius 4.75 about the y axis whose arc meets the
top tangentially (a knife edge between the top plane and the pocket's
concave cylinder), the prism of its profile, the pocket on either side,
the arc's centre on the edge's line or 1e-11 or 1e-9 to either side, each
also mirrored across a plane square to the edge (the cylinder then
left-handed, as the reported body's is); the knife edge rounded with 0.5:
valid, one solid, 1.396 taken away (0.698 per mm of the edge, as the
reported design's own rounding of such an edge takes) and the rounding the
analytic fillet's exact cylinder of radius 0.5. In the OCCT lab (case
3887-knife-edge-plane-cylinder-side, the same 20 bodies in DRAW): without
the patch 5 of the 20 got the walked fillet's B-spline (the analytic
result's centre taken on the side beside the pocket's face, refused by its
split into the faces' domains), with it all 20 the exact cylinder; of the
lab's shared set (188 cases) only this case differs and
3638-offset-arc-join-volume, whose edge order varies from run to run.
OCCT's blend and chamfer groups (754 cases) are the same with and without
the patch (670 alike, 37 failing both ways, 47 skipped).
The reported chain link's body before its rounding, in DRAW: without the
patch the analytic centre was taken on the empty side and the walked
fillet built a shape that is not valid, larger than the body (459.08 mm3
for 432.50); with it valid, 1.187 taken away, as on the file's own state.
MitCad: cli.f3d_reported_start_face_joins (the link's Fillet3 parametric).
The before/after proof (`tools/occt-port-proof.py 3887`) is still to run.

## 3876

[3876-chfi3d-rim-chamfer-with-the-notch-before-a-torus-seam.patch](../opencascade/3876-chfi3d-rim-chamfer-with-the-notch-before-a-torus-seam.patch)

Test: geometry/tests/port/p3876-half-torus-rim-chamfered-with-the-notch-before-the-seam.cpp
(ctest geometry.port.3876), OCCT alone: the upper half of a torus of 1.8
and 0.6 with a notch of 0.07, 0.3 deep, on its outer rim, its near side
1e-5 or 1e-3 clear of the torus' seam on the seam's negative side (the
rim's chain starting with its short piece from the notch to the seam's
vertex); the flat face's outer loop chamfered 0.06 across and 0.12 down
the torus with the notch 1e-5 before the seam, and 0.12 across and 0.06
down, and 0.06 across and 0.12 down, with the notch 1e-3 before it: one
valid solid each, its volume within 1e-4 of the same body's with the notch
1e-3 past the seam.

In the OCCT lab (case 3876-half-torus-rim-chamfered-with-the-notch-before-
the-seam, on dev's chain with 3814 and 3784 before this patch): without
the patch the three rows above fail ("compute of chamfer failed", the
corner of two stripes at the notch's vertex beside the seam); with it
every row is one valid solid, 6.3402 with 0.12 across and 6.3369 with 0.06
across, as with the notch past the seam. Of the lab's shared set (185
cases) the 3782 case's row with the notch 1e-5 before the seam chamfered
0.06 across changes from failed to valid (6.3369); the 3756 and 3784 cases
are unchanged (S3204's row valid); nothing else changes but
3638-offset-arc-join-volume, the offset case that varies run to run (its
edges' order and its volume in the fifth digit, as noted under 3782; run
again on the same build its edges came in another order again). OCCT's
blend and chamfer groups against the chain without the patch (754 cases):
nothing fixed, broken or changed; 670 the same, 37 failing in both, 47
skipped. Again on dev's chain with 3844, 3816 and 3843 added before this
patch: the shared set (186 cases) differs in the same two cases only, and
3816-small-torus-rim-consuming-a-notch-edge-at-the-seam is valid in every
row.

How it was traced (`MITCAD_TRACE_FILLET_WALK`, the failure's kind and
vertex, and temporary prints of the join and of the walk's steps): the
rim's stripe is walked in two pieces split where its contact on the torus
crosses the seam, the end piece E from the notch's near vertex to the seam
(w -2.1e-5 to 0.00101) and P from the seam round the rim to the notch's
far vertex (to w 14.9397). WalkedAcrossSeamAtEnd (port patch 3304) walks P
and E again as one, from P's far end back to E's end, on the torus made
unbounded over [lo, lo + T], lo = -0.0293 there. BRepLib_MakeFace gives
that face the range [T - 0.0293, 2T - 0.0293]; the start, at u = T -
0.0587, lay outside it, every step back (from 0.37 down to 3.6e-4) was
classified out of the face and halved, and the walk was corrected onto
the face's boundary at w 15.0112, a notch's width past P's end the other
way. The join was given up, and the corner of the rim's stripe with the
notch edge's stripe at the notch's near vertex (Corner_Two) failed. With
the notch past the seam, P starts at the notch and lo is 0.0293: the same
join walks forwards in 42 points. The row with the notch 1e-5 before the
seam chamfered 0.06 across failed at the same corner and builds with the
same change.
The before/after proof (`tools/occt-port-proof.py 3876`) is still to run.

## 3863

[3863-chfi3d-rounding-end-past-a-narrow-ledge-capped.patch](../opencascade/3863-chfi3d-rounding-end-past-a-narrow-ledge-capped.patch)

Test: geometry/tests/port/p3863-rounding-end-past-a-narrow-ledge.cpp
(geometry.port.3863), OCCT's fillet alone: a plate (x from -6 to 6, y from
-0.81 up, z from 0 to 10) with a bore of radius 3.59 about the z axis and,
above z = 7.4, a wider opening |x| < 3.59, -3 < y < 0, which leaves a
ledge 0.093 wide at the face y = -0.81 on each side; the two straight
edges between that face and the bore rounded with 0.1 (reach 0.126). With
upright walls and with the left wall leaning over its ledge at 45 degrees:
one valid solid, four faces more (the roundings and a cap at each top),
the volume taken away that of the same rounding on the plate cut off at
z = 7.4 within 1e-5. A wider ledge (radius 3.30, the face at y = -1.10:
0.189) and a rounding of 0.05: valid, two faces more, the same volume.

In the OCCT lab (case 3863-d-bore-ledge-narrower-than-the-rounding): without
the patch the narrow rows are valid but two faces fewer and take 1.005213
(upright walls) and 1.174370 (leaning wall) times the reference volume:
the contact on y = -0.81 was walked on up the plate and the end cut with
the faces round the corner, a groove up to the plate's top. With it: four
faces more, 1.000000 both; the wider ledge and the smaller rounding are
unchanged (valid, two faces, 1.000000). The reported knob's body before
Fillet1 (the import's own state at a shaft of 7.08 mm, its two edges
rounded with 0.1): not valid (open, unorientable) without the patch; with
it one valid solid, four faces more, 0.0505098 taken away. Of the lab's
shared set (185 cases) only this case differs, and
3638-offset-arc-join-volume, an offset case whose edges' order varies from
run to run. OCCT's blend and chamfer groups against the chain without the
patch (754 cases): nothing fixed or broken, 670 the same, 37 failing both
ways, 47 skipped. (A first version that took any face rising past the
ledge broke blend complex F3: a concave rounding of 10 meeting a step 5
high, whose region past the step is empty; the cap now needs the
contact's end under the face beyond the ledge, and F3 is as before.)
MitCad: the knob imported with the patch (its own sizes) is parametric in
all 26 items with no fallback; the larger shaft's rebuild is
cli.f3d_reported_linked_sketch_curves's (the bundle's run).
Run again on the chain with dev's later patches (up to 3816, the shared
set then 186 cases): the same numbers, the same two cases differing, and
the same groups result.
geometry.suite.fillet_results, test_rounding_carried_across_a_notch: the
D's top rim arc rounded with 0.3 alone up to the rim's notch (0.1 deep, its
wall's edge with the top 0.1 long, the contact 0.3 in from the rim, past
the notch's inner end) was expected not valid and is now one valid solid,
two faces more (the rounding and a cap in the wall's plane), the volume
that of the D's whole arc rounded on the arc's side of the wall's plane
and the notched body unchanged on the other, within 1e-8; the test checks
that now. Lab case 3863-d-rim-rounding-ending-at-a-notch: before not valid,
after valid, the volume ratio 0.999999997 (the shared set then 190 cases:
only the two 3863 cases and 3638-offset-arc-join-volume differ).
Patch 3781 (ChFi3d_Builder.cxx) came into the chain before 3863 after these
lab runs; 3863 applies after it unchanged.
The before/after proof (`tools/occt-port-proof.py 3863`) is still to run.

## 3897

[3897-breptools-mirror-copy-wires-in-reverse-order.patch](../opencascade/3897-breptools-mirror-copy-wires-in-reverse-order.patch)

Test: geometry/tests/port/p3897-mirror-of-a-boss-notched-to-its-rim.cpp
(ctest geometry.port.3897), OCCT alone: a block (x 5 to 16, y -7.5 to 0,
z -3 to 3) with a boss below it, a circle of radius 1.425 about (12, y, 0)
starting at -z extruded 1.5 down, joined, notched by the plane through
(13.425, -7.5, 0) with the normal (0.538, -0.843, 0), whose ellipse meets
the boss's rim at one point tangent to it, and the faces of one surface
merged (ShapeUpgrade_UnifySameDomain): the boss's side is one face whose
wire passes that point twice and goes up and down the seam. The body
mirrored in the planes x = 0, y = 0 and z = 0 (BRepBuilderAPI_Transform,
geometry copied): valid, the body's volume; joined with its mirror image
in y = 0: valid, one solid, twice the volume. In the OCCT lab (case
3897-mirror-of-a-boss-notched-to-its-rim, the same body in DRAW): without
the patch the three mirror images and the join were not valid
(BRepCheck_UnorientableShape on the boss's face, BRepCheck_NotClosed on its
wire), with it all valid. The same body's boss face merely given the
reversed orientation is refused by the checker with and without the patch
(its walk depends on the end it begins at; no transform makes that face).
Of the lab's shared set (192 cases) only this case differs and
3638-offset-arc-join-volume, whose edge order varies from run to run.
OCCT's heal and draft groups (2852 cases, ShapeCustom's and the draft's
modifications run through BRepTools_Modifier) are the same with and
without the patch (1741 alike, 55 failing both ways, 1056 skipped).
The reported chain link's body (the replay's, before and after its
rounding of mitcad#3887), in DRAW: mirrored in x, y or z not valid without
the patch, valid with it; joined with its mirror image valid, one solid.
MitCad: cli.f3d_reported_start_face_joins (the link's Combine1 joins its
mirror image; 23 of 23 items parametric).
The before/after proof (`tools/occt-port-proof.py 3897`) is still to run.

## 3939

[3939-chfi3d-bevel-consuming-a-short-edge-between-converging-edges.patch](../opencascade/3939-chfi3d-bevel-consuming-a-short-edge-between-converging-edges.patch)

Test: geometry/tests/port/p3939-bevel-consuming-a-short-edge-between-converging-edges.cpp
(ctest geometry.port.3939), OCCT's chamfer alone: a prism 20 high over a
triangle whose 60-degree apex is cut off by an edge 1 long (the tip), the
top's whole loop chamfered d across the top and d/2 down. At d = 0.5, 0.8,
0.9, 1, 2 and 4 one valid solid of 10 faces whose volume is the exact
construction's within 1e-6 (the prism cut by the half-spaces of the four
bevel planes, made with BRepPrimAPI_MakeHalfSpace and common), the top
keeping 3 edges where the tip's bevel is consumed (d > 0.866) and 4 where
not. Without the patch d = 0.9, 1, 2 and 4 fail: the corner at the tip's
second vertex finds no point where the traces meet within the tip's
contact, which the first corner cut at or past that point.

The patch: PerformTwoCornerbyInter looks once more with a one-piece
stripe's straight trace taken on past its far end, and notes the stripe
where the traces meet there; after the corners, Compute cuts the tip's
corner curves at the point where the three bevels meet, ends the long
bevels' contacts on the top where they cross, leaves the tip's contact on
the top a degenerated edge, and adds the long bevels' common edge from
that crossing down to the three bevels' point once the stripes are in the
DS. A noted stripe the pass does not consume makes its corner fail, as
before.

In the OCCT lab (case 3939-consumed-tip-prism-chamfer-exact-volume, chamf
and mitcadchamfends at d = 0.5 to 4, also 0.86 and 0.87 beside the
threshold, which failed before as well): every d one valid solid whose
volume is the exact construction's (within 1e-10 in the probes). The
shared set's 197 cases: 3 differ, this one and
3780-truncated-tip-prism-chamfer-consuming-the-tip (failed to valid) and
3638-offset-arc-join-volume (its edge order varies from run to run).
OCCT's blend and chamfer groups: 670 the same, 37 failing with and
without the patch, 47 skipped, none fixed, broken or changed. The offset
groups were not run: the patch changes ChFi3d only, which the offsets do
not call.

Left as before (recorded in the lab case): an asymmetric tip (outline
-40,0 / 50,0 / 1.2,90 / 0.1,90.6) builds at d = 0.86 and 0.87 but fails at
1.5: the left edge's contact on the top starts past the right edge,
outside the top face, and SplitKPart splits that stripe into three
pieces, the first degenerated at the vertex, so PerformFilletOnVertex
takes the corner as degenerated and throws before any corner is made.
The same loop rounded (0.5, 1, 2) is invalid with and without the patch.
The curved case of the stress item (a rim's bevel walked over a torus)
needs curved traces and walked pieces.
The before/after proof (`tools/occt-port-proof.py 3939`) is still to run.

## 3936

[3936-chfi3d-rounding-where-its-wall-closes-to-zero-height.patch](../opencascade/3936-chfi3d-rounding-where-its-wall-closes-to-zero-height.patch)

Test: geometry/tests/port/p3936-cap-rounding-past-a-wall-closing-at-a-corner-rounding.cpp
(ctest geometry.port.3936), OCCT alone: a block 20 x 24 x 20, its bottom
corners along y rounded with 1, two tongues beyond y = 13 with a slot
between them (x 9 to 12), each tongue's corner at the slot rounded with 7
down onto the cap (tangentially at x = 2, and at x = 19 on the corner
rounding's own tangent line), built from three prisms of their sections,
joined and the faces of one surface merged; also mirrored in x = 10 (the
geometry copied). The cap's edge along the wall y = 13 rounded with 2, as
MitCad rounds it (StopChainsAtTurns, CarryChainsAcrossNotches) and plainly:
one valid solid each, 10.806 taken away (the reported design's stored
result takes 10.80 on each such cap), and at both ends one edge from
y = 11 to 13 on the end's line (the corner rounding's edge with the grown
rounding of 7, and at the other end the rounding of 7's edge with the cap).
MitCad: cli.f3d_wall_closing_rounding (the reported design by its content
id: every item parametric, the replay matching, Fillet5 verified).

In the OCCT lab: case 3936-cap-rounding-past-a-wall-closing-at-a-corner-rounding
(the test's body in DRAW): without the patch all four roundings (as built
and mirrored, mitcadblend and blend) not valid, 1.13 taken away, 16 faces;
with it all valid, 10.8065 taken away, 15 faces. Case 3912-cap-edge-pieces
(the reported body before Fillet5): without the patch the six pieces on
both caps not valid, 25477.69 (the body 25417.62); with it valid,
25396.0100 (the file's 25396.024), each cap and each piece alone valid
too. The lab's shared set (196 cases): only 3912-cap-edge-pieces differs
and 3638-offset-arc-join-volume (an offset, its edge order varies from run
to run). OCCT's blend and chamfer groups: 670 the same, 37 failing with
and without the patch, 47 skipped, none fixed, broken or changed.
The before/after proof (`tools/occt-port-proof.py 3936`) is still to run.

## 3880

[3880-brepoffset-faces-met-at-a-vertex-moved-apart-get-their-edge.patch](../opencascade/3880-brepoffset-faces-met-at-a-vertex-moved-apart-get-their-edge.patch)

Test: geometry/tests/port/p3880-offset-faces-met-at-a-vertex-moved-apart.cpp
(ctest geometry.port.3880), OCCT alone: the outer half of a printed hinge
(a plate x 0..40, y 0..20, z 0..8 with a knuckle about x = 0, z = 8: a disc
of radius 8 and a wedge down to the bottom between lines tangent to it at
55 degrees; the knuckle's profile cut out of y 0..10; a pin hole of radius
4 at y = 10 tapered 35 degrees to y = 14; the faces of one surface merged),
whose flat top and knuckle end face meet only at (8, 10, 8). Offset with
BRepOffset_MakeOffset (Skin, sharp joins, tolerance 1e-6, without the
complete intersection, as MitCad's Offset Face), the end face and the pin
hole's end moved by `end`, the cut's wedge side and cylinder by `cut`:
(-0.3, -0.3) as the reported stand's OffsetFace1, the same on the body
mirrored in y, (0.3, 0.3), (-0.3, 0.3) and (0, -0.3): valid, one shell of
12 faces, every vertex within 1e-5, the top of six edges, one of them 0.3
long through the step's middle; (-0.3, 0): the top's edges stay in line,
five edges, no step. In the OCCT lab (case 3880-hinge-step, the same body
in DRAW) without the patch every moved case but the last is valid with a
vertex of 0.225 tolerance and the top of five edges, no step edge; with
it every vertex 2e-7, six edges, the step 0.3000, the volumes the same
(7235.538, mirrored the same, 7386.151, 7291.476, 7285.059; the end alone
7263.465 both ways). Of the lab's shared set (188 cases) only this case
differs, and 3638-offset-arc-join-volume, whose edge order varies from run
to run. Rebased after 3527's second round (its condition on tangent
sections across vanished faces next to the tip image's) and applied last
in the chain: the same results, and of the shared set (now 202 cases)
again only these two differ. Rebased once more onto 3991 (its declaration
of the edges toward faces put aside beside this patch's map of vertices)
and applied after it: the same results, the shared set (226 cases) again
only these two, the offset groups as below. A first version without the check that both faces' edges meet the
new edge (StepBetweenImages) turned 2457-shell-roundings-offset from an
invalid result into none (untrimmed edges at a front corner far from the
moved faces); with it that case is as without the patch. OCCT's offset
groups against the chain without the patch: nothing fixed or broken (681
the same, 131 failing both ways, 1193 skipped; after the rebase 682 the
same, 130 failing both ways, 1193 skipped; offset/shape_type_a/A1, the
3638 case's body offset by one value for every face, which this patch
leaves alone, a changed volume at vprops' default precision, OK both ways).
MitCad: cli.combine_join_flat_seams_reported (the reported stand rebuilt:
the top of each body one face after Mirror1, Combine2 and Combine3).
The before/after proof (`tools/occt-port-proof.py 3880`) is still to run.
DRAW groups for this patch: `offset` (it changes TKOffset's
BRepOffset_Inter2d, BRepOffset_Inter3d and BRepOffset_MakeOffset only).
Its new code runs only in BRepOffset_MakeOffset with offsets of their own
on faces (SetOffsetOnFace) and not every face planar; otherwise the map of
vertices stays empty and is not passed on. In MitCad that is Offset Face
(`move_faces`) and Shell or Thicken with thicknesses of their own
(`faceops.cpp`, `shell_cavity.cpp`); fillets, chamfers and the other
dressups do not reach it. OCCT's TKFillet does not link TKOffset (TKOffset
depends on TKFillet), so no rounding of BRepFilletAPI_MakeFillet changes
with this patch.

## 3711

[3711-chfi3d-end-across-a-tangent-seam-of-the-end-faces.patch](../opencascade/3711-chfi3d-end-across-a-tangent-seam-of-the-end-faces.patch)

Test: geometry/tests/port/p3711-end-across-tangent-swept-skins.cpp (ctest
geometry.port.3711), OCCT alone: an arc of radius 25 sqrt(2) extruded 11,
a piece of its circle swept (binormal x) along a cubic leaving the arc's
middle tangentially along the extrusion's line and bending away from the
circle's centre, the two sewn at 0.01 and thickened 4 to either side (the
skin offset with the intersection join); each of the two edges where the
wall on the arc's free edge meets the wall on the sweep's side rounded with
6: every edge's 3D curve within 0.01 of its curves on its faces (exactly,
BRepLib_ValidateEdge), one solid. In the OCCT lab (case
3711-thickened-sweep-wall, the same chain in DRAW, the gaps by xdistef):
without the patch the largest gaps are 0.4602 and 2.5755 (thickened 4) and
0.4602 and 0.4563 (thickened -4), edge tolerances up to 6.04; with it
0.0034, 0.0037, 0.0057 and 0.0062. The same chain along two arcs (the
reported clean case) gives 0.00002 at most either way. Applied to every
growth of a face at a blend's end, the C3 extension made the lab's
fin-end-strips an invalid body (volume -6.3e7); limited to faces going on
tangentially into the face of the contact's arc, that case is the
reference's. Of the lab's shared set (163 cases) only
3711-thickened-sweep-wall differs (as above), and
3638-offset-arc-join-volume, whose edge order varies from run to run (no
fillet in it). OCCT's blend and chamfer groups against the chain without
the patch: 670 the same, 37 failing both ways, 47 skipped, none fixed,
broken or changed. The results of the spline chain fail DRAW's checkshape
on the grown faces' wire orientation, with and without the patch (the
two-arc chain's are valid).

The MitCad test is geometry.fillet_thickened_sweep_wall
(geometry/tests/test_fillet_thickened_sweep_wall.cpp): the reported chain
through the geometry facade (Extrude1, Sweep2 along the spline and along
two arcs, Stitch2, Thicken2 4 mm either side, Fillet1 6 mm on each wall
corner), every step's edges within 0.01 mm of their faces, Fillet1 one
valid solid. On the reporter's design itself (mitcad#3986):
cli.fillet_thickened_sweep_reported (tools/cli/fillet-thickened-sweep-reported-test.cmake,
skipped without the private test files) opens it, measures every edge of
Thicken2's body, of Fillet1's result and of a 6 mm chamfer on the same
edge (Fillet1 suppressed) with test_probe_edge_curve_gaps
(geometry/tests/probe_edge_curve_gaps.cpp, BRepLib_ValidateEdge's exact
method), each within 0.01 mm and one solid, and Fillet1 and the chamfer
valid by MitCad's check_geometry. PerformIntersectionAtEnd is
ChFi3d_Builder's, so the chamfer (ChFi3d_ChBuilder) goes through the
patched growth as the rounding (ChFi3d_FilBuilder) does.

## 3965

[3965-chfi3d-consumed-short-edge-beside-a-contact-starting-outside-the-face.patch](../opencascade/3965-chfi3d-consumed-short-edge-beside-a-contact-starting-outside-the-face.patch)

Test: geometry/tests/port/p3965-consumed-tip-beside-a-contact-starting-outside-the-face.cpp
(ctest geometry.port.3965), OCCT's chamfer alone: patch 3939's asymmetric
tip, a prism 20 high over the outline -40,0 / 50,0 / 1.2,90 / 0.1,90.6,
the top's whole loop chamfered d across the top and d/2 down, and the
outline mirrored. At d = 1.2 (the left side's contact on the top starting
past the tip's edge, which built before), 1.5, 2 and 3, mirrored at 1.5 and
3: one valid solid of 10 faces whose volume is the exact construction's
within 1e-6 (the prism cut by the half-spaces of the four bevel planes).
Without the patch d = 1.3 to 3 fail.

The cause: from d = 1.5 the left side's contact on the top starts past the
right side's edge, outside the top face. SplitKPart gives one piece whose
contact on the top starts on the right side's edge; the chain cut at a
chamfer's end (ChFi3d_KPartCutChainToEnd, a contact leaving its face into
faces that do not reach the end) then cut the left bevel by the right side
and the tip's side up to a point at the vertex, though their own bevels cut
those faces back there: three pieces, the first degenerated at the vertex,
and the corner there failed before any corner was made. The patch: no
chain cut where the edge the contact leaves its face across is blended by
another stripe; the piece stays one, and patch 3939's corners and its pass
for a consumed stripe make the tip.

In the OCCT lab (case
3965-consumed-tip-beside-a-contact-starting-outside-the-face: chamf and
mitcadchamfends at d = 0.5, 0.87, 1.2, 1.3, 1.5, 2, 3, 4 and 6, the mirrored
outline at 1.5 and 3): every d up to 3 one valid solid whose volume is the
exact construction's; before the patch 1.3 to 3 failed. The shared set's
200 cases: 3 differ, this one,
3939-consumed-tip-prism-chamfer-exact-volume (its asymmetric tip at 1.5,
failed to valid and exact) and 3638-offset-arc-join-volume (its edge order
varies from run to run). OCCT's blend and chamfer groups: 670 the same,
37 failing with and without the patch, 47 skipped, none fixed, broken or
changed. The offset groups were not run: the patch changes ChFi3d only.

Left as before: the asymmetric tip at d = 4 and 6 fails at the two-bevel
corner at the tip's first vertex, where the right bevel's and the tip
bevel's traces on the top meet only outside the top, past the left
side's edge. The curved case of the stress item (mitcad#3780's S4926, the
lab lines loop-12 of 3780-rounded-cylinder-notch-short-sides-by-size and
back53-loop-12 of 3756-rounded-cylinder-loop-round-a-notch-chamfered and
3780-rounded-cylinder-notch-chamfered-to-the-edges-ends), retried with
this patch: it still fails, as before. The first point that fails: the
two-bevel corners at both ends of each of the notch's short sides (0.54
long, at the rim's tangent edge and at the back). With the bevel 12 wide
the side's contact on the top lies wholly past the rim's tangent edge
(x = 19 from the notch's middle at y = 53 to 53.54, radius 56.3 to 56.7
against the tangent edge's 54), so the consumed side has no trace on the
top for patch 3939's look past a far end, and the rim's trace (a circle of
radius 42, its bevel walked over the plane and the rounding's torus) and
the back's (the line y = 41) cross at x = 9.1, past the back's ends at
x = 7, outside the ranges patch 3939's pass needs. What it needs: a
consumed stripe with no trace on the common face, its neighbours' traces
taken on past an end up to where they cross, one of them curved and on a
walked stripe (mitcad#3983, with the asymmetric tip at 4 and 6).

## 3983

[3983-chfi3d-consumed-short-edge-whose-neighbours-traces-cross-outside-the-face.patch](../opencascade/3983-chfi3d-consumed-short-edge-whose-neighbours-traces-cross-outside-the-face.patch)

Test: geometry/tests/port/p3983-consumed-tip-whose-neighbours-traces-cross-outside-the-face.cpp
(ctest geometry.port.3983), OCCT's chamfer alone: patch 3939's asymmetric
tip of patch 3965, a prism 20 high over the outline -40,0 / 50,0 / 1.2,90 /
0.1,90.6, the top's whole loop chamfered d across the top and d/2 down,
and the outline mirrored. At d = 4 and 6, each outline: one valid solid of
10 faces whose volume is the exact construction's within 1e-6 (the prism
cut by the half-spaces of the four bevel planes). Without the patch all
fail.

The cause: at d = 4 and 6 the right side's and the tip's traces on the top
both leave the top across the left side's edge (the right one's at its end
at the tip's first vertex, the tip's at its far end) and meet only outside
the top. The two-bevel corner at that vertex found no crossing: patch
3939's look past a far end takes only the tip's trace on. The patch: where
that look finds nothing and the other trace is a line too, it is taken on
past its end at the vertex as well, for a second look; the corner is made
at the crossing outside the top and patch 3939's pass consumes the tip's
bevel. The corner at the tip's other vertex then threw: the tip's contact,
cut past its far end by the first corner, has its range turned round, and
ChFi3d_ComputesIntPC built its look-about stretch from the signed span;
it now takes the span's length.

In the OCCT lab (case
3983-consumed-tip-whose-neighbours-traces-cross-outside-the-face: chamf and
mitcadchamfends at d = 4, 5 and 6, the outline and its mirror image): every
line one valid solid whose volume is the exact construction's; before the
patch all failed. The shared set's 202 cases: 3 differ, this one,
3965-consumed-tip-beside-a-contact-starting-outside-the-face (its
asymmetric tip at 4 and 6, failed to valid and exact) and
3638-offset-arc-join-volume (its edge order varies from run to run).
OCCT's blend and chamfer groups: 670 the same, 37 failing with and without
the patch, 47 skipped, none fixed, broken or changed. The offset groups were
not run: the patch changes ChFi3d only.

Left as before: the curved case of the stress item (mitcad#3780's S4926,
the lab lines loop-12 of 3780-rounded-cylinder-notch-short-sides-by-size
and back53-loop-12 of 3756-rounded-cylinder-loop-round-a-notch-chamfered
and 3780-rounded-cylinder-notch-chamfered-to-the-edges-ends), retried with
the patch: unchanged, the corners at both ends of each notch side fail. It
is another configuration: the side's bevel is one piece on the rim's torus
and the side wall, with no piece on the top. At the side's vertex on the
tangent edge the common face of the side's and the rim's bevels is the
torus, where the side's contact (from the tangent edge down to 55 degrees)
and the rim's (the iso-line at 30 degrees) do not meet; at the side's
vertex on the back the side's and the back's bevels share no face. What
it needs: a construction for a consumed bevel that lies wholly off the
face its neighbours share (mitcad#3989).

## 3972

[3972-chfi3d-chamfer-free-end-at-a-cut-breaking-its-loop.patch](../opencascade/3972-chfi3d-chamfer-free-end-at-a-cut-breaking-its-loop.patch)

Test: geometry/tests/port/p3972-chamfer-free-end-at-a-cut-breaking-its-loop.cpp
(ctest geometry.port.3972), OCCT's chamfer alone, as MitCad's chamfers
(tangent chains stopping at turns): the stress corpus' notched hole
items' body (mitcad#3558: the closed spline outline of 30 extruded 25,
holes of 3.2 at x = -26.8, the one at y = -4.8 breaking the outline, a
square notch of 3.8 on the top's +y edge) chamfered 3.2 across the top
and 1.6 down on the items' resolved edge sets (the outline's lower piece
and the notch's edges) and the ticket's others (the lower piece alone,
the upper left piece alone and with the notch): each refused at a corner
whose message is "the bevel runs on past the wall of the cut it ends at";
the whole loop one valid solid. The same body with a box cut breaking the
outline instead of the hole: the lower piece with and without the notch
and the upper left piece refused, the lower piece at 1.0/0.5 one valid
solid. A block 60 x 40 x 25 whose +y top edge a hole of 3.2 breaks: 3.2
refused, 1.0 one valid solid. The block with a notch whose plane wall is
square to the edge, leans away from the bevel or back over it, chamfered
3.2/1.6 and 1.0/0.5 up to the notch: one valid solid equal to the exact
construction (the block less the notch less the bevel's wedge on its side
of the wall's plane) within 1e-3 mm³. Without the patch the refused ones
give invalid shapes (the upper left piece's of volume 0) or fail at a
corner whose message names no cause ("Trying to intersect with NULL
face"). geometry.chamfer_end_past_cut_wall checks MitCad's message for
the block's hole: "the bevel is wider than the cut it ends at reaches
into the face beside it, so the cut's wall cannot end it; ...".

In the OCCT lab (case 3972-chamfer-free-end-at-a-cut-breaking-its-loop,
those bodies with mitcadchamfsel): the holed and boxed partial loops and
the block's hole at 3.2, invalid before (7) or failed without a cause
(2), are refused; the whole
loops, the narrow bevels and the block's plane walls are as before. The
shared set's 202 cases: one other differs,
3638-offset-arc-join-volume (its edge order varies from run to run).
OCCT's blend and chamfer groups against the chain without the patch (754
cases): 670 the same, 37 failing in both, 47 skipped, none fixed, broken
or changed. Checked again on the chain after 3916 was taken out of it
(mitcad#3951) and 3936, 3879, 3711, 3965 and 3983 came in: the same
results for this case, the shared set's 208 cases differ only in this one
and 3638, and the groups are unchanged (670 the same, 37 failing in both,
47 skipped). Two earlier forms were dropped on what these showed: a
refusal at any plane wall whose plane the contact meets past the wall's
end refused 3781's spline rim and notch back (the back's chamfer meets
the rim's past the notch's short sides) and 13 to 22 of OCCT's chamfer
sequence cases (an earlier bevel's face as the face at the end); the
patch now asks for a chain on a free-form edge, no other chamfer ending at
the wall's far vertex, and a cut that leads back to the chain's face's
surface along the other face's boundary.

Not done (the ticket's first wish): making such an end build. A hole's
wall meets the bevel's contact on the top nowhere when the bevel is wider
than the hole reaches, so it cannot cut the bevel off. For the box cut,
the lower piece's end piece was walked again with the side's surface
unbounded up to three times the distance to the wall's plane along the
contact's tangent: the contact, following the cut-away outline, stays on
the bevel's side of the box's inner wall (x = -27.5 to -27.9 against
-28), so the wall's plane does not close the bevel either; forcing 3863's
cap on such a walk made the narrow bevel (1.0/0.5), valid without it,
invalid. A straight edge ending at a plane wall builds already (3863).

## 3818

[3818-bopalgo-removefeatures-trims-and-retry-stopped-by-a-user-break.patch](../opencascade/3818-bopalgo-removefeatures-trims-and-retry-stopped-by-a-user-break.patch)

Test: geometry/tests/port/p3818-defeaturing-trims-stopped-by-a-user-break.cpp
(ctest geometry.port.3818), OCCT alone: port patch 3708's wedge (radius
120, corners rounded with 10, 20 thick), its top outline rounded with 10,
then its bottom outline with 9.99, and the six strips 0.01 high that
leaves removed by `BRepAlgoAPI_Defeaturing` with a progress indicator that
asks for a break 20 s in: the removal returns within 30 s of the break,
stopped. Before the patch the trims of the grown faces ran their general
fuse without the range: in the OCCT lab no break was asked for 81.2 s
while the sixth face was trimmed (from 16.9 s to 98.1 s), so the removal
returned about 78 s after the break. With the patch a break 60 s in was
answered at 67.3 s; the longest stretch left is one edge-face intersection
against a spindle torus's piece (up to 14 s), and the rebuilding's
face-face intersection of those pieces asked nothing for over 500 s
(mitcad#3973). MitCad no longer hands these strips to the defeaturing
(mitcad#3973: strips beside a spindle torus stay), so
geometry.fillet_wedge_cancel's strip-removal case checks only that the
removal returns at once.
OCCT's own DRAW groups blend, chamfer and boolean in the OCCT lab, against
the chain without the patch: 3975 cases the same, 0 fixed, 0 broken, 0
changed, 39 failing in both, 833 skipped in both (their data not there;
boolean/removefeatures: 27 the same, 31 skipped). The lab's shared case
set was not run: the patch only gives ranges to steps that ran without
them, which changes nothing without a user break.
The before/after proof (`tools/occt-port-proof.py 3818`) is still to run.

## 4019

[4019-breptools-bopalgo-seam-vertex-met-within-its-tolerance-on-the-face.patch](../opencascade/4019-breptools-bopalgo-seam-vertex-met-within-its-tolerance-on-the-face.patch)

Test: geometry/tests/port/p4019-loop-closed-at-a-seam-vertex-within-its-tolerance.cpp
(ctest geometry.port.4019), OCCT's face builder alone: a face built from
scratch on a surface of revolution of a Bezier profile (radius 17.5 at the
bottom to 2.4 at the top), its wire along the bottom, up the seam, back
along the top in two edges (split at u = 3 pi / 2) and down the seam; the
top edges meet the seam's top vertex (tolerance 1e-4) at u = -2e-5 and
2 pi - 2e-5. BOPAlgo_BuilderFace on the face's edges in every order: one
valid face holding the face's area; with a closed section loop inside the
face (a radial hole) in both orientations: two valid faces holding it,
no warning. Before the patch the outer loop was taken for a hole (the
wire explorer stopped at the seam vertex, so IntTools_FClass2d never
found the wire's orientation) and, in the orders that start at the seam
vertex, not closed at all.

The cause, found on the reported design (mitcad#4019, a turned part whose
axial hole's rim at the tip is rounded with 1, then a radial hole of 1.5
cut through the wall): the cut's operands, dumped from the import, are
valid (checkshape, bopcheck); the general fuse kept only the tool's
pieces, and the solid builder left all of the body's faces out (the
rounding's two contact edges on the revolved face were in one face only:
the split revolved face had lost its outer piece). The face builder had
made the outer loop, but IntTools_FClass2d called it a hole:
BRepTools_WireExplorer compared the 2D points at the seam vertex
(u = -2.08e-5 against the seam's 0, 5e-5 mm at radius 2.42) with
2 x UResolution(1e-4) = 2e-6, which GeomAdaptor_SurfaceOfRevolution gives
as Precision::Parametric. With the explorer fixed alone the cut still gave
nothing: the wire splitter, whose walk came back to the vertex at
-2.08e-5 after leaving it along the seam, found no way on (its closure
check compares u with the same resolution). A copy repaired by ShapeFix
(which adds edges of 5e-5 mm across the gap) was cut right before the
patch, and is cut the same with it.

In the OCCT lab (case 4019-rim-fillet-at-a-turned-tip-then-a-radial-cut:
three Bezier profiles revolved, the seam turned to +y, an axial hole of 2
through the tip, its rim (two edges) rounded with 1 by `blend`, a radial
hole of 1.5 at z = 57): before the patch each cut gave no solid (the
whole body lost), with it one valid solid each, 23.5 to 23.9 mm3 taken
out. The dumped operands of the design: one valid solid of 15 faces,
5.5 mm3 taken out (before: none, also with a fuzzy value of 1e-5 to
1e-3). The shared set's 216 cases: 3 differ, this one,
3638-offset-arc-join-volume (its edge order varies from run to run) and
3739-notched-plate-times (the reference's run was cut off before its
chamfer step; the slot's chamfer line equals every stored reference's).
OCCT's own DRAW groups boolean, blend and chamfer against the chain
without the patch: 3975 cases the same, 0 fixed, 0 broken, 0 changed,
39 failing in both, 833 skipped in both.

Second round: the first version's wire explorer searched with the
vertex's local room at once. The explorer takes the edge of the smallest
angle among those within its room, so a wider room could change the
choice at a vertex where the wire's own room already found an edge. The
local room is now used only as a second search, where the wire's room
finds no edge; the wire splitter's closure was already used only where
Path finds no way on. (A bundle's corpus check had two reported designs
failing; in the import lab both come in the same with and without the
patch, so the patch was not their cause.) With this version: the dumped
operands are again cut to one valid solid of 15 faces (5.5 mm3 taken
out) and the 4019 case is fixed as before. The shared set's 241 cases:
3 differ, this one, 3739-notched-plate-times (the reference's run cut
off, as above) and 4026-side-hole-after-tip-rounding (fixed: one valid
solid of 15 faces where it gave none). OCCT's groups boolean, blend and
chamfer against the chain without the patch: 3975 cases the same, 0
fixed, 0 broken, 0 changed, 39 failing in both, 833 skipped in both.

The test's own setup (geometry.port.4019 crashed in a bundle): the seam
edge's pair of curves, given with BRep_Builder::UpdateEdge, takes its
range from the edge's 3D curve, which the edge did not have yet. The
curves kept the unbounded lines' range, and building the seam's 3D curve
over it crashed (shown in DRAW). The test sets the seam's range again.

## 3739

[3739-chfi3d-seam-and-notch-edge-as-one-boundary-at-a-pieces-end.patch](../opencascade/3739-chfi3d-seam-and-notch-edge-as-one-boundary-at-a-pieces-end.patch)

Test: geometry/tests/port/p3739-notched-plate-top-loop-at-the-closing-point.cpp
(ctest geometry.port.3739), OCCT alone: the 1 mm spline plate of p3172
(closing at (500, 0), its side closed but not periodic) with a notch (a
cylinder of 0.24 from z = 0.5 to 1) whose near side is 2e-5 and 1e-4 from
the closing point (the stress corpus' S0535/S7922 and S5996/S7772); its top
loop rounded 0.28 and chamfered 0.4 across, 0.2 down, as MitCad builds
them: one valid solid each, and in boxes 6, 2 and 1 across about the notch
from z = 0.55 up the plate's dressup less the notch (at the 1e-4 place) to
1e-5, where the boxes' commons are made (booleans of these bodies near the
seam are not reliable: the notched body has a vertex of the notch's floor
1e-4 from the seam with a tolerance of 0.0019).
In the OCCT lab (case 3739-seam-and-notch-edge-one-boundary): without the
patch all four fail (the walk past the seam drags); with it one valid
solid each; the rounding at the 2e-5 place 7.702894, 0.823296 and 0.173783
mm3 in the three boxes, the plate's rounding less the notch at the 1e-4
place the same; the chamfer 7.568014, 0.782528 and 0.156373, the plate's
chamfer less the notch the same (the boxes' commons of the results at the
1e-4 place come out empty). The hollowed plate's top loop rounded 0.1
(S8631) gives an invalid solid (MitCad refuses it, as before).
Of the lab's shared set (162 cases) besides that case 3433-rim-sliver-
between-seam-and-notch differs (its plate's four dressups at the closing
point now valid solids), 3459-drafted-free-form-rims runs to its end (the
run without the patch stopped before its notched plates), and
3638-offset-arc-join-volume's edge order varies from run to run (an
offset; three runs gave three orders). 3304-seam-items-left-after-the-rim-
fix's thin torus (a face periodic across its seam) is left to 3304: before
the carry was kept to faces closed but not periodic it came out an invalid
solid instead of failing. OCCT's groups against the chain without the
patch: blend 431 the same, 15 failing both ways, 29 skipped; chamfer 239
the same, 22 failing both ways, 18 skipped; none fixed, broken or changed.
Again on dev's chain up to 3939 (with 3782, 3784, 3816 and 3876 before
this patch): patch 3816's carry of a seam's crossing into the join's
pieces (ChFi3d_CarrySeamCrossing) gives up on a face not periodic across
its seam, so for an end this patch carried onto the end edge its own carry
does it and 3816's is left out; patch 3816's rule for a rounding's carried
ends (analytic ones only) leaves this patch's ends out as they are. The
case 3739-seam-and-notch-edge-one-boundary gives the same results as
above (the four plate items one valid solid each, the same box volumes;
S8631 an invalid solid). Of the lab's shared set (199 cases) only that
case, 3433-rim-sliver-between-seam-and-notch (its four dressups at the
closing point valid solids) and 3638-offset-arc-join-volume (its edge
order varies from run to run) differ. OCCT's blend and chamfer groups
against the chain without the patch: 670 the same, 37 failing both ways,
47 skipped; none fixed, broken or changed.
On dev's chain with 3936, 3879, 3711 and 3965 the patch applies
unchanged. The reported wave-shaped model's design fillet (five edges,
8.7, lab case 3739-wavy-fillet1-five-edges) fails at the same three-edge
corner with and without the patch: none of the model's faces has a seam
and the join over a narrow face is never entered, so none of this
patch's code runs there. The steps of geometry.port.3172 (lab case
3739-notched-plate-times) give the same results with and without the
patch; the notched plate's chamfer takes most of the time either way.
Of the lab's shared set (207 cases) only 3739-seam-and-notch-edge-one-
boundary, 3433-rim-sliver-between-seam-and-notch and 3638-offset-arc-
join-volume differ, as above; OCCT's blend and chamfer groups: 670 the
same, 37 failing both ways, 47 skipped, none fixed, broken or changed.

On dev's chain with 3983 and 3972 the patch applies unchanged. A bundle of
this patch with three other port branches failed the rolling roundings of
geometry.port.0430, fillet_corners, fillet_overflow and fillet_results (the
window beside two strips with a sliver of 0.003, the boss's foot over the
ring, the disc's bottom edge under the bevel). Lab case 3739-bundle-666-
fillet-volumes builds the four with the API's defaults: on dev's chain
with and without this patch all four take off the tests' exact volumes
and faces. With the other branch's change to patch 3689 (the side past a
cliff rolls on the cliff where its ball touches no face) the case gives
the bundle's values (window 7.386077 instead of 2.913765, the boss's fill
6.729557 instead of 21.130466, the bevel 20.702154 instead of 89.948253)
with and without this patch alike, so that change moves them, not this
one. The lab's shared set (211 cases): only 3739-seam-and-notch-edge-
one-boundary, 3433-rim-sliver-between-seam-and-notch and 3638-offset-arc-
join-volume differ, as before.

On dev's chain with 3818 the patch applies unchanged. A bundle of this
patch with patch 3996 and the 3689 change of mitcad#3990 failed
geometry.port.3996, dressup_consumes_face's ring floors, fillet_overflow's
turned discs with a hole, fillet_web_pocket_cusps' right strip and the
reported nut's chamfer. Lab case 3739-bundle-677-seam-cases rebuilds the
OCCT steps of the first three (p3996's holed blocks and their arc rounded
3, the turned discs' rounding of 1, the ring floor's chamfers with
MitCad's chamfer settings). With temporary traces at every place where
this patch changes the builder (the carry over a seam to the end edge,
the seam cut at a contact's end, the carried end in JoinOverNarrowFaces,
the carried seam surface and the finer sampling of the join over a narrow
face, against the earlier sampling), none of them is reached in any of
these cases, on dev's chain and with patch 3996 added; on this patch's
own case all of them are. Patch 3996 alone changes them: the turned discs
with a hole come out invalid (fillet_overflow's null result) and the ring
floor's chamfers change (the sharp-cornered one into two solids). The web
pocket and the nut's chamfer run MitCad's dressup on bodies that DRAW does
not rebuild; their two tests (geometry.fillet_web_pocket_cusps and
cli.chamfer_remnants_reported) pass on dev's chain with this patch alone,
so none of the five failures comes from this patch.

## 3991

[3991-brepoffset-thick-solid-faces-put-aside.patch](../opencascade/3991-brepoffset-thick-solid-faces-put-aside.patch)

Test: geometry/tests/port/p3991-thick-solid-groups-with-faces-put-aside.cpp
(ctest geometry.port.3991), OCCT's thick solid alone: a block 60 x 40 x 25
with a blind hole 4.8 across, 12.5 deep from its top, the hole's side
0.00001 from the block's side and, second, in the middle of the top; walls
2, the top removed. The block's group (the hole's faces put aside with
AddFaceApart) is the open box, 13 632 mm3; the hole's group (the block's
sides and bottom put aside) the tube round the hole and under its floor,
pi (4.4^2 - 2.4^2) 12.5 + pi 4.4^2 2 mm3. And a block 2400 x 1600 x 1000
with three such holes 160 across, 400 deep, 240 apart, 80 from the side,
walls 80: the open box and each hole's wall (which reaches past the
block's side and over the next hole's rim). Each valid, one solid, within
1e-6 of its volume. The test needs the patch's API (AddFaceApart); without
it, the same faces given as closing faces make the block's wall and the
hole's wall not done (the OCCT lab, below). MitCad's Shell on the same
bodies: geometry.shell_kept_face_groups (the wall joined from the groups'
walls within the body, the exact construction's volume; a hole's wall
meeting no other refused as separate pieces).

The cause: where the faces left fall apart into groups once the removed
faces are gone, the kernel refuses the thick solid
(BRepOffset_NotConnectedShell), the stress corpus's commonest shell
refusal (178 items on 1.12.2026, 96 not accepted; the blind holes in a
removed top above are its commonest form). Built one group at a time with
the other groups' faces as closing faces, those faces became caps: the
hole's faces in the block's run gave images of their own that closed
nothing, and the edges between the top and them were taken as edges
between two caps into the top's image, so the block's wall got a hole in
its end where the hole's rim crossed it; the hole's wall met the top past
the top's own bounds (over the block's side, over the next hole's rim) and
found no section there. The patch: faces put aside are removed but are no
caps, the caps' edges toward them stay out of the caps' images, and a cap
holding such an edge is met on its surface enlarged. Without
AddFaceApart nothing changes (the set of those edges is empty).

In the OCCT lab (case 3991-thick-solid-groups-with-faces-put-aside: the
two blocks above, each group's wall and the walls joined and kept within
the body with bfuse and bcommon, and a tube with both ends removed, its
outer and inner sides apart): every wall valid with the volumes above; the
first block's walls joined 13 897.7 mm3, one solid; the three holes'
block 930 843 000 mm3, one solid; the tube's two walls 11 938.1 and
6 911.5 mm3 (two pieces, which Shell refuses). With the faces as closing
faces (before the API) the block's wall beside the hole and the holes'
walls of the large block were not done or invalid. The shared set's 207
cases: 2 differ, this one (no offsetapart command before) and
3638-offset-arc-join-volume (its edge order and last digits vary from run
to run). The patch changes nothing without the new API; OCCT's own DRAW
groups for the whole patch (this part and the boss below) are listed at
the end of this section.

A boss standing on a removed face (mitcad#3991). Tests
test_pin_walls_end_inside_the_rim and test_boss_under_a_half_torus (same
ctest): a block 60 x 40 x 25 with a pin 4.8 across, 10 tall on its top,
beside its side (0.00001 inside the top's edge) and in the middle, walls
2, the top removed: the pin's wall (the block's faces put aside)
pi (2.4^2 10 - 0.4^2 8) = 176.934 mm3, the block's (the pin's faces put
aside) the open box 13 632; a square boss 10 x 8, 5 tall: 328; the upper
half of a torus 3000 across its centre circle, tube 800 across, with a
boss 96 across, 96 tall, hanging from its flat face 0.0001 inside the
face's outer edge, walls 40, the flat face removed: the boss's wall
pi (48^2 96 - 8^2 56), the half torus's pi^2 1500 (400^2 - 360^2). Each
valid, one solid, within 1e-6 of its volume. MitCad's Shell on the same
bodies: geometry.shell_kept_face_groups (the pin beside the side and the
half torus with the boss: one solid, the exact construction's volume; the
pin in the middle refused as separate pieces).

The cause: the boss's rim is a hole of the cap, its edges concave between
the cap and the boss. With an inside offset the offsets of the boss's
faces meet the cap's surface inside the rim, on the other side of the rim
from the cap, and the wall's end lies there, facing the other way. The
section of the cap with each boss face's offset was oriented as at a
convex edge (the offset kept on the cap's inner side): the pin's inner
cylinder was cut on the wrong side and stayed unbounded (its image the
enlarged surface), the cap's image held two loose discs, and the thick
solid was not done. In the OCCT lab (traced with the offset shape before
the shells were selected): with the sections oriented for the other side
and the end inside the rim built from the rim (reversed) and the sections
on the cap's surface (the cap not reversed), the pin's wall is valid with
the volume above; the other three combinations of orientations leave the
end missing or a loose disc. The patch: BRepOffset_Tool::BossRimsOnCap
(a hole of the cap, every edge with a face left beside it and concave
there), the sections at those rims oriented for the other side and noted,
and BuildOnContext's second set of loops for the end inside the rims. Only
an inside offset with sharp joins (GeomAbs_Intersection, Shell's default);
joins by arcs and outside offsets are as before.

In the OCCT lab (case 3991-boss-on-removed-face: the pins, the square boss
and the half torus with the boss, each group's wall and the walls joined
and kept within the body with bfuse and bcommon): every wall valid with
the volumes above; the pin beside the side joined 13 808.9 mm3, one
solid; the pin in the middle two solids (which Shell refuses); the half
torus with the boss 450 738 000 mm3, one solid. The shared set's 208
cases: 3 differ, the two 3991 cases (no offsetapart command before) and
3638-offset-arc-join-volume (its edge order and last digits vary from run
to run); case 3991-thick-solid-groups-with-faces-put-aside gives the
values above unchanged. OCCT's offset group against the chain without the
patch: nothing fixed or broken, 682 the same, 130 failing both ways, 1193
skipped by the lab, and offset/shape_type_a/A1 (joins by arcs, which the
patch leaves alone) in its last digits, as in case 3638 above. OCCT's
groups blend, chamfer and offset together against the chain without the
whole patch (9.12.2026, 2760 cases): 1352 the same, 168 failing both ways,
1240 skipped by the lab; nothing fixed, broken, random or changed (A1 the
same this time). A concave edge of a removed face that is not a
whole hole of it (a step: the lower top removed, the riser kept) is not
handled: its thick solid is not done, with or without the patch.

OCCT's bugs group (its offset cases in modalg_1 to modalg_8) against the
chain without the patch's first part (the faces put aside, before the
boss; 9.12.2026): 3552 cases, 1743 run, 1809 skipped by the lab; nothing
fixed or broken, 175 failing both ways, random 1 (fclasses/bug7287_1, a
memory trend) and changed result 3 (modalg_1/buc60532_2, a printed
address; modalg_5/bug23952_1 and _2, interleaved output), none of them an
offset case and the same four as in another branch's bugs run. The offset
group in the same run: 2006 cases, 813 run, nothing fixed or broken, 130
failing both ways, A1 in its last digits.

A notch across the edge of a cap with faces put aside (mitcad#4139). Test
test_notch_across_the_edge_beside_holes_apart (same ctest): a block 60 x
40 x 25, blind holes 4 across, 10 deep at x -26, y -6 0 6, a square notch
4.8 x 4.8, 12.5 deep centred on the top's edge at y 20, walls 2, the top
removed: the block's group (the holes put aside) is the notched open box,
(60 * 40 * 25 - 4.8 * 2.4 * 12.5) - (56 * 36 * 23 - 8.8 * 2.4 * 14.5) =
13 794.24 mm3; each hole's group pi (4^2 - 2^2) 10 + pi 4^2 2. Each valid,
one solid, within 1e-6. MitCad's Shell on the same body:
geometry.shell_kept_face_groups (one solid, the exact construction's
volume 14 706.7 mm3).

The cause: a cap with an edge toward faces put aside was met on its
surface enlarged past all its bounds (EnLargeFace, mode 2), so the section
of the notched side's offset (the plane 2 inside that side) ran straight
across the notch instead of stopping where the cap's outline turns into
it. The cap's image (2 390 mm2, nearly the whole top) closed on its own,
SelectShells kept it alone, and the thick solid was not done (traced in
the OCCT lab: the shells before selection, the cap and the wall apart).
The same notch with nothing put aside (one group, the kernel's wall at
once) was always built (13 794.24). The patch now leaves out only the
cap's wires holding an edge toward faces put aside or a boss's rim (those
holes filled) and keeps the outer bound where it holds none, the filled
face oriented as the cap (a filled face always forward left the bottom cap
of a tube and the half torus's flat face with their sections on the wrong
side: those walls were not done until it took the cap's orientation); a
cap whose outer wire holds such an edge is enlarged as before.

In the OCCT lab (case 4139-stress-shell-groups: one body of each kind
among the stress corpus's Shell items refused as "the body's faces are not
connected", with the items' own sizes, the groups found by shared edges
as MitCad's kept_groups does, each group's wall and the walls joined and
kept within the body): blind holes in a cone's top, a hole 0.0001 from a
sphere cap's edge, two pins 0.0001 apart over a block's side, a turned pad
with its corner 0.00002 inside the top's edge, a boss 0.0001 inside a
cone's top edge, two pads side by side differing by 0.00001 in height
(large and small), and holes with a notch across the top's edge: each one
valid solid (the notch one only with this change; 14 706.7 mm3, the exact
construction's volume to the last digit). A block with the top's edges
rounded and a notch across the rounding (one group, no faces put aside)
gives an invalid thick solid with or without the patch, outside its part.
The shared set's 230 cases: 4 differ, the two 3991 cases and this one
(no offsetapart command before) and 3638-offset-arc-join-volume (run to
run); the two 3991 cases give the values above unchanged. OCCT's groups
blend, chamfer and offset against the chain without the whole patch
(10.12.2026): nothing fixed, broken or random, 1352 the same, 167 failing
both ways, 1240 skipped by the lab, and offset/shape_type_a/A1 (joins by
arcs, no faces put aside) in its last digits, as before.

## 3898

[3898-geomfill-gordon-rational-network-with-polynomial-curves-and-unequal-contact-weights.patch](../opencascade/3898-geomfill-gordon-rational-network-with-polynomial-curves-and-unequal-contact-weights.patch)

Test: geometry/tests/port/p3898-gordon-arcs-and-lines.cpp
(ctest geometry.port.3898), OCCT alone, GeomFill_Gordon on three networks
of three curves each way: the reported one over a block 100 x 70 x 60 (one
way arcs on the front and back sides, from z = 30 at the corners to 60 at
their tops, and a straight line across the top between their tops;
crossing them arcs on the left and right sides and a straight line across
the top; each family an arc, a line and an arc), arcs of three heights
(tops 2, 4 and 6 above their ends) across three straight lines, their
weights where the middle line crosses them unequal, and two equal arcs
across three lines, whose weights agree: each fit done, not approximate,
within 1e-7 of every curve by its report, and the middle lines within 1e-7
of the surface (projected). Without the patch the reported network stops
with CurveCompatibilityFailed (read from the code) and the arcs of three
heights are expected to miss their middle line; the equal arcs are built
both ways. MitCad: geometry.surface_modelling (the same reported network
through boundary_network: one valid face, its four corners the block's side
corners at z = 30, every curve within 1e-3 mm of it, the same face with the
crossing curves listed the other way round) and
cli.boundary_network_arcs_reported (the reporter's design under
MITCAD_MITCAD_REPORTED: previewed, built, saved and opened again).
OCCT's own DRAW groups (the OCCT lab, against the same chain without the
patch): no DRAW command calls GeomFill_Gordon or GeomFill_NetworkSurface,
so the groups check that nothing else moved. blend, chamfer, thrusection
and pipe: 1502 cases, we fix 0, we break 0, changed result 0, same 1207,
both fail 76, skipped 218, random 1 (pipe/bugs/bug24909_2, BAD without the
patch as in stock OCCT 8.0.1, OK with it; a sweep case the patch does not
reach). geometry: 232 cases, all OK, all the same.
Where the patch is reached in MitCad: GeomFill_Gordon is called by the
Boundary Surface network (`network_surface`, geometry/src/surface_fills.cpp),
the loft's curve network (`gordon_surface`, geometry/src/skin.cpp) and, through
it, the bevels of asymmetric and curvature continuous fillets (`blend_bevels`,
geometry/src/blend.cpp, used only for sets with an asymmetric size or curvature
continuity, `blended` in `fillet`, geometry/src/dressup.cpp). Constant, chord
length, full round and variable roundings go through OCCT's ChFi3d, which does
not call GeomFill_Gordon or GeomFill_NetworkSurface (no OCCT library other than
TKGeomAlgo references their symbols, and in TKGeomAlgo only their own files).
The lab's shared set on dev's chain (at d5795c582a) with and without the
patch: 211 cases, 210 the same, and 3638-offset-arc-join-volume, whose edge
order varies from run to run. Among them the lab case
3898-ball-roundings-beside-strips-and-rims: the plain roundings of
geometry.port.0430, fillet_corners, fillet_overflow and fillet_results
(a window's edges beside one or two strips, a boss on a ring, a step's
rim, a disc under a bevel and a neck), the same volumes both ways (the two
strips' 2.913765, the boss on a ring's -21.130467, the disc's 89.948326).
The before/after proof (`tools/occt-port-proof.py 3898`) is still to run.

## 3765

[3765-chfi3d-contour-stops-where-its-faces-meet-again-tangent.patch](../opencascade/3765-chfi3d-contour-stops-where-its-faces-meet-again-tangent.patch)

Test: geometry/tests/port/p3765-winged-knob-rounded-through-tips-pinched-on-the-rim.cpp
(ctest geometry.port.3765), OCCT alone: a revolved cap (a cylinder of
radius 19.887 whose rim a torus of radius 5 rounds over to a cone at the
top, a bore of 4.115) in common with a three-winged prism whose tip arcs
touch the cylinder from inside, its faces merged across their seams; the
21 edges where the wings' and the hub's walls meet the top rounded with
1.6 as MitCad rounds them and with OCCT's defaults: valid, 80.31 mm3
taken away (the body 4033.96), 42 faces. Built call for call as the lab's
DRAW case and with the reported design's dimensions to the last digit:
the turn between the edges at a tip, where two tangent surfaces meet, is
noise, and with rounded dimensions, or the concave arcs' centres rounded
to 1e-4, the contours stop at the tips without the patch too. Without the
patch: no result. The test covers the contour stop: the body rebuilt with
OCCT alone rounds with the stop alone, also with its cylinders' seams and
axes as the import's replay builds them; the guide's straight run past an
end (`ChFiDS_ElSpine::Trim`) shows on the replay's own body only (without
it the rounding there fails, as without the stop: each half alone leaves
no result), and its test is the design's import,
`tools/cli/f3d-reported-3765-test.py` (ctest cli.f3d_reported_3765,
content id 23d9f86a under MITCAD_F3D_REPORTED). The before/after proof
(`tools/occt-port-proof.py 3765`) is still to run. In the OCCT lab (case
3765-winged-knob-tips-pinched-on-the-rim, the same body in DRAW): before
the patch `blend` and `mitcadblend` give no result, with it both are
valid, 3953.65 mm3, 42 faces. Of the lab's shared set (173 cases) only
that case differs, and 3638-offset-arc-join-volume, whose edge order
varies from run to run; patch 3375's case 3375-fin-convex-after-concave
is unchanged. Again on the chain with the patches up to 3818 before it
(217 cases): the same, and 3739-notched-plate-times, whose run on the
chain without the patch had stopped before its chamfer (no exit line; its
other runs without the patch give the chamfer as with it). OCCT's blend
and chamfer groups against the chain without the patch: 670 the same, 37
failing both ways, 47 skipped, none fixed or broken.
## 4043

[4043-chfi3d-full-round-of-a-rim-whose-contacts-part-round-a-notch.patch](../opencascade/4043-chfi3d-full-round-of-a-rim-whose-contacts-part-round-a-notch.patch)

Test: geometry/tests/port/p4043-rim-full-round-parting-round-a-notch.cpp
(ctest geometry.port.4043), OCCT alone: hollows whose rim is 0.2 wide,
their outer and inner chains rounded 0.1 each as MitCad builds it (a full
round), the rim wrapping round a notch (a cylinder of 0.24 from z = 0.5 up,
the cavity kept 0.2 off it by a cylinder of 0.44 from z = 0.3 up) whose
arcs are not rounded: a stadium plate (straight runs of 20, half circles of
5) with the notch on a straight run, and the spline plate of p3739 with the
notch 3 and 20 mm from the closing point (the stress corpus' S8631 with the
notch away from the seam). One valid solid each; in boxes 2 and 3 across
about the notch from z = 0.55 up the walls less what each rounding alone
takes, for the stadium in the whole too, to 1e-5; along the spline
plate's rim, 1.5 and 10 mm from the notch in boxes 0.8 across, the
un-notched hollow rounded on both loops, to 1e-5. And the un-notched
stadium's two loops: one valid solid, the walls less each loop's take.
In the OCCT lab (case 4043-rim-full-round-parting-round-a-notch): without
the patch every both-chain rounding fails (the un-notched spline plate's
is not one valid solid either); with it one valid solid each and every
comparison within 1e-5 (the stadium 66.7817 mm3, the walls 67.0828 less
0.1519 and 0.1491). Lab case 4037-notched-plate-rim-rounded-at-the-
closing-point: its q3 row at 0.1 one valid solid; q10 (the notch 1e-4 from
the closing point) still fails at the outer chain's end carried across the
seam (mitcad#4044). Of the lab's shared set (224 cases) only those two and
3638-offset-arc-join-volume (its edge order varies from run to run)
differ. OCCT's blend and chamfer groups against the chain without the
patch: 670 the same, 37 failing both ways, 47 skipped; none fixed, broken
or changed.
The before/after proof (`tools/occt-port-proof.py 4043`) is still to run.

The test's time (mitcad#4272): the spline plate's case rounds its rim on
both loops (each over 2 m long) three times, the un-notched hollow and the
two notch places, and each chain alone at both places, each of a hollow of
its own, so nothing is built twice; it took 155 to 200 s of the former
300 s limit on loaded check machines. The ctest has a limit of 600 s, and
each step of each test prints its time (a second or more).


## 4018

[4018-chfi3d-chamfer-of-a-tabs-foot-wider-than-the-tab-cut-by-its-sides.patch](../opencascade/4018-chfi3d-chamfer-of-a-tabs-foot-wider-than-the-tab-cut-by-its-sides.patch)

Test: geometry/tests/port/p4018-tab-foot-chamfer-beside-a-rounded-inside-corner.cpp
(ctest geometry.port.4018), OCCT's chamfer alone: two walls 2.5 thick and
20 high meeting in an inside corner rounded with 3, a tab on the first
wall's inner face over the outline 0,10 / 1,10 / 3,11 / 1,12 / 0,12 (a
strip 1 deep and an arrow tip 3 deep) from z = 5 to 15, the concave edge
of the tab's bottom with the wall chamfered d both ways. At d = 1.5, 2.5
and 2.99: one valid solid with one face more than the body, adding the
wedge under the tab's outline (2 d - 1 + (3 - d) (d - 1)^2 / 2 +
(d - 1)^3 / 3) within 1e-6. The same tab on a wall without the rounded
corner, at 1.5 and 2.99, as a reference (it built before too). Without
the patch the rounded-corner case fails at every d: an invalid solid with
two faces more.

The cause: the bevel's contact on the tab's bottom leaves the bottom across
its slanted sides, and the contact on the wall, extended to the end of its
domain, runs along the wall past the tab to its tangent edge with the
rounded corner, 7 past the edge's end. SplitKPart took the rounding beyond
that edge for the blend's continuation (SearchFace) and cut the wall's
contact back to where the contact on the bottom left the bottom, so the
end was not made by the intersection with the tab's side. The patch: for a
blend of a concave edge, such a tangent face counts as a continuation only
where it reaches the spine's end vertex, or where the arc lies within the
spine's range; else the contact keeps its end on the arc, as on a wall
without the rounding. Blends of convex edges keep OCCT's handling: they
take material away and run on past their end into the tangent face beyond
(geometry.port.0291, geometry.suite.fillet_corners' tapering strip,
geometry.suite.fillet_ends' window roundings, geometry.fillet_step_end's
second rounding). The first version of the patch had no concavity
condition and broke those four tests (bundle checks 687 and 709).

In the OCCT lab (the narrowed patch): case 4018-tab-foot-chamfer-wider-than-the-tab
(chamf and mitcadchamfends at d = 0.5, 0.99, 1.5, 2.5 and 2.99, the plain
wall and the rounded corner): every line one valid solid, one face more,
the exact construction's volume within 1e-6; before the patch the rounded
corner failed from 1.5 (invalid, two faces more). Case
4018-hat-tab-foot-chamfers (the reported design's body before its
chamfer: a square tube with rounded inside corners and eight such tabs,
chamfered 2.99): each edge alone and all eight at once valid, one face
more per edge, 7.627 added per edge (the file's own result adds 61.011 for
the eight); before, every one failed. Case
4018-convex-rounding-runs-on-across-a-step (fillet_step_end's second
rounding in DRAW): valid, runs on past the step to between z = 21.5 and
22, the same with and without the patch. The shared set's 227 cases: 3
differ, the two 4018 tab cases and 3638-offset-arc-join-volume (its edge
order varies from run to run). OCCT's blend and chamfer groups were run
with the first version (670 the same, 37 failing with and without it, 47
skipped, none changed), not again with the narrowed one.
The before/after proof (`tools/occt-port-proof.py 4018`) is still to run.

The convex case (mitcad#4475). Test: the same file's
test_convex_rounding_ending_at_a_beads_cap and its version without the
hole: a block (x -20..20, y 0..20, z 0..10) with a bead on its wall y = 0
from x = -9 to 9 (the quarter circle about y 0, z 1 from the bottom out to
y -1, z 1, then straight back to the wall at z 2: its lower face a
cylinder tangent to the bottom, its end caps square to the wall), a hole
of radius 1.5 at x 0, y 2.2 up into the bottom with its rim rounded with
0.5. The bottom's edge with the wall beside the bead (x 9..20, x -20..-9,
and both at once) rounded with 0.5: one valid solid with one face more per
edge, removing 11 (1 - pi / 4) 0.25 per edge within 1e-6. Without the
convex part of the patch the hole's case fails (an invalid solid with two
faces more per edge); without the hole it builds either way.

The cause: the rounding's contact on the wall ends at the bead's cap; the
contact on the bottom, extended to the end of its domain, runs past the
edge's end into the hole's rim rounding, which goes on tangentially from
the bottom 7.9 further on. SplitKPart took that torus for the blend's
continuation and cut the wall's contact back. For a convex edge the patch
now keeps the contact's end on that arc where the face across the other
contact's arc (the bead's cap) reaches the spine's end vertex and faces
back along the spine, its outward normal within 60 degrees of the spine's
direction back from the end: its material lies past the end and closes
the corner the rounding takes away. A step or a recess past the end faces
away (fillet_step_end's second rounding: the normal along the direction
past the end), 0291's sloped face lies almost along the spine, and the
window's end wall of fillet_ends does not reach the end vertex: those run
on past the end as before.

In the OCCT lab: case 4475-rim-rounding-up-to-a-bead (the test's geometry
in DRAW) as above, before and after. Case 4475-lid-rim-rounding (the
reported design's body before its rounding, a lid's rim: four tangent
chains of a straight piece, a corner arc and a straight piece rounded with
0.5, each straight piece ending at a bead's cap, a recess's rounding
beside one bead): all twelve edges valid, twelve faces more, 6.2090
removed (the rounding's sections along the edges give 6.209; the file's
own result removes 6.2108); before, every edge on the recess's side and
the twelve together failed. Case 4475-convex-run-on-cases (fillet_ends'
window roundings and the tapering strip of 0291 and fillet_corners in
DRAW): the new condition is reached there and holds nowhere, so they build
as before. In the shared set the condition is not reached at all; its
cases are as before (3561-arabic-letter-in-a-latin-font differed by an
empty reference run).

## 4147

[4147-chfi3d-stripe-with-both-ends-at-one-vertex.patch](../opencascade/4147-chfi3d-stripe-with-both-ends-at-one-vertex.patch)

Test: geometry/tests/port/p4147-cross-cylinder-junction-ending-on-a-rounded-rim.cpp
(ctest geometry.port.4147), OCCT alone: two bosses of radius 20 joined by
a waisted web 24 high (arcs of radius 30 tangent to the bosses), holes of
radius 11 in the bosses, the top rim rounded with 5; a cylinder of radius
10 along y about z = 14 joined (its top line touches the web's top plane)
and a hole of radius 6 cut through it, the faces merged after each
boolean. The cylinder's junction with the web on either side, a tangent
chain of four edges whose two ends meet at the vertex where the cylinder,
both pieces of the rim's rounding and the top face touch tangentially,
rounded with 2: each side, both sides, each edge of a side alone (which
takes the whole chain), with OCCT's defaults and as MitCad rounds it:
valid, 76.4 mm3 added on each side (the same on either side), the new
faces within 5 mm of the junction's edges. Built call for call as the
lab's DRAW case. Without the patch every one throws
TopOpeBRepDS_DataStructure::Point (the stripe's last end at the vertex
had no point); with only the patch's first change each is built with an
open shell (the spine's last edge left whole on the cylinder), its volume
depending on the edge the chain is picked by. MitCad:
geometry.fillet_cross_cylinder_web's test_junction_rounded (the reported
part, GitHub mitcad/Mitcad#1421, built with MitCad's own operations: each
side and each edge picked built, valid, no face beyond the junction's
edges, the same material on either side). In the OCCT lab (case
4147-cross-cylinder-junction-ending-on-a-rounded-rim, the same body in
DRAW): before the patch `blend` and `mitcadblend` throw for all seven
selections, with it all are valid, 76.4 mm3 added per side, 23 faces (27
for both sides). Of the lab's shared set (230 cases) only that case
differs, and 3638-offset-arc-join-volume, whose edge order varies from
run to run. OCCT's blend and chamfer groups against the chain without
the patch: 754 cases, 670 the same, 37 failing both ways, 47 skipped,
none fixed or broken. On the reporter's own design (mitcad#4242, read
from `github-1421/` under MITCAD_MITCAD_REPORTED): its Fillet2 (radius 3)
as saved, and edited to the junction on either side and on both, through
the model with the real kernel: core.fillet_cross_cylinder_reported
(core/tests/test_fillet_cross_cylinder_reported.cpp), the same checks on
a shelled web with the rim rounded 6 and a cylinder of radius 13.
## 4044

[4044-chfi3d-carried-end-corner-across-a-closed-sides-seam.patch](../opencascade/4044-chfi3d-carried-end-corner-across-a-closed-sides-seam.patch)

Test: geometry/tests/port/p4044-notched-plate-outline-rounded-at-the-closing-point.cpp
(ctest geometry.port.4044), OCCT alone: the 1 mm spline plate of p3739
with its notch 1e-4 from the closing point, the top's outline (not the
notch's edge) rounded 0.05, 0.08, 0.09, 0.1, 0.12, 0.15, 0.2 and 0.28 as
MitCad builds it: one valid solid each with no more self-interferences
than the notched plate itself (one: the notch floor's vertex 1e-4 from the
seam), and in boxes from z = 0.55 up the plate's rounding less the notch
to 1e-5: beside the notch short of the closing point (2 mm) and over the
rim past it (1.9 mm) always, 6 mm about the notch where its common is made
(it is not for 0.28, whose corner is patch 3739's, with and without this
patch; made since patch 4066). Without the patch 0.05, 0.08 and 0.09 fail at the notch's vertex.
Design notes:
[notched-plate-rim-and-cap-3172.md](notched-plate-rim-and-cap-3172.md#4044-chfi3d-carried-end-corner-across-a-closed-sides-seam).

In the OCCT lab (case 4044-carried-end-corner-on-the-notch-wall, the same
plate with the notch 1e-4 and 3 mm from the closing point): at the closing
point 0.05 to 0.2 are one valid solid each, bopcheck finding only the
notched plate's own V/E, and the three boxes give the plate's rounding
less the notch to 1e-6 mm3 (0.09: 7.787843, 1.728712, 0.921972; before
the patch 0.05 to 0.09 failed and 0.1 to 0.2 were filled corners,
self-interfering by bopcheck (V/V), 0.1 1.1e-4 mm3 off in the 6 mm box);
0.28 and the 3 mm place are unchanged. The shared set's
224 cases: 4 differ. This one; 4037-notched-plate-rim-rounded-at-the-
closing-point (its two 0.09 rows at the closing point, the plate's outline
and the hand-built hollow's rim outer and inner chains, failed to one
valid solid each, bopcheck finding only the unrounded body's V/E);
3739-seam-and-notch-edge-one-boundary (its S8631 row, the offset hollow's
top outer loop rounded 0.1, an invalid solid to a valid one, bopcheck
likewise; the corner there takes the carried end on the wall's edge, whose
transition was reversed); 3638-offset-arc-join-volume (its edge order
varies from run to run). Those two hollows have no reference with the
notch away (the offset fails there; the hand-built hollow's rounding is
a full round across the rim at 0.1, mitcad#4043): valid, not compared.
26 more cases were listed because their reference logs were still being
written when compared; read afterwards they agree line for line. OCCT's
blend and chamfer groups against the chain without the patch: 670 the
same, 37 failing both ways, 47 skipped; none fixed, broken or changed.

## 4066

[4066-chfi3d-carried-end-seam-cut-apart-from-the-end-edge.patch](../opencascade/4066-chfi3d-carried-end-seam-cut-apart-from-the-end-edge.patch)

Test: geometry/tests/port/p4066-notched-plate-join-seam-cut-apart-from-the-wall.cpp
(ctest geometry.port.4066), OCCT alone: the 1 mm spline plate of p3739
with its notch 1e-4 from the closing point, the top's outline rounded
0.28 and the whole top loop rounded 0.28 and chamfered 0.4 across, 0.2
down, as MitCad builds them (joined over the notch): one valid solid each
with no more self-interferences than the notched plate itself, the seam
and the notch wall's edge ending at two vertices on the contact's height
whose tolerances keep apart, and the commons with the box 6 mm across
about the notch from z = 0.55, 0.6 and 0.75 made and the plate's dressup
less the notch to 1e-5. Without the patch the seam and the wall's edge
end at one vertex (tolerance 1.8e-4) and the commons from 0.55 and 0.6
are empty. Design notes:
[notched-plate-rim-and-cap-3172.md](notched-plate-rim-and-cap-3172.md#4066-chfi3d-carried-end-seam-cut-apart-from-the-end-edge).

In the OCCT lab (case 4066-seam-cut-apart-from-the-notch-wall-edge, the
three dressups, the vertices at the closing point and the boxes 6, 2 and 1
across): the three are valid, bopcheck finding only the notched plate's
own V/E, two vertices (2.5e-5 and 9.3e-6; the chamfer's 9.7e-6 each)
where there was one, and the 6 mm box from 0.55, 0.6 and 0.75 the plate's
dressup less the notch (the roundings 7.702894, 6.836497, 4.237396; the
chamfer 7.568013, 6.701616, 4.102425 against 7.568014, 6.701617,
4.102426). The 2 and 1 mm boxes stay empty, as the notched plate's own
commons with them are. The shared set's 225 cases: 5 differ. This one;
4044-carried-end-corner-on-the-notch-wall (q10_outline_0_28_box6, empty
to 7.702894, the reference); 3739-seam-and-notch-edge-one-boundary
(fil_p10_box6 and ch_p10_box6, empty to the reference; the 2e-5 place
unchanged); 3433-rim-sliver-between-seam-and-notch (fil_p10_local, 0 to
17.2783535, the 2e-5 place's 17.2783523; ch_p10's volume against the
plate's chamfer less the notch, 0 to 17.1434727 against 17.1434730);
3638-offset-arc-join-volume (its edge order varies from run to run). A
first try that also cut the seam apart at the 2e-5 place lost 3739's
boxes there (a 2e-5 edge too small for the boolean to split): the patch
cuts it apart only where that edge reaches half the walk's tolerance past
both points' tolerances. OCCT's blend and chamfer groups against the
chain without the patch: 670 the same, 37 failing both ways, 47 skipped;
none fixed, broken or changed.


## 4164

[4164-brepoffset-section-run-kept-past-a-seam-the-edge-does-not-cross.patch](../opencascade/4164-brepoffset-section-run-kept-past-a-seam-the-edge-does-not-cross.patch)

Test: geometry/tests/port/p4164-section-run-past-a-ball-seam.cpp (ctest
geometry.port.4164), OCCT alone: the ruled loft from a 40 x 40 square at
z 0 to the same square turned 45 degrees about z at z 100, cut by a ball
of radius 55 centred at (0, 0, 50), faces on one surface merged (14
faces), the ball's seam turned about z by 0, 20, 25, 40, 15, 30, 60 and
-30 degrees; offset 1 inside with sharp joins (BRepOffset_MakeOffset,
Skin, tolerance 1e-6), the top face as the others and moved out 0.25
instead (SetOffsetOnFace). Each done, one valid shell of 14 faces, its
volume within 1e-5 of the same offset at turn 0. Without the patch the
offsets with the top moved out at 20 and 25 degrees are not done, and the
turns 15, 30, 60 and -30 (mitcad#4164) fail both ways: 15 closed invalid
and pushed not done, 30 not done, 60 and -30 invalid. MitCad's Shell:
geometry.shell_twisted_tower_seam_turned (acid-9 stage 5, the bored and
rounded tower with the ball's seam turned 20 degrees, Shell 1 with the top
removed: one valid solid, the acid test's probes; not run before the
bundle check).

In the OCCT lab (case 4164-section-run-past-a-ball-seam, the same eight
offsets): without the patch the two pushed offsets at 20 and 25 degrees
not done, the rest valid, 126 561.0 mm3 closed and 128 183.0 mm3 pushed;
with it all eight valid with those volumes. The turns tried besides
(10, 15, 30, 35, 45, 60, -10 degrees) are the same with and without the
patch: 15 (pushed not done, closed invalid), 30 (not done) and 60
(invalid) fail both ways, mitcad#4164. Of the shared set (232 cases)
only this case and 3638-offset-arc-join-volume (its edge order and last
digits vary from run to run) differ. A first version without
SeamEndNearAVertex kept the run wherever the piece ended at a seam: the
shared set's 2383-cone-notch-on-ring-top (five-i invalid, 337 974 mm3
instead of 53 054.3), 2631-drafted-boss-ribs-wall-out (no results) and
2800-boss-wall-in-rib-past-the-seam (invalid, then out of time) broke; in
them the seam lies 32 mm or more past the foot of the edge's vertex with
the offset 2 to 2.4 mm from it, on the tower 2.2 mm with the offset 1.3.
OCCT's offset group against the chain without the patch (2006 cases,
10.12.2026): nothing fixed or broken; 681 the same, 130 failing both ways,
1193 skipped by the lab; offset/compshape/A3 random (BAD in the run
without the patch); offset/shape_type_a/A1 in its last digits (0.0709518
without, 0.0709586 with the patch: the two volumes the proofs of patches
2968 and 3426 record, either way round).

mitcad#4164 (the patch extended for the turns 15, 30, 60 and -30), in the
OCCT lab on the chain of dev 21bb213258 with fix-2968-r8 (10.12.2026):
case 4164-seam-near-patch-corners (those four turns, closed and pushed)
before 15 closed invalid (126 784.0 mm3) and pushed not done, 30 not done
both ways, 60 and -30 invalid (126 729.0 and 128 352.0 mm3); after all
eight valid, 14 faces, 126 561.0 mm3 closed and 128 183.0 mm3 pushed. The
whole table of turns (0, 10, 15, 20, 25, 30, 35, 40, 45, 60, -10, -30
degrees, both ways): all 24 valid with those volumes. Of the shared set
(235 cases, against the chain without patch 4164) only the two 4164 cases
and 3638-offset-arc-join-volume (its edge order varies from run to run)
differ. A first version that measured the seam end from the split edge's
corner instead of its seam vertex turned 2800-boss-wall-in-rib-past-the-seam
rib352-in from not done into the plate alone (3200.00 mm3, boss and rib
lost); the version kept leaves it not done, as before. OCCT's offset
group against the chain without the patch (2006 cases): nothing fixed or
broken; 682 the same, 130 failing both ways, 1193 skipped by the lab;
offset/compshape/A3 random (BAD without the patch, OK with it, as in the
earlier proof).

## 4171

[4171-chfi3d-rim-full-round-whose-stripes-part-at-other-points.patch](../opencascade/4171-chfi3d-rim-full-round-whose-stripes-part-at-other-points.patch)

Test: geometry/tests/port/p4171-rim-full-round-at-the-closing-point.cpp
(ctest geometry.port.4171), OCCT alone: the spline plate of p3739 and
p4044 with its notch 1e-4 from the closing point, hollowed to walls of 0.2
with the top removed by hand (as p4043) and by the offset (a thick solid by
join, as the stress corpus' S8631 makes it), the rim's outer chain and inner
edges rounded 0.1 each as MitCad builds it (a full round): one valid solid
each with no more self-interferences than the hollow; along the rim, 1.5
and 10 mm from the notch on both sides in boxes 0.8 across from z = 0.55
up, the un-notched hollow's full round; by the notch (p4044's two boxes,
which do not cut across the side's 1e-4 sliver) the walls less what each
rounding alone takes (by hand) and the hand-built result (by the offset),
all to 1e-5. Without the patch both roundings fail (the check for crossing
blends threw). Design notes:
[fillet-rim-full-round-round-a-notch-4043.md](fillet-rim-full-round-round-a-notch-4043.md#4171-chfi3d-rim-full-round-whose-stripes-part-at-other-points).

In the OCCT lab (case 4171-rim-full-round-stripes-part-at-other-points),
first on the chain up to 4044 (before 4147, 4066 and 4164 were in dev): the
hand-built hollow at the closing point and S8631's offset hollow one valid
solid each, bopcheck finding only the hollow's own V/E, every comparison
within 1e-5 (by the notch 0.176681908 and 0.167735518 mm3 against the walls
less each take 0.176681939 and 0.167735518; the offset hollow's rounding
within 2e-6 of the hand-built one's); the notch 3 mm away unchanged. The
shared set's 236 cases: 3 differ. This one; 4037-notched-plate-rim-rounded-
at-the-closing-point (its row q10_rim_outer_inner_0_1, failed, now one
valid solid); 3638-offset-arc-join-volume (its edge order varies from run
to run). OCCT's blend and chamfer groups against the chain without the
patch: 670 the same, 37 failing both ways, 47 skipped; none fixed, broken
or changed. On dev's chain with 4147, 4066 and 4164 (the patch last) this
case and the lab cases 4037-notched-plate-rim-rounded-at-the-closing-point
and 4043-rim-full-round-parting-round-a-notch give the same lines and
volumes; the shared set and the groups were not run again there.
The stress rerun of S8631 needs a MitCad build and is left to the
orchestrator's runs.

The test's time (mitcad#4269): the two hollows run as one test that builds
the bodies, the un-notched hollow's full round and the hand-built hollow's
full round once (they had been built for each hollow, the hand-built full
round twice, 270 to 300 s of the 300 s limit); each step prints its time.
The rest (three full rounds along loops over 2 m long, two of them checked
for self-interferences) is the case's own, and the ctest has a limit of
600 s.

## 4174

[4174-chfi3d-walked-blend-about-an-axis-is-a-torus.patch](../opencascade/4174-chfi3d-walked-blend-about-an-axis-is-a-torus.patch)

Test: geometry/tests/port/p4174-boss-rim-rolling-on-its-foot-is-a-torus.cpp
(ctest geometry.port.4174), OCCT's fillet alone: a boss of radius 10 and
4 high on a plate. Its rim rounded with 5 and with 4.5 (the ball touches
the top and rolls on the foot edge): one valid solid with the body's face
count (the boss's side consumed), one torus about the boss's axis of minor
radius 5 (4.5), major radius 10 - sqrt(24) (10 - sqrt(20)) within 1e-7,
its tube centres at z = -1 (-0.5), no B-spline face, and the volume taken
the exact one (the meridian region turned about the axis) within 1e-5.
Then the foot of the boss rounded with 5 rounded with 1: one face more, the
rim's torus kept, the foot's torus of radii 10 - sqrt(24) + sqrt(32) and 1
at z = 1, no B-spline face, the volume added the exact one within 1e-5. And
the rim rounded with 3 (OCCT's plane/cylinder torus, radii 7 and 3) as a
reference. Without the patch the rim's and the foot's roundings are
rational B-spline surfaces (degree 10 along the rim) of the same volumes
within the approximation: the torus checks fail.
And a sphere of 1200 cut flat at z = 720 by a box from above (its corner at
x = y = -1201, -1250 and -1300), the rim rounded with 96 (one torus of
minor radius 96 about z, major radius sqrt(1104^2 - 624^2) within 1e-7),
then the edge between the flat and the rounding chamfered 192 across the
flat and 60 or 96 down the rounding, with SetTangentEdges (patch 3038):
each one valid solid taking the exact section swept round z within 1e-4
relative (test_sphere_rim_torus_chamfered_across, mitcad#4244). With the
corner at -1201 or -1250 the torus's contact with the flat lies 7e-14
radians past the top of its tube (at -1300 before it). Before patch
[3038b](#3038b), the chamfer's first section followed the tangents away
from their faces and failed with "StartSol echec" (step 17 of
cli.chamfer_across_rounding). Patch 3038b orients each tangent into its
face for both positions of the contact.

In the OCCT lab: case 4174-boss-rim-rolling-on-its-foot-and-foot-tori (the
same boss): with the patch the rim with 5 a torus of radii 5.101021 and 5,
the foot with 1 a torus of radii 10.757875 and 1, both valid with the
walked results' face counts and volumes; without it both B-spline surfaces.
The reported design's own states (mitcad#4174: its boss's rim rounded with
5 and its foot with 1, on the stored bodies before each and the foot on the
rim's result): valid, the file's face counts and volumes, the tori of the
file's radii where the chain without the patch gives B-splines; the walked
contacts and surfaces lie within 5e-6 of the tori. Of the lab's shared set
(239 cases, on the chain with 4147, 4044, 4066 and 4164) 11 differ: this
case; 3638-offset-arc-join-volume (its edge order varies from run to run);
and nine whose closed rims on a
plane and a coaxial torus or cylinder are now the exact torus, each still
valid with its face count, the volumes within 3e-6 relative of before except
the tiny takes (3304, 3757, 3788, 3816: within 2e-5 of takes below 4 mm3),
3739's and 3898's boss now the expected -21.130466 exactly (was
-21.130456). A first version that sampled 17 points and took closed stripes
of several pieces changed the four fillet-roll-over cases (a ball turning
over a sliver for a short stretch: +40 to +80 mm3); the shipped one samples
513 points along and takes one piece only, and leaves them as they were.
OCCT's blend and chamfer groups against the chain without the patch: 670
the same, 37 failing both ways, 47 skipped; none fixed, broken or changed.
The before/after proof (`tools/occt-port-proof.py 4174`) is still to run.

## 4161

[4161-chfi3d-bevels-meeting-on-one-contact-line-between-corners.patch](../opencascade/4161-chfi3d-bevels-meeting-on-one-contact-line-between-corners.patch)

Test: geometry/tests/port/p4161-slot-walls-bevelled-to-meet-between-arc-bevels.cpp
(ctest geometry.port.4161), OCCT's chamfer alone, as MitCad's chamfers
(tangent chains stopping at turns, faces meeting tangentially taken): a
plate 60 x 60 x 2 with a ring of radii 12 and 15 standing 8 under it, cut
by three slots 3 wide, every edge of the underside chamfered 1.5: one
valid solid, the underside in two faces, the disc of radius 10.5 (pi
10.5²) and the square 57 x 57 less the disc of radius 16.5, each within
1e-6 of its area. At 1.4 one valid solid with the underside one face.
Without the patch the chamfer at 1.5 fails ("StripeEdgeInter : fillets
have too big radiuses", Failure_Intersecting). The reported design's
import: `tools/cli/f3d-slot-bevels-meet-test.cmake`
(cli.f3d_slot_bevels_meet, content id 12ba73d9 under MITCAD_F3D_BACKUP):
Chamfer1 verified against the file's history, its body with the file's
196 faces.

In the OCCT lab (`mitcadchamfsel`): case 4161-slot-bevels-meet, the
file's own stored body before Chamfer1 with the 16 edges of its underside
chamfered 1.5: not built before; with the patch valid, 61 faces, volume
494131.172 (the file's 494131.173), the underside in faces of 346.361 and
34113.700 mm² (the file's 346.361 and 34113.701). Case
4161-slotted-ring-under-a-plate, the test's body: not built before; with
the patch valid, 42 faces, volume 8958.2105, the underside in 346.3610 and
2393.7000 mm². Of the shared set's 234 cases only these two differ, and
3638-offset-arc-join-volume, whose edge order varies from run to run.
OCCT's blend and chamfer groups against the chain without the patch (754
cases): 670 the same, 37 failing in both, 47 skipped, none fixed, broken
or changed. The before/after proof (`tools/occt-port-proof.py 4161`) is
still to run.

## 4140

[4140-chfi3d-chamfer-guide-within-a-thousandth-of-its-distance-ends-bent-over-it.patch](../opencascade/4140-chfi3d-chamfer-guide-within-a-thousandth-of-its-distance-ends-bent-over-it.patch)

The replacement of port patch 3916 (taken out again, mitcad#3951; see the
note in section 3781). Two changes to ChFi3d_Builder_0.cxx:
ChFi3d_PerformElSpine approximates a chamfer's guide edge that is not C2
within a thousandth of the chamfer's smallest distance (the least of 1e-3
and a tenth of ChFi3d_ChamferGuideDeformation, not below the guide's
tolerance; fillets and chamfers of 1 and more keep 1e-3), as 3916 did;
and ChFi3d_AdjustGuideEndsLocally (port patch 0530) bends a guide's end
to the blend beside it over three fifths of its length (the chamfer's
smallest distance, at most a quarter of the guide) with two knots, at
0.3 and 0.6 of the length, instead of the degree's number of knots
spread over it. (The patch's first form, mitcad#4140, bent the ends over
the whole length; mitcad#4216 shortened that, see the end of this
section.)

Test: geometry/tests/port/p4140-chamfer-guide-within-a-thousandth-of-its-distance-ends-bent-over-it.cpp
(ctest geometry.port.4140), 3916's test unchanged: the body of section
3781 at the stress corpus' small items' size (MitCad's fitted-spline
outline through their eight points extruded 2, the rim rounded 0.12, a
0.29 notch 1 deep centred on the outline at +Y), the rim's two pieces and
the notch's back chamfered 0.24 across the top and 0.12 down with
SetTangentEdges and StopChainsAtTurns: one valid solid, no vertex of the
notch's sides left on the top, and the top's edge on each wall's plane
from the back's contact (0.965) to the rim's (0.9916); also moved 10000
along X and turned 17 degrees about X and 31 about Z: one valid solid.
MitCad: cli.chamfer_small_spline_rim_and_notch_back_past_short_sides (the
items' commands, the same for S2940, S3424 and S8782: ok, one body), and
the design of the import's corpus whose chamfer 3916 broke
(f3d.corpus_designs, content id 5ef2dbd5: its chamfer parametric again).
That design's body cannot go into the repository; its chamfer is the
lab's case 4140-tangent-chain-chamfer-on-a-thin-plate-rim (the body
before the chamfer exported beside it).

Why the small items need the tighter guide (traced for 3916): the rim's tangent edges (the rounding's contact on the top,
B-splines that are not C2) were replaced in the guide by an approximation
within 1e-3, on the 2.5 long piece from the outline's closing point to the
notch one span of degree 7, 0.0009 off the edge; the chamfer's contact on
the rounding waved 0.0016 from section to section, the piece's surface
was approximated within 0.0053 instead of 1e-4, and the corner at the
notch's +x wall took the stripe's own end, 0.0085 off the side's line,
for the side's point: invalid. Within a thousandth of 0.12 the pieces are
approximated within 1e-5 and both walls' corners match (0.965 to 0.9916).

Why 3916 alone broke the design's chamfer, traced in the OCCT lab: a plate
1 thick, its outline's rim a tangent chain of four edges on each flat
face (two arcs of radius 24 and two pieces of a degree 5 spline, the last
17.7 long across the spline's C0 knot), chamfered 0.263 at 45 degrees on
both faces. That last piece's approximation became one span of degree 8,
9e-5 off the edge (within 1e-3: degree 5, 0.00045 off); the
approximations have no sharper curvature at their ends than the edge.
The first deviation is at the guide's end at the next edge (an arc's
blend): ChFi3d_AdjustGuideEndsLocally gives the guide that blend's
tangent within the chamfer's distance of the end, but with eight knots
over that length and the two end poles moved, the bend ran over the first
two knots only, 0.006 from the end (the second pole bears on the curve up
to the second knot), and its curvature grew with the square of the
degree: 8.0 there against a chamfer of 0.263 (with degree 5, 3.2 over
0.02). The walk starts from that end; its contact on the flat face got a
tangent against the walk ((0, -0.33, -1.06) where 1e-3 gives (0, 0.047,
0.15)), every step was refused down to 0.0017, the walk went on with tiny
steps (2260 points) to 1.8 from the end, where the face is a strip under
0.3 wide and the contact passes within 0.005 of its far edge, and stopped
there without a point on that edge ("the walk drags"): the chamfer failed
on both faces and on the +x face alone. With the bend over the whole
length the end's curvature no longer grows with the square of the
degree; the walk runs through and the chamfer builds as with 1e-3.

Both changes are needed: with 3916's tolerance and the old bend the plate
fails; with the new bend and 1e-3 the small items stay invalid. Capping
the approximation's degree (at 4 or 5) made both pass too, but at 6 the
small items broke again: not taken, the bend is the cause (and the cap at
5 breaks three of OCCT's chamfer cases, mitcad#4216).

In the OCCT lab (mitcadchamfsel): case
4140-tangent-chain-chamfer-on-a-thin-plate-rim with 3916 alone fails on
both faces and on the +x face (the -x face valid); with the patch all
three give one valid solid (124, 118 and 118 faces), the same as the
chain without the patch. The lab's shared set (228 cases) against the
chain without the patch: three differ, case
3916-small-spline-rim-and-notch-back-chamfer-guide (the small item at the
origin, moved and turned from invalid to valid, the walls from 0.9650 to
0.9916; the big item unchanged, 12.9000 to 13.2236), case
3781-spline-rim-and-notch-back-chamfered-past-the-short-notch-sides (only
its small size from invalid to valid; the large rim alone stays invalid
as before), and 3638-offset-arc-join-volume (an offset, no chamfer: its
edge order varies from run to run). OCCT's blend and chamfer groups
against the chain without the patch: 670 the same, 37 failing both ways,
47 skipped, none fixed, broken or changed. The offset groups were not
run: the patch changes ChFi3d_PerformElSpine and
ChFi3d_AdjustGuideEndsLocally only, which the offsets do not call.
The before/after proof (`tools/occt-port-proof.py 4140`) is still to run.

mitcad#4216: the bend over the whole distance moved the chamfer's ends.
The design's rounding after its plate chamfer (radius 0.2 along the six
edges the chamfers leave on each flat face) fell back in every import
with the patch's first form (three of three in the import lab). The
first deviation from the file was the chamfer itself: spread over 0.263,
the bend tilted the chamfer's last sections, its short edges at the
earlier chamfer's faces came out up to 0.054 long where the file has
0.033 and 0.040 (the import without the patch: 0.034 to 0.042), and the
long edge of the chain beside them 16.523 instead of the file's 16.554,
its ends 0.015 and its middle 0.022 off the file's: beyond the import's
tolerance of 0.01, so the import did not find that edge and the
rounding's chain on the +x face was cut there. The bend now runs over
three fifths of the distance (knots at 0.3 and 0.6 of it). In the OCCT
lab: case 4140-tangent-chain-chamfer-on-a-thin-plate-rim valid on both
faces and on each (124, 118, 118 faces, unchanged); case
4216-tangent-chain-chamfer-ends-then-the-rounding-along-them (the same
body chamfered, then the rounding of its twelve edges found by the file's
middles) gives short edges of 0.029 to 0.046 and the long edge 16.541
with its ends within 0.007 of the file's (the chain without the patch:
0.026 to 0.042, 16.549; the first form 16.523), and the rounding one
valid solid; case 3916-small-spline-rim-and-notch-back-chamfer-guide
valid as with the first form. In the import (this patch's TKFillet under
the dev build) Chamfer2 is verified and every edge of the rounding is
found by its name again. Tried and not taken: the bend over two fifths
(the plate's +x face fails again, the curvature at degree 8 too sharp);
the approximation's degree capped at 5 with the old bend (the plate's
ends within 0.003, but OCCT's chamfer cases dist_angle_sequence,
dist_dist_sequence and equal_dist_sequence C1, chamfers of 0.01, give
invalid shapes). OCCT's chamfer group against the chain without the
patch: 239 the same, 22 failing both ways, 18 skipped, none broken or
changed (the blend group does not reach the bend, which is for chamfer
guides only). The shared set (244 cases) against the chain without the
patch: four differ, 3916's and 3781's small items from invalid to valid
as with the first form, 3638 (its volume varies from run to run) and the
new case (its edges within 0.008 of the chain's without the patch). The
rounding itself still falls back in
the import: on the replay's body the kernel's rounding runs on past the
chain's end at the plate's top, a cause of its own (mitcad#4231).
That run-on was not the kernel's fault: the rounding of those twelve
edges on the replay's body has the file's own faces there (the faces
past the end reach y 2.260 with area 1.2396 against the file's 1.2396,
and take 0.00018 mm3 off the corner past the end against the file's
0.00017), inside the plate's material; MitCad's check for a flap run on
past a chain's end refused it, and that check has been taken out of dev
again (mitcad#4091). No patch was needed; the OCCT lab's case
4231-plate-rim-rounding-rolls-on-past-its-chain-end keeps the body and
these numbers.

## 4180

[4180-intcurve-unresolved-tangency-zone-of-curves-apart.patch](../opencascade/4180-intcurve-unresolved-tangency-zone-of-curves-apart.patch)

Test: geometry/tests/port/p4180-rim-inner-rounding-alone-round-a-notch.cpp
(ctest geometry.port.4180), OCCT alone: the hollows of p4043 (walls 0.2,
the top removed, a notch on the outline kept 0.2 off the cavity), their
rim's inner edges alone rounded 0.1 as MitCad rounds them: the stadium
plate, and the spline plate with the notch 1e-4, 3 and 20 mm from the
outline's closing point. One valid solid each; every two edges of
different wires of the top's faces apart by more than 1e-3 give no
intersection in the face's plane (Geom2dInt_GInter at 1e-10, as the face
check runs it); near the notch (boxes 2 and 3 across about it; at 1e-4,
where a box about the notch shares no solid with the hollow in OCCT's
common, patch 4171's two boxes beside the notch, mitcad#4230) the walls
less the inner rounding's take as the full round less the outer
rounding's take gives it, for the stadium in the whole too, to 1e-5;
along the spline plate's rim (boxes 0.8 across 1.5 and 10 mm from the
notch) the un-notched hollow's inner loop rounded 0.1, to 1e-5. And the
intersector alone: the spline plate's outline in the plane against its
offsets by 0.1 and -0.1, no intersection; against the -0.1 offset moved
0.2 across (which meets it) and against itself, intersections. Without
the patch the spline plate's three results are one solid each but not
valid (BRepCheck_IntersectingWires on the top: the rounding's contact and
the outline, 0.0999958 apart along half the plate, one segment for the
intersector), and the outline and its two offsets give segments.

The cause, traced in the OCCT lab: IntCurve_IntPolyPolyGen::findIntersect
refines a zone of tangency of the two curves' polygons at most ten times
and then returned it as a segment without looking at the curves; the
outline's polygon (sampled by its 11 poles, 173 segments over the zone
after the tenth refinement) was still 0.128 off its curve, more than the
0.1 between the curves. The patch samples the curves of such an
unresolved zone and a tenth beyond each end (in the domains asked for)
and drops the zone where they stay farther apart than the tolerance and
on one side of each other. Design notes:
[fillet-rim-full-round-round-a-notch-4043.md](fillet-rim-full-round-round-a-notch-4043.md#4180-intcurve-unresolved-tangency-zone-of-curves-apart).

In the OCCT lab (case 4180-rim-inner-rounding-alone-round-a-notch, the
same bodies with mitcadblend), on dev's chain before patches 4171 and
4174 (both change the fillet, not the 2D intersector): before the patch
the spline plate's inner roundings (q10, q3, q20 and the un-notched
plate's inner loop) are not valid, the stadium's valid; with it all
valid, one solid each, and every comparison within 1e-5. A first version
that looked only within the zone dropped the zone of the -0.1 offset
moved 0.2 across, which meets the outline just past the zone's ends (the
zone itself 0.024 apart at its nearest; the crossings are not found
either way, the zone was reported before): the curves are now looked at
a tenth of the zone beyond its ends, and that pair gives its segment as
before. Of the shared set (240 cases) only this case and
3638-offset-arc-join-volume (its edge order and its volume, 0.0709518 or
0.0709646, vary from run to run on one build) differ. OCCT's blend and
chamfer groups against the chain without the patch: 670 the same, 37
failing both ways, 47 skipped; none fixed, broken or changed. On the
chain with 4171 and 4174 the lab was not run again.
The comparison by the notch at 1e-4 in patch 4171's two boxes beside the
notch (mitcad#4230) is in the port test and in the lab case (its q10
"notch" row; before, "no_reference"). On dev's chain with 4171 and 4174
(11.12.2026) every row of the case is 1: at q10 the inner rounding alone
is 0.178503239 in the box 2 by 2 and 0.171817935 in the box 1.9 by 1.9,
the walls less its take as the full round less the outer rounding's take
gives it 0.178503209 and 0.171817935 (3e-8 apart at most). The patch was
not changed, so the shared set and the blend and chamfer groups were not
run again.
The before/after proof (`tools/occt-port-proof.py 4180`) is still to run.

## 4194

[4194-brepoffset-thick-solid-step-of-a-removed-face.patch](../opencascade/4194-brepoffset-thick-solid-step-of-a-removed-face.patch)

Test: geometry/tests/port/p4194-thick-solid-step-of-a-removed-face.cpp
(ctest geometry.port.4194), OCCT's thick solid alone
(BRepOffsetAPI_MakeThickSolid, walls 2 inside, sharp joins, Skin,
tolerance 1e-6), each body built afresh: a block 60 x 40 x 15 whose left
half (x 0..30) is raised to 25, the lower top removed (the riser kept):
done, valid, one solid of 48000 - 36 (56 13 + 26 8) = 14 304 mm3, the riser
(its edge on the removed top split where the side walls cross it) reported
as Modified by a face of the result with six edges, not deleted; the same
block with the upper top removed (the riser's edge convex there, no step):
48000 - 36 (56 11 + 26 10 + 26 2) = 14 592, as before; a pad 20 x 10 x 5
in a corner of the removed top of a block 60 x 40 x 15:
37000 - (56 36 13 + 16 6 3) = 10 504; the same pad flush with the block's
side in the middle of it: the exact 10 504 too (mitcad#4194); a disc 60
across, 15 tall, its half y > 0 raised to 25, the lower half's top removed:
18000 pi - (784 pi 13 + 8 A) = 15 572.758 mm3, A = 784 acos(1/14) -
2 sqrt(780) the area of a disc of radius 28 beyond a chord 2 from its
centre, the riser reported as Modified by a face with six edges (its edge on
the removed face in three pieces, mitcad#4194). Volumes within 1e-6.
MitCad's Shell on the same bodies: geometry.shell_step_of_removed_face (one
valid solid of the exact volume, the riser keeping its name, the wall's end
past the step open below, the flush pad hollow).

The cause: with an inside offset the offset of a face standing on a step
of the removed face (a concave edge toward a kept face in the removed
face's outline) meets the removed face's surface past the step, outside
the removed face, and the wall's end lies there, facing the other way. The
offsets of the removed face's other neighbours met it within its own
bounds, so their sections stopped at the step, 2 short of the riser's
wall: in the OCCT lab (the offset shape traced before the shells were
selected) the side walls' offsets kept their whole planes, the cap's image
was the whole removed face, and the wall fell apart into four shells, of
which SelectShells kept one face: not done. The patch: the cap with steps
met on its surface enlarged, the steps among its edges to intersect, the
sections crossing a step split there with both pieces kept, the wall's
end past the step built first (the step's pieces reversed, the riser's
section and the other sections' pieces outside the cap), the cap's own
part from the step's pieces left over, the riser given the step's pieces
in the result (BRepTools_ReShape, reported as Modified) and those pieces
taken as free borders by SelectShells. The riser's section is reversed on
the riser's offset only, not on the cap: reversed on the cap (as a boss's
rim's section is, patch 3991) it flipped the side the crossing walls'
sections were kept on there (traced on a pad flush with a side: its walls'
ends were cut off the side wall's section).

Left (mitcad#4194): a kept face meeting the removed face along several
edges with a step between (the pad flush with a side): the side's section
with the removed face enlarged is one edge, the image of both of the side's
edges, never split where the pad's walls end on it; unrestricted, the wall
came out valid but 288 mm3 too large (the pad's inside left solid), so
StepEdgesOnCap takes no step on such a removed face (not done, as before).
A curved wall meeting a step (a disc with its half raised, the lower half's
top removed) is not done, as before.

A step is a corner, concave by a degree at least (StepEdgesOnCap's angular
tolerance). With Precision::Angular() as the tolerance, the bundle check
of 10.12.2026 failed cli.shell_sharp_reported: GitHub #645's loft cut to a
slot, its top edges rounded 2 mm, shelled 3 mm inside, Sharp, the top
removed (the roundings vanishing, patch 2494) was no longer done. Traced in
the OCCT lab on MitCad's thick-solid input of that shell: two edges where
roundings along the slot's long sides meet the top tangentially came out
concave in the noise of that tolerance (tangential at 1e-4 and 1e-2), and
the top was handled as stepped. With a degree: 26 653.3 mm3, valid, as
before the patch (lab case 4194-loft-slot-rounded-top-no-step, 1 to 3 mm:
9595.7, 18 284.9, 26 653.3).

In the OCCT lab (case 4194-thick-solid-step-of-a-removed-face: the stepped
block with each top removed, the pad in the corner and the pad flush with
the side): the lower top 14 304.000, valid, 16 faces; the upper top
14 592.000 as before; the pad in the corner 10 504.000, valid, 18 faces;
the pad flush with the side not done. The shared set's 240 cases: 2
differ, this one (the lower top and the corner pad not done before) and
3638-offset-arc-join-volume (joins by arcs, which the patch does not reach;
its edge order and last digits vary from run to run). OCCT's offset group
against the chain without the patch (10.12.2026): nothing fixed or
broken, 682 the same, 130 failing both ways, 1193 skipped by the lab, and
offset/shape_type_a/A1 in its last digits (0.0709518 without, 0.0709586
with the patch: the two volumes earlier proofs record, run to run).

### The follow-up mitcad#4194

Both cases left above are done, each one valid solid of the exact
construction's volume.

The pad flush with the side. Traced in the OCCT lab with StepEdgesOnCap
taking the removed top's steps: the side's offset face came out right (its
section with the top cut at 22, 38 and 40, the part between the pad's walls
running up into the pad), but the top's own part had no bound beside the
side's first edge. With the top met enlarged, ContextIntByInt computed the
side's section once, for one of its two edges on the top; for the other,
sectionStoredOn found it stored already and the edge got no image at all,
so TrimEdges gave it the side's own offset edge, on the side's offset face
only. The top then held the section's piece of one edge (38..58), not of
the other (2..22), the step at x = 20 was not cut, the wall's end under the
pad found no loop and the top's image was its whole outline: not done. Now
an edge of a face meeting the top along other edges too, none sharing a
vertex with it, gets a section of its own on a top with steps
(apartFromFacesOtherEdges); TrimEdges trims each at the joins of its own
edge's ends (2..22 and 38..58), and the steps and the wall's end past them
come out as for the pad in the corner: 10 504.000, valid, 20 faces (the
top's rim 344 mm2, the wall's end under the pad's walls 64 mm2, a U 2
wide). StepEdgesOnCap still takes no step where a face meets the top along
several edges that are themselves concave (a chain of them): with that
exclusion dropped, the lofted body of the shared cases 2433, 2462, 2494 and
2535 (its open top meeting a face along such a chain) took those edges as
steps and its 3 mm thick solid (26 653.3) was not done.

The half-raised disc. The cylinder's seam runs up to the step's end at
(30, 0, 15), and above it the riser's edge to the cylinder. The image of
the top's arc is the whole circle of radius 28 at z = 15; on the
cylinder's offset face ConnexIntByInt cut it only at its wire neighbours'
images, the seam's (at (28, 0)) and the riser's other edge's (at
(-27.928, 2)): the riser's edge at (30, 0) is the seam's neighbour in the
wire, not the arc's, and the two images were never intersected. TrimEdge
then kept the arcs over the top's edge (TrimOverOrigins), stopping at the
seam's image, and the wall's end past the step lacked the arc from (28, 0)
to (27.928, 2): not done. Now TrimEdges puts on such a whole circle the
vertices of the step traces (the riser's section with the top) lying on it
(addStepTraceCrossings: the corner (27.928, 2, 15) of the riser's,
cylinder's and top's surfaces, a vertex already of the riser's section and
of its edge's image); TrimOverOrigins carries the run on past a vertex off
the step traces to the next vertex on one (from the seam's image on to
that corner), and TrimEdges, for a single image cut so across its curve's
origin, takes the second piece as the pieces of a section do
(addSecondPiece). 15 572.8 in DRAW's six digits, valid, 10 faces; a Boolean
of the exact construction gives the same, and the two differences of the
result and it are empty both ways.

In the OCCT lab (the new case
4194-step-beside-a-face-met-twice-and-a-curved-wall, and the case above):
the pad flush with the side 10 504.000, valid, 20 faces; the disc
15 572.800, valid, 10 faces; the lower top, the upper top and the pad in
the corner as above. The shared set's 241 cases: 3 differ, the two 4194
cases (the cases above, not done without the patch) and
3638-offset-arc-join-volume in its edge order only. OCCT's offset group
against the chain without the patch (2006 cases, 813 run): we fix 0, we
break 0, 130 failing both ways, compshape/A3 random (an arc-join thick
solid that flips from run to run, see 2463), shape_type_a/A1 in its last
digits (0.0709518 without, 0.0709586 with the patch, as recorded above).

## 4214

[4214-brepfill-filling-approximation-keeps-tangency-along-g1-bounds.patch](../opencascade/4214-brepfill-filling-approximation-keeps-tangency-along-g1-bounds.patch)

Test: geometry/tests/port/p4214-filling-keeps-tangency-at-a-joint-in-line.cpp
(ctest geometry.port.4214), OCCT's filling alone: two arcs of radius 5,
75 degrees each, meeting in line at a joint in the plane x = 0 and bending
opposite ways, each extruded 10 along -x; a filling G1 to both faces and
closed by three G0 lines 15 along +x, with MitCad's boundary fill's
settings. Without SetApproxG1Tolerance the filling's normal turns from the
faces' by more than 0.01 rad within 3.5 mm of the joint (0.0232 in the OCCT
lab); with 0.002, under 0.002 rad along both arcs (0.0003 near the joint,
0.0010 beyond), the area within 0.01 mm2 of before; with arc B run either
way. Without the patch the test does not compile (the setter is the
patch's).

In the OCCT lab: case 4214-filling-g1-joint-of-two-faces-in-line (the same
S, the arcs run out of the joint or one into it, the faces extruded or
ruled and twisted 10 degrees, fillingparam -g 0 and 0.002): near the joint
0.0232 to 0.0235 rad without the angle, 0.0001 to 0.0014 with it, the areas
within 0.002 mm2; the twisted faces' far corners (where a G0 line leaves the
twisted face's tangent plane) 0.065 and 0.08 rad both ways. Exploring
(scratch runs, not kept): the plate's settings do not change the turn at
the joint (15, 30 or 60 points, 2 or 4 iterations: 0.0232 to 0.0235), more
patches do (20: 0.012, 50: 0.008, 100 of degree 12: 0.0013, 400 of degree 14
with 45 points: 0.0006): the plate is tangent, its approximation is not.
OCCT's joint test of two G1 curves (GeomPlate_BuildPlateSurface::Intersect)
found every joint of these cases compatible.
Of the lab's shared set (243 cases, on the chain with 4174) 2 differ: this
case (fillingparam -g is unknown without the patch, so -g 0.002 gives
OCCT's approximation there) and 3638-offset-arc-join-volume (its edge
order varies from run to run). The option is off by default, so nothing
else can change.
The reported design (mitcad#4214, GitHub mitcad/Mitcad#1393's surfaces
round a hole, unstitched): core.boundary_bodies_reported, its limit near
the joint of the two swept surfaces tightened from 0.06 to 0.005 rad.
The before/after proof (`tools/occt-port-proof.py 4214`) is still to run.

## 4249

[4249-geombndlib-periodic-bspline-box-of-a-range-shorter-than-the-parametric-confusion.patch](../opencascade/4249-geombndlib-periodic-bspline-box-of-a-range-shorter-than-the-parametric-confusion.patch)

Test: geometry/tests/port/p4249-periodic-spline-box-of-a-range-shorter-than-the-parametric-confusion.cpp
(ctest geometry.port.4249), OCCT alone, on a closed periodic cubic
B-spline outline of 8 poles, 2450 mm across, extruded 1000 up, and a box
notch 150 x 150 x 500 with its centre on the outline at the top, flush
with it: the outline's box over a range of 6e-10 at its crossing with
x = -75 within 1e-3 of the crossing (before: the whole outline's); the
line along the notch's top edge at x = -75 against the outline's top edge
one vertex at (-75, 720.158, 1000) of tolerance under 1e-4 (before: the
line's start (-75, 645, 1000) grown to 75.158); the exact cut valid, 7
faces, the top with 5 edges and the notch's 4 faces, largest tolerance
under 1e-4 (before: 150.158, the top with 2 edges). MitCad's Cut of the
same: geometry.notch_flush_with_spline_top (7 faces, the notch's 4,
largest vertex tolerance under 1e-4).

The cause, traced in the OCCT lab: the edge intersection
(IntTools_EdgeEdge, the outline taken as the first curve) narrowed the
outline's range to the crossing at once (6e-10 of its period of 8); the
box of that range (GeomBndLib_BSplineCurve::Box) was the whole outline's,
as ElCLib::AdjustPeriodic with Precision::PConfusion() takes a range that
short as a whole turn, so the line's range stayed from 0 to 95.9 of its
150 mm. BOPAlgo_PaveFiller::PerformEE then took the range's start as the
line's start vertex (IntTools_Tools::IsOnPave1 of the range's end) and
grew it by 75.158 to cover the crossing; the same on the box's other top
edges merged the notch's four top corners into one vertex at the middle of
its back edge. The kernel's offset of that body found no loop for its
faces ("the offset faces do not close up").

In the OCCT lab (case 4249-notch-flush-with-top-of-extruded-spline): the
cut flush with the top 10 vertices, largest vertex tolerance 5e-6, valid,
7 faces, the top with 5 edges (before: 7 vertices, 150, the top with 2
edges); the edge pair's vertex 1e-7 (before: 75); the cut 1 mm taller as
before. The thick solid of the clean cut (wall 10 inside, the top removed)
is done but wrong, as that of the cut 1 mm taller is with and without the
patch (9 faces, the removed top rebuilt across the opening, no inside wall
along the notch): a separate fault of the kernel's offset of a notched
surface of linear extrusion (an elliptic prism the same, a cylinder and a
block right; case 4249-thick-solids-of-notched-spline-extrusions, whose
`top-kept` counts faces of the removed top's area, so the plain extrusion's
1 is its bottom), left to mitcad#4257. The shared set's 247 cases: 4
differ, the two 4249 cases, 3638-offset-arc-join-volume (its last digits
and edge order vary from run to run) and 3817-web-strip-cusps (its
reference log was cut off when an earlier run of the set was stopped; the
slot's 78 results are those of a complete reference log of the chain of
10.12.2026). In case 4249-thick-solids-of-notched-spline-extrusions the
block with the same notch (no spline) was not done on the reference and
is right with the patch, after the same session's failed offsets of the
spline bodies, which differ between the two; not traced further. OCCT's
boolean and offset groups against the chain without the patch
(11.12.2026): nothing fixed or broken, no result changed, 3988 the same,
132 failing both ways, 1979 skipped by the lab.
The before/after proof (`tools/occt-port-proof.py 4249`) is still to run.

## 3996

[3996-chfi3d-kpart-cut-across-a-seam-to-the-end-on-the-other-contact.patch](../opencascade/3996-chfi3d-kpart-cut-across-a-seam-to-the-end-on-the-other-contact.patch)

Test: geometry/tests/port/p3996-rounding-cut-by-a-hole-across-its-seam.cpp
(ctest geometry.port.3996), OCCT's fillet alone: a block with a hole of
radius 19.5 through it and a void under its ceiling z = 0 that leaves a
pillar whose convex vertical corner, rounded with 10, runs from a side wall
to where it touches the hole's wall tangentially. The arc where that
rounding meets the ceiling is rounded with 3, once with the hole
cylinder's parameter 0 inside the stretch where the hole cuts the new
rounding and once away from it: both one valid solid of 12 faces, one
torus the only new face, 19.80 mm³ added, the same within 1e-4. Without the
patch the first adds 17.70 with 13 faces (a walked B-spline patch at the
end).

The cause: near its end at the hole the torus's contact on the ceiling
leaves the ceiling over the hole, and the hole's cylinder cuts the torus
(ChFi3d_KPartCutToEnd) from that point to the end, where the cut meets the
contact on the first rounding (all three surfaces touch there). Where the
cut crosses the cylinder's own seam, the intersection comes in lines split
at the seam, the end being an end of several of them. ChFi3d_KPartCutCurve
(patch 0650's join of lines that meet end to end) found a point on a line
by its projection only, so the end lay on no line and no cut was made; the
walk then rolled the ball on the hole's wall to the end. The patch, for
an end given where the cut meets the other contact at an open spine's
end: the point is also on a line whose end it is, and a join with a part
of no length there (its point at the end the lines share) is no join,
the others still sought; before, the part threw
(Geom_TrimmedCurve::U1 == U2) and failed the whole cut beside the one
join across the blend. At other points, and round a closed edge, such a
part ends the cut as before and the blend is walked: a first version
applied it to every cut, and a closed disc's rounding over a hole with a
rounded rim (geometry.suite.fillet_overflow's turned disc, its line 1551,
both holes) was cut into an invalid solid (8 faces, 1318.85 and 1319.04
mm³ where the walk gives the exact 1318.33 with 9). In the lab with the
disc rebuilt in DRAW (case 3996-bundle-677-roundings-and-ring-chamfers):
valid, 1318.33 mm³, 9 faces with and without the patch now.

The second part's seam prolongation (both sides of the seam, each with
its p-curve, in ChFi3d_ProlongEdgeAlongIso and
ChFi3d_ProlongEdgeBeyondVertex, and the seam side of such a crossing in
ChFi3d_KPartChainPieces) applies only to the cut across the face's own
seam (ChFi3d_KPartCutAcrossOwnSeam); a first version applied it to every
chain of analytic pieces, and the ring floor of
geometry.dressup_consumes_face.ring (a pocket's floor rim chamfered 2.55
where a bore of radius 26 leaves the floor 0.6 wide, the bore's seam
running down from the floor under the chamfer) changed: in DRAW 32 faces
and 24290 mm³ where every chain without the patch gives 31 and 27051, and
MitCad's chamfer left 8 slivers of the floor (0.0024 mm² each, the test's
line 1448). Same with and without the patch now (the lab case's ring rows).

Two more failures of the bundles that held the patch,
geometry.fillet_web_pocket_cusps (the right strip refused as "fillet
produced an invalid shape" where the test wants the open result's cusp
words) and cli.sketch_followed_steps_reported (Chamfer34 of a reported
design refused), narrowed the patch to the cases it was made for:

- The given end on the cut's lines' ends (the first part) applies only in
  the cut to the end (ChFi3d_KPartCutPiece's GivenOnLines, set by
  ChFi3d_KPartCutToEnd and in the cut across the face's own seam), and
  only where the face beyond runs across its surface's seam (a seam edge
  of its own, or its parameters across the period's bound), which is what
  splits the lines. The other cuts with given ends (over gaps, across
  notches, the corners' cuts) and the cut to the end by a face with no
  seam keep the join as before.
- The given end standing for a missing neighbour piece in
  ChFi3d_KPartChainPieces applies only in the cut across the face's own
  seam (OwnSeam), as the seam prolongation does.
- The cut across the face's own seam is made only where the face beyond's
  edge with the face the contact leaves is convex (the test's hole wall
  through the ceiling): the face beyond, grown past that edge along its
  seam up to the cut, then runs through the space beside the body, where
  the rounding is. Where that edge is concave (a boss standing on the face
  the contact leaves), the face grown past it would run inside the body,
  and there is nothing to cut by. The web's right strip picked as a face
  (its outer edge runs tangentially into the large boss's foot 2 mm from
  the boss's seam, the foot rounded too) was cut by the boss's wall there:
  in DRAW, the strip's five edges in the body's edge order, another open
  result (37 faces where the chain without the patch gives 36; reversed 38
  and 37), and in MitCad's fillet a face crossing itself. Lab case
  3996-web-strip-foot-at-the-seam (both orders, blend and mitcadblend): the
  same as without the patch now.

Chamfer34 still failed in the next bundle (its "is wider than face ...
(chamfer produced an invalid shape)"). Its body, exported at the timeline
marker before it, rebuilt in the OCCT lab (case
3996-bevel-into-a-boss-at-its-seam, the body beside it): an arm whose start
face's outline, an R8 arc and two straight sides 12 apart, is bevelled 0.6;
the sides run tangentially into an R6 boss that stands below the start
face, and the boss's own seam lies 0.6 mm above one side's tangent line,
between that line and where the bevel's contact on the start face crosses
the boss's circle. The cut across the face's own seam grew the boss's wall
past the start face up to the bevel on both sides' ends: two shells and
2415.87 mm³ (the input 2382.21) where the chain without the patch gives
one shell and 2352.95. It was the cut across the own seam, not the given
end on the lines' ends (switched off alone, no change); the boss's edge
with the start face is concave, as the web strip's boss foot is, and the
convexity rule above (which replaced a first rule about rounded edges)
leaves both as without the patch.
- One more change found on the way: a join with a part of no length at a
  point not given now makes that part as before (a closed line's whole
  period; on a line with ends it throws and the blend is walked). The
  patch had made it end the cut, which changes cuts on closed lines such
  as a bevel's plane across a rounded wall.

The test's second case, the same block made deeper (to y = 25) so that
the hole's wall closes round above the ceiling: the wall is one face whose
own seam edge runs up from its edge with the ceiling, under the rounding
with the hole's parameter 0 at -15, -10 or -5 degrees. The cut crosses
the seam's prolongation below the ceiling; ChFi3d_KPartCutPiece's one
piece refuses the seam's vertex under the blend, and the end was walked:
17.80 mm³ added with 14 faces where 19.90 is added with 12 faces with the
seam at 180 degrees. The patch's second part
(ChFi3d_KPartCutAcrossOwnSeam): the cut in two pieces of the one torus,
one on each side of the seam (ChFi3d_KPartChainPieces with the face
beyond round to itself), the seam prolonged down to the cut on both its
sides (each with its side's p-curve and orientation), each piece's curve
on the wall moved into the wall's period, and the wall's edge with the
ceiling from the seam's vertex to the end, wholly under the rounding, cut
away. Now 19.90 with 12 faces at every seam position.

The design of the ticket (the eighth link of the `.f3d` fillet-chamfer
fallback chain): two such arcs, mirror images. On the file's stored body
before the rounding: without the patch one adds 20.924 mm³ and the other
18.798 (with the walked patch); with it each adds 20.924, 36 faces, 41.85
mm³ in all against the stored design's 41.82 by the same measure. The
import's own body before the rounding has the hole's wall with its own
seam edge running up from under the rounding (the second case): with the
first part only one arc still failed there; with both parts each arc adds
20.92, both 41.82 mm³ (32254.1378 against the stored 32254.1377), 36
faces, valid.

In the OCCT lab (case 3996-rounding-cut-by-a-hole-across-its-seam, both
bodies): as the test. The shared set's 209 cases: 3 differ, this one,
3638-offset-arc-join-volume (its edge order varies from run to run) and
3972-chamfer-free-end-at-a-cut-breaking-its-loop (a case of a patch of
another branch; its run without this patch printed nothing). OCCT's blend
and chamfer groups: 670 the same, 37 failing with and without the patch, 47
skipped, none fixed, broken or changed. The offset groups were not run:
the patch changes ChFi3d only.

mitcad#4436 (the eleventh link of the `.f3d` fillet-chamfer fallback
chain): the test's third case, a wall (x 0 to 10, up to z 10) standing on
a plate (x -20 to 0, up to z 4), both 20 deep, a hole of radius 2.1 about
(-4, 10) through the plate, the wall's foot rounded with 2. The hole's rim
reaches 0.1 under the rounding (to x -1.9, the contact at x -2): the
contact leaves the plate over the hole and comes back, and the hole's wall
cuts the rounding in between, a chain of two pieces from the wall round to
itself (ChFi3d_FillKPartGaps, ChFi3d_KPartChainPieces). With the hole's
parameter 0 at 0 degrees its seam runs up from the rim inside that
stretch, and the cut crosses the seam's prolongation 0.0025 above the
plate; the narrowed patch took that crossing as one edge of the face, as
before patch 3996, and the prolongation bounded only one side of the seam:
the hole's wall had an open wire and the solid was not valid (10 faces,
the volume right). Now that crossing is taken on the seam's two sides and
prolonged on both, as in the cut across the face's own seam, in a chain
from a face round to itself: one valid solid, 10 faces, 17.168 mm³ added,
the same with the seam at 180 degrees. The reported design: a U-shaped
tongue's foot rounded with 2 over three such holes, one with its seam
under the rounding; in DRAW on the replay's body before the item, 32 faces
and 7682.737 mm³, valid (the stored 7682.731, 32 faces), where the
narrowed patch gave the same faces but an open hole wall, and MitCad's
fillet then built the item another way, 42 faces and 7706.38 mm³, and fell
back.

The first version of the patch applied the prolongation on both sides to
every chain and broke the ring floor above (32 faces, 24290 mm³): its
chamfer over a narrow face is computed twice (ChamferOverNarrowFace, the
stripe computed again after `Stripe->Reset()`), and the first pass's
prolongation of the bore's seam stayed in the data structure. Taken once
on each side, the leftover stood for the other side, so without the patch
the volume came right (27051 mm³, 31 faces) though the solid was not
valid; on both sides each side had it twice and the bore's wall was split
into a band between them. ChFi3d_RemoveEarlierProlongation now takes a
curve with the same ends and middle off the face, and marks it no longer
kept, before the seam's prolongation is put on: the ring floor (2.55, no
rounded corners) then came out one valid solid of 31 faces, 27051 mm³.

That ring was sent back from the bundle all the same
(geometry.dressup_consumes_face.ring, cli.chamfer_remnants_reported):
the valid solid has, at each sharp corner, a piece of the floor of 0.0024
mm² where the bevels' contact lines cross 0.03 outside the bore (the exact
shape has it), and the kernel's defeaturing refuses to remove each of them
("Unable to remove the feature", in DRAW with all eight and with each
alone), so MitCad's chamfer kept them with its warning; without the change
the shape is not valid and MitCad's chamfer goes on past the narrow floor,
where no piece is left. With the corners rounded 1 the chamfer left faces
without names. The change is now a rounding's only (the stripe's spine no
chamfer's): a chamfer's chain keeps the one-sided prolongation, and the
three ring rows give the chain without the patch's shapes again (29813.23,
28911.85 and 27050.97 mm³, none valid in plain DRAW), while both 4436
cases stay as above.

In the OCCT lab (cases 4436-foot-rounding-over-a-hole-at-its-seam, the
synthetic body at both seam positions, and
4436-wall-foot-rounding-into-a-tangent-face, the design's body, by blend
and mitcadblend, in the edges' order and reversed): as above. The shared
set, with the change applied to chamfers too: 6 of 275 cases differed from
the chain without the patch: those two, 3996-rounding-cut-by-a-hole-across-its-seam
as before, the ring rows of 3996-bundle-677-roundings-and-ring-chamfers
and 3739-bundle-677-seam-cases (the sharp-cornered ring valid, the rings
with corners rounded 1 27052.40 and 26929.71 mm³ instead of 29813.23 and
28911.85), the 3739 case's holes as with the patch before, and
3638-offset-arc-join-volume (its edge order varies from run to run).
OCCT's blend and chamfer groups then: 670 the same, 37 failing with and
without the patch, 47 skipped, none fixed, broken or changed. With the
change a rounding's only (the shared set now 297 cases): 7 differ, the
two 4436 cases, 3996-rounding-cut-by-a-hole-across-its-seam, the 3739
case's holes as before, 3638-offset-arc-join-volume's edge order, and two
cases newer than the earlier run, 3844-shell-offset-closed-chamfer-band-at-a-seam
(all its bands valid, none built without the patch) and
4372-round-top-notch-open (its row cyl-17.9-a still not valid, 10737.26
mm³ instead of 10737.39), both the same with the self-round chain's
change switched off, so the patch's earlier parts; the ring rows are the
chain without the patch's again.

## 4265

[4265-chfi3d-rounding-end-cut-by-the-end-face-from-where-its-contact-left-the-wall.patch](../opencascade/4265-chfi3d-rounding-end-cut-by-the-end-face-from-where-its-contact-left-the-wall.patch)

Test: geometry/tests/test_fillet_keyhole_junction_end.cpp (ctest
geometry.fillet_keyhole_junction_end), MitCad's own extrusion, bevels and
roundings: the keyhole body (a head of radius 3.5 with a hole of 1.5, a
stem 2 wide, 3 high; the hole's and the rim's bottom edges bevelled 1 so
that the bevels meet at z = 0, the rim's bevel rounded into the rim with 2,
the hole's and the rim's top with 1), the stem walls' junction with the
head rounded with 1 (eight edges, a chain a side): one valid solid, nothing
below z = 0, the edges and vertices below z = 1.5 within 1e-3 (all within
0.01), the bottom one face grown, the volume added within 0.01 of the
stored design's 0.592. Without the patch the bottom end is cut off the
plane (edges of 0.22 and 0.44 mm, faces down to z = -0.29).

In the OCCT lab: case 4250-junction-rounding-ends-on-the-bottom (the
import's replay of the design before the rounding, the same eight edges
with `mitcadblend` 1): before, valid by the checker with edges of 0.22 and
0.44 mm at the bottom end, zmin -0.2929, 0.595 mm3 added; with the patch
one valid solid, zmin 0, the bottom end's edges tight (the two cuts and the
bottom's edge prolonged 0.653 from the vertex), 0.5976 mm3 added (0.599
measured to 1e-9; per side 0.149 below z = 1.5 and 0.150 above, nothing
below z = 0). Its one loose edge left (0.002 mm) is the top end's, which
the patch does not change: there the walls' contacts leave the walls
across their top edges into the stem's top, and the stem's top cuts the
rounding nearly tangentially along the top torus's rim.
On the body MitCad's own steps build (the test's body before the rounding,
written out by the test) the bottom end's vertex where the wall's contact
leaves the wall kept 0.42 mm, the tolerance the junction of the two pieces
gave it to cover the gap to the last piece's start on the wall's plane
(also on the replay, where the case measured edges only); the patch's
second round sets it from the curves that end there: both bodies' vertices
below z = 1.5 now tight, 0.597 mm3 added on MitCad's body (0.598 on the
replay), the loosest vertex left 0.0013 mm at the top end.
Of the lab's shared set (249 cases, on dev's chain up to 4214, before
4019 and 4249 were in dev; not run again on the chain with them) 2 differ:
this case (zmin_r -0.2929, now 0) and 3638-offset-arc-join-volume (its
edge order varies from run to run). OCCT's blend and chamfer groups
against the chain without the patch: 670 the same, 37 failing both ways,
47 skipped; none fixed, broken or changed (the shared set and the groups
run again after the second round: the same). At the port's tip the patch
reverts alone: of the patches after it only 3686 changes the same file
(ChFi3d_Builder_C1.cxx), in other places (its includes and after
PerformPivotAtStepEnd). The proof on dev's chain (OCCT 8.0.1 and 494
patches, mitcad#4321): with the patch the test passes; with it reverted
three of its checks fail, the ones on the bottom end: the lowest point
below z = 0, the largest tolerance below z = 1.5 over 1e-3 and the
largest tolerance over 0.01; its other checks (one valid solid, the volume
added, the bottom one face grown) pass both ways.
It fails without the patch (shown 2026-12-11 by tools/occt-port-proof.py).

## 4307

[4307-brepoffset-thick-solid-dome-through-a-slanted-side.patch](../opencascade/4307-brepoffset-thick-solid-dome-through-a-slanted-side.patch)

Test: geometry/tests/port/p4307-thick-solid-dome-through-a-slanted-side.cpp
(geometry.port.4307), OCCT's thick solid alone
(BRepOffsetAPI_MakeThickSolid, 4 inside and outside, sharp joins, Skin,
tolerance 1e-6): a block x -40..17.45, y -40..40, z 0..40, its side at
x = 17.45 turned 15 degrees in about its bottom edge, a dome joined (a
quarter disc in x = 0 revolved half a turn about -z through x > 0) poking
out through that side only, the bottom removed. The lens (a dome of 30
about the origin, on the bottom) and the cap (a dome of 20 about
(0, 0, 8) on its own flat foot at z = 8): each one valid solid whose volume
is the body's less the cavity (inside) or the grown body's less the body
(outside), the cavity and the grown body built apart as the union of the
block and the dome each moved by 4 (faces along their normals, the bottom
kept at z = 0), within 1e-5. In the OCCT lab: the lens 53 103 against
53 102.4 inside and 66 221 against 66 221.3 outside, the cap 52 022
against 52 021.6 and 65 043 against 65 043 (DRAW prints six digits).
Without the patch the lens and the cap are not done, inside and outside;
with the first change alone the cap builds and the lens does not.
MitCad's Shell on the reported design: the
`shell_reported1496_whole.json` case of cli.shell_reported (MitCad Cloud
report #1496: the whole design, 4 mm inside Sharp, the bottom open).

The cause, traced in the OCCT lab on the lens (the offset shape before its
shells were selected, the trimmed sections on each face): the dome's
offset face kept its whole enlarged surface in a shell of its own and the
wall fell apart into three shells, of which SelectShells kept the side
walls alone (not done, BRepOffset_UnknownError). The section of the dome's
offset (a sphere of 26) with the slanted side's offset is a whole circle,
cut at two points (y = ±22.34) by the bottom's plane; TrimOverOrigins
(patch 2050) kept the right run, parameters 4.559 to 8.055, across the
circle's origin, but with no vertex there TrimEdge fell back to 1.724 to
4.559, the arc below the bottom's plane. Second, the dome's foot splits the
side's edge on the bottom in two (y -40..-24.4 and 24.4..40), and the
bottom is whole under the dome, so its section with the side's offset is
one line past both edges. ContextIntByInt gave it to the first edge; the
second found it stored and got no image, and the side's offset edge
itself, 4 sin 15 = 1.035 below the bottom, stood for it: the dome's section
met it at z = -1.035, past the bottom, and the dome's loop ran down to it.
The patch: where TrimEdge may cut an edge in two and the run crosses the
curve's origin without a vertex there, a vertex is made at the origin;
and each edge of a kept face apart from the face's other edges on a cap
gets a section of its own on every cap (patch 4194 did so on caps with
steps only).

The reported body, rebuilt in the lab from its sketches (the sweep's
pieces fused and cut flat, the wedge cut off, the dome revolved and
joined, unified, its spindle face put on its torus as MitCad's Shell does
before the offset, mitcad#4048): before the patch neither Sharp nor
Rounded was done at any thickness; with it Sharp builds, 4 mm inside
20 932.5 mm3, 1 mm inside 5924.48, 4 mm outside 28 620.6, each valid. The
same body without its spindle piece: 19 594.7, 5603.81 and 27 496.6, not
done before. Rounded still fails on it ("no parameter on edge" inside,
not done outside; left, mitcad#4311). The mirrored whole
design could not be rebuilt in DRAW (DRAW's unification of the two
halves leaves an invalid solid, MitCad's a valid one of 9 faces); it is
checked with MitCad's Shell (cli.shell_reported).

The whole design (the third change, after the bundle check of 11.12.2026
failed its cli.shell_reported case with "the offset faces' vertices cannot
be joined"): the body as MitCad's Shell hands it to the kernel, dumped with
MITCAD_SHELL_DUMP (9 faces: the mirrored dome's sphere, the top's torus,
the two halves of the side's spindle torus meeting smoothly at the mirror
plane, two slanted planes, two sphere pieces, the bottom), restored in the
lab. Traced: IntersectEdges' FuseVertices met a chain of five vertices, one
at x = 0 and four at x = ±10.23 (20 mm apart), linked through one edge of
tolerance 9.42: the offset of the smooth edge between the top's torus and
a side half, extended by ExtentEdge to 95 % of its circle. Its curve on the
side half's offset, a Geom_OffsetSurface of the spindle torus (minor radius
not below the major one, which BRepOffset::Surface leaves as an offset
surface), lay 8.000 off the circle over half of it (sampled: 0 on the
face's side of the axis, 8 = twice the offset beyond it, where the torus's
normal turns over). With the face's offset the torus of the offset minor
radius: -4 mm (inside) 27 780.2 mm3, -1 mm 7623.21 and 4 mm 35 343.6, each
valid, the wall within the body (its common with the body is its whole
volume); before, -4 not done (CannotFuseVertices), -1 an invalid shape of
7623.21, 4 valid. The cli case's earlier stage (the body before the dome,
three shells dumped from the same run) builds the same volumes as MitCad
stored with the chain before this change (19 213.8, 5489.86, 26 851.5).
Test 3 of the port test: the offset of a face on a spindle torus (10, 30)
outside its axis (v -0.5..0.5) and beyond it (v 2.6..3.6), 4 inside and
outside: the offset face's surface all round the tube at the offset minor
radius from the tube's centre circle within 1e-9 (r + d outside the axis,
r - d beyond it); before, 8 off where the surface's normal turns over.
In DRAW (offsetshape of such a face): 26 and 34 outside the axis at -4
and 4, 34 and 26 beyond it, all round the tube to nine decimals.

The third change in the OCCT lab (11.12.2026, the slot with the whole patch
against the chain without it): the shared set's 258 cases, 5 differ.
3044-spindle-torus-enlarged-to-its-apexes: OCCT's offset/shape_type_i/B8
(a horn torus 10, 10 over v 0..45 degrees, offset 1, complete) was not
done and builds now, 11 463.10, valid; the exact volume (the region
between z = -1 and 8.071 inside the torus of minor radius 11, by Pappus)
is 11 463.13. The port test geometry.port.2457 expected that case not
done (its unwinding kept no shell before this change); it now expects it
done, valid, within 1e-4 of 11 463.134 (test_torus_band_offset_done_since_4307,
section 2457). 4311-shell-rounded-dome-through-a-slanted-side and
4316-shell-rounded-outside-concave-edge-at-the-removed-face: their Sharp
lines build (19 594.7; 66 221.30 and 65 043.00, the first two changes,
this section's numbers). 3638-offset-arc-join-volume (edge order, run to
run) and 3739-notched-plate-times (a chamfer case, its reference log cut
short) are not from this patch. OCCT's offset group: none broken, 2 fixed
(shape_type_i/B3 and B7, as before), 670 the same, 129 failing both ways,
1193 skipped, and 12 changed, all on OCCT's horn torus (10, 10), whose
offsets are now tori: shape_type_i/B9 5233.5 to 5237.16 (OCCT's reference
5237.16; exact 5237.160 by Pappus), F9 8951.11 to 8951.52 (reference
8951.52), G1 3739.02 to 3739.13 (reference 3739.13), faces_type_i/K7
2155.41 to 2155.26 (reference 2155.26), and D5, D6, K1, K4, K5, K8, K9 and
shape_type_a/A1 in their last digits (A1 as before).

In the OCCT lab the shared set's 249 cases: 2 differ, neither from this
patch (3638-offset-arc-join-volume, whose edge order varies from run to
run, and 4250-junction-rounding-ends-on-the-bottom, patch 4265's own
change: the slot's reference was the chain without 4265). OCCT's offset
group against the chain without 4265 (the slot's reference; 4265 reaches
fillets only), the slot with this patch (11.12.2026): none broken, 2 fixed
(offset/shape_type_i/B3 and B7, BAD before, now passing), 681 the same,
128 failing both ways, 1193 skipped by the lab, offset/compshape/A3 random,
and offset/shape_type_a/A1 in its last digits (0.0709518 without, 0.0709586
with: the two volumes earlier proofs record, run to run).

## 3686

[3686-chfi3d-rounding-through-a-chamfer-mitre.patch](../opencascade/3686-chfi3d-rounding-through-a-chamfer-mitre.patch)

Test: geometry/tests/port/p3686-rounding-through-chamfer-mitre.cpp
(ctest geometry.port.3686), OCCT alone: a block 67.58 x 67.58 x 20.5
built as a box (its upright edges running up) and as a square pulled down
from its top (running down), its outline chamfered with 0.5 or 2 at the
top or the bottom, its four upright edges then rounded with 15: one valid
solid of 18 faces, four cones of 45 degrees on the roundings' axes 15 - d
across at the end face, no face other than planes, cylinders and cones,
the volume the rounded block's less the chamfer's triangle swept along the
rounded outline within 1e-7 relative.
In the OCCT lab (case 3686-rounding-through-chamfer-mitre, the same six
blocks): without the patch every result is invalid (14 faces, the corners
filled with self-intersecting patches; 91203.0 for 0.5, 95945.1 for 2),
with it valid with 18 faces and the volumes 89625.4 (0.5) and 89175.1 (2),
those of the blocks rounded first and chamfered after. Of the lab's shared
set (150 cases) only 3638-offset-arc-join-volume also differs: the same
topology and precise volume (0.07095860), its default-precision volume
and edge order varying from run to run (as in 3597's run; an offset, which
reaches no fillet code). OCCT's blend and chamfer groups against the chain
without the patch (754 cases): nothing fixed, broken or changed (670 the
same, 37 failing in both, 47 skipped).

## 4314

[4314-chfi3d-rounding-rolled-past-convex-edges-cut-by-the-faces-beyond.patch](../opencascade/4314-chfi3d-rounding-rolled-past-convex-edges-cut-by-the-faces-beyond.patch)

Test: geometry/tests/test_fillet_bar_through_wall_end.cpp (ctest
geometry.fillet_bar_through_wall_end), MitCad's own extrusions and join: a
block behind the wall y = 0 whose underside is z = -6 up to x = 5 and then
rises to z = -5 at x = 32, joined with a bar 9 wide (z -6 to 21, its long
edges rounded with 4) running slantwise out through the wall; the wall's
three concave edges with the bar's side towards +x rounded with 3: one
valid solid, nothing below z = -6, nothing at (-2, -1.8, -5.8) under the
bar's other rounding, the bottom end's corners at (7.6956 0 -5.9002),
(5 -0.6703 -6) and (1.6362 -3 -6) within 1e-3, the edges and vertices about
it within 1e-3, the added volume within 1 % of 143.54. Without the patch the
geometry kernel's build fails at the end vertex.

In the OCCT lab: case 4314-rounding-cut-past-convex-edges-at-the-end (the
import's replay of mitcad#4304's design before its Fillet44, the four edges
with `mitcadblend` 3; the body of case 4304-bar-rounding-end-tangent-to-the-
bottom): before, the walk rolled the ball on the wall's bottom edges from
x 6.648 to the end vertex, where the stripe vanished and the build threw
(`TopOpeBRepDS_DataStructure::Point`); with the patch one valid solid, the
rounding's end faces' corners at the stored design's points at both ends
((6.648 -98.352 -5.966), (5.766 -98.454 -6), (0.669 -101.521 -6) and their
mirror images at the top), nothing at the stub points, the edges about the
ends within 1e-4 (the body's own loosest edge, 0.528 mm, elsewhere, stays),
94.50 mm3 added (the stored design 94.48). Case 4314-synthetic-bar-through-
wall, the test's body made in DRAW (a box with its long edges rounded,
turned and fused): before, not built; with the patch valid, 143.54 mm3
added, its bottom end through the new end. Of the lab's shared set (255
cases) 4 differ: these three and 3638-offset-arc-join-volume (its edge
order varies from run to run). OCCT's blend and chamfer groups against the
chain without the patch (754 cases): nothing fixed, broken or changed (670
the same, 37 failing in both, 47 skipped).

## 4257

[4257-brepoffset-thick-solid-of-a-notched-surface-of-extrusion.patch](../opencascade/4257-brepoffset-thick-solid-of-a-notched-surface-of-extrusion.patch)

Test: geometry/tests/port/p4257-thick-solid-of-a-notched-surface-of-extrusion.cpp
(ctest geometry.port.4257), OCCT alone: an ellipse (semi-axes 1200 and
720.158) and the closed periodic spline of mitcad#4249 extruded 1000 up, a
box notch 150 wide (x -75..75, y 645..795) cut from the top down to z 500
(the ellipse also down to z 100); the thick solid 10 inside, sharp joins,
Skin, tolerance 1e-6, the top removed: done, valid, one solid of 13 faces,
the same solid as the wall by construction (the body less the outline
offset 10 inside in its plane, extruded from z 10 to the top, less the
notch grown by 10: the boundaries within 0.01 mm), the cavity, a
point under the removed top and the notch outside it, the bottom wall, the
notch's back wall and beside the notch inside it; the offset of the
elliptic body with no face removed done, valid, 7 faces. Before: 9 faces,
the top rebuilt across the opening, no inside wall along the notch, the
hollow outside and the point under the top inside; the offset with no
face removed done before as well. MitCad's Shell on the same bodies:
geometry.shell_notched_extrusion (the wall the construction's, every kept
face's inside named, the notch's four among them), which also checks the
refusal of a wall closed over a removed face's opening
(detail::closed_opening_error).

The solids are compared by points: points of every face and edge of
either within 0.01 mm of the other's faces. Volumes integrated (BRepGProp)
over these faces of offset and spline surfaces scatter with the precision
asked (the elliptic wall 8.8335e7 by default, 8.6151e7 at 1e-9, 9.2627e7
at 1e-6; the construction's 8.8357e7, which the analytic wall, the
ellipse's area less its inner parallel curve's with the notch, confirms),
and the spline bodies' far more. Booleans between the two can fail: in the
OCCT lab both differences had no face, for the ellipse and the spline, but
in a bundle check the cut of the spline's construction less its thick
solid failed, while every other check of the thick solid passed.

The cause, traced in the OCCT lab (the offset traced stage by stage on the
elliptic prism): the side's offset met the top in a closed section (a
B-spline from 0 to 1, closed where the outline closes), which the notch
cut in two pieces on the top, 0..0.7376 and 0.7624..1. TrimEdge trims each
between its vertices, the crossing with the offset of the notch's wall
(0.736 and 0.764) and the vertex at the closure; that vertex came out at
the curve's start (0) also for the piece at the end, which was trimmed to
0..0.764: across the notch. The side's offset was then built over the
opening, and the notch's faces' offsets were left out of the shell. The
patch takes such a vertex at the end of the closed curve within the
edge's range (ParameterAtClosure); with it the two pieces are 0..0.736 and
0.764..1, and the side's offset has the notch cut out of it (its area
5.917e6 mm2 instead of 6.003e6).

In the OCCT lab (case 4257-thick-solids-of-notched-extrusions, each body
built afresh: an offset widens its input's tolerances, and a second offset
of the same body in one DRAW session gave other results): with the top
removed, sharp joins, the elliptic notch flush with the top, 900 and 100
deep, 1 mm taller than the top and on the other side of the outline, and
the spline's flush, 900 and 100 deep and 1 mm taller, all 13 faces, valid,
the points OOIIOI (before: 9 faces, the ellipse's invalid, the spline's
valid, OIIIOI; the volumes 3.9e8 to 5.7e8 for a wall of about 9e7); the
cylinder's variants unchanged (13 faces, right); the plain extrusions, the
bottom removed and nothing removed as before (right). The shared set's 248
cases (on the chain with patch 4249): 4 differ, this case, the two of
mitcad#4249 (their spline flush and 1 mm taller: 9 faces 4.328e8 OIIIOI
before, 13 faces 9.486e7 OOIIOI with the patch) and
3638-offset-arc-join-volume (its edge order and last digits vary from run
to run). OCCT's offset group against the chain without the patch
(11.12.2026): nothing fixed or broken, 682 the same, 131 failing both
ways, 1193 skipped by the lab.

Left: the notch through the whole height (the side split at the
outline's closure into two faces on one surface; their extended offsets
coincide, and the 2D intersection of their sections with the bottom's
finds hundreds of crossings: 10 faces, invalid, mitcad#4259), and joins by
arcs (not done; the side's top edge's offset runs the wrong way round the
outline on a path the patch does not reach, mitcad#4260); a cylinder or a
block is right in both.

## 4292

[4292-chfi3d-chamfer-join-guide-forty-sizes-along-the-far-piece.patch](../opencascade/4292-chfi3d-chamfer-join-guide-forty-sizes-along-the-far-piece.patch)

Test: geometry/tests/port/p3172-notched-plate-rim-and-cap.cpp (ctest
geometry.port.3172), OCCT alone: its chamfer step, the top loop of the
1 mm spline plate with the notch at (0, -110), far from the closing point,
chamfered 0.4 across and 0.2 down as MitCad builds it, must take under
10 s (times the time scale), besides its results as before (one valid
solid; in the box 10 across at the seam the plate's chamfer). In
bundle-dev-762's check that step took 167.8 s of the test's 173.9 s; the
600 s limit the ctest had for it is gone (mitcad#4309).

In the OCCT lab on dev's chain up to 4249, before 4265 was in dev
(11.12.2026): the chamfer alone 91.5 s
without the patch, 33 to 76 ms with it (lab case
`3739-notched-plate-times`: chamfer_notched 33 ms, its whole run 1.6 s),
one valid solid. The shared set's 249 cases: 2 differ,
3172-notched-plate-rim-and-hollow (the chamfer's volume in the 6 mm box
about the notch 17.716830 against 17.716832, both ways still 0 against the
plate's chamfer less the notch) and 3638-offset-arc-join-volume (its edge
order varies from run to run). OCCT's blend and chamfer groups against
the chain without the patch: 670 the same, 37 failing both ways, 47
skipped, none fixed, broken or changed. 4265 changes other code
(ChFi3d_Builder_C1.cxx) and applies before it; not run again on the chain
with it.
The before/after proof (`tools/occt-port-proof.py 4292`) is still to run.

## 4259

[4259-brepoffset-thick-solid-of-a-side-split-at-its-closure.patch](../opencascade/4259-brepoffset-thick-solid-of-a-side-split-at-its-closure.patch)

Test: geometry/tests/port/p4259-thick-solid-of-a-side-split-at-its-closure.cpp
(ctest geometry.port.4259), OCCT alone: an ellipse (semi-axes 1200 and
720.158) and the closed periodic spline of mitcad#4249 extruded 1000 up, a
box notch 150 wide (x -75..75, y 645..795) cut through the whole height
(z -1..1001), which splits the side into two faces on one surface meeting
at the outline's closure; the thick solid 10 inside, sharp joins, Skin,
tolerance 1e-6, the top removed: done, valid, one solid of 13 faces, the
wall by construction within 0.01 mm (the body less the outline offset
inside in its plane, extruded from that height to the top, less the notch
grown by as much: nothing left of the thick solid less the construction
10.01 thick, nor of the construction 9.99 thick less the thick solid; a
cut against the construction 10 thick fails on the spline, see below),
the cavity, a point
under the removed top and the notch outside it, the bottom wall, the
notch's back wall and beside the notch inside it. Before: 10 faces,
invalid (BRepCheck_EnclosedRegion), about the whole body's volume (2.32e9
for the ellipse, 2.56e9 for the spline), every test point outside.
MitCad's Shell on the same bodies: geometry.shell_notch_through_extrusion
(the wall the construction's within the same band, every kept face's
inside named, the side's
two faces' and the notch's three among them).

In the OCCT lab: the thick solids 8.8838e7 (ellipse) and 9.4658e7 (spline)
against the constructions' 8.88385e7 and 9.46418e7 (vprops at its default
precision; at precision 1e-9 they scatter by percents on these offset and
B-spline faces). The thick solid less the construction 10 thick leaves no
face for both bodies; the construction 10 thick less the thick solid
leaves none for the ellipse, but for the spline the cut fails ("Building
2D curve of edge on face has failed", at every fuzzy value from 0 to
0.01), the thick solid's inside, an offset surface, lying nearly on the
construction's extruded approximated offset curve (a first reading of
"no face" there was that failed cut's empty result). Against the band
both ways leave no face for both bodies, at 0.01 and at 0.001 mm; the
construction 10.01 thick less the thick solid, the control, leaves the
band's skin (about 88000 mm3 for the ellipse, 90000 for the spline at
0.01). The lab case
4257-thick-solids-of-notched-extrusions reads `e-full-top` and
`s-full-top` 13 faces, valid, OOIIOI (before 10 faces, invalid, OOOOOO).
Of the shared regression set (248 cases), no other case changed: the one
other difference of the first run, 3638-offset-arc-join-volume, varies from
run to run (its edges come in another order, the volume at vprops' default
precision 0.0709518 or 0.0709646, the topology, the edges' lengths and the
precise volume and area the same), and the patched check is not reached in
it. OCCT's own offset group against the chain without the patch: 682 the
same, 131 failing on both, none fixed, broken or changed.

The cause, traced in the OCCT lab: at the bottom's vertex at the
outline's closure, BRepOffset_Inter2d::ConnexIntByInt intersected the
images of the bottom's two edges there (the sections of the two side
faces' offsets with the bottom's offset, both faces enlarged over the
whole period: two coincident curves), about 490 vertices on each, and
TrimEdge kept the range between the extreme ones. MeetAlongTangentEdge,
which skips that intersection where the two edges meet along a tangential
edge, saw three edges at the vertex but counted the edge between the
side's faces as a seam: that edge keeps both curves of the former seam on
the surface the two faces share, and BRep_Tool::IsClosed looks at the
surface only. The patch counts an edge as a seam only where the face has
it twice (BRepTools::IsReallyClosed); the bottom's sections are then
bounded where they cross the offset of the edge between the side's faces.

## 4364

[4364-brepfill-offset-wire-lone-circle-of-any-radius-needs-no-bisectors.patch](../opencascade/4364-brepfill-offset-wire-lone-circle-of-any-radius-needs-no-bisectors.patch)

Test: geometry/tests/port/p4364-offset-of-a-lone-small-circle.cpp
(ctest geometry.port.4364), OCCT alone: the planar faces of circles of
radius 0.5 (normal +z and -z) and 1 in the plane z = 0, and of radius 5 as
the control, offset with BRepOffsetAPI_MakeOffset with sharp and with round
joins: 0.1 outward, 0.1 inward and half the radius inward each give one
closed edge, a circle of the radius plus or less the distance (radius and
length to 1e-9 relative); an inward offset of the radius, and 0.1 more, is
not done. Before: the first inward offset of the circle of radius 0.5 ends the
process (a segmentation fault in MAT2d_Mat2d::CreateMat). MitCad's profile
offset of the reporter's circle (GitHub mitcad/Mitcad#1510, a sketch circle
of diameter 1): geometry.profile_offset_small_circle and, on the reported
design, core.profile_offset_reported.

The cause: BRepOffsetAPI_MakeOffset::Perform builds its BRepFill_OffsetWire
(BuildDomains) outside any error handler of OCCT's; BRepFill_OffsetWire::Init
tells a spine of one closed circle, whose offset needs no map of bisectors
(KPartCircle), by trying an offset of 1. Run the way the face's material
lies, that offset is inward, and KPartCircle refuses an inward offset of
the radius or more, so for a circle of radius 1 or less Init went on to
BRepMAT2d_BisectingLocus::Compute on the lone circle, and MAT2d_Mat2d::
CreateMat read a bisector from an empty list (MAT_ListOfBisector::Current,
a null item). Init now tries the circle with no offset, which tells the
lone circle of any radius; Perform, where KPartCircle then refuses the real
offset (an inward one of the radius or more), ends not done with no shape
instead of reading the map Init never made (for a circle larger than 1 that
path was reached before too, and failed inside Perform's own error handler).

In the OCCT lab: the case 4364-offset-of-a-lone-circle reads, for the
circles of radius 0.5 both ways round and 1, 0.1 outward and inward and half
the radius inward done with the lengths of the offset circles (3.769910,
2.513270, 1.570800 for 0.5; 6.911500, 5.654870, 3.141590 for 1) and the
radius and more inward not done, sharp and round joins alike. Before, every
inward offset of those circles crashed (DRAW caught the fault: `error`) and
only the outward ones were done; the circle of radius 5 reads the same
before and after (done, and not done from its radius inward). Of the shared
regression set (262 cases), no other case changed; the one other difference,
3638-offset-arc-join-volume, varies from run to run on the patched build
itself (three runs: volume 0.0709518, 0.0709646, 0.0709646, its edges in
another order), as noted in section 4259. OCCT's own offset, blend and
chamfer groups against the chain without the patch: 1352 the same, 168
failing on both, none fixed, broken or changed.

## 4166

[4166-brepoffset-thick-solid-tangent-cap-crossed-past-its-edges.patch](../opencascade/4166-brepoffset-thick-solid-tangent-cap-crossed-past-its-edges.patch)

Test: geometry/tests/port/p4166-thick-solid-tangent-cap-crossed-past-its-edges.cpp
(ctest geometry.port.4166), OCCT alone: a block 60 x 40 x 25 with its top
edges rounded 4 and a notch 4.8 x 4.8, 12.5 deep, centred on the top's
edge at y 20, its back wall at y 17.6 and at 17.0 (inside the rounding's
reach, y 16 to 20); the thick solid 2 inside, the intersection join,
Skin, tolerance 1e-6, the top removed: done, valid, one solid of the
body's volume less the cavity's (13963.82339 and 14005.02155 mm3 within
1e-6 relative), in the wall at the top's plane over the notch, in the
cavity just before it, in the wall under the rounding beside the notch
and in the cavity under the top beside it. Before (at 17.6): done,
invalid, about 1.2e15 mm3. MitCad's Shell of the same block:
geometry.shell_rounded_top_notch. How it works and what it does not
cover: [the topic](offset-removed-face-met-tangentially-2462.md#4166-the-top-crossed-by-the-offsets-of-faces-past-its-edges).

In the OCCT lab on dev's chain up to 4292 (11.12.2026), lab case
`4166-rounded-top-notch-open`: the back wall at 17.6, before done,
invalid, 1.17e15 mm3, after 13963.8234 mm3, valid, one solid; at 17.0
before 13855.0173 mm3, invalid, after 14005.0215 mm3, valid, one solid;
at 17.9 (valid before) and 18.5 and without the notch the same both ways.
The shared set's 258 cases: 3 differ, the new case, 4139-stress-shell-groups
(its notched block now 13963.8 mm3, valid, before 1.17e15, invalid) and
3638-offset-arc-join-volume (its edge order varies from run to run).
OCCT's blend, chamfer and offset groups against the chain without the
patch: 1352 the same, 167 failing both ways, 1240 skipped, none fixed or
broken; offset/shape_type_a/A1 changed its mass at round-off (0.0709586
to 0.0709518, OK both ways), as it does from run to run on every slot.
Not covered: the same notch on a cylinder with its back wall at 17.6
(the back wall's offset crosses the round top only within the notch
sides' offsets: still invalid; at 17.0 valid; closed by 4372), the arc
join and outward offsets (the strips alone, as before).

## 4353

[4353-chfi3d-rounding-end-faces-along-the-cut-from-edges-away-from-the-vertex.patch](../opencascade/4353-chfi3d-rounding-end-faces-along-the-cut-from-edges-away-from-the-vertex.patch)

Test: geometry/tests/test_fillet_chain_past_rolled_on_end.cpp (ctest
geometry.fillet_chain_past_rolled_on_end), MitCad's own extrusions and
join: the body of geometry.fillet_bar_through_wall_end (patch 4314), its
wall's edges with the bar's side rounded with 3, then the rising
underside's edges with the wall and with that rounding's end rounded with
5: one valid solid, the corner at the wall removed, the block behind the
rounding and the crease behind it kept, the volume removed within 1 % of
147.03. Without the patch the geometry kernel's build fails at the end
vertex ("the max number of faces reached").

In the OCCT lab: case 4353-chain-past-a-rolled-on-rounding-end (the
import's replay of mitcad#4304's design after its Fillet44, built with
patch 4314; Fillet45's six edges with `mitcadblend` 5): before, not built
("IntersectionAtEnd : the max number of faces reached" at the bottom
chain's end vertex); with the patch built in 0.2 s, valid once the piece of
the bottom's edge with Fillet44's end it trims keeps that edge's own
deviation (3.24e-6 against its tolerance 3.09e-6, as MitCad's dressup
widens it), 200.12 mm3 removed (the stored design 200.113 on its own body
before), its faces about both ends the stored design's by area (the blend
49.6292 against 49.6293 mm2, the sliver of Fillet44's end 0.3568 against
0.3568, the bar's side 55.2076 against 55.2068). The walk was the same on
the replay and on the stored body (its contacts the same within 1e-6);
only the faces at the end differ, Fillet44's stripe and end piece being
two faces and the crease split 0.077 short of the vertex on the replay,
the sides the other way round. Case 4353-synthetic-chain-past-a-rolled-
on-end, the test's body made in DRAW: before, not built; with the patch
valid, 147.03 mm3 removed. Of the lab's shared set (264 cases) 3 differ:
these two and 3638-offset-arc-join-volume (its edge order varies from run
to run). OCCT's blend and chamfer groups against the chain without the
patch (754 cases): nothing fixed, broken or changed (670 the same, 37
failing in both, 47 skipped).

## 4424

[4424-brepoffset-closed-offset-of-a-notched-surface-of-extrusion.patch](../opencascade/4424-brepoffset-closed-offset-of-a-notched-surface-of-extrusion.patch)

Test: geometry/tests/port/p4424-closed-offset-of-a-notched-flat-outline.cpp
(ctest geometry.port.4424), OCCT alone, the offset inside with no face
removed (BRepOffset_MakeOffset, Skin, tolerance 1e-6, sharp joins, no
complete intersection, as MitCad's Shell builds its cavity): the stress
items' plate (a closed periodic spline through eight points, 1000 x 200,
extruded 1 up) with a 0.48 square notch 0.5 deep centred on the top's
outer edge at +Y, offset 0.24: done, one closed shell, valid as a solid,
7 faces, the side's offset 0.48 smaller than the plain plate's, the
notch's back wall's offset 0.96 x 0.5 and its floor's 0.96 x 0.24, the
middle, both ends, under the top beside the notch's back wall and beside
the notch in the cavity, the notch grown by the wall outside it; the same
with a hole 0.4 across and 0.4 deep at the top's centre: 9 faces; an
ellipse 2400 x 432 extruded 1000 up with a 150 notch 500 deep, offset
10: 7 faces, valid, the points as they should be; the ellipse 2400 x 1440
of mitcad#4257 (done before too) as a guard. Before: none of the three
notched flat bodies was done (BRepOffset_Error 1). MitCad's Shell on the
plate: geometry.shell_closed_void_notched_plate (one solid with one void,
the void and the walls round the notch where they should be, with and
without the hole).

The cause, traced in the OCCT lab (the 2400 x 432 ellipse against the
2400 x 1440 one, which differ in nothing else): the side's offset got no
loop in BRepOffset_MakeLoops::Build, as one of the top's offset's edges
there, the section of the top's offset plane with the side's offset over
the edge from the outline's closure round to the notch, was the whole
closed curve without vertices. TrimEdge had not trimmed it: its vertices,
the closure (parameters 0 and 1) and the crossing with the offset of the
notch's wall (0.704), split the curve into two arcs, and TrimOverOrigins
keeps those over the edge, by the foot of the perpendicular from each
arc's middle (IsOverOrigins). The middle of the arc over the notch,
(574, 180, 990), lies 14.1 mm from the curve beyond the notch (outside the
edge's range) and has three more feet, one of them a nearest point of the
curve there 653 mm away on the far side of the ellipse, inside the edge's
range. Both arcs were kept, no arc was left out, and the edge was not
trimmed. On the 2400 x 1440 ellipse a point there has two feet only, the
nearest and the farthest. The patch takes only the nearest foot.

In the OCCT lab: the lab case 4424-closed-offsets-of-notched-flat-outlines
reads, before and after, `notch` none / 7 faces valid IIOIII, `hole` none /
9 faces, `groove` (the stress item's ring groove r 0.52..0.68, 0.16 deep
round the top's centre) none / 11 faces, `e216` none / 7 faces, and `split`
(the plate's upper half, the notch through its height) and `e720` 7 faces
valid both ways. The same offset at 10 and 100 times the plate's size,
with the notch 0.3 deep, 4.8 wide, at x = 100, with a wall of 0.1, and on
an ellipse 1000 x 180: none before, done and valid after. Not done after
either: the notch 0.7 deep (its floor's offset below the bottom's, the
cavity under the notch gone). Of the shared regression set (268 cases),
no other case changed but 3638-offset-arc-join-volume, which varies from
run to run (its edges' order). OCCT's own offset group against the chain
without the patch: 682 the same, 130 failing on both, none fixed or
broken; offset/shape_type_a/A1 (the shape of case
3638-offset-arc-join-volume) passes on both, its volume at the default
precision 0.0709586 against 0.0709518, one of the values it varies
between from run to run (the case's volume integrated to 1e-9 stays
0.0709586).

Second round (the stress items S4094, S8698 and S9519, still refused after
the first): MitCad's sketch makes the plate's outline as a closed spline
clamped at (500, 0), symmetric about x = 0 (its tangent at the notch's
centre along x), not the periodic interpolation of the first round's test.
Traced in the OCCT lab on the cavity's offset input dumped by MitCad
(`MITCAD_SHELL_DUMP`, S9519's plate without its hole): the same spline made
periodic still failed and the first round's spline made clamped still
passed, so the shape, not the clamping, is the cause. The notch floor's
edge on the side is then a straight segment parallel to x. The floor's
offset plane (z 0.26) cuts the side's offset all round; of that section's
three arcs, the one over the floor (its middle 0.34 from the floor's edge)
and the one on the plate's far side (its middle at (0, -109.76), whose only
foot on the segment lies inside its range, 199.76 away, a nearest point)
were both kept, the floor's image ran round the far side, and the side's
offset got no loop. On the first round's periodic spline the segment is
tilted and that foot falls outside its range. The patch now also drops an
arc whose middle lies more than twenty times as far from the edges as both
its ends do (the ends of the far arc lie 0.42 from the floor's edge). Test:
the same file's `test_symmetric_notched_plate*` (the plate alone, with the
hole, the ring groove and the cross bore of the stress items: done, valid,
7, 9, 11 and 10 faces, the cavity's points and the cuts' grown offsets
outside it); MitCad's Shell on S9519's and S4094's construction:
cli.shell_closed_void_symmetric_notched_spline_plates. In the OCCT lab: the
dumped inputs of S9519, S8698 and S4094 none before, done and valid after
(9, 11 and 10 faces, the cavity's points right); the lab case
4424-closed-offsets-of-symmetric-notched-spline-plates reads `notch` 7,
`hole` 9, `groove` 11, `bore` 10 faces valid, the points IIOIII and the
cut's own point outside.

## 4423

[4423-brepoffset-variable-rounding-loop-inward-offset.patch](../opencascade/4423-brepoffset-variable-rounding-loop-inward-offset.patch)

Test: geometry/tests/port/p4423-variable-rounding-loop-inward-offset.cpp
(ctest geometry.port.4423), OCCT alone: a block whose top edges are
rounded r1 at their ends and r2 at their middle (BRepFilletAPI_MakeFillet::
Add with radii at the parameters 0, 0.5 and 1, the fillet parameters of
OCCT's DRAW commands), offset inside with the intersection join (Skin,
tolerance 1e-6), as MitCad's Shell hollows a body with no face removed:
the plate 1000 x 200 x 1 (0.28 / 0.56, 0.24 inside), the block 4 x 3 x 2
(0.21 / 0.42, 0.18 inside) and the plate with only its short edge at
x = -500 rounded: done, valid, 10, 10 and 7 faces, volumes 103676, 15.68
and 103699 mm3, tolerances below 0.01 mm, the faces of the offset the
offset away from the body's within 0.01 mm. Before: none of the three
done (BRepOffset_UnknownError: no shell closed). The plate's loop rounded
0.28 through the same law (done before as well, 103700 mm3) is kept as a
guard. MitCad's Shell on the plate and the block:
geometry.shell_variable_rounding_loop (one valid solid each, the cavity's
volume and its faces the wall from the body's, points of the bottom, the
top, a side and under a rounding's middle in the wall, the middle hollow).
They are the bodies of six items of the stress corpus (mitcad#4393),
refused "the offset faces do not close up". A 10 mm cube with one top edge
rounded 2 to 3 (one rounding, no loop), hollowed 1 inside, was refused
before the patch in other words ("the inside of the wall would run through
the body's faces": the offset was done, but met the body); cause 1 below
applies to its tangential edges as well. MitCad's Shell on it:
geometry.shell_variable_rounding_one_edge (mitcad#4459: one valid solid,
the cavity's volume and wall, no edge of the shell as loose as the wall,
points under the rounding at both ends in the wall).

The OCCT lab's case 4423-variable-rounding-loop-offset prints, for each of
the four bodies, the offset's validity, faces, volume, largest tolerance
and the thinnest wall: plate-loop valid, 10 faces, 103676.00, 1e-3, wall
0.2400; block-loop valid, 10 faces, 15.68, 1e-2, wall 0.1790 (1 µm under
the offset at a corner, see below); plate-one-edge valid, 7 faces,
103699.00, 1e-6, 0.2400; plate-loop-constant valid, 10 faces, 103700.00,
1e-5, 0.2400. Before: the first three print none, the fourth as after.
The lab's shared cases (268) print as without the patch but this one and
3638-offset-arc-join-volume, whose edges of equal lengths come in another
order from run to run.

The causes, traced in the OCCT lab stage by stage (the offset faces of
BRepOffset_Offset, the extended faces and the sections of
BRepOffset_Inter3d, the vertices BRepOffset_Inter2d puts on the edges and
fuses, the loops of BRepAlgo_Loop), one after another on the plate:

1. The offsets of the faces themselves were right: the tangential edges'
   curves on both faces within 1e-13 mm. The offset of a rounding's
   tangential edge is the edge built on the offset of the planar face
   beside it (BRepOffset_MakeOffset::MakeOffsetFaces, the edge shared
   through ShapeTgt), and its 3D curve is the B-spline of its curve on the
   plane (a variable rounding's contact with the plane is not a line),
   bounded at [0, 200] where the edge ends. BRepOffset_Inter2d::ExtentEdge
   extends its curves on the faces to [-1, 201], sets that range on the
   edge and calls BRepLib::SameParameter, which takes the 3D range within
   the curve's own bounds and maps the longer range of the curves on the
   faces onto it linearly: the curves slipped along the edge by up to one
   unit, 1.05 mm, which became the edge's tolerance (1e-7 before
   ExtentEdge), and the vertices put on the edge got it. FuseVertices then
   fused the bottom corner of the offset and both ends of the rounding's
   section on the front face into one vertex 1.29 mm in tolerance, and no
   face of the offset found a loop. A constant rounding's edge is a line on
   the plane, unbounded, and never met this. The patch builds such a 3D
   curve anew over the extended range from the edge's curve on a face, as
   ExtentEdge already did for an edge with no 3D curve (from the curve on a
   plane where the edge has one: exactly, GeomLib::BuildCurve3d), and only
   as far as its curves agree within 5 % of the offset (mitcad#3527). The
   plate with one edge rounded was then done.

2. At each corner of the loop four faces meet, the side, the end and the
   two roundings, and two tangential edges. Each rounding's offset touches
   the offset of the face it is tangent to along that face's offset of the
   tangential edge, at the height 1 - r on the offsets' common edge (the
   side's and the end's), r the rounding's radius 0.24 mm from the corner:
   0.7192 for the 200 mm edge's rounding and 0.7199 for the 1000 mm one's
   (the radii rise at different rates from the corner). The exact offset
   has an edge 0.0007 mm long there, between the end's offset and the short
   rounding's. Inter2d put the two crossings on the common edge as two
   vertices, and on the short rounding's offset the section with the long
   rounding's offset (from BRepOffset_Inter3d, ending at 0.7199) did not
   cross the short rounding's tangential edge (at 0.7192): the rounding's
   loop could not close. The patch (TangentCornerGap, EndNearEdge): at an
   image of a vertex where two tangential edges or more meet, two edges of
   a face with no crossing found meet at the end of one that lies within
   5 % of the offset of the other, the vertex there the gap in tolerance.
   Elsewhere (fewer than two tangential edges at the vertex, or a crossing
   found) nothing changes. The block was then done; on it the gap is
   larger (its radii rise faster), and the wall there 0.179 against 0.18,
   within MitCad's geometric tolerance. A first version also fused the
   images of such a vertex on one edge within that gap of one another
   (Store); it was not needed by any of the four bodies and moved the
   volumes of the lab's case 2418-pipe-shell (a pipe's crotch rounded,
   thickened 5 and 2, by up to 14 mm3 in 2.5e6), so it was left out.

3. On the plate the short roundings' faces still kept their whole enlarged
   faces: BRepAlgo_Loop built their loop but took it as open
   (SamePnt2d): the offset of a rounding runs about 3300 parameter units
   per mm across it (u from 0 to 200 over 0.06 mm), and the ends 0.0007 mm
   apart lay 2.36 units apart, against a hundred times the vertex's
   tolerance, 0.085. The patch closes a wire whose ends lie farther apart
   in the parameters where both lie within the vertex's tolerance of it in
   space and the surface's first derivatives there turn their parametric
   distance into no more than twice that tolerance in each direction (a
   jump across a periodic surface's seam, or along a pole, does not).

## 4173

[4173-chfi3d-contact-circle-touching-its-faces-outer-edges-within-their-tolerance.patch](../opencascade/4173-chfi3d-contact-circle-touching-its-faces-outer-edges-within-their-tolerance.patch)

Test: geometry/tests/port/p4173-contact-circle-touching-outer-edges.cpp
(ctest geometry.port.4173), OCCT alone: a block 50 x 50 x 10 with a pin of
radius 2.5 and height 5 on its top, the pin's axis d from the sides x = 0
and y = 0, the body at tolerance 1e-4 (as read from a file) and as built
(edges of 1e-7, as the import's replay builds it); the pin's foot rounded
with 2, so the contact circle on the top (radius 4.5) touches both sides'
top edges at d = 4.5. At d = 4.4999982 (1.8e-6 past the edges, as in the
reported design), 4.5 and 4.5000018 (1.8e-6 inside), both ways: one valid
solid, two faces more than the body, one torus, two planar faces at the
top's height, the corner piece's area 4.5^2 - pi 4.5^2 / 4 within 1e-4, the
volume that of the same rounding clear of the edges (d = 6, one face more,
one top face) within 1e-6 relative. And a disk of radius 30, 10 thick,
with eight holes of radius 6 whose centres are 23 from its axis, its top's
outer edge rounded with 1, the contact circle (radius 29) touching the
eight holes' edges: built, its volume the disk's less the holes and the
rounding's ring within 1e-5 relative (a touch on a hole's edge is left as
without the patch). The reported design's check:
cli.f3d_pin_foot_rounding (its item, the 2 mm roundings of four pins' feet,
verified, the base with 410 faces: the item's 8 on the replay's 402; the
file has 426 on 418, the 16 missing before the item being mitcad#4274's).

The cause: SplitKPart hatches the contact on the top face with an
intersection tolerance of 1e-9, so the circle 1.8e-6 past two edges was cut
into two domains with gaps of 0.008 mm at the edges; each domain became a
torus piece and the gaps were filled by walking (slivers): 14 faces and
three tori where the file has 10 and one. Exactly at 4.5 the circle was
left whole inside the top face, touching its outer wire, and the result
was invalid; 1.8e-6 inside, the top was not split. The patch hatches such
a contact to a touch point on the edge (the gap's point farthest from it,
within the edge's tolerance, at least the rounding's own 3d tolerance of
1e-4), and a closed circle that does not leave the face but comes within
that tolerance of its edges is hatched again shifted by half of it and
split at the touches; the two pieces meeting at a touch are one surface
again. The faults of the first versions are explained in the patch's
header: the order of the two point interferences on the edge at the touch
(the edge's piece between the touch and its vertex was lost: the
regularization's faulty connexity), the contact arcs' tolerance of 1e-7 at
a tangent meeting with the edge (self-intersecting wires; the final
SameParameter reset it, so it is set again after it), the side faces kept
whole (an open shell; they get a marker interference and are rebuilt with
the edge cut) and, on a body built exactly, the edge's pieces of 1e-7
ending at the touch vertex 1.8e-6 off their line (self-intersecting wires;
they get the touch's tolerance). The top face's wire through the touch
vertices is split into the main face and the corner piece in MakeFaces,
only for a face built from the data structure whose wire passes more than
twice through a vertex at one of the touching points, which the fillet
gives the builder before it builds (SetTouchPoints).

The first version used the edges' tolerance alone: it gave the file's
topology on the file's own state (edges of 1e-4) but nothing on the
replay's body, whose plate edges are of 1e-7, so the bundle check's import
still had the item's torus pieces and slivers (bundle-dev-739). There the
base came to the file's 426 faces only because 16 faces were missing
before the item (mitcad#4274) and the slivers added 16.

Both first versions also took a touch on the edge of a hole for one:
cli.fillet_nozzle_dome_reported (a reported nozzle design) timed out in the
two bundle checks that had them (bundle-dev-739 and -762; 13 to 22 s in
every other one). A probe run's stacks showed where: the pattern's copies
of the flange's chamfer (its outer underside edge chamfered 1), whose
contact circle (radius 29) touches the 2 mm chamfers of the flange's eight
holes (radius 4 at 23: 29 from the axis), a designed tangency. The circle
was split at the eight touches, the chamfer came out open, and the
application's further tries at it sat in a surface intersection. A touch
counts now only on an edge of the face's outer wire. The first versions
also regularized a pinched wire at any vertex, in every fillet and chamfer;
that is limited to the touching points too. The same probe run (with the
first change, without the outer-wire one) had the reported nut design's
rounding F91 (cli.dressup_blend_remnants_reported: 19.4 s, at most 10 s,
in bundle-dev-762, a check in which several tests took 2 to 4 times as
long) at 5.4 s.

In the OCCT lab: case 4173-contact-circle-touching-outer-edges (the port
test's blocks in DRAW, both tolerances): without the patch 14 faces with
three tori (graze), 9 faces invalid (exact), 9 faces with the top not split
(inside); with it 10 faces, one torus, two top faces, valid, 25114.1 mm3
each; clear 9 faces, valid, the same both ways. On the reported design's
state before the item (the file's own bodies): the four feet 426 faces and
12 tori from 418 and 8, 441060 mm3, valid, as the file's own result. On
the replay's body before the item (the import's dressup dump, 402 faces):
410 faces, one torus per pin, valid, its boolean difference with the
file's result only the 30.90 mm3 already there before the item; on
mitcad#4162's replay body (418 faces) 426 faces, valid, no difference.
Case 4173-contact-circle-touching-holes (the port test's disk, chamfered
and rounded with 1): as without the patch, 19133.3 and 19186.4 mm3 (the
checker finds fault with the top's wires touching the holes both ways);
with the touch on the holes' edges taken for one, the chamfer gave
21345.2 mm3 and the rounding failed. A first version took any two
consecutive pieces meeting on an edge for a
touch: the wrapped letter's rims (2992-rim-faults' valleys,
2992-wrapped-letter-lines and -rims, 3749-wrapped-w-notch-flat,
3885-wrapped-w-as-built-on-the-rod), where the roundings of two edges meet
on the edge of a notch's flat whose own rounding vanishes, came out
invalid or failed; the touch now needs both pieces on one surface, and
those cases are as without the patch. The shared set's 253 cases
(11.12.2026, on the chain with the patches up to 4249): 4 differ, the
outer edges' case, 3427-cone-rim-and-round-notch-chamfered and
3470-cone-rim-chamfered-alone-across-the-notch (the rim chamfered 1.2
across, the notch's radius, its contact touching the notch's circle:
failed without the patch, valid with 50975.88 and 50975.86 mm3 with it,
between the 1.1 and 2 results) and 3638-offset-arc-join-volume (its edge
order varies from run to run). OCCT's blend and chamfer groups against the
chain without the patch (754 cases, 11.12.2026, the same chain): nothing
fixed or broken; 670 the same, 37 failing both ways, 47 skipped by the
lab. The patch's first version with the offset and boolean groups too, on
the chain before 4171 (6853 cases, 10.12.2026; the boolean group because
the patch changes TopOpeBRepBuild's MakeFaces, though OCCT's booleans no
longer build through it): nothing fixed or broken; 4657 the same, 169
failing both ways, 2026 skipped; offset/compshape/A3 random (BAD in the
run with the patch; random in patch 4164's run too).

## 4372

[4372-brepoffset-thick-solid-tangent-cap-crossed-inside-the-sides-offsets.patch](../opencascade/4372-brepoffset-thick-solid-tangent-cap-crossed-inside-the-sides-offsets.patch)

Test: geometry/tests/port/p4372-thick-solid-tangent-cap-crossed-inside-the-sides-offsets.cpp
(geometry.port.4372), OCCT alone: a cylinder of radius 20, 25 tall, its
top edge rounded 4, a notch 4.8 wide and 12.5 deep across the rounded edge
at y 20 with its back wall at y 17.6 and at 17.9, and the same a
fifteenth as large; patch 4166's block forty times as large (2400 x 1600
x 1000, rounded 160, the notch 192 wide, its back wall at 704, walls 80);
each shelled inside (walls 2 on the cylinder), the intersection join,
Skin, tolerance 1e-6, the top removed: done, valid, one solid of the
body's volume less the cavity built by booleans (within 1e-6 relative,
volumes by Gauss-Kronrod), in the wall over the notch at the top's plane
and under the rounding beside it, in the cavity before the back wall's
offset and under the open top. And a closed spline through eight points
extruded 25, rounded 3.2, a notch 3.8 wide, walls 1.6: valid, one solid,
the body's volume less the cavity of its own thick solid without the
notch less the notch grown by the wall, within 1e-4. Before: the cylinder
at 17.6 done, invalid, two shells, 28200.4 mm3; at 17.9 done, invalid,
-4.4e14 mm3; the small cylinder done, invalid, 26.75 mm3; the large block
and the spline not done. MitCad's Shell of the cylinder at 17.6:
geometry.shell_round_top_notch. How it works: [the
topic](offset-removed-face-met-tangentially-2462.md#4372-the-top-crossed-only-between-the-sides-offsets).

In the OCCT lab on dev's chain with patch 4166 (11.12.2026), lab case
`4372-round-top-notch-open` (the stress corpus's Shell items of the kind:
the cylinder, normal and small, extruded closed splines 25, 1000 and 1 mm
tall, the block huge), Sharp, before and after, volumes in mm3:

| body | before | after | expected |
| --- | --- | --- | --- |
| cylinder, back wall 17.6 | 28200.43, invalid, 10 faces | 8229.245, valid, 18 faces | 8229.245 |
| cylinder, 17.9 | -4.42e14, invalid | 8210.309, valid | 8210.309 |
| cylinder, 17.0 and 18.5 | 8270.147 and 8178.107, valid | the same | the same |
| cylinder a fifteenth as large | 26.754, invalid | 6.351722, valid | 6.351722 |
| spline 25 tall | not done | 9010.079, valid | 9010.167 |
| spline 1000 tall | not done | 5.777551e8, valid | 5.777552e8 |
| spline 1 tall | not done | 32319.92, valid | 32319.92 |
| block forty times as large | not done | 8.935639e8, valid, 33 faces | 8.935639e8 |

The Rounded runs on the cylinder stay invalid as before. The shared set's
264 cases: 3 differ, the new case, 3384-neck-thinner-than-twice-the-wall
(only the error text of a temporary diagnostic print, not in the patch;
the same after its removal) and 3638-offset-arc-join-volume (its edge
order varies from run to run); 4166-rounded-top-notch-open unchanged.
OCCT's offset group against the chain without the patch: 681 the same,
130 failing both ways, 1193 skipped, none fixed or broken;
offset/compshape/A3 random (right or wrong from run to run, see 2463)
and offset/shape_type_a/A1 changed its mass at round-off (0.0709518 to
0.0709586, OK both ways), as both do from run to run.

## 4439

[4439-chfi3d-rounding-end-at-a-vertex-where-two-cut-outs-touch.patch](../opencascade/4439-chfi3d-rounding-end-at-a-vertex-where-two-cut-outs-touch.patch)

Test: geometry/tests/port/p4439-rounding-end-where-two-cut-outs-meet.cpp
(ctest geometry.port.4439), OCCT alone: a block 100 x 60 x 20, the
triangle from its centre to the side x = 0 cut out from the top down to
z = 10 and the one to the side x = 100 from the bottom up to z = 10, the
two meeting only at (50, 30, 10), where six faces and six sharp edges
meet. Each cut-out's vertical corner edge alone and both rounded with 5
(BRepFilletAPI_MakeFillet, and as MitCad rounds them, chains stopped at
turns) and bevelled with 5 (BRepFilletAPI_MakeChamfer): valid, one solid,
the volume added the exact one within 1e-6 (159.0725 per rounded edge,
110.2941 per bevelled edge); the corner edges with the floor and ceiling
edges at that vertex (a cut-out's three, its corner edge and a floor edge,
its three and the other's corner edge, a floor edge and the ceiling edge in
line with it, all six), the three ways: valid, one solid, the volume added
the sum of the same edges' on a block with that cut-out alone within 1e-6.
MitCad's Fillet and Chamfer of the reporter's block with Tangent Chain on
(both corner edges) and off (the top one), 5 mm:
geometry.fillet_cut_outs_meeting_at_a_point. Before, none of them is built:
the top corner edge rounded alone ends in a segmentation fault in
PerformIntersectionAtEnd (caught), every other rounding fails in
PerformMoreThreeCorner ("an edge met twice in the parsing of edges and
faces") and every bevel fails.

The before/after proof (`tools/occt-port-proof.py 4439`) is still to run.

In the OCCT lab: case 4439-rounding-end-where-two-cut-outs-touch, the same
block made in DRAW, its corner edges (each alone and both) rounded with
`blend` and `mitcadblend` and bevelled with `chamf` and `mitcadchamfsel`
(10 builds), and the five sets of edges at the vertex above with `blend`,
`mitcadblend` and `chamf` (15 builds), each compared with the same edges on
the block with one cut-out: before, none of the 25 built (the segmentation
fault in the corner at the end, `PerformMoreThreeCorner`, "compute of
chamfer failed"); with the patch all 25 valid, one solid, the volume within
1 % (DRAW's default precision) of the exact one or the one-cut-out sum
(159.10 per rounding, 110.30 per bevel, all six rounded 1462.10 against
1462.00), the material inside the cut-out of each rounded edge and none in
the other's. Of the lab's shared set (276 cases, on the chain up to
4353) only this case,
3638-offset-arc-join-volume (its edges in another order, varying from run
to run as noted in section 4259) and 4372-round-top-notch-open differ; the
latter's one differing line is the shelled cylinder of radius 17.9, not
valid before or after, whose volume varies from run to run on the patched
build itself (10737.19 in a run of the case alone, 10737.32 and 10737.39 in
the set's runs). OCCT's blend and chamfer groups
against the chain without the patch (754 cases): nothing fixed, broken or
changed (670 the same, 37 failing in both, 47 skipped).

## 4448

[4448-brepoffset-arc-join-pair-met-along-edges-apart-gets-each-piece.patch](../opencascade/4448-brepoffset-arc-join-pair-met-along-edges-apart-gets-each-piece.patch)

Test: geometry/tests/port/p4448-arc-join-pair-met-along-edges-apart.cpp
(ctest geometry.port.4448), OCCT alone: half a torus (centre circle 3000
across, tube 800, the part above z = 0), alone and with a ball 160 across
centred on its flat face on the centre circle (fused, same domains
unified), the closed offset 48 inside with the arc join (Skin, tolerance
1e-6), and the same 1000 times smaller: done, valid, one solid of two
(alone) or four faces (with the ball), its volume the set of points 48 or
more inside within 1e-5 relative (by hand: the tube's part above z = 48
by Pappus, 1.51683e9 mm3, and with the ball its own cavity of radius 32
and the rolling ball's room round its foot, 355767 mm3 more), in the tube
beside both circles where the flat face meets the torus and out of it in
the wall there, inside the ball's cavity and the room over it. And
geometry/tests/test_shell_rounded_half_torus.cpp (ctest
geometry.shell_rounded_half_torus), MitCad's primitives and booleans: the
Rounded closed shell of the half torus with the ball, 48 inside: one valid
solid of two shells whose cavity is the exact one within 1e-5 relative
(a wall that left the ball solid is 2.3e-4 off), hollow in the ball and
round its foot.

In the OCCT lab: case 4448-half-torus-arc-join (the test's bodies made in
DRAW, both joins): before, the arc join's offsets invalid (half torus
alone 1.90414e9 mm3, with the ball 1.34185e9; the same 1e-9 of those 1000
times smaller), the intersection join's right; with the patch the arc
join's valid, 1.51683e9 and 1.51719e9 (four faces), the intersection
join's unchanged. Of the lab's shared set on the chain with 4424 and 4423
(280 cases) 4 differ: this case;
4369-ball-on-a-face-unmet-edge's half torus with the ball, arc join
(invalid before, now valid 1.51719e9 and 1.51719 at 1/1000);
4417-drafted-cylinder-cut-along-its-seam-shell's arc-join shells with the
top removed (five bodies, invalid before, now valid; the undrafted one
3292.10 mm3, the body 13430.31 less the cavity of points 1 or more inside
by hand, about 3291.4); and 3638-offset-arc-join-volume, whose edge
order varies from run to run (the same precise volume and edge lengths).
On the chain before 4424 (276 cases) the same, and
4372-round-top-notch-open's cyl-17.9-a, invalid in both, varied from run
to run on the patched build (10737.32 and 10737.39). A first version without RunsOnPieces broke the arc join in 2383,
2415, 2433, 2462, 2494, 2535 and 4316 (the piece a pair has, found again
from another of its edges, stored twice); with it those are as before.
OCCT's offset group against the chain without the patch (2006 cases):
nothing fixed or broken (683 the same, 128 failing in both, 1193
skipped); shape_type_a/A1's volume at the default precision moved
(0.0709586 to 0.0709518; the body of lab case 3638-offset-arc-join-volume,
whose precise volume is the same on both) and compshape/A3 is marked as
varying from run to run.
## 4457

[4457-draft-bspline-side-linear-along-a-direction.patch](../opencascade/4457-draft-bspline-side-linear-along-a-direction.patch)

Test: geometry/tests/port/p4457-draft-bspline-side-linear-along-a-direction.cpp
(ctest geometry.port.4457), OCCT alone: p2971's closed C2 cubic spline
through eight points extruded 25 up, its side stored as a B-spline surface
(cubic along the outline, degree 1 with two poles up):
- only the side converted (ShapeCustom::ConvertToBSpline, the planes and
  the seam's line kept) and every face and edge converted
  (BRepBuilderAPI_NurbsConvert: the top and the bottom planar B-spline
  patches, the seam a B-spline curve of degree 1): the side drafted 3
  degrees outward and inward about the bottom, valid, three faces, the
  volume of the drafted extrusion (25 A +- L t 25^2 / 2 + pi t^2 25^3 / 3,
  as p2971) within 1e-4;
- the side converted, its top rim rounded with 3, the rounding taken away
  (Defeaturing: the side grown back, a B-spline surface of degree 2 and
  five poles up, its poles still on lines), the side drafted 3 degrees
  outward (that volume) and the rim rounded again with 3: each step valid;
- the outline extruded 25 along a direction 15 degrees off the pull, its
  side converted, drafted 3 degrees about the bottom: valid, less than the
  slanted prism; 46 degrees off: refused (patch 3597's 45 degree rule);
- refused as before: the side of a ruled loft between the outline and a
  copy 0.8 as large shifted (5, 3, 25) (degree 1 up, its rulings not
  parallel), and of a smooth loft through three such sections.
Before the patch every one of those drafts is refused (AddDone false,
"Impossible face recomputation").
MitCad: geometry.draft_free_form ("B-spline side drafted with its
rounding": the bracelet of mitcad#2971, its extruded spline side converted
to a B-spline surface, drafted 3 degrees outward with its rounded top rim
in the tangent chain; the tangent chain takes the B-spline side as a side
of the wall, not as a rounding, detail::bspline_extrusion_directions).

In the OCCT lab (case 4457-draft-bspline-extruded-side, the same bodies in
DRAW from 2971-spline-prism.brep and 2971-spline-prism-rounded.brep, the
rounded one with its four pins): with the patch the side converted alone
drafts valid, 179149 and 189499 mm3 (the 2971 volumes), every face
converted the same, the rounded prism's rounding taken away, drafted
(190630 mm3) and rounded again valid, the side 15 degrees off valid (173212
mm3, as the side converted alone), 46 degrees off and both lofts refused;
without the patch every draft is refused. Of the lab's shared set (284
cases, this case and 4457-draft-angle-h8-areas among them) only this case
differs, and 3638-offset-arc-join-volume, whose edges of equal lengths come
in another order from run to run. OCCT's draft group (113 cases) is the
same with and without the patch (96 alike, 11 failing both ways, 6
skipped).

What it took, found in the lab:
1. The recognition (Draft_ExtrusionOfBSplineSurface) and DraftedExtrusion
   for such a face made the side converted alone draft valid.
2. With every face converted the seam is a B-spline curve, which NewCurve
   did not turn ("Impossible edge recomputation"): taken as its line. The
   rim on the top, a planar B-spline patch, was then not computed by the
   general intersection; DraftedExtrusionSection takes such a patch as its
   plane. Outward, the rim lies 1.3 mm outside the top's patch, whose
   curve could not be projected (a null p-curve, a crash in NewCurve2d):
   the patch is grown along its plane, beside such a side only.
3. Grown beside any drafted face, OCCT's draft/angle/H8 (a prism of a
   planar B-spline patch, a plane of a pipe drafted) broke: the patch's
   other edges lost their curves on it (BRepCheck_NoCurveOnSurface).
   NewCurve2d now gives them their old curves (the same parameters), and
   the patch is grown only beside a drafted B-spline side; H8's faces and
   areas (lab case 4457-draft-angle-h8-areas) are then as without the
   patch.

Not in this patch: with every face of the rounded prism converted,
Defeaturing leaves the rounding in place (the faces after it still twelve,
the rounding between z 22 and 25), so the draft of its side there was not
tried; that is the removal of a rounding between B-spline faces, not the
draft.
The before/after proof (`tools/occt-port-proof.py 4457`) is still to run.

## 4311

[4311-brepoffset-thick-solid-rounded-dome-through-a-slanted-side.patch](../opencascade/4311-brepoffset-thick-solid-rounded-dome-through-a-slanted-side.patch)

Test: geometry/tests/port/p4311-thick-solid-rounded-dome-through-a-slanted-side.cpp
(geometry.port.4311), OCCT's thick solid alone
(BRepOffsetAPI_MakeThickSolid, 4 and 1 inside, arc joins, Skin, tolerance
1e-6) on the body of MitCad Cloud report #1496 up to its dome, without the
sweep's third piece: a profile in z = 0 (x 0..17.45, its top an arc of 32)
turned a quarter turn about the x axis and on along an arc of 85.69, cut
flat at z = 0, a wedge cut off 15 degrees in from the side at x = 17.45,
and a quarter disc of 30 in x = 0 revolved half a turn about -z joined,
poking out through the slanted side; the bottom removed. Each one valid
solid, every vertex of it on the body's skin (the bottom left out) or the
wall's thickness from it within 1e-4 (in the OCCT lab within 6e-9), its
volume the lab's (19 536.3 and 5600.12) within 1e-5. Without the patch the
thick solid raises "BRep_Tool:: no parameter on edge". MitCad's Shell on
the reported design: the `shell_reported1496_whole.json` case of
cli.shell_reported (the whole design, 4 mm inside Rounded, the bottom
open).

The cause, traced in the OCCT lab on that body (ToContext extending the
offsets of the faces along the removed face to it,
BRepOffset_Tool::ExtentFace): the slanted side's offset face is bounded on
the removed face by two edges, y -52.7..-24.4 and 24.4..26.8 (each
extended to the section with the removed face, one line x = 13.31,
z = 0), and between them by the offset of the side's edge with the dome,
a circle of 24.82. Extended, the circle crosses that line at y = -24.58
and y = 24.58. Inter2d kept the first crossing Geom2dInt_GInter gave: the
edge at y > 0 got the vertex at y = -24.58 and the edge at y < 0 the one at
y = 24.58, the circle's two ends swapped. The tube of the dome's edge (its
torus, Rounded's join of that concave edge), extended next, took those
vertices for its edges along the removed face; the vertex at the far end
lay on no section of it, had no parameter on it, and BRep_Tool::Parameter
raised. The patch: Inter2d takes the vertex it replaces (the face's own
vertex shared by the two edges) and, where the curves cross more than
once, keeps the crossing nearest to it; ExtentFace passes it. Its other
callers: none.

The reported body rebuilt in the lab from its sketches (the 4307 lab
scripts; its spindle face put on its torus as MitCad's Shell does, mitcad#4048),
stopped after Revolve1: Rounded 4 mm inside 20 874.1 mm3, 1 mm inside
5920.78, each valid (Sharp 20 932.5 and 5924.48, port patch 4307); without
the sweep's spindle piece 19 536.3 and 5600.12; before the patch each
raised. 4 mm outside is still not done (before, it raised without the
spindle piece and was not done with it), as on geometry.port.4307's plain
block with the same dome, Rounded 4 outside: a cause of its own. The
mirrored whole: DRAW's unification of the two halves leaves an invalid
solid (a face of the swept pieces with a negative area); repaired by
fixshape (78 560 mm3, valid), Rounded 4 mm inside builds 27 663.5 mm3 and
1 mm inside 7615.83, both valid, also with its spindle faces on their
torus. MitCad's own whole design is checked with its Shell
(cli.shell_reported).

In the OCCT lab the shared set's 253 cases: 2 differ, the patch's own
(4311-shell-rounded-dome-through-a-slanted-side: raise before, the
volumes above after) and 3638-offset-arc-join-volume, whose edge order
varies from run to run. OCCT's offset group against the chain without the
patch: 684 the same, 128 failing both ways, 1193 skipped, and
compshape/A3, which OCCT marks as failing at random (OK before, BAD
after); none fixed or broken. The before/after proof
(`tools/occt-port-proof.py 4311`) is still to run.

## 4460

[4460-chfi3d-rounding-pieces-across-a-slight-crease-of-a-face-meet-where-the-ball-touches-both.patch](../opencascade/4460-chfi3d-rounding-pieces-across-a-slight-crease-of-a-face-meet-where-the-ball-touches-both.patch)

Test: geometry/tests/test_fillet_joint_across_crease.cpp (ctest
geometry.fillet_joint_across_crease), MitCad's own extrusions and cut: a
block x -20..0, y -40..20, z 0..20 whose bottom is z = 0 up to a crease
through the origin running back from the wall x = 0 at 18 degrees to it,
and beyond it a plane rising at 2.2 degrees; the wall's bottom edges (one
tangent chain, turning by 0.7 degrees at the origin) rounded with 4: one
valid solid, the joint's corners on the wall (0, -12.5593, 4), on the
bottom (-4, -12.5355, 0) and on the crease (-4.1460, -12.7602, 0), worked
out from the two cylinders, within 1e-6 of vertices of the result, nothing
below the bottom, the edges and vertices about the joint within 1e-4, the
volume taken within 0.1 % of 214.621. Without the patch the two cylinders
overlap there, the first one running on to its contact's crossing of the
crease, joined by their edges' tolerance: none of the three corners is a
vertex and the edges about the joint are looser than 1e-4.

In the OCCT lab: case 4460-joint-across-crease (the stored design's body
before the item, mitcad#4452's hook, its Fillet22: the wall's two long
edges with the bottom and the top, each a tangent chain on past a short
edge with the creased face, with `mitcadblend` 4): before, valid with 78
faces but 192 edges against the stored state's 194, the joints' edges
0.53 mm loose (the body's own loosest 0.001), the area 6.0 mm2 (4.9e-4)
larger, the volume taken 300.333 mm3 (the stored design 300.331), no
vertex at the joints' corners on the wall and the bottom; with the patch
78 faces and 194 edges, the volume within 2e-13 and the area within 2e-11
of the stored state's, every face about both joints the stored one's by
area and box, the joints' corners at the stored vertices, no edge looser
than the body's own. Case 4460-synthetic-joint-across-crease, the test's
body made in DRAW: before, valid with 214.621 mm3 taken, but none of the
three corners a vertex and the edges about the joint looser than 1e-4;
with the patch valid, the three corners within 1e-11, nothing below the
bottom, the loosest edge about the joint 7e-7, 214.621 mm3 taken. Of the
lab's shared set (282 cases) 4 differ: these two,
3638-offset-arc-join-volume (its edge order varies from run to run) and
4372-round-top-notch-open (one invalid shelled result, 10737.32 or
10737.26 mm3 from run to run; the joint is not made there). OCCT's blend
and chamfer groups against the chain without the patch (754 cases):
nothing fixed, broken or changed (670 the same, 37 failing in both, 47
skipped).

The design's own import (mitcad#4521, the import lab on dev with the
patch): Fillet22 gives its state within 2.7e-6 (8.0e-4 without the
patch), and the hook's second body ends 2.3e-6 above the file's volume
(7.3e-4 without it), which the design's row
(`tools/cli/f3d-designs/36f79fb9.txt`, ctest f3d.corpus_designs) now asks
for with a volume tolerance of 1e-5.

## 4473

[4473-brepoffset-arc-join-face-vanishing-beside-a-tube-or-tangent-cap-crossed-fails-named.patch](../opencascade/4473-brepoffset-arc-join-face-vanishing-beside-a-tube-or-tangent-cap-crossed-fails-named.patch)

Test: geometry/tests/port/p4473-arc-join-face-vanishing-beside-a-tube-or-tangent-cap-crossed.cpp
(ctest geometry.port.4473), OCCT alone: patch 4372's cylinder (radius 20,
25 tall, its top edge rounded 4, a notch 4.8 wide and 12.5 deep across
the rounded edge) with its back wall at 18.5, 17.6 and 17.0, the top
removed, by 2, Skin, tolerance 1e-6, no complete intersection. Inside
with the arc join: not done, `BRepOffset_VanishingBesideTube` at 18.5 and
17.6, `BRepOffset_TangentCapCrossed` at 17.0. Outside with the arc join
at 18.5: not done, `BRepOffset_VanishingBesideTube`. Outside with the
intersection join at all three, and with the arc join at 17.6 and 17.0:
done, valid, one solid, of the closed offset's volume less the body's
less the slab over the top (a disc of radius 16, 2 high), within 1e-6
relative. The same notch as a pocket in a plain cylinder (z 12.5 to 20),
its closed offset inside with the arc join: at 18.5 not done,
`BRepOffset_VanishingBesideTube`; at 17.0 done, valid, of the volume of
the cylinder of radius 18 from z 2 to 23 less the pocket grown by 2 with
round edges and corners (built by booleans), within 1e-6. Before: the
four refused thick solids done and invalid (8151.65, 9211.36, 9286.59,
10489.88 mm3), the pocket at 18.5 done and valid without the pocket
(21375.4 mm3, the plain cylinder's offset). How it works and what is
left: [the topic](offset-removed-face-met-tangentially-2462.md#4473-what-the-arc-join-cannot-build-fails-named),
mitcad#4482 and mitcad#4483.

The before/after proof (`tools/occt-port-proof.py 4473`) is still to run.

In the OCCT lab on dev's chain (12.12.2026), lab case
`4473-round-top-notch-arc-join` (the cylinder inside Rounded and outside
both joins, the pocket open and closed inside and outside Rounded, 4166's
block inside Rounded) as in the topic's table. Of the lab's shared set
(285 cases) 4 differ: the new case, `4372-round-top-notch-open` (its four
Rounded rows, invalid before, now not done; its Sharp rows the same),
`3384-neck-thinner-than-twice-the-wall` (the neck at 0.24 Rounded, done
and invalid before, now not done) and `3638-offset-arc-join-volume` (its
edge order varies from run to run); `4166-rounded-top-notch-open` and
`2462-top-open-met-tangentially` unchanged. A first version judged a
seam against itself (a closed face's sides in chains of edges) and pairs
across an edge of a removed face, and refused the valid Rounded walls of
`2770-equal-pipes-joined`, `2850-equal-pipes-joined-rounded` and
`2418-pipe-shell`; those pairs are left out now and the cases are the
same as before. OCCT's offset group against the chain without the patch:
684 the same, 128 failing both ways, 1193 skipped, none fixed or broken;
offset/shape_type_a/A1 changed its mass at round-off (0.0709518 to
0.0709586, OK both ways), as it does from run to run. (A version that
refused with the complete intersection too broke
offset/shape_type_a/A2, a closed arc join offset in that mode: it builds
there, and the patch leaves that mode alone.)

## 4483

[4483-brepoffset-thick-solid-tangent-cap-crossed-arc-join.patch](../opencascade/4483-brepoffset-thick-solid-tangent-cap-crossed-arc-join.patch)

Test: geometry/tests/port/p4483-thick-solid-tangent-cap-crossed-arc-join.cpp
(ctest geometry.port.4483), OCCT alone: patch 4372's cylinder (radius 20,
25 tall, its top edge rounded 4, a notch 4.8 wide and 12.5 deep across the
rounded edge) with its back wall at 17.0, the top removed, by -2, Skin,
tolerance 1e-6, the arc join, no complete intersection. Expected: done,
valid, one solid, of the body's volume less the cavity's (the cylinder of
radius 18 from z 2 to 23 with its top edge rounded 2 and the disc of
radius 16 above it to z 25, less the notch grown by 2 with round edges and
corners, built by booleans), within 1e-6 relative: 8237.354 mm3. Before:
not done, `BRepOffset_TangentCapCrossed` (patch 4473; before that done
and invalid, 9286.59 mm3). `geometry.port.4473` now expects the same
solid for that case instead of the error. How it works and what is left:
[the topic](offset-removed-face-met-tangentially-2462.md#4483-the-top-crossed-past-its-edges-in-the-arc-join).

The before/after proof (`tools/occt-port-proof.py 4483`) is still to run.

In the OCCT lab on dev's chain with 4473 (12.12.2026): of the lab's shared
set (293 cases) 2 differ, both from not done to valid with the expected
volume:

- `4473-round-top-notch-arc-join`: the cylinder at 17.0 inside Rounded,
  8237.354, 25 faces; 4166's notched block inside Rounded at 17.6, 17.0
  and 17.9, 13931.52, 13970.45 and 13912.51, 40 faces each. Each equals the
  body less the cavity, as in the topic's table.
- `4372-round-top-notch-open`: its cylinder at 17.0 Rounded, the same
  solid. Its "expected" column there is the Sharp value.

The Sharp rows of `4166-rounded-top-notch-open` and
`4372-round-top-notch-open` are unchanged. OCCT's offset group against
the chain without the patch: 684 the same, 128 failing both ways, 1193
skipped, none fixed or broken. `offset/compshape/A3` went from OK to BAD;
it gives the right or the wrong volume from run to run on one build (see
the topic's 2463).

Again on dev's chain ending with 4469, 4470, 4448, 4311, 4480 and 4316
(12.12.2026, the patch's code unchanged, only its line numbers): of 299
shared cases 3 differ. The two above are unchanged, with the same
volumes. The third is `3638-offset-arc-join-volume`, the same two edge
lengths listed in the other order, which varies from run to run. The
offset group is as above, with `offset/compshape/A3` the one random case.

Three earlier versions failed on the way:

- One held every vertex inside an edge both ways, and broke the
  cylinder's offset.
- One built the strips after the cap. The cap then took every piece of
  the top's edge and closed the whole disc.
- One flipped the cap's sections. That made the strip work but turned
  the cap into the opening (51356.59 mm3, invalid).

### 4483, extended for tops that are not planar (mitcad#4591)

Tests (`geometry.port.4483`, OCCT alone, the same file): a cylinder of
radius 20 whose side meets the top at z 25, the top a sphere cap of radius
100 or a cone rising 3 to its apex, the top's edge rounded 4, the top
removed, by -2, Skin, tolerance 1e-6:

- `test_curved_top_plain`: the sphere top Sharp and Rounded, the cone top
  Rounded. Expected: done, valid, one solid of the body less its exact
  cavity (a revolved profile: the cylinder of radius 18 from z 2, the
  rounding's offset of radius 2, the line along the top's normal from its
  edge, the top), within 1e-6 relative: 8173.663 and 8155.968 mm3. Before:
  not done (the top's seam made it no top met only tangentially).
- `test_curved_top_notch_arc_join_inside`: the cone top with 4372's notch
  (4.8 wide from z 12.5, back wall at y 17.0 and 17.6), Rounded. Expected:
  that cavity less the notch grown by 2 with round edges and corners:
  8291.620 and 8250.938 mm3 (17.6 with patch 4482, which drops the notch
  sides' offsets vanishing beside the tubes). Before: not done, and
  `BRepOffset_VanishingBesideTube` at 17.6 without 4482.

In the OCCT lab on dev's chain (13.12.2026), the new case
`4591-curved-tangent-cap-arc-join` gives those volumes and lists what is
still not done (the sphere top with the notch, 4372's spline extrusions
Rounded: mitcad#4657; the notches at 17.6 and 4372's small cylinder:
`BRepOffset_VanishingBesideTube`); the topic's 4591 section has the table.
Of the lab's shared set (307 cases) a first version changed 2433's and
2462's loft Rounded at 2 mm from valid to not done: its top is a periodic
B-spline face, the crossing test now ran for it, no strips could be made
and 4473's refusal fired. The refusal is now for planar tops only, and the
loft is again valid, 18284.9 mm3. The other differences are 4483's own
(4372, 4473), the new case's and `3638-offset-arc-join-volume` (edge
lengths listed in another order from run to run). OCCT's offset group
against the chain without the patch: 684 the same, 128 failing both ways,
1193 skipped, none fixed or broken, `offset/compshape/A3` the one random
case. After dev brought patch 4482 (later in the chain, building on this
patch's code), the whole chain of 529 patches still applies in order, and
on it the new case gives the volumes above (the cone top at 17.6 and
4372's small cylinder Rounded now valid too), 4473's cylinder at 17.0 and
17.6 keeps 8237.354 and 8199.571, and 2462's loft keeps 18284.9.

## 4480

[4480-chfi3d-rounding-chain-rolls-on-past-a-sliver-ending-at-it.patch](../opencascade/4480-chfi3d-rounding-chain-rolls-on-past-a-sliver-ending-at-it.patch)

Test: geometry/tests/port/p4480-rounding-chain-rolls-on-past-a-sliver.cpp
(ctest geometry.port.4480), OCCT alone: a plate 6 high and a box 30 x 30 x 5
on it whose side x = 0 is flush with the plate's side (one face from z 0 to
11); the plate's sides run on at 104.8 degrees with that face at the box's
corner (0, 30) and at 149.9 degrees at (0, 0), the box's sides there at 90.
Each corner line is two collinear edges, z 0 to 6 and 6 to 11, whose second
face changes at z = 6, where a sliver of the plate's top ends in a point.
Both corner lines and the box's two far vertical corners, and each corner
line alone, rounded with 2 (BRepFilletAPI_MakeFillet, and as MitCad rounds
them, chains stopped at turns): valid, one solid, one cylindrical face per
corner line (four for the whole set), the volume removed the exact one
within 1e-6 (per corner line the lower edge's rounding over 6 and, over the
upper edge's 5, the 90-degree corner cut by the lower edge's cylinder:
4.432038 and 0.214626; per far corner 4.292037), material kept inside the
lower edge's cylinder continued where a 90-degree rounding of the upper edge
takes it away. Before, each edge was a contour of its own: the lower edge
alone left the plate top's outline crossing itself
(BRepCheck_SelfIntersectingWire), the whole set came out removing 7.782
instead of 13.231 with 20 faces. MitCad's import of the reported design
(tools/cli/f3d-designs/f9d6d78a.txt): its Fillet2, these six edges with
radius 2, now parametric and verified against the file's history.

RollOnPastSliversInto (BRepFilletAPI_MakeFillet and ChFi3d_Builder): the
contour runs on past such a vertex only where both edges are of the edges
given there, the ones selected themselves. MitCad's fillet gives it the
sets' own edges while it builds a selection grown by its own tangent chains
(geometry/src/dressup.cpp, with_own_chains): a chain followed past the
selection stops at the sliver's tip, where other sharp edges meet, as
before the patch, and the fillet remarks the edges left sharp (mitcad#1914).
Without it a reported design's fillet of two edges with Tangent Chain on took
the collinear edge beyond such a vertex, which a later fillet of the design
rounds on its own: that fillet failed with its edge gone, and the first
fillet's remark was gone (the UI test ui-fillet-chain-remark, bundle-dev-817
and 822). The port test's second part, test_chain_followed_past_the_selection_stops_at_the_sliver:
the 104.8-degree chain's lower edge added alone, both edges given to
StopChainsAtTurns: with RollOnPastSliversInto of the lower edge alone the
contour does not take the upper edge; of both edges, or without the call, it
does.

The before/after proof (`tools/occt-port-proof.py 4480`) is still to run.

In the OCCT lab: case 4480-rounding-chain-on-past-a-sliver-ending-at-the-chain,
the same body made in DRAW, the six edges rounded with `blend` and
`mitcadblend`, and the body mirrored upside down (each chain's edges in the
other order) with `blend`: before, built but removing 7.782 instead of the
exact 13.2307, 20 faces, material missing at the 149.9-degree corner's upper
edge; with the patch all three valid, one solid, 13.231 removed, 16 faces,
the material checks right. Each edge alone and each chain's two edges:
before, the lower edges alone not valid (the self-crossing outline); with the
patch every one valid with its chain's exact volume. Of the lab's shared set
(291 cases, on the chain up to 4439) only this case,
3638-offset-arc-join-volume (its edges in another order, varying from run
to run as noted in section 4259) and 4372-round-top-notch-open (the shelled
cylinder of radius 17.9, not valid before or after, 10737.32 against
10737.39, as noted in section 4439) differ. OCCT's blend and chamfer groups
against the chain without the patch (754 cases): nothing fixed, broken or
changed (670 the same, 37 failing in both, 47 skipped).

## 4316

[4316-brepoffset-thick-solid-rounded-outside-dome-through-a-slanted-side.patch](../opencascade/4316-brepoffset-thick-solid-rounded-outside-dome-through-a-slanted-side.patch)

Test: geometry/tests/port/p4316-thick-solid-rounded-outside-concave-edge-at-a-removed-face.cpp
(geometry.port.4316), OCCT's thick solid alone
(BRepOffsetAPI_MakeThickSolid, 4 outside, arc joins, Skin, tolerance 1e-6),
the bottom removed, on three bodies:

- an L block (40 x 40 less a 20 x 20 corner, 20 high), its volume the
  grown L's less the block's by formula (20 672.14) within 1e-6;
- the lens of geometry.port.4307 (a dome of 30 on the bottom poking out
  through the slanted side);
- its cap (a dome of 20 on its own foot at z = 8), whose edge with the
  side stays above the bottom: a guard, built before the patch too.

Each must be one valid solid with every vertex on the body's skin (the
bottom left out) or 4 from it, within 1e-4. On the bottom's plane
4 / cos 15 also counts: there the slanted side's offset, extended down to
the removed bottom, is that far from the side's foot. The lens's and the cap's
volumes must match the lab's (64 813.2 and 63 568.5) within 1e-5. In the
OCCT lab (case 4316-shell-rounded-outside-concave-edge-at-the-removed-face):
without the patch the L block and the lens are not done and the cap
builds 63 568.5; with it the L block 20 672.1, the lens 64 813.2 and the
cap 63 568.5, each valid. Rounded inside and Sharp
outside are the same with and without the patch.
MitCad's Shell on the reported design: the
`shell_reported1496_whole.json` case of cli.shell_reported (MitCad Cloud
report #1496: the whole design, 4 mm outside Rounded, the bottom open). It
is refused there for a second cause, which this patch does not fix. The OCCT
lab's case 4316-shell-rounded-outside-whole-mirrored-body builds the mirrored
body whole, with the profile from -17.45 to 17.45. With the sweep's third
piece, the wall comes out invalid (BRepCheck_InvalidRange); without it, it
is valid. BRepOffset_Tool::ExtentFace rebuilds the section of the -x side's
offset with the offset of the sweep's tight end, a B-spline from the
intersection that ends 1.035 above the bottom. It gives that edge the range
from the vertex on the bottom, at -0.063 on the extended pcurve, while its 3D
curve stays on 0..1. The edge has the bad range already after
BuildOffsetByArc, before the loops, so it does not come from this patch's
change. Without the patch the wall was not done at all. Fixed by
mitcad#4384, a follow-up of mitcad#4316 (section 4384).

The cause, traced in the OCCT lab on the lens (the AsDes of each offset
face after Inter3d and Inter2d, and the loops' images):

1. Outside, the dome's edge with the slanted side is concave, so the
   offsets of the dome (a sphere of 34) and of the side intersect.
   Their section ends on the bottom at (21.591, ±26.265, 0).
2. The bottom's sections with the two offsets run past that point. The
   side's runs to y = ±24.18, where the side's moved edge with the dome,
   extended, meets the bottom (ExtentFace). The dome's runs to its moved
   foot's ends at x = 19.776.
3. Inter2d cuts the point into each of those edges twice: on the bottom,
   against the other section, and on the side's or the dome's offset,
   against their common section. The two cuts keep opposite sides of the
   point: FORWARD on one face, REVERSED on the other.
4. FuseVertices makes the two cuts one vertex. BRepAlgo_Loop::CutEdge
   sorts the cuts by parameter (Bubble), keeping the order they came in
   at the same parameter. With the start first (the bottom is
   intersected first), the pair made a piece of no length and the edge
   lost its whole kept piece: the side's section from y = 40 to 26.265,
   and the dome's foot from 26.265 round to -26.265.
5. The side's and the dome's offsets got no loop (no image after
   MakeLoops). The offset shape fell apart into three open shells and
   SelectShells kept none that closes, so the thick solid was not done.

An L block with its bottom removed fails the same way at its concave
upright edge. The patch: at one vertex inside the edge with the same
parameter, the end of a piece is sorted before the start of one. Both
pieces are made, and the loops drop the one that hangs past the corner:
its far end is the moved edge's vertex, on no other edge of the face.
A closed edge's own vertex is left as it was. It is both the edge's
ends (UpdateClosedEdge), and reordering there turned the lab case 3442's
hole 1e-5 from the seam (a top offset with sharp joins, no shape before)
into a solid of two faces.

The reported body rebuilt in the OCCT lab (case
4311-shell-rounded-dome-through-a-slanted-side, stopped after Revolve1):
Rounded 4 mm outside builds 26 848.3 mm3 (28 124.3 with the sweep's
third piece), each valid, not done before. Its other settings are
unchanged.

In the OCCT lab the shared set's 256 cases: 3 differ from the chain without
the patch. Two are this patch's: 4311-shell-rounded-dome-through-a-slanted-side
and 4316-shell-rounded-outside-concave-edge-at-the-removed-face, Rounded
outside built where it was not done. The third is
3638-offset-arc-join-volume, whose edge order and default-precision volume
vary from run to run. OCCT's offset, evolved and feat groups (the users of
BRepAlgo_Loop: offsets, BRepFill_Evolved, LocOpe_Generator) against the
chain without the patch: 981 the same, 130 failing both ways, 1224
skipped, and offset/compshape/A3, which OCCT marks as failing at random
(BAD before, OK after). None was fixed or broken. One that fails both ways
fails differently: offset/shape_type_i/C7, a 270-degree revolution of an
elliptic arc and a polyline offset by 1 with sharp joins (OCCT's own
TODO expects a wrong volume). Before, the volume was -1.6e15 and the
section with the body was not empty. After, the volume is 11 364.5 and
one face's area is negative.

## 4527

[4527-shapeupgrade-unifysamedomain-cone-faces-moved-along-their-slant.patch](../opencascade/4527-shapeupgrade-unifysamedomain-cone-faces-moved-along-their-slant.patch)

Test: geometry/tests/port/p4527-cone-faces-merged-along-their-slant.cpp
(ctest geometry.port.4527), OCCT alone: the triangle (2, 9), (6, 9),
(6, 5) in the XY plane, its slanted side one edge or two (split at (4, 7)),
revolved a full turn about the x axis, and the same mirrored in x (the cone
opening the other way). The split revolution has two faces of one cone
whose origins lie 2 apart on the axis (checked first). Merged as
SimplifyResult merges (ShapeUpgrade_UnifySameDomain): valid, one cone face,
the unsplit revolution's volume within 1e-9, every tolerance below 1e-5. A
cylinder of radius 8 from x = 0 to 5 cut by the split revolution and its
result merged (BRepAlgoAPI_Cut, SimplifyResult): valid, one cone face, the
volume of the same cut by the unsplit revolution within 1e-9, every
tolerance below 1e-5. Before, the merge moved the second piece's pcurves
2 mm along v instead of 2 sqrt(2) mm, 0.83 mm along the cone from their
edges. The reported design (GitHub mitcad/Mitcad#1578):
tools/cli/gear-chamfer-revolve-reported-test.py (ctest
cli.gear_chamfer_revolve_reported): the gear chamfered by a full Revolve
Cut valid, with the volume of the same Cut by one cone face, as opened,
edited and reopened; before the patch (MitCad 0.88.0) Check Geometry found
twelve collapsed edges across the tooth tips and the gear measured
566.66 mm3 where the Cut by one cone face gives 584.24 mm3.

The before/after proof (`tools/occt-port-proof.py 4527`) is still to run.

## 4489

Test: geometry/tests/port/p4489-slot-floor-rounding-ends-at-a-round-posts-side.cpp
(ctest geometry.port.4489).

A plate over z = 0 with two round posts under it at x = -15 and 15 (radius
2.5, a hole of 1.5 through post and plate, the posts' feet rounded with
0.1), a slot 1 wide across each post up to the plate. Each of the slot's
eight floor edges (a wall with the plate, from the hole to the post's
outside) is rounded alone with 0.3 and with 0.45: valid, one solid, the
volume added the exact material between the hole and the post's side
and foot rounding (0.020259 and 0.045168 mm3, a Simpson integral in the
test), within 1e-5.

Two faults at the rounding's end at the post's outside, where it is cut
by the foot rounding and then by the post's side
(PerformIntersectionAtEnd):

1. The cut crosses from the foot rounding to the side on the circle
   between them, whose arcs lie on either side of the slot. The blend
   prolonged crosses that circle on both sides of the post, each crossing
   as far past one end of the arc as the other is past its other end;
   patch 0025 compared those gaps exactly, so rounding noise chose, and
   some ends took the far side's crossing (the cut ran across the post).
   Gaps within ten times the blend's approximation tolerance are now the
   same, and the crossing nearer to the vertex is taken.
2. The rounding's contact on the plate runs on past the vertex (OnSame)
   onto the prolongation of the plate's edge with the foot rounding, an
   arc whose range at the left post starts just after the torus's seam
   (-0.008 to 2.747). IntersUpdateOnSame found the contact's point on the
   torus in the base period (u 6.101, not -0.182), the arc's parameter
   projected from it came a period off, the arc was prolonged the long
   way round, and the plate's boundary round the post lost it: the shell
   not closed. The point is now taken in the period nearest to the face's
   domain (ChFi3d_IntoFaceDomain).

In the OCCT lab (case 4489-slot-rounding-ends-at-round-posts, the
synthetic body and two of the design's bodies before its slot rounding:
the one stored in the file, one floor edge 1.137 long per side, and the
import's replay of it, each split where the post's side starts): without
the patch, at 0.45, three of the synthetic body's eight edges were not
valid (111.98, 12.36 and -2.06 mm3 added); with the first fault fixed two
of them came out exact, and with the second the third too. With both, the
synthetic and the replay bodies' 48 single roundings (eight edges at 0.2,
0.3 and 0.45) are all valid, at 0.3 and 0.45 within 1e-5 of the exact
material, at 0.2 within 3e-5 (0.009092). On the stored body 20 of 24 are;
the other four are not mended by this patch (at 0.45 one end not valid,
-1.48 mm3; three valid with 0.0017 to 0.0566 mm3 against 0.0203 and
0.0452).

Of the lab's shared set (297 cases) only this case differs, and
3638-offset-arc-join-volume (its edges of equal lengths in another order
from run to run) and 3984-twisted-cup-thin-wall (result lines the run
without the patch did not reach). OCCT's blend and chamfer groups are the
same with and without the patch (670 alike, 37 failing both ways, 47
skipped).

Not mended by this patch: in the import (the design `0974db2f`, traced
with MITCAD_TRACE_FILLET_WALK), where the slot's edges are rounded one
set after another, the far mouth's edges first, the arc ends at the far
crossing, which then lies on the edge, and patch 0025's order takes it
(10 of 318 end cuts traced ran from one mouth of a post to the other).
Ranking a crossing past the edge's ends behind those on it only where it
lies on another edge mended that, but changed the lab cases
4353-chain-past-a-rolled-on-rounding-end,
4353-synthetic-chain-past-a-rolled-on-end and 4421-nut-ring-rolls-on-rim
(valid results became invalid) and was left out. And the full round of all eight edges at 0.5 at
once (the design's own operation) is not valid with the patch as without
it, on the synthetic body too (a plate face's wire crossing itself, 0.329
of 0.4451 mm3): the two walls' roundings meet along the slot's middle and
end at one point on the foot rounding (a follow-up of mitcad#4489).

## 4479

[4479-intwalk-closed-line-ended-across-the-closure-of-a-closed-surface.patch](../opencascade/4479-intwalk-closed-line-ended-across-the-closure-of-a-closed-surface.patch)

Test: geometry/tests/port/p4479-intwalk-closed-line-ended-across-the-closure-of-a-closed-surface.cpp
(ctest geometry.port.4479), OCCT alone: p2971's closed C2 cubic spline
through eight points extruded 25 up, its top rim rounded with 3, four pins
of radius 3 and height 10 fused on the top at (+-30, +-12), and every face
and edge converted (BRepBuilderAPI_NurbsConvert: the top and the bottom
planar B-spline patches, the side a B-spline surface closed but not
periodic round the outline). The rounding removed with
BRepAlgoAPI_Defeaturing: done without warnings, valid, eleven faces, the
side grown back up to the top; the side then drafted 3 degrees outward
about the bottom (patch 4457): valid, eleven faces, more volume than
before; the top rim rounded again with 3: valid, twelve faces. Without the
patch the removal warns that it cannot remove the feature and the body
keeps its twelve faces. This is the case 4457's section leaves out (every
face of the rounded prism converted): with this patch the removal works
and the draft there is valid.

Where the removal stopped (found in the OCCT lab with traces): it grows the
side (z -142 to 164) and the top (along z 25) as it should, and the
face/face intersection of the two finds the closed section at z 25; but in
the general fuse the pave filler hands the intersection the point where
the side's seam crosses the top as its start point, the walk goes round
from u = 0 to u = 1 and its 3D closure check (upstream OCCT 8.0.1) closes
the line with its first point unchanged, at u = 0. The line's last span,
and the section's p-curve on the side, ran back across the whole side
(0.25 mm off at 97.5 % of the curve, up to the outline's size beyond), so
the section's 3D tolerance became 120 mm instead of 4e-6; its one vertex's
tolerance covered the whole closed curve, the pave block was dropped as a
micro block, the grown faces were not split, nothing closed the gap and
the removal refused the feature. The same intersection without the start
point ends at the side's boundary and is exact; with the side converted
alone (the planes kept) the section is a plane's and needs no walk.
The patch closes such a line at the twin of its first point at the end of
the range it arrives at (a parameter of a surface closed and not periodic
in it, a point on the closure); periodic parameters and lines closed
inside the range are as before.

In the OCCT lab (case 4479-removefeatures-all-bspline: the rounded prism of
2971-spline-prism.brep's case as stored, converted, and the same body built
as the port test builds it): before, the removal left twelve faces (184 808
mm3) and the draft was not reached; with the patch eleven faces, valid,
185 410 mm3 (the upright prism's 184 279 from the 2971 volumes plus the
pins' 1 131), the draft valid at 190 630 mm3 (the 2971 outward volume plus
the pins) and the rim rounded again valid with twelve faces; the body built
from the plain prism removed the same (eleven faces, valid). Of the lab's
shared set (292 cases) only this case differs, and
3638-offset-arc-join-volume, whose edges of equal lengths come in another
order from run to run. The cases 4457-draft-bspline-extruded-side and
2971-spline-side-draft give the same results as without the patch. OCCT's
boolean and lowalgos groups (4441 cases, lowalgos/intss among them)
against the chain without the patch: none fixed or broken, no changed
result, 3523 the same, 22 failing with and without it, 896 skipped. The
patch applies after 4311, 4473, 4480 and 4316, which touch other files.

## 4469

[4469-chfi3d-rounding-end-at-a-shallow-step-the-same-from-either-end.patch](../opencascade/4469-chfi3d-rounding-end-at-a-shallow-step-the-same-from-either-end.patch)

Test: geometry/tests/port/p4469-rounding-end-at-a-shallow-step-from-either-end.cpp
(ctest geometry.port.4469), OCCT alone: the block of patch 0951's test (x
-7..7, y 0..10, z 15..30), its wall y = 0 stepped back by 1, 4.3,
4.25688, 10 and 20 micrometres over z 21..22, as built and mirrored in
z = 0, its faces in either order; the wall's edge with the side x = 7 from
the step to the top rounded with 0.3: valid, one toroidal face (the end
turned on, not cut flat), the material taken the exact one within 2e-6
(the section along the edge and what the turning ball takes beyond the
stepped-back wall, by Simpson's rule). On this plain block the walking
intersection the patch replaces finds the cut both ways too, so the test
does not fail without the patch; it holds the exact cut's result. The
failure it was written for came from a stored design's body (a slot
outline's two tangent chains, 14 edges, ending at a 4.3 micrometre step):
in DRAW on two bodies before that rounding (1e-5 mm apart), the edges in
the item's order and reversed, the change of volume was -1.964030 three
times and -1.960130 once (the end cut flat), with the patch -1.964030
all four times. A slot of lines and an arc made in DRAW with such a step
did not reproduce it either. In the import lab, on the current dev the
design's later rounding at that step finds its edges by their names and
is verified with the patch, and is inferred from the history without it.

In the OCCT lab: case 4469-shallow-step-pivot, the block above with the
five steps as built and mirrored, rounded with `blend`: valid, the torus
end, the same material taken, before and after. Of the lab's shared set
(285 cases) only 3638-offset-arc-join-volume and 4372-round-top-notch-open
differ, both varying from run to run on one build (see 4439). OCCT's blend
and chamfer groups against the chain without the patch (754 cases):
nothing fixed, broken or changed (670 the same, 37 failing in both, 47
skipped).

## 4384

[4384-brepoffset-extended-section-keeps-its-range-on-its-curve.patch](../opencascade/4384-brepoffset-extended-section-keeps-its-range-on-its-curve.patch)

Test: geometry/tests/port/p4384-thick-solid-rounded-outside-section-past-its-curve.cpp
(geometry.port.4384), OCCT's thick solid alone
(BRepOffsetAPI_MakeThickSolid, 4 outside, arc joins, Skin, tolerance 1e-6),
the bottom removed, on the whole mirrored design of MitCad Cloud report
#1496 built as the OCCT lab's case 4316-shell-rounded-outside-whole-mirrored-body
builds it (with the sweep's third piece): the profile from x = -17.45 to
17.45 swept along its two arcs and the tight end, cut flat, both sides cut
15 degrees in, and a dome of 30 revolved a full turn. It must be one valid
solid with every vertex on the body's skin (the bottom left out) or 4 from
it within 1e-4 (on the bottom's plane also 4 / cos 15, the slanted sides'
offsets extended down to the bottom), its volume the lab's 35 176.2 within
1e-5. In the OCCT lab the wall is 35 176.2 with 21 faces and 32 vertices,
the worst vertex 7.5e-8 off; without the patch it is the same volume but
invalid (BRepCheck_InvalidRange on the -x side's section with the tight
end's offset).
MitCad's Shell on the reported design: the `shell_reported1496_whole.json`
case of cli.shell_reported (the whole design, 4 mm outside Rounded, the
bottom open: one valid body; refused in words before).

The cause, traced in the OCCT lab (ExtentFace's rebuilt edges, their
ranges and curves):

1. Outside, the offset of each slanted side meets the offset of the
   sweep's tight end, a B-spline surface, along an edge of both offsets:
   their section, on 0..1. It ends where the side's offset ends, 4 sin 15
   = 1.035 above the bottom: the offset faces end where the faces did.
   That is so on both sides.
2. ToContext extends each face next to the removed bottom down to it
   (ExtentFace): the edge on the bottom is rebuilt as the enlarged face's
   section with the bottom, and an edge next to it, not yet built by an
   earlier face, is extended along its pcurve on that face (ExtentEdge).
   The faces come in the order of the map, not of their shape.
3. On the +x side the side's offset (a plane) came first. The section's
   pcurve there is a B-spline; ExtentEdge extended it tangentially to the
   plane's bounds and the edge became that pcurve alone. Its vertex on the
   bottom lies at -0.069 on it. The 3D curve was made from the pcurve
   later: valid.
4. On the -x side the tight end's offset came first. There the section's
   pcurve is a whole Geom2d_Line (the iso u = 0 of the B-spline surface).
   ExtentEdge extends bounded curves only and kept the edge as it was,
   with its 3D curve on 0..1. Its vertex on the bottom, found on the
   enlarged surface, lies on the line at -0.063, and ExtentFace gave the
   edge the range -0.063..1, past its 3D curve's start.

The patch: where an edge ExtentFace rebuilds keeps a 3D curve (not a
periodic one, not a seam) and its new vertices lie past that curve, and
its pcurve on the enlarged face is a line, the edge is that line alone on
the enlarged face over the new range, with the vertices' parameters on it,
as an edge ExtentEdge extends is its pcurve alone. Its 3D curve is then
made from it: GeomLib::BuildCurve3d makes the iso of the enlarged surface
exactly. An edge whose range stays on its curve is left as it was. A first
try extended every such line in ExtentEdge; that changed the shared lab
case 2418-pipe-shell (crotch_rounded_a5 valid before, invalid after) and
the half body of case 4311 (Rounded 4 outside with the sweep's third piece
invalid, Rounded 4 inside not done), so it was narrowed to edges past
their curves.

In the OCCT lab the shared set's 264 cases: 3 differ from the chain
without the patch. One is this patch's: 4316-shell-rounded-outside-whole-mirrored-body,
`full s1 rounded_4` 35 176.2 valid (invalid before). 3638-offset-arc-join-volume
varies from run to run (its edges come in another order). In
4018-convex-rounding-runs-on-across-a-step the run without the patch
printed nothing (a rounding case, which this offset patch does not reach);
with it, its own line. The half body of case 4311 (Rounded 4 inside and
outside, with and without the sweep's third piece) and the three bodies of
case 4316-shell-rounded-outside-concave-edge-at-the-removed-face are as
they were.
OCCT's offset group against the chain without the patch: 683 the same, 128 failing both ways, 1193 skipped, none fixed or broken; offset/compshape/A3, which OCCT marks as failing at random (BAD before, OK after); and offset/shape_type_a/A1 (the body of the lab case 3638-offset-arc-join-volume), whose volume at the default precision read 0.0709586 before and 0.0709518 after, the two values it takes from run to run with its edges' order (section 3638). The patch applies after 4483, 4527, 4489 and 4479, which do not touch BRepOffset_Tool.cxx.

## 4499

[4499-draft-free-form-neighbour-grown-past-its-edge.patch](../opencascade/4499-draft-free-form-neighbour-grown-past-its-edge.patch)

Test: geometry/tests/port/p4499-draft-free-form-neighbour-grown-past-its-edge.cpp
(geometry.port.4499), OCCT's draft alone (BRepOffsetAPI_DraftAngle, 15
degrees about the XY plane, the pull +Z) on a reported design's body rebuilt
from its dimensions: a profile (a top from x = 16 round to x = -16 through
y = 32, two lines 4 down from its ends, the line across) swept (a pipe
shell) along a tangent chain of three arcs in the plane x = 0, fused with
the slab that fills it, the faces in one plane merged. Two tops:

- the arc of radius 32 (the reported design): the swept faces are a sphere,
  a torus and a nose (a surface of revolution of the arc);
- a quadratic Bezier curve through the arc's ends and its middle: three
  surfaces of revolution of that curve, which the draft continues straight
  on past its ends.

Each flat end (x = 16, x = -16) and both, leaning out and in: one valid
solid, the volume changed by the wedge between the end and its drafted
plane (tan 15 times the end's first moment about the XY plane): leaning
in by 1 to 1.3 times it (the top rises inward), leaning out by 0.7 to 1.001
times it (the top continues past its edge falling away). MitCad's Draft on
the same body: geometry.draft_swept_ends (geometry/tests/test_draft_swept_ends.cpp),
the body made by MitCad's own Sweep and Extrude, each end and both, in and
out by the angle's sign and by Flip Pull Direction, the faces' names kept
and points just inside and outside the drafted ends checked.

In the OCCT lab (case 4499-draft-ends-of-a-swept-loaf, the arc top as a,
the Bezier top as c; the body 66 242.6, with the Bezier top 66 091.5):

| draft | a before | a after | c before | c after |
| --- | --- | --- | --- | --- |
| x = 16 in | invalid (wire not closed) | 59 959.6 | 59 844.1 | 59 844.1 |
| x = -16 in | 59 959.6 | 59 959.6 | 59 844.1 | 59 844.1 |
| both in | invalid (wire not closed) | 53 676.6 | 53 596.7 | 53 596.7 |
| x = 16 out | invalid, 51 359.3 | 70 906.4 | invalid | 70 763.7 |
| x = -16 out | invalid, 51 211.2 | 70 758.2 | invalid | 70 763.7 |
| both out | invalid, 34 317.6 | 75 423.0 | invalid | 75 436.0 |

The reported body itself, exported from the design (case script not in the
set: the design is not shared), drafts to the same volumes as a. The two
ends leaning out of a differ by 148 mm3 though the body is symmetric. Traced
in the OCCT lab (mitcad#4642): the two results, mirrored, cut each other to
nothing both ways, and face by face only the drafted sphere differs, 1828.63
mm2 on the right end's result, 1814.99 on the left end's. That face's exact
area (the sphere of radius 32 about the origin where y >= 0, z >= 0 and
-16 <= x <= 16 + z tan 15, integrated as R dx dtheta) is 1814.994, so the
right end's measures 13.64 mm2 too much, and R / 3 times that is the 148
mm3. Its edges' curves on the sphere lie within 3e-8 of the edges (xdistef),
every tolerance is below 3e-7, and remaking the curves (fixshape) changes
nothing: the drafted geometry is right, and BRepGProp, with its fixed rule
and its adaptive one alike (vprops at 1e-6, 1e-9 and 1e-12), measures that
face wrong. MitCad measures volumes with its own integration
(geometry/analysis/src/face_integral.cpp); geometry.draft_swept_ends
requires the two ends alone to change the volume alike, within a millionth
of it.

A neighbour that is a true B-spline surface (the patch's FreeFormGrown, which
the swept tops above do not reach: they are surfaces of revolution), mitcad#4642:
geometry.port.4499's lofted top and the OCCT lab's case
4642-draft-ends-of-a-lofted-block. A block lofted (not ruled) through three
sections in the planes x = -16, 0 and 16 (the line z = 0 from y = -20 to 20,
24 up at y = +-20, a quadratic Bezier top through height 30, 36 and 30): four
B-spline faces bounded by the end planes and two planar caps, volume
39 253.3. Each end and both, 15 degrees about the XY plane: in, -4780.1 each
end (wedge 4218.6), -9560.3 both; out, 3777.3 each end, 7554.6 both; every
result valid. On the chain without the patch the three drafts out fail
("Impossible edge recomputation") and those in are the same. The shared
set's 312 cases then differ from the chain without the patch in 7: the five
above, the new 4642 case, and 4043-rim-full-round-parting-round-a-notch,
whose run without the patch printed no lines for its last case (a rounding,
which the patch does not touch).

The causes, traced in the OCCT lab on case a:

1. Leaning in, the end at x = 16 meets the torus whose face runs across the
   surface's v seam (v from -30 to 30 degrees); the new edge's curve on it
   was projected at v = 330 degrees and the torus's wire did not close.
   NewCurve2d moved a curve by a period only on a cylinder, a sphere, a
   cone or a circle's extrusion, and only in u. The end at x = -16 met the
   torus where no period was crossed.
2. Leaning out, the end's plane cuts the torus in two loops, which the
   intersection gives as B-spline lines; Perform took the one whose start
   lay nearest the edge's first vertex: the loop on the far side of the
   tube, a closed line starting 85 from the vertex and passing 59 from it
   (the near loop's lines start 123 from it and pass 8 from it). With the
   Bezier top the end's plane cuts the continued nose in two branches from
   one point, and the far branch started nearer.
3. Leaning out, the end meets the nose (a surface of revolution of the
   profile's arc, trimmed to the face) only past the arc's end; Propagate
   kept the nose's surface as it was, and the intersection ended there.
4. With the Bezier top, leaning out, the edges where two swept faces meet
   tangentially (the profile's copies) could not be intersected again on
   the continued surfaces; a curve NewCurve2d could not project then came
   back null and was read (a crash).
5. The port test makes every arc through three points (GC_MakeArcOfCircle),
   so each circle, and each swept surface of revolution's seam, starts where
   its arc starts. Built so (lab case
   4499-draft-ends-of-a-swept-loaf-three-point-arcs), the first round of the
   patch left the Bezier top's end at x = -16 leaning in, both in and x = 16
   out not done, and the arc top's ends leaning out invalid; the port test
   failed so in the bundle check. (a) The end's edge on a swept face starts
   on the seam: the plane's section comes as two B-spline lines meeting
   there, one on each side, equally near the vertex, and the one running
   away from the face was taken. (b) The profile's copy where the torus
   meets the nose, kept by the draft, runs past its old range to the moved
   vertex on the nose continued on its circle; projected anew, its curve on
   the nose covered a tenth of that range (BRepCheck_InvalidRange).

The patch: (1) any periodic surface's projected curve is moved by whole
periods in u and v to lie by the edge's old curve; (2) among the B-spline
lines passing nearest the vertex, those passing nearest the middle of the
edge, and of them the one starting nearest the vertex (5a); (3) a neighbour the draft keeps
is continued past the bounds a drafted face leans out over (a surface of
revolution or extrusion on its swept curve's untrimmed curve, a circle's
arc exactly, a B-spline or Bezier curve straight on; a B-spline or Bezier
surface straight on along its tangents), and the edges of a face continued
straight on are made again on it, an edge along the way it grew as that
iso line, and an edge the draft keeps on a face continued with its
parameters kept takes its old curve on the face, untrimmed, where that lies
on the edge over the new range (5b); (4) a curve NewCurve2d cannot project
is a Standard_ConstructionError. A draft leaning in continues nothing.
Built with three-point arcs, with only the path's or only the profile's
arcs so, and as the first case, every draft is valid with the volumes of
the table.

Still refused: a drafted end that would make a face vanish (the profile
swept along the first arc alone and joined to the slab, its end 15 degrees
out: the sweep's end face between the slab's top and the sphere, 4 high,
would need a negative height at the drafted end) keeps "Impossible edge
recomputation". There the curved face beside the end is a sphere, which
MitCad's refusal in words (faceops.cpp, refuse_free_form_neighbour) does
not take for a free-form face, so the kernel's failure stands. With the
profile's arc as a rational B-spline (exactly the arc, the swept top a
surface of revolution), checked in the OCCT lab for mitcad#4642: 15 degrees
out is valid (55 981.8 each end), 20 to 40 degrees out fail alike, and
split at z = 10 the upper half's end fails from 30 to 45 degrees out about
z = 10 while the lower half's drafts (40 out, 15 in). MitCad's Two Sides
and Symmetric drafts about z = 10 refuse those in words and mark the swept
top (geometry.draft_swept_ends); One Side refuses the same way once its
ways past cut-outs and features fail too.

In the OCCT lab the shared set's 297 cases: 4 differ from the chain without
the patch. With (5), on the chain that now ends with 4527, 4489 and 4479
before this patch, the set's 304 cases give the same results as the first
round, except the new 4499-draft-ends-of-a-swept-loaf-three-point-arcs
(every draft valid; without the patch the Bezier top's end at x = -16 and
both, leaning in, were not done, and the arc top's ends leaning out were
invalid).
- 4499-draft-ends-of-a-swept-loaf: this patch's, as in the table.
- 3755-draft-closed-edge-and-leaning-seam: its seam left beyond its
  tolerance, invalid before (9.4769e8), is now valid with the plain prism's
  drafted volume (2.863e9): the seam's curve on the closed spline side, a
  periodic surface of extrusion, is moved by its period (1.).
  geometry.port.3755 now expects that (valid, the drafted prism's volume).
- 3171-draft-notch-at-closing-point: the notch beside the seam on its other
  side, drafted inward, was not done and is now an invalid body. The seam,
  tilted with the draft, runs into the notch, and no draft keeps that
  topology. Before, the notch's edge took an intersection line starting
  0.825 from its vertex and running below the notch's floor, and the draft
  stopped. Now it takes the line passing 0.053 from it, the edge's own (the
  side leaning 3 degrees at height 1), and the draft goes on. MitCad's
  Draft refuses both alike (check_result, then the ways past cut-outs and
  features). geometry.port.3171 now accepts either.
- 3638-offset-arc-join-volume: its edge order and default-precision volume
  vary from run to run.
OCCT's draft group against the chain without the patch: 96 the same, 10
failing both ways, 6 skipped, and draft/angle/F9 fixed (a torus fused with
a cone, drafted 1 degree: an invalid body of negative area, valid now, area
11 090.1; the cone's edge curve on the torus moved by its period). Two that
fail both ways fail differently, by the same move (switched off in the lab,
both are as before). draft/angle/K8 and K9 are a torus fused with a prism
and with a pipe, drafted 5 degrees. They stay invalid, but their area goes
from 9 447.7 to 7 721.6 and from 9 975.4 to 18 815.6, so OCCT's expected
area no longer matches either.

The before/after proof (`tools/occt-port-proof.py 4499`) is still to run.

## 4449

[4449-chfi3d-rounding-end-on-the-face-across-the-floor-where-the-wall-runs-on.patch](../opencascade/4449-chfi3d-rounding-end-on-the-face-across-the-floor-where-the-wall-runs-on.patch)

Test: geometry/tests/test_fillet_pocket_floor_end_at_rim.cpp (ctest
geometry.fillet_pocket_floor_end_at_rim), MitCad's own extrusions and
join: a plate under walls holding a pocket open towards the rim, its
floor bounded by a line and two quarter arcs of 7.5, the quarter
cylinders running on tangentially past the rim into walls 2 thick that
stand on nothing; the floor's three edges with the walls rounded with 2:
one valid solid of three more faces, the corner under the rounding filled
up to the rim's plane and nothing past it, the walls and the plate kept,
the volume added the rounding's own (35 (4 - pi) for the straight piece
and two quarter turns of the section 4 - pi about the cylinders' axes,
49.0655 mm3) within 1e-4. Without the patch the geometry kernel's corner
fails at both ends ("two faces met round the vertex share no edge").

In the OCCT lab: case 4449-pocket-floor-rounding-ending-at-the-rim (the
import's body before mitcad#4449's Fillet3, a lid's pocket whose floor is
a slanted plane; its three edges with `mitcadblend` 2): before, not built
(PerformMoreThreeCorner's "Failed to find edge" after the general cut
found the blend crossing no edge of the face under the wall); with the
patch built, valid, 186 faces and 147.782 mm3 added, the stored design's
body after the item exactly (186 faces, 147.782 mm3 added; the result and
the stored body differ by 0 mm3 both ways). The rounding's side 1 is the
wall there (the shortcut on Face[2]). Case 4449-synthetic-pocket-floor-
end-at-rim, the test's body made in DRAW (its side 1 the floor, the
shortcut on Face[0]): before, not built; with the patch valid, 19 faces
(16 before), 49.0653 mm3 added. The DRAW body's cylinder had first its
seam on the tangent line at one end (the seam counts as an edge of the
vertex there, six faces round it): that end still fails, as before; the
case turns the cylinder so that its seam lies in the removed volume. Of
the lab's shared set (280 cases) 4 differ: these two,
3638-offset-arc-join-volume (its edge order and volume vary from run to
run) and 4026-side-hole-after-tip-rounding (the reference's log holds its
"exit 0" line twice, written by two slots on the same chain; every result
the same). OCCT's blend and chamfer groups against the chain without the
patch (754 cases): nothing fixed, broken or changed (670 the same, 37
failing in both, 47 skipped).

## 4470

[4470-brepoffset-pockets-piercing-a-bore-and-images-on-one-circle.patch](../opencascade/4470-brepoffset-pockets-piercing-a-bore-and-images-on-one-circle.patch)

Test: geometry/tests/port/p4470-retainer-pockets-offset.cpp
(ctest geometry.port.4470), OCCT alone, a guard: a ring round the y axis
(a web 0.5 thick between a bore of radius 6.66 and a rim of radius 10.2),
eight spheres of radius 1.96 on the circle of radius 7.6 cut through it
(one on the bore's seam), plain and with a band revolved below the rim;
one pocket and all eight moved by -0.1, the other faces at zero
(BRepOffset_MakeOffset, Skin, the intersection join, tolerance 1e-6, as
MitCad's Offset Face): done, valid, the body's faces (19, 23), volumes
54.283 and 51.216 (the ring 54.721), 54.950 and 51.884 (with the band
55.388). These bodies are offset alike without the patch: the failing
configuration was not rebuilt from primitives. The body it was made for
is the input of MitCad's offset of a ball retainer's eight pockets (an
`.f3d` design's Offset Faces item, cli.f3d_offset_pockets, mitcad#4443):
88 faces, a flat web between a bore and a rim, the cage's tori and the
pockets' housings and lips round the same axis. Its import now requires
the item parametric, verified and read.

The OCCT lab's case 4470-ball-retainer-pockets-offset (that input, kept
in the lab only, written by `MITCAD_OFFSET_DUMP`) moves one, two and all
eight pockets by -0.1: before, not done (BRepOffset_CannotExtentEdge);
with the patch valid, 88 faces, volumes 52.094, 49.474 and 33.752 (the
input 54.714, each pocket 2.62 less). Moving the web, the bore or a rim
face instead is still not valid (it was not done before; MitCad refuses
an invalid result as before); moving a housing gives a valid 53.413.
Case 4470-ball-retainer-synthetic is the port test's ring.

Narrowed after a bundle check: with the first version of the patch the
Shell of a reported design (cli.shell_sharp_reported, a 2 mm Sharp
shell) failed, the kernel's thick solid no longer done; the Shell's input
was not taken into the lab, so which change did it is not known. Both
changes now apply only where the retainer needs them: the cut of a ring
(cause 1) only where the edge is open in the faces too (no other edge of
both faces at either of its ends; where the faces' common edges go on
round, the ring is the image of them all, as before), and the meeting on
one curve (cause 2) only where one image is a whole closed curve
(ImageIsWholeCurve, the web's circle). The retainer's case gives the same
volumes with the narrowed patch, and cli.shell_sharp_reported passes with
it.

The lab's shared set (303 cases, against the dev chain without 4470):
besides this case, only 3638-offset-arc-join-volume differs, as it does
from run to run (sections 4259 and 4439). (The first version also changed
2800-boss-wall-in-rib-past-the-seam's rib8-in and rib352-in from not done
to done but not valid, the meeting of images on one curve at a cone's
seam; the narrowed one leaves them as they were.) OCCT's own DRAW groups
were not run for this patch.

The final bodies of the design's import (the import lab): the offset item
parametric, verified and read; the two halves of the retainer piece (a
split after the offset) are 0.06 % larger in volume than the file's
(16.8759 against 16.8656 mm³ each, their boxes within 10 µm), above the
import's 0.01 % warning threshold: the offset's 33.752 mm³ against the
file's 33.733. Where the 0.019 mm³ lie is not found (the file's state
body after the item was not compared face by face).

The causes, traced in the lab (the failing face and edge at
ConnexIntByInt's return, the images on each offset face, the loops of
BRepOffset_MakeLoops), one behind the other:

1. The bore's face between two pockets is a cylinder of 17.6 degrees,
   enlarged by a tenth of the rest of its period each way (34 degrees),
   so the whole section of the bore with a pocket's sphere lies on it: a
   ring round the pocket, in three pieces (split where it crosses the
   sphere's seam plane and the ring's middle plane). The bore's edge to
   the pocket is the short piece of it across the web; its image was the
   whole ring. GetEdgesOrientedInFace found no end of the chain on a face
   closed in neither direction (mitcad#3384) and ConnexIntByInt returned
   false: BRepOffset_CannotExtentEdge, on the bore beside an unmoved
   pocket (all images are made, the unmoved faces' at zero). Taken whole
   (tried first: the piece nearest the corner as the chain's end), the
   ring's far side was a second path between the image's corners and
   crossed the bore's circle at the far corner of the window, and the
   offset faces got wrong loops (a valid solid of volume 915). New in
   BRepOffset_Tool::Inter3D: where two elementary faces' offsets meet in
   one simple ring of pieces (each vertex the end of two, no periodic
   curve) and the edge between them is open, the image is the run of
   pieces from the one nearest the edge through common vertices, those
   within twice the offset at the edge's middle past the nearest; the
   rest is left out, only where that leaves the ring open.

2. The rim (a surface of revolution), the web and the cage's tori revolve
   round one axis; the rim's edge to the web and its edge to a torus lie
   on one circle at y = -0.25 and continue each other where the web ends
   at a window and the torus begins. Their images (at zero, the same
   surfaces) are the whole circle and an arc of it: the intersection at
   the corner is the arc, no point, and nothing cut them there; four rim
   faces and five tori got no loop and kept their enlarged surfaces. New
   in BRepOffset_Inter2d::ConnexIntByInt: such edges (RunOnAtVertex,
   neither tangential) meet where the curve passes the vertex, as the
   images of one crease split there (MeetOnOneCurve, mitcad#2542, now
   also where one image is an arc of the other's), only where the images
   of the other edges at the vertex pass there too (OtherImagesPassAt).
   Without that last condition the hinge's step of case 3880-hinge-step
   (the end face moved alone) got a vertex of 0.225 tolerance.

## 4508

[4508-chfikpart-chamfer-between-a-plane-and-a-coaxial-torus-is-a-cone.patch](../opencascade/4508-chfikpart-chamfer-between-a-plane-and-a-coaxial-torus-is-a-cone.patch)

Test: geometry/tests/port/p4508-chamfer-between-a-plane-and-a-coaxial-torus.cpp
(ctest geometry.port.4508), OCCT alone: a slab 3.5 thick (z -4 to -0.5,
below the torus's equator, its v seam) bounded by a torus about z (R 15,
r 11): its part inside the tube (convex) and an annulus of 20 to 30 with
the tube cut out (concave). The top's circle on the torus chamfered with
an equal distance 1, two distances (1.2 on the top, 0.8) and 1.6 on the top
at 40 degrees: one valid solid with one new face, exactly one cone about z
through both contacts as the walk defines them (within 1e-9), and the
material taken the region between the edge, the contacts and the tube's
arc swept about the axis (Pappus, within 1e-6 relative). Before: the new
face a B-spline (no cone), the volume 2e-8 relative off.

In the OCCT lab (12.12.2026): case 4508-synthetic-chamfer-coaxial-torus,
the test's bodies in DRAW: with the patch one cone each, the contacts on it
within 1e-9 and the volumes Pappus' within 1e-9 (before: no cone, 81.406608
against 81.406610 for the convex equal distance). Case
4508-rim-chamfer-end-cut-by-side-wall, a stored design's plate before its
chamfer of the end caps along the rim's tori (R 15 and R 310, r 11), 1.6 on
the cap at 40 degrees: with the patch four cones (the stored design's,
apexes within 1e-7) and the corners where the R 310 rim's cut meets the
side wall within 1e-5 (1.4e-6); before, B-splines with those corners at
1.4e-5. A first version without the joined cut made the cones with those
corners 1.425 mm loose: on the R 310 rim the cap's contact leaves the cap
16 mm before the spine's end and the cone is cut there by a side wall
extruded from a profile whose parameter speeds up at a knot; GeomInt gives
that cut in two pieces, ChFi3d_ComputeCurves took neither and walked it,
and the smooth approximation of the walk missed the knot. The rounding of
the chamfer's edges after the next chamfer then joined its end to that
loose corner and the one after it (a rounding of 1 along the rim) could not
end there (mitcad#4508's Fillet28, retried on the stored state).

Of the lab's shared set (303 cases with the two new ones) 7 differ: the two
new ones; 3638-offset-arc-join-volume (its edge order varies from run to
run) and 3470-cone-torus-and-plate-rims-chamfered-beside-the-seam (its
S2546 volume, 1217.020426 as in a rerun of the chain without the patch);
and three where cuts GeomInt gives in pieces are now joined (each joined
cut on its surfaces within 1e-7): 3427's chamfers of the cone's rim and
notch 1.5e-4 mm³ more (the cone's seam and away from it now 7e-6 apart, 2e-5
before), 3165's rounding beside the sphere's seam 7.886009 against 7.886724
away from it (7.886934 before; the small one 1.2e-7 apart, 2.5e-7 before),
and 3304's sphere cap chamfered beside the seam 411.748 (412.257 before; the
exact 385.50 neither, as documented for patch 3426). A first version of the
joined cut joined two branches meeting at a point (up past the end and
back) and left 3375's rounding of 1 with a self-intersecting outline; the
pieces now go on in one direction (within 0.05 rad) and 3375 is the
chain's again. Of the patch's first version (the analytic cone alone): 6
half-torus rims chamfered with a notch beside the seam came out invalid,
the rim's sliver between the seam's vertex and the notch built as an
analytic piece of its own; spines with such a sliver are left to the walk.
OCCT's blend and chamfer groups against the chain without the patch (754
cases): nothing fixed, broken or changed; 670 the same, 37 failing in
both, 47 skipped.

The stored design of mitcad#4508 in the import lab (12.12.2026): 98
timeline items, 92 parametric, 0 partial, 0 fallback, 6 skipped; Chamfer1,
Chamfer2, Fillet27 and Fillet28 parametric and verified on the replay's
bodies (Fillet27 3.4 s, Fillet28 0.4 s), no step back to the stored state
(before the joined cut Fillet28 needed one: the replay's Fillet27 joined
its end to Chamfer1's 1.425 mm loose corner and Fillet28 could not end at
it).

The joined cut's synthetic test (mitcad#4645): the test's third function
(test_cone_cut_by_a_wall_in_pieces_is_joined), OCCT alone. The convex slab
above, turned 135 degrees about z so that the torus's seam lies away from
the notch, with a notch cut by a prism from the top down to the bottom (so
that the wall's edge on the top is the profile itself, the body's largest
tolerance 2e-5). The notch wall is extruded along z from a degree 5
profile in two pieces: a curve and a straight line tangent to it at a knot
of multiplicity 5 at (25.5, 0), the line's poles ten times as far apart
as the curve's last two (the parameter ten times as fast on the line, as
a fitted curve continued by a line). The top's outer circle chamfered
with 1, and with 1.6 on the top at 40 degrees: the cone's cut by the wall
crosses the knot (its ends at the profile's parameters below and above 1)
and GeomInt gives it in two lines meeting there. Checked: valid, one cut
between a cone and the wall, on the exact cone and the wall within 1e-5,
its tolerance below 1e-4 and its corners within the body's. In the OCCT
lab (13.12.2026) with the joined cut switched off in the slot (a trial
switch, not kept) the cut was walked and lay 3.9e-3 mm (1) and 0.038 mm
(1.6 at 40 degrees) off, the corners as loose; joined, 2.8e-7 and 1.2e-6.
Smaller speed changes at the knot (2.5 times) or a profile of degree 2
gave GeomInt one line, approximated across the knot (7.9e-4 and 2.1e-3
loose), which the joined cut does not take. Lab case
4645-cone-cut-by-wall-in-pieces is the same body in DRAW.

The stored design of mitcad#4508 in the import lab on dev (13.12.2026):
92 parametric, 0 partial, 0 fallback. Its plate's remaining differences,
from the import's dressup dump (the items' inputs and the file's states
before and after them) compared face by face in DRAW:

- The plate's first departure is Fillet11 (rolling-ball corners): its
  main faces lie on the file's within 0.01 mm, its two corner faces
  0.028 and 0.031 mm off; the plate stays 0.031 mm off the file's states
  from there on (also in 0.88.0, before this patch). Every later item is
  measured against that.
- Fillet25 (radius 0.86, 149 faces against the file's 152; the final
  plate 226 against 229 in this run, the same three faces carried to the
  end): both bodies have 145 faces before it and match face by face in
  its region (the chain's vertices within 2.3e-6 mm). The file's Fillet25
  also rounds a chain of seven short edges (0.48 to 1.39 mm, x from -2.23
  to 2.23) where the side wall meets the rim's roundings: three faces
  (0.95 mm² across x = 0 and two corner patches of 0.086 mm²) the replay
  lacks. The import's definition with those edges fails ("the fillet would
  leave the body open"); OCCT alone gives the same on the replay's body
  (BRepCheck: unorientable shell, not closed) but a valid body on the
  file's own state before Fillet25. There the faces beside the chain,
  made by Fillet28 (radius 1 between Chamfer1's cone and the rim's torus,
  coaxial), are exact tori (R 24.771, r 1); in the replay they are walked
  B-splines (69.3806 mm² against 69.3805). Fillet28 rounds one tangent
  chain of nine edges over both rims and the short pieces between them,
  which OCCT walks as one stripe; on a single circle between a coaxial
  cone and torus the walk already ends with the exact torus (DRAW, R
  8.695917 against 8.695920 analytic), so an analytic coaxial
  cone-torus piece alone would not change this chain. Left to a
  follow-up of mitcad#4645.
- Times: Chamfer2's definition 1 (by the file's names) agrees with the
  file's faces within 0.01 mm in 0.6 s, but only loosely by the measures
  (the 0.031 mm above), so the import goes on in rank order; definition 5
  (the edges the import infers from the state after it, two of them caps'
  edges of 4.386 mm the file does not chamfer) fails in the kernel ("the
  bevel along an edge fails", then the result would not be closed) after
  26 s (5.3 s in 0.88.0, before this patch); the item 27 s. Fillet25's
  definition 1 matches its state only within 5e-5, and definition 3 (eight
  edges) then runs its 20 s share on the replay's body (1.4 s in 0.88.0).
## 4512

[4512-chfi3d-rounding-cut-past-its-last-section-where-both-contacts-reach-the-face-at-the-end.patch](../opencascade/4512-chfi3d-rounding-cut-past-its-last-section-where-both-contacts-reach-the-face-at-the-end.patch)

Test: geometry/tests/port/p4512-frame-corner-bore-ridge-capped-past-its-last-section.cpp
(ctest geometry.port.4512), OCCT alone (mitcad#4570): a frame's corner
built from primitives, three tubes (19.5 outside, bores of 17.5) on axes
at 60 degrees to each other running from one point, a ball of each
radius at the point, the outside cut flat 5.83 and the bores 3.83 behind
the point across the corner's axis of symmetry, a rod of 2.5 along that
axis from the back wall, the faces of one surface merged. The bores'
seams lie 0.124 rad before the line that faces the axis, as on the
stored body of mitcad#4512's design; that is what the test needs: with
the seams 0.1 rad before that line to 0.05 rad past it every edge rounds
without the patch too, at 0.124 and 0.15 rad none does. Each of the six
edges between two bores rounded alone with 0.5: valid, one solid, 2.8 to
3.4 mm3 taken (3.1 in the OCCT lab). Without the patch none of the six is
built ("OneCorner : echec calcul intersection" at the back wall, both
contacts there in one section), checked in the lab with
BRepFilletAPI_MakeFillet (DRAW's `blend`) on the chain with and without
the patch. The tubes' corner's far end, named below, is port patch
4570's (its section).

In the OCCT lab on dev's chain (12.12.2026), lab case
`4512-rounding-cut-past-its-last-section` on the import's stored body
before the design's Fillet6 (three bores of 17.5 on the frame's axes, a
bore of 2.5 along their axis of symmetry, the back cut flat): the edge
between two bores rounded with 0.5 alone, and the three edges of the
corner together, failed before ("OneCorner : echec calcul intersection"
at both ends of the edge: the cut found no line, the walk along the
intersection stopped at its first point) and are built now, the corner
taking away 9.100 mm3 (the file's own result 9.0 mm3 less than the body
before it, 41 faces against our 42) with one fault more than the body
had: an edge of a bore's face whose curve lies 1.2e-5 beyond its
tolerance of 2.43e-4, as on the other two edges of the corner rounded
alone before the patch (MitCad's dressup widens such inherited curve
tolerances, `widen_inherited_curve_tolerances`). The tubes' corner before
the design's Fillet1 (radius 2) still fails: the patch cuts the cap at
the end where both contacts meet the plane at the end (they are 0.06 mm
apart there), and the edge's other end fails on its own ("OneCorner :
bouchon non ecrit", no intersection taken where the walk was not carried
over a seam to the end edge). Of the lab's shared set (298 cases) 12
differ: the new case, and 11 whose runs never enter the new function
(traced): `4460-joint-across-crease` and
`4460-synthetic-joint-across-crease` give patch 4460's documented
results on the slot and its results before 4460 on the reference build
(`ref-1b42ce0d56e1`), so that reference does not match its chain; the
others (`4311-shell-rounded-dome-through-a-slanted-side`,
`4316-shell-rounded-outside-whole-mirrored-body`,
`4369-ball-on-a-face-unmet-edge`, `4417-drafted-cylinder-cut-along-its-seam-shell`,
`4424-closed-offsets-of-symmetric-notched-spline-plates`,
`4448-half-torus-arc-join`, `4457-draft-bspline-extruded-side`,
`4517-half-torus-holes-at-rims-arc-join`,
`3638-offset-arc-join-volume`) are offsets, shells, drafts and a
rounding that do not reach the changed corner either.

The before/after proof (`tools/occt-port-proof.py 4512`) is still to run.

## 4518

[4518-intwalk-walk-from-seam-crossings-of-a-section-narrower-than-the-first-step.patch](../opencascade/4518-intwalk-walk-from-seam-crossings-of-a-section-narrower-than-the-first-step.patch)

Test: geometry/tests/port/p4518-section-across-a-torus-seam-narrower-than-the-first-step.cpp
(ctest geometry.port.4518), OCCT alone: a torus 1000 across (tube 1, its
seam meridian on +x) and the side of a hole 0.12 across, 0.25 deep, with
its axis at x = 500.4 and at x = 500.43998 (on the seam meridian): the
section of the torus face and the hole's side as long as with the torus
turned 30 degrees (its seam away from the hole), and the cut of the half
torus (above z = 0) by the hole valid, of 4 faces, no edge of more than
two faces, the volume of the turned cut, the hole open through the torus
at its far side. Without the patch the section is empty and the cut has 5
faces (part of the hole's floor outside the torus, an edge of three
faces).
MitCad's own: geometry/tests/test_torus_seam_hole_cut.cpp (ctest
geometry.torus_seam_hole_cut), MitCad's Cut of two thin half-torus stress
items' bodies (mitcad#4487) as they build them, each valid with the faces
and the volume it has with the seam turned away; and
geometry/tests/test_shell_rounded_half_torus_rim_hole.cpp (ctest
geometry.shell_rounded_half_torus_rim_hole), the first item's Rounded
closed shell 0.06 inside: one valid solid, its cavity 789.980802 mm3 (the
plain cavity less what the hole and the groove take from it, counted on a
grid), refused before.

In the OCCT lab (case 4518-section-across-a-torus-seam-narrower-than-the-first-step):
without the patch the section is empty with the ring 1000 and 100 across
(found with 10 and 5 through interior points), the cut 5 faces with the
seam through the hole; with the patch the section has its curves with the
seam through the hole as turned away, and the cut 4 faces, the hole's part
inside the half torus 0.00278802 (x = 500.4) and 0.00240338 mm3
(x = 500.43998) either way. The first item's Rounded offset (arc join,
offsetparameter 1e-6), built as MitCad builds it (the groove's cylinder
with its seam at the top): 789.980803 mm3, valid; the hole alone 790.014176
(counted on a grid: 790.014173), the groove alone 789.983764 (789.983761).
The second item's still fails: the six holes alone crash the offset
(SIGSEGV), with the hole near the rim it raises NCollection_DataMap::Find,
mitcad#4517's failures.

The shared set's 301 cases: 2 differ from the chain without the patch,
this patch's own case and 3638-offset-arc-join-volume (its edge order and
default-precision volume vary from run to run). A first version halved the
first step in a single pass; then 3157-hole-along-cylinder-seam-under-rounding
(wrong before: valid, removing 9195196.929 mm3 where the hole turned away
removes 9177423.875) removed 9224998.793: the half of its section with the
rounding was walked from the rounding's seam point instead of from the top
(the same curve, 1048 points instead of 1010), and 2768-fin-root-rounding's
volumes changed in the seventh digit. With the second pass both are as
before. OCCT's boolean group against the chain without the patch: 3305 the
same, 2 failing both ways, 786 skipped; lowalgos and hlr (the surfaces'
intersections and the contours, the walk's other users): 218 the same, 20
failing both ways, 110 skipped; none fixed, broken or changed.

## 4526

Test: geometry/tests/port/p4526-slot-floor-rounding-bevelled-feet-and-solid-posts.cpp
(ctest geometry.port.4526).

Patch 4489's plate with two round posts under it (radius 2.5, a slot 1
wide across each post up to the plate) in three more variants: the posts'
feet bevelled 0.1 by 0.1 (a cone) with a hole of 1.5 through post and
plate, and solid posts with the feet rounded with 0.1 or bevelled. Each
floor edge of the slot (a wall with the plate; through a solid post it
runs from side to side) is rounded alone with 0.2, 0.3 and 0.45: valid,
one solid, the volume added the exact material (a Simpson integral in
the test: 0.009339, 0.020710 and 0.045949 mm3 for the bevelled feet with
holes, 0.042712, 0.095948 and 0.215770 for the rounded feet of solid
posts, 0.043206, 0.096851 and 0.217333 for the bevelled ones), within
1e-5.

Two faults at an end where the rounding's contact on the plate runs on
past the vertex onto the prolongation of the foot's arc on the plate
(OnSame, PerformIntersectionAtEnd, the end cut by the foot and the
post's side):

1. The contact's point went onto the arc as a point past its range,
   which prolongs the edge. Through a solid post both ends of one
   rounding prolong the same arc: it kept the prolongation at one end
   only, and the floor edges (the spine, cut at no vertex) stayed in the
   plate's face, whose wire crossed itself. Every OnSame end now goes
   through ProlongOnSameEdge (before only where the contact's edge was
   found at the vertex or faces lay between): the piece of the edge's
   curve from the vertex to the contact is a curve of its own on both
   faces of the edge, and the spine's edge is cut at the vertex, as
   PerformOneCorner does.
2. The foot's circle lies on the plate, which the rounding touches along
   its contact: it crosses the blend tangentially at the contact, on both
   sides of the post, each crossing as far past one end of the arc as the
   other is past its other end. Rounding noise lost the crossing at the
   contact at some ends of the bevelled feet, only the far one was found,
   and the arc was prolonged from the vertex round the post. After
   IntersUpdateOnSame has found the contact's point on the face at the
   end (a transversal crossing of the contact's curve with that face),
   the crossing's parameter is kept only where the edge's curve passes
   through that point; otherwise the point's own parameter on the curve
   is taken, on a periodic curve in the period nearest the vertex's
   (ChFi3d_ContactOnEdgeCurve).

In the OCCT lab (case 4526-slot-floor-rounding-bevelled-feet-and-solid-posts,
also patch 4489's variant with rounded feet and holes; 72 single
roundings): without the patch 43 were valid (rounded feet with holes
24 of 24, bevelled feet with holes 19 of 24, with 98.7, 0.84, 0.84,
-0.11 and -1.12 mm3 added at the others, both solid variants 0 of 12);
with it all 72, each within 1e-5 of the exact material except the
rounded feet at 0.2, within 3e-5 as patch 4489 left them.

Of the lab's shared set (304 cases, on the chain with patches 4479, 4469
and 4384 before this one; the same on the chain without them) only this
case differs, and 3638-offset-arc-join-volume (run-to-run noise),
4489-slot-rounding-ends-at-round-posts (the design's stored body: of the
four roundings patch 4489 does not mend, one changes from 0.00174 to
0.00196 mm3 against 0.0452, one not valid stays not valid; two others
change by 1e-5 at 0.2; no valid result became invalid) and
4548-slot-full-round-through-round-posts (the full round, mitcad#4548:
on the design's stored body four of its seven results now valid with the
exact material, 0.1113 per mouth and 0.2225 per post, all seven invalid
before; the synthetic and replayed bodies not valid either way). OCCT's
blend and chamfer groups are the same with and without the patch (670
alike, 37 failing both ways, 47 skipped).

## 4482

[4482-brepoffset-arc-join-face-vanishing-beside-a-tube-dropped.patch](../opencascade/4482-brepoffset-arc-join-face-vanishing-beside-a-tube-dropped.patch)

Test: geometry/tests/port/p4473-arc-join-face-vanishing-beside-a-tube-or-tangent-cap-crossed.cpp
(ctest geometry.port.4473), OCCT alone. Patch 4372's cylinder (radius 20,
25 tall, its top edge rounded 4, a notch 4.8 wide and 12.5 deep across the
rounded edge) with its back wall at 18.5, 17.6 and 17.0, the top removed,
Skin, tolerance 1e-6, no complete intersection: by -2 with the arc join one
valid solid of the body less the cavity (the plain body's cavity less the
notch grown by 2 with round edges and corners, built by booleans), by 2
with both joins one valid solid of the closed offset less the body less
the slab over the top, within 1e-6 relative. The same notch as a pocket
(z 12.5 to 20) in a plain cylinder by -2, closed and open, the cylinder of
radius 18 less the pocket grown by 2; by 2 open, the closed offset less
the body less what it holds above the top (a disc and a quarter torus),
within 1e-5 relative. 4166's notched block at 18.5 by -2: the body less
its cavity. Before (4473): the cylinder at 18.5 inside and outside, at
17.6 inside, the pocket at 18.5 and 17.6 inside and at 18.5 outside, and
the block failed with `BRepOffset_VanishingBesideTube`; now each is one
valid solid of the expected volume. How it works and what is left:
[the topic](offset-removed-face-met-tangentially-2462.md#4482-a-face-vanishing-beside-a-tube-dropped).

The before/after proof (`tools/occt-port-proof.py 4482`) is still to run.

In the OCCT lab on dev's chain (13.12.2026; the lab's reference build for
this chain lacked 4483, so the slot was run with dev's chain as the
"before" and its logs compared case by case): of the lab's shared set (304
cases) 4 differ:

- `4482-shallow-notch-vanishing-beside-tubes` (new): every row equals its
  expected volume, as in the topic's table (the pocket outside within
  2e-6 of the booleans' value).
- `4473-round-top-notch-arc-join`: the rows that failed named now give
  the same solids as the 4482 case (the cylinder at 18.5 inside 8153.148
  and outside 10404.19, at 17.6 inside 8199.571; the pocket at 18.5 inside
  8055.11 open and 21272.8 closed, outside 9558.129 and 43846.6, at 17.6
  inside 8108.477 and 21187.03; the block 13881.29). The rest unchanged.
- `4372-round-top-notch-open`: its cylinder Rounded at 17.6 and 18.5, the
  same solids (8199.571, 8153.148; its "expected" column is the Sharp
  value); at 17.9 still not done (its bottom vanishes at some stations and
  turns inside out at others: refused).
- `3638-offset-arc-join-volume`: the same edge lengths in another order,
  which varies from run to run.

`3384-neck-thinner-than-twice-the-wall`, `2383-cone-notch-on-ring-top`,
`4517-half-torus-holes-at-rims-arc-join` and the cases of 2433, 2463,
4166 and 4483 are unchanged. OCCT's offset group against the chain
without the patch: 685 the same, 128 failing both ways, 1193 skipped, none
fixed or broken, no changed result. That chain ended with 4479; again
on dev's chain ending with 4469 and 4384 (13.12.2026, the lab's reference
built for it): of 304 shared cases the same 4 differ, with the same
volumes.

Four earlier versions failed in the lab and were narrowed: dropping every
face vanishing beside a tube left 3384's neck at 0.24 and 2383's slivers
invalid (now only pairs of a tube's edge and an edge where the offsets
meet, the tube's other face kept); dropping 4372's bottom at 17.9, which
partly turns inside out, left an invalid solid (now refused, except
beside a cap 4483 crosses, where 4483's cylinder at 17.0 needs it);
4517's boss thinner than twice the offset (Rounded) came out as
three shells (now refused when a kept face gets no offset); and the
pocket at 18.5 outside, open, was valid without its dent (9574.426, the
cylinder's offset extended to the removed top had lost its edges to the
tubes; now kept in `ToContext`).

Not the cause of mitcad#4918 (a Rounded shell that built in 0.88.0 and
gave an invalid shape in 0.89.0, suspected of this patch): in the OCCT
lab (14.12.2026) the arc join's closed offset 77 inside of that body
(lab case `4918-boss-tangent-to-a-spline-side-ball-on-top`) is the same
one valid solid of the exact cavity on 0.88.0's and 0.89.0's chains, on
dev's chain, and with 4482, 4470, 4384, 4483, 4473, 4316, 4311 and 4424's
second round reverted; no face of it vanishes beside a tube. The cause
was MitCad's Shell turning the boss's seam away from a speck of an edge
(mitcad#4918 in `docs/architecture.md`); of the body with that seam
turned the offset's solid is a shell of two faces (the same case's
`seam-turned` line).

## 4548

Test: geometry/tests/port/p4548-slot-full-round-meets-at-a-point-inside-the-plate.cpp
(ctest geometry.port.4548).

The body of geometry.port.4489 (a plate over z = 0 with two round posts
under it at x = -15 and 15, radius 2.5, their feet rounded with 0.1, a
hole of 1.5 through each, a slot 1 wide across each post up to the
plate). The slot's floor edges (each wall with the plate, from the hole to
the post's outside, in two pieces where the post's side starts) rounded
with 0.5, the slot's half width: each mouth's two edges, each post's four
and all eight at once. Valid, one solid, the volume added the exact
material, 0.111272 mm3 per mouth (twice one wall's rounding, the Simpson
integral of geometry.port.4489's test), within 1e-5 per mouth.

The two walls' roundings of a mouth meet along the slot's middle line
(patch 4043's rim ride: each stripe has two SurfData on the plate) and
end, at the post's outside, at one point inside the plate where the foot
rounding prolonged cuts them. Four faults, each seen in the OCCT lab with
the ride's steps traced:

1. ApplyRides took the rider's SurfData ending on the hole's arc, where
   the other's contact ends too, for no part of the other's contact
   (partOfContact without the shared end contactsAlong allows when the
   ride is recorded): that piece did not ride, and the plate kept a strip
   of no width beside it.
2. At the end inside the plate the corner (PerformIntersectionAtEnd,
   OnSame) prolongs the plate's edge with the foot rounding to the point
   only by a point past the edge's range. With the blends meeting on the
   line the plate holds no curve of the fillet, and the rebuild kept it
   whole: its outline round the strip, the prolongations edges of the foot
   rounding alone, the shell not closed. The prolongation is now a curve
   of its own on both faces (prolongationsAsCurves), its parameter the
   point's own on the edge's circle, in the period nearest the edge's
   range (the stored one was, at the left post's inner mouth, that of the
   crossing in the other mouth, as far past the arc's other end, and the
   curve ran the long way round the post).
3. The stripes' edges on the plate, which no fillet curve on the plate now
   cuts off, are cut at their vertices once neither stripe has a side on
   the plate left (without this every set was still not valid).
4. Where the hole's seam comes down to the slot's middle (the left post's
   inner mouth, the right post's outer one), both contacts end at that
   vertex, which partOfContact and ApplyRides' ends check took for no
   shared end: no ride was recorded. The right post's inner mouth had no
   ride either: its contacts, walked on past the edges before the corners
   cut them, ran across the plate into the left post's inner mouth and
   ended at that vertex. A shared vertex is now a shared end, and the
   plate's edges at it (the hole arc's two pieces) are cut at their
   vertices, as the arc at a line's end is.

In the OCCT lab (case 4548-slot-full-round-through-round-posts, each set
rounded on a fresh copy of the body; the synthetic body, and the import's
replay and the stored body of the design `0974db2f` before its slot
rounding), with 4489 and without this patch: of the seven sets none was
valid on any of the three bodies (three failed on the synthetic body and
three on the replayed one). With it, all seven are valid on the synthetic
and the replayed body, 0.11127 per mouth, 0.22254 per post, 0.44509 for
all eight (the file's change 0.4451). The stored body (one floor edge
1.137 long per wall, each stripe one SurfData, patch 0270's ride) is valid
in six sets, three mouths exact; its right post's inner mouth adds 0.14934
(0.0381 too much) and all eight together are not valid: not mended here
(the import replays on the split body).

Of the lab's shared set (301 cases) only this case differs, and
3638-offset-arc-join-volume (its edges of equal lengths in another order
from run to run, as noted for 4489). The patch applies after 4489 (it
changes ChFi3d_Builder.cxx after it) and after 4479, which touches other
files.

## 4570

[4570-chfi3d-onsame-end-met-where-the-opposite-contact-crosses-the-prolonged-edge.patch](../opencascade/4570-chfi3d-onsame-end-met-where-the-opposite-contact-crosses-the-prolonged-edge.patch)

Test: none, because no body built from primitives has been found whose
rounding ends with the opposite contact already on the prolonged edge: the
frame's corner of port patch 4512's test, its outer edges rounded with 2
with the rod's tip 0.39 past the tubes, the cylinders' seams swept, the
cylinders periodic or trimmed as the stored bodies' are, rounds before the
patch too (mitcad#4570). The case is the design of mitcad#4512, whose
bodies are the owner's.

In the OCCT lab on dev's chain (14.12.2026), lab case
`4570-frame-corner-seams-and-rod-tip` on the import's stored body before
the design's Fillet1: each of the three edges between two tubes (radius
19.5) rounded alone with 2 failed before ("OneCorner : bouchon non ecrit"
at the rod's tip) and is built now (22 or 23 faces, 57.5 mm3 added, the tip consumed). Its
only new faults are its two contact edges, whose curves lie 1.06e-4 from
their tubes against a tolerance of 1e-4 (none left with that tolerance
widened to 1.2e-4, as MitCad's dressup widens such tolerances). The three
together (the design's Fillet1) still fail: past the consumed tip each
pair of roundings' contacts cross once on their common tube without a
common vertex, and `ChFi3d_StripeEdgeInter` refuses the stripes
(mitcad#4821). The same case's synthetic part (port patch 4512's test
corner) is unchanged. Of the lab's shared set (323 cases) 3 differ from
the chain without the patch: the new case, `4512-rounding-cut-past-its-last-section`
(the same tubes' edges, failed before, built now) and
`3638-offset-arc-join-volume` (the same edge lengths in another order, an
offset the patch does not reach). OCCT's own blend and chamfer groups
(754 cases) give the same results as without the patch (670 the same, 37
failing on both, 47 skipped).

## 4665

[4665-chfi3d-rounding-pieces-at-walls-crossing-at-a-small-angle-meet-where-they-cross.patch](../opencascade/4665-chfi3d-rounding-pieces-at-walls-crossing-at-a-small-angle-meet-where-they-cross.patch)

Test: geometry/tests/port/p4665-rim-rounding-where-the-walls-cross-at-two-degrees.cpp
(ctest geometry.port.4665).

A plate 7.3 thick whose outline is four slightly bulging sides (arcs of
radius 524.064) and four corner arcs of radius 8 that cross the sides at
2.1 degrees instead of touching them (each corner circle pokes 5.4
micrometres out of its side's circle), as the lid of mitcad#4475,
mitcad#4545 and mitcad#4607 has. Its top rim and its bottom rim, eight
edges each and one tangent chain (faces within 0.1 rad), rounded with 0.5
each on its own: one valid solid with 18 faces, every edge's 3D curve
within 1e-6 of its curve on each of its faces, every edge and vertex
within 1e-6. Without the patch each piece (a torus) ends at its own
section through the vertex, and the neighbouring pieces overlap by a
wedge 18.3 micrometres wide at the plate's face: the edge between them is
0.019 loose (its vertices 0.027), and its 3D curve lies 0.0183 off one
face's boundary.

In the OCCT lab (case 4607-rim-rounding-seams-crossing-at-two-degrees,
the top rim, and case 4665-rim-roundings-where-the-walls-cross-at-two-degrees,
the top and the bottom rim): before, the largest edge tolerance 0.0192,
the largest vertex tolerance 0.0274, a 3D curve 0.0183 off its face, the
area 7300.36606; with the patch the edges within 2.6e-7, the vertices
within 5.0e-7, the curves within 2.5e-7 of their faces, valid, the area
7300.32434: 0.04172 mm2 less, the eight overlapping wedges mitcad#4607
measured on the design (0.041692 mm2 for its top rim). All eight joints
are made, the closing one of the closed chain too (the walk's trace,
MITCAD_TRACE_FILLET_WALK: the pieces' contacts on the plate's face ended
9 micrometres past the crossing on each side).

Of the lab's shared set (315 cases) only these two cases differ, besides
3638-offset-arc-join-volume (its edges of equal lengths in another order
from run to run) and 4644-several-growths-checked-and-offset (which of
its offsets crash with which exception changes from run to run, also on
one build; no rounding in it). OCCT's own groups blend, chamfer and
offset (2760 cases) against the chain without the patch: none fixed,
none broken; one changed result, offset/shape_type_a/A1's volume, the
same body as 3638-offset-arc-join-volume, whose volume changes from run
to run. The patch applies after 4460, whose
ChFi3d_JointCurveRange and ChFi3d_JointPCurve it declares in
ChFi3d_Builder_0.hxx and whose joints' p-curves it gives their measured
tolerance.

## 4663

[4663-brepoffset-concave-crease-of-a-fraction-of-a-degree-closed-by-its-offsets.patch](../opencascade/4663-brepoffset-concave-crease-of-a-fraction-of-a-degree-closed-by-its-offsets.patch)

Test: geometry/tests/port/p4663-concave-crease-of-a-fraction-of-a-degree.cpp
(ctest geometry.port.4663), OCCT's offset (Skin, the intersection join,
tolerance 1e-6, no face removed, as MitCad's closed Shell builds its cavity)
of a cone frustum about Z, 6 across at its foot and 1 at the top, H tall,
with a boss 1 across and 0.5 tall on its whole top face (a concave crease
of atan(2.5 / H) between their sides): H = 1000 with walls of 0.06 (the
stress item S6733, test_flush_boss_wall_of_the_stress_item), 0.006
(test_flush_boss_thin_wall) and 0.2 (test_flush_boss_thick_wall), H = 200
(test_flush_boss_on_a_cone_200_tall) and H = 100, 1.43 degrees, done before
too (test_flush_boss_on_a_shorter_cone); each done, valid, the body's four
faces, the volume of the body offset inside (the cone's frustum from Z = w
up to where it meets the boss's cylinder of radius 0.5 - w, and that
cylinder) within 1e-5. The before/after proof
(`tools/occt-port-proof.py 4663`) is still to run.

The stress item S6733 whole (mitcad#4769): ctest
cli.shell_closed_cone_flush_threaded_boss
(tools/cli/tests/shell_closed_cone_flush_threaded_boss.json) builds the
cone and boss through the model, chamfers the boss's tip 0.25, models an
M1x0.25 thread on its side, adds the separate small cylinder body and
shells the main body closed 0.06 inside: the shell is ok without a
warning, the cylinder is left as it was, and the wall is the body less the
plain body's void (10607.59) within 0.2 percent.

In the OCCT lab (case 4663-cone-flush-boss-closed-shell, the walls 0.06,
0.006 and 0.2 on the cone 1000 tall and 0.06 on the cones 100 and 200
tall; the last added after the shared-set run below) the chain without the
patch gives no shape for the three walls on the cone 1000 tall nor for the
cone 200 tall; with it each is valid, its four faces 0.06, 0.006 and 0.2
from the body's, the crease's tolerance 1.6e-4, 1.6e-5 and 5.2e-4 mm. The
volumes agree with the formula to DRAW's six digits (10607.6 for 0.06), the
cone 200 tall too (2120.42, tolerance 7.9e-4). The cone 100 tall is the same with and without
it (tolerance 1.57e-3). Of the lab's shared set (316 cases) only this case
differs, and 3638-offset-arc-join-volume and
4644-several-growths-checked-and-offset: the first's edges in another order
with the same lengths, its precise volume and area unchanged (the
run-to-run variation noted under 2770 and 4548), the second raising in both
states (a case of another branch's work in progress). OCCT's offset group
against the chain without the patch: 684 same, 128 failing in both, nothing
fixed or broken; offset/shape_type_a/A1 changed within its tolerance
(0.0709586 to 0.0709518), the variation noted under 2770.
MitCad's Shell on the same body: geometry/tests/test_shell_closed_cone_flush_boss.cpp
(ctest geometry.shell_closed_cone_flush_boss), Shell Inside 0.06 Sharp with
no face removed: one valid solid with one void, the wall's volume and its
walls and void where they should be.

## 4585

[4585-chfi3d-two-roundings-meeting-on-one-resting-ball.patch](../opencascade/4585-chfi3d-two-roundings-meeting-on-one-resting-ball.patch)

Test: geometry/tests/port/p4585-two-roundings-meeting-on-one-resting-ball.cpp
(ctest geometry.port.4585), OCCT alone: a bar 60 x 10 x 10 with a round
notch of radius rn in its side, the notch's corner edges rounded with r, the
side's top edge and the notch's top arc chamfered by c (a plane and a cone
meeting at a mitre), then the chamfer's foot rounded with r (r 2, rn 2,
c 1.9 and r 1.5, rn 2.5, c 1.5), one notch corner and both, the edges given
each way round: valid and closed, the same change of volume both ways; at
each corner one face on the ball's sphere, as large as the side's piece
over the corner's cylinder when the side is rounded alone, the cylinder
ending at the ball's equator; a vertex at M, where the rolling's contact
with the plane reaches the mitre, and one at Qt, where the notch chain's
contact with the cone, run on past its section through the ball's centre,
leaves the rolling (both computed in the test from the bar's sizes); one
patch at the corner, its points (an 8 x 8 grid inside it and tenths along
its edges) within 2e-4 of the rolling, tangent to the sphere along their
edge (normals within 0.5 degrees), and an edge with the torus (mitcad#4932).
Without the patch the rounding throws (LProp_NotDefined): no result.

In the OCCT lab (case 4585-notch-corners-chamfer-foot-on-one-ball, r 2,
rn 2, c 1.9 and r 1.5, rn 2.5, c 1.5): without the patch the rounding
fails at one corner and at both; with it valid, 19 and 20 faces, -3.20 and
-5.49 mm3 (r 2), -1.85 and -3.13 mm3 (r 1.5). Also valid with it: r 1.5
with rn 2 and c 1.5 or 1.4, r 2 with rn 2.5 and c 1.9. At r 1.5 the first
version of the patch gave the corner up (GeomProjLib gave no p-curve on
the patch for one of its curves); the p-curve is interpolated from the
curve's projected points there now. The patch's normals against its
neighbours' at tenths along its edges (r 2; r 1.5 in brackets): the torus
within 0.05 (0.04) degrees, the sphere 8.5 (9.3) at the contact on the
plane down to 0.06 (0.04) at the torus, the cone 17 (20) at the mitre
down to 0.5 (0.7), the plane 28 to 63 (38 to 68); the reported design's
stored patch, measured the same way: the torus
within 0.013, the sphere 36 to 6, the cone 16 to 0.6, the plane 36 to 45
(it too lets go of the tangency towards the mitre, where the chamfer's
faces meet at an angle). On the replay's body before the reported item
(OCCT alone) each of the 13 patches lies within 0.057 mm of the stored
body's faces about the corner, those within 0.056 mm of the result's; the
volume about a corner 5.98466 against the stored 5.99543 mm3.

The shared set's 307 cases: 2 differ from the chain without the patch,
this patch's own case and 3638-offset-arc-join-volume (its edge order and
default-precision volume vary from run to run). OCCT's blend and chamfer
groups against the chain without the patch: 670 the same, 37 failing both
ways, 47 skipped; none fixed, broken or changed.

The corner as the rolling ball makes it (mitcad#4932). The paragraphs
above measured the first version, whose corner was a filling patch from
the ball's contacts up to the mitre's point nearest their middle. The
reported design's stored corner is not a filling: its patch lies on the
ball of r rolling on past the ball's centre on the plane and on the
notch's wall (every sampled point of its edges within 2e-5 of r from the
curve of the rolling's centres), up to where the contact with the plane reaches the
mitre (z 9.3395 at r 2, the first version's 8.9196); the notch chain's
torus runs on about 10.8 degrees past its section through the ball's
centre, to where it meets the rolling; that edge is a crease (5 degrees
by the wall to 38 at the cone), the edge with the sphere tangent. The
patch now builds that corner: the rolling's centres where the plane's and
the wall's offsets by r meet (GeomAPI_IntSS), from the ball's centre to
where the contact crosses the mitre; its surface a GeomFill_Pipe of r
between its two contacts; the torus's contact with the cone run on (its
stripe's interference and end point moved on) to Qt, where it leaves the
rolling; the torus's end from the wall's end to Qt and the patch's edge on
the cone found by bisection on the rolling's distance and on the cone's
side; where a step does not hold, the filling patch as before.

In the OCCT lab (case 4932-notch-corner-rolled-on-to-the-mitre, r 2, rn 2,
c 1.9 and r 1.5, rn 2.5, c 1.5): valid; the patch 1.1280 mm2 (r 2) and
0.7721 mm2 (r 1.5), its corner on the mitre at (32.9930 8.7605 9.3395) and
(33.3948 8.9451 9.5549), the torus's end at (32.4414 9.1481 8.6858) and
(32.8476 9.2714 8.9393), as computed from the bar's sizes. Case 4585:
valid, 19 and 20 faces, -3.19 and -5.47 mm3 (r 2), -1.85 and -3.12 mm3
(r 1.5). On the reported design's body before the item, the rounding
without the bar end's four edges (OCCT alone; with them the bar's end
vertex fails, as before the change, a corner of another kind): the nine
two-chain corners within 0.0003 mm of the stored body's faces both ways,
each patch 1.1280 mm2 against the stored 1.1280; the corner by x 152 that
failed with the filling patch builds. The shared set's 342 cases: 4 differ
from the chain without the patch, the cases 4585 and 4932 (built only
with it), 3638-offset-arc-join-volume and
4661-half-torus-holes-shell-bodies-offset-30-times (the latter twice
re-run on the patched chain with the reference's result: run-to-run).
OCCT's blend and chamfer groups against the chain without the patch: 670
the same, 37 failing both ways, 47 skipped; none fixed, broken or changed.
On the final patch (its two interpolated curves returned as base handles,
which GCC 13 does not convert implicitly on return): g++-13 -std=c++17
-fsyntax-only clean on the chain applied to OCCT 8.0.1 for the two changed
files and every file including a changed header (13 files, no warning);
the shared set's 350 cases: 3 differ, 4585, 4932 and the run-to-run
3638-offset-arc-join-volume; the groups as above.

## 4644

[4644-brepcheck-several-growths-checked-to-the-end-and-offset-inner-shells-against-the-outer-alone.patch](../opencascade/4644-brepcheck-several-growths-checked-to-the-end-and-offset-inner-shells-against-the-outer-alone.patch)

Test: geometry/tests/port/p4644-solid-check-of-several-growths.cpp
(ctest geometry.port.4644), OCCT alone: the check of a solid of four
closed shells, boxes 20 and 10 across round the origin (two growths) and
two boxes 1 across reversed (voids) inside both, in that order: invalid
with too many growths (BRepCheck_EnclosedRegion) as its one finding, with
no crash. Without the patch the check reads the third shell's classifier,
never made, through a null pointer (SIGSEGV).
MitCad's own: geometry/tests/test_shell_rounded_thin_half_torus_holes.cpp
(ctest geometry.shell_rounded_thin_half_torus_holes, the shells in
geometry.shell_rounded_thin_half_torus_holes_in_place and _turned): the geometry
kernel's arc-join offset (Skin, no complete intersection) of four
half-torus bodies (their solids) with holes narrower than the wall
patterned so close that their walls cross, each patterned hole made at
its place (the thin half torus 1000 / 1 of mitcad#4644 with and without its hole at the rim,
and the 60 / 16 and 3.6 / 1.2 ones of mitcad#4517), three times each,
with no crash or exception; and the thin one's Rounded closed shell 0.06
inside, the holes made at their places and turned copies: one valid
solid, its cavity within 0.0035 mm3 of 789.979553 (the kernel's
complete-intersection offset of the body; the six holes' walls take
0.0346 of the half torus's cavity; Shell's measures 789.979527 both
ways, about 2.5 minutes a shell). Without the patch the offsets crash or
raise NCollection_DataMap::Find, which of the two by the shells' order.
The before/after proof (`tools/occt-port-proof.py 4644`) is still to run.

In the OCCT lab (case 4644-several-growths-checked-and-offset, with the
two bodies Shell gave the kernel for mitcad#4517's items, dumped by
mitcad#4631, beside it), on the chain up to 4548: without the patch the
four-shell solid's check crashes, and the arc-join offset of each dumped
body crashed (SIGSEGV at address 0x30 in BRepClass3d_SClassifier::Perform,
from BRepCheck_Solid::Minimum in MakeSolid's check) or raised
NCollection_DataMap::Find (from BRepClass3d_SClassifier::Perform in
CorrectSolid), 30 of 30 runs. With the patch: the check invalid with too
many growths only; every offset one solid of 7 shells (the cavity's,
12123 mm3 for the 60 / 16 body, and the six holes' grown walls, -28.3116
mm3 each, crossing), invalid, the same every run; so too the solids of
the same layouts built in DRAW (S8823 with and without its rim hole,
mitcad#4517's two), the patterned holes made at their places or turned
round the pattern's point. The offset of a compound holding such a solid
(as bcut gives it) makes no solid and checks none: 7 shells, as before.
Of the shared set's 314 cases only this patch's own case differs from the
chain without it, and 3638-offset-arc-join-volume (its edge order varies
from run to run, as noted for 4489 and 4518).
OCCT's offset and boolean groups against the chain without the patch: 3988
the same, 131 failing both ways, 1979 skipped, none fixed or broken; one
changed result, offset/shape_type_a/A1 (the body of 3638, whose volume
varies from run to run). mitcad#4579's half-torus bodies with a boss
(case 4517-half-torus-holes-at-rims-arc-join, s1927 and s9641) are the
same with and without the patch: another cause.

## 4650

Test: geometry/tests/port/p4650-cross-rib-arms-full-rounds-parting-at-the-centre.cpp
(ctest geometry.port.4650).

A base 22 x 22, 2 high, with a cross rib up to z = 10 whose arms are 5
wide and end flush with the base's sides; the rib's concave corners at the
centre rounded with 2, the top edges of the arms' ends with 1. The rib's
wall edges along its outer surface rounded with 2.5, half the arm's width,
in four tangent chains (each from the floor up one arm's end, over its
rounding, along its top, round the centre corner's rounding and down the
next arm): each chain alone, the two chains of the +y arm, of the -y arm,
and all four. Valid, one solid, the material removed the sum of what the
chains remove alone (40.9332 mm3 each: the chains take material on either
side of the arms' middle planes and round different corners), within 1e-6
of it.

On each arm the two chains meet on one contact line along its middle (the
arm's end, rounding and top strip rounded away whole), and at the centre
the corner tori's contacts on the top touch the middle lines at one point
each and part tangentially, leaving a top face with four cusps. Each
chain alone built; two chains of one arm, or all four, failed. Faults, each
seen in the OCCT lab with the rides and corners traced:

1. On the top each stripe has three SurfData (arm, corner torus, next
   arm), two stripes' arm pieces on one line: none of the rides before
   takes a piece of each where both stripes go on past it on the face
   (part rides want one SurfData of the stripe ridden on, rim rides every
   SurfData of both on the line), and the check for crossing blends threw
   ("fillets have too big radiuses"). Such a pair now rides there
   (ChFi3d_PieceRides): the part ride's end may be the line's end on an arc
   of the face, and the two stripes' edges on the face under the two
   pieces are cut at their vertices (without this the top kept the strip's
   old outline as a face of its own, open wires).
2. At the arm's end (rounded smaller than the ball) each stripe is split
   there and its corner (PerformTightCorners) cuts the rounding along the
   same section, keeping the half on the other stripe's side: the rounding
   stayed as two halves with slivers of the end face and the top beside
   them. The second corner now takes the first's section, run the other
   way (ChFi3d_TightCornersMeeting); the rounding goes with its edges.
3. A stripe riding on two stripes (one arm each side of its chain) was in
   turnRidesAgainst's list twice and its lines were turned back (faces of
   bad orientation on two arms).
4. On the import's replay (each chain one stripe of 19 SurfData walking
   over the arm's end face, its 0.5 roundings, its 45 degree step, its
   slanted side, its 1 rounding and its top): the search for rides ends a
   pair's search at its first ride (the end face's rim ride) and looks at
   no stripe that rides already, so the arm's other faces got no ride.
   Each pair with a piece or a rim (or a ride) now rides on every face
   where its contacts are one line, one rider for the pair.
5. There, the contact on a 0.5 rounding is a circle and the rider runs
   against it: its ends the other way round made the rest of the circle a
   second edge of both blends. A whole ride against a periodic line keeps
   the line's ends once, as a part ride does (keepPartLineEnds).

In the OCCT lab (cases 4650-cross-rib-synthetic and
4650-cross-rib-arm-full-rounds, the latter on the import's replay of the
design `6dfd7329` before its Fillet6, written as BREP, the chains' edges
picked by the midpoints the import trace lists; each set on a fresh copy),
without this patch: the arm's two chains not valid on the replay (96 faces,
the volume wrong) and failed on the synthetic body, all four failed on
both. With it all valid: on the synthetic body 40.9332 per chain, 81.8663
for an arm, 163.7327 for all four; on the replay 84.1222 per chain,
168.2444 for an arm, 336.4887 for all four (104 faces), in 0.1 to 0.3 s.

Of the lab's shared set (315 cases) only these two cases differ, and three
whose runs vary from run to run: 3638-offset-arc-join-volume (as noted for
4489), 4591-curved-tangent-cap-arc-join (one run cut short; run again, the
same lines as without the patch) and 4644-several-growths-checked-and-offset
(an offset case with no fillet, its exceptions alternating between two
kinds). OCCT's blend and chamfer groups are the same with and without the
patch (670 alike, 37 failing both ways, 47 skipped).

### The pivoting ball's fan (mitcad#4867)

Test: `test_pivoting_ball_fans_over_small_roundings` in
geometry/tests/port/p4650-cross-rib-arms-full-rounds-parting-at-the-centre.cpp
(ctest geometry.port.4650).

An arm 22 long (x), 8 wide (y), from z = 2 to 12, its ends bevelled at 45
degrees (the profile in x, z: (0,2) (22,2) (22,8) (18,12) (4,12) (0,8)),
the end/bevel edges rounded with 0.5 and the bevel/top edges with 1; then
the tangent chain of its wall edges at y = 0 rounded with 2.5. Both
roundings are smaller than the ball: it pivots about the points where the
inner offsets of the faces beside each meet (P1 = (2.5, 2.5, 10.5 - 2.5
sqrt 2), P2 = (1.5 + 2.5 sqrt 2, 2.5, 9.5) and their mirror images), its
contact on the wall staying at W = P - 2.5 y while its contact on the
profile runs over the rounding's arc at y = 2.5. OCCT's walk there folds
back on the wall; PerformSetOfKGen cuts the piece's contact on the wall
back to W, where the traces of the pieces beside it cross, and makes the
piece again from what lies around it. Valid, one solid; four transition
faces, each on its fan of quarter ellipses P + cos(t) (W - P) + sin(t)
(A - P), A on the arc, within 1e-5 (each point's ellipse traced back to the
arc); the cylinders' areas their closed forms within 2e-5 of them (each
ends on the planes through P, W and the arcs' ends): the ends' 21.566481,
the bevels' 17.705719, the top's 49.951409. (With square corners, a block's
top front edge rounded 1 and its wall chain 2.5, nothing is walked: the
chain's analytic pieces already give the same fan, with and without this
patch; lab case 4867-pivot-fan.)

Found on the design `6dfd7329`'s Fillet6 (#17), whose four chains round
each arm of a cross rib whole over the arm's end, two roundings of 0.5 and
one of 1, all smaller than the ball of 2.5. The replay's body after the
rounding lay up to 0.037 mm off the file's (the designs test's
`surface deviation:`). Measured in the OCCT lab against the body stored in
the file (case 4650-cross-rib-arm-full-rounds's body, all four chains; the
stored body's faces about the arms are #17's, the later items change the
centre and the base): the stored transition faces lie on the fan, 0.00065
at the 0.5 roundings and 0.0055 at the 1 rounding (the stored spline's own
departure from it), and their neighbours, cylinders, end on its planar
sections. The replay's transition was OCCT's GeomFill_ConstrainedFilling
between the cylinders' sections cut along straight lines of their
parameters (axial position linear in the angle where the file's is the
sine of it): it sagged 0.13 into the material at the 1 rounding's middle
(the deviation's place, mirrored), the stored faces lay up to 0.043 off it,
and the cylinders were 2 percent short (34.1654 and 13.5099 mm2 per half in
the file, 33.4901 and 12.8346 in the replay).

The fix (ChFi3d_PivotFan): where the piece is cut back to one point on one
side and both pieces beside it are cylinders of the ball's radius about
axes through P (W on both), its contact on the other face starts and ends
on them tangent to their axes, and that face's normal along the contact is
square to W - P, the piece is the fan, exact: a B-spline rational across,
each pole of the contact's curve giving a row of three poles (W, W + A_i -
P, A_i; weights 1, sqrt(2)/2, 1). It is tangent to both cylinders along
the sections and to the face along the contact. The piece before it and the
fan itself get their sections as SurfData::LastSection (the planar ellipse
on each cylinder), so that the pieces beside it get those curves' own
p-curves instead of straight lines of their parameters. Where any of this
does not hold the filling is made as before (the trace with
MITCAD_TRACE_FILLET_WALK says which and why). ChFi3d_JointPCurve gives a
curve on the iso line through both its ends that line: projected onto the
fan, a section's p-curve wandered in the parameter along the section where
the fan closes in W (every parameter one point there) and trimmed the face
short of its domain, so that the walls of a mirrored pair were rounded
differently (case 4702-arm-bevelled-ends-vertex-blend: 47.5207 and 47.5223,
a fan's face 0.995373 against its surface's 0.996236; now 47.5207 both).

In the OCCT lab: case 4867-bevelled-arm-pivot-fans, the arm above: valid,
21 faces, removed 47.52, four fans 2.5e-6 off, the cylinders 21.5665
twice, 17.7057 twice and 49.9514; on the chain without patch 4650 (OCCT's
filling): removed 47.57, the transitions up to 0.0394 off the fans, the
cylinders 21.1220, 16.9279 and 49.2847, each ended short.
Case 4650-cross-rib-arm-full-rounds: valid, 83.9527 per chain, 167.9054
for an arm, 335.8108 for all four, 104 faces (84.1222, 168.2444 and
336.4887 with the filling); merged as the import merges after a rounding
(OCCT's merge, 1e-6) 86 faces, each arm's faces the file's (68.3308,
27.0198, 16.9853, 6.7574 and 103.179 against the file's 103.180; the
transitions in halves of 3.6355 and 0.9962, as the file's of 3.6431 and
0.9960). Case 4650-cross-rib-synthetic unchanged (its arms' ends have no
rounding the ball passes over); case 4702-arm-bevelled-ends-vertex-blend
(an arm 5 wide with bevelled ends on a base, each wall and both): 47.5207,
47.5207 and 95.0414 (47.5659, 47.5659 and 95.1319 with the filling).
Of the lab's shared set (333 cases) these differ from the chain without
patch 4650, besides the two 4650 cases: 4702-arm-bevelled-ends-vertex-blend
and 4867-bevelled-arm-pivot-fans (above), and 3638-offset-arc-join-volume
and 4644-several-growths-checked-and-offset, whose runs vary from run to
run (as noted above). OCCT's blend and chamfer groups are the same with
and without the patch (670 alike, 37 failing both ways, 47 skipped).

## 4657

[4657-brepoffset-arc-join-tubes-crossing-the-strips-of-a-curved-or-spline-cap.patch](../opencascade/4657-brepoffset-arc-join-tubes-crossing-the-strips-of-a-curved-or-spline-cap.patch)

Test: geometry/tests/port/p4657-thick-solid-curved-and-spline-caps-crossed-arc-join.cpp
(ctest geometry.port.4657), OCCT alone, each body shelled inside with its
top removed, Skin, tolerance 1e-6, the arc join, no complete intersection,
every volume by Gauss-Kronrod integration (`VolumePropertiesGK`, 1e-9; the
adaptive integration gave the normal spline extrusion's wall as 8545.37
and its expected volume as 8394.80 instead of 8990.861 each, and failed the
test in a bundle check):

- `test_sphere_top_notch_arc_join`: mitcad#4591's sphere-cap top (a
  cylinder of radius 20 whose side meets the top at z 25, the top a sphere
  of radius 100, its edge rounded 4) with patch 4372's notch (4.8 wide from
  z 12.5, its back wall at y 17.0 and 17.6), by -2. Expected: done, valid,
  one solid of the body less the exact cavity (revolved, as in
  `geometry.port.4483`) less the notch grown by 2 with round edges and
  corners, within 1e-6 relative: 8311.439 and 8270.302 mm3 (the wall gives
  8311.440 and 8270.303). Before: not done.
- `test_spline_extrusions_notch_arc_join`: patch 4372's extrusions of a
  closed spline, Rounded: normal (25 tall, rounded 3.2, a notch 3.8 wide,
  by -1.6), thin (1 tall, 1000 long, rounded 0.4, by -0.2) and huge (1000
  tall, 2400 long, rounded 130, by -64). Expected: done, valid, one solid
  of the body less the cavity of the body without the notch (its own thick
  solid, Rounded) less the notch grown by the wall with round edges and
  corners, within 1e-6 relative: 8990.861, 32319.90 and 576533885.6 mm3
  (the huge wall 576533882.9, 4.7e-9 off). Before: not done (the normal
  and the thin one `SelectShells` removed the shell, the huge one's glued
  solid had fewer faces than the body). The huge body's own thick solid
  without the notch is not valid (a seam's curves on the surface lie apart
  by more than its tolerance, with either join, before this patch too);
  the test takes only its volume, which both joins give alike
  (follow-up: mitcad#4764).

How it works: [the topic](offset-removed-face-met-tangentially-2462.md#4657-curved-and-spline-tops-crossed-in-the-arc-join).
The before/after proof (`tools/occt-port-proof.py 4657`) is still to run.

In the OCCT lab on dev's chain with patch 4591's extension of 4483
(13.12.2026), the case `4591-curved-tangent-cap-arc-join` (and the new
`4657-curved-and-spline-caps-arc-join`, which prints the expected volumes
also for the huge body: 8311.4402 / 8311.4390, 8270.3029 / 8270.3019,
8990.86147 / 8990.86146, 32319.8997 / 32319.8998, 576533882.9 /
576533885.6) give the volumes above; the rest of the 4591 case is
unchanged. Of the lab's shared set (318 cases) three differ: the 4591
case (the five bodies, from not done to valid), `3638-offset-arc-join-volume`
(its edges of equal lengths in another order and its volume at
round-off, from run to run) and `4644-several-growths-checked-and-offset`,
a case of a patch not in this chain, which raises before and after (a
segmentation fault before, `Standard_NoSuchObject` now: its header names
both as the unpatched failure, which of the two depending on the shells'
order). OCCT's offset, feat and evolved groups (BRepAlgo_Loop also builds
the loops of LocOpe_Generator and BRepFill_Evolved) against the chain
without the patch: 981 the same, 130 failing both ways, 1224 skipped,
none fixed or broken, `offset/compshape/A3` the one random case.

## 4679

[4679-chfi3d-walked-pieces-of-an-open-rounding-about-an-axis-are-tori.patch](../opencascade/4679-chfi3d-walked-pieces-of-an-open-rounding-about-an-axis-are-tori.patch)

Test: geometry/tests/port/p4679-open-rim-rounding-on-a-coaxial-torus-is-a-torus.cpp
(ctest geometry.port.4679), OCCT's fillet alone: a slab (z from -4 to
-0.5) inside the tube of a torus about z (radii 15 and 11), its half
y >= 0, so that the top's outer and inner rims are half circles ending on
the plane y = 0. Each rim rounded with 1 alone: one valid solid with one
face more, one torus of minor radius 1 about z at z = -1.5 with the major
radius 15 + sqrt(97.75) (outer) or 15 - sqrt(97.75) (inner) within 1e-7,
no B-spline face, and the volume taken the meridian region between the
rim, the two contacts and the ball's arc turned half round z (Pappus)
within 1e-5 relative. Then the half slab with its two end sections
extruded 10 along -y: the outer rim goes on in straight edges tangent to
it, and the chain line, arc, line rounded with 1 has three faces more (two
analytic cylinders and the torus), no B-spline face, and takes that region
turned half round z and extruded twice 10 within 1e-5. Without the patch
each rim's rounding is a B-spline surface (the walk's approximation): the
torus checks fail.

In the OCCT lab: case 4679-open-rim-rounding-on-a-coaxial-torus (the same
bodies): with the patch the tori of radii 24.886859967 and 5.113140033,
valid, the takes 22.536908, 3.746699 and 28.114463 (exact 22.536910,
3.746700 and 28.114466); without it B-spline surfaces. The same ring as case 2970's (a torus of 30 by 8 cut at z = 0),
cut to its half y >= 0 and its outer rim rounded with 0.8 (exact take
19.296287670): walked 19.296251840, with a torus fitted to the walked
contacts 19.296191055, with the exact ball 19.296285846.

The stored design `5ef2dbd5` (its plate's rim rounded with 1 along a
tangent chain of nine edges, on the file's state before it, with the
finer walk MitCad retries a failed rounding with): the walk makes seven
pieces; the four between a cone and a torus about one axis (the two long
rims, R 24.771286 about one axis, and the two 16.3 mm rims, R 300.228714
about the other) are now tori (the file stores 24.7712858); the other
three stay walked. The result matches the file's state after it face for
face (area within 2 %, centre within 0.05 mm), as before the patch.
Before the end-piece frame fix, the piece at the chain's first end (its
contact on the torus run on 12 mm past the other's start) had its two
contacts a turn apart on the torus, and the faces at that end came out
with areas of 1e5 mm2 and more. The design's rounding with 0.86 after it
(the base case fin-end-strips, the file's state before it) has three
walked pieces between two coaxial cones; before the exact-ball rule they
became tori and the rounding failed (one piece's end 5.5e-3 from its
common point) or was not valid (a neighbouring face's edge built far away
on the whole torus); with it no ball lies near the walked one (0.65 away),
they stay walked, and the case is as before (valid, 152 faces).

Of the lab's shared set (317 cases, on dev's chain) 6 differ, all valid as
before: five whose open rims on a plane and a torus about its normal, beside
a notch, are now tori (2970: the rim takes 0.0052 less, 1.3e-4 of it, and
all edges 0.0049 more; 3304's and 3484's notch-away variants 3e-6 to 6e-5
relative; 3757 and 3816 within 1e-5), their seam variants (pieces sharing
a surface across the seam) unchanged; and 4644-several-growths-checked-and-
offset, whose offsets raise OSD_SIGSEGV or Standard_NoSuchObject from run
to run (no fillet in it). A first version without the shared-surface rule
made 3304's two over-seam rims and 3304's torus beside the seam not valid
(each of two pieces made one face across the seam got its own torus).
OCCT's blend and chamfer groups against the chain without the patch: 670
the same, 37 failing both ways, 47 skipped; none fixed, broken or changed.

The first version also made tori of pieces between a plane, a cylinder
and a cone without a torus. A bundle check showed that
geometry.suite.fillet_pierced (a post's foot rounded over two caps poking
through the blend, port patch 0933) then took 0.07 % less of the caps'
area than the analytic rounding. The patch now takes only pieces with a
torus face, and that case does not reach it. The shared set, run again on
that version (320 cases): the same five rim cases differ as above, 4644
again, its own case, and 3638-offset-arc-join-volume, whose offset (no
rounding in it) lists two edges in the other order; fin-end-strips is as
before.

geometry.port.1210 failed with both versions. Its lip's wall above the
lower rounding (radius 5) is only 2.17 high, so a ball of 2.5 on the rim
touches the lower rounding's torus: the rim's pieces lie between the top's
plane and a coaxial torus and became tori. The fillet then built them, but
its history (Generated(), myEVIMap) still named the walked surfaces, which
the tori replace in the data structure: the rim's edges generated no face,
and the rounding over slot mouths (port patch 1210, which finds the blends
it prolongs across the slabs through Generated()) failed with no blend
beside the first mouth. The history now moves to the torus. The test's
DRAW copy, the lab case 4679-rim-over-slot-mouths-on-a-rounded-lip: valid,
141 faces, as without the patch. The port test also checks that each rounded
edge generates the torus face. The shared set with the history fix (321
cases): the same 8 differ as in the run before it, and the lip case gives
the same values as on the chain without the patch.

The import of `5ef2dbd5` with the patch (mitcad#4823, the import lab on
dev): 92 parametric, 0 partial, 0 fallback. The rounding with 0.86 after
the rim's (its timeline item 90) now also rounds the chain of seven short
edges on the replay's own body, against the rim's torus pieces: 152 faces
as the file's state after it (149 before the patch, the short edges left
out), and the plate 229 faces as the file's, as in the bundle checks'
runs of 14.12.2026. The design's row
(`tools/cli/f3d-designs/5ef2dbd5.txt`) allows a face difference of 1 in
all, another component's body's (51 faces against 50), so the plate's
229 faces are checked exactly.

## 4702

Test: geometry/tests/port/p4702-chain-past-a-wall-corner-of-any-angle-vertex-blend.cpp
(ctest geometry.port.4702).

A base 22 x 17, 2 high, with an arm on it, 5 wide and 10 high, ending
flush with the base's sides; each end bevelled at 45 degrees from 6 above
the base to the top, the edges between end and bevel rounded with 0.5,
those between bevel and top with 1. The arm's wall edges along its outline
rounded with 2.5 (half its width) in two tangent chains, one per wall:
each chain alone and both (a full round of the arm). Valid, one solid,
what both remove the sum of what each removes alone, and every rational
face of the result the vertex blend of the corner it closes (each point P
seen from the corner's ball C as C + sin t R m + cos t (X - C), m towards
the wall, puts X on the corner rounding's section in the arm's middle
plane within 1e-6): 4 per chain, 8 for both. Before, no corner was
rational: neither wall at these corners is square to the other's line,
so port patch 0970's corner did not take them; the chain was walked over
the rounding, its contact folding back, and the folded piece filled
between its neighbours (port patch 2228).

The reported design `6dfd7329` (link 27 of the fillet-chamfer chain; its
Fillet6 rounds a cross rib's arms whole, two chains per arm, over corners
of 45 and 80 degrees rounded with 0.5 and 1): the file's corner faces,
read from its state after the item (the import's dressup dump), lie within
0.0014 mm (45 degrees) and 0.006 mm (80 degrees) of the family of ellipses
C + cos v (Q - C) + sin v (D - C) (Q on the rounding's section in the
arm's middle plane, D C's contact on the wall), the rest the file's cubic
approximation; the import's replay with the filled corners lay up to
0.041 mm off them.

Split at those corners, the middle runs of an arm's two chains (step,
concave rounding, leaning side) are a pair of their own whose SurfData run
against each other on strips only, which neither the search for rides
before port patch 4650 nor 4650's took: the patch takes such a pair where
both stripes end at both ends at such splits. Without that, an arm's two
chains and all four were not valid (the step and the side left whole).

In the OCCT lab (cases 4650-cross-rib-arm-full-rounds, on the import's
replay of the design's body before its Fillet6, and
4702-arm-bevelled-ends-vertex-blend, the synthetic arm): on the replay one
chain, an arm's two chains and all four valid, removing 83.9527, 167.9054
and 335.8108 mm3 (the file's state 335.7917; with the filled corners
84.1222, 168.2444 and 336.4887), each of the 16 corners within 0.0056 mm
(80 degrees) and 0.0007 mm (45 degrees) of the file's corner faces both
ways; on the synthetic arm each chain 47.5207, both 95.0414 (with the
filled corners 47.5659 and 95.1319), the 8 corners exact. The import lab:
the design's 20 items all parametric, Fillet6 taken at once in 0.37 s
(its new faces and the file's on each other within 0.01 mm), the replay's
final body the file's (100 faces, volume 4e-6 off); before, 116 faces,
1.1e-4 off, and a minute spent on other definitions. Of the lab's shared
set (320 cases) only those two cases differ, and 3638, 4644 (runs that
vary, as noted for 4650) and 3972 (its run without the patch cut short).
OCCT's blend and chamfer groups are the same with and without the patch
(670 alike, 37 failing both ways, 47 skipped). The patch applies last in
the chain: after 4657, 4679, 4764, 4807 and 4726, which touch other
files, and after 4570, 4821 and 4024, which change ChFi3d_Builder_C1.cxx
or ChFi3d_Builder.cxx away from its hunks (they apply with no fuzz); the
lab runs above were on the chain before 4665, 4585, 4657, 4679, 4764,
4807, 4570, 4726, 4821 and 4024.

## 4764

[4764-brepoffset-thick-solid-huge-spline-extrusion-seam-curves-apart.patch](../opencascade/4764-brepoffset-thick-solid-huge-spline-extrusion-seam-curves-apart.patch)

Test: geometry/tests/port/p4764-thrusections-wall-seam-of-a-closed-edge.cpp
(ctest geometry.port.4764), OCCT alone: patch 4372's extrusions of a closed
spline through eight points, their top edge rounded, shelled inside with
the top removed (Skin, tolerance 1e-6, no complete intersection), no
notch, Sharp and Rounded: the huge one (1000 tall, about 2400 long,
rounded 130, walls 64; test_huge_spline_plain_wall) and the ones 25 tall
(rounded 3.2, walls 1.6) and 1 tall (rounded 0.4, walls 0.2;
test_smaller_spline_plain_walls): each one valid solid of seven faces
whose volume is the body's less its cavity in closed form (1e-7
relative). The cavity's section at each height is the outline offset
inside by s, of area A0 - L s + pi s^2 (A0 the outline's area, L its
length; the outline convex, its curvature radius above s), with s the
wall up to the rounding's start, along the rounding's offset above it,
and the rounding's radius in patch 2462's strip under the top. Without
the patch the huge one is done, of the right volume, and invalid. The
before/after proof (`tools/occt-port-proof.py 4764`) is still to run.

In the OCCT lab, the huge body's thick solid, both joins, on the chain
without the patch: 572455697.7 mm3, seven faces, not valid
(BRepCheck_UnorientableShape on the solid,
BRepCheck_InvalidCurveOnClosedSurface and
BRepCheck_InvalidSameParameterFlag on one edge). That edge is the seam of
the strip under the top, a rational B-spline surface of 1367 x 2 poles
from z 936 up to 1000 that MakeMissingWalls makes by thrusections between
the rounding's top edge and its offset. The seam's curves on it are the
lines at both ends of its u range (0 and 6418.64), its 3D curve the iso
at the first, its tolerance 1e-7, flagged same-parameter; its computed
tolerance (`computetolerance`) is 1.015e-6, the rounding's top edge (the
surface's first section) being closed only within its tolerance (1e-5).
With the patch (case 4764-huge-spline-plain-wall-seam): both joins valid,
572455697.7 mm3 against 572455697.7 in closed form, seven faces, the
seam's tolerance 1.02e-6; the bodies 25 and 1 tall valid as before, their
seams 1e-7, 8925.402284 (Rounded) and 8925.40233 (Sharp) against
8925.402278, and 32319.85604 against 32319.85604. Of the shared set's 322
cases two differ from the chain without the patch, neither of them this
patch's: 3638-offset-arc-join-volume (its edge order and default-precision
volume vary from run to run) and
4661-half-torus-holes-shell-bodies-offset-30-times (29 of 30 runs invalid
against 30 of 30, the run-to-run variation the case counts). This patch's
case printed nothing in that run (a Tcl error it now catches); its result
above was taken on the slot afterwards. OCCT's offset group against the
chain without the patch: 684 the same, 128 failing both ways, 1193
skipped, none fixed, broken or changed; offset/compshape/A3 wrong with
the patch and right without it in that run, the flip from run to run noted
under 2463. Those runs were on the chain before patch 4657; on the chain
with it (4650, 4657 and 4679 before this patch) this case gives the same
lines, and case 4657-curved-and-spline-caps-arc-join gives the five bodies
of 4657's table unchanged (valid; 8311.44024, 8270.302914, 8990.861467,
32319.89974 and 576533882.9 mm3, 25, 23 and 25 faces).

## 4807

[4807-brepoffset-closed-offset-of-a-half-torus-notched-half-a-turn-from-its-seam.patch](../opencascade/4807-brepoffset-closed-offset-of-a-half-torus-notched-half-a-turn-from-its-seam.patch)

Test: geometry/tests/port/p4807-ring-round-a-notch-narrower-than-its-reach.cpp
(ctest geometry.port.4807), OCCT's offset (Skin, the intersection join,
tolerance 1e-6, no face removed, as MitCad's closed Shell builds its cavity)
0.96 inside of a torus about Z (centre circle 60 across, tube 16) cut flat
at Z = -3.2, with a notch through the cut (a cylinder of radius 0.95, its
axis at X = -37.988, Y = -0.9499) and its faces on one surface unified, the
notch's cylinder starting its period toward the torus's axis and away from
it (test_notch_cylinder_starting_its_period_toward_the_axis): both done,
valid, the same volume within 1e-6 (20508.97). Without the patch the first
was not done (BRepOffset_CannotExtentEdge). The before/after proof
(`tools/occt-port-proof.py 4807`) is still to run.

How it was found (the OCCT lab, with a trace in BRepOffset_Inter2d): on the
body MitCad's Offset Face leaves (the upper half of the torus, the flat face
moved 3.2 down, the torus's lower band split at the +X meridian into two
faces), ConnexIntByInt stopped on the band's face beside the notch, at the
notch's corner on the rim, (-38, 0, 0): the image of the notch's edge on the
band was three pieces of the section of the notch's offset wall with the
torus's offset, split at (-36.078, -0.950, +-3.531) where the cylinder
starts its period and closing on themselves, and GetEdgesOrientedInFace
found no end to start from on the band's offset, closed in neither
direction (port patch 3384's refusal). Port patch 4470's run kept all three
pieces: each lies within 2.9 (the nearest piece's 0.96 plus twice the
offset) of that edge. The same body built in DRAW with the notch's cylinder
starting its period away from the torus was offset (the section one closed
piece); with it facing the torus it failed, and with the patch both give
20508.9708. MitCad's stored body of the stress item S3418 with the notch at
-X (5 faces) gives one closed shell of the same volume with the patch.

In the OCCT lab (case
4807-closed-offset-half-torus-notch-cylinder-period-toward-axis, the two
directions) the chain without the patch did not offset "toward"; with it
both give 20508.9708. Of the lab's shared set (325 cases) only this case
differs, and 3638-offset-arc-join-volume, its edges in another order with
the same lengths (the run-to-run variation noted under 2770 and 4548).
OCCT's offset group against the chain without the patch: 685 same, 128
failing in both, nothing fixed or broken.
MitCad's Shell on the same body: geometry/tests/test_shell_half_torus_notch_at_seam.cpp
(ctest geometry.shell_half_torus_notch_at_seam, test_notch_half_a_turn_from_the_seam),
Offset Face 3.2 then Shell Inside 0.96 Sharp with no face removed: one
valid solid with the outside and the inside of the wall, the wall's volume
that of the same body with the seam at +Y and the notch's cylinder starting
its period away from the torus.

A body that keeps the notch's wall as two faces split along the cylinder's
seam line (the DRAW boolean's result before the faces on one surface are
unified) is not offset with the patch either (no shell closes up): another case,
which MitCad's body of this item does not take (its notch's wall is one
face).

## 4726

[4726-brepmesh-long-thin-faces-delaunay-search.patch](../opencascade/4726-brepmesh-long-thin-faces-delaunay-search.patch)

Test: geometry/tests/port/p4726-long-thin-faces-delaunay-search.cpp
(ctest geometry.port.4726) checks what the patch must not change, as its
only effect is speed: the classifier's answers on a star of 3,000 points
and a long strip of 6,000 against the whole polygon, the circles found for
points among small and huge circles against all of them tested one by
one, and a helical strip of 160 turns meshed whole. It passes without the
patch too. The time is bounded on the reported design by
app.view_thread_reported (its read and display meshing within 20 s); the
measurements are in [meshing.md](meshing.md#4726-long-thin-faces).

## 4821

[4821-chfi3d-three-roundings-crossing-once-past-a-consumed-tip.patch](../opencascade/4821-chfi3d-three-roundings-crossing-once-past-a-consumed-tip.patch)

Test: geometry/tests/port/p4821-frame-corner-three-roundings-meeting-past-the-tip.cpp
(ctest geometry.port.4821), OCCT alone (mitcad#4821): port patch 4512's
frame corner built from primitives (three tubes of 19.5, bores of 17.5, on
axes at 60 degrees through one point, a ball of each radius at the point,
the outside cut flat 5.83 and the bores 3.83 behind the point, a rod of 2.5
along the axis of symmetry to 0.39 past the tubes' tip), the tubes' seams
opposite the line of each tube that faces the axis. The edges between two
tubes (three chains; six edges as DRAW builds the body, nine in the test's
build) rounded with 2 together: each rounding
walks on past the rod's tip until both its contacts reach the third tube's
edges, where each pair's contacts on their common tube cross once. Valid,
one solid, two faces more than the body (the tip's face gone, three blend
faces), 170.0 to 171.6 mm3 added (170.8 in the OCCT lab; 57.4 for each
chain alone). Without the patch the three fail: the check of crossing
blends refuses them (ChFi3d_StripeEdgeInter, failure kind Intersecting).

In the OCCT lab on dev's chain with port patch 4570 (14.12.2026), lab case
`4821-three-roundings-meeting-past-a-consumed-tip`: the synthetic corner
with the seams turned by pi (6 edges) and by 1.5 rad (9 edges, the chains
split at the seams) from the facing line, each valid, 15 and 18 faces,
170.8 mm3 added (also with 0.7 rad); before, failed. On the import's stored
body before the design's Fillet1 (4512-tubes-corner-state.bin), its three
edges rounded together: built, no faults beyond the body's own (the contact
edges' tolerance widened to 1.2e-4 as in case 4570), 26 faces, 170.8 mm3
added; the three tube faces' areas within 0.02 mm2 of those in the file's
result after the item. The file's own blends are curvature continuous
(their cross-section's radius 4.2 at the sides, 1.0 in the middle): the
file adds 104.6 mm3, and the import reads the item as a tangent rounding
(mitcad#4821's follow-up). With the tubes' seams 0.0257 rad before the
facing line the walks are split at the crossings and the pairs are taken
for blends overlapping on the face between their edges (failure kind
Overlap), as before (a follow-up). Of the lab's shared set (326 cases) 2
differ from the chain without the patch: the new case and
`3638-offset-arc-join-volume` (the same edge lengths in another order, an
offset the patch does not reach, as in port patch 4570's run). OCCT's own
blend and chamfer groups (754 cases) give the same results as without the
patch (670 the same, 37 failing on both, 47 skipped).

The search of three stripes asked the curves' extrema
(GeomAPI_ExtremaCurveCurve) of a pair of end contacts on a common face once
for every third stripe, in every rounding that was built: on a face whose
rim has many stripes (a wrapped letter's cap) each pair of them shares the
face, and the roundings of cli.fillet_wrapped_text_reported took twice as
long (its bundle checks 397 to 588 s with the patch, 208 and 233 s without
it). Since mitcad#4916 a pair whose contact pieces' boxes (their B-splines'
poles) lie farther apart than the crossing's tolerance is not asked, and
each pair is asked once while nothing is changed. In the OCCT lab (lab case
`4916-wrapped-w-roundings-in-time`, case 3885's wrapped w, its cap rim of 40
edges rounded with 0.25 and 0.3 alone and on the rod at two places): each
rounding 26 to 30 s with the patch before, 0.4 to 0.7 s without it, 0.4 to
0.8 s now (the eight 178, 5.9 and 6.1 s), every result the same. Of the
lab's shared set (335 cases) the same four differ from the chain without
the patch as before: this patch's case, 4863's (three roundings crossing in
the piece before the end piece, built by this patch) and the two offset
cases that vary from run to run (3638 and 4661, as noted under 4764).
Patch 4863, which tries the three pieces at either end of each stripe,
asks its pairs through the same remembered answers (its diff refreshed for
this, its search otherwise unchanged; the whole chain applies in order on
OCCT 8.0.1 and the two changed files compile with GCC 13 without warnings).

## 4024

[4024-chfi3d-walk-past-an-end-where-a-contact-lost-its-face-goes-on-twice-the-radius.patch](../opencascade/4024-chfi3d-walk-past-an-end-where-a-contact-lost-its-face-goes-on-twice-the-radius.patch)

Test: none, because no body built from primitives has been found whose
walk runs on past the end vertex: a solid arm (a cylinder of radius 13)
fused with a web 1.5 thick tangent to it, its hypotenuse plane through a
point of the arm's end circle, splits the end circle at the cylinder's
seam, and its rounding with 0.5 walks back from the tip instead (an
invalid body before the patch and after it). The case is a stored design's
tube with an arm and a web (mitcad#4024), whose bodies are the owner's.

In the OCCT lab on dev's chain (14.12.2026), lab case
`4024-end-circle-walk-past-the-needle-tip` on the import's dumped body
before the design's Fillet2 (within 1.1e-5 of the file's stored state):
the arm's end circle rounded alone with 0.5. Before, the last piece (from
where the contact on the cylinder crosses the web's hypotenuse edge, 0.5
short of the vertex at the needle) walked 1664 points half a turn round
the cylinder's unbounded copy, over the analytic piece made before, to the
copy's seam; SearchFace raised NCollection_IndexedDataMap::FindFromKey on
that edge, which the solid does not hold, and the fillet failed with the
contour faulty and no vertex named (e8_tip_vertex 0, e8_faulty_contours
1). With the patch the walk ends 1 past the vertex in 62 points, the
stripe is made, and the fillet fails at the corner at the needle's vertex
(-13, 50, 50), the corner of more than three stripes (e8_tip_vertex 1,
e8_faulty_contours 0). The tube's top circle at the web's other needle
tip goes the same way (it raised "the walk ends on an edge without
vertices" before).

What is left of the design's Fillet2 (all its edges, built as the import
does, the convex roundings first): every stripe is now made, and both
corners at the needle tips fail ("Failed to find edge",
PerformMoreThreeCorner): round each tip the arm's (or the tube's) cylinder
is met twice (end face, end circle, cylinder, tangent line, web face, web
edge, hypotenuse face, hypotenuse edge, cylinder), which the corner's
parse of faces and edges does not take; the file closes each tip with a
vertex blend of nine edges. That needs a corner construction OCCT does not
have: the roundings ending where their contacts leave their faces and an
n-sided patch over the gap.

Fillet4 (a 45-degree cut's rim rounded with 1 across two 0.64 mm2 slivers
of a junction rounding between two equal cylinders): the faces beside the
slivers are tangent to them (0.0002 rad at most along their edges), and the
walk's start on a sliver is the point where the piece before ended on it.
At 1 the section there on the sliver's surface lies inside the sliver (u
0.873 of 0 to 1), not on its edge: the contact line folds as the ball turns
about the narrow junction rounding, and PerformFirstSection finds no
crossing to reframe onto. At 0.8 the section lies a hair past the edge
(u 1.001), the walk crosses the sliver in 0.07 of the guide, and the body
is not valid (a self-intersecting wire). Not changed by this patch.

Of the lab's shared set (329 cases, on dev's chain) 2 differ: the patch's
own case as above, and 3638-offset-arc-join-volume (an offset, no rounding
in it), whose volume and edge order change from run to run on the same
build (0.0709518 and 0.0709646 in two runs of the patched build). The
first comparison listed 50 more with no results before: the reference's
logs were being written by a run of another branch on the same chain at
that moment; compared again once both were written, they are the same.
OCCT's blend group against the chain without the patch: 431 the same, 15
failing both ways, 29 skipped; none fixed, broken or changed.

## 4431

[4431-brepoffset-arc-join-faces-at-a-removed-face-past-its-plane.patch](../opencascade/4431-brepoffset-arc-join-faces-at-a-removed-face-past-its-plane.patch)

Test: the `.f3d` design row `tools/cli/f3d-designs/fc1b7b7e.txt` (a side lid
of the other fallback chain, rank 98): its Shell1 is this thick solid, and
the row names it parametric with exact expectations. No synthetic port test
yet: the body is the corner of a rounded tetrahedron (three roundings of
radius 19.5 on tilted axes meeting at a sphere, small roundings between
them along the cut), and a capsule cut by a slab and a plane did not give
the same faces (its roundings along the cut came out 0.001 to 1.4 mm2 and
the arc join with the patch did not offset it: another case, not
followed further). The
before/after proof (`tools/occt-port-proof.py 4431`) is still to run.

How it was found (the OCCT lab, on the corner piece the import gives the
shell and on the file's own wall after it): the piece's 18 faces include
the removed plane (1709.24 mm2) and four roundings of 0.25 mm2 between a
cylinder of radius 19.5 and the flat-looking sides along the plane. Offset
2 inside, the images of those roundings' boundaries lie 0.46 to 0.86 mm
past the plane, outside the body: in the file's wall (31 faces, 4216.83
mm3) they are gone. The cylinder ends in a sphere tangent to it along a
circle; the sphere's face never touches the plane, but its offset crosses
it, and the circle's offset crosses the plane at two points (z = +-4.518),
where the cylinder's and the sphere's sections with the plane touch
tangentially. On the chain without the patch the arc join failed with
"BRep_Tool:: no parameter on edge" (ToContext extended the roundings' offsets
back to the plane), the intersection join was not done.

In the OCCT lab (case 4431-corner-roundings-past-the-cap-arc-join, the
piece and the file's wall beside it) with the patch: the arc join gives
one valid solid of 31 faces, 4216.82 mm3, and the boolean differences
with the file's wall both ways are 0 (its inner faces: the two lenses of
the cylinders' offsets 2.083 and 2.119 mm2, the spheres' 29.786 and
29.870, the plane's ring 372.75 against the file's 372.73); the
intersection join stays not done. Of the lab's shared set (329 cases) 328
give the same lines as the chain without the patch; 3638-offset-arc-join-volume
lists its edges in another order (the run-to-run variation noted under
2770 and 4548). OCCT's offset, blend and chamfer groups against the chain
without the patch: 1355 the same, 165 failing both ways, 1240 skipped,
none fixed, broken or changed.

## 4865

[4865-chfi3d-corner-of-roundings-round-one-ball-is-its-sphere.patch](../opencascade/4865-chfi3d-corner-of-roundings-round-one-ball-is-its-sphere.patch)

Test: geometry/tests/port/p4865-corner-of-roundings-round-one-ball-is-its-sphere.cpp
(ctest geometry.port.4865), a box 30 x 40 x 10 whose two bottom edges at
the corner x = 30, y = 0 are chamfered alike (1 x 1, the chamfers meeting
in a mitre), the four edges at the vertex (30, 0, 1) of the two sides and
the two chamfers rounded with 0.5 (test_four_roundings_round_one_ball):
valid, 13 faces, one of them on the sphere of 0.5 about (29.5, 0.5,
1 + 0.5 (sqrt 2 - 1)), 0.3077 mm², and no B-spline face. Without the patch
the corner was a B-spline of 0.3089 mm². With the mitre left sharp the
corner stays a plate (one B-spline face, valid), as before.

How it was found (mitcad#4865, the designs whose roundings' corners lay up
to 0.2 mm off the file's): the corner of four roundings of one radius at a
vertex of four faces went to PerformMoreThreeCorner, whose plate between
the roundings' sections was approximated as a B-spline, while each
rounding ended exactly at its section through the centre of the ball
touching all four faces (the cylinders ended at x = 29.5, y = 0.5 and z =
1.207). The patch does not change those designs: their corners are other
kinds (see core/import/docs/f3d-final-bodies.md).

In the OCCT lab (case 4865-mitre-ball-corner: all four edges, the mitre
sharp, the sides' edge sharp) the chain without the patch gave a B-spline
corner in all three; with it the first is the sphere (0.3077 mm²), the
other two unchanged. Of the lab's shared set (331 cases) only this case
differs, and 3638-offset-arc-join-volume, its edges in another order (the
run-to-run variation noted under 2770 and 4548). OCCT's blend group against
the chain without the patch: 428 same, 15 failing in both, nothing fixed
or broken, and three results changed by 3e-6 to 8e-6 of their area
(blend/simple/X8, blend/tolblend_simple/A1 and F9): A1 rounds the four
edges at the apex of a pyramid alike, one ball touching its four faces,
and its corner is now that ball's sphere (0.5178 mm², valid). F9 (four
edges of a stored body rounded with 25, area 670348 to 670349) and X8
(four edges of a stored body rounded with 10, area 69854.2 to 69853.7)
were not looked at further. The before/after proof (`tools/occt-port-proof.py 4865`) is still
to run.

## 4980

[4980-brepoffset-arc-join-tubes-of-a-tangent-chain-cut-by-the-faces-at-its-ends.patch](../opencascade/4980-brepoffset-arc-join-tubes-of-a-tangent-chain-cut-by-the-faces-at-its-ends.patch)

Test: geometry/tests/port/p4980-arc-join-tubes-of-a-split-boss-foot-cut-by-the-side.cpp
(ctest geometry.port.4980), OCCT alone. mitcad#4918's body (a closed fitted
spline of eight points, about 2400 x 1600, extruded 1000; a cylinder 150
across and 150 tall fused on the top at x 1124.99999, its rim touching the
side at the side's closing point; a ball 260 across fused at the top's
centre) and the same with a box 2400 x 1600 x 1000 and the cylinder at
x 1130 (5 past the side): the closed offset 77 inside (Skin, tolerance
1e-6, no complete intersection, the arc join), the cylinder's seam towards
the side, and turned away from it with its foot and top circles split by
the splitter at another angle as well (spline: seam at 180, split at 90 or
45; box: seam at 180 split at 90, seam at 90 split at 180)
(test_boss_foot_split_away_from_its_seam): each one valid solid of the
exact cavity (the inner outline's prism from z 77 to 923, the ball's part,
the dimple under the boss, within 1e-6), hollow in the dimple, the wall
above it and beside the side. Without the patch (the lab's case
4980-boss-foot-split-away-from-its-seam on the chain without it) the
spline's split bodies gave a solid of two faces, invalid (1752874519 mm3
for 2143797131), and the box's split bodies no solid; the seam towards
the side was right in both. The before/after proof
(`tools/occt-port-proof.py 4980`) is still to run.

How it was found (the OCCT lab, with a trace of the offset faces' edges
before and after the loops): on the body with the boss's seam turned (the
lab's 4918 case, `seam-turned`), the boss's foot circle is split at the
old seam's vertex (angle 0) and at the new seam (171.5 degrees); the tube
along the arc between them ends at no edge of the side, only at the next
arcs' tubes, and ConnexIntByArc's step 2 intersects a tube with the faces
at its own edge's ends only (a tangent tube's edge is of the other kind
and skipped). The side's offset got its sections with the top's offset and
with the next arc's tube, which ended at (1122.31, 0.40, 973.45) on the
tubes' common edge, but not the section with that arc's tube from there
to (1125.96, 74.99, 923): its top loop was open, BRepAlgo_Loop dropped it
whole, and the side's offset kept only its bottom edge and its seam. That
face and the bottom's offset use each of their edges twice, so
MakeShells marked their shell closed (BRep_Tool::IsClosed counts the edges'
uses) and MakeSolid put it in the solid: an unorientable face whose wire
does not close. With the patch the turned body's offset is one valid solid
of 2143797131 mm3, the volume of the body with the seam at angle 0; it
has 7 faces instead of 6, as the turned body's foot has one edge more: the
dimple's torus is in two faces (4498.64 and 4466.15 mm², together the
8964.79 mm² of the one face with the seam at angle 0).

The lab's shared set (347 cases) against the chain without the patch:
4918-boss-tangent-to-a-spline-side-ball-on-top (`seam-turned`: a solid of
two faces, invalid, now of seven, valid) and the new case (its four split
bodies) differ; besides them only results that vary from run to run on
the same build: 3638-offset-arc-join-volume (its edges' order and its
volume at vprops' default precision; three runs of it with the patch gave
three orders), 4661-half-torus-holes-shell-bodies-offset-30-times (one of
30 placements valid in one run; two more runs gave 30 of 30 invalid, as
without the patch) and 4864-frame-corner-cap-split-at-a-seam-past-the-tip
(its log's last line written twice; the same results). OCCT's offset group
against the chain without the patch: 683 same, 128 failing in both,
nothing fixed or broken; offset/shape_type_a/A1 changed its volume at
vprops' default precision (0.0709586 to 0.0709518: the body of
3638-offset-arc-join-volume, offset with the complete intersection, which
does not reach ConnexIntByArc) and offset/compshape/A3 was classed random.
OCCT's blend and chamfer groups against the chain without the patch: 670
same, 37 failing in both, nothing fixed, broken or changed (on the chain
before and after dev's patches 4260, 4863, 4931 and 4997 came in before
this one). The shared set again on the final patch and chain (361 cases,
the logs compared by their RESULT lines): 358 the same, the same two cases
changed, and 3638's edge order; two cases added during the run (fillets)
had no reference yet. BRepOffset_Inter3d.cxx with the whole chain (550
patches) applied to OCCT 8.0.1 passes g++ 13.3 (Ubuntu 24.04) -std=c++17
-fsyntax-only -Wall -Wextra without a warning. Patch 4997 was later taken
out of the chain again and 5029 came in before this one; both change only
ChFi3d files, none that this patch touches or includes.

## 4260

[4260-brepoffset-thick-solid-by-arcs-of-a-notched-surface-of-extrusion.patch](../opencascade/4260-brepoffset-thick-solid-by-arcs-of-a-notched-surface-of-extrusion.patch)

Test: geometry/tests/port/p4260-thick-solid-by-arcs-of-a-notched-surface-of-extrusion.cpp
(ctest geometry.port.4260), OCCT alone: the bodies of section 4257 (an
ellipse with semi-axes 1200 and 720.158 and the closed periodic spline of
mitcad#4249, extruded 1000 up, a box notch 150 wide, x -75..75, y
645..795, cut from the top down to z 500); the thick solid 10 inside, arc
joins, Skin, tolerance 1e-6, the top removed: done, valid, one solid of
20 faces (the bottom, the side, the notch's 4 and their 6 offsets, 5 tubes
round the notch's inner edges, 2 spheres at its inner corners, the wall's
end on the top), the cavity, a point under the removed top and the notch
outside it, the bottom wall, the notch's back wall and beside the notch
inside it. Before: not done for both. MitCad's Shell, Rounded, on the same
bodies with the cavity recovery refused, so that the wall is the kernel's:
geometry.shell_notched_extrusion_rounded (one valid solid, every kept
face's inside named, the same points).

In the OCCT lab (the case 4257-thick-solids-of-notched-extrusions):
e-notch-arc and s-notch-arc not done before, 20 faces, valid, OOIIOI
after (volumes 8.8308e7 and 9.4834e7); every other line of the case as
before. The shared set's 331 cases (14.12.2026, on the chain after patch
4570): 4 differ, this case, 4249-thick-solids-of-notched-spline-extrusions
(its flush-arc: not done before, 20 faces OOIIOI with the patch) and two
that vary from run to run: 3638-offset-arc-join-volume (its edge order and
default-precision volume; two runs of the same build differ the same way,
its precise volume is unchanged) and
4661-half-torus-holes-shell-bodies-offset-30-times (one of 30 offsets
valid in that run; five runs of the patched build each "invalid: 30 of
30", as before, and the patch's code is not reached there). OCCT's
offset and boolean groups against the chain without the patch
(14.12.2026): nothing fixed or broken and no result changed, 3990 the
same, 130 failing both ways, 1979 skipped by the lab.

The causes, traced in the OCCT lab on the elliptic prism, then on the
spline:

1. The side's offset extended to the removed top (BRepOffset_Tool::
   ExtentFace) is bounded there by its section with the top's plane, a
   closed curve from 0 to 1 closed where the outline closes. The side's
   two edges on the top are that curve twice; their vertex at the closure
   was found where the two meet at their ends and came out at the end (1)
   for both, so the piece from the notch's wall at 0.7377 to the closure
   at 0 was bounded 0.7377..1, through the notch. PieceOverEdgeAtClosure
   takes the end whose piece lies nearest to the edge the section stands
   for: 0..0.7377 and 0.7623..1. The thick solid was then done but wrong
   (9 faces, the side's offset over the opening): the section of the
   tube round the notch floor's edge at x = -75 with the side's offset was
   missing, that at x = 75 there.
2. That section is a closed loop 20 mm across on a surface whose
   parameters are radians (about 1200 mm each) and millimetres: in (u, v)
   a sliver 0.017 by 20. Walking it, the 2D angle tests of
   IntWalk_IWalking::TestDeflection halved the step at the loop's ends
   (z 490 and 510), where the (u, v) direction turns by a right angle
   within about 1e-6, until the point was taken as confused; the line was
   opened there and the quarter inside the tube's face lost (the loop at x
   = 75 began at one of those ends and closed). Measured in the surface's
   metric (each parameter scaled by the length of the surface's derivative
   along it), the tests pass, and both loops close. The metric only
   relaxes: a test that fails in raw (u, v) is made again in the metric,
   and the step is kept where it passes there; a test passing in raw
   (u, v) is not made again. It is taken only on a surface of linear
   extrusion or an offset of one (u the section curve's parameter, v a
   length along the extrusion) with a highly anisotropic parametrization,
   as TestArretPassage already defines it (one parameter's tolerance over
   a thousand times the other's; here 8.3e-11 and 1e-7). Taken on every
   surface, it moved three fillet cases of the lab's regression set
   (fillet-slot-mouths, fillet-trimmed-torus, three-face-corner) by up to
   4e-7 of their volume; on every anisotropic one (traced: it relaxed tests
   on a thin torus and on B-spline faces, where the raw test works),
   3037-notch-on-torus-seam,
   3470-cone-torus-and-plate-rims-chamfered-beside-the-seam and
   4776-groove-floor-rolled-on-its-rim in their last digits. On surfaces
   of extrusion alone, they are as before.
3. On the spline the loop at x = -75 had no start point at all: no
   restriction of the side crossed and none of the samples inside the
   side's domain (8 spans by 1000 mm) near it. The pave filler had the
   loop's two ends on the tube's edges in its list of points
   (BOPAlgo GetEFPnts), which only the parametric/parametric intersection
   used. IntPatch_Intersection::GeomParamPerfom now checks them against
   the lines the quadric/parametric intersection found (IsOnALineFound:
   within a tenth of a polyline segment's length of one); where one lies
   on none, the intersection is made again with a solution searched from
   each such point as well (IntPatch_ImpPrmIntersection::AddStartPoint,
   after the samples, so that the lines found before are walked the same
   way). Where every point lies on a line found, the result is the one
   before.

Each of the three is needed: without 2 the elliptic prism is still 9
faces (with 1 and 3), without 3 the spline (with 1 and 2).

## 4863

[4863-chfi3d-three-roundings-crossing-in-the-piece-before-the-end-piece.patch](../opencascade/4863-chfi3d-three-roundings-crossing-in-the-piece-before-the-end-piece.patch)

Test: geometry/tests/port/p4863-frame-corner-three-roundings-crossing-before-the-end-piece.cpp
(ctest geometry.port.4863), OCCT alone (mitcad#4863): port patch 4821's
frame corner with the tubes' seams 0.0257 rad before the line of each tube
that faces the axis of symmetry (as on the stored bodies of mitcad#4821's
design), its nine edges between two tubes (three chains; the tubes' own
seam edges, whose one face the edge-to-face map lists twice, left out)
rounded with 2 together. Valid, one solid, five faces more than the body
(the tip's face gone, two blend faces per rounding), 170.0 to 171.6 mm3
added (170.8 in the OCCT lab and in the bundle check's run, as with the
seams turned away). Without the patch the three fail ("3 faulty contours",
failure kind Overlap).

How it was found (the OCCT lab, a trace in threeBlendsMeet): each stripe
is three pieces, its long one and, near the tip, two pieces on one surface
(the walk split where a contact crosses a tube's seam, walked again as one
surface by WalkedAcrossSeamAtEnd): the crossings lie in the middle piece
(spine 57.70 to 58.44 and 1.25 to 1.99), 0.003 before its end, and the end
piece (58.44 to 60.45, -0.76 to 1.25) lies wholly past them.
OverlappingStripes found the end pieces of each pair beyond each other on
their common tube and took the pair for an overlap all along; with the
patch the stripes' contacts on that tube are seen to cross once, and patch
4821's cut is made in the middle piece, the point where the three blends
meet (the same point as with the seams turned away) found on the surface
the two pieces share.

In the OCCT lab (14.12.2026, dev's chain with port patches 4570 and 4821),
lab case `4863-three-roundings-crossing-in-the-piece-before-the-end-piece`:
the corner with the seams at the crossings valid, 13 to 18 faces, 170.8 mm3
added (before: failed); the seams turned by pi and by 1.5 rad (15 and 18
faces) and the import's stored body before the design's rounding (26 faces,
no faults beyond the body's own) as with port patch 4821 alone, 170.8 mm3
added each. Of the lab's shared set (328 cases) 2 differ from the chain
without the patch: the new case and `3638-offset-arc-join-volume` (the same
edge lengths in another order, the run-to-run variation noted under 2770).
OCCT's own blend and chamfer groups (754 cases) give the same results as
without the patch (670 the same, 37 failing on both, 47 skipped). The patch
is applied last, after 4024, 4431, 4865 and 4702, which came to dev after
those runs; on that chain (14.12.2026) the lab case gives the same four
results. The reported wave-shaped model's five fillet edges (lab case
3739-wavy-fillet1-five-edges, cli.wavy_fillet_reported's Fillet1), every
non-empty subset rounded with 8.7, never reach the patch's code (timers
on the crossing check in OverlappingStripes and on threeBlendsMeet,
printing on the frame corner, printed nothing). The final patch on that
chain (15.12.2026): of the lab's shared set (347 cases) 3 differ from the
chain without the patch: the new case (failed to valid), and
`3638-offset-arc-join-volume`, its edges in another order and its volume at
the default precision 0.0709646 against 0.0709518 (an offset case; the
reference's own runs give both values, about evenly), and
`4864-frame-corner-cap-split-at-a-seam-past-the-tip`, an `exit 0` line read
while the reference's log was being rewritten (the finished logs are the
same but for the node's name). OCCT's own blend and chamfer groups (754
cases): 670 the same, 37 failing in both, 47 skipped, none fixed, broken or
changed. The before/after proof (`tools/occt-port-proof.py 4863`) is still
to run.

## 5016

[5016-chfi3d-concave-rounding-goes-on-along-the-convex-rounding-where-the-face-between-them-runs-out.patch](../opencascade/5016-chfi3d-concave-rounding-goes-on-along-the-convex-rounding-where-the-face-between-them-runs-out.patch)

Test: geometry/tests/port/p5016-gusset-wall-foot-and-chamfer-roundings-over-a-narrowing-side.cpp
(ctests geometry.port.5016 and geometry.fillet_gusset_narrowing_side), OCCT
alone (mitcad#5016): a gusset 6 x 4 x 30 on a floor against a wall, its
long edge chamfered by the plane 60 x - 7.5 y + 9.5 z = 270 (its side
narrowing from 5 at the floor to 0.25 at its top, a triangle of the wall,
the side and the chamfer). The wall's edge with the side and the chamfer's
edge with the side, rounded with 1 together: not built, Failure_Overlap,
two faulty contours. The chamfer's edge alone: valid, one solid, one face
more, -8.43 to -8.47 mm3 (-8.4515 in the OCCT lab). The wall's edge on that
result: valid, one solid, three faces more than the body, -3.35 to -3.39
mm3 in all (-3.3710). Without the patch (the OCCT lab, the chain without
it): both together fail otherwise (no contour reported as overlapping),
the chamfer's edge alone gives an invalid body (-30.78 mm3), and the wall's
edge on it an invalid one. geometry/tests/test_fillet_gusset_narrowing_side.cpp
is MitCad's fillet of the same two edges, in one set and in two: valid,
every face named, three faces more, the volume of the two roundings made
one after the other with OCCT's fillet alone.

In the OCCT lab (15.12.2026, dev's chain), lab case
`5016-gusset-wall-foot-rounding-after-the-chamfer-rounding` on the design's
stored body before its Fillet20 (mitcad#4981, mitcad#4990): all ten edges
together reported as overlapping (four faulty contours, before: none); the
convex chains alone valid, 358 faces, -17.0934 mm3 (before: invalid,
-12.5427); the concave chains on that result valid, 366 faces (the file's
366), -6.6470 mm3 against the file's -6.6597 (before: not built), both
boolean differences with the file's body after the item 0.0000 mm3, and
points sampled on the faces about the two gussets within 0.0002 mm of the
file's faces, both ways. Lab case `4981-…` then gives the convex chain of
one side valid (-8.5468, before invalid, -3.9467); its other lines and
`4990-…` are unchanged (the walk of the concave chain alone and the ten
edges' build in one go, which MitCad's fillet does not use here). The
synthetic gusset of the test is lab case
`5016-synthetic-gusset-narrowing-side-wall-foot-and-chamfer-roundings`.
A first version of the patch, without the joining edge's length, took
OCCT's blend cases simple F1, H3 and N4 for such pairs (single crossings
far from a long joining edge) and failed them; the length condition keeps
them as they were. The final patch: of the lab's shared set (360 cases) 6
differ from the chain without the patch: the two new cases, `4981-…` and
`4990-…` as above (4990's only in a time, 0.1 s against 0.0 s),
`3638-offset-arc-join-volume` (its edges in another order, the run-to-run
variation noted under 2770) and `4661-half-torus-holes-shell-bodies-offset-30-times`
(an offset case, 1 of its 30 runs valid against none; no fillet in it).
OCCT's own blend and chamfer groups (754 cases): 670 the same, 37 failing
in both, 47 skipped, none fixed, broken or changed. The before/after proof
(`tools/occt-port-proof.py 5016`) is still to run.

Rechecked for geometry.port.4931's tolerance check (15.12.2026, the OCCT
lab): with port patch 4997 still in the chain, lab case
`4867-4931-step-tolerances` gave the largest tolerances 4.9e-4 on an edge
and 1e-3 on a vertex both with and without this patch (and without its
end-cut part alone), so this patch does not change it; 4997 has since left
the chain. On the chain without 4997 and with this patch: valid, 20 faces,
84.0874 mm3, the largest tolerances 1e-4 and 1e-4, and both 5016 cases as
above.

The concave radius not the larger (mitcad#5125, 15.12.2026): the first
version took the falling step of geometry/tests/test_fillet_tangent_ride.cpp
(a step whose top falls from 2 to 1.3 towards its end face, its foot
rounded with 1 and its top's edge with 0.5; the joining edge 1.3 long, the
contacts crossing 5.72 from it) for such a pair, so both contours failed
as overlapping (status 1, both orders) where port patch 1721's ride builds
it (the smaller convex ball on the concave blend, the concave rounding
first); geometry.fillet_tangent_ride failed ("falling step: the fillet
builds") in the bundles with this patch. The joined ends are now taken
only where the concave radius is not larger than the convex one (the
gussets' are equal). In the OCCT lab, new case
`5125-falling-step-foot-and-top-edge-ride-part-of-the-way` (the test's
body): both orders built, valid, +0.000004 mm3 against the foot rounded
first and the top's edge on its result (before the change: not built, two
faulty contours); the same as the chain without the patch. The shared set
(375 cases) against the chain without the patch: the same five
differences as above (`3638-…`, `4981-…`, `4990-…` and the two 5016 cases,
with the values given there); `4661-…` the same this time.
OCCT's own blend and chamfer groups (754 cases) against the chain without
the patch: 670 the same, 37 failing in both, 47 skipped, none fixed,
broken or changed. Again on dev's chain with mitcad#5058's change merged
(376 cases): the falling step, the 5016 cases and `5058-…` as given in
this section; the same six differences (those five and `5058-…`, its
values those of the paragraph below).

The gusset mirrored (mitcad#5058): the same test's `test_mirrored_gussets`
and geometry.fillet_gusset_narrowing_side's mirrored runs. The block from
y = -4 to 0, its side y = -4 narrowing up to the top, so that the chamfer's
rounding has its spine from the top down. Three bodies: the chamfer
x - y + 0.158333 z = 9 (the side from 5 to 0.25) with the floor and the
wall from y = -5 (the ticket's body), the same with the floor and the wall
mirrored too (from y = -10 to 5), and the test's chamfer mirrored
(60 x + 7.5 y + 9.5 z = 270, floor and wall from y = -10). Each: both
edges together reported as overlapping (Failure_Overlap, two faulty
contours); the chamfer's edge alone valid, one face more, -0.6695 mm3 for
the first two and -8.4515 for the third (the unmirrored bodies' values);
the wall's edge on that result valid, three faces more, +5.2736 and
-3.3710 mm3 in all (the unmirrored values). On the first body the wall's
rounding's contact on the wall runs along the wall's own edge at y = -5:
without port patch 5109 it came out with the right volume (+5.2736) but
not closed, as on a plain block against that wall with no chamfer
(mitcad#5109). The test needs the later patch 5109 too. Before: the
chamfer's edge alone not built ("stripe ... fails", an exception in its
walk at the top) and the pair not reported as overlapping. Lab case
`5058-mirrored-gusset-chamfer-rounding-starting-at-the-narrow-end` (lines
a, b, c for the three bodies). In the OCCT lab (15.12.2026, dev's chain
without port patch 4997), the patch with this change against the chain
without the patch: of the shared set (368 cases) 5 differ, the new case,
`4981-…`, the two `5016-…` cases (as above, unchanged by this change) and
`3638-offset-arc-join-volume` (no fillet; the run-to-run variation noted
under 2770); `4867-rib-far-edge-cylinder-rounded-on` prints nothing in
either. A first version, taking the other contact's reach at every end the
blend runs on past, changed the failure of `3708-reported-fillet1-unchanged`
(not built either way) and moved `3433-…` in its tenth digit; limited to a
contact that left its face across an edge away from the end, into a face
not at the end, both are as before. OCCT's own blend and chamfer groups
(754 cases): 670 the same, 37 failing in both, 47 skipped, none fixed,
broken or changed.

## 4931

[4931-chfi3d-rounding-rolls-on-past-a-narrow-step-at-its-end.patch](../opencascade/4931-chfi3d-rounding-rolls-on-past-a-narrow-step-at-its-end.patch)

Test: geometry/tests/port/p4931-rounding-rolls-on-past-a-narrow-step.cpp
(ctest geometry.port.4931), a tab x 0..3, y 9.25..12.75 on a step 2 high
(its top z = -3, the bottom z = -5), the tab's top arcs of 0.5 over its
long edges running into a groove of radius 1.75, so that its end face's
outline is one chain of five edges. On the side y = 9.25 the step's
outline leaves the tab's wall at x = 2.75 along the diagonal x + y = 12
(the step's top there a sliver); on the side y = 12.75 the step's edge is
chamfered (x = 2.6 at z = -3 to x = 2 at z = -3.6). The five edges rounded
with 1 (test_rounding_rolls_on_past_a_narrow_step): valid, 20 faces, the
cylinder about (2, 10.25) down to the bottom, the step's top and the
diagonal face from x = (7.5 + sqrt 7.75) / 4 = 2.5710 (where they meet the
cylinder), the cylinder about (2, 11.75) down to z = -3.6 where the chamfer
cuts it, volume 84.0874 (the body 85.4951). Without the patch the same
faces came out of PerformIntersectionAtEnd as an open shell
(BRepCheck_NotClosed, unorientable): its cut on the bottom from
(2, 9.25, -5) to (2.571, 9.429, -5) had no length.

How it was found (mitcad#4931, a design of the `.f3d` import whose base's
rounding of 1 round a tab's end face ended at the step's plane z = -3,
where the file rolls it on to the bottom; mitcad#4865 measured it). Run in
the OCCT lab on the file's own body before the rounding (the dumped state
of mitcad#4865), the dev chain without the patch now gives the file's
faces there too: patch 4024 (merged after that measurement) lets the walk
past the end go on twice the radius, so the contact on the wall reaches
the wall's bottom edge and PerformIntersectionAtEnd cuts the rounding with
the bottom, the diagonal and the step's top. With the patch the end goes
through ChFi3d_EndPastLedgeOnFacesBeyond (3 faces beyond, 2 edges of the
wall dropped), with the same faces. Sampled against the file's body after
the item (13 x 13 points a face, near the end face), the faces of the end
lie on the file's (0.0000 mm both ways); 0.026 mm is left at the two top
corners, where the end face's top arcs (radius 0.5) are tighter than the
ball (mitcad#4997). The chamfer side (z = -3.6) was already the file's and
is not taken by the patch (its contact on the wall ends at a vertex).

The synthetic body with a box tab (its end face's top edge straight, three
edges at the top corners) rolls on past the step with or without the
patch; only the tab with the design's top shows the open shell.

In the OCCT lab (case 4931-rounding-rolls-on-past-a-narrow-step, the body
of the test) the new branch switched off in the same build gives the open
shell, with it the valid solid. Of the lab's shared set (342 cases, the last seven run one by
one) nothing else differs but 3638-offset-arc-join-volume (the run-to-run
variation noted under 2770 and 4548). OCCT's blend group against the chain
without the patch: 431 same, 15 failing in both, 29 skipped, nothing
changed.

The test's last two checks (the volume 84.0874 and the largest tolerance
below 2e-4) are what tells this patch alone from this patch with port
patch 4997 after it (mitcad#5102). With 4997 the tab's top corners are
built as the top arcs' own ball rolled between the roundings: the volume
comes to 84.1143, an edge's tolerance to 4.9e-4 and a vertex's to 1e-3
(lab case 4867-4931-step-tolerances), and the test fails on the
tolerance. The dev bundle checks that failed this test and
geometry.suite.fillet_overflow (bundle-dev-940 to -945) all still had
4997 in the chain; dev's own patches before 4931 (4865, 4702, 4260, 4863)
are on main's chain as well, where both tests pass. The only port
difference between dev and main once 4997 was taken out again is patch
4585's rolling corner (mitcad#4932); on that chain (the OCCT lab, 15.12.)
the tolerance case gives 1e-4 at most and the first dev check without
4997 (bundle-dev-947) passes both tests.

The design's rounding (mitcad#4931) still fell back there, its wall left
standing 0.13 mm off the stored body; the kernel was not the cause. Run
with mitcadblend on the file's own state before the item and on the
replay's body before it (the dumps of mitcad#4865), on dev's chain, the
end goes through ChFi3d_EndPastLedgeOnFacesBeyond (3 faces beyond, 2
edges of the wall dropped) with the five edges given in any order and
either way round: 69 faces, the volume 15622.9 and the cylinder down to
z = -5 as in the stored body. MitCad's fillet then ended that roll-on on
the step's plane again (geometry/src/dressup.cpp, ended_where_run_past,
GitHub #722): the wall goes on past the plane and the kernel's faces
reach past it, which that check took for a rounding run on into the
material beyond a narrow end face. It now leaves an end alone where the
ball rolls on past a ledge as this patch has it (rolls_on_past_ledge: the
ledge's edge with the wall a line reaching less than the ball's reach
from the edge, three edges at its far vertex, the face beyond leaving the
ledge away from the rounding); #722's block, whose face beyond comes back
across the end, still ends on the plane. Test:
geometry/tests/test_fillet_end_past_narrow_step.cpp (ctest
geometry.fillet_end_past_narrow_step), a box tab on such a step: the
rounding of its edge at the sliver rolls on down to the bottom (in the
lab 75.7586, the closed form 75.7585 of the body's 76.5), the edge on the
other side, where the wall runs on along the step, ends on the plane.

## 5109

[5109-chfi3d-rounding-whose-contact-runs-along-its-face-s-own-edge.patch](../opencascade/5109-chfi3d-rounding-whose-contact-runs-along-its-face-s-own-edge.patch)

Test: geometry/tests/port/p5109-wall-foot-rounding-whose-contact-runs-along-the-wall-s-edge.cpp
(ctest geometry.port.5109), OCCT alone (mitcad#5109): a block 6 x 4 x 30 on
a floor against a wall (the plane x = 0), the floor and the wall from
y = y0 to y1, the wall's edge with the block's side rounded with 1
(test_rounding_whose_contact_runs_along_the_wall_s_edge). With y0 = -5 the
rounding's contact on the wall runs along the wall's own edge with its
front face from the floor up to the block's top (the edge goes on up the
wall): valid, one solid and one shell, one face more, 30 (1 - pi / 4) =
6.4381 mm3 added. The same mirrored (the side y = 0, the wall up to
y = 1), and both edges together on a wall from y = -5 to 1 (two faces
more, 12.8761 mm3): valid. The boundary case, the wall from y = -5.5 (the
contact half a millimetre inside the wall face), was valid before too.
Without the patch (the OCCT lab, the chain without it) the first three
came out with the right volume and face count but not valid: the floor's
wire not closed (BRepCheck_NotClosed), the shell unorientable, the wall's
foot edge under the blend kept whole in the floor beside the blend's end
curve; OCCT's stock blend gives the same. Port patch 5016's test checks
the wall's rounding on its first mirrored gusset too (the floor and the
wall from y = -5): valid, +5.2736 mm3 in all.

How it was found: the DS before the topological build had no point on
the wall's foot edge at all. The end at the floor had its point at the
corner vertex (0 -5 0) on that edge (the corner cut by the floor); the
side was then put on the wall's front edge (ChFi3d_ContactsAlongFaceEdges)
and ChFi3d_FilDS, which cuts no arc at a vertex where a side rolls on a
curve, left the foot edge uncut.

In the OCCT lab (15.12.2026, the chain of fix-5058 with this patch): lab
case `5109-wall-foot-rounding-contact-along-the-wall-s-edge` (the bodies
of the test, MitCad's blend settings and OCCT's stock blend) valid in
every line, before invalid in the front, back and both lines; lab case
`5058-mirrored-gusset-chamfer-rounding-starting-at-the-narrow-end` line
`a-concave-on-convex-built` valid, 16 faces, +5.2736 mm3 (before: the same
but not valid), its other lines unchanged. Of the lab's shared set (372
cases) nothing else differs but `3638-offset-arc-join-volume` (the
run-to-run variation noted under 2770). OCCT's own blend and chamfer
groups (754 cases): 670 the same, 37 failing in both, 47 skipped, none
fixed, broken or changed. The before/after proof
(`tools/occt-port-proof.py 5109`) is still to run.

## 5029

[5029-chfi3d-chain-ending-in-an-arc-tighter-than-the-ball-runs-on-straight-through-it.patch](../opencascade/5029-chfi3d-chain-ending-in-an-arc-tighter-than-the-ball-runs-on-straight-through-it.patch)

Test: geometry/tests/port/p5029-cap-in-a-pocket-corner-tighter-than-the-ball.cpp
(ctest geometry.port.5029), OCCT alone: a block with a pocket whose walls
x = 14.4 and y = 28 meet in a concave cylinder of radius 2, and a cap 3
high in that corner (a quarter disc of radius 2 and a strip 2 by 1 along
the wall x = 14.4); the cap's top edges along the wall and along the
corner (one tangent chain) rounded with 2.5, 2.2 and 3.5
(test_cap_rounded_through_the_corner): valid, one face more, the cap's top
gone, the volume added the integrated one within 1e-4 (2.6750165,
2.1837343 and 3.9561485 mm³; the lab gives 2.6751, 2.1838 and 3.9562).
Without the patch every radius failed (the walk round the arc, then the
corner at the arc's far end: "an edge met twice").

In the OCCT lab (15.12.2026, dev's chain; case
`5029-cap-in-a-pocket-corner-tighter-than-the-ball`): the design's state
before the rounding (the backup corpus design 66684457, Fillet7), both
chains: valid, 129 faces as the file's state after it, 7885.5906 against
the file's 7885.5905 mm³, the symmetric difference with the file's body
0.0000 mm³; each chain alone valid, 2.675 mm³ added on either side; the
import's replay before the rounding valid, 5.3500 mm³ added. Another
version of the design (0aed68ff, its item 77, the strip 4 long): valid, 149
faces as the file's, 8803.9733 mm³ as the file's, the symmetric difference
0.0000; on the replay's body 12.7412 mm³ added (the file 12.7413). Without
the patch the first version's bodies and the synthetic one did not build
in the lab, and the import's rounding of the second version left the body
open (the fillet spec dump of 7.11.2026). Each side has one edge and one
vertex more than the file's bodies (the strip's end face grown along the
wall's edge, which keeps the cap's old top vertex), as a ledge without the
corner has at both ends (mitcad#5082). Of the lab's shared set (360 cases)
2 differ from the chain without the patch: the new case and
`3638-offset-arc-join-volume`, its edges in another order (the run-to-run
variation noted under 2770 and 4548). OCCT's own blend and chamfer groups
(754 cases): 670 the same, 37 failing in both, 47 skipped, none fixed,
broken or changed. Again with port patch 4931 and a tight-corner patch
(since taken out of dev again) before this one: the case's results the
same, of 363 shared cases 3 differ (the new case,
`3638-offset-arc-join-volume` as before, and
`4990-gusset-wall-foot-and-chamfer-rounding-against-the-file` in its timing
line only), the blend and chamfer groups as above. On the final chain (4931
before this patch) the case's results are the same; the shared set was not
run again there (a release build held the lab). The before/after proof
(`tools/occt-port-proof.py 5029`) is still to run.

## 4923

[4923-chfi3d-chamfer-join-guide-dense-along-a-whole-piece.patch](../opencascade/4923-chfi3d-chamfer-join-guide-dense-along-a-whole-piece.patch)

Test: geometry/tests/port/p4923-notched-plate-outline-chamfered-at-the-closing-point.cpp
(ctest geometry.port.4923), OCCT alone: the 1 mm spline plate of p3739
with its notch at the centres of MitCad's cli tests of the stress items
S7922 (the notch's top edge 1.76e-5 along the rim from the closing point)
and S7772 (9.8e-5), the top's outline alone chamfered 0.4 across, 0.2
down as MitCad builds it: one valid solid each with no more
self-interferences than the notched plate itself, and the commons with
boxes 6, 2 and 1 mm across about the notch at S7772's place from z = 0.55
the plate's chamfer less the notch at that place to 1e-5 (at S7772's
place the 6 mm box only: the notched plate's own commons with the smaller
ones are empty). Without the patch the chamfer at S7922's place throws
(BlendFunc_Corde::TangentOnS). MitCad's cli test of S7922
(cli.notched_plate_closing_point_chamfered_2e5) expects one body with the
volume of the plate chamfered first and notched after. Design notes:
[notched-plate-rim-and-cap-3172.md](notched-plate-rim-and-cap-3172.md#4923-chfi3d-chamfer-join-guide-dense-along-a-whole-piece).

In the OCCT lab on dev's chain (4702 the last; case
4923-outline-chamfered-at-the-closing-point: the outline alone at 0.24002
and 0.2401 along the outline and at the cli tests' two centres): at S7922's
centre the chain without the patch throws, with it one valid solid,
bopcheck only the notched plate's own V/E, the boxes 7.568013, 0.782528,
0.156373 against the plate's chamfer less the notch at S7772's place
7.568014, 0.782528, 0.156373; the three other places unchanged (one valid
solid each). The shared set's 337 cases: 2 differ, this one and
3638-offset-arc-join-volume (its edge order varies from run to run); 3739,
4044 and 4066 unchanged. OCCT's blend and chamfer groups against the
chain without the patch: 670 the same, 37 failing both ways, 47 skipped;
none fixed, broken or changed.
Again on dev's chain after bundle 923: the chain applied on vcpkg's
unpatched OCCT 8.0.1 archive, GCC 13.3 of the Ubuntu 24.04 build root
(`-std=c++17 -fsyntax-only -Wall -Wextra -Wpedantic`) compiles
ChFi3d_Builder_Trim.cxx and the port test without an error or a warning;
the shared set's 347 cases: 4 differ, this one, 3638 (edge order),
4864 (only a repeated "exit 0" line of the log) and
4661-half-torus-holes-shell-bodies-offset-30-times (an offset case, no
chamfer; 1 of its 30 repeats valid, a second run of the same build 30 of
30 invalid as without the patch, so the repeats vary from run to run);
the blend and chamfer groups as before (670 the same, 37 failing both
ways, 47 skipped, none fixed, broken, random or changed).
The before/after proof (`tools/occt-port-proof.py 4923`) is still to run.

## 4995

[4995-chfi3d-rounding-whose-contact-line-folds-at-a-tight-bend-of-a-closed-chain-trimmed-at-the-fold.patch](../opencascade/4995-chfi3d-rounding-whose-contact-line-folds-at-a-tight-bend-of-a-closed-chain-trimmed-at-the-fold.patch)

Test: no synthetic port test yet. The case is a `.f3d` design's rounding
of radius 25 round the rim of a planar end face (a lens whose sides lean
25 degrees from it, two of its rim's edges bending in it with 0.94 at the
tips; see [fillet-folded-contact-2228.md](fillet-folded-contact-2228.md#4995-a-closed-chain-trimmed-at-its-folds)).
A lens of a periodic B-spline oval with a ruled side leaning the same way
(OCCT lab case `4995-synthetic-lens-rim-folding-at-its-tips`, rounded
with 15, 20 and 25) does not show the change: at 25 its first tip's
twisted walk ends on another solution branch, at 15 and 20 the chain
builds without the computation at its folds taking. The design's row in
`tools/cli/f3d-designs/` is not written: the rounding's three-sided patch
lies up to 0.067 mm off the file's, beyond the import's 0.01 mm (below).
The before/after proof (`tools/occt-port-proof.py 4995`) is still to run.

How it was found (the OCCT lab, case
`4995-fold-trimmed-at-a-tight-bend-of-a-closed-chain`: the body before
the rounding and the file's result after it, both from the design's
history, the rim's eight edges rounded with 25 by OCCT's fillet): the
closed chain built without the patch, the contact line on the end face
folding at both tips. On one side the walk went through the fold (one
face of 316.95 mm², folding over itself), on the other it stopped before
it and walked the rest of the edge as one twisted piece, filled whole
(139.38 + 160.21 mm²): 60722.985 mm³, 110.241 mm² of the end face left.
With the patch: valid, 70 faces, 60735.433 mm³ (the file 60743.094),
113.023 mm² of the end face left (the file 113.033), each long edge two
rolling-ball pieces and a three-sided patch as in the file (z+ 85.379,
85.515, 135.806; z- 85.380, 85.514, 135.805; the file 85.360, 85.495,
136.120 on each side). The new faces lie within 0.001 mm of the file's;
the file's patch lies up to 0.067 mm from ours, inside it (its cross
curves are not circles; OCCT's is the G1 Coons filling between the same
boundaries, which lie within 0.005 mm of the file's).

The lab's shared set against the chain without the patch (353 cases, 6
differ): the two cases of this design (4928-fillet-fold-at-a-tight-edge-bend
and 4995-fold-trimmed-at-a-tight-bend-of-a-closed-chain, as above; the new
faces' distance to the file's was 0.147 mm and the file's to them 0.234
before); 4024-web-tips-and-cut-rim-across-a-junction-sliver, whose cut rim
rounded with 0.8 along its tube's chain (`f4_e21_08`, a closed chain that
built with a self-intersecting wire) is now valid (not compared with the
file's; its other two variants still fail as before); and three
differences that are not the patch's: 3638-offset-arc-join-volume (its
edges in another order, the run-to-run variation noted under 2770 and
4548), 4864-frame-corner-cap-split-at-a-seam-past-the-tip (an `exit 0`
line, as under 4863) and 4990-gusset-wall-foot-and-chamfer-rounding-against-the-file
(its timings). The synthetic lens case is the same with and without the
patch. A closed chain whose computation at its folds would have broken
it (4024's `f4_all` and `f4_e21_1` built invalid in an earlier round that
let 2228's pass for failing stripes reach closed chains) stays as it was.
The two changed files compile cleanly with GCC 13 (`-std=c++17 -Wall
-Wextra -fsyntax-only` in the Ubuntu 24.04 build root, the chain with 4863
and this patch applied). OCCT's own blend and chamfer groups (754 cases)
against the chain without the patch: 670 the same, 37 failing in both, 47
skipped, none fixed, broken or changed.

Refreshed on dev's chain of 15.12.2026 (4931, 5029, 4923, 5016 and 4980
added before it, 4585 and 4650 changed): three of its lines in
PerformSetOfKGen's reprocessing of twisted pieces fitted beside 4867's
point where the traces cross (`aSharpUV`); the rest applies as it was. The
whole chain applies in order on clean OCCT 8.0.1, and the two changed files
compile cleanly with GCC 13 as above. 4867's pivot's fan
(`ChFi3d_PivotFan`) now comes right after this patch's side on the same
path; it takes only neighbours that are cylinders about axes through the
pivot, which the rolling-ball pieces of this case are not, so the filling
stays as above. The lab case and the shared set were not run again on
that chain (the results above are from the chain before the refresh).

## 5052

[5052-shapeupgrade-unifysamedomain-group-given-up-keeps-its-edge-curves.patch](../opencascade/5052-shapeupgrade-unifysamedomain-group-given-up-keeps-its-edge-curves.patch)

Test: geometry/tests/port/p5052-group-given-up-keeps-its-edge-curves.cpp
(geometry.port.5052). A pillar of radius 25 from z = 24 to 65 made
upwards, its seam at +x with a flange ring (radii 20 and 25, about the
line x = 0, z = 36, from 36 off the axis to it) coming from +y, or at -x
with the flange from -y, joined non-destructively with SimplifyResult
(test_group_given_up_keeps_its_curves): valid, of the unmerged join's
volume (97856.1), the pillar's faces with their edges' curves as they
were; then the pipe of the report (radii 10 and 14, from 28 off the
axis) joined onto it: valid, of the unmerged join's volume (99714.2).
test_merge_on_its_own_keeps_its_input runs ShapeUpgrade_UnifySameDomain
on the unmerged join (the other caller: MitCad's same-surface join calls
it so): valid, its input as it was. The boundary,
test_footprint_inside_the_side: the pillar standing on z = 0, the
footprint not reaching the seam's ends, merged and valid with and
without the patch. Without the patch the joins in the two orientations
are not valid, their volumes computed as 21934.3 and 23792.4, and the
merge alone leaves its input with the seam's curves swapped. The same
pillar and flange in MitCad's boolean: test_input_check.cpp,
test_merge_gives_up_seam_faces_as_they_were (geometry.suite.input_check).

How it was found (mitcad#5052, follow-up of mitcad#4925: MitCad Cloud
report #1927, Extrude from an object with Offset -8 mm To Object, Join, on
a revolved pillar with a flange as wide as it). In the OCCT lab, on the
operands MitCad dumped for the reported design (MITCAD_BOOLEAN_DUMP, the
flange's join and the reported pipe's join), traced: after each join
the merge groups the two faces of the pillar's side that meet at the
seam's vertex (25, 0, 36), the upper holding the seam from z = 36 to 65,
the lower from 24 to 36 (the flange's footprint, two ellipses of two
cylinders of one radius, meets the seam line there); building the merged
face's wire, ReconstructMissedSeam swaps the upper seam's p-curves at
u = 2π, the wire runs up it to (25, 0, 65), no edge goes on from there,
and the group is given up with the curves swapped. After the flange's
join that left the result valid; after the pipe's join the result was
not valid (volume 68591.6 instead of 144513) and its target with it, and
MitCad's boolean made the join again without the merge (mitcad#4925).
With the patch the pipe's join is valid with the unmerged join's volume
and its target as it was; the merge's other joins are kept. So the merge
that broke the reported design was the one after the boolean, not the
same-surface join after it.

In the OCCT lab (case 5052-flange-pipe-seam-merge: the reported operands
and the bodies of the port test) the shared set (361 cases) against the
chain without the patch differs in 5052 itself and in
3638-offset-arc-join-volume (the run-to-run variation noted under 2770
and 4548).

In the six other orientations of the pillar and the flange (the pillar
made downwards, or the flange from the other side) the merge does not
give the group up but merges the two faces into one face that is not
closed (BRepCheck_UnorientableShape, 8 faces instead of 9); the patch
does not change that. Port patch 5092 gives that group up too (section
5092).

## 5092

[5092-shapeupgrade-unifysamedomain-side-faces-meeting-at-a-seam-vertex.patch](../opencascade/5092-shapeupgrade-unifysamedomain-side-faces-meeting-at-a-seam-vertex.patch)

Test: geometry/tests/port/p5092-side-faces-meeting-at-a-seam-vertex.cpp
(geometry.port.5092). The pillar and the flange ring of port patch 5052
(radius 25 from z = 24 to 65; radii 20 and 25 about the line x = 0,
z = 36, from 36 off the axis to it) in the eight orientations: the pillar
made upwards or downwards, its seam at +x or -x, the flange from +y or
-y. test_eight_orientations_joined joins the flange non-destructively
with SimplifyResult: each join valid, of the unmerged join's volume
(97856.1), the pillar's side in as many faces as the unmerged join leaves
(the group of its two faces given up), the pillar valid with its edges'
curves as they were; then the pipe of the report (radii 10 and 14, from
28 off the axis) joined onto it: valid, of the unmerged join's volume.
test_merge_on_its_own runs ShapeUpgrade_UnifySameDomain on the unmerged
join in the eight orientations: valid, of its volume, the side's faces as
they were, its input as it was. Without the patch six orientations (all
but the pillar made upwards with its seam at +x and the flange from +y,
or at -x with it from -y, which patch 5052 covers) give a join that is
not valid: 8 faces instead of 9, BRepCheck_UnorientableShape on the
shell, BRepCheck_NotClosed (or BadOrientationOfSubshape) on the merged
side face; the merge alone the same.

How it was found (mitcad#5092, follow-up of mitcad#5052). In the OCCT lab,
the merge's wire building traced for the pillar made upwards with its
seam at +x and the flange from -y: the group is the corner piece of the
side under the flange's footprint (u from 5.78 to 2π, below the lower
ellipse) and the rest of the side; the seam below the vertex (25, 0, 36)
is shared by the two, the seam above it bounds the rest on both sides,
and both are removed edges. The wire is built without a fault: along the
footprint's upper edge to the vertex at (2π, 12), down the footprint's
lower edge into the corner piece, along the foot to (2π, 0), up the lower
seam to the vertex again at (2π, 12), on up the upper seam (both seams
put back by ReconstructMissedSeam), over the top, down both seams at
u = 0, along the foot and round the footprint back to its start. One new
face, closed in 2D, its wire reaching the vertex twice at one point.
BRepCheck's closure check explores it with
BRepTools_WireExplorer, which at the vertex takes the edge turning
nearest back along the one it came by: coming down the footprint's upper
edge it goes on up the seam, closes the loop round the rest of the side,
and never reaches the corner piece's loop (8 of the wire's 11 edges
found): not closed. The face with its seam from the foot to the top is
pinched to that point and cannot be one wire a wire explorer follows
round; two outer wires in one face, or a face reaching over more than the
period without the lower seam, were not taken (the first is not a face
the mesher and the outer-wire search take as one region; the second
would change which seam pieces the side keeps). The group is given up,
as patch 5052 does for the other two orientations, so all eight leave the
side as the join made it. Only where the explorer does not follow the
wire round (IsFollowedRound): a pinched wire it does follow round, the
boss's side of mitcad#3897 through the point where a notch's ellipse
meets the boss's rim, still makes its face (a first version that gave
every pinched wire along a seam up kept that boss's side as two faces in
the lab's case 3897-mirror-of-a-boss-notched-to-its-rim).

In the OCCT lab (case 5092-pillar-side-pinched-at-seam-vertex: the
eight orientations joined with and without the merge, the pipe joined
onto each, and the merge alone; without the patch 18 of its results not
valid, with it all 48 valid, every join of the unmerged join's volume)
the shared set (369 cases) against the chain without the patch differs
in 5092 itself, in 3638-offset-arc-join-volume (the run-to-run order of
its edges noted under 2770, 4548 and 5052) and in the timings of
4990-gusset-wall-foot-and-chamfer-rounding-against-the-file. OCCT's
heal and offset groups against the same chain: none fixed, none broken,
2329 the same, 172 failing on both, one marked random
(offset/compshape/A3).

## 4864

[4864-chfi3d-onsame-end-cut-where-its-contact-ends-past-the-prolonged-edge.patch](../opencascade/4864-chfi3d-onsame-end-cut-where-its-contact-ends-past-the-prolonged-edge.patch)

Test: geometry/tests/port/p4864-frame-corner-cap-split-at-a-seam-past-the-tip.cpp
(ctest geometry.port.4864), OCCT alone (mitcad#4864): the frame corner of
port patches 4512 and 4821 built as mitcad#4570's synthetic corner (the
rod and the flats 4e-4 rad off the axis of symmetry, the first tube
starting 0.01 along its axis), the tubes' seams 0.0257 rad and the bores'
0.124 rad before the line that faces the rod's axis. One tube's seam ends
on its edge with the third tube 0.0108 from the rod's tip. Each of the
three chains of edges between two tubes rounded alone with 2: valid, one
solid, one face more, 57.0 to 57.8 mm3 added (57.4 in the OCCT lab).
Without the patch the chain between the other two tubes is not valid (16
faces, two of them with wires crossing themselves, -304.4 mm3): its end
past the tip is the third tube's OnSame end across the tip's face, the
prolonged edge is the 0.0108 piece, and the opposite contact ends on the
edge past the seam's end; the corner built a curve from the tip's vertex
to the contact's end over both edges, and the cap, split at the third
tube's seam, left its flag set, so its two pieces were put on the third
tube a second time, the other way, and on the opposite tube.

In the OCCT lab on dev's chain with port patches 4570 and 4821 (14.12.2026),
lab case `4864-frame-corner-cap-split-at-a-seam-past-the-tip`: each chain
alone valid, 14 faces, 57.4 mm3 added, with MitCad's contours
(mitcadblend) and OCCT's (blend); before, one chain not valid as above,
the same with the corner placed at the stored body's corner and with the
tubes as trimmed (closed, not periodic) cylinders (mitcad#4570's breps).
With only the flag reset the chain had 14 faces and 57.4 mm3 but its two
faces' wires still crossed themselves (the curve over the two edges). The
three chains together with the seams at 0.0257 rad still fail as overlapping
blends (mitcad#4821's follow-up, unchanged); with the seams turned away
(lab case `4821-three-roundings-meeting-past-a-consumed-tip`) as before.
Of the lab's shared set (328 cases) 2 differ from the chain without the
patch: `3638-offset-arc-join-volume` (the same edge lengths in another
order, an offset the patch does not reach) and
`4147-cross-cylinder-junction-ending-on-a-rounded-rim` (the same results,
the reference's log holding its exit line twice). OCCT's own blend and
chamfer groups (754 cases) give the same results as without the patch (670
the same, 37 failing on both, 47 skipped). The patch comes after 4024 and
4431 in the chain; neither touches the file it changes
(ChFi3d_Builder_C1.cxx).

## 5081

[5081-chfi3d-overflow-start-where-the-ball-rides-on-the-far-edge-at-the-ledges-length.patch](../opencascade/5081-chfi3d-overflow-start-where-the-ball-rides-on-the-far-edge-at-the-ledges-length.patch)

Test: geometry/tests/port/p5081-ledge-far-edge-ride-at-its-length.cpp
(ctest geometry.port.5081), a block 20 x 34 x 16 with a pocket (x -1 to
14.4, y -1 to 36, z 1.6 up) that leaves a wall at x = 14.4, and a ledge 2
wide (x 12.4 to 14.4), 1 long (y 25 to 26) and 3 high (z 1.6 to 4.6)
against the wall. The ledge's top edge along the wall rounded with 2.9,
3.0 and 3.1 (test_ledge_far_edge_ride_at_its_length): the contact on the
ledge's top would lie past its far edge, so the ball rides on that edge
(patch 0011's edge overflow), the top vanishes. Each result valid, 12
faces (as the body), no face left in the top's plane, tolerances 1.5e-7,
and the volume added equal to the section between the wall, the top and
the ball, 2h - (integral of sqrt(R^2 - t^2) over t from -R to 2 - R) with
h = sqrt(4R - 4), times the ledge's length 1 (1.47590, 1.53175 and
1.58590; the same to 1e-5 in the OCCT lab, also 1.23186 at 2.5). Without
the patch 3.0 fails ("faulty contour", status 2), 2.9 and 3.1 build.

How it was found (mitcad#5081, follow-up of mitcad#5029, whose pocket
corner and cap failed at 3.0 in the same way). StartSolOverflow, at each
place along the spine: the section on the two faces' surfaces puts the
top's contact past the far edge, so the top's side goes on across it to
the ledge's front (parallel to the wall: no section) and across the
front's foot to the pocket's floor. The ball in the corner of the floor
and the wall cuts into the faces passed (the top and the front, 1 from its
centre), so it is not taken and the top's side rolls on the far edge (the
cliff it crossed). But each section whose contact lies in its face, IN or
ON, sets that side's start point: at R = 3, the ledge's height, the corner
ball touches the wall at z = 4.6, exactly on the rounded edge, ON the wall,
and the wall's start point moved from 4.6 + R up the wall (the contact of
the first section, near the riding ball's 4.6 + sqrt(4R - 4)) onto the
edge. A temporary trace in the lab showed it at every place tried (the
wall's start point moved from 6 above the wall's foot to 3); the walk on
the far edge found no section from there. At 2.9 the corner ball's contact lies
below the edge, outside the wall, and the earlier contact was kept; at 3.1
0.1 above it, close enough for the walk. Now, where the ball reached is
not taken and a side rolls on the edge it crossed, the other side starts
from its contact before that section.

In the OCCT lab (case 5081-ledge-far-edge-ride-at-its-length, the body of
the test at 2.5, 2.9, 3.0 and 3.1) the patch switched off in the same build
fails at 3.0 and builds 2.9 and 3.1; with it all four are valid. Of the
lab's shared set (368 cases) nothing else differs but
3638-offset-arc-join-volume (the run-to-run variation noted under 2770
and 4548) and a timing line of 4990 (26 more cases first showed up as
differing because the shared reference's logs were being rewritten by
another slot of the same chain; compared again after, line by line, they
are the same). OCCT's blend group against the chain without the patch:
431 same, 15 failing in both, 29 skipped, nothing changed.

Run again after patches 5029, 4923 and 5016 joined the chain before it:
the same, and with patch 5029 in, mitcad#5029's synthetic cap in a pocket
corner (patch 5029's test body) rounded with 3.0, the cap's height, both
its chain and its line alone: without the patch no start, with it valid,
14 faces (the body 13), 3.3671 added, as patch 5029's integral gives
(3.3670510). The test's second part (test_cap_in_a_pocket_corner_at_the_caps_height)
checks it; lab case 5081-cap-in-a-pocket-corner-at-the-caps-height. Of the
shared set (370 cases) only those two cases and 3638-offset-arc-join-volume
differ; the blend group: 431 same, 15 failing in both, 29 skipped, nothing
changed.

## 4421

[4421-chfi3d-rounding-rolled-on-a-rim-over-a-strip-ending-in-points.patch](../opencascade/4421-chfi3d-rounding-rolled-on-a-rim-over-a-strip-ending-in-points.patch)

Test: geometry/tests/port/p4421-rounding-rolled-on-a-rim-closed-by-the-face-beyond.cpp
(ctest geometry.port.4421), OCCT alone: a hexagonal nut (across flats 8,
z 0..1) widening above z = 1 in six sloped faces (apothem 4 at z = 1 to 8
at z = 4, trimmed by the cylinder of 8.5) under a disc of radius 8.5
(z 4..6), the sloped faces' corner edges rounded with 6: the disc's
underside keeps six lens-shaped strips (at most 0.5 wide) ending in points
on the rim. Each strip's inner outline rounded with 5 as MitCad rounds
(contours stopped at turns, carried across notches): one strip, then all
six, one valid solid of 29 and 39 faces, 0.4005 and 2.4031 added within
1e-3. The before/after proof (`tools/occt-port-proof.py 4421`) is still to
run.

In the OCCT lab (volumes at precision 1e-9): case 4421-nut-ring-rolls-on-rim
(the test's body in DRAW, `mitcadblend` 5): before, one invalid solid (one
strip 30 faces, 2.999 taken away; all six 45 faces, 17.888 taken away);
with the patch valid, 29 and 39 faces, 0.400524 and 2.403141 added. Case
4421-file-state-rim-rounding (the stored design's own body before the
rounding and after it, 2.40322 added, 41 faces): before invalid even
after MitCad's widening of inherited edge tolerances (all six 42 faces,
2.190 taken away); with the patch 41 faces, 2.403144 added, valid after
the widening (the body's inherited rounding edges lie 2.61e-4 off their
faces against their tolerance 2.57e-4, as in the stored body). Case
4421-replay-state-rim-rounding (the import's replayed body before the
rounding, its rim split 0.05 short of each tip, the disc's seam through
one tip): before invalid; with the patch valid as built, 31 and 41 faces,
0.400524 and 2.403143 added, its largest tolerance 1.2e-4, the stored
body less it and it less the stored body empty. On that result the
design's next rounding (2.3 along the rim's remaining 18 edges) builds,
valid, 66 faces; it failed ("Failed to find face" at a section's end)
while the end was the blend's last section itself, which lies up to
6.6e-3 off the disc's side, and its edges carried that tolerance.

Two limits came from the bundle check (cli.dressup_blend_remnants_reported
and geometry.fillet_lens_overflow failed with the first version). The end
is left when another stripe ends at another vertex of the same three
faces: those are the two ends of one blend running on over a corner of B,
which the join across corners makes (the lens test's roundings joined
across a corner). It is also left unless every piece of the stripe rolls
on an edge of Fref: in the reported design a rounding of 20 along a plane
ran with its contact on the plane and met the plane's rim (an edge of 0.4
to a cylinder of 20) only at its last 0.3 before the vertex. Closing it
there gave an invalid body. Case 4421-tetra-rim-rounding (that body and
the rounding's six edges, `mitcadblend` 20): with the first version edge 1
alone 54773.6 taken away and edge 3 alone 28644.2, both invalid; now
each edge and all six fail as without the patch, and MitCad rounds
the design by its other route as before (its roundings F79, F91 and F93
ok, F91 in 5.0 s). In the nut every piece of each stripe rolls on the
rim; the three nut cases and the design's import (all three copies 15 of
15 parametric, replay within 0.0042 % of the stored volume) are
unchanged. Of the lab's shared set then (336 cases) 7 differ: the three
nut cases, 3638-offset-arc-join-volume and 4372-round-top-notch-open (as
above), and two offset cases with no rounding whose exceptions change
places from run to run (4644-several-growths-checked-and-offset,
4661-half-torus-holes-shell-bodies-offset-30-times).
Of the lab's shared set (275 cases) 4 differ: these three and
3638-offset-arc-join-volume (its edge order varies from run to run; in an
earlier run also 4372-round-top-notch-open, an invalid result whose volume
varies from run to run on one build: 10737.32, .39 and .46).
OCCT's blend and chamfer groups against the chain without the patch (754
cases): nothing fixed, broken or changed (670 the same, 37 failing in
both, 47 skipped).

## 4993

[4993-chfi3d-onsame-crossing-with-a-prolonged-edge-stored-trimmed.patch](../opencascade/4993-chfi3d-onsame-crossing-with-a-prolonged-edge-stored-trimmed.patch)

Test: the import's `f3d.sweep_carried` (item 143 of `db73863f`, a rounding
of 0.5 round a thread's chamfer cone: parametric and verified, its inputs
read, without a retry), and the OCCT lab's case
`4993-thread-cone-trimmed-circle` (that item's input body, the five edges
rounded with 0.5 together, the first alone and the two that reach the
root: each valid, 51 faces; before the patch a self-intersecting wire on
the thread's root). No synthetic port test: the case needs an OnSame end
whose opposite contact crosses the prolonged edge past that edge's end,
the edge's curve stored trimmed, and the cap leaving the edge
tangentially. No synthetic body of that kind has been built yet.

Patch 0910 takes the opposite contact's crossing with the prolonged edge
itself, its curve unbounded, where the contact's point on the face at the
end lies within the tolerance of that curve. An edge whose curve is stored
as a trimmed curve of its range (here the thread root's edge with the
chamfer cone, a circle as `Geom_TrimmedCurve` from 0 to 1.225, the corner
1.09 rad past its end) had no point there: the projection found none, the
corner kept the contact curve's point 3.4e-6 off the circle, and the cap
from it crossed the circle 0.045 mm from the corner. With the basis curves
(the 3d curve's and the curve on the face, same parameters) the corner is
on the circle, the cap's end is moved 4.5e-5 onto it
(`ChFi3d_CapFromPoint`), and the rounding is valid.

The lab's shared set (377 cases, against the dev chain without the patch,
15.12.2026): besides this case, 3638-offset-arc-join-volume (its edges of
equal lengths in another order, as from run to run), 4864-frame-corner-cap-
split-at-a-seam-past-the-tip (the reference's log with its exit line twice,
the results the same) and 4990-gusset-wall-foot-and-chamfer-rounding-
against-the-file (its seconds) differ; no result changed. OCCT's blend and
chamfer groups against the chain without the patch: none fixed, broken or
changed (670 the same, 37 failing in both, 47 skipped).

## 4932

Test: `geometry.taper_vanishing_arc` exercises the taper where the boundary
scan exceeds the range of its integer grid indices. The tangent branch
keeps the existing intersection roots when the grid cannot be represented.

## 4933

Test: On arm64 macOS, `geometry.port.1210` checks the slot-mouth fillet and
`geometry.port.4657` checks the rounded offsets of curved and spline caps.
`geometry.drawing`, `geometry.fillet_crest_corners`,
`geometry.flex_route` and `geometry.port.1810` cover regressions observed
when contraction was disabled in all toolkits. `geometry.port.4372` and
`geometry.pipe_folds` check spline-extrusion thickness and the separation
of faces in the folded pipe. The macOS change limits TKGeomAlgo flags to
the face-intersection packages and TKMath flags to BoorScheme.
