# mitcad-tetmesh

The analysis mesher of simulation studies (mitcad#1335 section 7.1,
mitcad#2630): a body's closed, named surface triangulation in, its mesh of
quadratic tetrahedra (tet10) for `mitcad-fea` out, with the body's faces,
edges and vertices found in it and the checks after meshing. No OCCT, no
kernel and no model types; the model names what the indices stand for
(`core/model/src/simulation/mesher.rs`).

## The decision (owner, 27.11.2026)

The tet meshing does not wait for the model's own kernel (mitcad#1767):
the volume mesher is FieldCraft's (`third_party/fieldcraft`, vendored at a
pinned commit, MIT OR Apache-2.0 used under MIT), on a surface MitCad makes
from today's OCCT bodies. This replaces mitcad#1335's decision (a) of
19.11.2026 (our own surface mesher through new `Kernel` queries, after the
own kernel) for phase 1. FieldCraft's code is read and used under its licence.

## The pipeline

1. **The surface** (`surface.rs`, the one interface to the geometry): a
   closed, consistently oriented triangulation whose every triangle
   carries the index of the body's face it lies on, the points along an
   edge shared by the faces on either side (so the faces conform), each
   face's exact surface where it is a plane, cylinder, cone, sphere or
   torus, a finer triangulation of the same body for the other faces, and
   the body's volume. `SurfaceMesh::check` refuses in words a surface that
   is not closed, has triangles facing opposite ways along an edge,
   triangles of no area or faces inwards; the model refuses that body
   alone and meshes the others.
   Today the model makes it with the kernel's triangulation at analysis
   tolerances (`MeshSizes::surface_tolerance`: facets turning by less than
   an element's arc and within a hundredth of the smallest element of the
   surface; the reference a tenth of that), its faces' surfaces and the
   body's volume. **The own kernel later:** mitcad#1767's kernel supplies
   the same `SurfaceMesh` for a body, in the model's `analysis_body`, and
   nothing after it changes: neither the volume mesher nor the studies.
2. **The volume** (`volume.rs`, `fieldcraft.rs`): behind the
   `VolumeMesher` trait, FieldCraft's mesher: the surface in a canonical
   order (the mesh depends on the geometry only, not on the order of the
   faces), its constrained Delaunay tetrahedralisation with the boundary
   recovered (exact predicates), then rounds of Delaunay refinement to the
   size field and smoothing, with boundary points kept on their faces'
   exact surfaces and curves (on the triangulation for the other faces),
   the improvement of the worst elements, and tet10 elements whose
   boundary mid-edge nodes lie on the exact geometry, an element that
   would not be valid by FieldCraft's certified Jacobian test keeping
   straight edges there (counted). Then the elements' radius ratio is
   improved (`optimize.rs`, below). The size field: the largest element
   (a twentieth of the box diagonal by default), the curvature (an
   element's arc, 90° over the elements per quarter turn), the smallest
   element, the growth between neighbours, and local sizes on faces, edges
   and vertices, graded, and exact near the small faces and regions
   (`field.rs`, below).
3. **Curved free-form faces** (`curved.rs`): the boundary mid-edge nodes
   on the faces that are not analytic, and on the edges between them, go
   onto the reference triangulation; an element that would not be valid
   then has its moved nodes backed off half, a quarter, then all the way
   (counted as straightened). Not valid is also an element that is nearly
   flat: its Jacobian somewhere below a tenth of its straight-sided shape's
   (`mitcad_fea::element::NEARLY_FLAT`, mitcad#6764; a stress read there was
   80 times too high). FieldCraft's placement and the improvement take any
   positive Jacobian, so the elements they left nearly flat have their curved
   edges backed off the same way last; `snap_vertices` and the splits of
   `chords.rs` make none.
4. **Edges and vertices** (`entities.rs`): a boundary edge between
   triangles of two faces lies on an edge of the body; the segments of a
   pair of faces are cut into chains at the nodes where three or more
   faces meet (the vertices), one chain per edge; the model names them.
5. **The checks** (`checks.rs`, shown in the mesh info): the mesh's volume
   against the body's (the relative difference), the largest distance of a
   boundary node from its face's exact surface (or the reference), the
   faces with no boundary triangle, and the quality: dihedral angles,
   radius ratio (its least, mean and distribution in tenths), scaled
   Jacobian, the curved elements' smallest Jacobian over their straight
   shape's, slivers, straightened edges and nodes left short of their
   surface.

Cancel and progress: a `MeshControl`, whose cancel flag the volume mesher's
loops check. Bodies meshed at the same time each have one of their own from
the run's (`for_body`), which cancels them all; `step` says which of the
mesher's stages a body is in (`MeshStep`: its surface read and divided, the
volume filled, the elements sized, refined, improved, fitted to the surface
and smoothed) and its round, for the user who waits (mitcad#6747). The model meshes each body of a study on a
thread of its own (as many at a time as the machine has cores).

## Tests

`tests/mesher/mesh_bodies.rs`, on surfaces built in the test (`support`):
a box's valid mesh with its six faces, twelve edges and eight vertices,
its volume exact and its nodes on their faces; surfaces not closed, facing
inwards or with a triangle turned refused in words; cancelling; a quarter
tube's cylinders kept exact; a free-form face's mid nodes on its reference;
the solver on a generated mesh: Lamé's thick tube (bore displacement within
1 %, hoop stress within 3 %).

`tests/mesher/vendored.rs` (mitcad#3240): the vendored FieldCraft
sources and licence texts are the upstream commit's unchanged, their git
trees and blobs recomputed from the files against those
`third_party/fieldcraft/README.md` names.

`tests/mesher/verification.rs`: the verification cases (linear
static, and since mitcad#3332 modal, buckling, heat and thermal stress) as
reference tests of our solver (`tests/fieldcraft-cases/README.md`: which
are run, which pass, and why the others are not).

`core/model/src/simulation/tests.rs` names a meshed box's faces, edges and
vertices, meshes and solves a study in a solve job, and refuses a body that
cannot be meshed; `cli.simulate_cantilever` solves the cantilever of
`tools/cli/tests/simulation_study.json` on the real kernel.

## Against the stored reference meshes (mitcad#3881)

mitcad#1335 section 16 (criterion 2): the statistics of reference meshes of the
same bodies at the same element size are kept in the private test files
(`MITCAD_MESHER_REFERENCE`, written by
`tools/mesher-reference/netgen-reference.py`; `tools/mesher-reference/README.md`).
The model's `simulation_mesh_body` query meshes one body for its checks
alone (`mesher::body_mesh_checks`) and, given a reference, says where this
mesh is worse (`core/model/src/simulation/reference.rs`: faces, the worst
element, the quality distribution, the volume); `cli.mesher_reference`
runs it on every stored body.

## The diagnosis (mitcad#5585)

`diagnosis.rs`, for a body whose mesh has far more elements than the
reference's or takes long. `size_report` reads the size field the mesher
uses (`fieldcraft::quality_options`, the same settings as the mesh) without
meshing: each source of its samples apart (the curvature of the exact
surfaces, the curvature estimated from the free-form faces' triangles,
thin walls, local sizes) with its smallest size, the faces whose samples add
the most elements, and the element count of each field: the integral of
6√2 / h³ over the body's constrained Delaunay tetrahedra, each bisected
until it is no longer than twice the size there. `expected` is about how many
elements the mesh will have, which a study's estimate shows: 0.84 for each of
the whole field's regular ones (mitcad#7085), and 1.95 for each triangle of the
sized surface less what the volume's count holds for it (`PER_TRIANGLE`). In a
wall thinner than its elements each of them is as flat as the wall, so their
number follows its area (mitcad#7092), and what the volume holds for a triangle
is what lies behind it, half of the wall there. In a wall of 1.26 sizes and more
(`walls.rs` looks no farther) it holds the regular triangles' share, 2.31 for
each square of the size. Halving a body's edges can leave more triangles than
that, and the elements behind them are smaller too: a cube of 10 mm at 0.87 mm
has 3.9 for each square and was 28 % low while its volume alone was counted
(mitcad#7760; `tools/mesher-reference/README.md`, "What the estimate counts").
The 1.95 is for elements the refinement divides. In a thin wall it may leave
them as they are: a prism between two facing triangles is three tetrahedra, 1.5
for each triangle (`PER_WALL_TRIANGLE`). `divided_corners` judges the constrained
Delaunay tetrahedra by the refinement's own rules, and a corner of a thin wall
that touches none it would divide counts 1.5. A plain plate of 60 x 40 x 3 mm at
5 mm has 927 elements and was counted 36 % high without that.
A face narrower than its elements, as a ledge round a frame, gets smaller ones
than the field asks (mitcad#7232): an element there has corners on both of the
face's long edges, and the refinement divides one whose circumscribed sphere's
radius is over twice its shortest edge, unless that radius is under half of the
field's size. The estimate therefore takes the larger of twice the width and
half of the field's size there (`narrow_faces`), graded from the face as the
field is; the mesher's own field stays as it was. `smallest` is the smallest
size a source asks for or such a face makes, none when nothing makes the mesh
finer; a drop study's step is estimated from it (mitcad#8063). A frame with walls of 2 mm and
ledges of 1 mm meshed at 3.9 mm was 48 % low without it.
`elements_of_size` is the number known at once, without sizing the surface: the
larger of the volume's count at the largest size and 1.5 for each triangle the
sized surface has by its area, about 3 for each square of that size
(`TRIANGLES_PER_SQUARE`, mitcad#7099).
`run_report` meshes the
body under a time limit (`fieldcraft::mesh_observed`, which names its own
stages in the progress around FieldCraft's) and says each stage's time, read
from the progress every 10 ms, the tetrahedra the refinement started from,
the refinement and improvement counts, the elements by their mean edge over
the field's size, and the faces with the most boundary triangles under half
of it. Since mitcad#5558 the run also says where the constrained Delaunay
tetrahedralisation added points on the sized surface's edges (its Steiner
points by face, on edges inside a face or along its border), the worst
element's quality stage by stage in FieldCraft's own measure (the
tetrahedralisation, each improvement pass, the mesh on the exact
geometry) and the five worst elements by radius ratio with where they
lie (their faces and corners on the boundary, the body's faces there,
their shortest edge over their longest, their size against the field):
the first place where the mesh is worse than the reference mesher's.
The model answers both as `simulation_mesh_body`'s `diagnose`;
`tools/mesher-reference/diagnose.py` runs it over the reference bodies.
Tests: `tests/mesher/diagnosis.rs`.

## The surface sized to the field (mitcad#5585)

`surface_sizing.rs`, between the surface in canonical order and the
constrained Delaunay tetrahedralisation (`fieldcraft::prepare`). The
kernel's triangulation follows the geometry only: a plane face with holes
is a fan of long, thin triangles, a long face a strip as long as the face.
The tetrahedralisation keeps every surface edge and splits one whose
diametral sphere holds another surface point, so on a plate it put points
at the plate's thickness along every long edge, many times what the field
asks, which coarsening could not take out of the boundary again (a 5 mm
plate at 12 mm: 85 000 tetrahedra before refinement for a field of about
10 000 elements, 29 s of the time); on long profiles it exceeded the 50 000
points the tetrahedralisation may add, and the body was refused as if its
mesh needed too many elements (the diagnosis of the reference bodies).

The surface is now made of triangles of the field's size first: an edge
longer than 4/3 of the field's size at its middle is split there, the
longest against its size first, and the edges inside a face are flipped to
the Delaunay criterion, round after round until no edge is too long. An edge
inside a face whose middle lies nearer to a corner facing it than 4/5 of the
size waits for the flips and is split only when nothing else changes
(mitcad#7364): with both long edges of a needle split at once, each round
made three of it where its half length asks for two. Along the roundings of a
reported tube of 26 x 51 mm with walls of 1.5 mm that was nearly twenty times
the triangles its size asked for (358 958 of the 558 given, 344 831 of them
needles), and its tetrahedralisation reached the points it may add. That
refusal now says that the walls are too thin for the elements and no longer
asks for a larger element size (`fieldcraft::constrained_error`). The
field (`field.rs`, below) is made with the mesh's own settings and read at
the surface's points; the kernel's few points on a long face miss a
curvature or a local size in its middle, so the sizing runs in passes (at most
four), each reading the field from the surface the last one made. The
surface keeps its shape within the triangulation's tolerance
(`MeshSizes::surface_tolerance`): a new point is the middle of an edge (on
the edge between two faces for an edge there), and an edge is flipped only
between two triangles of one face, always when they lie in one plane and
on a curved face when the new pair lies within half the tolerance's
deviation of the old one (the distance between the two diagonals), its
triangles turn from the old pair by less than the tolerance's angle and they
cross no other triangle. Such a flip, and a collapse of the remeshing below,
is measured against the facets it replaces, so many of them could take a facet
any way from its surface: along the reported tube's roundings (4.5 mm outside,
1.5 mm inside) each side came to one facet over the quarter turn, those two lie
in one plane, and both the remeshed surface and the one sized without the
remeshing crossed themselves (mitcad#7364). So neither may take a facet of an
exact curved surface deeper under it than the facets it replaces where another
triangle lies within twice that depth (`Work::no_room`): a wall keeps at least
as much as the facet went into it. Edges
between faces and sharp edges are never flipped. Without the flips on
curved faces, the kernel's needles there (strips along fillets, three
corners nearly in line at a trim) were only split into more needles; with
planar flips only, the sized surface was refused by the limits of the
tetrahedralisation or of the surface's check on 15 of the 30 reference
bodies diagnosed, mostly bodies with fillets, tori and free-form faces. The volume
mesher puts the boundary points onto the exact surfaces afterwards, the
new ones as the kernel's own. At most a million points (the volume
mesher's own limit); the diagnosis reports the counts and the needles
(triangles with an angle below 5°) before and after (`SurfaceSizing`).
When the sized surface's tetrahedralisation is refused, the diagnosis says
why and the face nearest the place where it stopped (`Refusal`: its kind,
radius, triangles and needles), and reads the field's counts on the
kernel's surface's tetrahedralisation instead; the mesh itself is refused.
Tests: `tests/mesher/surface_sizing.rs`.

The size field (`fieldcraft::quality_options`) is the study's settings
only: the largest and smallest size, curvature, growth and local sizes, as
mitcad#1335 section 7.1 lists them. FieldCraft's thin-wall sizing
(`proximity`) is off (`WALL_FACTOR` 0). At the thickness itself
(FieldCraft's default) it asked up to 40 times the reference mesher's
elements (a 0.1 mm sheet at 1.3 mm). At three times the thickness (an
element across a wall that long is still within the refinement's
radius–edge bound) a diagnosis run of the 27 reference bodies that had
not meshed met the same bodies meshed as without it, but thin plates
asked five to seven times the elements and took six times as long
(mitcad#5585). The improvement's vertex insertions are limited to half
the constrained tetrahedralisation's tetrahedra (`INSERTIONS_PER_TET`, at
least 1 000) instead of FieldCraft's 50 000 for every body.
`MITCAD_MESH_WALL_FACTOR` (a factor, 0: off), `MITCAD_MESH_INSERTIONS`
and `MITCAD_MESH_IMPROVE_PASSES` (the improvement's most passes,
FieldCraft's 10 by default; its later versions end the schedule by its
own rule with 200 only as a bound, mitcad#5842) set others for
comparisons. Test: `tests/mesher/diagnosis.rs`.

### The size field near small faces (mitcad#sim-mend-mesh)

The field is `min(largest, min_i (h_i + g d_i))` over the sizes `h_i` the
curved faces and the local regions ask for, `d_i` the distance to each and
`g` the growth. FieldCraft bakes it into a grid of at most 128 steps along
the body's diagonal, whose nodes hold `h_i + g d_i` and which is read
between them: a face smaller than a few steps never read its own size
back. A fillet of 1 mm on a body of 360 mm got 0.73 mm for the 0.39 mm of
four elements per 90° (2.1 per 90°, the peak stress 8 to 15 % low), and a
refinement of every size by 0.7 refined it by 0.84 to 0.91 only.

`field.rs` keeps the sources in a tree of their boxes and takes the
smallest of them and the grid: exact within 1/64 of the diagonal of a
source, the grid's farther away, so meshes without such faces stay as they
were. A face with an exact surface asks at its triangles and not at their
corners alone (a fillet's are as long as the fillet), and a ring's inner
side asks by its own smaller radius `R − r` where that is below the
tube's.

FieldCraft's `quality_mesh` makes its field itself and takes none from
outside. `quality.rs` runs its public stages in its order on this field,
the vendored copy unchanged. The smallest element, a fiftieth of the
largest unless the study sets it, is still a floor under the curvature.

One the study sets gives way on hollow curved faces with an exact surface
(holes, inside roundings; `hollow_sizes`, mitcad#6764): they get at least
three elements per 90° (`sizes::HOLLOW_LEAST`), as long as those are not
smaller than a fiftieth of the largest. On a plate with a 4.5 mm hole meshed at 12 / 4 mm one edge
spanned 111° of the rim and the largest stress read 19 % low. Three per 90°
read the peak round a hole in a stretched plate at least 0.91 of the exact
one, two as little as 0.80. `chords.rs` splits an edge across such a face
below the smallest element by the same rule. Outside roundings, which raise
no stress, free-form faces and a study that asks for fewer than three per
90° itself keep the smallest element.

A finer mesh (`MeshSizes::finer`, mesh convergence's "everywhere") has
every size smaller by the factor: `refined` carries it to the sizes the
mesher takes from the body itself, along its short edges and on thin
walls' concave faces, which stayed as they were (5 mm at a sharp corner
cut in a 5 mm plate in every solve, so that its rising peak seemed
settled), and the growth falls with them.
Tests: `field.rs` (the fillet's size on three bodies, local sizes, the
ring, hollow faces), `fieldcraft.rs` (a hole smaller than the smallest
element, a finer setting).

## The surface remeshed and the elements optimised (mitcad#5558)

Splits and flips alone kept the kernel's short edges and points: a
cylinder of 1 or 2.5 mm radius kept about 100 000 needles, its
tetrahedralisation needed more points than it may add and the body was
refused; a plate kept thousands of points the tetrahedralisation split
its edges at. `surface_sizing.rs` now remeshes the sized surface
isotropically (Botsch and Kobbelt): rounds of collapsing edges shorter
than 4/5 of the size, splitting those longer than 4/3, Delaunay flips and
moving each point towards the middle of its neighbours on the face's exact
surface (FieldCraft's `Tessellation`), each step kept only where no
triangle round it turns over or gets a worse angle. A collapse or a move
whose new triangles would meet another triangle of the surface is not
made either: the triangles near it are found through a grid of their
boxes and tested with FieldCraft's exact triangle test, the one its
surface check makes, so the two sheets of a wall thinner than the size
keep apart (two reference bodies crossed themselves by a collapse along an
edge 0.035 mm from the other sheet). A remeshed surface the volume mesher
still refuses is not used; that body is sized by splits and flips alone
(`unrelaxed`).

A split's middle, and a point smoothed on a free-form face, lie on the
kernel's facets, as far inside a curved free-form face as the
triangulation's deviation; the volume mesher puts the analytic faces'
points onto their exact surfaces, but a free-form face has none, and its
elements' corners stayed on the facets (the mid nodes the finish puts on
the reference then had to back off to keep their elements valid). When
the surface has a finer reference triangulation, the sized surface's
points inside a free-form face or on its edges are put onto it (`lifted`),
each only where its triangles keep their way and cross nothing.

FieldCraft's improvement leaves alone every element whose dihedral angles
are between 40° and 140°, so its mean radius ratio was about 0.75 against
the reference mesher's 0.80 to 0.85 and its worst elements lay on the
boundary, where its nodes stay. `optimize.rs` then moves the finished
mesh's corner nodes to lower the sum of their elements' inverse radius
ratios (steepest descent with a line search, a node kept where it was when
its worst element would get worse): nodes inside freely, nodes on one face
on its plane or exact curved surface, nodes on an edge between two faces
along it (a line, or the curve where two analytic surfaces meet), their
edges' mid nodes where they belong (the middle, or on the curved surface
or curve) and every element with a curved edge kept valid by FieldCraft's
certified test; corners and nodes whose edges were kept straighter stay.
A node on a free-form face or its edge moves on the reference
triangulation, where an element round it is below a radius ratio of 0.3
(mitcad#5949). Between the sweeps two elements across a face
become three, three round an edge two, or four to seven round an interior
edge the best triangulation of their ring (edge removal, Klincsek's
dynamic programme), or two to seven round an edge inside one plane face
the best triangulation of their open ring closed by the face's other
diagonal, which takes the edge's place on the face (boundary edge
removal), where that raises the smallest
radius ratio among them. Above a floor (0.5, or the body's worst plus
0.05 where that is higher) the moves and the flips are for the mean radius
ratio instead, no element falling below the floor (`optimize/goal.rs`,
mitcad#5950), and two to five faces between the same two corners are taken
out together where that is better (`optimize/multi_face.rs`, multi-face
removal). An element still below a radius ratio of 0.3 after them, or one
of the mesh's 16 worst, has one of its edges split by a new node, each
element round the edge in two, the node placed by the same
descent as the smoothing, where that raises the smallest radius ratio
round the edge (vertex insertion at an edge, mitcad#5558): a flat element
whose corners all lie on the boundary, across a thin wall or at a corner,
has no node the smoothing may move. The splits are counted with the flips.
`optimize/boundary.rs` reaches the worst elements these leave
(mitcad#5949): it splits their boundary edges on curved and free-form
faces and between two faces, the new node on the exact surface, the curve
or the reference triangulation and both boundary triangles split with it;
and it moves the worst elements' corners for the worst element round each
(the radius ratios to the power -6), a node with an edge kept straight
too, that edge's mid node going along by half the move.
`optimize/weakest.rs` names the finished mesh's three worst elements and
what their corners and edges lie on, where each corner is and how far it
lies off its surface (`MeshInfo::weakest`).
Tests: `src/optimize.rs`, `src/optimize/`, `tests/mesher/`.

`examples/mesh_surface.rs` meshes a body's surface saved by the diagnosis
(`"surface": true`) without the model and compares it with the reference
mesh: the quality and count against the reference's, the stages, and the
finished mesh's worst elements with where their corners lie.

### The crossing test on a plate (mitcad#6539)

With the exact sizes at small faces ("The size field near small faces")
the 1 mm roundings of a lid of 200 x 250 x 3 mm (`cli.simulate_owner_design`)
get elements of 1 mm all round the plate, and sizing its surface took 38 s
of a solve's 95. Not the field: a look-up opens 19 nodes of its tree and
tries 13 sources on average. A move of a point on
an edge or a curved face is tested against the triangles round it
(`Work::crosses`), and on that mesh 24 pairs of triangles a move reached
FieldCraft's exact test: those of one plane that share a corner, which
`one_side` cannot tell apart and for which the exact test is slowest, as its
quick filter never certifies a zero.

`beyond_a_side` now tells such pairs apart first, by the planes standing on
the sides of the two triangles; two triangles of one plane that do not meet
are always apart by one of them, and 0.02 pairs a move are left for the
exact test. It says "apart" only by more than round-off could hide, so the
exact test would have said the same and the surface is the same. The grid of
the triangles' boxes lists a moved triangle only in the cells new to it, and
the edges' sizes are looked up in parallel. The counts are of the finished
mesh's surface. `MITCAD_MESH_STAGES` says how long each step of the sizing
took (`surface-sized/collapses`, `flips`, `smoothing`, `snapping`, `field`,
`check`, and `look-ups` of sizes, those of the collapses in both).

Test: `surface_sizing.rs`
(`triangles_of_one_plane_are_told_apart_by_a_side`: 3 000 pairs in a plane,
each told apart exactly when the exact test finds that they do not meet).

## Thin walls' concave faces sized to their chords (mitcad#5951)

A straight edge along a concave face (a bore, the inside of a curved
shell) cuts through the hollow outside the body. The quadratic elements
put its middle node onto the face, into the wall; across a wall thinner
than the size the elements are flat, their corners on its two sides, and a
middle node moved by a large part of their height turns them over, so
their edges stay straight and the hollow's sliver stays in the mesh. On a
thin-walled body every node lay on its face, yet 2 595 edges stayed
straight (up to 0.068 mm off a wall about 0.86 mm thick at 1.3 mm) and the
mesh's volume was 7.1 % above the body's.

The size field therefore asks, at each point of the kernel's triangulation
on a concave face, for the size whose sagitta `h² / 8r` there is 2 % of
the wall's thickness `t` (`CHORD_FRACTION`): `sqrt(8 r · 0.02 · t)`, where
that is below the study's size (`fieldcraft::chord_sizes`, a small ball
round the point among the local sizes, so the surface's sizing and the
refinement both keep it). The radius is the exact surface's where the face
is analytic, else the turn of the triangles' normals over their centroids'
distance; the thickness is FieldCraft's distance to the triangle facing
the point from across the solid (`walls.rs`). A convex face asks for
nothing (its middle nodes move out of the wall), nor does a thick wall:
the curvature asks for the study's arc times the radius already, so a wall
thicker than 0.96 of the radius (at the defaults) gets no size of its own,
and its thickness is not looked for beyond that.
`MITCAD_MESH_CHORD_FRACTION` sets another share for comparisons (0 turns it
off). Test: `src/fieldcraft.rs` (a thin tube's bore against a thick one's).

## A cone's far nappe and a torus's inner sheet (mitcad#5951)

The mesher's own placements onto a face's exact surface go through
`fieldcraft::project` instead of FieldCraft's `AnalyticSurface::project`.
These are the vertex snap, the middle nodes, the radius ratio's
improvement and the node distance of the checks. A face's cone has both
nappes, and a face may lie beyond the apex. FieldCraft's cone is the nappe
where the radius grows, and it puts a point beyond the apex onto the apex.
A torus whose tube is wider than its major radius has an inner sheet about
the axis, which FieldCraft's projection never reaches. `project` takes the
nearer of the two nappes, and of the tube circles round the two points of
the major circle in the point's meridian plane: the closest point of every
cone and torus. On the comparison's screw, the domed head on such a
torus's inner sheet had its boundary nodes snapped toward the outer sheet,
up to 3.1 mm off. The mesh held 12.9 % more volume than the body, against
0.8 % before the snap. The chamfer and the tip beyond their cones' apexes
were measured from the apex, the node distance 14.1 mm. FieldCraft's own
sizing, smoothing and guarded snap took the one nappe and the outer sheet
until mitcad#5949 ("Each face on its own sheet", below). Test: `src/fieldcraft.rs` (a point beyond a 45°
cone's apex, a domed face's rim on the inner sheet, an ordinary torus).

## Edges across a whole bend split at its surface (mitcad#5951)

The volume mesher's improvement can take the inner points of a curved face
away again. Where two faces are tangent along their edge (a bend and its
flange, a fillet and its walls), FieldCraft's `collapse_into_crease` takes
out a flat element on both by collapsing the curved face's point onto the
edge. Each collapse is limited by the turn of the triangles round it (30°),
not by the size field or the elements' shape. On a bend of four rows of
triangles the outer rows go first (11.25° each), then the middle one
(22.5°), and one straight edge spans the bend. On the comparison's sheet
metal body (1.905 mm thick, bends of 6.35 mm inside) the farthest node lay
1.8599 mm off its face, which is 6.35 · (1 − cos 45°), the middle of such an
edge. The nodes round it could not be put onto their surfaces either.

After the boundary's nodes are snapped, `chords.rs` finds the boundary
edges that span more than two and a half times the study's arc (56° at four
elements per quarter turn) of their exact surface, or of the curve where
two meet, and whose halves are no shorter than four fifths of the smallest
element. Each is split by a new node on the surface, every element round it
in two. Where the node cannot go all the way (the inner side of a bend
moves into the wall while the outer side still cuts across it) it goes a
half, a quarter, an eighth of it or stays on the edge. After each pass the
snap runs again, until nothing is split. The radius ratio's improvement
follows. Edges on free-form faces are split since mitcad#5949 (the last section).
Tests: `src/chords.rs` (an
edge across the inside of that bend),
`tests/mesher/bends.rs`.

## The surface's sizing made faster (mitcad#5585)

Sizing the surface took 14 s of the 65 s of a sheet metal body of 139 faces
and 29 s of a body of 918 faces (the diagnosis runs of
`tools/mesher-reference`). The surface it makes follows the same rules as
before; what it no longer does:

- it looks for flips only at the edges of triangles made or moved since the
  last flips, not at every edge of the surface after every step;
- a smoothing move inside an analytic face is made on the exact surface
  without looking for the nearest of the kernel's triangles first, which on
  a plane face with holes are long and thin and nearly all near;
- points inside a plane face are not tested against the other sheets: their
  triangles cover what they covered before;
- two triangles are given to the exact test only when neither lies clearly
  on one side of the other's plane;
- a smoothing move shorter than a hundredth of the point's longest edge is
  not made (it changes no angle by more than 0.6°);
- its maps of edges and cells use a hash for the mesh's own numbers
  (`hash.rs`).

The mesher's settings, with the thin walls' sizes among them, are made once
for the surface and the volume, not once for each. Tests:
`src/surface_sizing.rs`, `src/walls.rs`.

## Edges that need no split, hollows taken out, angles kept (mitcad#5949)

What the comparison of 4c0df99a93 showed (`tools/mesher-reference/README.md`,
"The full set at 4c0df99a93") and what changed:

- **An edge's span is measured on the surface** (`chords.rs`, `span`), between
  its ends' own places there. Before, an end left off its surface counted as
  the edge's sagitta. Half of an edge across a quarter turn, split where it
  was, spans 45° (0.099 of its length, below the limit of 0.125), but
  measured 0.296, so it was split again, and so was every edge at a node the
  snap had left off.
- **Elements in the hollow of a concave face are taken out** (`hollows.rs`).
  An element with two sides on a bore, an inner fillet or the inside of a bend
  has all four corners on it, so it lies outside the body. The node of a split
  could never pass its opposite edge, which lies on the face too. Its two
  other sides become the face's triangles. No other element changes. On
  free-form faces the reference triangulation decides.
- **A node goes onto its surface with its edges straight** where their curves
  would turn an element over (`curved.rs`, `snap_vertices`). Before, the node
  itself stayed off. The nodes still off are tried again in every round of the
  improvement, where no element falls below a shape of 0.3 for it.
- **The dihedral angles are kept too** (`optimize/goal.rs`, `Form` and
  `Floors`). Every move, flip and split was judged by the radius ratio alone,
  and the comparison also counts the smallest and the largest angle. How they
  are kept changed again: see the next section.
- **A node on a free-form face keeps its edges on it** (`optimize/boundary.rs`,
  `bulge`): it does not move to where they cut further across the face than
  before, or than an arc of 22.5° does.
- **Nothing is tried twice** (`optimize/quiet.rs`). A node that found no better
  place, and a weak element none of whose edges was worth splitting, are left
  out until an element or a node round them, or the body's floors, change
  (for the smoothing, until a floor is lower).
  The mesh is the one that trying them again gives. The improvement's maps use
  the hash for the mesh's own numbers.

`MITCAD_MESH_STAGES=1` prints the time of each part (`stages.rs`), the volume
mesher's own as `coarsened`, `refined`, `improved` and `volume-mesh` (the
surfaces and the quadratic elements after them; mitcad#6544). The checks
name the smallest angle's element beside the three with the lowest radius
ratio, with their edge lengths, and count the elements under 0.3 by what their
corners lie on (`optimize/weakest.rs`, `poor`).

Tests: `src/chords.rs` (an edge with an end off the surface), `src/hollows.rs`
(the comparison's bend with its hollow filled, a shaft), `src/curved.rs` (a node 0.6 mm in front of a wall's other side),
`src/optimize/goal.rs`, `src/optimize/quiet.rs`, and the box of
`tests/mesher/mesh_bodies.rs` with its smallest angle.

## No pass leaves the mesh worse (mitcad#5949)

The angle guard of the section above cost more than it gave. It let no angle
at a place get worse up to a band above the body's worst, and on a well-shaped
body that is nearly every place: a box's nodes stayed where the volume mesher
had left them (mean radius ratio 0.849 before the guard, 0.811 with it; worst
0.570 and 0.437). What the comparison of e96fd12dfc showed per body is in
`tools/mesher-reference/README.md`, "The full set at e96fd12dfc". Now:

- **An operation is held to what the comparison counts** (`optimize/goal.rs`,
  `Place` and `Floors`). It leaves no angle beyond the body's own smallest and
  largest, or, where these are better, beyond 30° and 130°, which no reference
  mesh reaches (the best has 28.98° and 134.3°). It leaves no more elements
  under a radius ratio of 0.3 at its place than there were. The radius ratio's
  floor is as before.
- **The angles have moves and splits of their own** (`optimize/boundary.rs`,
  `Aim`), after those for the radius ratio and only for the worst elements
  whose angles are not clear.
- **A split is made only below the floor over the body's worst element.** It
  makes more elements, mostly below the mean. The sixteen worst were split
  wherever that raised their own ratio.
- **Each pass is measured** (`optimize.rs`, `kept`): when the worst element,
  the mean, the number of elements under 0.3 or an angle that is not clear is
  worse after it, the mesh is put back. The pass then runs once more with the
  mean kept at every place too (`Care::Mean`), so only the places that cost it
  stay as they were. The number under 0.3 counts, not its share, as a flip
  elsewhere that lowers the element count is no loss. Putting nodes onto their
  surfaces is not undone: the shape goes first.
- **The body's worst elements get one try more** (`Care::Worst`), on a copy,
  while elements are under 0.3: at them a split or flip may leave more such
  elements, and the try is kept only when the mesh is no worse after it.
- **The nodes are placed in parallel** (`optimize/moves.rs`). Nodes without a
  common element are placed at the same time, class after class, so the mesh
  is the same on any number of threads.

Tests: `src/optimize/goal.rs`, `src/optimize/moves.rs`, `src/optimize.rs`
(a pass undone), `src/optimize/boundary/tests.rs` (a node moved for its
angles), and the box of `tests/mesher/mesh_bodies.rs`.

## Short edges collapsed, free-form bends split (mitcad#5949)

- **The short edge of a needle is collapsed** (`optimize/collapse.rs`). An
  element with an edge much shorter than its others is poor wherever its
  corners go, so moves, flips and splits do not remove it. In each round of
  the improvement, after the worst elements' moves, the edges of the poor
  elements (a radius ratio under 0.3) that are shorter than a third of the
  element's longest are tried: one end goes onto the other, which then moves
  for the worst element round it. A node stays on every face and edge of the
  body it lies on, a corner of the body stays, a face keeps its last triangle,
  and nothing may come to lie on something else (the link condition). The
  collapse is made only where fewer poor elements or a better worst one are
  left, by the same floors as a flip, and is undone with its round when the
  mesh is worse after it. The collapses are found in parallel on the mesh as
  it is and made in a fixed order, so the mesh does not depend on the number
  of threads.
- **Edges across a free-form bend are split, and nodes on its chords go onto
  it** (`onto.rs`, used by `chords.rs` and `curved.rs`). Both steps knew the
  exact surfaces alone. For a free-form face the body's reference
  triangulation now takes their place. A node within a thousandth of the
  element size of it stays, as the triangulation is no nearer to the face
  than that, and none is moved where an element would fall under 0.3 for it.

Tests: `src/optimize/collapse/tests.rs` (needles inside and on a cylinder; a
narrow face whose nodes stay), `src/onto.rs`
(an edge across 103° of a free-form bend of 6 mm, a node on its chord).

## Each face on its own sheet (mitcad#5949)

FieldCraft's cone is one nappe and its torus one sheet. A face on the other
nappe of its cone, or on the inner sheet of a torus that crosses itself, was
given to it as if it lay on the first, and it keeps a point of that surface
within half a triangle's size of the face's triangles. On the domed head of
the comparison's screw the outer sheet is 0.53 mm off the head at 1.8 mm from
its axis and 1.22 mm at 4 mm, with triangles of 2.5 mm: the sizing and the
volume mesher put the nodes there onto the outer sheet. The vertex snap, which
knows both sheets, could not bring all of them back. Nine stayed up to
0.62 mm off, and the screw's four worst elements all had three corners on the
head.

Now each cone and torus is handed over as the sheet its face's triangles lie
on (`src/sheets.rs`). The other nappe is the same cone with its axis turned
round. The inner sheet is the torus of the negative major radius: the tube
round the far point of the circle in every meridian plane. No vendored file
changes. The steps after the volume mesher get the same surfaces, so their
normals on such a face are the face's own too (17° to 18° off before).

Tests: `src/sheets.rs` (the head, the chamfer beyond its cone's apex, and
faces that stay as given) and
`tests/mesher/sheets.rs` (a quarter of the head meshed).

## Teeth, flips at curved edges, the smoothing's checks (mitcad#5949)

- **A tooth is taken out** (`optimize/collapse.rs`): an element with three
  sides on the boundary, whose shape is what the body's surface bends round
  the node they share. That node is in no other element. With all three on one
  curved face, the element's six edges lie on it, and curved onto it the
  element would be flat at its corners. On a curved edge between two faces the
  turn of the edge there is its largest angle. The node goes onto one of its
  neighbours along the face or the edge, and the triangle under it can be
  curved. Two bodies of the comparison had one of the first kind as their
  worst element, a third one of the second (168°, 0.0087).
- **Flips among elements with curved edges** (`optimize/curved_flips.rs`). The
  flips took straight elements alone, so at the body's curved edges the
  connectivity stayed as the volume mesher left it: at a corner between curves
  one element could span the whole of a face's angle. Round the weak elements
  the same flips are now made with the curved edges kept as they are, each new
  element valid by the certified test. An edge inside a curved face is turned
  too, where the new one cuts no further across the face than the old one or
  than 7.5 % of its length. No flip leaves more elements with two sides on one
  curved face.
- **The smoothing's checks in parallel** (`optimize/moves.rs`, `moved`). The
  places of the nodes were found in parallel, but whether the elements round
  a moved node are valid was tested by one thread. It is tested with the place
  now. Nodes placed at the same time share no element, so the mesh is the same
  to the bit.

Tests: `src/optimize/collapse/tests.rs` (a tooth on a
cylinder of 0.2 mm),
`src/optimize/curved_flips.rs` (a corner of 150° between two arcs, on a plane
and on cylinders of 5 mm and 1 mm), `src/optimize/moves.rs`.

## Nodes off their surface slide beside it (mitcad#5949)

A few boundary nodes stay off their face's surface or curve, because an
element would be bad with the node there. The moves of the worst elements'
corners (`optimize/boundary.rs`, `lift`) put every place they tried onto the
surface. For such a node each step then cost what the snap had refused, so no
step was taken, and the elements round it stayed as they were, though a better
place was a slide away.

Such a node now tries its move onto the surface first and, where that is no
better, one that keeps it as far beside the surface as it is
(`put_beside`). Once the elements round it are better, the snap before the next
round often puts it onto the surface. In the test's case the worst element is
0.115 at the start and would be 0.026 with the node put on the surface where it
is; slid beside it, 0.551; put onto the surface from there, 0.458.

Only the worst elements' own moves do this. A mesh without a node off its
surface is the same as before.

Test: `src/optimize/boundary/tests.rs`,
`a_node_off_its_surface_slides_beside_it_until_it_fits_there`.

## Flat triangles, curves between faces that touch (mitcad#5949)

A triangle holds down every element on it. With an angle of 140° it allows a
radius ratio of at most 0.29, with 160° 0.084 and with 170° 0.022, wherever
the fourth corner is; with a small angle, 2.24°, 0.110 where the two sides
there are equally long and 0.0045 where one is twice the other. The worst
elements of the comparison's last four bodies have such triangles, at sharp
corners of a face or in its narrow tips, so no move of the node inside the
body helps them. Three things kept them:

- **A flat triangle's middle node goes** (`optimize/collapse.rs`,
  `flat_nodes`). The collapses tried the edges shorter than a third of the
  element's longest. The edges from the node at the flat angle are longer, or
  the short one joins two curves of the body and has to stay. For a poor
  element with a triangle of over 140° every edge from that node is tried now,
  by the rules of the other collapses.
- **Nodes on a curve between two faces that touch along it move**
  (`optimize/arcs.rs`). The curve's direction came from the two surfaces'
  normals, which are the same there (a fillet's edge, a sphere divided in
  two), so these nodes were fixed. The curve is a line or a circle, given by the
  node and its two neighbours on it; a place on it is put onto both surfaces
  and not used where they are not on the arc. Only the worst elements' own
  moves and the collapses use it, not the smoothing.
- **A few more poor elements in a large mesh** (`optimize/goal.rs`,
  `CLEAR_POOR`). The last round may make more elements under 0.3 for a better
  worst one, but was undone when the mesh had one more of them than before.
  Up to a share of 0.005 % they may be more now. Of the comparison's bodies
  that still have any, the reference meshes have 0.0081 % and more.

Tests: `src/optimize/arcs.rs` (the tip of 2.24° between two halves of a
sphere: 0.0054 to 0.071 with its node slid along the curve),
`src/optimize/collapse/tests.rs`
(`the_middle_node_of_a_flat_triangle_goes`, 0.0022 to 0.080),
`src/optimize/goal.rs`.

## The mesher's speed in a debug build (mitcad#6539)

`cli.simulate_owner_design` spent 120 of each solve's 185 s meshing a lid
of 200 x 250 x 3 mm (111 730 elements), and `cli.mesher_reference`'s
`stages:` lines put nearly all of a body's time in FieldCraft's mesher
(`volume-mesh`). It was compiled in some 250 codegen units without LTO, so
its loops called the small functions of its other modules, as this crate's
and `mitcad-fea`'s called those of `mitcad-vec3`. Now FieldCraft's crate is
compiled as one unit, all three at `opt-level = 3` (`core/Cargo.toml`), and
`mitcad-vec3`'s functions are `#[inline]`. No vendored file and no step of
the meshing changed, so the mesh is the same. Release builds compile without
incremental units and keep their settings. The test prints the parts of the
meshing of 1 s or more.

## A round's refusals found at once (mitcad#6539)

After the crossing test ("The crossing test on a plate") the lid's surface
still took 26 s to size, 16 of them collapses and 7 smoothing. Counted on a
sample of the finished mesh's edges, about nine tries in ten to collapse a
short edge are refused before the crossing test: most because a triangle
would get a worse angle, the others because a point may not leave its edge, a
triangle would turn too far or a new edge would be too long. Up to 24 rounds
made each of these tries again, one after another.

- **Collapses** (`Work::find_collapses`, `collapse_each`): whether an edge may
  be collapsed depends on the triangles and edges of its two points alone,
  the crossing test aside. That is found for every short edge in parallel at
  the start of a round. The collapses are then made in the same order as
  before, and an edge refused beforehand is asked again only when a collapse
  has changed a triangle of one of its points since.
- **Smoothing** (`Work::sweep`, `smoothed`): where a point goes depends on its
  own place and its neighbours', so points that wait for no neighbour are
  found in parallel ("The sizing and the finishing of a lattice").
- The points' roles are found in parallel, and the smallest angle a ring had
  is only worked out when the new one is under 30°.

The answers and their order are the old ones, so the surface is the same to
the bit on any number of threads. The crate is compiled as one unit in debug
builds, as FieldCraft's is (`core/Cargo.toml`).
`cli.simulate_owner_design` prints the volume mesher's own parts and, with
`MITCAD_SOLVE_STAGES`, the solve's stages of 1 s or more.

Tests: `surface_sizing.rs`
(`collapses_refused_beforehand_are_those_refused_in_their_turn`, on a cube of
uneven triangles with one curved face).

## The mesh of a lattice on several cores (mitcad#7201)

Generate Mesh on a lattice of 762 000 elements took 318 s. Read, not
measured, no one step accounts for it: most were passes over every point,
edge or element on one core, many times over (nine smoothing passes while the
mesh is refined, eleven while it is improved, six rounds of the finished
mesh's own improvement). Each of them now finds what it does in parallel and
then does it in the old order, so the mesh is the same to the bit on any
number of threads:

- **Smoothing** (`smoothing.rs`): FieldCraft's two passes. A point waits only
  for its neighbours of a lower number, so the points go in groups of which
  none waits for another. The moves are then made in the order of the
  numbers, where the surface is checked against itself; a point refused
  there, and any that follows from it, is found again on the mesh as it is.
- **Edges and faces taken out** (`removals.rs`): nearly every try of
  FieldCraft's topological pass finds nothing better. Whether one may is
  found without changing the mesh, and only those are tried, with the
  elements whose surroundings an earlier change has touched.
- **The improvement's schedule and the coarsening** (`improving.rs`):
  FieldCraft's, the elements measured once for all that read them and the
  edges' sizes looked up in parallel. The insertion of points is as it was,
  one after another, and so is FieldCraft's refinement.
- **Flips and removals of our own** (`optimize.rs`, `optimize/multi_face.rs`):
  found all at once and made where their elements are still there; the maps
  of the elements round each face and edge are made once and not twice.
- **The surface's sizing** (`Work::sweep`): the test that a move crosses no
  other triangle is made in parallel too.

These files repeat private parts of `third_party/fieldcraft`, whose own files
stay as published; when the vendored copy is updated, the tests that compare
the two say where they differ. A cancel is looked at between the groups of a
smoothing pass, the blocks of elements and every 32 insertions.

`MITCAD_MESH_STAGES=1` prints the pieces too: `refined/points`,
`refined/smoothing`, `improved/smoothing`, `improved/flips` and
`improved/insertions`.

Tests: `smoothing/tests.rs`, `removals/tests.rs` and `improving/tests.rs`
(against FieldCraft's own passes, on one thread and on five),
`optimize/multi_face.rs`
(`removals_found_at_once_are_those_found_in_their_turn`), `surface_sizing.rs`
(`moves_that_cross_are_refused_as_one_after_another`).

### The sizing and the finishing of a lattice (mitcad#7201)

The first round took the lattice's test from 331 s to 217 s. Of the 202 s of
meshing left, the surface's sizing had 49 s, the finished mesh's own moves
45 s, the smoothing while the mesh is refined and improved 32 s and FieldCraft's
volume mesh 20 s. What each of them did more often than it had to, read from
the code:

- **The certified test of an element** (`certified.rs`). FieldCraft's test that
  a curved element is nowhere turned over builds a polynomial on the heap, many
  allocations an element, and was asked of every element and of some twenty for
  each node moved. Its first bound can be worked out from the element's ten
  nodes in one go: where all twenty coefficients are clear of zero by far more
  than the rounding, the element is valid. Every other one is still given to
  FieldCraft's test, whose answer counts.
- **The surface's grid** (`Work::take_grid`). The triangles by the cells they
  lie in were listed anew for each of the five steps of each of up to 24
  rounds, on one core. One grid is now kept: each change lists its triangles,
  and it is made again when the surface has twice the triangles or it lists
  twice as many. What is found does not depend on it.
- **The surface's collapses** (`Work::find_collapses`, `collapse_each`). What
  stands in the way of a collapse is found beforehand with whether it may be.
  In its turn it is asked of the triangles changed since alone, and one that
  was blocked only once the triangle in its way has changed.
- **The surface's moves** (`surface_sizing/sweep.rs`). They were found for 2 048
  points at a time and again in order for each with a neighbour moved in
  between, on one core; neighbours often have numbers near each other. Now each waits for its neighbours of a
  lower number only, as in the smoothing of the volume. What they cross is
  asked of the surface as it is at each one's turn, all at once; only after
  the first refusal are the rest gone through in order.
- **The surface's flips and look-ups**. The edges not worth a flip by their own
  two triangles are found in parallel; after the collapses, only edges that
  were too long or have changed are looked up again.
- **The smoothing** (`smoothing.rs`, `smoothing/skin.rs`). The moves of points on
  the boundary, the snapping to the surfaces among them, are checked against
  the skin all at once, as it is at each one's turn, and made without asking
  again.
- **The quadratic elements** (`quadratic.rs`). The mid-edge nodes, their
  backing off and the elements' measures are FieldCraft's, on several cores,
  and the linear mesh is measured beside them.
- **The finished mesh's moves** (`optimize.rs`, `optimize/moves.rs`). The steps
  of a descent work out the radius ratio alone, and the angles only of a place
  that is better. The elements round a node are in one list, and the passes
  over every element run in parallel.

`MITCAD_MESH_STAGES=1` prints `volume-mesh/snapping` and `volume-mesh/checks`
too. FieldCraft's constrained tetrahedra (16.7 s), its refinement's points
(9.1 s) and its insertions (6.8 s) are as they were, on one core.

Tests, each against the vendored function or a plain loop in order:
`certified.rs` (`what_is_proven_is_valid_by_the_certified_test`), `boxes.rs`
(`the_boxes_told_are_those_that_overlap`), `quadratic.rs`
(`the_elements_are_fieldcrafts`), `smoothing/tests.rs`
(`points_go_onto_their_surfaces_as_one_after_another`), `surface_sizing.rs`
(`collapses_refused_beforehand_are_those_refused_in_their_turn`,
`the_flips_and_the_grid_are_those_made_anew`,
`moves_that_cross_are_refused_as_one_after_another`).
`ui-simulate-meshing-reported-whole` meshes the lattice to its end and prints
the stages.


### The skin's index by the faces' own size (mitcad#8150)

FieldCraft keeps an index of the mesh's boundary faces by place, asked before
every point that is put in, moved or taken back near the boundary. Its cells
are the faces' median size, but never under an eighth of the size it is given,
which was the study's largest element. On a thin tube with 500 mm typed there,
whose elements the curvature sets, a cell is 62 mm at the least and
holds every face of that much of the tube: of the 48 s that 62 424 elements took, the improvement's insertions
took 32 s, against 6.8 s on the lattice above with twelve times the elements:
both try 2 000 elements a pass at the most, in ten passes at the most. `smoothing::index_skin` gives it
twice the faces' median size instead, or as much as keeps all but a hundredth
of the faces in 512 cells or fewer, and makes the index again after the
coarsening and before the improvement. The cells set only the work, so the
mesh is the same.

Test: `improving/tests.rs` (`the_improvement_is_fieldcrafts`, the two indexed
by cells of other sizes); how long it takes is seen in the stages that
`cli.simulation_solver_preparation_first_mesh` prints.
## The nodes beside a narrow tip's corner are level (mitcad#5949)

Where two curves of a face meet at less than 45°, one triangle often fills the
tip: from the corner to the first node on either curve. Its best element is
the better the more equal the two nodes' distances from the corner are. At
1.21 and 1.71 mm from a corner of 0°, between a line and the circle it touches,
no element on it reaches a radius ratio of 0.30, with both nodes at 1.71 mm the
best has 0.53. The two curves are divided apart, each by its own length and
size, so nothing made the distances equal. Two rules do now, for every face of
every body:

- **In the sized surface** (`surface_sizing.rs`, `level`). In each round of the
  remeshing, after the smoothing, the nearer of the two points is slid out
  along its curve towards the farther one's distance: the whole way, or three,
  two or one quarter of it, whichever leaves the best worst triangle round the
  point, and only when that is better than before. Its edge stays within 4/3
  of the size. The smoothing leaves this point alone: the middle of its two
  neighbours on the curve, where it would go, does not know the tip. Outward,
  because the tip between two curves that touch is wider farther out.
- **In the finished mesh** (`optimize/tips.rs`, `level`). The volume mesher's
  splits and moves shift the nodes again. The nearer node could slide back, but
  one at a time the nodes hold each other: in the reported mesh a node inside
  the body lay 0.32 mm from it, and a slide of 0.3 mm took the element there
  from 0.33 to 0.03. So the node goes in eight steps, and after each the nodes
  next to it move for the worst element round them. The steps are held to no
  floor, the end is held to the same as every other move; of the places
  passed the best is kept, or none. Where the nearer node finds none outward,
  the farther one is tried inward. Only tips filled by one of the weak elements
  are looked at, before the worst elements' own moves in each round.
  The two nodes' distances are read again when a tip's turn comes: one node
  can lie beside two tips, one at either end of its edge, and the slide for
  the first may have made the second level.

A mesh without such a tip is the same as before.

Tests: `src/surface_sizing.rs` (`the_points_beside_a_narrow_tip_are_level`, a
triangle's shape from 0.22 to 0.43; the size's bound; the smoothing),
`src/optimize/tips.rs`
(`the_nearer_node_beside_a_narrow_tip_goes_out_with_those_in_its_way`, a tip of
14°: 0.062 at the start, 0.079 one node at a time, 0.17 together, both by a
calculation outside the program).
