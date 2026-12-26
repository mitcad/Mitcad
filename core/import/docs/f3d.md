# .f3d import

The `.f3d` import of `core/import`: entry points and modules, the crashes
it survives, its limits and the failure classes the corpus shows. The notes
on how it works are split by topic into the `f3d-*.md` documents listed in
the [README](../README.md#documents); a new section goes into the document
of its topic.

Entry points:

- `mitcad-cli import-f3d part.f3d [--save part.mitcad] [--report
  report.json] [--design <doc>] [--dump dump.json] [--no-verify]
  [--no-fallback] [--no-compare] [--time-limit S] [--hang-limit S]
  [--threads N] [--references DIR]... [--no-references] [--json]`;
  `--bodies-only` imports the bodies without the history; `--last-item N`
  replays the timeline up to item N, the items after it taking the file's
  bodies as after a stop (mitcad#4951); `--replay-items 75-79,121`
  replays only those items, each from the file's bodies before it
  (mitcad#5992);
- the document command `{"cmd": "import_f3d", "path": …}` and
  `Document::import_f3d_timeline(path, json)`, implemented in
  `core/ffi-imports/src/f3d_import.rs`;
- Rust: `mitcad_import::import_design(&mut doc, &dump, &mut geometry,
  &options)`.

## Modules

| Module | |
|---|---|
| `params.rs` | User and model parameters with the file's names and expressions, in dependency order. Expressions that do not evaluate become values; names MitCad reserves get `_1`. A model parameter is adopted by the feature or sketch that made it (`Document::adopt_parameters`). |
| `sketch.rs` | Points, lines, circles, arcs (counter-clockwise), ellipses, splines (control points, weights, full knots), texts (style, flips, multi-line frame and alignment, text along or fitted to a path), constraints and dimensions by type. Ids are renumbered into MitCad's one id space (points first). Positions are the file's stored solution; the sketch is accepted when MitCad's solve keeps them (1e-4 mm), or keeps them within the import's geometric tolerance with the sketch's regions the file's ([*A sketch solved within the geometric tolerance*](f3d-rounds-4.md#a-sketch-solved-within-the-geometric-tolerance-mitcad396) below), else retried with the fewest constraints and dimensions that keep it off the file's geometry inactive, then with all of them inactive (`partial`; [*Inactive constraints and dimensions*](#inactive-constraints-and-dimensions-mitcad721) below). `sketch/groups.rs`: polygons, sketch patterns, offsets and concentric circle dimensions ([*Sketch patterns, offsets and polygons*](f3d-history.md#sketch-patterns-offsets-and-polygons) below). |
| `features.rs` | Sketch planes (origin planes; imported construction planes with the exact frame as `frame`; planar faces found geometrically; else a fixed construction plane), construction planes (from the entities the decoder reads, mitcad#178: offset, angle, tangent, mid plane, two edges, along a path; through three points, tangent at a point, offset through a point, mitcad#186; else offset from an origin plane or a face found by distance; each checked against the file's plane; else fixed), construction points (at a vertex, at the centre of a circle, where three planes meet) and axes (through two points, along an edge or sketch line, through a round face, where two planes meet) checked against where the file has them (mitcad#186; else fixed), extrude, revolve, fillet, chamfer. |
| `ops.rs` | Combine, mirror, circular and rectangular patterns, shell, offset faces, move, split body, hole, thread, replace face — from external dumps (SCHEMA.md §2), or from the history when the stream decoder gives no inputs (see below). |
| `sweeps.rs` | Sweeps, pipes and lofts ([*Sweeps, pipes and lofts*](f3d-history.md#sweeps-pipes-and-lofts) below). |
| `components.rs` | Components and occurrences. |
| `joints.rs` | Joints, as-built joints, joint origins, rigid groups and ground items ([*Joints*](f3d-components.md#joints) below). |
| `relationships.rs` | Assembly relationships as constraint sets, tangent relationships as tangent rows ([*Assembly relationships*](f3d-components.md#assembly-relationships) below). |
| `refs.rs` | Fingerprints resolved against the replay (bodies by volume and name, or by points on their edges, surface bodies by name or area, faces through `point_on_face`, edges by midpoint and length), planar faces, the edges a fillet consumed, the faces a replace face replaced, the final comparison. |
| `history.rs` | The bodies stored in the file (`StoredGeometry`: the ASM history states and the stored design) and matching of body sets (volume, area, centre of mass, face count). |
| `report.rs` | The import report (JSON and text). |
| `timeline_notes.rs` | The report's outcomes on the timeline (mitcad#170): import notes on fallbacks' base features, partial items and placeholders of items suppressed or failed in the file ([*The outcomes on the timeline*](f3d-fallbacks.md#the-outcomes-on-the-timeline) below). |
| `suppressed.rs` | Items suppressed in the file as suppressed features with their definitions (mitcad#180, [*Items suppressed in the file*](f3d-fallbacks.md#items-suppressed-in-the-file) below). |
| `references.rs` | Components of other documents filled from those documents' own imports, and the captured positions inside them (mitcad#196, [*Components of other documents*](f3d-components.md#components-of-other-documents-mitcad196) below). |
| `reference_folder.rs` | Where the files of the documents a design refers to are: the reference folder next to it, folders and files given, an `.f3z` package's designs (by its `DesignDescription.json`, mitcad#229), the GUIDs the files' manifests list (mitcad#196). |
| `appearances.rs` | The file's appearances and physical materials on the replayed bodies and faces ([*Appearances and materials*](f3d-appearances.md#appearances-and-materials) below, mitcad#228). |
| `scaffold.rs` | What the imports share (mitcad#583): the rewriting of the `$k` placeholders in a candidate's definitions (a placeholder is a whole `$k`, or `$k` followed by `:` or `.`; `$12` is the thirteenth feature, never the second followed by a 2), the core of a candidate (its definitions; the `.f3d` and FreeCAD candidates add their own fields) and the end of an import (notes on the timeline, one undo step; used by the FreeCAD and `.solidcraft` imports). |
| `unchanged.rs` | Extrusions that changed nothing in the file and the earlier extrusion whose tool holds theirs, for a later mirror of them (mitcad#2711, [*Items that failed in the file*](f3d-history.md) in the history). |
| `failed_dressups.rs` | Fillets and chamfers that failed in the file, skipped without evaluating their definitions, which cannot leave the bodies as they were (mitcad#5288, [*Items that failed in the file*](f3d-history.md) in the history). |

## Crashes

OCCT can crash on unusual input (a fillet on imported geometry); the
importer turns crashes into errors (`mitcad::geometry::catch_occt_crashes`,
OCCT's signal handlers). On Linux that needs `OCC_CONVERT_SIGNALS`, which
OCCT's CMake config sets only for Debug and Release; the root
`CMakeLists.txt` sets it for every configuration. A crash that corrupts
memory cannot be caught: a fillet with a strip 1e-4 wide did, hence the
1e-3 of the dressup retry.

## Limits

- Inputs the streams name ([*Named inputs*](f3d-history.md#named-inputs) below) are found only where
  the history state before the item has them by those names: not for
  items without an ASM state of their own (suppressed, or after the
  timeline marker), faces named as they were more than 24 states earlier,
  or edges between the same two faces whose ends do not tell them apart.
  A fillet's or chamfer's edge of an item for which no state is there to
  look in is found by the curve its input stores, where it stores one
  (mitcad#3987), else, where that curve is stale (the design was edited
  before the marker afterwards), as the one replay edge between the faces
  its names are, as the other such inputs found pair names with faces
  (mitcad#4003); first by its two faces where both are side faces of
  extrusions or revolutions the names tell (mitcad#3998: the item's
  operation number and the side face names of its operation).
  Those edges are left to the history.
- Selections decoded from the streams (mitcad#67) and tried before the
  history's guesses: a combine's target and tools, a split's tool (one
  plane, face or body) and bodies, a pattern's or mirror's objects
  (bodies, features or faces) and a mirror's plane (also a planar face), a
  pattern's axis or directions (origin or construction axes, sketch
  lines, edges, faces), a hole's points, type and an extent through all.
  Not decoded: a hole's extent up to an object and its direction (the
  history settles both), a split with several tool bodies (it falls
  back), a rectangular pattern's direction vectors where the entity is an
  axis (the axis gives them; whether a direction is reversed is not
  stored apart from the distance's sign). Sketch texts are not decoded
  from the streams at all (content, font, frame: a text's placement is a
  matrix in some writers' objects and absent in others), so neither is a
  text's construction flag; texts come in only from external dumps. Planar
  faces named as mirror planes or split tools are not found in the
  history yet (only cylinders and edges are), so those items still fall
  back or take the history's guesses.
- Extrusions: the decoder gives the extent codes (one side, two sides,
  symmetric; per side a distance, an object or through all), the
  distances, tapers and start offset, the direction as a vector, the
  object of an extent up to an object (a face by its names, or a plane;
  mitcad#96) and whether a symmetric distance is the whole length. Not
  decoded: which profiles (only how many, see [*What the history settles*](f3d-history.md#what-the-history-settles)),
  a two-sided extent's object side (it falls back), which way a one-sided
  extent through all goes when the stream's flag is not set (the vector is
  the sketch's normal; the history settles it), and thin walls. Participant
  bodies come from their explicit input slot when that slot and its body
  references decode (mitcad#186); unresolved selections retain the older
  reading and history alternatives.
- Features that use bodies of two components at once fall back, and so
  do features across components whose components are placed more than
  once (*Across components*).
- Joints ([*Joints*](f3d-components.md#joints)): a joint comes in as a joint only where it holds
  where the file places the occurrences (*Occurrence placements*);
  occurrence moves are not replayed as MitCad's `move_occurrence`.
  Components of other documents are empty (their bodies, joint origins
  and own occurrences are not in the file): joints of occurrences inside
  them are left out, and a side on one stands on its origin (the corpus'
  fasteners' joints hold there at the placements after them). Geometric
  and assembly relationships, motion links and contact sets are left
  out. Not decoded or not settled: which joint origin of another document
  a side names (the decoder gives its id in the other document only), the
  names of components of other documents, captured positions of top-level
  occurrences named by ids no occurrence has where nothing inside them is
  captured too (left out), motion type codes 3 and 5 (none seen), the
  parameter roles of planar and ball joints' limits (left out), and the
  order of a joint origin's angle and offsets (each joint origin is
  checked against the file's frame). The sides' faces and edges are found
  by their geometry, not by the names the decoder gives (joints have no
  history state of their own to find them in).
- A variable fillet comes with the law `natural`, the natural cubic
  spline of its radii by arc length (straight without mid radii), which
  is the law of the stored roundings (mitcad#3687), and a set of one edge
  without a tangent chain with the start vertex at the start of the file's
  edge; with mid radii it is held to the plain tolerance.
- A G2 (curvature continuous) fillet set, asymmetric ones aside (their
  stored surface is another blend), comes with the section
  `two_span`, the stored roundings' cross-section of two quartic spans
  (mitcad#3878: the stored poles to 1e-15 on a right angle edge between
  planes at tangency weights 1 and 2), and is held to the plain
  tolerance; a constant one with its decoded tangency weight counts its
  inputs as read. MitCad's quintic removed 19 % less than the file there.
- A tangent (G1) fillet set of a constant radius or chord length whose
  decoded tangency weight is not 1 comes with that `tangency_weight`
  (mitcad#4862): the stored blends of such a set are not rolling balls but
  the conic through the rolling ball's contact points, tangent to both
  faces, whose middle weight is the weight times the circular arc's in
  every section across the edge (a design's three blends of weight 2: each
  section a degree-raised conic to 1e-5, its middle weight 2 sin(phi / 2)
  within a few per cent, phi the angle the faces' tangents meet at). The
  set's curvature byte is 0 there; the weight alone tells it. Held to the
  plain tolerance; its inputs count as read with the weight decoded.
- A chamfer's blend corner cuts the bevels across twice their largest
  distance from the vertex; where those cuts end in one plane, the plane
  closes the corner and cuts the faces between the bevels too, as the
  stored bodies do (mitcad#3693: stopped 1.5 times the distance from the
  vertex under a patch tangent to the bevels, 7 % less was taken away
  than in the file at a block's corner and the chamfer fell back). Where
  the cuts end in no one plane the patch is MitCad's own and the looser
  tolerance below holds.
- Asymmetric fillets (G2 ones too), setback
  corners, and chamfers with miter or blend corners are translated, but
  MitCad builds them by its own rules (`reference/dress-ups.md`, `fillet`,
  `chamfer`), so they match the history within the looser conventions
  tolerance (a match is kept with a warning). Which face takes which
  offset of an asymmetric fillet is the set's flip (decoded from the
  streams since mitcad#154, [*The published format descriptions*](f3d-undecoded.md#the-published-format-descriptions-mitcad154)):
  since mitcad#3922 the first offset lies on the face on the left of the
  file edge's direction, as a distance-and-angle chamfer's distance, on
  the other face where the flag is on; the other reading is still tried
  after it. An asymmetric set's rounding is the conic tangent to both
  faces whatever its continuity flag says (mitcad#3922: the file stores
  asymmetric sets flagged curvature continuous with weight 1, their
  stored rounding the elliptic arc within 2 µm, with the volume it takes
  away): the replay builds the conic first and the flag's curvature
  continuous reading only after every conic one, as a guess; with their
  sizes, side flag, tangent flag, corners and edges decoded, the sets'
  inputs count as read. The stream decoder gives these
  options, a fillet's corners, each set's continuity, tangency weight and
  tangent chain, and a chamfer's corners since mitcad#154; before, it gave
  constant radii only and the import built the defaults.
- Replace face needs its target in the replay: a surface body the
  replay lacks makes it fall back unless the target face is planar (then
  a fixed plane). The stream decoder names its faces and tangent chain
  (mitcad#4376, `f3d-history.md`); where the replay has no face of those
  named, or they fail, the history gives them. With the tangent chain on
  the file carries the faces tangent to those replaced along with them
  (rounds raised with the top they round): replayed with `carry_tangent`
  (mitcad#4429), which needs the faces replaced flat and parallel to a
  planar target.
- Threads of older writers (thread class versions before 5) are not
  decoded, nor whether a thread is right- or left-handed (right-handed is
  taken).
- Modelled threads: no reference has a partial one, so how a partial
  thread ends and whether the file sizes the rest of the face are not
  settled (the plain thread is tried, then the sized face). On a face
  whose ends are not planes across its axis (a hole into a curved face)
  the geometry kernel's booleans of the helical flanks can give an
  invalid shape: the corpus's one such thread falls back. A modelled
  thread has four faces a turn (the two flanks, the root and the crest:
  the groove is swept a turn per spine edge, as a spine of one edge over
  many turns makes the cut fail), about 60 for an M10 thread 20 mm long,
  which later operations on the body have to take into account.
- Sweeps, pipes and lofts ([*Sweeps, pipes and lofts*](f3d-history.md#sweeps-pipes-and-lofts)): sections that are
  faces or sketch curves, guide surfaces and inputs of other components
  are not translated; a loft whose sections' sketches have
  many regions is tried with twelve choices of them.
- Not translated: ribs and webs. A coil's plane, frame and choices (type,
  section, position, rotation, operation) are decoded since mitcad#25; a
  coil comes in where it rises along its plane's normal and starts on its
  x axis. No design of the corpus has a rib or a web.
- Surface extrusions, revolutions and sweeps (`isSolid` false; the stream
  decoder tells surface extrusions since mitcad#154) come in as the solid
  features with `surface` set (mitcad#455): a new surface body of the
  walls of the profile's regions, or, for an extrusion whose profile is
  not regions, of the curves it names, else of its sketch's curves when
  the sketch has no regions (a guess the history settles, as a thin
  extrusion's walls). A surface revolution or sweep of open curves is not
  translated (the decoder does not give their curves). Other surface
  features (patches, trims, boundaries, offsets and the like) are classes
  the stream decoder does not know: their sheets come in as stored bodies
  ([*Threads, tapped holes and sheets*](f3d-history.md#threads-tapped-holes-and-sheets)).
- Sketch patterns, offsets and polygons (*Sketch patterns, offsets and
  polygons*) are left out, and their copies and offset curves come in as
  plain curves, where MitCad has no counterpart: patterns with instances
  on both sides of the originals (symmetric), offsets of chains with a
  spline, an ellipse or an elliptical arc whose curves are not where
  MitCad's own derived offset puts them (MitCad computes those curves
  itself; where they are the file's, the offset comes in as MitCad's
  derived offset, mitcad#3977 and mitcad#4014), offset curves without a
  source curve at the distance (e.g. extra
  corner arcs), and copies that are not where the pattern puts them
  (moved instances; suppressed instances are MitCad's skipped ones,
  mitcad#3359 and mitcad#3768). MitCad's pattern counts are numbers and
  its directions vectors: the file's quantity parameters stay unused, and
  a direction along a sketch line keeps its imported direction. External
  dumps do not record these constraints' entities, so from them they are
  left out.

## Known failure classes

Known failure classes:

- extrusions whose result is not the state ("not in the file's
  history"): the right regions are not among those tried, mostly in
  sketches that come in partial (left-out constraints that moved curves,
  undecoded curves) or whose regions the stored profile cuts differently;
  results with the state's volume but another area or centre (a region of
  the same area elsewhere); joins and cuts across bodies of several
  components;
- extrusions that "do not cut into any participant body" or find "no
  bodies in the extrude direction": the replay's bodies before them
  already differ (an earlier fallback took a later state, or the sketch is
  placed on a face the replay does not have), or every region set tried
  lies outside the material;
- an extrusion that matches its state only approximately (within 1e-3)
  stays parametric, with a base feature after it (see *Matching rules*),
  so the items after it do not depend on its parameters;
- fillets and chamfers OCCT does not build (`fillet failed` / `chamfer
  failed`), mostly on the right edges: the stored rounding runs over a
  neighbouring face, which OCCT does only where it runs over that face
  along the whole edge (the port's edge overflow, mitcad#121) and around
  whole circles (built as rings), or the body is a stored one with tolerances
  up to 0.05 mm (the classes and counts: *Fillets and chamfers whose
  by-name definition fails in the kernel*);
- items after the time limit (very large designs);
- patterns whose input is not one of the last six extrusions, or copies
  features other than extrusions (with their fillets, for example);
- items whose state an earlier fallback took the replay past, mostly
  fillets and cuts, which cannot leave the bodies unchanged, so they stay
  skipped or fall back;
- items without a translation ([*Items without a translation*](f3d-components.md#items-without-a-translation)), items of
  unknown classes (`?…`), construction axes, and the untranslated types
  under *Limits*, which are skipped or fall back.


## Inactive constraints and dimensions (mitcad#721)

A sketch is added at three levels, each through the variants of its
reference curves (locked, free with the points that hold the own curves
pinned, free; with and without the derived offsets and the projections):

1. every constraint and dimension the file has, active; where the file's
   own positions break some of them (a sketch not solved again after the
   geometry it is linked to changed: the solve's `stored_violations`),
   again with those inactive;
2. the fewest that keep the sketch off the file's geometry inactive,
   everything else active: the sketch is first added with all of them
   inactive (it must then keep the file's positions), and the inactive ones
   its solution does not meet (the solve's `unmet_inactive`) are the
   candidates; `sketch::inactive::fewest` starts from them (from all, when
   the sketch does not solve with only those inactive) and gives back to
   the solve every group the sketch still solves to the file's geometry
   with, halving the groups it does not (a bisection: one bad constraint
   among n takes about 2 log2 n solves, at most 64 after the first). It
   never asks for the sketch with none of them inactive, which level 1
   showed fails (mitcad#723). Only the first variant whose sketch solves
   with all of them inactive is searched; the others cost one add each;
3. all of them inactive, without the patterns and offsets.

Each attempt is checked as the sketch itself: the file's positions within
1e-4 mm, or within the geometric tolerance with the file's regions (the
active constraints'), from the solved points (`linked::regions_kept`) or
from the solver's own curves, radii included
(`linked::regions_kept_by_curves`, mitcad#4168). Where a solve within the
tolerance changes the regions, the touches the file's numbers hold to
1e-6 mm and no constraint does (a circle its sizes put on a line, a line
ending tangentially on an arc's end, the touch point on both curves
within the geometric tolerance; a curve's end on another curve between
its ends, `sketch::touches`) and that the solve lost (farther apart than
1e-6 mm in its curves) are held by a tangent or coincident constraint of
their own, and level 0 is
tried once more with them (after every variant without); the note says
how many were added (`… places where the file's sizes make curves touch
held by added constraints (inferred from the file's geometry) …`). A
sketch whose sizes hold a line tangent to an arc by a double root solves
only to micrometres there, and lifted such a circle off its line, joining
the two regions it parts. Inactive ones keep their parameters and carry
`inactive_reason` "not met in the imported file"; the sketch view draws
them pink and offers Activate (reference/sketch-constraints.md, *Inactive constraints and
dimensions*). Patterns and offsets the file's positions do not keep cannot
be inactive: they are left out. The note names each inactive one (`1
constraint inactive, not met in the file: coincident k7 (p3 on c5)`), and
the item is `partial`, except at level 1 with the reference curves locked
and the projections made, when every inactive one names reference curves
(directly or by their points) that all follow the replay's edges as
projections (`sketch::names_projected`; a linked curve kept as fixed
geometry is not checked against the model and does not count): the file's
own sketch then does not follow the
projected geometry it is tied to (a slot row held centred on a projected
edge that got shorter afterwards, mitcad#3327), the sketch is the file's in
full, and the item is `parametric` with the note `… the file's own sketch
does not follow the projected geometry they tie it to`. The FreeCAD import does the same with FreeCAD's
solution (`freecad/sketches.rs`). Both readers give each dimension once,
as the file has it (driving with its value, or driven). Tests:
`sketch::inactive::tests` (also: the search never asks for none or all
inactive),
`tests::constraint_tests` (a parallel constraint and a second width among
good ones; a dimension 4 µm off and a coincidence 50 µm off a linked
spline come in inactive; a midpoint the file does not meet on a linked
line that follows no edge, or on an own line, keeps the sketch partial),
`sketch::reference_slack_tests` (which constraints tie the sketch to
projections only), the f3d.corpus_designs entry 912faa9d, `freecad::tests`
(a parallel constraint).

## Units and up direction (mitcad#1937)

**Length unit.** The design segment keeps six unit systems
(`UnitSystems`: `CmMKS`, `MmMKS`, `MMKS`, `InchImperial`, `Imperial`,
`Custom`), and the `AssetSettings` record (the segment's first object)
refers to the one the design uses. That system's `ModelingLength` entry
(property `modelingLengthName`) names the unit as text: `millimeter`,
`centimeter`, `meter`, `inch` or `foot`. The decoder writes it as
`document.default_length_units` (`mm`, `cm`, `m`, `in`, `ft`), and the
replay sets the design's unit to it before the parameters
(`Importer::set_units`). Model coordinates are centimetres whichever the
unit, so nothing else changes. Until mitcad#1937 the stream decoder did
not read it and every design came in in millimetres.

**Up direction.** A design is modelled with Z up or with Y up, a choice
made when the design was started. The file has no separate flag for it;
its standard named views carry it. Each named view record (UTF-16 name
`TOP`, `FRONT`, `RIGHT`, `HOME`) refers to a camera record that ends with
the eye, a `u32`, the target and the up vector (`f64` each, cm). A Z-up
design's Front view looks along +Y with +Z up (MitCad's own Front); a
Y-up design's looks along -Z with +Y up, and in MitCad's views it lay on
its side. The decoder writes the views as `document.named_views`.

**The choice: turn the design, not the views.** MitCad has no per-design
up direction (the view cube, the standard views and named views are Z up
everywhere), so after the replay the import turns a design whose Front
view is not MitCad's by the quarter turns that take it there (Y up: 90
degrees about X), with Reorient Design (`mitcad-import-replay`'s
`upright`). That is a rewrite of the definitions, not a move: the design
stays parametric, sketches go onto the turned origin planes with their
frames, and coordinates, exports and views all agree on Z up. It is part
of the import's undo step and is reported as `upright` (reference/import-export.md,
*The design's length unit and up direction*). Where Reorient Design
refuses (a feature that would fail turned, a body that would not be where
the turn takes it) the design stays as modelled, with a warning. The
documents a design refers to are not turned: the design's placements of
their components are in their own coordinates (`Options::upright` is set
for the design opened only). A Front view off the model axes (set by the
user at an angle) leaves the design as it is.

**When the design is not turned, the report says so (mitcad#2898).** A
design modelled with Y up and left as it is shows the sketches of its
source Top plane (XZ) in MitCad's Front view, which is how the report of
mitcad#2898 described it. The turn above handles that case where the
file supplies the views; every design of the test corpora (534 designs)
keeps the four standard views under these names. Where the design opened
is left as modelled for another reason, `upright` and a warning say why
instead of saying nothing:

- The file keeps no standard Front view, or one that is not along the
  model axes: `upright` has no `up`, `turned: false` and `error` (`the
  file keeps no standard Front view`, `its Front view is not along the
  model axes`), and the warning says that the file does not tell which
  way is up and that Reorient Design turns the design.
- The import was stopped (the user's Stop, or a try run again from where
  a stopped one stopped): the turn recomputes every feature, which the
  stop is there to cut short, so a design modelled with Y up is not
  turned; `upright` has its `up` and `matrix`, `turned: false` and
  `error` `the import was stopped before the design was turned`, with a
  warning. A design modelled with Z up gets neither.

The documents a design refers to get none of this: they are never
turned, and their placements assume their own coordinates.

**A Front view set by the user is not told apart (mitcad#2959).** The
source app lets the user set any view as Front. A design modelled with Z
up whose Front was set to look down on it keeps the Front view of a
design modelled with Y up; the import turns it, and its sketches of the
XY plane show in MitCad's Front view. A survey of 1052 design files
(`MITCAD_F3D_BACKUP`, `MITCAD_F3D_MODELS`, `MITCAD_F3D_CORPUS` and
`MITCAD_MITCAD_REPORTED`, read-only; 1053 design segments with views: 963 Z up, 90
Y up) found no record that tells the two apart:

- Every design segment keeps exactly the four standard views, named
  `TOP`, `FRONT`, `RIGHT` and `HOME` in English and listed in that order
  by one collection record that holds nothing else. Each set is
  exactly the Z-up one or exactly the Y-up one (only `HOME` is
  sometimes off the axes); no file has a mixed set, so no file shows a
  Front view the user redefined.
- Every camera record belongs to one of these views: the segment keeps no
  current camera or view-cube orientation of its own, and no string of
  the design or browser segment names an up direction or an orientation.
  The strings that differ between Y-up and Z-up designs come with the
  writer's version (newer unit-system and browser records) and with
  library components, not with the up direction.

So a design whose Front was set by the user cannot be told from one
modelled with Y up, and Reorient Design is the remedy for the rare
design turned so. No file has translated view names, so the import still
finds the Front view by its name. Without a file from a translated app,
the survey cannot show whether such an app would write other names.

Tests: `build::settings::tests` (`mitcad-f3d-design`: the unit system the
settings refer to, the named views' cameras), `tests::upright_tests`
(`mitcad-import`, mock kernel: a Y-up block stands on Z up in inches, a
Z-up one and a referred document are not turned; mitcad#2898: a block
without a Front view, without the Front one of its standard views or
with one at an angle lies as modelled with the report's reason and one
warning, and a stopped import of a Y-up block says it was not turned,
of a Z-up one nothing), Reorient Design's own
in `reorient_tests` (a base feature without bodies, a Move Face). The
diagnosis script `tools/cli/f3d-reported-house-test.py` (a reported Y-up
design in inches under `MITCAD_MITCAD_REPORTED`; no ctest since
mitcad#2845) reports its unit, the turn, and its occurrences placed as the
file places them, turned.

## Parameters with comments (mitcad#3357)

**The layout.** A parameter record (class `7A6A3D31`) starts with a gap
whose layout depends on the class version, then `u32 number | ref holder
(or 00) | str16 expression | flags | str16 role | … | str16 unit | str16
name | f64 value`. From class version 8 the gap is `u8 | u32 | u8 | str16
comment` (version 9 with one more `u32`). Class version 5 (2022 writers)
keeps the comment there too, as `u8 | str16 comment`, empty without one.
The decoder found the number by trying the offsets 0 to 23 after the
record's attributes, so a parameter whose comment was longer than a few
characters (a user parameter marked "DO NOT EDIT" that clamps a main
parameter with `min(200 mm; max(50 mm; …))`) did not decode, was counted
in `_f3d.parameter_failures` and left out. The dimensions and extrude
distances using it then came in as values (the report's
`parameters.literal`), so changing the main parameter changed nothing.
Before version 8 the decoder (`parse_parameter`, `mitcad-f3d-decode`)
now first tries each printable non-empty `str16` that starts in the
gap's first 12 bytes as the comment the number follows, then the plain
offsets; the comment found so is the parameter's comment where the record
keeps none after the role.

**Said, not silent.** A parameter the decoder still cannot read is never
dropped silently: the report's `parameters.undecoded` counts them (from
`_f3d.parameter_failures`), the summary has a line "parameters not
decoded: N", and a warning says in plain words that parameters of the
file could not be read and that the dimensions and parameters using them
keep their stored values.

Tests: `commented_parameters_of_class_version_5` (`mitcad-f3d-design`: a
synthetic version 5 design with long, short and no comments and a
dimension using a commented parameter), `replay_tests::
commented_clamping_parameters_stay_live_and_undecoded_ones_are_said`
(`mitcad-import`, mock kernel: the min/max chain stays live, an
undecoded count gives the warning) and the ctest
`cli.f3d_reported_commented_parameters`
(`tools/cli/f3d-reported-commented-parameters-test.py`, a reported
design under `MITCAD_F3D_REPORTED` or the `f3d-reported` folder beside
`MITCAD_F3D_CORPUS`: every parameter read, the hole distance, width and
pad height change the bodies within the file's clamps).

## Distances between a sketch line and a face (mitcad#3697)

A sketch dimension between a line of the sketch and a planar face of the
model (`SketchDistanceBetweenLineAndPlanarSurfaceDimension`) was left out
and the sketch came in partly: a MitCad dimension measures between entities
of its own sketch. It is now a `line_distance` from the face's section with
the sketch's plane (`import-replay/src/face_dimensions.rs`): the line where
the plane cuts the face, a linked projection of the face (`section`, as
Intersect makes it; construction, so it bounds no profile) that follows the
face when the model changes, and the sketch's line at the file's distance
from it, driven by the file's parameter.

The stream decoder does not read which face the dimension names (an
undecoded reference, `SCHEMA.md`), so the replay finds it by where it is:
the planar faces of the sketch's component's bodies, and of the other
components' through their occurrences, that are square to the sketch's
plane and lie at the file's distance from both ends of the line within the
import's geometric tolerance. They must all lie in one plane; of several
faces there, the one whose section passes nearest the line's middle is
taken. The dimension is left out, with the reason in the item's note, when
no face is at that distance, when faces on both sides of the line are, when
the face does not reach the sketch's plane (no section line to measure
from), and in a copy of a sketch imported into another component.

Tests: `face_dimensions::tests` (`mitcad-import-replay`: which faces are
taken), `sketch::face_dimension_tests` (the dimension as the stream decoder
and the API's dump give it) and `f3d.models_loft`
(`diff_dim_kind_line_to_face` under `MITCAD_F3D_MODELS`: every item
parametric from the streams and from the dump, the volume within 1e-6).

## Distances between a sketch point and a face or construction plane (mitcad#3699)

A sketch dimension between a point of the sketch and a planar face or a
construction plane (`SketchDistanceBetweenPointAndSurfaceDimension`) was
left out and the sketch came in partly. It now goes the way of the line's
distance to a face above (`import-replay/src/face_dimensions.rs`): a
`point_line_distance` from the point to the face's section with the
sketch's plane, or, for a construction plane, to the plane's guide line on
the sketch's plane: a linked Intersect of the plane (`{"datum": "yz"}` or
`{"datum": "F5"}`, as [construction planes as sketch
references](../../model-api/src/reference/construction-measure.md#construction-planes-axes-and-points-as-sketch-references) make it), which follows the
plane when it moves. The line's distance to a face may also be to a
construction plane now.

The candidates are the planar faces as for lines, the sketch's component's
origin planes XY, XZ and YZ and its construction plane features before the
sketch, those square to the sketch's plane at the file's distance from the
point. A point has such planes on several sides more often than a line
(a block's two opposite sides around it): then the dimension's text
decides, the plane on the side the text lies, seen from the point (or the
line's middle); without a text, or where it does not tell them apart, the
dimension is left out with the reason. The API's dump names the face or
plane with its geometry: then only the candidates in that plane are taken,
and of a face and a construction plane in one plane the kind it names
(from the streams, an undecoded reference, faces first).

Tests: `face_dimensions::tests` (the origin plane found for a point, the
text's side between two faces), `sketch::face_dimension_tests`
(`a_point_s_distance_to_a_plane_waits_for_the_plane`: the stream
decoder's and the dump's form) and `f3d.models_loft`
(`diff_dim_target_construction_plane` and `diff_dim_target_face` under
`MITCAD_F3D_MODELS`: every item parametric, the volume within 1e-6).

## Signed horizontal and vertical distances; linked curves on an earlier sketch's curves (mitcad#3767)

A horizontal or vertical sketch dimension keeps its sign in the file: a
negative value (a storage bin's inner rectangle placed at `Overhang -
WallThk - 0.25 mm`, -3.25 mm, from the sketch's origin) puts its points the
other way round, and a change of its parameters may move the point across.
The model's plain form holds a distance that is never negative, so such a
dimension was refused ("must not be negative"), came in inactive and the
sketch partial; a size change then let the rectangle move freely, its
region split on the projected outline, and the rounding after the cut lost
its edges. A horizontal or vertical distance whose value is negative now
comes in signed (`"signed": true`, `b - a` is the value itself, see
`reference/README.md`), its points ordered so that the file's points meet it
(`import-replay/src/sketch.rs`, `axis_distance`); one whose value is not
negative keeps the plain form.

A linked curve may follow another sketch's curve, not an edge: the same
bin's label sketch traces the rectangle the pocket is cut from, and the
rounding of the pocket's corners shortened its edges on the body, so no
edge or chain of edges follows a whole line. Those lines stayed fixed
reference geometry and the label stayed where it was when the bin grew:
its cut found nothing and the chamfer after it lost its edges. A linked
curve that no edge made a projection of now becomes a linked projection of
an earlier sketch's curve (`{"source": {"sketch": "F15", "curve": "c34"}}`,
[Projecting another sketch's curves and
points](../../model-api/src/reference/sketch-projections.md#projecting-another-sketchs-curves-and-points))
when the curve and its points lie where that curve projects (within 1e-6
mm) and it is the only such curve of the sketches of its component before
it, their own curves before their reference and construction ones
(`linked.rs`, `resolve_sketch_curves`). Ties, other components' sketches
and copies of sketches stay fixed as before.

Tests: `sketch::axis_distance_tests` (`mitcad-import-replay`: a negative
distance signed with the file's side, a positive one plain),
`linked::sketch_curve_tests` (the rectangle's four lines follow the earlier
sketch's own lines, a line drawn the other way turned, a line no sketch has
and a tie kept fixed, an edge's projection first) and the ctest
`cli.f3d_reported_storage_bins` (`tools/cli/f3d-reported-storage-bins-test.py`,
two reported designs under `MITCAD_F3D_REPORTED` or the `f3d-reported`
folder beside `MITCAD_F3D_CORPUS`: no item partial or falling back, and the
height, floor, cell size and grid count changes rebuilding with no failed
feature, the bin's volume changed and the label following the bin's width).

## Smooth joins with a fitted spline (mitcad#3932)

A fitted spline keeps the file's curve: its stored B-spline becomes a fixed
`spline` (MitCad's own fit through the points would not give the same
curve). Its control points were all points of its own, so where the file
joins it to an arc, a line or another spline with a smooth (curvature
continuous) constraint, the two curves did not share their end point in
MitCad and the solver could not take the join: the constraint was left out
and the sketch came in partly.

Where both curves of a `SmoothConstraint` start or end at the same sketch
point of the file, the spline's first or last control point is now that
point (`sketch.rs`, `smooth_joined_ends`), when the point lies where the
stored curve ends (within the import's geometric tolerance, 0.01 mm) and
the curve's knots are clamped (it starts at its first control point and
ends at its last). The curve is unchanged; the other curve ends on it and
the solver holds that curve to the spline's tangent and curvature there.
A smooth join with a fixed spline that does not end where the other curve
ends is still left out, with the reason in the item's note. Other ends of
the spline keep points of their own, as before.

Tests: `a_smooth_join_of_an_arc_and_a_fitted_spline_is_kept`
(`mitcad-import`, the arc and the spline sharing the point, the join kept
and the arc as in the file) and `f3d.models_loft` (`con_smooth` under
`MITCAD_F3D_MODELS`: every item parametric from the streams and from the
dump, the volume within 1e-6).

## Tangent distances between circles and to points (mitcad#3962)

A tangent distance dimension (`SketchTangentDistanceDimension`) was taken
only between a circle or arc and a line (`tangent_distance`); one between
two circles or arcs, or from a circle to a point, was left out and the
sketch came in partly.

Between two circles or arcs it is now a `tangent_circle_distance`, from a
circle or arc to a point a `tangent_point_distance` (`sketch.rs`,
`dimension`). The file stores no side: the side is the one where the
file's geometry measures the file's value (`tangent_side`, the nearest;
a tie keeps the near side): the near sides outside each other (not
written), one inside the other (`inside`), the far sides (`far`), or, between
circles, one's near side to the other's far side (`near_far`, the near
one as `a`). A tangent distance to a line takes its side the same way
(near, `inside` for a line that cuts the circle, or `far`); a dimension
without a value keeps the near side.

Tests: `a_tangent_distance_dimension_between_two_circles_is_their_gap`
(`mitcad-import`: two 5 mm circles 20 mm apart, the 10 mm gap measured
and driven by its parameter, the circles in either order),
`a_tangent_distance_dimension_takes_the_side_the_file_measures` (each side
between circles and to a point, from the file's value) and
`f3d.models_loft` (`diff_dim_kind_tangent_distance` under
`MITCAD_F3D_MODELS`: every item parametric from the streams and from the
dump, the volume within 1e-6).

## Offset dimensions to lines off the sketch's plane (mitcad#4123)

An offset dimension (`SketchOffsetDimension`) between a line of the sketch
and a linked line of an edge that lies off the sketch's plane (an edge of
another component a fraction of a millimetre above the plane) holds in the
file the distance in space between the two lines, both parallel to the
plane. MitCad's `line_distance` and `point_line_distance` measure in the
plane, and the import held the file's value there: a corpus design's lines
moved 2.1 µm, the body extruded from them was that much off the file's, a
later sketch's curves projected from it no longer met that sketch's own
lines, its largest region was open and the extrusion of it touched no
body.

The value is now the one in the plane that gives the file's distance in
space (`sketch.rs`, `offset_in_space`): for the height `h` between the two
entities (the file's sketch-space heights of its points and of its lines
that run parallel to the plane), `sqrt((d16)^2 - (h)^2)` of the file's
parameter, or that number for a dimension without one. Entities at one
height, a driven dimension and a value that does not reach across the
height stay as they were. The height is the file's: a later change of how
far the edge lies off the plane does not follow. The item's note counts
such dimensions ("offset dimensions to lines off the sketch's plane held
as the file's distances in space").

Tests: `sketch::offset_in_space_tests` (`mitcad-import-replay`: the
design's own numbers, a 0.5 mm offset to a line 0.0457 mm off the plane,
come in at the file's 0.4979 mm in the plane; lines in the plane, a value
shorter than the height and a driven dimension as they were; the
parameter's expression evaluates to the distance in the plane) and
`f3d.corpus_designs` (`c3e08097` and `bd57969c` under `MITCAD_F3D_BACKUP`,
two versions of the design: every item parametric but those that build
nothing, the stored bodies' volumes within 1e-5 and 1e-6).

## Distances and lengths between points off the sketch's plane (mitcad#4176)

A sketch of the file may hold points and lines of its own that leave its
plane (a backup corpus design's sketch on a slanted construction plane
has a line from a point 20.78 mm below the plane to one 9.96 mm below
it). The import keeps a point's x and y. An aligned linear dimension
(`SketchLinearDimension`, neither horizontal nor vertical) between two
such points, or a line's length, holds in the file the distance in space
between the ends; MitCad's `distance` and `length` measure in the plane,
and the import held the file's 40 mm there: the solve moved a point
1.49 mm, the dimension came in inactive and the sketch partial.

The value is now the one in the plane that gives the file's distance in
space, as for offsets above (`sketch.rs`, `linear_in_space`): for the
height `h` between the two ends (the file's sketch-space heights of its
points), `sqrt((d40)^2 - (h)^2)` of the file's parameter, or that number.
Ends at one height, a driven dimension, a value that does not reach
across the height and horizontal or vertical distances (which measure
along the sketch's axes) stay as they were. The item's note counts such
dimensions ("distances or lengths between points off the sketch's plane
held as the file's distances in space").

Tests: `sketch::linear_in_space_tests` (`mitcad-import-replay`: the
design's own numbers, a 40 mm distance and the line's length between
ends 10.82 mm apart in height, come in at the file's 38.51 mm in the
plane; ends at one height and a vertical distance as they were; the
parameter's expression, a driven dimension and a value shorter than the
height).

## Angles on linked lines that a projection turns (mitcad#4232)

An angle dimension between two lines measures one of the four sectors
where the lines cross; the import reads which from the file's positions
and the value's text position (`reverse_a`, `reverse_b`: a line's
direction reversed, mitcad#296), on the lines as the file draws them. A
linked line that becomes a projection of its edge is turned where the
file draws it against the edge's direction (the projection's line runs as
the edge does). The angle's flag stayed as it was read on the file's
line, so on the turned line it measured the supplement: a corpus design's
sketch had a 30° angle between a linked line along the top of a face,
drawn from right to left, and a line of its own from the face's left
corner downwards; the import's angle measured 150°, which the file's
positions do not meet, and the sketch came in partly with the angle
inactive and its reference curves unlocked.

Wherever the import turns a line (a linked line made a projection of its
edge, a fixed copy of such a line that follows the same edge, a linked
line that follows a curve of an earlier sketch), the flag of the turned
line in each angle on it is flipped (`linked.rs`, `turn_line`), so that
the angle keeps the file's sector. Offsets of the line alone keep their
side as before (mitcad#3766).

Tests: `linked::tests::the_angle_on_a_linked_line_the_projection_turns_keeps_its_side`
(`mitcad-import-replay`: the design's case, 30° kept on the turned line;
an angle naming the line second flips its second flag; a length on the
line and an angle on other lines stay) and `f3d.corpus_designs`
(`4365a039` under `MITCAD_F3D_BACKUP`).

## Mid planes of a sketch the file no longer has (mitcad#4227)

A mid plane made between a face and the plane of a sketch's profile keeps
its place when the sketch is deleted afterwards: the file keeps the plane
where it was, its face input, and a profile source that still names the
sketch's object, which the file no longer has. The decoder dropped the
whole definition when one input did not decode, and the plane came in
partly, fixed where the file has it (a corpus design's construction plane
between a wall face of a room and the plane of a deleted sketch).

The decoder now keeps such an input as a profile of no sketch
(`f3d-design`, `deleted_profile_source`): a source whose sketch id names no
object of the stream. The replay finds the missing plane by mirroring
(`import-replay`, `features/deleted_sketch_planes.rs`): the other input's
plane mirrored about the plane the file stores is where the sketch lay, and
the origin planes, planar faces and construction planes of the replay lying
there (within the import's geometric tolerance) are the input's
candidates, each paired with the other input as a mid plane and checked
against the file's plane like any other definition. The missing input is
inferred, so the item's inputs are counted as inferred; where no plane of
the replay lies there, the plane stays fixed as before. Only mid planes:
another definition with such an input keeps the fixed plane.

Tests: `a_mid_plane_keeps_the_profile_of_a_deleted_sketch`
(`mitcad-f3d-design`: the input of a missing sketch is a profile of no
sketch, an existing sketch's keeps its sketch),
`deleted_sketch_mid_plane_4227_tests` (`mitcad-import`: a mid plane of an
offset plane and a deleted sketch's plane comes in as the mid plane of the
offset plane and the XY plane, parametric with inferred inputs; one whose
mirrored plane meets no plane stays fixed),
`deleted_sketch_planes::tests` (`mitcad-import-replay`: the mirroring) and
`f3d.corpus_designs` (`143d219b` under `MITCAD_F3D_BACKUP`).

## Sketches whose own lines leave their plane (mitcad#4223)

A sketch of the file may draw its own lines out of its plane: lines from
two corners of a square in the plane up to an apex 225.97 mm above it,
and a line between two points on them at 145 mm, with a plane through
the two rising lines and a 2 mm panel extruded from the trapezoid they
close with the square's side. A planar sketch keeps only its points' x
and y (`sketch.rs`, `translate`), which flattened those lines into the
plane: the plane through them came out as the sketch's own plane (kept as
a fixed plane), and the panel's loop bounded no region (the item fell
back).

Such a sketch now comes in as a 3D sketch (`sketch/lift.rs`). It is made
as the planar sketch first (its translation, the levels of inactive
constraints, the check against the file's x and y), then turned into a 3D
sketch in place as the 3D Sketch check box does
(`Document::convert_sketch_to_spatial`: every id, region and relation
kept), and its own points off the plane (`lifted_points`: more than
1e-6 mm off it, not reference points and not of reference curves, when
one of them is a point of one of its own curves, and its own points are
not all at one height) leave the On Sketch Plane relation and go to the
file's heights. A sketch whose own points all lie at one height off its
plane (a lid's sketch 16 mm under its construction plane, its lines on
projections of a circuit board's edges) is a planar sketch in a parallel
plane: nothing of it leans out, and it stays the planar sketch, moved
along its normal into its plane. One height is within the import's
geometric tolerance (0.01 mm by default, mitcad#224; mitcad#4382: other
saves of that lid keep one end of an own line 0.03 mm long 2.8e-5 mm
higher than the rest, the file's rounding). As a 3D sketch its projections would
follow their source edges in space and pull points on them off the
file's places (up to 1.6 mm in that design). The in-plane relations that
name them and have a form in space the file's geometry keeps become that
form (`spatial_relations`): a point on a line on the line in space, a
midpoint the middle of the line in space, equal lines equal in true
length; the others stay in-plane relations on the points' x and y. The
sketch is kept where every point solves to the file's place within
1e-4 mm, else the planar sketch stays and the item is partial ("its
curves that leave its plane flattened into it"). The note says "a 3D
sketch: <n> of its points off its plane where the file has them".

A plane through two of its lines then takes the lines in space. An
extrusion whose decoded loops (`_f3d_profile_loops`) are curves of such a
sketch that leave its plane takes them as a profile of curves
(`profile_curves`, reference/sketch-3d.md "A 3D sketch's loop in a plane of its
own"), which lies in the loops' own plane and goes along its normal
(`off_plane_profiles`). Where the end of one of the loop's lines lies
inside another (the top line's ends on the rising lines), the cut line
may keep either part: each way is a candidate (`loop_portions`, at most
16), and the history settles which.

An aligned distance between lifted ends or a lifted line’s length keeps
its original parameter or value. The spatial sketch measures the line
between the ends, adding a construction line when none connects the two
points. Its planar translation uses the projected distance until the
sketch is lifted. An included reference point coincident in space with a
lifted end goes to the same height. Included reference curves still
divide the sketch's planar profiles by their projections. Pipe and Sweep
read a path from the spatial sketch at its solved positions.

Tests: `sketch::lift::tests` (`mitcad-import-replay`: the reported
sketch's decoded points, the relations' forms in space, the portions of
the panel's loop), `spatial_loop_plane_4223_tests`
(`mitcad-model-tests-features-extrude`), the reported panel in
`cli.f3d_straight_run_chamfer`, and `f3d.corpus_designs` for the
reported design once it comes in fully parametric.

## Tangency ends, angular sectors and fixed points the file stores (mitcad#4377)

Three facts of a sketch decide which solution the solver takes, and the
import read or guessed them only in part:

- **Tangency ends.** A tangent or smooth relation of the tangency class
  (`24DB790E`) stores three bytes before its sketch reference: for its
  two curves in their stored order, the end each touches at (1 its stored
  start, 0 its end) and whether their directions agree there. The decoder
  gives them as the constraint's `_f3d.tangency`; the replay makes the
  point where both named ends are (one point, or two within the
  import's 0.01 mm) the `tangent`'s or `smooth`'s `at` (reference/README.md,
  mitcad#783), so that where the curves meet at more than one point the
  tangent holds at the file's. Named ends that are apart, a whole circle
  and a tangency of the shared class (no bytes) keep the relation as
  before. The side the tangent keeps follows the sketch's geometry when
  it is added, which is the file's, so the direction byte is kept in
  `_f3d` only.
- **Angular sectors.** An angular dimension stores its measurement after
  its operands: the angle, a quadrant, two points of each line and a
  point of its arc (`_f3d.angular`, `mitcad_dump::AngularMeasurement`;
  read only when the angle is what the quadrant says of the points, to
  1e-6 rad). The replay takes the angle's side from it
  (`stored_angle_side`): the quadrant reverses neither ray, the first, both
  or the second, and of that side and the opposite one (the same angle)
  the one the stored arc point is in. The text position decides only
  for a file without the measurement (mitcad#296).
- **Fixed points.** A sketch point with flag lane 3 set and lanes 4 and 5
  clear (class version 11) is a point the user fixed, besides the
  sketch's origin (lanes 3 and 5, mitcad#641): `isFixed`, a fixed point of
  the sketch (`point_is_fixed`).

Tests: `sketch::relations_tests` (`mitcad-f3d-decode`: the lanes of the
reference model `con_fix`'s fixed points, the bytes of `con_smooth`'s
smooth relation, the measurement of `dim_angular`, and the forms not
read) and `sketch::stored_relations_tests` (`mitcad-import-replay`: the
tangent's `at` at the named ends, none for ends apart or without the
bytes; the stored sector against the text's guess; a fixed point).

## Faces lying on each other, facing opposite ways (mitcad#4383)

A face input of the file is found among the replay's faces through its
point (`point_on_face`), the closest in area first
(`refs::resolve_face_where`). Two faces can pass through the point with
the same area: a split's two pieces have their split faces on each other,
facing opposite ways. A face facing the way the file's face does
(`normal_at_point`) now goes before one facing the other way, within
the exact pass and within the geometric tolerance alike. A shell that
removed the split face of a split's corner piece had been given the other,
larger piece.

Tests: `split_face_side_4383_tests` (`mitcad-import`).

## The stored tangency, angular and fixed-point facts measured on the corpus (mitcad#4546)

mitcad#4377's three sketch facts were measured with the import lab: the
38 files of the sketch-dims fallback class (the coverage run of
8.12.2026) imported in full, and the 1069 files of that coverage run
(the corpus, its inserted documents and the 509 reference models)
decoded with the replay cut short after a second (`--time-limit 1
--no-references`), which is enough for the decoder's lanes and the
sketches it reached:

- **The class.** The item each file failed on first in the 8.12 run (a
  sketch, a construction plane or an assembly relation) comes in
  parametric in 37 of the 38 files; the one left is a construction plane
  held fixed (`a fixed plane`), which none of the three facts touch. Of
  those first items only two sketches hold one of the facts (the smooth
  relation of `con_smooth` and an angle of quadrant 1); both come in
  parametric and the features on them verify. What the files still lack
  belongs to other classes: a joint that moves an inserted component by
  1.7 mm, fillets and a revolve that fall back, and final bodies that
  differ from the file's (for example a face the file keeps as one plane
  that the replay keeps as two, within micrometres).
- **Angular sectors.** 264 stored measurements in 108 files: quadrant 0
  111, 1 50, 2 52, 3 51. 254 lie in the sector of their own arc point,
  which the decoder does not use to read the quadrant, so the reading of
  quadrant 1 as "the first ray reversed" and 3 as "the second" stands on
  48 and 51 samples (and a design whose quadrant-1 sketch the next
  feature verifies on). The others: one standard screw's 11.7° angle
  (quadrant 0, its arc drawn in sector 1, in 7 copies of the screw), two
  41° angles of one design (quadrant 1, arcs in sectors 0 and 2) and a
  180° angle (its arc point on the lines). Each of those designs comes in
  with the file's solids, so the quadrant decides (the stored angle is the
  one the quadrant's rays make, which the decoder checks) and the arc
  point only picks between a side and the one opposite it.
- **Tangency bytes.** Five files store them: `con_smooth`, a gear in three
  versions (two relations each, `1 0 1`, held at the named ends) and a
  hanger (`0 0 0`, the named ends apart, so the tangent holds where the
  curves touch, as before; its sketch is parametric and its extrusion
  verifies). Every other tangency is of the shared relation class. No
  sketch needs the direction byte; it stays in `_f3d`.
- **Fixed points.** No point sets lane 1 or 2 together with lane 3, and
  lane 2 is never set; lane 1 is set on 1608 points without lane 3, which
  the rule leaves free. Lane 3 alone (a point the user fixed) is only on
  the two fixed points of `con_fix`. Lanes 3 and 4 together (1314 points,
  139 of them with lane 0 too) are taken as free; no stored data of the
  corpus says whether they are fixed (the design dumps beside the corpus
  hold no `isFixed`); in the class's files they are in one inserted
  document, whose sketches come in parametric and whose first difference
  from the file is a face split, not a sketch that moved. The decoder's
  rule is unchanged.

The import's trace (`MITCAD_IMPORT_TRACE`) prints what this was measured
from: `f3d: sketch object …: point … lanes […]` for each sketch point with
lane 3 set and lane 5 clear, or with lane 1 or 2 set (and whether the
decoder takes it as fixed), `import:   fixed point …` for each point the
replay fixes off the sketch's origin, `import:   tangency …: bytes […]`
for each relation with tangency bytes and the `at` it gave, and
`import:   angle …: stored quadrant … (arc in sector …)` with the sector
the stored arc point lies in (`stored_arc_sector`).

Tests: `a_stored_arc_point_names_its_sector`
(`sketch::stored_relations_tests`, `mitcad-import-replay`).
