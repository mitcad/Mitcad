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
bodies). Bodies of more than 300 faces are not measured, unless
`MITCAD_IMPORT_EVERY_BODY` is set (mitcad#5240): then by their points
only, as many as for any body that differs (600, at least four a face,
one on every face first) within the same 10 s, never by booleans, which
on such bodies may not stop in their time or fit in a check's memory.
The designs test (`f3d.corpus_designs`) sets it for the rows that give a
`surface deviation:`, which want every stored body measured (a patterned
body of 450 faces had none); the `.sldprt` import, which keeps a replay
only where its bodies are the stored ones, measures such a body where its
volume is not the file's within 1e-6 (`Options::compare_many_faces`,
mitcad#6526); other imports keep the limit and their
time. Where the replay's body has fewer faces, how many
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
are mitcad#4793's). Bodies measured in full to lie within 0.01 mm of each
other are not cut, and the line gives that distance (mitcad#6589): the
comparison takes no boolean differences of such bodies either. A cut that
stops says why: its own time ("the cut was stopped after 4 s, the
trace's time for a body"), or the stop that
stopped it in its words: the import stopped, the watchdog giving the
import up, the import low on memory, or the memory in use at the share
where the work done ahead stops too, with the memory last measured
(mitcad#5394). A cut that leaves nothing of a body is taken as such
where the body lies within the other to the geometric tolerance (its
volume over the other's by at most a 0.01 mm film over its surface, its
vertices and face middles within 0.01 mm of it); before mitcad#5280 only
the integrals' noise of 1e-6 was allowed, and two bodies 0.0007 mm apart,
the stored one 1.24e-6 larger, gave "the geometry kernel lost the body's
faces" though no face was lost.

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
  (0.01 mm); bodies it did not measure are not checked so. A body whose
  comparison ran out of time is reported as measured in part (its
  `deviation_in_part`: the points measured of those sampled, both sides
  together, and whether every face of both had one; mitcad#4992). With the
  key, such a body counts as measured only when every face of both bodies
  had a point measured.
- `surface deviation at least: <mm>` (with a `surface deviation:` it does
  not exceed): the comparison finds the known difference. Every stored
  body is measured completely (every point of both sides, no
  `deviation_in_part`) and the largest distance is at least this. The
  test's output notes each body's reading and each side's points and time
  (the report's `deviation_sides`, mitcad#4992). No row gives
  it now: 916fb62a's corner faces, which it was for, are the file's since
  port patch 4991.

The comparison (`compare` in `geometry/analysis/src/compare.cpp`) measures
both sides' points in turns, the side with the smaller share of its points
measured going next, and each side's points in an order that reaches every
face first: one point on each face (the middle of its grid; a finer grid
for a narrow face that has none), then the edges' midpoints, then the
faces' other points a round over the faces at a time, then the vertices. A
point found within a tenth of the import's geometric tolerance (0.001 mm
at the default 0.01 mm; the kernel's own default is 0.00001 mm) of a face
of the other body is measured: no other face or edge is tried for a
nearer one. Such a point reads at most that, never less than its true
distance (mitcad#5394: a body whose tapped bores the file stores 0.0001
mm wider, the radius rounded, had each of those bores' points try every
face and edge whose box held it, the modelled threads' free-form ones
too, at 10 to 15 ms a point; its comparison used its whole time, 17 s
under a load, and measured a quarter of its points). Before, the replay's points
were measured first, face by face, then the file's, against one deadline:
on 916fb62a's mount (31 faces) the replay's 561 points took the whole ten
seconds and the file's got none, and the four corner faces of the rounding
#7, 0.067 mm off the file's, read as within 0.00001 mm.

Each side reports where its time went (`deviation_sides`, mitcad#4992):
the points not found within that resolution at a vertex or by the quick
search (mitcad#5494), searched through every face and edge near them, the
time of those full searches and of the free-form faces' among them, and
the time of the questions whether points lie in a face; the import's trace
and the designs test's notes give them. Those questions go to each face's
polygon classifier, built once, which asks OCCT's exact classifier only of
points near the face's boundary. With the exact classifier for every
question, the mount's replay side took 9.0 s for 325 points in
bundle-dev-971, of which the searches 0.2 s; with the polygons, all 1918
points of both sides took 1.5 s in bundle-dev-977, so each check reads
the whole body.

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
| 3a5fe9db | 78 / 76 | about 0.1 mm (0.95 mm before mitcad#4866: the measure, a point of the file's torus whose foot on the replay's spline was not found), from the end below; port patch 4930 makes that end the file's (mitcad#4930) | #21 rounding, 6.3e-5 (0.5 mm3), by volume only | its end at a chamfered corner: a plane and a cylinder of other sizes than the file's (now the file's, port patch 4930), a spline where the file has a torus |
| 547b68ad | 286 / 282 and 74 / 74 | within the tolerance since mitcad#4997 (0.0005 mm at #56 on the file's state; 0.026 mm before, 0.18 mm before mitcad#4931) | #56 rounding, 2.0e-5 | the base's body: #56's two top corners, where its edges' top arcs are tighter than its ball, now the arcs' own ball rolled between the roundings as the file's |
| 648b0272 | 148 / 140 | 0.18 mm | #3 rounding, 1.9e-5; then #5 (1.4e-4) and #11 (1.1e-4) | cones a little smaller than the file's, spline corners where the file has spheres |
| 916fb62a (and its copy outside) | 31 / 31 since bundle-dev-908 (231 / 31 before) | 0.067 mm, within 0.001 mm with port patch 4991 (mitcad#4991; the final comparison, one way only, read 0.00001 mm before mitcad#4992) | #7 rounding, 4.1e-5 (its faces checked: "only corner faces differ") | four corner faces, [below](#916fb62a-the-rounding-7s-corners-mitcad4941) |
| 49ccc315 | 283 (296) / 228 and 230 / 227 | 0.045 mm | #35 rounding, 1.0e-4 (its faces checked) | 61 new faces against the file's 49 |
| 6dfd7329 | 116 / 100 | 0.037 mm | #17 rounding, 2.8e-4 | each arm's full round |
| 5ef2dbd5 | 51 / 50, 88 / 88, 226 / 229 | 0.026 mm | #37 rounding (the trace's item 38), 2.6e-5 ("only corner faces differ"); then #87, #91 | corner faces |

#### The corner and end patches (mitcad#4865)

Four of these roundings have main faces on the file's within 0.01 mm. Their
corner or end patches lie off, and the per-item check lets that pass. Each
item was run again on the file's own state before it (the import lab with
`MITCAD_IMPORT_DUMP`, then DRAW): where the result is the replay's, the
cause is the rounding.

| Design | Item | Cause | Ticket |
|---|---|---|---|
| 3a5fe9db | #21 | The rounding itself (the same result on the file's state). The chain's end at a vertex of two chamfers and two sides was closed by a filled B-spline patch (reversed, 0.126 mm², 0.19 mm past the side). The file ends the rounding at z = 0, cut by the side face, with no patch. Fixed by port patch 4930: on the file's state the end's faces are now the file's (cylinder 1.1403 mm², side faces 102.1670 and 48.6634 mm²), the file's faces at both ends within 0.00004 mm of the result (0.05 mm before). What is left of #21 is the torus as two spline pieces (mitcad#4834, 0.002 mm). | mitcad#4930 |
| 547b68ad | #56 | The rounding itself (the bodies before it agree there). It ended at the narrow plane z = −3 where its edges end; the file rolls it on down over the steps to z = −5. Since port patches 4024 (the walk past the end goes on twice the radius) and 4931 (that end taken as a roll past the narrow step, ended on the faces beyond) its faces there lie on the file's (0.0000 mm sampled) in the kernel's build; the fillet ended that roll-on on the step's plane again, both ends of the rounding at z = −3 and the wall left standing 0.13 mm off, as a run past a chain's end into the material beyond (GitHub #722), until it took a ledge whose face beyond leaves it away from the rounding as an end the ball rolls past (mitcad#5102). Its two top corners, where the end face's top arcs (radius 0.5) are tighter than the ball (radius 1), were walked round the arcs (a spline patch 0.026 mm off the file's); since port patch 4997 they are the arcs' own ball rolled between the wall's and the groove's roundings, as the file's (within 0.0005 mm both ways, the file's 69 faces). | mitcad#4931, mitcad#4997 |
| 648b0272 | #5 | Upstream. The body before #5 already differs at the corners #5 rounds: #4's corners (port patch 4585) are split and sized otherwise than the file's (1.264 against 1.128 mm² at each notch, extra pieces at the bar's end). | mitcad#4932 |
| 648b0272 | #4 and #5 at the bar's end | The notch corners are the file's since mitcad#4932. At the bar's end #4 failed in OCCT (its chain's end past the vertex where the notch's chamfer cone meets the top, 1.1 short of the end face) and a retry built a broken end of two faces; port patch 5010 rolls the ball on over the side's and the cone's surfaces, cut by the top and the end face as the file has it. On the file's own state #4 now lies within 0.0003 mm of the file's state after it (98 faces, as the file's), and #5 on that result within 0.0016 mm of the file's state after #5 (108 faces, as the file's). | mitcad#5010 |
| 648b0272 | #6 | The rounding itself: it failed on the file's state as on the replay's, from port patch 4702 on. It rounds an arm's end face's outline with 3 past a chamfer's foot rounded with 2, tighter than the ball; 4702 splits the chain there, and the ride check took the chamfer's piece, whose contact crosses the top rounding's 0.2 from its end, as riding on it. Port patch 5271 has the check sample the contact's ends too: on the file's state the rounding builds valid with 114 faces, as the file's state after it, the result of the chain before 4702 face for face. | mitcad#5271 |
| 5ef2dbd5 | #91 | Now agrees within 0.01 mm. The corner faces off were reported as #90's (0.044 mm) and #37's (0.031 mm). #90's belong to definitions that were not taken (below). #37's corner is the final body's 0.026 mm: the corner kind of 547b68ad's #56, which port patch 4997 builds as the file does (below). | mitcad#4933, mitcad#5118 |

A corner of roundings of one radius at a vertex of more than three edges,
where one ball touches every face round the vertex, is now that ball's
sphere (port patch 4865). It was the plate's B-spline approximation before.
None of these four corners is of that kind.

A lone rounding ending at a vertex of more than three edges, where the face
across the edge one contact ends on and the rounding's other face meet at
the vertex only (a chamfer between them there), is now cut by that face's
surface alone: the face grows down over the cut and meets the other face
from the vertex to the contact's end (port patch 4930, mitcad#4930). It was
the plate's filled patch before. That is 3a5fe9db's #21 at both ends of its
chain.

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
  agree there. (Dumps now carry the item number, and the bodies taken are
  written too, `f3d-history.md`: the first trace's were written over by a
  later item of the same name in another component.) Two roundings of one
  radius meeting at a convex vertex whose third edge is left sharp give
  no patch at all (they are cut along their intersection; DRAW on a
  tilted prism), so this corner is a different layout.
  It is the layout of 547b68ad's #56 (mitcad#5118): each corner face
  rounds the end face's edge along the profile's convex corner arc, which
  is tighter than the ball, between the cylinder that rounds the side
  plane's edge (1.83 mm², the file's 1.93) and the torus along the next
  side (2.40 mm², the file's 2.45). Port patch 4997 (a tight corner beside
  a cylinder along it, built as the corner's own ball rolled between the
  roundings) builds it as the file does. While the patch was in dev
  (15.12.2026), #37's new faces lay on the file's within 0.01 mm in the
  import's own check, and #37 run on the file's own state before it gave
  a corner face of 1.080 mm², 0.001 mm off (DRAW on the dumped states,
  mitcad#5047); the plate's largest distance was then 0.024 mm, at the
  end of #38 (radius 2), where the file's rounding stops short at one end.
  The patch was taken out again for two regressions of other roundings
  (the rounding of a rib's end face after a rounding rolled on its far
  edge, and port patch 4931's tolerance check). Without it the corner is
  back at 1.204 mm², 0.031 and 0.028 mm off, and both maxima of the final
  comparison (the replay's 0.0241 mm, the file's 0.0257 mm) lie in that
  face's box at x = −6.6, z = 160.4. The row keeps its 0.026 until the
  patch comes back with mitcad#4997.

#### 916fb62a: the rounding #7's corners (mitcad#4941)

The 200 extra faces of 14.12.2026 ("#7 in about 200 pieces") are gone.
Since bundle-dev-908 every check has the file's face counts (59 and 31),
and #7 takes 3–4 s where it took 10–13 s. No run was made to name the
change that ended them.

#7 is a 1 mm rounding along the whole outline of the mount's end face
(eight edges). On bundle-dev-920 the check takes it by its faces: "its
main faces lie on the file's within 0.01 mm; only corner faces differ".

- The bodies before it are the file's. The face counts agree, #6 matched
  its state to 2e-4 mm³, and at each off point the replay's body before
  #7 and the file's state before it lie equally far away (0.3478 and
  0.3481 mm). So the cause is not upstream. No run on the file's own
  state was needed, nor made: the import lab is out of use, and a retry
  on the stored bodies is made only for an item that fails.
- Its main faces are the file's: two tori of 45.23 mm² (17.75 / 1.0)
  along the large cylinder and two cylinders of 39.87 mm² (1.0) along the
  flat sides.
- Its four corner faces lie where the outline runs over #6's roundings.
  Those are convex, of 0.5 mm, along the extrusion, and their edges with
  the end face are 1.16 mm long. The rounding's radius exceeds that face's,
  and a 1 mm ball touching the end face cannot stay tangent to a convex
  cylinder of 0.5 mm. So no rolling-ball surface runs there. The kernel's
  rounding makes a B-spline face of 1.87 mm² at each corner, and the file a
  face of 1.43 mm². They lie 0.063 mm (the replay's from the file's) and
  0.067 mm (the file's from the replay's) apart. The new faces' total
  area nearly agrees (7892.72 against 7893.18 mm²).

No later item touches those corners, so the final body keeps them. The
rows' `surface deviation:` is 0.07 mm for them, not the 0.057 mm measured
on 14.12. The fix is to build the file's corner in the rounding
(mitcad#4991). The final comparison measured the mount body one way only:
561 of the replay's points in its 10 s on bundle-dev-920 and 579 in the
checks of 15.12.2026, none of the file's in either. So it read 0.0000 mm
(0.00001 mm) and missed the corners, although the checks of 15.12.2026
showed #7's four corner faces 0.063 and 0.067 mm off and the mount's
volume 0.17 mm³ below the file's. It now measures both sides in turns,
every face first (mitcad#4992, above). The derived body (#0, the
file's own bodies) is measured by its points since mitcad#4936.

Port patch 4991 builds the file's corner (mitcad#4991). The file's corner
face is the ball of #6's radius (0.5 mm) rolled between #7's cylinder
along the flat side and its torus along the large cylinder. The rounding
now splits its chain at #6's rounding and makes each corner that canal
surface: in the OCCT lab, on the file's state before #7, 1.4302 mm² per
corner (the file's 1.4297), within 0.00042 mm of the file's body, and
the file's corners within 0.00061 mm of the result. The rows drop their
`surface deviation: 0.07`.

### Faces in pieces where the file keeps them whole (mitcad#4831)

The pieces lie on one surface and their areas add up to the file's face.

| Design | Faces (replay / file) | First departure | The pieces |
|---|---|---|---|
| 0974db2f | 154 / 152 (16.12.2026); 152 / 152 since mitcad#5267 | #24 rounding | #23 has the file's faces since mitcad#4850; #24 made two faces more than its state: two roundings over the half cylinders' ends each in two B-spline pieces whose ranges of u differ, joined since mitcad#5267 |
| 49ccc315 | 272 / 228 and 230 / 227 (15.12.2026) | #23 extrusion (the second body) | its big cylinder of the pattern's copies: four pieces the merge leaves apart, three faces more to the end; joined since mitcad#5044 (below) |
| 916fb62a | 31 / 31 and 59 / 59 (15.12.2026) | #4 extrusion | a cylinder in two closed bands, which the merge leaves apart, up to the rounding #6; joined at #4 since mitcad#5044 (below) |
| 99ef321f | 150 / 150 (15.12.2026) | #13 mirror | joined since mitcad#4831 |
| 5ef2dbd5 | 51 / 50, 88 / 88, 229 / 229 (15.12.2026) | #74 rounding | a full round's two quarter cylinders (0.603 mm2 each) where the file has one half cylinder of 1.206 mm2 |
| 547b68ad | see above | #23 rounding | a spline rounding face in two halves (18.70 mm2 each against the file's 37.41), each on a B-spline surface of its own (degrees 13 and 14 along v) |
| de8a0396 | 96 / 94 (15.12.2026; 97 before mitcad#4936) | #11 rounding (the knob's first departure), then #25 | spline rounding faces in two and three pieces, each on a B-spline surface of its own; the two faces more a rounding along an edge cut in two by a seam, joined since mitcad#5070 (below) |
| f9d6d78a | five faces more in four bodies | #24 rounding | a torus face in two (31.36 and 1.29 mm2 against the file's 32.64), kept apart by the rule of mitcad#4542: at an end of the edge between them the plate's face and an earlier corner rounding's cylinder meet; joined since mitcad#5070 (below). The other three: closed bands on one cylinder at #48 and #51 (an extrusion's side above a frame piece's imported face), joined since mitcad#5098 (below) |
| 6dfd7329 | see above | #18 rounding | cylindrical faces in pieces |
| 4365a039 | 31 / 30 | #19 rounding (its edge read since mitcad#6120) | one face more |
| 9c3751cd | 41 / 39; 39 / 39 since mitcad#5884 and mitcad#5964 (bundle-dev-1187; the row's face difference 0 since mitcad#5984) | #65, #66 roundings (#64 and #65 counted from #0) | two rounding faces in two pieces each (16.478 and 0.222 mm2 where the file has 16.689); their corner patches splines where the file has spheres |
| 437b1356 | 162 / 126 (23.12.2026); the row asks for 126 / 126 since mitcad#6284 | #11 rounding, then #24 | a groove's floor rounding in three faces (0.449, 11.874 and 0.538 mm2) of rational and quasi-angular sections, in six grooves; #24's rounding along it in five faces where the file has one (f3d-rounds-4.md, "A groove's floor rounding as one face") |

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
- 0974db2f: the halves of the two mouths' full rounds were grouped, but the
  face OCCT's merge made of them did not check valid (wires nested
  wrongly at one mouth, a wire not closed at the other): each quarter had
  a degenerated corner edge of about 1e-13 mm, which the join now leaves
  out before the merge (mitcad#4850). #23 has the file's 83 faces; the two
  faces more were #24's own, joined since mitcad#5267, so the final body
  has the file's 152 faces.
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
- 916fb62a's mount, "within 0.00001 mm" in the checks of 15.12.2026, was
  a comparison cut short by its time (mitcad#4992, above): its rounding
  #7's four corner faces (1.87 mm2 each) lie 0.063 to 0.067 mm off the
  file's (mitcad#4941). Both rows give `surface deviation: 0.07`.
- 9e53857a (mitcad#5334, from the bundle check of 16.12.2026: 51 faces
  against 45): the pieces of a rounding's face on B-spline surfaces of
  their own went on from one another along v within 1e-13 mm, but their u
  ran over other ranges (0..1.61 and 0..5.23), which `spline_goes_on`
  refused; the next piece's u is now mapped linearly onto the first's.
  The tube's wall, a band of two pieces on one cylinder, made one face
  0.016 mm2 (0.0004 %) smaller than the pieces, the file's own area for
  it, which the 1e-6 of the band's join refused; it now takes a strip of
  the import's geometric tolerance along the outer edges
  (`band_area_matches`). The bundle check of 17.12.2026 still had 49
  faces: the rounding #14's pieces along the web's side (0.89 and 3.08
  mm2 at each tube, one face in the file) were kept apart by the rule of
  mitcad#4542, their contact passing from the web's side onto the
  rounding of the web's end, a tangent face of the same feature that the
  import makes before them as it rounds the feature's sets of edges in
  turn. The rule now passes over two tangent elementary faces of which one
  is the same rounding's (`within_the_rounding`). Left: one piece at each
  tube that port patch 4024b fills the cut rim of the rounding #27 with,
  on a surface of its own (`face difference: 2`).

What the new trace lines showed, and what mitcad#5044 changed (the
traced imports of the bundle checks of 15.12.2026; the trace numbers items
one higher than the rows here):

- 49ccc315, 916fb62a: the pieces lie on one surface object, one of them
  closed round the cylinder (49ccc315: the big face and three strips of
  the pattern's copies in notches of it, the strips' parameters from 6.87
  to 7.67 where the big face runs from -0.79 to 6.49; 916fb62a: a band
  from 0.55 to 6.83 and a piece from 6.98 to 8.73). Each piece had its own
  curve on the cylinder for the edges between them, a turn apart, so the
  edges looked like seams ("closed (a seam)" in the trace even for a strip
  0.015 rad wide), and the merge kept them. The join now moves the curves
  by whole periods so that the pieces meet on one curve
  (`periods_aligned`, test `geometry.join_pieces_a_turn_apart`): 49ccc315's
  second body has the file's 227 faces, and 916fb62a's cylinder is one
  face from #4 on.
- 0974db2f: at the mouth whose join gave a wire not closed, one quarter
  cylinder's wire jumps a turn and back (three of its seven edges' curves
  run from 0.64 to 1.57, the other four from 6.28 to 7.85); the same
  alignment puts them on one turn. At the other mouth (wires nested
  wrongly) the pieces' wires run on, but each ends at a corner on an edge
  of about 1e-13 mm (from v = -3e-14 to 0): the joined face's wires were
  nine edges and one, the one most likely that edge, closed on itself. Such
  a wire is now put into the other wire at its vertex
  (`with_loose_loops_in_wires`); the refused join's trace gives a
  one-edge wire's length and vertices if it is still refused. Since
  mitcad#4850 such an edge that goes nowhere is left out of its piece
  before the merge, and #23 has the file's faces; the loose-loop repair
  stays for a wire the merge still closes on itself. The two faces more
  were #24's, joined since mitcad#5267.
- 547b68ad: the rounding #23's halves are on B-spline surfaces whose u
  runs over 16.0903 and 16.0929, their rows meeting within 1.4e-14 mm with
  u mapped linearly, and the join wanted the same knots. The join maps each
  later piece's u onto the first's range (every point kept; the same
  mapping as mitcad#5267's, which came to dev first and is the one kept),
  so the halves join; the 3 left are the emboss's sides.
- de8a0396: 96 faces against 94 since mitcad#4936. The B-spline pieces
  the trace lists as meeting are roundings of other edges of one chain
  (their u over 5.47 and 3.79), which the join rightly keeps apart; what
  makes the two faces more is mitcad#5070's.
- 5ef2dbd5: the full round's two quarter cylinders (0.603 mm2 each) share
  no edge, one vertex only ("sharing edges of none, 1 vertices"): no join
  of faces can make them one. Between them the rounding's corner is a
  B-spline patch (3.142 mm2) where the file has a sphere of that area; the
  conversion of that walked face to a sphere was left because the body did
  not check valid. mitcad#5070.
- f9d6d78a: at the vertex where the rule of mitcad#4542 keeps the torus in
  two, the two other faces are the plate's face, which the rounding
  touches (0 rad between the normals), and the earlier corner rounding's
  cylinder at right angles; at the rail's ends of 36f79fb9, where the file
  keeps two faces, it is the same: one of the rounding's own faces touched
  and a wall at right angles. The normals do not tell them apart; the
  corner rounding's cylinder goes on smoothly from the rounding's other
  face, the rail's wall does not, which is the criterion to try. mitcad#5070.

What mitcad#5070 found and changed (the traced imports of the bundle
checks of 15.12.2026; the trace numbers items one higher than the rows
here):

- f9d6d78a: the criterion is in the join. At an end of the edge between
  two pieces of a rounding, where one of the two other faces is the face
  the rounding touches and the other, at an angle to it, goes on
  tangentially along an edge from one of the faces the rounding was made
  between (read from the rounding's name `…:fillet(E{A|B}…)`), the contact
  does not change face, and the pieces are joined (`goes_on_from_rounded_face`
  in `geometry/src/face_join.cpp`, test
  `geometry.join_rounding_contact_change`). The torus of #24 then is one
  face in the plate and its mirrored copy (two faces of the five). The
  rail's ends of 36f79fb9 stay in two: the wall does not go on from the
  rail's faces, and where the other two faces are both touched (the rail's
  rounding against the foot's B-spline roundings) the rule holds as before.
  The 9f94df34 and de8a0396 vertices traced with the same line are not of
  this kind (9f94df34: a plane at 2.03 rad that does not go on from the
  rounding's faces; de8a0396: two faces both touched). The other three of
  f9d6d78a's five are not the torus: two at #48 and one at #51, where an
  extrusion's side is a closed band on the same cylinder as a closed face
  of a frame piece's imported body (their seams half a turn apart on the
  surfaces' own parameters), and the joined face does not check valid
  (an edge with no curve on the surface, the face unorientable; its wires
  three of one edge and one of four). mitcad#5098.
- de8a0396: both faces more come from one place. The rounding #11 runs
  along an edge that the knob's cylinder's seam cuts in two, and OCCT's
  fillet makes a face along each piece of it: two halves of 7.259 mm2, each
  on a B-spline surface of its own, where the file has one face of
  14.52 mm2. Their names differ in the edge's piece number
  (`F12:fillet(E{…}#0)#1` and `…}#1)#1`), so the join did not take them as
  pieces of one face and the trace did not list them. The rounding after
  the pattern (#25) then met the two halves at a vertex, two faces of
  B-spline surfaces, and the rule of mitcad#4542 kept its own face in two
  there. Pieces along pieces of one edge are now pieces of one face
  (`one_face_key`, test `geometry.join_spline_rounding_pieces`); the row
  goes to 0 (94 faces against 94 in the bundle check of 15.12.2026).
  Only along an open run of the edge: where the rounding's pieces close a
  ring (a hole's rim cut by a seam and rounded all round), the joined
  face would not be valid and the pieces stay apart as before
  (`rounding_rings`).
- 5ef2dbd5: what refuses the corner patch's conversion to a sphere is not
  traced yet: the trace line "walked faces left as they were: the
  converted body did not check valid" now says what failed (the face's
  names and its problems; the trace of mitcad#4927, which took the place
  of the one mitcad#5070 had added). The next traced import gives it.
  mitcad#5099.
- 0974db2f: not this ticket's any more. The mouths' halves at #23 are
  joined since mitcad#4850 (a full round's quarters at a rounding's tiny
  corner edge), and #24's two faces more since mitcad#5267 (pieces of one
  rounding whose ranges of u differ): 152 faces against 152 (table
  above).

What mitcad#5098 found and changed (the traced import of the bundle
check of 15.12.2026, before mitcad#5044 and mitcad#5070):

- f9d6d78a #48 and #51: the two pieces reach OCCT's merge on one surface
  already: both on the imported face's cylinder, u from pi to 3 pi, the
  extrusion's side above the face (v 171.6 to 188.4 against 159.6 to
  171.6), both seams at u = pi and 3 pi along one line, the circle between
  them with one curve for both. The pieces are not a period apart, so
  `periods_aligned` (mitcad#5044) moves nothing. The merge still left each
  pair apart when joined alone, and with all the body's groups it made a
  face of wires of one edge and one of four, which did not check valid (an
  edge without its curve on the surface, the face unorientable). Such a
  group of faces each closed round one cylinder is now made one face from
  its outer rims as a coil's band is (`band_joined`, mitcad#4611): on the
  first piece's surface, the rims' edges as they were, the seam put in by
  the healing (test `geometry.join_closed_bands`). The row's
  `face difference:` goes to 0. Under the trace, an edge of a refused
  joined face without its curve on the surface is now named (its length,
  kind and whether it was a piece's seam), for the next case of this kind.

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
tolerance times its box's diagonal), nor the vertices and edges that
bound such a face, also where they bound another face too (mitcad#5097;
`CompareOptions::b_sliver_width`,
`geometry/analysis/src/compare.cpp`). A sliver's points measure its
length, not its width: 64bd9e0e's stored body keeps a needle of four
planes under a micrometre wide, 2.5 mm tall, standing on a tooth's tip
where the file's rounding (#7) ends on the tip's edges; its top vertex
lay 2.107 mm from the replay's body, whose volume is the file's within
5e-7. Such a body of the file's measures was not measured before
mitcad#4936 (which measures it by its points), so the design passed in
0.89.0 and failed the 0.90.0 release check. A sliver's boundary measures
the same thing as its interior: 5ef2dbd5's rounding #38 stops 0.16 mm
short of its edge's end at one end only, keeping a 0.157 mm piece of the
sharp edge and a sliver of the start face beside it. That edge piece and
its inner end bound the neighbouring face too, and they measure how far
the sliver reaches, 0.024 mm from the kernel's rounding run on the file's
own state before #38 (DRAW on the dumped states, mitcad#5047). The
neighbours' interior points are sampled as before, so leaving out the
boundary only takes points away: no measured deviation grows. (That
design's row keeps its surface deviation of 0.026: the comparison's
maximum lies at the rounding #37's corner, seen from both bodies, and is
the same with and without those points; mitcad#5118.) The replay's own faces are all
sampled as before.

### Modelled threads (mitcad#4833)

The file's thread is a few large spline faces; the replay's is the same
surface in many pieces. The volumes agree within 1e-5; the bodies are too
large for their surfaces to be measured at the end.

| Design | Faces (replay / file) | First departure |
|---|---|---|
| 63715f45 | 116 / 38 | #4 thread |
| 9d25940d | 358 / 241 | #18 thread |
| 7b638e0c, e79e1d36, f9d49409 | 754 / 514 (and 48 / 31 in 7b638e0c and f9d49409) before mitcad#4833, the file's since (474 / 514 with 40 of the file's splits) | #51 thread |
| 3282222f | 322 / 106 | #10 tapped hole, its thread modelled |

### Splines where the file has exact surfaces (mitcad#4834, mitcad#4927)

The walked faces of a fillet or chamfer are put on their surfaces within
the walk's tolerance (`canonical_walked`, mitcad#4834). The checks of
14.12.2026 after it (bundle-dev-915 and 916, with `MITCAD_DRESSUP_TRACE`)
showed where each listed face stayed a spline:

| Design | Item | The replay's faces against the file's | Where it stayed a spline (mitcad#4927) |
|---|---|---|---|
| bd357d92 (8 / 8 faces) | #10 rounding | one torus, as the file's | converted (both halves taken as a torus within 1e-4 and joined); the row lowered to 0 |
| 4d854dcf (148 / 147 faces) | #31 rounding | a spline piece of 8.18 mm2 beside the torus of 306.30, one torus of 314.48 in the file | no trace line for it: the conversion ran only on the way through the kernel's dressup and left a face it could not fit without a word; now it runs on every way of the outermost fillet and says why it leaves a face |
| 4d854dcf | #36 rounding | splines of 9.15 mm2 against cylinders (13 after the pattern), the face count the same | a rounding of a straight edge between two arcs' sides is a cylinder parallel to theirs, about neither axis: now fitted along the axes' direction (`cylinder_along`) |
| 7b638e0c, e79e1d36, f9d49409 | #10 chamfer | eight splines of 6.69 mm2 against eight cones | fitted as cones within 1e-4, then "the converted body did not check valid": the new curves end up to 1e-4 from vertices that kept the kernel's tolerance; vertices now cover it |
| 648b0272 | #4 rounding and later ones | spline corners against spheres | fitted as spheres within 1e-5, then not valid as above |
| 3a5fe9db | #13 rounding | a spline of 248.50 mm2 against a torus of that area | the rounding all round the boss's foot is one face closed on a seam, and every such face was left; a ring now takes its torus with the seam along its own |

The face counts of 7b638e0c, e79e1d36 and f9d49409 are the file's since
mitcad#4833 (7b638e0c's row lowered from 257 to 0).

Corner patches of spheres (mitcad#5099): 5ef2dbd5's full round #74 runs
over the corner of an earlier full round of the same radius (1 mm), and
the corner is a quarter sphere of 3.142 mm2, walked as a B-spline. It was
taken as a sphere about the axis of a cylinder beside it, which puts a
pole of the sphere in the middle of the other cylinder's edge, and the
converted body did not check valid. The sphere's axis is now turned so
that its poles lie off the face, and the walk's degenerated sides at the
corner's two points (regular points of that sphere) are taken out of its
wire. The corner patches of 648b0272 and 9c3751cd, splines where the
file has spheres, may have been refused for the same cause; their next
traced check shows it.
The face of 5ef2dbd5's face difference is not this corner: the same
round's half cylinder of 1.206 mm2 on the corner's other side is two
quarter cylinders of 0.603 mm2 on the replay, sharing one vertex and no
edge, which the join of faces on one surface does not join (it joins
across shared edges). The file's half cylinder spans the same stretch,
so the corner is not made otherwise; why the replay's two quarters have
no edge between them is for the next traced check.

### Within the tolerance, face counts the file's

These differ in volume or by the body cuts but lie within 0.01 mm of the
file's, with the file's face counts:

- f43a378e: 0.4 mm3 of material only in the replay at each of 18 tapped
  holes (#19), whose bores stay at the hole's diameter (4.23 mm) where the
  file widens them to the thread's minor diameter (4.234 mm), a radius
  2 micrometres smaller (mitcad#4835); the projections of those bores
  carry it into the manifold body's six holes above them (its 0.002 mm of
  surface deviation and 1.9e-5 of volume). The widening is a state of its
  own after the hole's, which the import did not count: 6.4 mm³, below the
  noise of 1e-6 of the 10.5 dm³ body, at 0.87 of the bores' share; the
  hole #4 of the same body has a narrowing of the same kind (3.5 mm³, 1.04
  of its share). mitcad#4898 counts them where volume and area agree with
  the bores', and the row's `volume tolerance:` of 1.5e-5 fails while the
  manifold body keeps the narrower bores. The larger body's volume is 9e-6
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

### db73863f: each body traced (mitcad#5255)

db73863f (145 items, six components) left the corpus folder's lab queue
with mitcad#5252, every item parametric or skipped with its reason. While
it was queued, five bodies differed, up to 0.49 mm. The face counts of
16.12.2026 (the bundle check's report of the former `f3d.sweep_carried`,
whose import did not compare the surfaces) were 25 faces more than the
file's in all: the plug's body 48 against 35, the ring's 10 against 9, and
the nut's 445 against 434 (too many faces for the comparison to measure
then; since mitcad#5240 a row's surface deviation has it measured by its
points). The row gave those as its `face difference: 25` and `surface
deviation: 0.49`. The bundle checks that imported it whole with #93
parametric measured the values the row now gives (their reports and import
traces kept in the checks' work folders): bundle-dev-991 the bodies' faces
and distances, bundle-dev-1064 the ring joined by mitcad#5255's band join,
bundle-dev-1070 the nut by its points. In all, the bodies had 17 faces
more than the file's. Every body but the nut lies within 0.0074 mm of the
stored one, inside the import's geometric tolerance. The nut lay 0.4212 mm
off. Since mitcad#3375 (bundle-dev-1233) it is built without a base feature
and lies 0.0973 mm off, and the face counts are 180 apart (`face
difference: 180`, `surface deviation: 0.098`; the nut below).

| Body | Faces (replay / file) | Volume difference | Largest distance | First departure |
|---|---|---|---|---|
| plug | 41 / 35 | 5.1e-6 | 0.0057 mm | the roundings #106 (+2) and #107 (+4) |
| ring | 9 / 9 since mitcad#5255 (10 / 9 before) | -8.9e-14 | 0.0000066 mm | the full round #139, joined since mitcad#5255 |
| nut | 122 / 434 since mitcad#6284 (124 / 434 since mitcad#3375, 445 / 434 before) | 1.2e-3 (-8.7e-6 before) | 0.0973 mm (0.4212 mm before; its points) | the faces: the sweep #9, whose thread is cut into fewer pieces (before mitcad#3375 the circular pattern #138, +11); the distance: the join #19, from the file's own sweep (mitcad#6367) |
| housing | 51 / 51 | 4.5e-4 (11.2 mm³ more) | 0.0073 mm | the rounding #27, within the tolerance |
| core, sixth body | the file's | within 1e-5 | 0.0006 mm or less | — |

Since bundle-dev-1245 the nut has 122 faces, and the row gives `face
difference: 180` (the nut below).

The items below are numbered as the report and the row number them (the
trace's own item numbers are one or two higher).

- The ring: its revolution keeps the file's nine faces up to its only
  rounding, #139, radius 0.5 along both edges of a lip 1 mm thick: a full
  round. The kernel builds two quarter tori of 105.20 mm² each, both closed
  round the revolution's axis (their seams), meeting along the circle in
  the middle of the lip's end, where the file keeps one half torus of
  210.40 mm². That circle is the torus's outer equator, where its
  parameter round the tube starts again; the join placed the two pieces
  side by side in the torus's parameters (v 4.71 to 6.28 and 6.28 to
  7.85), and OCCT's merge still left them apart ("faces on one surface left
  in pieces by the merge (2 faces on one torus)"), as it did with the
  closed faces cut in two first. The band join, which builds one face from
  such pieces' two rims with the healing putting the seam in, took only
  cylinders; since mitcad#5255 it takes pieces on one torus that each close
  round its axis (`band_groups`, `closed_round` in
  `geometry/src/face_join.cpp`). The healing takes the torus's side from
  the rims' directions, and the joined face must have the pieces' area.
  Test: `geometry.join_full_round_ring`. In bundle-dev-1064 the join's
  trace has "a band of 2 faces on a torus of radii 21 and 0.5 joined into
  one face" at #139, and the ring has the file's 9 faces.
- The plug leaves its state at the rounding #106, of two edges between a
  side and an end. Each rounding is a torus face and a walked B-spline
  piece of 57.10 mm² beside it, which the conversion of walked faces leaves
  a spline: it lies on no surface about the two axes and one direction
  beside it within 0.0001 mm, none within 0.01 mm. The file's state has one
  torus face of 651.86 mm² there (594.75 + 57.10). +2. The rounding #107
  along a chain of eight edges across that end then makes, on each side,
  three B-spline pieces on surfaces of their own whose ends meet within
  1.2e-7 mm (25.85, 43.96 and 43.96 mm²), where the file has one B-spline
  face of 113.72 mm², and cuts #106's spline piece to 19.13 mm² beside its
  torus (479.99 mm², the file's 499.13 mm²). +4. The join joins pieces of
  one surface or of copies of one; consecutive pieces of a walk on surfaces
  of their own it leaves apart ("two pieces of one B-spline surface left
  apart (other surfaces …)"). Two fixes would bring the plug to the file's
  faces: the conversion of #106's walked piece onto the torus of its own
  rounding beside it, and a join of a walk's consecutive pieces into one
  surface. Neither is made yet; the row keeps their 6 faces.
- The nut's thread is cut into other pieces than the file's from its sweep
  on (#9: 146 faces against the state's 720; #24: 439 against 391, the
  file's states holding many pieces of less than 0.05 mm²), so its face
  counts compare different splits of the same surfaces until the circular
  pattern #138. The pattern is first tried on the replay's nut of 450
  faces against the file's 428. Neither of its definitions is the file's:
  the copies of the cut #136 alone come 2.4 % off the file's change by
  volume, with #137's rounding 2.8 %, a copy's face up to 0.36 mm from the
  file's in both (the copies' rounding needs an edge the original lacks;
  mitcad#3375 has it). The import then takes the file's state before the
  pattern (the base feature "brings the bodies to the file's state before"
  it) and patterns that. The result has the body's volume within 5.2e-4
  and 445 faces against 434, and no later item changes the nut. So the nut's
  0.4212 mm comes from the pattern's copies: the replay's samples at most
  0.4212 mm from the file's body, at the nut's top rim, and the file's at
  most 0.2689 mm from the replay's. The faces only in the replay's result are
  the copies' unrounded ends and sides (4 cylinders of 106.43 mm², planes
  of 1.86, 0.36 and 0.35 mm²), ten cylinder slivers of less than
  0.0005 mm² and their neighbours, where the file's copies have the
  rounding's B-spline pieces (4.84, 4.17, 6.51, 3.92, 3.48 mm² and less).
  Since mitcad#3375's tenth round (f3d-rounds-4.md) the pattern's
  definition has the edge the original lacks, rounded at the three copies
  where the file rounded it, and the row allows no base feature before
  #138. In bundle-dev-1233 the item matched its state so, the copies'
  roundings with the file's areas (4.166 and 3.493 mm² at the tops, the
  file's 4.166 and 3.477; 4.844 and 3.918 at the feet, the file's 4.844
  and 3.922).
- The nut is the replay's own body to the end since then, and is compared
  as one: 122 faces against 434 (bundle-dev-1245). The file's faces are 138
  splits and slivers and 174 more that the comparison does not take for
  splits (`face difference: 180`, with the plug's 6). In bundle-dev-1233 it
  had 124 faces and the difference was 176: the convex rounding at 162°
  came in three faces (6.021 mm² and 2 × 0.246), where the file has one of
  6.513 mm². Built in one go with the others it is that one face. The
  difference grew all the same, because the comparison had taken the
  file's 6.513 mm² face for a piece of a thread face, which added up to its
  area by chance; paired with the replay's own, it is no split, and the
  thread face adds up from two pieces fewer. The 174 are pieces of the
  thread: 411 of the file's faces are splines, 112 of them under 0.3 mm²
  and 176 of about 10.6, 11.2 or 44.6 mm², where the replay has 25 whole
  pieces of 154.36 mm² and the crests as cylinders of 45.06 and
  36.87 mm². The comparison adds up at
  most 12 pieces of the same kind of surface to a face, so it finds 8 of
  the replay's faces in pieces. The file's points lie within 0.0083 mm of
  the replay's nut. The replay's lie up to 0.0973 mm from the file's
  (`surface deviation: 0.098`) at one place, 21.1 mm from the axis at
  z 42.27 and 38° round, 20° from the nearest copy of the fin: no work of
  the pattern's, and hidden by the base feature before. The cause is the
  file's own sweep (mitcad#6367, the next section).
- The nut's difference was 176 in bundle-dev-1233 (124 faces, 140 splits)
  and is 180 in bundle-dev-1245, on the same document, because one of its
  faces is now the file's. The first copy's rounding along its side came
  in three pieces of 0.246, 6.021 and 0.246 mm², left apart as other
  surfaces: the middle one ran on 0.32 mm over the pieces at its ends.
  Port patch 6284 ends it where they start, and the join no longer takes
  the nut's cylinder, which cuts the rounding there, for a change of its
  contact (mitcad#6284; f3d-rounds-4.md, "A groove's floor rounding as one
  face"). So they are one face of 6.513 mm², as in the file (6.5125 mm²,
  at the same copy). That is 2 faces fewer. The comparison had also added the
  file's face of 6.5125 mm² up with others to a face of the thread
  (154.28 mm², 9 pieces by their areas). That face has 7 pieces now, 2
  splits fewer. The nut's area and its largest distance are unchanged.
- The housing leaves its state at the rounding #27, along the thread's
  crest up to the groove's floor: its change takes 34.73 mm³ away where the
  file's takes 46.87 mm³, while its 7 new faces (8945.3 mm²) lie on the
  file's 13 (8943.0 mm²) within 0.01 mm. The 12.1 mm³ are an average of
  1.4 µm over those faces, the thread's flanks rebuilt by the rounding; the
  body keeps the difference to the end (11.2 mm³), its surfaces within
  0.0073 mm of the stored ones. Within the import's geometric tolerance:
  no fix.

A row's `body trace:` (mitcad#5255, `f3d_design_body_trace` in
`tools/cli/f3d-design-rows.cmake`) prints, in the bundle check's log, each
body's measures and the trace's lines telling where it leaves its history
state: the items' face counts and measures against their states', the faces
only in the replay or the state, and the faces on one surface the join left
apart. db73863f's row no longer has it, its causes named above.

### db73863f: the nut 0.097 mm off at the end of a wall (mitcad#6367)

Read from the import trace and saved document of bundle-dev-1233 and from
the file's nut as an earlier check's document stores it (the state before
the pattern #138 and the one after it, the same here); nothing was run.

**The place.** The join Extrude6 (#19) adds material from z 41.93 to 43.43
between the nut's rim and an outline in the plane at the top. Part of its
inner wall follows the thread's flank (a linked spline) and goes on along a
circle of the sketch's own, which passes through a corner of the thread's
crest. The flank nears the crest's radius slowly there, by 0.065 mm for
each mm along it. The upright edge at the end of that wall is what differs:

| | The file | The replay |
|---|---|---|
| the crest's radius in the sweep's profile (#8) | 21.124727 mm | 21.124727 mm (the solve moves it by 6e-14 mm) |
| the crest's radius along the swept thread (#9) | 21.1224 to 21.1330 mm: 21.1330 at the ends of its pieces, 34.6° apart, and less between them | 21.1247 mm throughout |
| the circle in the join's sketch (#18) | 21.13297 mm | 21.12473 mm |
| the corner where the linked flank and crest meet | radius 21.12681 mm, 6.2 µm inside the circle | on the circle |
| the wall's end edge | (16.6355, 13.0331), where the flank crosses the circle | (16.5691, 13.1041), at the corner |

The two edges are 0.0972 mm apart, the comparison's whole deviation (its
point is the middle of the replay's edge). The corners themselves, in the
two sketches,
lie 2 µm apart. The 6.2 µm between the file's circle and its own crest,
over a slope of 0.065, move the crossing by 0.095 mm; the rest is the 2 µm.

**The first item off there** is therefore Extrude6 (#19), on the sweep's
difference of up to 8.2 µm, which the import carries on within its
geometric tolerance. No later item touches the place. The checks of the
states (#19's own and those up to the state before #138) say 8.3e-3 mm
because they measure points inside the faces, at most 16 on each
(`body_distance`, `core/import-replay/src/geometric.rs`): the place is the
last 0.097 mm of a wall 8.8 mm long, and the distance is largest on its end
edge. The comparison of the final bodies measures points on the edges too.

**Not changed.** The replay's crest is the profile's, which a thread swept
from that profile has; the file's strays from it by the sweep's own
approximation. Ending the wall where the file does would take the file's
error over into the replay's circle or crest. The row's `surface
deviation:` is what remains, 0.098.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| the nut's items parametric, no base feature among them | 24 / 24 | (#7 and #130 build no geometry) |
| the file's points within 0.01 mm of the replay's nut | 3818 / 3818 | |
| the replay's largest distance from the file's nut | 0.0972 / 0.01 mm | the file's crest, up to 8.2 µm outside its own profile, at the end of the join #19's wall |

### A row's accepted deviation (mitcad#5907)

A design row may accept a known deviation of one stored body whose cause
is traced to the file's own construction and which the owner accepts:

    accepted deviation: <mm> mm on the stored body of <faces> faces: <why>

The design check passes it to the import as
`MITCAD_IMPORT_ACCEPTED_DEVIATION=<faces>:<mm>` (its own run and its
probe's). The comparison of the final bodies (`compare_bodies`,
`core/import-replay/src/refs.rs`) then measures the stored body of
`<faces>` faces by its points alone up to `<mm>`. Its boolean differences
run only past that distance (`booleans_above`, otherwise the import's
0.01 mm), and the trace does not cut it. The trace says so on its lines:
the comparison's "its boolean differences only past the <mm> mm the
design's row accepts", and the cut's side "not known: its deviation up to
<mm> mm is accepted by the design's row". Every other body keeps 0.01 mm,
and an import outside the design checks has no such variable. The row
reader (`tools/cli/f3d-design-rows.cmake`) wants `<mm>` above 0.01 mm and
within the row's `surface deviation:`. That figure still holds the body:
it is measured as before, and only its booleans are left out. The row also
needs the why in words.

5ef2dbd5's plate (229 faces) is the first: 0.0216 mm at one tab end, where
the file's rounding #38 ends otherwise than at the other, mirrored end on
the same input, and #39 follows it (f3d-rounds-4.md, "#38 and #39 of
5ef2dbd5 on the file's own states"). Its booleans never finished in their
time (mitcad#5280) and kept the design over its 15 s after the replay. The
row accepts 0.025 mm, the measured distance with a margin for the
sampling, within its surface deviation of 0.026. With it the design takes
7.39 s after the replay, the plate's comparison 3.95 s of it
(bundle-dev-1212, 22.12.2026, mitcad#6086); before it 28.38 s and 15.51 s
(bundle-dev-1209).
