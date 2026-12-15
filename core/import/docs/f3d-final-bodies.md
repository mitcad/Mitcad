# The .f3d import: final bodies against the stored ones

Where the replay's final bodies differ from the bodies stored in the file,
where each difference starts on the timeline and what causes it
(mitcad#4794). Part of the [.f3d import](f3d.md) notes; the [import
documents](../README.md#documents) list the others.

## What is compared

Each import report (`mitcad-cli import-f3d --report`) pairs every body
stored in the file with the replay's body (`bodies`): the face counts
(`file_faces`, `mitcad_faces`), the relative volume difference
(`volume_difference`) and, for bodies of at most 300 faces within the
comparison's minute, the largest distance between the two surfaces
(`max_deviation`, mm; a body of the file's measures, as the file's own
body a base feature takes, by its points only, mitcad#4936; none of the
file's slivers' points, mitcad#5063; such bodies
for 10 s in all, the others left unmeasured: a board of a hundred small
parts spent 14 s on them in a release build and 29 s in a debug one,
while the rows that ask for every stored body measured have at most four
bodies). Where the replay's body has fewer faces, how many
of the file's are its splits and slivers (`file_split_faces`,
mitcad#4832, [below](#the-files-splits-and-slivers-mitcad4832)). The
replay's result (`replay_result`) is `matching` where the replay's own
bodies are the stored ones, face counts included (the file's splits and
slivers counted as its faces), and `differs` otherwise.

The import trace (`MITCAD_IMPORT_TRACE`, which `f3d.corpus_designs` sets)
tells where a difference starts. Per item:

- `faces before it: the replay's [...], the file's [...]`: the face counts
  of the bodies before the item, the replay's against its history state's;
- `face counts [...] against its state's [...]`: the first result with
  other counts than its state, and `faces only in the replay: ...; only
  in the file's state N: ...` with the faces of each that the other has
  not (surface kind and area), then the file's faces about each of the
  replay's;
- `measures [...] against its state's [...]`: volume, area and centre
  where they are not the state's exactly;
- `-> its state N only within D; looking for a closer definition`, then
  `-> its state N (D)`: a result taken although it matched its state only
  loosely by volume (D relative);
- `faces on its state within 0.01 mm: ...`: the item's geometric check,
  where it ran.

After the replay, `material only in the replay [...]; only in the file
[...]` gives the pieces of each final body outside the other (volume and
centre), for bodies whose face counts agree (the body cuts; their limits
are mitcad#4793's).

`max_deviation` measures each sample's distance to the other body's faces
(the nearest minimum inside a face), edges and vertices
(`geometry/analysis/src/compare.cpp`). On a free-form face (a spline,
an offset or a swept surface) the face's own projection is a gradient
search that may end without a minimum; the face then also keeps points
inside it on a grid of its parameters, and a descent on the surface from
the nearest of them finds the sample's foot there, so a sample lying on
a spline face measures as on it (mitcad#4866: a point of the file's torus
read 0.95 mm from the replay's spline of the same area).

## How the designs test records them

Each design's row file (`tools/cli/f3d-designs/<id>.txt`, the keys in
`tools/cli/f3d-design-rows.cmake`) names its known difference, with its
cause and ticket in the comments, so that a new one fails the test
(`f3d_design_body_checks`):

- `face difference: <n>`: the final bodies' face counts differ from the
  stored ones' by at most n faces in all (0 without the key). A
  difference that became smaller is named on a line of its own, to lower
  the row. A body with fewer faces than the file's by no more than the
  file's splits and slivers (`file_split_faces`, mitcad#4832, below) is
  no difference.
- `surface deviation: <mm>`: every stored body's surface lies within it of
  the import's, each body measured. Without the key, every distance the
  comparison measured lies within the import's geometric tolerance
  (0.01 mm); bodies it did not measure are not checked so.

The rows of 14.12.2026 take the largest of the two bundle checks of that
day (bundle-dev-882 and bundle-dev-884); they differed in one design
(49ccc315, 58 and 71 faces).

## The designs (14.12.2026; mitcad#4831's table 15.12.2026)

Designs are named by content id, items by their place on the timeline
(`#<index>`). "First departure" is the first item whose result is not its
history state's: by face count, or taken loosely by volume.

### Beyond the geometric tolerance (mitcad#4830)

Each starts at a rounding taken although it matched its state only
loosely by volume; its faces stay off the file's to the end.

| Design | Faces (replay / file) | Largest distance | First departure | Where |
|---|---|---|---|---|
| 3a5fe9db | 78 / 76 | about 0.1 mm (0.95 mm before mitcad#4866: the measure, a point of the file's torus whose foot on the replay's spline was not found) | #21 rounding, 6.3e-5 (0.5 mm3), by volume only | its end at a chamfered corner: a plane and a cylinder of other sizes than the file's, a spline where the file has a torus |
| 547b68ad | 286 / 282 and 74 / 74 | 0.026 mm (0.18 mm before mitcad#4931) | #56 rounding, 2.0e-5 | the base's body: #56's two top corners, where its edges' top arcs are tighter than its ball |
| 648b0272 | 148 / 140 | 0.18 mm | #3 rounding, 1.9e-5; then #5 (1.4e-4) and #11 (1.1e-4) | cones a little smaller than the file's, spline corners where the file has spheres |
| 49ccc315 | 283 (296) / 228 and 230 / 227 | 0.045 mm | #35 rounding, 1.0e-4 (its faces checked) | 61 new faces against the file's 49 |
| 6dfd7329 | 116 / 100 | 0.037 mm | #17 rounding, 2.8e-4 | each arm's full round |
| 5ef2dbd5 | 51 / 50, 88 / 88, 226 / 229 | 0.026 mm | #38 rounding, 2.6e-5 ("only corner faces differ"); then #87, #91 | corner faces |

#### The corner and end patches (mitcad#4865)

Four of these roundings have main faces on the file's within 0.01 mm. Their
corner or end patches lie off, and the per-item check lets that pass. Each
item was run again on the file's own state before it (the import lab with
`MITCAD_IMPORT_DUMP`, then DRAW): where the result is the replay's, the
cause is the rounding.

| Design | Item | Cause | Ticket |
|---|---|---|---|
| 3a5fe9db | #21 | The rounding itself (the same result on the file's state). The chain's end at a vertex of two chamfers and two sides is closed by a filled B-spline patch (reversed, 0.126 mm², 0.19 mm past the side). The file ends the rounding at z = 0, cut by the side face, with no patch. | mitcad#4930 |
| 547b68ad | #56 | The rounding itself (the bodies before it agree there). It ended at the narrow plane z = −3 where its edges end; the file rolls it on down over the steps to z = −5. Since port patches 4024 (the walk past the end goes on twice the radius) and 4931 (that end taken as a roll past the narrow step, ended on the faces beyond) its faces there lie on the file's (0.0000 mm sampled). Left: 0.026 mm at its two top corners, where the end face's top arcs (radius 0.5) are tighter than the ball (radius 1): no ball rolls along them, and both sides close the corner with a spline patch of their own (mitcad#4997). | mitcad#4931 |
| 648b0272 | #5 | Upstream. The body before #5 already differs at the corners #5 rounds: #4's corners (port patch 4585) are split and sized otherwise than the file's (1.264 against 1.128 mm² at each notch, extra pieces at the bar's end). | mitcad#4932 |
| 5ef2dbd5 | #91 | Now agrees within 0.01 mm. The corner faces off were reported as #90's (0.044 mm) and #37's (0.031 mm). #90's belong to definitions that were not taken (below). #37's corner is the final body's 0.026 mm; its cause is not yet settled. | mitcad#4933 |

A corner of roundings of one radius at a vertex of more than three edges,
where one ball touches every face round the vertex, is now that ball's
sphere (port patch 4865). It was the plate's B-spline approximation before.
None of these four corners is of that kind.

5ef2dbd5's two remaining roundings (mitcad#4933; the trace numbers them
one higher for #37, `item 38`, and two higher for #90, `item 92`):

- **#90** (0.86 along the fin's top). Its five corner faces "up to
  0.044 mm off" are not in the result taken. They belong to the first two
  definitions checked: those round the fin's top edges on both sides,
  and on one side the file leaves the body as it was before the item.
  The definition taken (the third: one edge on that side, the chain of
  short edges along the wall, three on the other side) has the file's face
  count (152) and its volumes within 2.3e-5. The bodies before it agree
  with the file's state there: every face on both sides of the fin's top
  lies within 0.0003 mm of the file's (DRAW, `binrestore` of the dumped
  states).
- **#37** (0.8 along ten edges of an extrusion's end face). Its two
  corner faces (1.20 mm² against the file's 1.08, 0.028 and 0.031 mm off)
  lie where the side plane, the end face and the profile's next side meet,
  at x = ±7. Both the replay's bodies before it and the file's state lie
  0.156 and 0.159 mm from those faces' worst points, so the bodies before
  agree there. Whether the rounding on the file's own state gives the
  file's corner is not yet known: the dumps of the first trace were written
  over by a later item of the same name in another component. Dumps now
  carry the item number, and the bodies taken are written too
  (`f3d-history.md`). Two roundings of one radius meeting at a convex
  vertex whose third edge is left sharp give no patch at all (they are
  cut along their intersection; DRAW on a tilted prism), so this corner is
  a different layout.

### Faces in pieces where the file keeps them whole (mitcad#4831)

The pieces lie on one surface and their areas add up to the file's face.

| Design | Faces (replay / file) | First departure | The pieces |
|---|---|---|---|
| 0974db2f | 155 / 152 (15.12.2026) | #23 rounding | two of the four mouths' half cylinders in two quarters each: their join refused, the joined face not valid; one face more from #24 |
| 49ccc315 | 272 / 228 and 230 / 227 (15.12.2026) | #23 extrusion (the second body) | its big cylinder of the pattern's copies: four pieces the merge leaves apart, three faces more to the end |
| 916fb62a | 31 / 31 and 59 / 59 (15.12.2026) | #4 extrusion | a cylinder in two closed bands, which the merge leaves apart, up to the rounding #6 |
| 99ef321f | 150 / 150 (15.12.2026) | #13 mirror | joined since mitcad#4831 |
| 5ef2dbd5 | 51 / 50, 88 / 88, 229 / 229 (15.12.2026) | #74 rounding | a full round's two quarter cylinders (0.603 mm2 each) where the file has one half cylinder of 1.206 mm2 |
| 547b68ad | see above | #23 rounding | a spline rounding face in two halves (18.70 mm2 each against the file's 37.41), each on a B-spline surface of its own (degrees 13 and 14 along v) |
| de8a0396 | 97 / 94 | #12 rounding (the knob's first departure), then #25 | spline rounding faces in two and three pieces, each on a B-spline surface of its own |
| f9d6d78a | five faces more in four bodies | #24 rounding | a torus face in two (31.36 and 1.29 mm2 against the file's 32.64), kept apart by the rule of mitcad#4542: at an end of the edge between them the plate's face and an earlier corner rounding's cylinder meet |
| 6dfd7329 | see above | #18 rounding | cylindrical faces in pieces |
| 4365a039 | 31 / 30 | #19 rounding (inputs inferred) | one face more |
| 9c3751cd | 41 / 39 | #65, #66 roundings | two rounding faces in two pieces each (16.478 and 0.222 mm2 where the file has 16.689); their corner patches splines where the file has spheres |

9c3751cd was first listed with the file's splits below: its extrusion #11
keeps the file's planes split in two along a line (32.08 and 43.71 mm2
where the replay has one of 75.79), but those faces are gone again before
the roundings #65 and #66 (34 faces in both); the difference at the end is
the replay's pieces (mitcad#4832's tracing).

What keeps each apart (mitcad#4936, from the traces of the checks of
15.12.2026):

- 547b68ad, de8a0396: the pieces of one rounding face lie on B-spline
  surfaces of their own (OCCT's fillet made the face's surface in two
  approximations), which the join took as other surfaces. They are now
  joined where their surfaces go on from one another along v (the next
  one's first row on the one before's last within 1e-6 mm) and the
  rounding's contact does not pass onto another face at the edge between
  them (geometry's `on_joined_spline_surface`, test
  `geometry.join_spline_rounding_pieces`). Their rows keep their counts
  until a check shows what the join removed (the check's note "lower the
  row").
- 0974db2f: the halves of the two mouths' full rounds are grouped, but the
  face OCCT's merge makes of them does not check valid (wires nested
  wrongly at one mouth, a wire not closed at the other), and the join is
  refused. The trace now lists each piece's parameters and edges on the
  surface the merge got them on, and the wires of the face it made.
- 5ef2dbd5: the full round's quarter cylinders are not traced as left
  apart at all; the trace now names rounding faces of one surface left in
  other groups, with the edges and vertices they share.
- f9d6d78a: the rule of mitcad#4542 keeps the torus's pieces apart; the
  trace now gives the normals of the two other faces and of the rounding at
  the vertex, to tell this vertex from the rail's ends where the file keeps
  two faces.
- 49ccc315, 916fb62a: the merge leaves pieces of one cylinder apart (in
  916fb62a two closed bands, which the rounding #6 makes the file's faces
  again); the trace now lists each piece's parameters, seam and wires.
- 916fb62a's derived body is the file's own stored body, whose measures
  are the file's: the comparison left it out, and the row's surface
  deviation, which wants every stored body measured, failed. A body of the
  file's measures is now measured by its points (100 a side, two seconds
  at most, no booleans; `core/import-replay/src/refs.rs`).

### The file's splits and slivers (mitcad#4832)

The file keeps faces split along lines, or slivers of almost no area, that
the replay does not make; the volumes agree within 1e-6 and no later item
names them (every item of these designs is parametric with its inputs
read, and the face counts stay apart by the same faces to the end). The
final comparison counts them as the file's faces (below), so these
designs' face counts are the file's.

| Design | Faces (replay / file) | First departure | The file's faces, and where they come from |
|---|---|---|---|
| 4d3c4d1b | 25 / 27 | the first body | the patterned copy of a round bar keeps its cylinder in two pieces (1256.5 and 1169.0 mm2) with a plane 0.1 µm wide and 2000 mm long between them (0.2 mm2), where the replay has one cylinder of 2425.7 mm2: the file's sketch draws the circle as two arcs with a gap of 0.1 µm closed by a line. A sliver and two pieces of one face. |
| 64bd9e0e, ff3baa6d | 80 / 97 | #6 extrusion, #7 rounding | the rounding of the teeth's tips (#7) ends on the tips' edges a few micrometres long and leaves planes under a micrometre wide (0.0012 mm2 over 2.5 mm and less); the rounding #19 cuts two faces of the rounding #18 in two spline pieces each (1.837 and 0.320 mm2 where the replay has one of 2.157). Slivers and pieces of one face; one plane of 0.0009 mm2, about 0.01 mm wide, is on the tolerance's edge and no sliver. |
| dcef7824 | 108 / 110 | #13 rounding | the file's rounding of a pocket's long sides reaches 1.6 µm farther than the replay's (5.793 mm2 against 5.787) and cuts the narrow floor beside it in two pieces of 0.049 mm2 at its ends, where the replay keeps one face of 0.108 mm2 whose ends a strip 2.7 µm wide joins; at both pockets. Two pieces of one face, twice. |

How the comparison counts them (`core/import-replay/src/file_splits.rs`):
where the replay's body has fewer faces than the stored one, the faces
both have as they are (one surface kind and area) are paired, each of the
file's with the nearest of the replay's, then those of one surface and
place whose areas differ by at most 0.1 %. Of the file's other faces:

- a sliver is a face whose area is at most the geometric tolerance times
  the diagonal of a box that holds it (no wider than the tolerance on
  average);
- pieces are two or more faces, none a sliver, on the surface of one of
  the replay's other faces (planes, cylinders, cones, spheres and tori the
  same surface within the tolerance, splines of the same kind), the middle
  of each one's box within its box, whose areas add up to its area within
  the tolerance times its box's diagonal (of up to 12 such faces the
  subset that comes closest).

The report's `bodies[].file_split_faces` is their number (each sliver,
and every piece but one of each face); a replayed body with at least the
file's faces less these and at most the file's has the file's faces: no
warning, `replay_result` `matching` where nothing else differs, and the
designs test counts no difference for it.

The surface deviation (`max_deviation`) takes no points of the file's
slivers either (mitcad#5063): the comparison samples no face of the stored
body that is a sliver by the rule above (its area at most the geometric
tolerance times its box's diagonal), nor the vertices and edges that lie
on such faces only (`CompareOptions::b_sliver_width`,
`geometry/analysis/src/compare.cpp`). A sliver's points measure its
length, not its width: 64bd9e0e's stored body keeps a needle of four
planes under a micrometre wide, 2.5 mm tall, standing on a tooth's tip
where the file's rounding (#7) ends on the tip's edges; its top vertex
lay 2.107 mm from the replay's body, whose volume is the file's within
5e-7. Such a body of the file's measures was not measured before
mitcad#4936 (which measures it by its points), so the design passed in
0.89.0 and failed the 0.90.0 release check. The replay's own faces are
all sampled as before.

### Modelled threads (mitcad#4833)

The file's thread is a few large spline faces; the replay's is the same
surface in many pieces. The volumes agree within 1e-5; the bodies are too
large for their surfaces to be measured at the end.

| Design | Faces (replay / file) | First departure |
|---|---|---|
| 63715f45 | 116 / 38 | #4 thread |
| 9d25940d | 358 / 241 | #18 thread |
| 7b638e0c, e79e1d36, f9d49409 | 754 / 514 (and 48 / 31 in 7b638e0c and f9d49409, not yet traced to its item) | #51 thread |
| 3282222f | 322 / 106 | #10 tapped hole, its thread modelled |

### Splines where the file has exact surfaces (mitcad#4834)

| Design | First departure | The replay's faces against the file's |
|---|---|---|
| bd357d92 (9 / 8 faces) | #10 rounding | two spline halves against one torus |
| 4d854dcf (148 / 147 faces) | #31 rounding | a spline piece beside the torus |
| 7b638e0c, e79e1d36, f9d49409 | #31 and on | eight splines against eight cones of the same area |
| 648b0272 | #4 rounding | spline corners against spheres |
| 3a5fe9db | #21 rounding | a spline against a torus of the same area |

### Within the tolerance, face counts the file's

These differ in volume or by the body cuts but lie within 0.01 mm of the
file's, with the file's face counts:

- f43a378e: 0.4 mm3 of material only in the replay at each of 18 tapped
  holes (#19), whose bores stay at the hole's diameter (4.23 mm) where the
  file widens them to the thread's minor diameter (4.234 mm), a radius
  2 micrometres smaller (mitcad#4835). The larger body's volume is 9e-6
  less than the file's from a pattern of dimples on (#17) without any
  material found by the cut: the measure of the stored spline faces.
- ebd77010: 8.39 mm3 only in the file at a revolved body (#6, its inputs
  not all read), its surface within 0.003 mm of the file's: a large face
  a few micrometres off.
- b832916a: 26.7 mm3 (1.7e-4) more from the extrusion #6 on, whose
  geometric check finds its 6349 new faces on the file's within 0.01 mm.
- 36f79fb9 (its row's `surface deviation: 0.01`, 0.0033 mm measured),
  56c97389 (pieces of 0.001 mm3 or less where extruded spline faces differ
  slightly in area from #24 on), 1839b739 (0.16 mm3 of 3.2e5 mm3, nothing found by the
  cut).

### Not checked

db73863f is in the corpus folder's lab queue (its items fall back): five
bodies differ, up to 0.49 mm. When it leaves the queue its row gives its
own `face difference:` and `surface deviation:`, or the test names the
difference.
