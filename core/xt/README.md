# mitcad-xt: the XT reader

`core/xt` reads XT data in its neutral binary form (and in the text form of `.x_t` files, mitcad#5979: see the last section), the boundary
representation `.sldprt` and `.sldasm` files embed (mitcad#2929), and
converts its bodies to the neutral B-rep model of `mitcad_asm::brep`
(millimetres), which the imports build with OCCT
(`build_brep_body`, as the `.f3d`, `.ipt` and `.dwg` bodies are built).

| Module | Contents |
|---|---|
| `schema` | Field types; the base schema (`SCH_13006`) of the node types. |
| `read` | The header, the embedded schema differences, the nodes, in neutral binary or the text form; fields by name (`NodeRef`). |
| `assembly` | An assembly transmit's parts and instances with their placements; the names the file gives its nodes. |
| `geom` | NURBS data (clamped to OCCT's form), and the evaluation of curves and surfaces in the file's parameters. |
| `convert` | Bodies to the neutral model, with their and their faces' colours and the box of their own geometry. |
| `write`, `testdata` | A writer (both forms), and small bodies (a cube, a cylinder, an assembly of a cube) for tests here, in `core/sldprt` and in the XT import. |

The format knowledge comes from the published XT format reference: the
layout of neutral binary data (big-endian; pointers and counts as one
short below 32767, else two), the node types and their fields, the
embedded schemas, the model's topology and geometry.

## Schemas

Files since version 14 name their schema `SCH_<modeller>_<schema>_13006`
and give, at the first node of each type, how that type's fields differ
from the base schema's: the byte 255 (the same), or the number of fields
and an edit sequence (`C` copy the next base field, `D` drop it, `I` and
`A` insert and append a field described in full, `Z` the end). A node type
the base schema lacks is described in full. The base schema's field lists
are this crate's table (`schema.rs`): they follow the reference's April
2008 edition and were checked on a corpus of 1536 partitions (modeller
versions 24 to 35): each reads to its terminator, which a wrong field
type or count would not.

Files of version 13 and before name their schema `SCH_<modeller>_13006`
and embed none: their nodes follow the base schema. A version-13
transmit of the test set reads its 668 nodes to its terminator
(mitcad#2929). A newer modeller may write such a transmit too (a real
version 23 one did, mitcad#6693): the schema's name decides, not the
modeller's version.

The base schema's BODY ends at its `vertex` list: the fields later
versions add to it (`index_map_offset`, `index_map`, `node_id_index_map`,
`schema_embedding_map`, `schema::BODY_APPENDED`; and in version 35
`child`, `lowest_node_id`) are not the base's. The reference's 2008
edition lists them with the BODY, but the files' own schema differences
append them (`A`), which the edit sequence does only once every base
field is used (in every partition of the corpus: 23 base fields copied
or replaced, then the appended ones), and the version-13 transmit has
none of them. Taken into the table, they were read where a version 13
file has the next node (its second node was taken for one of type 877),
and where a file of versions 14 to 23 gives its BODY as the base's (the
byte 255): its next node's bytes were taken for them and the read stopped
at a zero where a pointer was due ("a negative node index"). The real
2006-era part of mitcad#4887 has this layout: its version 16.01.267
partition (`SCH_1601267_16100_13006`) reads all 178 nodes and reaches its
terminator. The synthetic version-17 cube also exercises the embedded
schema with every node type equal to the base's.

Versions checked on real transmits are 13, 16.01.267, and 24 to 35
(`schema::version_checked`). When a transmit of another version does not
read, the `.sldprt` import's warning names its modeler version ("the
stored body could not be read: XT data of modeler version N, which this
import does not read") instead of calling the data damaged.

Two fields of the same size in the wrong order read to the end all the
same: the ellipse's sense comes before its centre in the files (the
reference lists the centre first; read so, the centres were 1e100 m off
and one part's import never ended). Every edge's vertices lie on its line,
circle or ellipse and every face's on its analytic surface, over the whole
corpus (`curvecheck.py` of the private notes). A NURBS curve's or
surface's knot arrays may be longer than its knot count: only that many
are read.

## Topology and geometry

- A body's regions are solid or void; a solid body's faces are its solid
  regions' shells' faces, whose normals point out of the solid.
- A face's normal is its surface's natural normal (`du x dv`) when the
  face's and the surface's senses agree.
- A loop's fins run with the face on their left; a fin runs along its
  edge when its sense is `+`; an edge runs from its second fin's vertex
  to its first fin's, along its curve when the curve's sense is `+`. A
  trimmed curve's sense is along its basis, whose own sense counts too:
  an intersection's chart runs the other way when that is `-` (every
  such edge of three parts). A ring edge (no vertices) on a trimmed
  curve runs as those senses say, like a ring edge on its curve itself
  (a ring trimmed once round a circle of sense `-` runs against the
  circle; taken along it, a mirrored body's pipe bend was built the wrong
  way round, mitcad#2929). A tolerant edge's curve is a fin's, which
  runs along that fin: against the edge when the fin is the second. It is
  the first fin's with a curve, unless another fin's curve ends where its
  B-surface collapses to a point (a side of its parameter domain that is
  one point): then that one. The builder projects the edge's curve on the
  other faces, and near such a point a curve a fraction of a micrometre
  off the surface projects to any parameter along the collapsed side: a
  face 12 mm long and 26 µm wide running between the two points of such a
  surface (four parts of one design) got edges from its neighbours'
  curves, 0.1 to 0.8 µm off it by its tip, whose projections crossed
  there, and healing cut the face in two.
- Curves in a face's parameters (SP-curves on fins) are kept for tolerant
  edges only; a precise edge's fins hold none, and its edge its 3D curve
  alone. The builder's healing therefore projects every edge onto each
  face it bounds that is not a plane (OCCT needs no stored curve on a
  plane; a cylinder's, cone's, sphere's or torus's parameters of a point
  are closed-form), and onto a B-spline, swept, spun or offset surface
  each projection starts with a search over a grid of the whole surface
  (mitcad#4882: about 16 s of a 58-s part's build). The builder therefore
  gives the edges of a face on a B-spline, Bezier, extruded or offset
  surface their curves on it itself before healing (mitcad#4954,
  `walk_face_curves` in `geometry/src/brep_import.cpp`): it walks each
  loop edge after edge, one search per loop (from the surface's nearest
  poles, the whole surface only where that finds no point) and then each
  point near its neighbour (OCCT port patch 6072, mitcad#6072: along a knot
  line of a surface whose knots have the degree's multiplicity every point
  took a search of the whole surface), and keeps the curve through the points where it stays within
  the build's tolerance of their curve on the surface; faces on closed,
  periodic or singular surfaces (spun ones among them) and edges the walk
  cannot follow are still healing's. A tolerant edge's SP-curve
  becomes the edge's 3D curve here, not a curve on its face (its surface's
  parameters are the file's, which the builder's surface keeps only for
  some kinds). `MITCAD_IMPORT_TRACE` counts each body's walked curves and
  the projections left to healing by surface kind, and times the healing.
  Edges store no parameters: the vertices are projected on the curve (on
  a closed one, a vertex just behind its start lies near its end: an edge
  once round a closed intersection but for a slit 0.1 mm wide, its end
  found at the curve's start, came out a point; a trimmed curve gives its own; a trim parameter a rounding past its open
  basis's end, up to 2e-5 in the corpus, is that end where the trimmed
  curve's stored end point lies on it within 0.01 mm). A ring edge (a
  closed curve without vertices) gets a vertex where its curve starts.
- Surfaces map to the neutral kinds with the same parameters, except:
  the cone, whose `v` is the height along its axis (OCCT's the slant; it
  widens along its axis: `P + v A + (X cos u + Y sin u)(r + v tan a)`,
  which the reference writes with `- v A` but every SP-curve of the corpus
  on a cone fits), and the spun surface, whose angle is OCCT's first
  parameter. B-splines are clamped
  by knot insertion; a periodic one keeps its flag.
- Intersection curves are interpolated through their chart's points
  (with a terminator's exact end) and, between them, through the curve's
  exact points (`exact.rs`): the format defines the point between two
  chart points as where the two surfaces meet the plane normal to their
  chord, and the chart itself is coarse (its stored chordal error reaches
  millimetres), so a curve through the chart's points alone strayed from
  both surfaces between them, a blend's spine by tenths of a millimetre
  off its supports. Each span gets as many exact points (Newton's method
  on the surfaces' tangent planes at the feet of the iterate) as its bend
  needs to keep a sagitta of 0.02 mm, and a curve at least eight parts over its spans (a plane cutting a torus along 3.7 mm, refined at its middle only, came out 10 µm off between its three points). A chart may run past a B-surface's
  knot domain or a swept surface's section's range (by up to twice the
  range). The file continues such a surface there linearly from its
  nearest point within the range, along its first derivatives:
  `S(c) + (u - cu) Su(c) + (v - cv) Sv(c)` for a B-surface (a plane past
  a corner), the section's end tangent for a swept surface. The chart's
  points there lie on the surfaces so continued: on a swept support every
  one within a nanometre; of 68 past two parts' B-surfaces, 49 within 0.1
  µm and the rest within 0.6 µm, against up to 4 mm off the end spans'
  polynomials. The reader evaluates the surfaces so (`geom.rs`) and finds
  the exact points there too. In a span whose chart points lie within the
  ranges, a point found past one is searched again within them (from its
  feet put back in, then afresh) and the point found there taken when it
  lies about as near the chord: by the end of a B-surface wall the span's
  planes met the wall's straight continuation too, some points came out
  there, out of order, and the curve through them wiggled 0.1 mm off the
  wall (one body; the corpus otherwise unchanged). A point found farther
  from the chord's point than the chord is long is not the curve's (the
  chart's chords follow the curve within its chordal error): it is
  searched again the same way and from the span's end's feet, and left
  out where none is near. A cylinder cutting across a ball's tube at a
  blend's end met the tube's far side in the span's planes too, two radii
  off; the edge's curve looped half a millimetre out of its face, whose
  wire then crossed itself (one part, now valid). An intersection of a blend's boundary
  surface (which the reader cannot evaluate) with one of the blend's
  supports is the blend's contact line with it: its exact points are the
  feet on the support of the spine's points nearest the chord's, where its
  chart's points lie on it (on the support, at the radius from the spine;
  in the corpus always the support opposite the boundary's index). Its
  chart's points alone strayed 0.1 mm from its faces, and healing split
  them. On other surfaces the reader cannot evaluate the curve keeps the
  chart's points.
  A closed one is one cubic B-spline through them whose parameter wraps
  (global interpolation), so that a blend round it and its ring edges
  close; points within 0.1 µm of the one before are dropped first (exact
  points on top of each other made the interpolation's system singular in
  three parts); its system is solved within its band (the collocation
  matrix of a cubic is not zero only within three columns of its
  diagonal, six with the rows pivoting swaps), the same poles in O(n)
  rather than O(n³).
  A sphere whose face's boundary comes within a twentieth of its radius
  of a pole of its stored frame (where its parameters are singular) gets
  a frame of its own, the same sphere: its axis square to the face's mean
  direction from the centre, the face about the frame's equator half a
  turn from its seam (where the face is the sphere's only one, every edge
  of it on a line, circle or ellipse of its own, and its boundary within
  80° of that direction; mitcad#2929: a corner patch whose edge passed
  1 µm from the pole and ended 25 µm past it was split in two by healing).
  Reading time (mitcad#2929: parts of thousands of blend and torus faces
  took 36 minutes to an hour to read, the builder seconds): a surface's
  foot (its point nearest a given one) is searched by Newton's method on
  differences; on a plane, cylinder, cone, sphere or torus from its closed
  form, the angles the period nearest the start's (the search then only
  confirms it); a search whose step below 0.1 nm no longer halves (the
  noise of the differences: an offset surface's normal is itself by
  differences, and a quarter of such searches ran to their cap) stops.
  An offset surface's foot is its basis's at the same parameters (p lies
  on the basis's normal there), found without the offset's differenced
  normal, in whose noise the search on the offset stalled, some feet up to
  9 µm off; it is taken where it lies no farther from p than the search's
  start (within a nanometre), else the search on the offset decides (the
  basis's search can end on its far side: an inward offset of a closed
  section, the point the other way round, 7 mm off). A foot on an
  intersection curve (a blend's spine,
  for the ball's tube about it) starts from the last one found on that
  curve where it is nearer than the chart's points, and a blend's spine
  is converted once for all its faces. Each of its steps takes the
  curve's point in the plane through p normal to the curve at the
  iterate, met from the iterate moved into that plane; from a point
  nearly as far from the curve as its radius of curvature those steps
  swing about the foot or run off, and the next step is taken by the
  secant of the steps' lengths along the first tangent (mitcad#2929: no
  foot 10 mm from a spine of a ball's tube, so a blend's contact lines
  on a side face kept their charts' chords, which crossed the face's
  other edges by 17 µm, and healing cut the face in five).
  Three parts of many blends took 14 minutes to read (mitcad#4516), nearly
  all of it in the exact intersections' surface evaluations: each B-spline
  evaluation allocated its de Boor triangles (now on the stack, its knot
  span found by bisection, the same values to the last bit), each
  evaluation looked its surface's fields up by name (now read once per
  node), and a cliff-edge blend's edge was refined and continued again for
  each of the blend's faces and each blend it supports (an intersection's
  refined points and continuations are now kept per curve node, the
  blend's edge per blend; a span's ends take the feet found for the chart's
  points instead of searching them again). A foot on a B-surface within
  its ranges then took the surface's derivatives by differences, nine
  points a step and four more for the normal, and an offset of a
  B-surface five points for each of its own: they now come from one
  evaluation of the basis functions' first and second derivatives
  (rational surfaces by the quotient rule), the same feet within
  nanometres (mitcad#4610); past a range, where the surface continues
  linearly, and on a degenerate span they are still the differences, and
  where the normal vanishes (a collapsed edge) it is still taken by
  differences. The planes, cylinders, cones, spheres and tori, the
  supports of most blends and the bases of the offsets their spines run
  on, still took a foot's derivatives by differences (nine points a step,
  four more for its normal; an offset's normal by the differences of four
  of its points, each its basis's point and normal): their derivatives now
  come in closed form, and an offset's normal from its basis's first and
  second derivatives (the derivative of the basis's unit normal by
  Weingarten's relation), where the basis has them (mitcad#4693). The
  reader's tables by node index (its nodes, the surfaces' and curves'
  data, the charts and feet) hash the index with one multiply instead of
  the standard keyed hash, and a blend's range is read in place rather
  than copied for each foot on its tube. Fewer evaluations per foot too
  (mitcad#4693): a search on exact derivatives (a B-surface within its
  ranges, an analytic surface) leaves its last step, below a hundredth of
  a nanometre, and takes the foot's point and normal from the derivatives
  it already has, where it evaluated the surface once more (one evaluation
  in two of a foot searched from a start at it); a foot on an offset takes
  its point and normal at its basis's foot from the derivatives that
  foot's search ended on, the same values to the last bit, where its basis
  was evaluated twice more; and a foot on an intersection curve (a blend's
  spine, for each foot on its tube) starts from the last foot's feet on
  the two surfaces and goes on from the feet its steps' meetings found,
  where it searched each again from itself, two feet more for each step,
  each on a spine's offset support or, on a tube, a search along that
  tube's own spine. A blend's contact line takes each of its points' feet
  on its support from the last point's where the foot found from there is
  the one asked for (on the chart's point, or at the ball's radius from its
  centre: a nearer point of the support would lie inside the ball), where
  each was searched over the whole support (a B-surface's from a grid of
  169 of its points). A foot on an offset within a micrometre of its point
  is taken without the offset's point at the search's start, which it is
  otherwise compared with (no farther than it plus a micrometre, against
  the basis's search ending on its far side): such a foot passes that test
  whatever the start's point is, and evaluating it cost the basis's
  derivatives once more for each such foot, which the last steps of every
  meeting of a blend spine's two offsets are. A foot on an intersection
  curve finds the chart's point nearest its point with one distance per
  chart point instead of two per comparison, and an intersection's
  surfaces and a blend's supports are read in place, not copied for each
  foot or blend point (mitcad#4693, round 4). Each surface node's plan for
  a foot (a tube's spine and radius, or its type, parameter box and an
  offset's basis and offset) and each blend node's fields for its points
  are read once, where each foot and blend point looked several fields up
  by name; the schemas by node type are hashed like the node tables, so a
  field read by name costs one multiply for its schema. An offset's foot
  off its point compares it with the start's point taken from the
  basis's derivatives where the basis's search began, at the start (the
  same values to the last bit), not evaluated again: once more the basis's
  derivatives for each foot in the first steps of every meeting of a
  spine's two offsets. A foot on an intersection curve no longer takes the
  secant's meeting on its last step, once the step itself is below a
  nanometre (its point then the same within that nanometre). A blend's
  support continued past its ranges is built once per support node, not
  read, continued and converted again for each blend face on it
  (mitcad#4693, round 5). A foot on a B-surface past its ranges, on its
  linear continuation, takes that continuation's own exact derivatives
  (`NurbsSurface::derivatives_continued`: past one range those of
  `S(c, v) + (u - c) D(v)`, D the continuation's one-sided difference
  across the end, from the derivatives at the difference's three points;
  past both the tangent plane's), where it took the differences of nine
  continued points (each up to five evaluations) whose second derivatives
  were the rounding's noise: its search stalled, an offset's foot then
  rejected its basis's foot and searched on the offset by differences of
  differences, and the meetings of a blend spine's two offsets took about
  eleven steps. The three slow parts' profiles (bundle-dev-980) showed
  95 % of the first part's read in those feet under the blend spines'
  meetings, the B-surface's search there about 120 µs a call against
  under 1 µs within the ranges, and the offset's own search 620 µs
  (mitcad#4693, round 7).
  SP-curves (curves in a surface's parameters, on the fins of
  tolerant edges) exactly as a B-spline on a plane, else through points
  of the surface along them, an interval halved while its middle lies
  more than 1 µm off its chord's (a straight parameter line along a
  surface of hundreds of spans, sampled by its own knots alone, strayed
  millimetres and healing gave up on its edges: nine parts); on a blend
  those points are the ball's
  (its centre on the spine at the format's parameter of the spine, an
  intersection's from its chart's base parameter and scale, on the arc
  between its contacts with the supports);
  blends become rolling-ball surfaces the builder walks between their two
  supports along the spine, the arcs turning from the first contact to
  the second the way they do where the contacts lie apart (at a face's
  end where the supports touch, the contacts meet and do not tell it:
  the turn is taken at the face's middle, else its quarters or eighths;
  taken from the rounding there, a blend between crossing cylinders came
  out on the major arcs past a quarter turn, mitcad#2929); round a closed
  spine the whole way (round a
  circle or an ellipse over the arc the face covers: its vertices'
  parameters, and where points along its edges, all on lines, circles or
  ellipses, leave their largest gap elsewhere than across the spine's
  seam, the arc across the seam, which the vertices' extent alone gave
  the other way round: a fillet over half an elliptic boss's rim was
  built over the other half, mitcad#2929; a face whose edges have no
  vertices, a fillet round a whole ellipse, the whole turn, where its
  extent was unknown before, mitcad#2930). The
  walked surface's normal is the file's when the spine runs forwards
  (shown by the import lab: bodies with blends of both senses valid so,
  none the other way). An open spine is walked a little past the face's
  extent, from where the ball touches both supports: a support whose
  surface ends where the face does (B-surfaces and swept surfaces stored
  to the face's extent) starts the walk in the middle of the face, from
  where it goes to the end and back (OCCT's walk does not start on a
  support's boundary), and a walk
  stopped by it within the import's tolerance of the face's end covers
  the face. A cliff-edge blend (type `E`) rolls against its edge: that
  support is a blend of no extent whose spine is the edge's curve, and
  the builder walks the ball between the surface and that curve (an
  intersection edge continued exactly a few radii past its chart, where
  its surfaces still meet; a closed one starting just behind the ball's
  contact at the spine's start and running the way the contact goes, so
  that the walk does not meet the curve's ends). Where the edge runs into
  the surface tangentially, the two contacts merge and OCCT's walk stops
  short (its equations lose rank; so does its approximation's own search
  of the sections): from the last walked point whose contacts are the
  ball centred on the spine's within the import's tolerance, the
  sections are solved from the spine (the ball's foot on the surface and
  its nearest point on the edge), made by OCCT's own section function,
  approximated without derivatives and joined to the walked surface;
  only where the ball so centred touches both supports within the spine's
  bound all the way (mitcad#2929). Such a face narrows to micrometres
  where the edge meets the surface, and the projection of its edges onto
  it is ill-conditioned (their curves crossed, healing cut the face): a
  body not valid otherwise is built again with the edges of its blend
  faces that run along a contact line (the blend surface's first or last
  u) on that iso line, their places along it found on the line, and a
  degenerated edge where the two contact lines meet at the face's
  section of no length. A support that is a
  B-surface or a swept surface of a B-curve (or an offset of one, its
  basis so continued: walks between two such offsets stopped where a
  contact reached a basis's edge) goes to the builder continued
  by half its ranges as the file continues it, as an exact NURBS (one
  more span at each end, joined at a knot of multiplicity the degree;
  the corners the tangent planes; a rational surface by its poles times
  their weights, so far only that no weight falls below half its
  border's, mitcad#2930): the cross-sections through a blend
  face's end vertices, where another face cuts the blend obliquely, touch
  the supports past their ranges (by up to 0.1 mm along the spine in the
  lab), and the walk stops where a support ends. A
  support that is itself a blend is walked first, over the extent of its
  spine the face touches. For the exact points, a blend is the tube its
  ball sweeps about its spine (a cliff-edge blend's spine meets such a
  tube about the edge).
- A lemon torus (a self-intersecting one, its major radius negative) is
  its meridian circle spun about the axis: the same parametric form, as a
  surface of revolution.
- Colours: the `SDL/TYSA_COLOUR` attribute of faces, `SDL/TYSA_COLOUR_2`
  of bodies.

Not read (an issue in words; the face or edge is left out by the
builder): foreign geometry, mesh and polyline geometry, blends of varying
radius, tori without a tube radius, and curves in
the parameters of a surface the reader cannot evaluate (the message names
the kind).

A face's loop may run out along one edge and straight back along the next,
the two lying on each other from their shared vertex for a stretch: an
intersection running along a cylinder's end rim, which bounds the same face
whole, for 17 mm before it dips below it (the face of no width there; the
file's modeller allows it, OCCT's checks find the wire crossing itself).
The builder cuts both edges where they part (the curves within 0.1 µm up
to there, over at least 1 mm, the second edge leaving their vertex
back the way the first came in) and makes the stretch one edge, the
first's piece, for every face: the faces on its other sides meet along it,
and in this loop, where it is run there and back, the wire leaves it out
(mitcad#2929, two faces of one part). Shorter stretches are left as they
are: a part's imported body has six joints where a 1 mm spline runs back
along a circle for 0.02 to 0.08 mm, whose faces build valid unslit;
slit, the body came out 0.004 mm³ off and its replay no longer matched
(mitcad#2930).

Open (the import lab, mitcad#2929, round 4; 17 of the corpus's 25 parts
with blends valid with their stored face counts, 4 before): cliff-edge blends that
end where their edge runs into the surface the ball rolls on (the spine's
terminator: the ball's two contacts meet there, its section shrinks to a
point), whose walk stops about 0.8 mm before that end; a ball round a
closed cliff edge whose walk stops where the edge's tangent comes nearest
the direction the builder extrudes the edge along to carry it (a quarter
of the way round); a few blends of 0.5 mm and 3 mm between B-surfaces, a
torus or a swept surface whose walk OCCT does not finish (not traced);
one shell whose check finds a face oriented against its neighbours, and
one B-spline face whose wire the check finds self-intersecting.

## Tests

`core.xt`: pointers and counts, the base schema (the curves' sense field
where the files have it), a file with schema differences and a new node
type, damaged data, the cube and the cylinder converted (closed, colours,
ring edges, boxes), the cone's parameter map against the file's own
evaluation, spun lines and circles as their analytic surfaces, a closed
intersection as one wrapping B-spline on its circle, a cliff-edge blend
as a ball between a plane and its edge's line; feet of points on a
cylinder and a plane, their intersection's chart refined onto both and
evaluated at its parameter, a blend's points on the arc between its
contacts, a foot on a swept surface past its section's range, a foot
on an intersection from near its centre of curvature (`exact.rs`); a B-surface's point from its span's rows, an open curve
and a surface continued past their ranges, and the same continuations
as NURBS of their own; a lemon torus as its meridian spun; a trim a
rounding past its curve's end taken as the end (and one far past kept);
a closed curve through crowded points; an SP-curve ending where its
B-surface collapses found as such (and one ending elsewhere not). The builder's walk from a
support ending where the face does is `geometry.blend_surfaces`.

## Where a read spends its time

`profile.rs` (mitcad#4693): a profile of the calling thread's scopes,
begun with `profile::start` and ended with `profile::finish`, which gives
each call path's calls, its time with the scopes inside and its own time,
children under their parents, and the scopes' sums over their paths
(`Report::by_scope`). The reader enters a scope in each step that may
take long: `parse`, `body`, `face`, `edge`, `edge.project` (an edge's
vertices projected on its curve), `surface.<kind>` and `curve.<kind>`
(their conversion), `intersection`, `support.continued`,
`blend.project` and `blend.seam_arc` (a blend face's extent along its
spine), `box` and `check` (the body's), and in the exact evaluation
`foot.<surface kind>` (`foot.tube` for a blend's), `foot_start`,
`newton`, `curve_foot`, `meet`, `intersection.points`,
`intersection.continue`, `refine`, `chart`, `contact.points`,
`contact.at`, `blend_point` and `bounds`. Until a profile is begun in
the process a scope costs one relaxed atomic load (then, on a thread
without one, also a look at the thread's state); in a profile, two clock
reads and a short search among its parent's children. The `.sldprt` reading-time
tests print their parts' profiles into the checks' logs
([core/sldprt/README.md](../sldprt/README.md)); the module's own tests
count calls per call path and own times inside their parents.

## XT files: the text form, `.x_b` and assemblies (mitcad#5979)

`XtFile::read` reads an XT file of either form; `XtFile::parse` stays the
neutral binary data the `.sldprt` files embed. A file may begin with the
block of `**`-lines an application writes (`**ABCDEF…`, `**PART1;…` to
`**PART3;`, and the line `**END_OF_HEADER***…`); the reader passes over it
to the data, which begins with `T` (the text form) or `PS\0\0` (neutral
binary); only a text form without an embedded schema takes something from
it, the user field size (below). The bare binary form (`B`) and the typed one (`PS\0\x01`) are
machine-dependent: refused, "not neutral binary XT data (a
machine-dependent binary form)".

Both forms share one node reading (the `Nodes` trait on each form's
primitives, `Input`): the schema differences, the nodes and their fields
are the same in both, only how a value is written differs. The text form,
from the format reference and checked against the tokens of real files
of versions 14 and 18, and of one of the version-13 schema:

- The header: `T`, then each string as its length, a space and its
  characters with no space after them (`T51 : TRANSMIT FILE created by
  modeller version 140027923 SCH_1400279_14000_13006185 0 `: the
  modeller's text, the schema's name, the number of node types, the user
  field size).
- The header without an embedded schema (`SCH_<modeller>_13006`,
  mitcad#6693) ends with the schema's name: neither a number of node types
  nor a user field size, the first node's type is next (`17
  SCH_1300000_13006 10 1 …`: an ASSEMBLY, index 1). The user field size is
  the block's (`USFLD_SIZE=` of `**PART2;`), 0 without one. Neutral binary
  gives the size in its header all the same.
- Every number is followed by one space; a character field is the
  character and a logical `T` or `F`, neither followed by one (a region's
  `S` stands against the next node's type). Doubles are written shortest
  (`1e3`, `.025`, `-.2`, `762e-6`).
- An unset number is `?`, and so is an unset vector, interval or box as a
  whole; no space follows it.
- Pointers and counts (`n_elts` too) are their values: neutral binary adds
  one to them.
- Strings (the header's, field descriptions' short strings, character
  arrays) are their length, a space where a number gives it, and their
  characters; `\0`, `\n`, `\r` and `\\` escape those characters and `\9`
  stands for nine spaces (the format's space compression). A character
  array's length is the node's, the characters it stands for.
- The data is cut into records of about 80 characters, inside a number
  too; line breaks of either kind are not significant and the reader
  leaves them out. Spaces before a number are passed over (the writer
  moves a separator that would end a record to the next one).

`assembly::structure` reads a transmit whose root is an ASSEMBLY: its
instances from `sub_instance` along `next_in_part`, each placing its
`part` (a BODY or an ASSEMBLY, each part once however often it is
placed) by its TRANSFORM. The format reference gives a transform's action
as `x' = (rotation_matrix . x + translation_vector) * scale`, the matrix
row by row: `Instance::rows` is that placement in column form (rows of
`[m0, m1, m2, t]`, model units). A perspective transform or a zero scale
is an issue in words; an assembly holding itself is not followed; nesting
stops at 64 levels. `assembly::name_of` gives a node's name attribute
(`SDL/TYSA_NAME`, characters or Unicode characters). Not checked on a
real assembly file (none was at hand): the matrix's order, which the
reference's formula gives.

The test writer writes both forms (`Writer::text_part`,
`Writer::finish_file` with the block of `**`-lines and, for the text, the
records; `Writer::version_13_text_part` writes the header without an
embedded schema); `testdata::cube_file`, `cylinder_file`, `assembly_file`
and `foreign_face_cube_file` are the XT import's test files. Tests
(`file_tests.rs`): the cube and the cylinder in both forms read to the
same nodes as the embedded data; the version-13 cube in the text form,
with and without the block and its user field size, to the same nodes as in
neutral binary; the text form's tokens (a LIST's schema
differences with inserted fields, `?`, characters against numbers,
records cut in a number); machine-dependent data refused; the assembly's
structure, transforms and names; a face on foreign geometry an issue.
`cli.import_xt_version_13_text_reported` imports the reported assembly of
mitcad#6693.

## Attributes and changes (mitcad#6766)

The `.par` import ([core/par](../par/README.md)) reads two more things of
the embedded data:

- `convert::attributes` gives a node's attributes with their names and
  their numbers, reals and characters as stored; `XtBody::face_nodes` are
  the nodes of the converted body's faces, in the faces' order, so that a
  face's own attributes can be read.
- `read::deltas_lead_back` tells which way a deltas transmit (the changes
  between a partition's marks) leads from the partition stored beside it:
  back to earlier states, so that the partition is the last one, or on to
  a later one. It reads the transmit's beginning, its partition and its
  current mark, not the changes themselves. The changes are not applied.

`Writer::deltas`, `testdata::cube_with_attributes` and
`square_with_attributes` write such data. Tests: `a_body_s_and_a_face_s_attributes_read`,
`a_square_surface_body_converts` and
`a_partition_s_changes_say_which_way_they_lead`.
