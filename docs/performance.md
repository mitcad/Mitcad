<!-- SPDX-License-Identifier: MIT -->
# Import performance of large designs (mitcad#119)

This page records where the `.f3d` import of a large design spends its time
and memory, which ideas were measured, which were implemented, and which are
left for tickets of their own. The reference is one design of the private
backup corpus, content id `0b758b01` (256 timeline items, a 25 MB file,
stored bodies of 14 662 and 23 430 faces, 149 history states). All numbers
are from the release build (`RelWithDebInfo`) with `--time-limit 300` on a
32-core Linux workstation shared with other jobs (load average 5–19 during
the runs, so single timings vary by about ±15 %).

## Result on the reference design

| | before | after |
|---|---|---|
| 8 threads, wall (paired runs) | 149 s | 82 s |
| 6 threads, wall (traced runs) | 167 s | 89 s |
| 1 thread, wall (paired runs) | 301 s | 169 s |
| 1 thread, wall (quieter machine) | 267 s | 159 s |
| peak resident memory, 8 / 6 / 1 threads | 3.6 / 3.6 / 2.7 GB | 3.6 / 3.7 / 2.6 GB |
| items parametric / fallback / skipped | 218 / 16 / 22 | 218 / 16 / 22 |

The reports with one thread are byte for byte the same before and after;
with six and eight threads the outcomes, inputs read and final bodies are
the same. (One thread and several differ, before as after, in the notes of
two sketches and a body's volume in the 11th digit: see *Not the same with
threads* below.)

Time per item type, six threads (seconds of the replay; reading the file
comes before it):

| | before | after |
|---|---|---|
| reading: inputs found / bodies converted (in parallel) | 20.9 / 15.0 | 13.4 / 13.4 |
| sketches (75) | 35.2 | 9.3 |
| fillets (45) | 33.7 | 21.9 |
| extrusions (71) | 30.7 | 16.3 |
| base features (4; the first builds the two large bodies) | 30.2 | 13.8 |
| rectangular patterns (3) | 5.5 | 6.7 |
| replay in all | 142.7 | 71.7 |

## Where the time went (profile before the changes)

Stack samples of every thread (gdb, every one or two seconds) and flat
`perf` samples, with the import's own trace (`MITCAD_IMPORT_TRACE`):

- **The first item, 30 s:** building and healing the two large stored
  bodies (ShapeFix, 6 and 7 s on two threads), then OCCT's checker on the
  23 430-face body for 21 s on one thread: its shell orientation check
  searched each face for each of its edges (9.6 s for a shell whose two
  plates hold 23 428 edges each) and the wire classification of the two
  plates compared 8.6 million pairs of their 2 929 holes (3.5 s each).
- **Lookups of a face through a point, 18 % of the replay:** an extrusion up
  to a face, a sketch plane, a face reference measured the point's distance
  from every face of every body (`BRepExtrema_DistShapeShape` per face).
- **Sketches with linked curves, 35 s:** every linked curve was fitted to
  the projection of every edge near the sketch (115 000 edges, 74 000
  projected per sketch), and every edge was projected again for each sketch.
- **Fillet edge lookups:** the edges of every body were measured again for
  each rounding, because the import kept the edges of 16 bodies and each
  lookup read more bodies than that.
- **Counting a body's faces** mapped all faces of the shape again (10 % of
  the replay thread on the large bodies).
- **Reading:** a third of the time of finding the inputs and converting the
  bodies was the standard library's keyed hash of entity indices; the seams
  of sketch circles named history states one extrusion at a time at the end.
- **Fallbacks:** a base feature writes its bodies as B-rep data and reads
  them again (brep data, import_brep and naming 40 000 faces, about 2 s for
  the two large bodies), also when a retry on the exact state replaces bodies
  the replay already has (`fallback_to_as` with `all`): about 10 s in all.
  (Since mitcad#244 the base feature adopts the stored shape instead of
  reading its data back.)
- Booleans on the large bodies: about 7 s; OCCT's optimal box (particle
  swarm on torus faces) a fifth of the CPU, but on idle cores.

## Changes (implemented)

- OCCT port patches **0120** (wire boxes of circles and ellipses whose edge
  ranges pass their parameters by a rounding error) and **0121** (the
  shell's orientation check lists each large face's edge orientations once):
  the checker on the 23 430-face body 14.4 s → 2.1 s, statuses unchanged
  (`geometry/tests/test_large_bodies.cpp`, and the
  [port's notes on 0120 and 0121](../third_party/vcpkg-ports/docs/repeated-work.md#0120-and-0121-the-checker-on-bodies-with-thousands-of-holes)).
- A shape keeps its edges' middles and curves and a box per face
  (`Kernel::face_boxes`); lookups through a point pass over faces whose box
  lies farther than the tolerance.
- The import keeps body edges within a budget of edges (2 million) instead
  of 16 bodies.
- Sketch snaps and the projection rule's sources project only edges whose
  projected reach comes near a linked curve, each once
  (`core/import-replay/src/snap.rs`, `Projector`).
- A body's face count comes from the shape's own face map.
- The `.f3d` reader keys views, seen sets and entity maps with a quick
  integer hash (`core/asm/src/ids.rs`), finds a record's base type once, and
  works out circle seams for several extrusions at a time with threads.

## The ticket's ideas

| Idea | Status |
|---|---|
| Per-phase and per-item profile, OCCT share | Done (above). `perf` call graphs do not unwind on this machine's perf; flat `perf` plus gdb stack samples. |
| Memory: copies of bodies | Measured: peak 3.6 GB at 8 threads (the ticket's 9.4 GB predates #121's changes); history states keep distinct bodies only. Base features copied stored bodies through B-rep data; since mitcad#244 they share the stored body's B-rep (peak 3.5 → 2.9 GB at 8 threads, 2.5 → 1.9 GB at 1). |
| Faces grouped by surface | Planes per body version existed (#103); sketch planes are no longer a hotspot. Not needed. |
| Spatial index of face boxes | Implemented as per-shape face boxes for point lookups (extrusions 30.7 → 16.3 s). Edge matching by middle is not a hotspot now. |
| Per-group mass properties, divergence theorem | Measuring a body is on all cores and once per shape; under 3 % of wall. Not applicable now. |
| Incremental properties and comparison | The checker already checks only changed faces after booleans (#121); comparisons are cheap. Not applicable. |
| Lazy history bodies, cheap invariants first | Exist (bodies built on demand and ahead; Sig distances; extrusions that cannot change the volume are skipped). |
| Skip candidates by invariants | Exists; not a hotspot. |
| Local operations on a region | Exists for modelled threads. Booleans: examined in mitcad#247, not applicable (*Booleans* below). |
| Reuse between items by geometric hash | Results are cached by definition; nothing measured worth more. |
| Quadratic OCCT algorithms | Found and patched: wire classification boxes (0120) and shell orientation (0121); avoided per-face `BRepExtrema_DistShapeShape` by boxes. Upstream reports: follow-up. |
| Boolean options (OBB, fuzzy, glue, parallel) | Examined in mitcad#247: nothing to gain without changing results (*Booleans* below). |
| Validity and healing cached per shape | Exist (`checked_valid`, healed faces reused between states). |
| Adopt the file's bodies | Fallbacks do. Since mitcad#244 without a B-rep round trip: a base feature adopts the stored shape with its measures (`Kernel::adopt_shape`), the same reports, 170 → 156 s with 1 thread and 86 → 76 s with 8. The retry that replaces bodies the replay already has is left (it would change the report's names). |
| Stream the decoder and the replay | Reading (13 s at 6 threads) and the first bodies' healing (13 s) were sequential; since mitcad#245 the first state's large bodies are healed while the rest is read (*Healing while reading* below). |
| Process-level parallelism | Not applicable: one component, one dependent chain (#103's analysis). |
| GPU or SIMD | Not applicable: numeric integrals are not where the time goes. |
| Exact formulas for analytic faces | Not applicable now (see mass properties); a plane's centroid of a face with thousands of holes costs 3.5 s once per body version (`face_plane`): minor follow-up. |
| Matching faces by invariant signatures | Healed faces are matched by content hashes (#121); replay and history by signatures. Nothing to add. |

## Booleans (mitcad#247)

`MITCAD_BOOLEAN_TRACE=1` prints a line per boolean on standard error: the
operands' face counts and the time of each phase of `run_operation`
(`geometry/src/boolean.cpp`: copy, far features, OCCT's boolean, face
merge, naming, checker, holes put back) and of the whole call. Where
OCCT's boolean took a second or more, the line also gives its own steps by
their time, and `MITCAD_BOOLEAN_TRACE=steps` prints each phase and step at
once (mitcad#6179). Since
mitcad#855 each line also says what the checker saw after the face
merge: `checked=<n>-faces` (and `+<m>-solids`, solids of several shells
checked as solids) where only the changed faces were checked, or
`checked=whole-<reason>` with the reason the whole result was
(`unchecked-target`: a target the checker had not found valid;
`not-solids`, `solid-not-of-shells`, `no-shells`, `face-not-oriented`,
`face-twice`, `edge-not-oriented`, `free-edge`, `non-manifold-edge`,
`edge-uses-one-way`, `shell-not-connected`, `most-faces-changed`). Patterns
of features add `boolean-trace: pattern <uid> …` lines about their runs
of features in one boolean: `no run at <feature>/<place>: <why>`, `run
from … ends before …: <why>` (another body or operation, copies near
another feature's, or `face <i> of <body>, near its copies and those of
<feature>/<place>, may split`: foreseen from the face boxes), `run kept:
…` and `run not kept: …: <why>; the pattern goes on one place by one` (no
body reached, a new body, a feature's copies missing from the result, or
a face split near several features' copies, with its name). A place of a
pattern applied on its own adds a line as each of its steps ends, with
its seconds since the step before (mitcad#3628: a pattern of holes on a
body of thousands of faces): `boolean-trace: pattern <uid> place
<feature>: <step> <s> s`, the steps `tool` (the feature's tool and the
bodies it acts on), `copies` (the copies made and those that reach a
body kept), `crossings` (whether free-form copies cross free-form
faces and go one by one), `union`, `operation` and `sources`; a step
whose line does not come is where the time goes. On the
reference design with one thread (release build, after
#243):

- 216 boolean calls (230 operations with the reruns without the face
  merge) take 18.7 s of a 161 s import; OCCT's boolean itself 11.1 s,
  the checker on the changed faces 1.7 s, the face merge 1.2 s, copies,
  far features and naming under 0.6 s.
- **No boolean takes a large body.** The largest target has 1 638 faces;
  the stored bodies of 14 662 and 23 430 faces are built, healed and
  compared, but no cut or join of the replay works on them any more
  (#119's "booleans on the large bodies, ~7 s" came before its own and
  #243's changes). Most cuts are of tools of 6–27 faces on bodies of
  about 1 300 faces with 170–320 holes taken out (far features already
  in place), 0.1–0.2 s each.
- The four slowest are a rectangular pattern's joins: 765 to 5 346 tool
  faces (up to 1 071 copies) into a body of 29 faces, 5.7 s together
  (2.3 s for the largest in OCCT's boolean alone).

What was tried, on the operands of the slowest operations written out
and run again alone (results compared as BRep text):

- **Oriented boxes** (`SetUseOBB`): the same result here, but no
  quicker (2.51 s against 2.35 s on the largest join; the copies and
  faces are axis-aligned, so the oriented boxes reject nothing the plain
  ones do not). Already known to change a corpus result (a hole cut kept
  an extra edge): not used.
- **Parallel mode** (`SetRunParallel`): already on; the same result as
  serial (3.9 s serial against 2.3 s on the largest join).
- **Glue options**: they assume the operands only share coinciding faces
  and never cross; the cuts and joins here cross, so a glue option would
  not be exact. Not used.
- **Several bodies cut at once** (mitcad#8151): a cut or an intersection of
  several targets (`boolean_as_given`) works on the targets whose boxes meet
  the tool's beside each other, on OCCT's threads, each as an operation of
  its own with its own trace line (`whole-cut targets=1`); before, a cut
  through a pattern's 63 rings made 63 booleans one after another. Pieces,
  names, order and the first error are those of the targets taken in turn.
  A cut with a scope (an extrusion's Affected components, `CutScope::apply`)
  hands the bodies of a component it reaches over in one call too
  (`Kernel::cut_at_once`); it cuts them one by one only where that call
  fails, to tell which body does.
- **Local booleans** (only the faces near the tool, as for modelled
  threads, `local_boolean.hpp`): its shell is the far faces in the
  body's order followed by the kept pieces, not the order OCCT's boolean
  assembles. A body's volume, centre and reference point are sums over
  its faces and vertices in their order, so another order changes the
  volumes in the last digits, and the reports print the differences to
  the history in full. Making the order OCCT's would mean rebuilding its
  shell assembly. On the design's cuts the local path does not even
  apply (tools of several solids), and the ordinary boolean it falls
  back to, without the face merge, already gives other faces (1 390
  faces with 2 477 edges against 2 475, 6 at the same index). With no
  boolean on a large body on this design there is nothing for it to win
  either: kept global.
- Where the merge broke a result, the operation was made a second time
  without it (0.6 s on the reference design in all), since the merge writes
  into the edges its result shares with the first one. Since W-367 the merge
  is undone instead: `KeepingOperation::simplify_result` first records each
  edge's curves, their ranges and tolerance and each vertex's tolerance
  (`detail::UnmergedCurves`, what the unions do since mitcad#7449) and the
  operation's history, and `undo_simplify` puts them back; the steps after
  the merge then run on the result as the operation made it, and the trace
  says `the merge broke the result: taken as the operation made it`. Only
  where the checker refuses that result too is the operation made once more
  (`made again without the merge`). Before the merge is undone the trace
  names the merged faces the checker refuses, the faces each was made of and
  whether their surfaces close (`boolean-trace: broken merge: …`).
  The flat wrapped tube cut by its copy was made twice for this in K56.2,
  21.8 s of the cut's 43.5: arcs of an opening over a seam at which the
  side's ends lie 0.00001 mm apart, made one edge. Such edges now stay in
  pieces (`vertices kept beside open seams=<n>`), but the merge still breaks
  that cut in one face, in both orders (K67's trace): beside two slivers at a
  tube's end an opening 0.0018 mm wide touches the border at one point, and
  the merged face has it as a wire of its own there. The merge is undone, and
  the cut takes 23.6 s with one boolean of 21.8 s (12 bodies, 966.7285 mm3).
- A join's check (`whole_join`, its line `join-check`) took 0.6 to 1.5 s for
  joins of 1.1 to 2.8 s where a loop is swept onto a coil of 46.5 turns
  (W-707, K98.2): few faces, but long free-form ones. Where the check refuses
  the join, three more unions follow, 6 to 12 s in all. A body of many faces
  was not measured.

## Healing while reading (mitcad#245)

The first item of the reference design is a base feature with the two
large stored bodies; its history state is the large blob's oldest state
with bodies. Reading took 15.5 s with eight threads (four finding the
inputs, four converting the bodies), and the first item then waited
21 s for the two bodies' healing. Now the conversion of each history blob
converts its oldest state with bodies first, and heals its bodies of
1 000 faces or more on threads taken from the converting ones (at most
half of them; `mitcad_import::Share`, `in_order_sharing`) while the rest
of the file is read; the bodies go to the replay as bodies built ahead
(`core/import/docs/f3d-performance.md`, *Work beside the replay*). The two bodies were
healed in 12.5 and 5.4 s beside the conversion (14.8 s), and the first
item took 1.1 s instead of 22.6 s.

| `0b758b01` | before | after |
|---|---|---|
| 8 threads, wall | 88.5 s | 61.6 s |
| 8 threads, peak resident memory | 3.02 GB | 3.12 GB |
| 1 thread, wall | 178 s | 136 s |
| 1 thread, peak resident memory | 1.97 GB | 2.01 GB |
| reports | | byte for byte the same, before and after, with 1 and 8 threads |

One paired run each (the load average 12–15 during the 8-thread runs; 14
and 4 during the 1-thread ones, whose code is the same before and after:
with one converting thread nothing is healed while reading, so that
difference is the machine's load).

## History states named once (mitcad#246)

Finding the inputs names history states (`NamedState`: the bodies, faces
and edges of a blob at a state, with their names). On the reference design
it named 135 states 234 times: an item looks in its own state for its
bodies, its fillets' faces and its edges separately, an input not found
there is looked for up to 24 states back (the states of the items before
it), and the circle seams named each extrusion's state again after the
items. A state is a function of the blob and the position alone, so a
naming can be shared without changing what is found: `NamedState` owns
its view, and the inputs keep the states last used within a size budget
(`KEPT_STATES` in `core/f3d-design/src/inputs.rs`), the circle seams take
the whole circles when the items name the state, and a fillet's face
selections name the earlier states one at a time instead of all 24 at
once.

| Budget | Namings | Peak memory, finding the inputs alone |
|---|---|---|
| before | 234 | 0.61 GB |
| none kept (only shared while in use) | 188 | 0.63 GB |
| two or three states (chosen) | 184 | 0.72 GB |
| about twelve states | 155 | 1.09 GB |
| all | 135 | 5.7 GB |

Each naming takes 0.13–0.15 s on that design (about 160 000 faces, edges
and changed entities). The 24-state look-backs make the remaining
repeats: naming each state once needs about twelve states kept, and with
threads finding the inputs runs beside the conversion of the bodies,
where the import's memory peaks: twelve states raised that peak from 3.6
to 4.1 GB, so two or three are kept. The import on the reference design
(same reports, byte for byte, with one and with eight threads):

| | before | after |
|---|---|---|
| 1 thread, wall / peak memory | 154 s / 2.59 GB | 152 s / 2.52 GB |
| 8 threads, run back to back (load average 21–27) | 110 s / 3.69 GB | 92 s / 3.48 GB |
| 8 threads, first pair (load average 6–15 before, 11–17 after) | 68 s / 3.56 GB | 88 s / 3.47 GB |

The wall times follow the machine's load (other jobs ran beside them);
the namings saved are about 6 s of one thread's work. Memory is a little
lower, as each state's lists no longer keep spare room and the fillets'
look-backs hold one state at a time.

## Not the same with threads

With threads the history's bodies are built ahead, and a body built after
another state's build of the same blob took the faces it shares with it as
healed there (#121). Which builds existed first depended on timing, so a
body could be healed as a whole in one run and from shared faces in
another, and differ by an edge (113 568 against 113 569 replay edges on the
reference design): two sketches then kept one or two more linked curves as
fixed geometry, and a final body's volume differed in the 11th digit.
Since #243 each build's base is fixed by the file (the same body in the
blob's state before), waited for or built when missing, so the reports with
one thread and with several are the same.

## A dragged Extrude's preview meshes (mitcad#635)

The ticket's synthetic fixture: a 120 x 100 x 20 mm block with 83 through
holes of 4 mm and a 20 x 10 mm boss joined on top (94 faces), built by
`test_app_view preview_meshing` through the model's commands; each sample previews a
new distance and meshes it as the preview job does. Linux workstation
(16-core desktop CPU, 32 threads), the `dev` build (OCCT's release
libraries, MitCad's own code unoptimised), not the ticket's macOS baseline.

`MITCAD_MESH_TRACE=1` before the change: all 99 faces of the result and
the tool meshed every time (the boolean's result is a copy of its operands
without triangulations: OCCT's empty copies of faces and edges drop them),
and almost all of the time in BRepMesh's face triangulation (507.8 of
527.5 ms; building its model 2.0, edges 1.5, healing 11.9, writing 3.8):
the two planes with 84 and 85 wires and about 12 000 boundary points took
504 and 487 ms each, side by side; the 83 cylinders 3 to 7 ms each. The
default (Watson) insertion of a plane's boundary points grows much faster
than linearly with them.

`test_app_view preview_meshing --compare` (n = 10, from no triangulation):

| Options | Median / p95 | Triangles |
|---|---|---|
| final: 0.01 mm, 5 degrees | 528.3 / 541.9 ms | 48 180 |
| planes through Delabella, 0.01 mm, 5 degrees | 51.6 / 57.8 ms | 48 180 (same nodes) |
| 0.02 mm, 10 degrees | 154.4 / 171.8 ms | 24 276 |
| 0.05 mm, 20 degrees | 54.1 / 59.8 ms | 12 324 |

The interactive tier is the second: no coarser display, a tenth of the
time. With the untouched faces reused (88 of 94) the preview meshes 11
faces. `--paired` (n = 20 each, interleaved, load average 10 to 17 from
other jobs): before 794 / 896 ms, the interactive preview 81 / 106 ms,
the final tier with reuse (a commit or a refinement) 713 / 863 ms; the
block without holes 1.0 / 1.2, 1.8 / 2.5 and 1.1 / 1.3 ms. An earlier
run of the old path with a load average of about 7: 531 / 588 ms.

## A dragged Extrude's provisional tool (mitcad#636)

`tools/ui-drag-proxy-test.sh`: the same block, with and without the 83
holes, a 5 mm Join of the 20 x 10 mm rectangle, then a held drag of the
distance's arrow through the X server of a hidden Xvfb display (xdotool:
180 moves 16 ms apart, a six-tick pause half-way, about 3 s), once as the
exact previews take and once with each preview held back 500 ms
(`MITCAD_TEST_RECOMPUTE_DELAY_MS=0,preview=500`, about 1 s a preview).
Linux workstation (16-core desktop CPU, 32 threads), the `dev` build
(MitCad's own code unoptimised, OCCT's release libraries), OpenGL by
Mesa's software renderer (Xvfb), 4x MSAA, scale 1; a load average of 12
to 35 from other jobs, so the counts below vary from run to run. Each
drag's line counts apart what the app got and did while the button was
held: snapped inputs, proxy updates drawn, exact previews shown, frames
submitted (`paintGL` calls, not fenced: no GPU timing).

| Drag (two runs) | Snapped inputs | Proxy updates, interval median / p95 | Exact previews, interval median / p95 | Frames |
|---|---|---|---|---|
| box | 40, 38 | 41 (67 / 82 ms), 50 (55 / 155 ms) | 14 (207 / 249 ms), 12 (208 / 333 ms) | 68, 41 |
| 83 holes | 34, 24 | 42 (63 / 145 ms), 29 (120 / 214 ms) | 8 (258 / 520 ms), 5 (548 / 861 ms) | 31, 21 |
| box, previews held 500 ms | 41, 41 | 43 (65 / 81 ms), 43 (68 / 88 ms) | 3 (1056 / 1193 ms), 3 (1131 / 1289 ms) | 48, 48 |
| 83 holes, previews held 500 ms | 23, 38 | 28 (81 / 220 ms), 40 (83 / 132 ms) | 5 (382 / 404 ms), 2 (1396 ms) | 24, 36 |

A proxy update (the stretched copy and its presentation) took 0.10 to
0.16 ms median, 0.5 ms at most; it follows every snapped input (a few more
updates than inputs: an exact preview arriving re-bases the proxy), also
while the exact preview computes. Without the delay the box's exact
previews came every 0.2 s, the perforated block's every 0.26 to 0.55 s
(the job about 0.1 s, its interactive meshing about 80 ms). On the
perforated block the frames themselves are the limit here: Mesa's
software renderer took about 67 to 85 ms a frame for its 48 000
triangles, Qt merged the mouse moves meanwhile (32 to 34 of the 180
reached the view) and so fewer inputs were snapped; the box drew a frame
in 10 to 20 ms and got 175 to 180 moves. After the release the exact
preview of the last value replaced the proxy 8 ms (box) and 351 ms (holes)
later, 1.4 to 1.5 s with the 500 ms hold. These are one machine's
software-rendered timings, not a frame rate of a GPU or of the model.

The moves that reach the handle follow the frames (mitcad#1457): beside
other UI tests and CPU load the frames took 100 to 300 ms each, and only
19 to 45 of the 180 moves arrived, one a frame (the handle's own count,
`Manipulator feedback ... moves=`); every one of them still changed the
snapped value, reached the command and was drawn by the proxy. So the
test checks that, the proxy's update time and that the arrow ends where
the pointer was released, not a number of inputs.

## Display meshing: planes through Delabella (mitcad#644)

Whether the final display tier (commit, refinement, opening a design) could
triangulate planes through Delabella as the interactive preview tier does
(mitcad#635). `mitcad-cli mesh-compare` meshes every body of a design twice,
all bodies together as the final tier does: (a) `viewMeshOptions` as it was
then (planes by the default insertion; now `defaultPlaneMeshOptions`, the
variant `default`), (b) the same with planes through Delabella
(`previewMeshOptions`, the variant `delabella`). Per face it
records the triangles, the largest distance of triangle centroids and edge
midpoints from the surface, the triangulated area against the face's own
(BRepGProp), triangles folded over others in the parameter plane, whether
the face has a triangulation, and its triangulation time on the mesher's
thread. Each meshing's copies are measured and let go before the other, so
a large design does not hold both sets of triangulations. `--summary`
totals reports by folder; `--dump` writes the faces the two disagree on as
BREP files.

The trial of 25.10.2026 (Linux workstation, release build, three designs
at a time beside other jobs, each design imported as the application
imports it, 6 GB and 20 minutes each): 1 334 of 1 392 distinct designs of
the local corpora compared (47 without bodies, 6 over the time, 4 over the
memory, 1 import that hung), 455 990 faces, 352 694 of them planes.

| group | achieved / target |
|---|---|
| faces triangulated (a) | 455 956 / 455 990 |
| faces triangulated (b) | 455 957 / 455 990 |
| planes with as many triangles in (b) | 352 672 / 352 676 |
| faces with a triangulation in (a), none in (b) | 4 / 455 990 |
| faces with a triangulation in (b), none in (a) | 5 / 455 990 |
| faces whose area is off in (b), not in (a) | 4 / 455 990 |
| faces folded or over the deviation in (b), not in (a) | 0 / 455 990 |

The planes' triangulation took 194.5 s in (a) and 35.6 s in (b) (summed
over faces); the meshing of all designs 431 s and 400 s, as the curved
faces, meshed the same way both times, take most of it. The designs with
large perforated planes gained most (9.7 s to 0.6 s, 9.5 s to 1.9 s); the
same work on curved faces varied by up to about 25 % per design between the
two runs with the load of the machine. The faces (b) does worse are few but
real: a quarter disc (Watson: 36 triangles) and a sliver left without a
triangulation, and a 0.018 mm² face that (a) leaves undrawn drawn by (b)
with 181 triangles over 11.8 mm², which nothing but the area comparison
detects. The ticket has the tables and the faces by design content id.

From 0.29.0 the final tier triangulated planes through Delabella and
checked each one (`io::MeshOptions::check_planes`): a plane left without a
triangulation, or whose triangles' area differs from the area its
boundary's discretization encloses (the outer wire's polygon less the
holes', from the edge points the mesher made, so next to no cost) by more
than 0.1 % or 0.001 mm², is triangulated again by the default insertion,
whose result stands. On the trial's faces that gives the default's
triangulation where Delabella left the quarter disc undrawn, leaves the
sliver undrawn as the default does instead of the 11.8 mm² patch, and
keeps Delabella's where it is right, also where the default had none.
`MeshReport::planes_redone` counts the planes made again
(`MITCAD_MESH_TRACE=1`: "planes redone N", and a line for each plane with
why: Delabella left none, failed, or its area is off); `mitcad-cli mesh-compare --b
checked` repeats the trial against the switched tier.

mitcad#846 put the final tier's planes back to the default insertion
(`viewMeshOptions` is `defaultPlaneMeshOptions`; the checked variant is
`checkedPlaneMeshOptions`): a large design of 7 471 faces, 6 455 of them
planes, meshed in 4.7 s with the default insertion did not end in 40
minutes with the checked Delabella, so the design could not be opened.
The checked variant stays available to `mitcad-cli mesh-compare --b
checked` until that hang is found.

## Drawing views (mitcad#962)

Adding a projected view to an assembly's drawing took about 33 s. A
drawing keeps definitions only: each view is projected by the kernel
(`Kernel::project_view`, `geometry/src/drawing.cpp`: OCCT's exact hidden
line removal, `HLRBRep_Algo`, or the polygonal one on a triangulation) and
kept in the document's projection cache by the bodies' versions and
placements and the view's direction, style and section
(`model-api/src/drawings.rs`, `view_key`), so a view whose bodies and
direction did not change is taken from the cache when the sheet is drawn
again, moved or (when exact) rescaled. The views of a sheet are worked out one after
another; `add_drawing_view` runs as a job off the UI thread, and the
`drawing` query that redraws the sheet after it runs on the UI thread and
finds the new view in the cache.

`MITCAD_DRAWING_TRACE=1` prints `drawing-trace:` lines on standard error:

- `view eye=(…) exact=1 hidden=0 smooth=0 section=0 total=… ms prepare=…
  parts=27 faces=… (planes=… analytic=… freeform=…) edges=… (conics=…
  curves=…) work=… count=… load=… update=… hide=… extract=… convert=…
  lines=… result=exact`: one per
  projection, from the kernel. `prepare` clips the parts of a section;
  `count` is the trace's own counting; `load`, `update` and `hide` are the
  exact algorithm's `Add`, `Update` and `Hide`; `extract` makes its
  compounds of visible, outline, smooth and hidden lines
  (`HLRBRep_HLRToShape`); `convert` turns their edges into drawn curves.
  The polygonal algorithm's phases are `mesh` (copies of the parts
  triangulated), `update` (`HLRBRep_PolyAlgo::Update`: the triangles
  stored and boxed), `hide` (`HLRBRep_PolyHLRToShape::Update`: the hiding
  pass, on the kernel's threads since port patch 1810, mitcad#2021),
  `extract` and `convert`. An exact projection
  that failed adds `failed=… exact-failed` before the polygonal phases.
- `project 27 bodies exact: place=… kernel=… total=… ms; bodies 0 Body1, …`:
  one per projection, from the model: the bodies placed where their
  occurrences put them, and the kernel's call.
- `views of sheet 0 of Drawing1: 4 views, 1 projected (… ms), 3 reused, 0
  not drawn, … ms`: each time a sheet's views are worked out.
- `draw sheet 0 of Drawing1 total=… ms views=… holes=… annotations=…
  title=… compose=… rest=…`: the `drawing` query's sheet.
- `add view to Drawing1 total=… ms define=… project=… place=… store=…`:
  `add_drawing_view`.

Without the variable, the application's log has one line per view whose
projection a drawing command or the redrawn sheet asked for (mitcad#1033):
`Drawing projection of view 1: 1 bodies, 2252.7 ms, projected exactly`
when the kernel projected it with the exact algorithm, `…, projected
from a triangulation` when on the quick path (or in the polygonal style),
`…, 0.0 ms, from the cache` when the projection cache had it (the `projections` of the answers, `reference/sketch-projections.md`). A user's
debug log then says whether a slow step was a projection, of how many
bodies, or something else.

Two values do more work, only to measure: `MITCAD_DRAWING_TRACE=compare`
also times the algorithm the view did not use on the same parts (`compare
polygonal …` or `compare exact …`, its lines thrown away), and
`MITCAD_DRAWING_TRACE=parts` projects each part alone with the exact
algorithm (`part <i> parts=1 faces=… … total=…`, `i` the body's index in
the `project` line), to show which bodies the time goes to. They combine
(`compare,parts`). `MITCAD_DRAWING_TRACE=exact` (mitcad#5633) projects
every view the exact algorithm takes (not one in the polygonal style or of
mesh bodies) with it where the quick path would be taken, however slow
(`quick-path-off` in the view's line): with `strokes` (`strokes,exact`),
the exact lines of a view drawn on the quick path, to set beside those of
a run without it. A quick-path view's line also gives
`open-outline-segments-seen=` (phase `open-ends`): the hidden segments of
outlines going on from where a seen one ends in the open, drawn seen where
lines along the view just beside the true outline's points on their faces,
on the side the face does not cover, meet no face in front of them
(`open-ends-outlines=`: the outline segments read;
`open-end=` notes: what was done at each such end, or why not, with
`covered(front=…,other-shape=…)` where a face other than the outline's own
lies in front of the true outline at the end itself; `open-moved=x0,y0,x1,y1`
notes, mitcad#5771: each segment drawn seen, by its ends in the view's
millimetres); the rays are cast
only from such ends, so the phase costs little on views without them. Such
a covered end is right: where two components overlap, an outline that goes
into the other component goes behind its face with no line crossing it in
the view (mitcad#5633: a housing's outline going into a neighbouring
component's round face, which lies 0.02 mm in front of it two segments
before the quick end and 2.7 mm thirteen millimetres on). OCCT's exact
algorithm changes an edge's visibility only where its projection crosses a
line of the face hiding it, and takes each piece between such crossings as
seen or hidden as a whole by one point of it, so it drew that outline on
seen behind the face (5.85 and 11.97 mm). Since mitcad#5771 the exact path
looks for such stretches after hiding (phase `inside`, notes
`inside-others-hidden=` the stretches hidden and `inside-others-tested=` the
points looked at): on each shape whose box meets another's, 32 points along
each seen piece of its lines, those inside another shape's box tested with
a line along the view toward the eye against that shape's faces (a face
met inside its boundary more than 0.01 mm in front, not along the line,
hides the point), and the stretch between the first and the last point
behind such a face hidden, its ends found by halving. A view whose shapes'
boxes meet no other's costs nothing more; the quick path is unchanged.

`MITCAD_DRAWING_TRACE=phases` (mitcad#3296) also prints a line as each
phase of a projection ends (`drawing-trace: view started`, then `drawing-trace:
view phase <phase>=<ms> ms` with the phase's notes). A projection that does
not finish (a crash in the kernel, which OCCT's handlers turn into the error
`drawing view: SIGSEGV …` without the view's own line) so shows the phase it
was in: the one after its last phase line, in the order `prepare`, `count`,
`overlaps`, `split`, then the algorithm's own (`load`, `update`, `hide`,
`inside` of the exact one; `mesh`, `update`, `outlines`, `hide`, `edges` of the quick path) and
the lines taken from it (`extract`, `contour`, `convert`).

`MITCAD_DRAWING_TRACE=strokes` (mitcad#2539) prints every line of each
view three times, `drawing-trace: stroke <stage> view=<id> seen=<0|1>
kind=<kind> source=<body index> points=x,y;…
curve=<line|arc|polyline|spline>` (the curve's kind last on the line since
mitcad#4653) in the view's millimetres:
as the kernel projected it (`kernel`), as the view shows it after its
threads, detail circle and breaks (`shown`), and as the sheet draws it at
the view's scale with its details smaller than the pen simplified
(`sheet`). A line missing on a sheet is so traced to the step that lost
it. `MITCAD_DRAWING_TRACE=drawn` (mitcad#6056) prints the `sheet` lines
alone, once for each view of a sheet drawn or exported, not each time a
command works its views out. The geometry test's probe `test_geometry_surfaces drawing
--round-outlines <file.brep> <scale>` goes on from there for a front view
at a scale: for each long round face seen from the side, its
triangulation near the outline and the stretches of its outline lines
missing from the view of all the file's solids, of its solid alone on the
polygonal path and of its solid alone exactly.

**Measured** (mitcad#962, the Windows build, a 26-body assembly with
modelled threads: 1 154 faces, 260 of them free-form, 2 816 edges): the
front, right, top and corner views took 34.9, 46.4, 20.3 and 5.3 s, of
which the exact algorithm's `Hide` 34.1, 45.8, 19.4 and 4.8 s; `Update`
0.5-0.8 s, the rest under 20 ms. Redrawing the sheet after each took
3-70 ms: every other view came from the cache. The polygonal algorithm
took 1.1-1.3 s for the same views (meshing 1.0 s of it). Alone, the
bodies with threads took 2-12 s each in the views along an axis, and
the others under 0.2 s: the hiding of the threads' helical edges and
faces is the cost.

**The quick path** (`ViewSpec::quick`, `DrawingViewSpec::quick`): a
drawing's views of bodies with free-form faces (anything but planes,
cylinders, cones, spheres and tori), or with many edges on curves other
than lines and conics against many faces (mitcad#1033, below), are
projected by the polygonal
algorithm on a triangulation within a 2000th of the view's size (the
diagonal of the bodies' box; at least the view's deflection, 0.01 mm),
its faces meshed in parallel. The algorithm's segments are joined end
to end where exactly two meet, and fitted within 1.5 times that
deviation (`geometry::fit_segments`): lines where they run straight,
arcs where at least three follow a circle (least squares, each
segment's ends' distance from the circle and the arc's sagitta over it
within the tolerance together, so a hexagon stays six lines and a short
line is not taken into the arc after it), polylines elsewhere, broken
at corners sharper than 0.6 rad.

Round edges are not fitted (mitcad#4961): each segment is traced back to
the algorithm's chord it is a piece of, and so to the edge (its index among
the loaded shapes' edges, as the outline flags of mitcad#2510 find it, also
where the algorithm has pushed the chord off its edge, mitcad#7031; the
chords by their ends, and a piece between two points where the chord goes
out of sight and back by a grid of the chords' boxes), and
each run of a round edge's segments is drawn as that edge's own projected
curve between the run's ends, as the exact path draws it: a circle seen
square as an arc of it (and any edge whose projection lies on a circle
within the fitting's tolerance as arcs through its runs' ends; a closed
run is the whole circle only when its points go once round it, and one that
turns back, a hole's edge where it leaves through a round, is drawn once as
the arc it covers, mitcad#6952), any other round edge (a
circle seen at an angle, an ellipse, a B-spline) as the B-spline of its
projection (the edge's curve
converted, its poles taken into the view's plane). Fitted, a circle seen at
an angle had become arcs of several circles that neither met nor shared a
tangent, and a slot's round end, which no one circle fits, chords with
corners. A run ends exactly on the triangulation's point where it ends on
one (the next edge's run starts there), and where it goes out of sight
inside a chord at the curve's point nearest that point, where the run on
the other side starts too. The lines fitted after the runs (the outlines
inside round faces, the runs left fitted) that end at such a point within
0.0001 mm end at the curve's point instead, so a round face's outline meets
the edge where the edge goes out of sight. A run whose ends or middle point lie off the
edge's projection by more than the fitting's tolerance, an edge whose
projection is a straight line within the fitting's tolerance (a circle seen
edge on, a free-form one too, whose projection runs to one end and back over
itself) and the outlines
inside faces (on no edge) are fitted as above; there each arc now passes
exactly through its run's ends (the least-squares circle through them), so
that the pieces of one chain meet. The trace's `edges` phase, after
`hide`, is the chords' lookup. Whether an edge lies on a circle is judged
by the fitting's tolerance, one and a half times the triangulation's own
deviation (the trace's `deflection=`), not by the view's finer deviation; a drawn B-spline's points (an export's line, what picks
measure) are spaced to the fitting's tolerance, as the fitted lines are,
each span between two of them halved while the curve's point at its
middle lies farther from it (where a projection's derivative all but
vanishes the tangential sampler can step past a turn). `MITCAD_DRAWING_TRACE`
with `rounds` prints a line per run of a round edge: its mode (arc, curve,
fitted), its ends and box, each curve drawn for it and the ends it moved.

The drawn lines also follow the view's scale (mitcad#1671): the model
passes it (`ViewSpec::scale`), and the triangulation's deviation is at
most two thirds of 0.02 mm on the sheet (`SHEET_DEVIATION`,
`ViewSpec::quick_deviation`, `DrawingViewSpec::quick_deviation`), so
that the fitted lines lie within 0.02 mm of the edges on paper: 0.1 mm
in the model at 1:5. A 2000th of a 6 m frame, 3 mm, had made an enlarged
end view of it crooked, its tubes' rounded corners square. And the
quick path takes only the bodies that need it: those slow alone (free-
form faces, or the edge work below past its limit), and with them every
body whose box in the view overlaps one of theirs by more than 0.001 mm
(transitively), since only those can hide each other's lines; the rest
keep the exact algorithm when it is not slow on them together, and the
two algorithms' lines are put together (`result=split exact-parts=…
quick-parts=…` in the trace). A projection that came from a
triangulation is kept in the cache by the view's scale too, so a new
scale or a detail projects it again; an exact one serves every scale.
A circle's chords end on the edge itself, so its arc has the edge's
centre and radius to the numerics. The view is `polygonal`. Cut sheets
keep the exact edges (they write the curves as they are, mitcad#853),
and bodies below both limits too. `test_drawing`'s "the quick
path" checks the quick view of curved bodies with B-spline faces
against the exact view of the same shapes within 0.1 mm, both ways, its
circles as arcs. The trace says `result=quick`; with `compare` it times
the exact algorithm too.

**Edges on B-splines** (mitcad#1033): a body of analytic faces only can
still be slow for the exact algorithm. Its hiding tests every edge
against the faces, and an edge on a B-spline, such as where a cone or a
cylinder meets a cylinder (a body read from STEP has hundreds), costs
it about a hundred times one on a line or a circle. So a view takes the
quick path also when the parts' faces times their edges on other curves
than lines and conics (those weighing 1/256 each) pass 50 000: the
trace's `work=` after its counts, which now split the edges into
`conics` and `curves`. Measured in a debug build on synthetic designs
(the reproduction of mitcad#1033: an assembly of 29 bodies, the one left
shown a shaft of 963 analytic faces with 320 countersunk radial holes,
one B-spline edge each):

| view, isometric, no hidden lines | before | after |
|---|---|---|
| the whole design (a free-form coil among the bodies: quick) | 2.0 s | 2.0 s |
| the design with all bodies but the shaft hidden (exact; `work=335649`) | 8.8 s, `Hide` 8.3 s | 1.6 s (quick) |
| the shaft chosen as the view's bodies | 8.8 s | 1.6 s |
| a plate of 1 508 analytic faces, 3 013 edges all lines and circles (`work=17748`) | 2.4 s exact (quick 5.4 s) | 2.4 s exact |

The work grows as the edges times the faces: the shaft with a quarter
of the holes took a sixteenth of the time (0.5 s). A front view with
hidden lines is the worst case: in `test_drawing`'s "the quick path for
curved edges", 100 cross-drilled posts in a 10 by 10 grid (400 faces,
300 B-spline edges, each column's posts behind each other) took the
exact algorithm 297 s, the quick path 0.2 s. A move or a redraw of the
sheet takes the view from the cache either way.

**Edges on each other in the view** (mitcad#2871, GitHub #923): the
exact algorithm intersects the lines of the view's edges with each
other, and two edges on B-splines whose lines lie on each other along a
stretch cost it far more than a crossing. A reported railing (13 bodies,
about a hundred faces, 26 edges on B-splines: an edge work far below the
limit above) seen from the Front, along its posts, ran past the kernel's
300 s limit and left the sheet blank: the edges where the handrail's
notches meet the posts lie on the posts' round faces, which that view
sees edge on, and with the posts' own cut edges they all lie on the
posts' circles. So a view also takes the quick path when more than 8
pairs of edges on curves other than lines and conics have lines that
lie on each other (`overlapping_edges` in `geometry/src/drawing.cpp`:
each such edge sampled in 64 chords, two of the seven points at the
eighths of one edge within 0.01 mm beyond the chord's sagitta of the
other's line; the trace's `overlapping-pairs=`, a `+` when it stopped
counting past the limit), and every body with such an edge counts as
slow alone in the body-by-body choice. A pair or two, as a symmetrical
part's halves give seen square to the plane they mirror each other in,
keep the exact algorithm. mitcad#1033's columns of posts behind each
other are such pairs too. `test_drawing`'s "the quick path for edges on
each other" builds a railing of that shape: its Front view is quick,
the posts' circles arcs and the handrail's outline whole; the posts
alone and the handrail from above stay exact.

## Pipes that pass through themselves (mitcad#1788)

`MITCAD_TRACE_PIPE_FOLDS=1` prints a line per stage of a pipe or sweep the
geometry may build in pieces (`swept_resolving_folds`,
`geometry/src/pipe_folds.cpp`) on standard error, each with the time
since the line before: `pipe folds: path looked at: folds no, comes back
near itself yes, unresolvable no: <ms> ms`, `swept in one piece: sound`,
`checked for faces crossing: crossing`, `comes back closer than the
profile is wide: faces cross, not checked`, `planned <n> cuts`, `<n>
pieces swept`, `pieces fused`, `union checked`.

Measured in the Windows build VM, `mitcad-cli run --timings`, a pipe of
8 mm along four turns of a helix of radius 10 rising 5 a turn (the turns
4.98 mm apart), before the changes below:

| Stage | ms |
|---|---|
| path looked at | 4 |
| swept in one piece | 61 |
| checked for faces crossing (OCCT's `BRepAlgoAPI_Check`, self-interference) | 88 251 |
| planned 4 cuts | 0 |
| 5 pieces swept | 10 |
| pieces fused | 573 |
| union checked | 58 |
| the whole `add_feature` | 89 028 |

The union of the pieces was cheap; 99 % of the time went into the check
of the pipe in one piece for faces crossing each other. Two changes:

- Where the path comes back closer to itself than the circle inside the
  profile about the path is wide (between points at least two reaches
  from the path's ends, farther apart along it than four reaches), the
  tubes of that circle along the two stretches overlap, so the faces
  cross for certain: the geometry goes straight to the pieces, without
  the sweep in one piece and its check (`Unfolder::crosses_for_certain`;
  the check runs only where that distance cannot decide, a square's or a
  triangle's corners that may pass; nor does it run for a profile in a plane
  through a helix's axis no higher than the pitch, whose turns do not meet,
  mitcad#8169: `turns clear of each other` in the trace). For the case above that leaves the
  pieces (0.65 s of the stages measured above, not measured again), and
  it holds for every path of mitcad#1697 that
  crosses itself (`geometry.pipe_folds`' loop back runs no check,
  `detail::faces_crossing_checks`).
- The model refuses a pipe along a helix whose turns lie closer than its
  section is wide before the geometry (`core/model-api/src/reference/sweeps-surfaces.md`,
  *pipe*): its joined turns are a ribbed sleeve, not a pipe along the
  helix, as a Coil refuses them.

The faces-crossing check also stops on a cancel request now, as the
booleans do, so a preview made obsolete by a newer value gives way there
too.

How near the path comes is looked at between points sampled along it, half
a reach apart, and then between the stretches from one point to the next
(`Unfolder::find_return_between`, mitcad#7739). The second look passes over
the part of the path that cannot have come back yet, tells most of the rest
from the stretches' chords, and works only the few near ones out on the
curves. Stretches that touch, within a millionth of the section's width, do
not come back near: such a sweep skips the check, as does a flat strip whose
edges touch while its corners reach farther from the path.

Where the pieces of a path that comes back make no sound solid, the path is
cut at its corners as well (a second plan in the trace), before the sweep in
one piece is tried: a piece that holds a slight kink and a real corner may not
be built in one sweep. The trace names such a piece (`piece 3 of 4, with 4
corners in it, not sound`).

## Knurls against a modelled thread (mitcad#4861)

A crossed knurl is many faces: with raised points (RGE) of pitch 1.0 on a
shaft 20 across and 30 long it is 54 columns of teeth round the axis,
each about thirty cells along it of four flanks and a flat, 8318 faces in
all (`geometry/src/knurl.cpp`: one column built and sewn, the others that
column turned about the axis and sewn to it, the band closed by its end
walls and the core, the band's ring cut out of the body and the knurled
band glued in its place). `geometry.knurl` prints its time: 8.4 s and
10.6 s in the two check slots of the bundle that brought the knurl in,
the geometry alone, against well under a second for each modelled M10
thread in `cli.f1_thread`.

`cli.knurl_thread_time` (`tools/cli/knurl-thread-time-test.py`) builds
that knurl and a modelled M20x2.5 thread 30 mm long in one `mitcad-cli
run --timings` and asks the knurl to take at most the thread's time (a
share of times of the same run, so it does not depend on the machine;
once more when it is over, the shorter times counting). It also checks
the knurled shaft's volume from the standard's geometry.

`MITCAD_TRACE_KNURL=1` prints a line per knurled face on standard error
with the milliseconds of each phase since the one before (the phases as
mitcad#4950 left them, below): `knurl trace: band_found=… pieces=<n>
skin_built=… faces=<n> rims=… ring=… ring_cut=… ring_cut_checked=…
assembled=… band=… whole=… total=…` when the knurled body is built at
once, `… ring_cut_checked=… band=… band_volume=… joined=… whole=…
total=…` when the band is glued in (`pieces` the faces of one column,
`faces` the knurled surface's). `skin_built` is the knurled surface's
faces and edges, `rims` its rims, `ring_cut` the ring taken out of the
body (with `ring_cut_checked` its volume check, below), `assembled` the knurled
body built and named, `band` the band alone (the preview), `band_volume`
the check that the closed band has material and `joined` the glued join
of the band into the body, whose own phases `MITCAD_BOOLEAN_TRACE` prints as
`boolean-trace: glued-join total=… glued=… overlaps=… volumes=…
same_surfaces=…` (`glued` the join it runs, whose own line
`boolean-trace: join …` comes before it with its validity check and its
merge of faces on one surface). `cli.knurl_thread_time` sets both
variables and prints each timed step's milliseconds too, so its log shows
where the time goes.

Between `ring_cut` and `ring_cut_checked` the line also has what the check
of the material under the face saw (mitcad#7290): `band_radius` and
`band_length` (mm), `touched` (1 when the cut took part of the body), `left`
(the pieces it left), `ring_volume` (the whole ring's, mm³) and `ring_off`
(what the cut took by the faces it changed, less that). `whole_off` is the
same by the whole body's volumes before and after with the kernel's
fixed-point rule, worked out only for the trace: the check used it until a
modelled thread elsewhere on the body made it refuse a whole head.

The first measurement (a check of a bundle, in milliseconds of the
knurl's 20 × 30 band): faces built 18, one column sewn 50, the columns
turned 165–215 and sewn 560–640, the rims 75, the band oriented 430–500,
its volume 925–1020, named 495–645, the glued join 5740–6430: 8.7–9.6 s
in the geometry, 13.8–15.1 s for the whole feature, against 1.07–1.20 s
for the modelled M20 thread. The band's volume is since measured once and
kept on the band (`query.cpp` `mass_properties`), where the glued join's
check of the volumes added up finds it instead of integrating the band
again.

The second measurement (the same test with the phases of the join and
each step's time): the band's volume 200–250 ms; the glued join 6.2–7.1
s, of it the join it runs 3.9–4.7 s (gluing 1.9–2.2 s, the merge of faces
on one surface 0.8–0.9 s, the validity check of the band's faces 0.9–1.2
s), the search for material in common 1.3–1.5 s, the volumes 0.16–0.31 s
and the merge after it 0.2–0.3 s; and 5.3–5.7 s in the expectation after
the feature, `count_faces` of the knurl's name, which went through
`find_faces` and measured every one of the 8316 faces to order them. Since
then:

- `count_faces` (`core/cpp/bridge/query.cpp`) counts the faces a
  reference matches without ordering them (`Shape::matching_faces`), for
  every caller;
- the knurl's glued join leaves out the search for material in common
  (`glued_join`'s `apart`): its band lies in the ring the cut emptied,
  checked by the cut's volume, and the volumes must still add up.

What is left is the construction (about 2 s: the columns turned and sewn,
the band oriented and named) and the glued join (about 5 s), against 1.1–1.8
s for the thread; `cli.knurl_thread_time` allows 10 times the thread's
time. Less than the thread's time, which the ticket asked for, is out of
reach for a band of 8318 faces: each crossing's four flanks and its flat
are faces of their own (the flanks of one groove are cut apart by the
other set's grooves, so no two lie on one surface), and every pass over
them (sewing, orienting, naming, gluing, merging, checking) costs a few
hundred milliseconds or more.

### The knurled body built at once (mitcad#4950)

mitcad#4950 took out the passes rather than speeding them up:

- The knurled surface is built without sewing (`knurled_skin`): the
  first column's faces on surfaces of their own, the other columns those
  surfaces and the first column's edge curves placed by turns about the
  axis (`TopLoc_Location`, nothing copied). Each edge is made once, from
  the global numbers of its two corners, and shared by its two faces: a
  corner on a column's right-hand side is the next column's corner on its
  left-hand side. Corners of one face that lie inside a neighbour's side
  (the flats between sunken points run along two flanks) are first made
  corners of that side too (`conform`). Every edge but the rims' must be
  run once each way, the rims' once; the rims come out of the same pass
  in order. Nothing is oriented afterwards: a face's corners run against
  the clock in (theta, z), so its normal faces out of the material.
- Where each end of the band meets one flat face across the axis (the
  body ends with the band, as on the timed shaft, or a shoulder wider
  than the knurl), the knurled body is built at once (`knurled_piece`):
  the cut's piece without its faces on the core's cylinder, its end faces
  with the knurled surface's rim in place of the core's circle, and the
  knurled surface. Its rims are the edges both share, so there is no
  gluing, no merge of faces on one surface and no second validity check
  of the 8318 faces; the end faces keep their names. A band that ends
  inside its face was still glued in (mitcad#4994 took that out, below).
- The band alone (the preview) is closed by its ends and core as before,
  without names, orienting or its volume when the body was built at once.

`cli.knurl_thread_time` now asks the knurl to take at most the thread's
time; the times of the passes left (the ring's cut, naming the body's
faces) are in its log's trace lines.

### A band that ends inside its face (mitcad#4994)

A knurl with Full Length off, or on a face that runs on into a chamfer or
a cone of the same radius, ends where the face goes on past the band. Its
teeth's tops lie on the face's own cylinder and end on the circle where
the end face meets the face going on; the end face between the rim and
that circle falls apart into one wall per groove. Glued in, that took
the glue, the merge of faces on one surface and the validity check of
all the band's faces (about 4 to 5 s for a crossed knurl of pitch 1.0 on
a 20 mm shaft). `knurled_piece` now builds it at once as well
(`end_walls` in `geometry/src/knurl.cpp`):

- the circle's edges (shared with the face going on) are split at the
  ends of the tops' rim edges, which the circle's own vertices (a seam's
  end) split in turn; each piece is an arc of the circle's own curve, on
  the face going on by that edge's own curve there;
- a piece under a top is the top's rim edge, with a curve on the tops'
  cylinder too (a line at the band's end, the angle about the axis
  growing as the circle's parameter does or against it), so the top and
  the face going on share it; the two are not merged;
- each groove's end wall is a flat face on the end face's plane, its
  names kept, bounded by the rim's edges down the groove and the pieces
  between two tops (the closed loops these make);
- an end where no top reaches the circle (a crossed knurl's end between
  its rows of points) keeps its end face, the rim its hole.

The work is a pass over the rim's edges at the two ends and the faces
they touch, not over the band's faces. A rim corner within 1e-4 mm of a
vertex of the circle (a short edge) still sends the band to the glued
join. `cli.knurl_thread_time` times the same crossed knurl on 15 mm of a
third shaft against the thread too, at most the thread's time.

## Sketches of thousands of linked curves (mitcad#5880)

A design's plate with a large pattern of holes has three sketches on its
face, each of about 4900 linked curves (the face's edges projected) and
as many coincidences. Each took 47 to 61 s of the import. The trace
showed 33 to 39 s of each in the snap's check that a snapped curve keeps
the sketch's regions (`snap.rs`, `Contacts`): for each curve it moved, the
check looked at every curve of the sketch twice, and every placed point
was copied once per move. Other steps of the same sketches went through
the whole sketch per curve as well. What changed (the answers are the
same; only what is looked at is less):

- The snap's check finds the curves near a moved one in a grid of the
  curves' boxes (`snap/grid.rs`), entered as stored and wherever a snap
  tried to move them, never taken out; the curves a move touches by their
  points; a curve's contacts as stored once; a move's points over those
  placed instead of a copy of them.
- The touches the file's numbers hold (`sketch/touches.rs`, `implied`)
  are looked for among the curves whose boxes come near, with the same
  grid, and curve ends are paired only with those near in x, in the same
  order as before.
- The regions the file's coincidences hold (`linked.rs`, `held_regions`)
  look points and curves up by id instead of through every entity per
  coincidence; a sketch with no linked curve on a chain of edges no
  longer finds them three times for nothing, and the regions' keys and
  areas come from one finding each.
- The projection rule's resolve and the lost links (`linked.rs`) look the
  points of the linked curves up in a map of positions built once.

## Flex routes: the nearest triangle (mitcad#6057)

A Flex route is made as a line of points moved, pass after pass, until they
rest (`relax`, `geometry/src/flex_route.cpp`), and each pass asks the
obstacles' triangles (`FlexMesh`, `geometry/src/flex_mesh.cpp`) for the
place nearest to each point and to two more in each stretch between two
points. In the debug build a point took about 35 µs a pass onto the dense
triangles of a swept wire, most of it in those searches from the root of the
tree, though a point moves by micrometres between two passes. Now:

- `FlexMesh::nearest` follows a point (`FlexFollowed`): it keeps the few
  triangles that can be the nearest while the point stays within a margin of
  where they were gathered, the margin a few times the point's last move, and
  answers from them. Past the margin it searches the tree no farther than the
  last answer's triangle. Of two triangles as near it answers the one the
  search through the tree would, so the routes stay as they were
  (`test_flex_route`'s "a followed point" compares the two).
- The nearest place of a stretch between two points is not searched for where
  its middle lies far enough off the bodies that nothing on the stretch can
  be too near.

`MITCAD_FLEX_TRACE` prints the times of a route's phases on standard error.

## A rounding past narrow faces: far edges measured once (mitcad#6377)

The second 2 mm rounding on the hub of a reported yoke
(`core.fillet_rib_hub_reported`) took about a minute each time it was built,
in the panel's preview and again as the design was evaluated. The tries of
two failed bundle checks (`MITCAD_DRESSUP_TRIES`, `MITCAD_DRESSUP_TRACE`)
show where the time of one build went, on a body of 207 edges with a chain of
five:

| Step | bundle-dev-1219 | bundle-dev-1221 |
|---|---|---|
| the kernel's rounding as asked, fails | 2.6 s | 2.3 s |
| whether a face beside the edges is narrow | 5.8 s | 3.7 s |
| four tries past the narrow faces, nothing to fill in any | 26.5 s | 32.0 s |
| the same narrow faces again, for the words of the refusal | 3.3 s | 4.0 s |
| 0.1 % smaller, fails | 2.8 s | 2.6 s |
| the picked edge without its chain, every way again | 12 s | 7 s |
| the chain from its other end, builds | 1.8 s | 1.3 s |
| whole | 55.1 s | 54.0 s |

Whether a face is narrow is asked of its far edges: does one lie within the
rounding's reach of the selected edges, across the face. For that the
distance of every far edge was measured, up to three times each, however far
away it was, and all of it again in every try, each on its own copy of the
body. Between two spline edges the geometry kernel searches every pair of
their spans for the least distance, up to a hundred searches for one pair of
edges, and the edges round such a hub are the splines of earlier roundings.

The rest of a try is its search for the space past the far edges. In that
search the distance from a region found to the selected edges was measured
whole, also where the region lies along an edge: between two curves that run
into one another the search takes longest. The booleans that fill the body
take 0.1 to 0.2 s of a try (the search's times in bundle-dev-1229).

The answers are the same, with less measured:

- A far edge whose boxes (its curve's pieces, halved again and again) lie
  farther from the selected edges than the reach is not measured
  (`may_come_within`, `geometry/src/proximity.cpp`), nor is a point of a near
  one.
- A pair measured is kept by the bytes of its curves, ends and tolerances
  (`nearest_places`, `geometry/src/cutouts.cpp`), so that the next tries, the
  copies of the body, the same rounding at another radius and the design
  opened again in the same program find it. Whether a face is reached across
  is kept the same way for the try with walls.
- Whether a region touches the edges only where a face ends in a point
  (`touches_only_at`) is told by the edges' middles first, and where no face
  ends in a point by its touching them at all; the whole distance is
  measured last.
- The surface's projection and the edges' side of the distance are set up
  once for all the points of a face's far edges, not for each point.
- The words of the refusal for a free-form face come from the search that
  found the face (`overflow_failure`'s `freeform_words`).

No way round a failure is left out or tried in another order. The chain from
its other end, which builds here, stays the last: an earlier rounding of the
same design is built past its narrow faces, and would come out by another way
if it were tried first.

The tests' times in the bundle checks, wall time with the processor time in
parentheses. The rounding across the plane is the slow one in either order.
`saved_first` builds it twice, for the preview and for the commit (which the
test sends with an id of its own, so it does not take the preview's result),
`across_first` once, and each reopening once more:

| Test (`core.fillet_rib_hub_reported.*`) | Before (bundle-dev-1242) | Now |
|---|---|---|
| `saved_first` | 110.5 s (102.9 s) | 47.0 s (66.9 s) |
| `saved_first_reopened` | 22.7 s (31.5 s) | 8.6 s (17.8 s) |
| `across_first` | 59.3 s (56.4 s) | 27.0 s (39.4 s), 36.2 s (37.3 s) |
| `across_first_reopened` | 19.7 s (28.4 s) | 13.1 s (21.4 s) |

"Now" is bundle-dev-1237's second check, which held the change before
bundle-dev-1242 ran without it, and bundle-dev-1245 (the second time of
`across_first`, and `across_first_reopened`). In `saved_first_reopened` the
whole test, with one build of the slow rounding, took less than 9 s.

Tests: `geometry.overflow_found` (one far edge measured for the first try,
none for the tries after it, a copy, another size and the words),
`geometry.proximity` (the boxes never tell apart shapes within the limit; a
kept projection's foot is a new one's) and `core.fillet_rib_hub_reported.*`,
the volumes unchanged.

## A wall that only touches a narrow floor is not split under it (mitcad#7909)

A foot fillet of 1 mm on a post beside the rounded rim of a shelled box is
refused (`mcp.fillet_foot_refused`, GitHub mitcad/Mitcad#2099). The report
measured about 41 s for it in 0.98.0. The tries of one bundle check
(bundle-dev-1377, `MITCAD_DRESSUP_TRIES`, `MITCAD_DRESSUP_TRACE`, a busy
machine) show 7.0 s on dev:

| Step | Time |
|---|---|
| the kernel's roundings, 18 tries, most of them left out as repeats | 0.9 s |
| the box's walls continued under the floor beside the post, in four searches, refused each time | 4.3 s |
| the rest of those searches (the body cut with their regions and more) | 1.4 s |

A search past a narrow face takes a wall away and continues it under the
face: the wall's sides are continued into the material and split it. Here a
wall rises from the floor by the box's rounded rim, which is tangent to the
floor. That side continued only touches the floor's plane, so the material
under the wall and under the floor stays one piece, and the wall is refused
after a split by up to 15 faces. `joined_beside_foot`
(`geometry/src/cutouts.cpp`) tells this first, at a point of the wall's foot:
the side is tangent to the plane there and curves out of the material, no
other continued face comes near, and there is material on both sides. Only a
wall the split refuses is left out so; where the check cannot tell, the split
decides as before. It is told for planar narrow faces and cylinders, cones,
spheres and tori beside them; the trace then says `only touches the face's
plane`.

With that the refusal took 5.4 s (bundle-dev-1429). The tries of a later run
of the same test showed where its time goes:

| Step | Time |
|---|---|
| the fillet of the three edges | 3.6 s |
| of it, the searches past the narrow faces | 2.2 s |
| of it, the kernel's roundings, five begun at other places of the chain | 1.0 s |
| two of the three edges tried one at a time, before the 5 s for them were spent | 1.7 s |

The three edges lie on one closed chain round the post. With Tangent Chain on,
each of them alone selects that chain, so each try built the refused fillet
again. The MCP servers now ask first (`Kernel::one_fillet_contour`,
`geometry/src/tangent_chain.cpp`): the edges lie on one tangent chain, and the
geometry kernel's contour begun at each of them holds them all. That is told
from the contours alone, no rounding is built. Where the kernel's contour
stops between two edges of a chain, one may be rounded without the other, and
the edges are tried as before.
