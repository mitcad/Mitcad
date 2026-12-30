# FreeCAD import (.FCStd)

Part of [mitcad-import-fcstd](../README.md); the other imports'
documents are indexed in [core/import](../../import/README.md#documents).

A FreeCAD document is a zip with `Document.xml` (every object and its
properties), `GuiDocument.xml` (visibility, colours) and the OCCT B-rep of
every shape-bearing object's result as FreeCAD last computed it, in its
container's coordinates. `core/freecad` reads the archive and XML
(`roxmltree`, DTDs refused) into typed objects without a kernel.
Enumerations are stored as indices, so it carries each FreeCAD version's
value lists (`data/enums.json`, read from FreeCAD by
`tools/freecad-export/enums.py`).

Hostile files meet bounds well above anything FreeCAD writes (the test
corpora's largest values in parentheses), so that they end in an error or
a warning, never in a stack overflow, a panic or an unbounded allocation
(mitcad#932): XML elements nested deeper than 256 levels are left out with
a warning (9), a value kept as XML keeps 64 levels (4), an expression may
nest 256 levels, counting parentheses, signs and operators of a chain (two
parentheses, four operators), a sketch B-spline needs ascending finite
knots, more poles than its degree (a periodic one's poles wrap around),
a degree up to 25 (3) and
multiplicities adding up to 4096 at most (10). A folder listing an object
twice places it once, and an import places at most a million objects and
link elements (under a thousand objects).

Entry points: `mitcad-cli import-fcstd <file.FCStd> [--save out.mitcad]
[--report report.json] [--bodies-only] [--reference dump.json] [--set
name=expression]... [--json]`; the `import_fcstd` command, run with OCCT by
`core/ffi-imports/src/fcstd_import.rs`. The application runs it in the import
process, like the `.f3d` import.

## Stage 1: structure and stored bodies

`src/lib.rs`: App::Part and Assembly → components; Bodies and the
Part workbench's leaf objects → base features of the stored shapes (one
per component); App::Link → occurrences (arrays, links of links, links to
other files read next to it); visibility, colours and the document's unit
system. Placements come from the file, not from attachments. Datums are
left out, and assembly joints come after the history (mitcad#1557, below);
features inside Bodies and consumed operands are part of their results (a
Body a clone's base feature names is not consumed: it stays a body). A binder's `Context` (the Body or Assembly it is in)
consumes nothing (mitcad#952): only its `Support` is what it binds, so a
Body with binders stays a body. The report says why for each object.
What is no feature is `included`, not `skipped` (mitcad#1960), so the
import's notice counts only what was really left out: an origin and its
planes, axes and point (MitCad's own origin stands for them), a coordinate
system something is attached to (the sketches on it or its planes carry
it; one nothing uses stays `skipped`), the planes, axes and point a
coordinate system holds, and a VarSet or
spreadsheet whose values became parameters (stage 4).
`--bodies-only` stops here.

## Colours as appearances (mitcad#793)

`src/appearances.rs`, after the history (or after stage 1 with
`--bodies-only`), on every body the import made, stored or rebuilt:

- `GuiDocument.xml` gives each object's colours: 0.21 `ShapeColor`,
  `Transparency` (percent) and `DiffuseColor` (one per face, its alpha the
  face's transparency); 1.0 `ShapeAppearance` (one material for the shape
  or one per face, each with its transparency).
- Each colour (its RGB bytes and opacity) is one document appearance,
  `FreeCAD colour <r> <g> <b>` (`, <n> % opaque` when not opaque), made
  once for every body and face that has it.
- A body gets its object's colour: the shape's, or with colours per face
  the one most faces have. FreeCAD's default grey (0.21's 204 204 204,
  1.0's default appearance 204 204 230) makes none: such a body keeps
  MitCad's look.
- A face of another colour than its body's gets that colour's appearance
  (also FreeCAD's grey on a body of another colour, so that it looks as in
  FreeCAD). FreeCAD numbers faces in its stored shape's order: on a body
  of the stored shape that is the face at the same index; on a body the
  history rebuilt (also one whose last feature fell back to a base
  feature) it is the face of the same geometry, found as references are
  (`Importer::planned_faces`). A face FreeCAD's `Refine` merged from
  several of MitCad's is not found; the warning counts such faces per
  body.
- The report gives `appearances` (made) and per body its `color`,
  `appearance` and `face_appearances`. Physical materials are not
  imported.

## Stage 2: sketches

`core/freecad/src/sketch.rs` reads geometry, constraints and external
geometry; `src/sketch.rs` translates, `sketches.rs` places and
checks.

- FreeCAD's curves own their points and Coincident constraints join them;
  joined points become one MitCad point (union-find), as in the `.f3d`
  import.
- Hyperbolas and parabolas become exact rational splines; a B-spline's
  control-point circles become its control points; an ellipse's axis
  lines stay construction lines held on it.
- The plane is an origin plane, a face of an imported body
  (`<feature>:import(j)`) or a fixed construction plane; the definition's
  `frame` keeps FreeCAD's exact placement.
- External geometry on imported bodies becomes linked projections by
  element name. The kernel's `indexed_element` gives a shape's face, edge
  or vertex by FreeCAD's index (OCCT `TopExp::MapShapes` order); every link
  is checked against the same element of the referenced object's stored
  shape.
- External geometry on another sketch (mitcad#952) becomes a linked
  projection of that sketch's curve or point (`{"sketch": …, "curve": …}`
  or `{"sketch": …, "point": …}`, mitcad#904), when the import made that
  sketch earlier on the timeline: an edge is the sketch's curve along the
  edge of its stored shape (a line with the same ends, a circle or arc of
  the same centre, radius and plane; also 1.1's defining external
  geometry, which is part of the sketch's shape), a vertex the sketch's
  point there. An edge, vertex or face of a binder
  (`PartDesign::SubShapeBinder`, `ShapeBinder`) is found the same way in
  the sketches its `Support` names (also through a Body's path, `Body004`
  with `Sketch072.`); a face is the sketch's curves around it, one
  projection for each of FreeCAD's curves. A binder of a feature's result
  is that feature's element, found by its geometry.
- 1.1's `ExternalTypes` (mitcad#998) say what each link makes: its
  projection (0), its intersection with the sketch's plane (1) or both
  (2). An edge's intersection is a linked section (`"section": true`):
  the points where the plane crosses the edge, of a body by the kernel's
  `section_points`, of another sketch's curve by the model's own
  crossings; a face's the curves where the plane cuts it
  (`section_curves`). An element lying in the plane is its own
  intersection, so it stays a projection, as is a vertex. Both: FreeCAD's
  curves are the projection's, its points the intersection's. (Before,
  every link was projected: a circle crossing the plane became a line
  across it, an extra curve of a sketch whose external geometry is
  defining.)
- A FreeCAD link names an element of the object's own shape. When later
  features of its Body changed that element before the sketch (a face a
  pocket split, mitcad#998), the projection reads the body as the
  object's last MitCad feature left it (`"after"` in its record, see
  [reference/sketch-geometry.md](../../model-api/src/reference/sketch-geometry.md), `sketch` definition's
  `projections`), not as the body is at the sketch.
- A body's element of a result of several solids is looked for in each of
  their bodies. Geometry of another component (a Body with a component of
  its own, at a placement or shown by links) is projected through the
  occurrences where the document places the two components first (the
  record's `link`, mitcad#100), so it follows when either moves.
- The projection follows its source when it changes. Other external
  geometry is fixed in place from the stored shapes; the report says why
  (`fixed in place (not linked: <reason>)`): an edge FreeCAD merged from
  several of Mitcad's, a sketch made later or not at all, a source whose
  projection does not match FreeCAD's copy, another document.
- A sketch is accepted when MitCad's solution keeps FreeCAD's points
  within 1e-4 mm (else with the fewest constraints and dimensions that keep
  it off inactive, else with all of them inactive: `partial`, mitcad#721,
  `crate::sketch::inactive` as in the .f3d import; the notes name them)
  and is compared with its stored shape. What MitCad cannot express
  (tangency with ellipses, Snell's law, distances to ellipses and
  splines, intermediate features' elements) is listed, and the sketch is
  `partial`.
- Distances to circles and arcs (FreeCAD 1.0's, mitcad#955), read from
  the stored geometry as the gap outside the circle or the one inside it,
  whichever is the value: a line outside a circle is MitCad's
  `tangent_distance`; the others are a `concentric_distance` from the
  circle to a construction circle about its centre: through the point
  (a point's distance), touching the line across it, touching the other
  circle (two circles outside each other: about the first; one inside the
  other: about the inner one, touching the outer one from inside; about
  the same centre: the two circles' own concentric distance). A distance
  neither gap gives is left out with both readings. A right angle between
  a line and external geometry's circle holds the line on the circle's
  projected centre.
- Symmetric about a line is MitCad's Symmetry about that line; about a
  point (mitcad#3455) it is MitCad's Symmetry about a center, with no
  helper geometry (before: a construction line between the two points
  and a Midpoint of it). Only where the center is joined to one of the
  two points, which a Symmetry about a center refuses, the construction
  line and its Midpoint are kept.

## Stage 3: history

`history.rs` drives it, `features.rs` translates PartDesign features,
`part.rs` Part workbench objects, `primitives.rs` objects without a MitCad
feature of their own, `elements.rs` references.

- Every PartDesign Body and every Part workbench result stage 1 made a
  body of (extrusion of a sketch or of another object's faces, revolution
  of a sketch, face of sketches, primitive, operation) is rebuilt as
  MitCad features, with the Bodies its booleans use and the
  operands of its tree. All objects, sketches included, come in
  dependency order (ties in document order).
- The file keeps every feature's own result, so each replayed feature is
  checked against FreeCAD's stored shape: volume, area and centre of mass
  of the Body's MitCad bodies within 1e-5 relative (mitcad#539), and the number of
  solids. Where FreeCAD's conventions are uncertain a few readings are
  tried (directions, taper signs, a chamfer's first face, which sketch
  regions are material).
- A feature that cannot be translated, fails, or does not give FreeCAD's
  shape becomes a base feature of its stored shape that replaces the
  Body's body (`replaces`, keeping its id); later features continue on
  it. One whose stored shape equals its base's is skipped.
- References (`Pad.Face6`, `Edge12`) are taken from the referenced
  object's stored shape and found by geometry in the MitCad body holding
  its result — first as it is now, else as it was right after the object
  (the name then carries through later features). Whole circles, and
  the straight seams of a face of revolution (a hole's wall), are the
  same wherever each side started them (mitcad#835). An edge FreeCAD merged
  is all of MitCad's pieces along it, each named by the two faces it lies
  between (`E{a|b}` without a number, every edge between them) where all
  the edges between those faces are pieces of it (mitcad#793): a sketch
  edit upstream that changes the pieces still finds the edge.
- Fillets and chamfers with `UseAllEdges` are a set of every edge of the
  body (`all_edges`, mitcad#793), taken when the feature is computed, not
  the edges the body had at the import: edges a sketch edit adds are
  rounded too, and edges it takes away are no error.
- A Body's tip before its last feature suppresses the features after it.
- Bodies are named, shown and coloured as in FreeCAD (colours: above). A
  replayed result that FreeCAD keeps as one
  shape of several solids (a Part extrusion of a face of two sketches) is
  all the MitCad bodies made of it (mitcad#541): the first named after
  the object, the others `<label> (2)`, …, measured together against the
  object's place.
- `primitives.rs` builds: a cone, a prism, a part of a turn as a section
  sketch on a fixed plane turned or extruded (a cone's and a partial
  cylinder's sizes are dimensions of that sketch); a wedge as a ruled
  loft; an ellipsoid (or a part of one: its section turned, then scaled)
  as a scaled sphere; a pad along a slanted direction as a sweep along a
  fixed line; a MultiTransform as a chain of patterns and mirrors, each
  one a pattern or mirror of the one before (the model's patterns of
  patterns); a linear or polar pattern followed by a Scaled transformation
  of as many occurrences as that pattern with `scale` (its copies scaled
  about the original's centre of mass, mitcad#59). The model's `helix`
  feature and the hole's counterdrill and taper exist for FreeCAD's
  helices and holes.
- Scaled transformations anywhere in a MultiTransform, and
  MultiTransforms of the whole body (mitcad#539): a Scaled transformation
  first (or alone, or a Scaled feature of its own) is a `scale_pattern` of
  the originals and the transformations after it patterns of it; after
  others it is the `scale` of the pattern or mirror before it, with
  `scale_groups` when its occurrences are fewer than that one's elements
  (FreeCAD scales the copies before it in that many runs, each copy about
  its own centre: the model's scale does too, through patterns of
  patterns). Two linear patterns and a Scaled one over all their copies
  are one pattern of two directions with `scale`. More runs than the
  pattern or mirror before it has elements (mitcad#542): the runs split
  the copies of the patterns before it, so each of those carries the same
  scale counted over all the copies (`scale_copies`), and the model
  scales each copy relative to the inner copy it is made of. Several
  Scaled transformations: their scales on the patterns before each
  (`scales` where one scales already), the factors multiplying. The
  import writes no `scale_about` (mitcad#5630): the model's default, the
  first original's centre of mass, is the centre FreeCAD scales about;
  `scale_about` contact (the start of a hole or cut on its face) is for
  scaled patterns made in MitCad.
- What FreeCAD 1.0 and 1.1 store (mitcad#542, measured on
  `pd_scaled_general`, `pd_scaled_inner` and `pd_scaled_several`): once a
  Scaled transformation follows others, every copy but the original whose
  factor is 1 is left out of the result, also the later transformations'
  copies of it (0.21 keeps them). The import's first reading for those
  versions gives each pattern the `skipped_copies` of its own such copies;
  the patterns after it still copy them (`dropped_copies` in
  `features.rs`).
- A MultiTransform of the
  whole body (1.0's TransformMode "Transform body", 1.1's "Whole shape")
  is a chain: the first transformation a pattern or mirror of the body,
  each next one of the one before (mitcad#547: the model's pattern of a
  pattern of bodies copies the body as it was before them at every
  product of the elements), all with `combine`, which is FreeCAD's
  product of the transformations. A Scaled transformation of the whole
  body (mitcad#542, mitcad#547): FreeCAD scales about the Body's origin
  carried with each copy (`pd_scaled_body`: the scaled body's box starts
  at the origin, the copy's at the copy's origin); it is read as in
  features mode (a `scale_pattern` of the body first; scales, runs over
  the copies of the patterns before, the copies 1.0 and 1.1 leave out as
  `skipped_copies` of the body's copies), with `scale_center` the Body's
  origin (`pd_scaled_body_more`: after two transformations each copy at
  its own factor, the bosses' centres as FreeCAD stores them).
  Reference models `pd_multitransform_body`, `pd_scaled_body` and
  `pd_scaled_body_more` (1.0 and 1.1), `pd_scaled_general`,
  `pd_scaled_inner` and `pd_scaled_several`.
- Conical and growing helices are helices with a `growth` per turn
  (`Pitch * tan(Angle)`, or Growth) and `"construction": "freecad"`
  (mitcad#83; helices made in MitCad use MitCad's own construction),
  built as FreeCAD 1.0 and 1.1 build them (the profile follows the Frenet
  frame of a spiral a hundred times as far from the axis): they match
  those versions' stored shapes to 1e-11. Files FreeCAD 0.21 saved get
  `"construction": "freecad_0_21"` (mitcad#2818): 0.21 sweeps the
  profile along the same far spiral built in one piece per turn, raised
  along the axis by ten thousand times the profile's height above the
  axis' origin (1.0 only for a narrowing helix, and by the origin's
  height otherwise), with the frame turned towards that spiral lowered
  along the axis (an auxiliary spine at the same fraction of its length)
  instead of the Frenet frame. Rebuilt so (found by rebuilding them in
  FreeCAD 0.21.2's own Python against its stored shapes), the conical,
  growing, reversed narrowing and left-handed growing helices and the
  narrowing cut outside the profile match 0.21's stored shapes to 1e-11
  of the volume, their end caps to 1e-8 mm; 1.0's construction left the
  reversed narrowing one 5.9e-3 off and the left-handed growing one a
  fifth too small (429 mm³ where 0.21 holds 518). A subtractive helix
  cutting outside the profile (Outside) is a helix that intersects.
- A threaded hole is a hole plus a cosmetic thread (ISO metric, Unified,
  Whitworth incl. BSP `G 1/4`, NPT, tyre valve threads of ISO 4570). A
  modelled ISO metric or Unified thread is first rebuilt as FreeCAD cuts
  it (its `makeThread`): the groove's section (60° flanks, the root P/8
  wide at the major diameter plus the class's clearance) on a plane
  through the axis, swept by a `helix` from a pitch above the top as deep
  as FreeCAD's thread runs, then the hole; then as a modelled `thread`
  (#57's profile with the bore as the minor diameter). That `thread`'s
  ends are `run_out` (mitcad#1302): FreeCAD's groove starts above the top
  and threads a countersink or counterdrill there, leaving no flat lip,
  and its hole thread has no end chamfers.
- A hole is drilled at its sketch's circle and arc centres, or, without
  any, at its points: each drawn point once, in the sketch's order, and no
  construction point (FreeCAD's sketch shape leaves those out). Coincident
  points are one MitCad point and one hole; listing it twice made the
  hole's tools overlap and the cut gave no solid (mitcad#835, reference
  model `pd_hole_points`).
- Datum planes: attached flat with only a normal offset → `offset`
  plane; attached to an origin plane and turned a quarter (or not), with
  the offset along its normal → `offset` from the parallel origin plane;
  turned about the support's x or y axis → `angle` plane; otherwise
  `fixed`.
- Sketches and datum planes whose attachment turn an expression drives
  about a line in their support's plane (its x or y axis or any line
  between) become `angle` planes about that line.
- Part extrusions (`part.rs`, mitcad#539) follow FreeCAD's lengths: the
  direction's length forward when LengthFwd and LengthRev are both zero,
  Symmetric the forward length in all (LengthRev unused), a reverse
  length alone one side against the direction.
  - Of a sketch into faces (Solid off): FreeCAD's prism of the sketch's
    wires, walls without caps, is a surface `extrude` of the sketch's
    curves (not construction; 1.1's defining external geometry too); off
    the normal along FreeCAD's direction (`direction`); tapered, a
    surface `extrude` of the sketch's regions with the tapers (curves
    take none).
  - Of a sketch along a direction off its normal (mitcad#541): an
    `extrude` with that `direction`, its lengths along it (parametric)
    and its tapers growing the profile in its plane, as FreeCAD's
    `makeDraft` grows the wires (no longer a sweep along a fixed line).
  - Of another object's faces (a Part::Face, a mirrored face, a scripted
    object's face that fell back; Solid on or off, FreeCAD extrudes a
    face into a solid either way): an `extrude` of each face of its
    bodies (`profile_face`, mitcad#535) with the tapers, along the face's
    normal (`Dir` tells along or against it; the other way is the second
    reading) or, off it, along `Dir` (`direction`, mitcad#541; a curved
    face only so, untapered), then a base feature without bodies that
    removes the faces' bodies, which the extrusion consumes (as a
    mirroring does). A base of several bodies (a Part::Face of several
    sketches) extrudes the faces of all of them; where another object
    uses the base too, the extrusion works on the copy of its first body
    and its others, which stay for that object.
  - Of an object's edges (mitcad#541; a Part Circle, RegularPolygon,
    Polygon or Line, a Draft wire: an object without faces that only
    Part extrusions use, `included`): a fixed `construction_plane` (the object's placement
    where the edges lie in it, else the plane through its straight edge
    and `Dir`) and a `sketch` of the edges as fixed geometry on it, then
    the extrusion of that sketch (Solid on: its material regions, those
    inside an even number of its loops, any number of them, mitcad#547:
    `"$<i>:profiles"` in a candidate is the regions of the sketch added
    i-th; off: a surface extrusion of its curves). `partial`: the
    object's own sizes (a circle's radius) are not carried over.
  - Edges in no one plane (mitcad#547; Solid off, along `Dir`): grouped by
    planes they lie in (a line in the plane through it facing the
    direction, a conic or a planar spline in its own), each group a fixed
    sketch and a surface `extrude` of its curves along the `direction`;
    together FreeCAD's prism of the wire, as several surface bodies.
  - A helix (mitcad#547, mitcad#2856; a Part::Helix from its Pitch,
    Height, Radius, LocalCoord and placement, or a helix edge alone or
    among other edges; Solid off, along `Dir`): a `helix_curve` about a
    fixed axis that is the helix exactly (the axis through where it
    starts, the way it rises, right- or left-handed, its radius, pitch,
    turns and start angle), a 3D sketch on the component's XY plane that
    takes its curve in as a reference curve (where it lies, not
    projected), and a surface `extrude` of that curve along the
    `direction` by the lengths: FreeCAD's prism of the helix itself, as
    for a spline in no plane below (with its splines, one sketch and one
    extrusion). Before, a line was swept along a fixed `helix` path
    without turning, and the lengths were a fixed line; now the lengths
    are the extrusion's. A Part::Helix's Helix Curve takes its sizes
    (mitcad#2896): the radius is its Radius, the pitch its Pitch and the
    turns Height / Pitch, each the translated expression where one drives
    the property in FreeCAD (else FreeCAD's number), so the Helix Curve
    follows the parameters the helix follows, and the extrusion is
    parametric (no longer `partial`). The parameters made of the helix's
    own properties (`<label>_Pitch`, when another expression names them)
    are adopted by the Helix Curve; when the extrusion falls back, the
    sizes' expressions keep FreeCAD's values in the report. A helix edge
    of another object stays `partial` (its object keeps no sizes); with
    the OCCT kernel such an edge is read as its B-spline (the edge reader
    returns lines, conics and B-splines only), so it takes the spline
    route below. Checked in the import lab (mitcad#2896) on the
    reference models with a helix in a Part extrusion (`part_extrusion_last`
    and `part_extrusion_rare` with their variants, FreeCAD 0.21.2, 1.0.2
    and 1.1.4): none falls back, every measure agrees with FreeCAD's
    dump, and the variants' changed parameters too. The Part helix's
    extrusion is parametric, its walls within 2.6e-10 of FreeCAD's
    stored shape (area and centre over size; 1.0.2 1.4e-15); the plain
    shape's helix edge comes in as one spline in no plane (4.6e-17) and
    the conical helix's stored splines are clamped and take the spline
    route (8e-17 to 1.1e-16). `freecad.corpus` holds the Part helix's
    extrusion to `parametric` (`# Mitcad expects: parametric Ribbon`).
    Not settled by these files: none has a left-handed helix (an edge
    is read as its B-spline whatever its hand; a Part helix's hand is
    its LocalCoord). The walls' face orientation is compared since
    mitcad#3448 (the sheet's signed volume, Tests below): the surface
    extrusion of these curves runs them as drawn (`curves_as_drawn`),
    as FreeCAD's prism follows its edges; before, its chains ran as thin
    walls do, bending to the left about the sketch normal, and the
    spline bending to the right (`Arch`) came in with its faces turned
    over (signed volume -1.4517 against FreeCAD's 1.4517). In the import
    lab all five surfaces of the 12 models (and the 6 changed runs)
    agree with FreeCAD's signed volumes (Ribbon, Kinked, Cone, Mixed,
    Arch; within 1e-6 relative).
  - A spline in no plane (mitcad#2829; Solid off, along `Dir`, alone or
    among other edges): a 3D sketch on the component's XY plane holding
    the spline through control points fixed at the stored curve's poles,
    with its degree, weights and full knot vector (so the stored curve
    exactly), and a surface `extrude` of its curves along the
    `direction` by the lengths, each where it lies: FreeCAD's prism of
    the curve itself (the model's surface extrusion of a 3D sketch's
    curves out of its sketch plane, which only an extrusion along a
    direction of its own takes). The six reference files with such an
    extrusion match FreeCAD's stored shapes to 6e-16 (a line swept
    along the spline, as before, was off by 1.8e-3: the sweep
    approximates the surface). A spline whose ends are not its end poles
    (not clamped) falls back.
  - A conical Part::Helix, a helix among other edges (mitcad#548,
    mitcad#2856; Solid off, along `Dir`): with the walls of the edges in
    planes as above; a conical Part::Helix is its stored curves (the one
    Part helix reader, `fixed_paths.rs`, shared with Part sweeps; the
    B-splines FreeCAD approximates a conical helix by are clamped, and
    the edge reader keeps them so: a periodic spline is made non-periodic
    and one longer than its edge is cut to the edge's range, both of which
    leave the ends at the end poles, so the spline route takes them;
    `partial`: its sizes are not carried over), splines
    in no plane extruded where they lie as above, and a helix edge a
    `helix_curve` as above. The report's note counts the walls in words
    (`walls of edges in one plane, …, and of 2 splines in no plane and one
    helix, a surface extrusion of a 3D sketch's curves along the
    direction`), leaving out what there is none of.
  - FreeCAD fails these itself, and so they fall back with that reason
    (no parametric counterpart when FreeCAD marks them invalid): a curved
    face, a helix or edges in no one plane along the base's normal
    (FreeCAD finds the normal of a plane only); tapered ones (it tapers by
    offsetting planar wires); Solid on of a helix or of edges in no one
    plane (it makes faces of planar closed wires only).
- A Part::Face of sketches (face makers Bullseye, Cheese, Extrusion; the
  simple one, mitcad#547, where no wire lies in another, which then makes
  the same faces) is a `patch` of each sketch's regions inside an even
  number of wires. The simple face maker's faces of nested wires
  (mitcad#548), overlapping, one filling each wire: a region without
  holes is its wire's face; a region with holes is patched, the opening
  of its outer wire patched (`patch` `boundary.opening`: the loop's
  plane) and the region's patch removed by a base feature without bodies
  (which opening is the outer one is the kernel's geometric order: the
  first, else the last reading).

## Stage 4: parameters and expressions

`params.rs`; `core/freecad/src/expression.rs` parses FreeCAD expressions
into a tree whose references the import resolves; `spreadsheet.rs` reads
cells.

- Before the timeline, user parameters are made from spreadsheets'
  aliased cells (and cells expressions name by address), VarSets'
  properties, sketches' named constraints, and feature properties other
  expressions refer to — in dependency order, with FreeCAD's names where
  MitCad accepts them.
- Every expression bound to a value the import carries over (a feature's
  length or count, a sketch's dimension, an attachment offset along a
  normal as an offset construction plane, a sketch or datum plane turned
  about its support's x or y axis as an `angle` construction plane, a
  side offset that moves a quarter-turned plane along its normal as an
  `offset` from the parallel origin plane, the attachment offset of a
  coordinate system that carries a sketch, on it or on one of its planes,
  as the sketch's placement on its plane, mitcad#1930) becomes that value's
  MitCad expression.
- The translation maps references, units, constants, the conditional and
  functions (written out where MitCad has no equivalent) and keeps
  FreeCAD's precedence. An integer property's expression is rounded as
  FreeCAD rounds it (`round(Count / 2)`).
- Each translated expression is evaluated and compared with FreeCAD's
  stored value; one that differs or does not translate keeps FreeCAD's
  value, with the reason in the report. Not translatable: a shape's
  measure (e.g. bounding box), side offsets that only move a sketch or
  plane within itself (kept as numbers), turns about other axes or with
  shifts (a fixed plane). Cells of quantities
  MitCad lacks (e.g. kilograms) are left out.
- Expressions on objects kept as stored shapes (e.g. BIM objects) stay
  unused.

## Face profiles, chosen sketch edges, Part fillets of two radii (mitcad#539)

`profiles.rs`, `part.rs`; the reference models `pd_profile_faces`,
`pd_profile_edges` and `part_fillet_variable`.

- A Pad's, Pocket's, Revolution's or Groove's `Profile` that is a planar
  face of a body (`(Pad, Face6)`) is the extrusion's or revolution's
  `profile_face`: the face found by geometry in the body holding the
  object's result, as other references are, swept along its outward
  normal (FreeCAD's profile normal is the face's normal as it is
  oriented) or turned about the axis. Extrusions go by distances only
  (Length, TwoLengths, Midplane), as MitCad extrudes a body face; a taper,
  an extent up to something or a custom direction off the face's normal
  is not translated. Without `AllowMultiFace` FreeCAD takes only the first
  element the link names; with it, several faces are not translated.
  Revolutions of a body face are MitCad's `revolve` with `profile_face`,
  made for this (`Kernel::revolve_face`).
- A sketch `Profile` with chosen edges (`(Sketch, [Edge1, Edge5, …])`)
  counts only with 1.0's `AllowMultiFace`: FreeCAD then makes faces of the
  wires those edges form. The import takes the regions of the whole
  sketch that lie inside the regions the chosen curves bound on their own
  (in FreeCAD's material reading: inside an even number of their wires,
  1.1; the outer ones with their holes, 1.0). Without `AllowMultiFace`
  (and in 0.21) FreeCAD ignores the chosen edges and takes the whole
  sketch; the import does too (before, any chosen edge was a fallback).
- A link to a whole object is no sub-element in older files
  (`count="0"`) and one empty sub-element in FreeCAD 1.x
  (`count="1"`, `<Sub value=""/>`, as in every Pad's and Pocket's
  `Profile` of a 1.2 document); the reader takes both (and an empty `sub`
  of a list entry) as the whole object, for every link (mitcad#708).
- A `Part::Fillet` edge of two radii (`(edge, R1, R2)`) is FreeCAD's
  `BRepFilletAPI_MakeFillet::Add(R1, R2, E)`: R1 at the start of the
  edge's curve, R2 at its end. The import gives each such edge a set of
  its own with a `variable` radius from R1 at `start_vertex`, the MitCad
  vertex at the first point of the stored edge's curve (MitCad's single
  edge rounding is the same OCCT call); radii within OCCT's confusion
  (1e-7 mm) are one constant radius, their mean. A closed edge (no start
  vertex) is tried with the radii either way. An edge whose rounding runs
  on into tangent edges FreeCAD did not list is rounded along the whole
  chain by MitCad and may then differ from FreeCAD's (the check decides).

## Binders, extents across components, turns over a full turn (mitcad#955)

- A Pad's, Pocket's, Revolution's, Groove's or Hole's `Profile` that is a
  binder (`SubShapeBinder`, `ShapeBinder`) of one whole sketch, not moved
  or offset: in the sketch's own component that sketch; in another
  component (a binder in one Body of a sketch in another) a sketch of the
  binder's, hidden, on the bound sketch's plane seen through the
  occurrences where the document places the two components first, each of
  the bound sketch's profile curves and points a linked projection of its
  curve or point (`{"sketch": …, "curve": …}` with the `link`), so the
  profile follows the sketch. A hole drills at the projected circles'
  centres, else at the projected points, as it does on the sketch. A hole
  also drills at the circles and arcs of 1.1's defining external geometry
  (part of the sketch's shape, whose circles FreeCAD drills at; before,
  a reported model's hole missed one of its five places: off by 1.2e-2).
- A face of a binder of a feature's result named by an extent (`UpToFace`
  = (binder, `Face44`)) is that feature's face found by its geometry, as
  external geometry finds it (mitcad#952).
- An extent up to a face or a body of another component (a Body at a
  placement): the face is read in its body's component through the
  occurrences where the document places the two components first (the
  definition's `object_links`, the model's mitcad#762).
- A symmetric extent up to a face (1.1's SideType Symmetric, Midplane):
  FreeCAD extrudes side one up to the face (moved by the offset) and
  mirrors that side across the sketch plane. Up to a planar face (or a
  plane) parallel to the sketch it is `two_sides`: up to the face, and as
  far the other way (a distance: it does not follow the face). Up to
  other objects it falls back with that reason (MitCad's extrusions have
  no mirrored side).
- A Revolution of TwoAngles adding up to more than a full turn: FreeCAD
  turns the profile back by Angle2 and revolves by the sum, which OCCT's
  revolution takes less a whole turn (100° and 280°: 20°). The turn runs
  from 360° less Angle2 to Angle past the profile: `two_sides` with
  `angle2` = Angle2 − 360° (negative: the model's side two then ends past
  the profile, mitcad#955).
- Sketches attached to an origin's plane named as the origin's element
  (FreeCAD 1.x's `(Origin, XY_Plane013)`, or the role `XY_Plane`) lie on
  that plane (MitCad's origin plane there), as those attached to the plane
  itself (before: "parallel to it (its support is not imported)").
- External geometry whose link the file no longer has (FreeCAD keeps its
  last copy, its source missing) is fixed in place from the copy, so the
  constraints on it hold (before: left out with them).
- Two sides with a negative length (1.1's SideType Two sides, the
  TwoLengths type): FreeCAD's side then ends on the other side's side, the
  solid between the two ends; MitCad's `signed` sides are tried first (a
  side through all or up to an object is cut off there), then each side
  its own way.
- An extent up to a planar face MitCad's body does not have as one face
  (FreeCAD split or merged it otherwise) is up to that face's plane, fixed,
  as FreeCAD takes the face's surface without its limits where the profile
  reaches past them.
- A hole from a sketch bound into another Body may have centres where that
  Body has no material: FreeCAD drills there too, cutting nothing. Such a
  centre (its axis missing the body's box, or no edge of FreeCAD's stored
  result about its axis) gets no modelled thread groove and no thread on
  its wall.
- A Body whose result is several solids at a feature (a pad of two
  profiles apart, a pad just clear of the solid before it) is that many
  MitCad bodies (mitcad#997). A Pad or Pocket joins with or cuts all of
  them (a tool touching none is a body of its own, as FreeCAD keeps it a
  solid of its own). A Hole drills all of them, as FreeCAD cuts the
  Body's whole shape: each solid its holes reach is drilled, and its
  modelled thread groove cuts all of them too; a Mitcad thread on the
  walls names the walls of the bodies the hole's drilled length meets
  (their boxes grown by its radius). A Fillet or Chamfer is one feature
  per body its edges and faces are on (`<label> (body 2)`, …), with
  `UseAllEdges` one per body. (Before, these fell back with "the Body is
  several bodies here", and the fallback's one body of FreeCAD's solids
  then lost all but one of its solids in the next join: a reported
  model's cog pad gave 2 solids against FreeCAD's 3.)
- The other features that worked on the Body's one body take all its
  bodies too, as FreeCAD applies them to the Body's whole shape
  (mitcad#1004). A Mirrored, LinearPattern, PolarPattern or
  MultiTransform of the whole shape (`TransformMode` whole shape, or no
  originals) copies each of the bodies, each copy joined to every one of
  them it touches, as FreeCAD fuses a copy with whichever solid of the
  Body it reaches (`combine` with `combine_any`, mitcad#1006): a copy
  that reaches only another of the bodies joins that one, one that
  touches several joins them into one (the first of them), one that
  touches none stays a body of its own, and a later copy joins those too.
  (Before mitcad#1006 a copy joined only the body it is a copy of, so a
  mirror image reaching the other solid stayed apart and the Mirrored
  fell back on the solid count.) The whole shape of a Body of one body
  keeps `combine` alone. A Boolean works on the
  bodies the other Bodies' bodies reach (their boxes meet, and the
  kernel's contact test does not find them apart): a Fuse joins them
  with the tools into the first of them (with none reached, the tools
  join the first body as solids of their own), a Cut cuts each (with
  none reached, the first: nothing changes and the tools go), a Common
  intersects each and removes the others (`remove_body`), as FreeCAD's
  common leaves nothing of them. A Draft is one draft per body its faces
  are on, a Thickness one shell per body its faces are on (without
  faces, each body is hollowed closed). An additive or subtractive
  Ellipsoid is joined with the bodies its box reaches, into the first of
  them, or cut from each of them (the other primitives join or cut all
  the bodies as a Pad does). Before, all of these fell back with "the
  Body is several bodies here".
- A circle or arc seen edge on (a sketch square to its plane) projects to
  the line between its exact extremes, as FreeCAD's copy holds it; a
  sketch point at a line's end is not the edge along that line.

## Binders of another Body's sketch (mitcad#963)

- The sketch of the binder's that a Pad, Pocket, Revolution, Groove or
  Hole takes for a binder of one whole sketch of another component
  (mitcad#955, above) lies on the bound sketch's own plane (an origin
  plane, a construction plane or a face of that component) with the
  sketch's `plane_link` through the occurrences where the document places
  the two components first (mitcad#100), and the bound sketch's own frame,
  so that it follows that plane as its projections follow the curves; a
  plane of a third component (the bound sketch's own `plane_link`) is
  seen from the binder's component through the same occurrence. Where
  that plane is not found at the binder's place on the timeline (a face
  that later features of the other Body took away), it lies on the origin
  plane of the binder's component parallel to it, else on a fixed plane,
  as before.
- A sketch attached to a face of such a binder (the face the binder makes
  of the bound sketch) lies on the plane of the binder's sketch, with its
  `plane_link`, when that is the sketch's plane, with the note `on the
  plane of <sketch>, which <binder> binds`. The binder's sketch is made
  for it before the sketch, also when no feature takes the binder; for a
  binder of a sketch of the sketch's own component that plane is the bound
  sketch's. Before, such sketches lay on a plane parallel to the face
  (`its support is not imported`).

## A reported assembly's last fallbacks (mitcad#964)

- A modelled thread's groove is cut about every centre the hole drills
  and the body reaches: the solved positions of the sketch's circles, of
  1.1's defining external circles and arcs, or of its points (before:
  the sketch's own circles only, so a hole drilled at an external arc's
  centre had no thread there and its result was off FreeCAD's by 1e-3).
- A Pad or Pocket along a reference axis or a custom direction parallel
  to the profile's normal: FreeCAD's Direction is the one before Reversed
  turns it, so Reversed pads or pockets the other way, and that is the
  first reading.
- A Pad whose tool lies flush with two tangent walls of the body, which
  OCCT's exact union got wrong on MitCad's body (its faces merged by the
  earlier booleans, where FreeCAD's history keeps them split): such a
  join loses volume and is tried again with a fuzzy value
  (reference/solid-features.md, "Joins that lose volume").

## Clones, a hole at a face, binders of features, joints (mitcad#1557)

A reported assembly's last fallbacks and partial sketches.

- A Body's base feature (`PartDesign::FeatureBase`, FreeCAD's PartDesign
  clone of another Body, `bases.rs`): FreeCAD takes the base's shape
  without the base's own placement and places it by the FeatureBase's
  `Placement`. It is a `derive` of the MitCad bodies of the base (a Body
  or Part object the replay rebuilt, or a body of a stored shape), linked
  through the occurrences where the document places the two components
  first, then a `move` to where FreeCAD's placement puts it (none when the
  copy is there already). An expression on the placement drives the move
  (the placement plus the fixed difference the occurrences make, `Off -
  40 mm`). A base the import does not rebuild (a union of scripted
  objects) leaves the Body on FreeCAD's stored shape, a fallback without a
  parametric counterpart that names the base and its objects.
- A Hole whose `Profile` is a planar face of a body (`(Revolution,
  Face1)`): FreeCAD drills at the centres of the face's circles and arcs
  (a ring's two circles are one centre), along the face's normal. The
  hole's placement is that face (found as a pad's face profile is) at
  those centres (`{"type": "face"}`). A modelled thread or several faces
  are not translated.
- External geometry whose `ExternalGeometry` link has no mapped name
  (1.1's link to a binder's face, `ReferenceMirrored.Face1`, one external
  geometry per edge of the face) is that link's (before, it read as a
  link missing in the file and was fixed in place). Concentric circles
  (a ring face's) are told apart by their radii, so a constraint on the
  outer one stays on it.
- A binder of a feature's result whose geometry a sketch projects (the
  feature's face or edge, found by its geometry), or whose face an extent
  goes up to, is carried and `included` with how; a binder nothing uses
  for its geometry, or one with a use that is not carried, is `skipped`
  with that reason.
- Expressions: a reference `<<Label>>.Width` to an `App::Link` reads the
  property of the object the link shows (a VarSet, a spreadsheet). A
  sketch without a support is placed by its `Placement`: an expression
  that moves it along its normal makes it lie on an offset plane from the
  origin plane, by that expression; its attachment offset FreeCAD does not
  apply (kept as a number, with that reason). Expressions that stay
  unused say why: a scripted object's, a turn of a Body's or part's
  placement or a link's placement (their occurrences' placements,
  numbers; a position moves the occurrence since mitcad#1560, below), a
  placement FreeCAD computes from the attachment.
- Assembly joints (`joints.rs`): Fixed, Revolute, Cylindrical, Slider and
  Ball joints are MitCad joints of the same free motions (rigid,
  revolute, cylindrical, slider along z, ball) in the assembly's
  component. Each side is the occurrence path of the referenced object
  (the object a reference starts from may be a sub-assembly's part:
  the path goes down to it) with FreeCAD's connector as the frame
  override of the component's origin: `Placement<k>` is in the
  coordinates of the object the reference's path ends in, after the
  placements along the path that are not occurrences. Where the file
  places the parts, opposed z axes are the joint's `flip`, and what the
  kind holds fixed its `angle` and `offset`; a joint that would move a part
  is not added. The connectors are on the picked elements where they can
  be and the limits are carried (mitcad#1560, below). Distance, Angle,
  Parallel, Perpendicular, gear, belt, rack and screw joints have no MitCad
  kind and are skipped with that reason. Grounded joints ground their
  occurrences, as before, and count as `included`.

## Body positions, joints on their elements, joint limits (mitcad#1560)

- Positions driven by expressions (`placements.rs`): a Body with a
  placement of its own and a part are each an occurrence of a component
  of their own at the object's placement (a Body whose position an
  expression drives gets one even at the origin). Where expressions drive
  `.Placement.Base.x`, `.y` or `.z`, the occurrence starts without those
  coordinates and a `move_occurrence` of its parent component (named
  `<label> placement`, after the bodies and before the history) adds
  them by the translated expressions (a bare parameter, `Off`, or an
  expression, `Off - 25 mm`); the occurrence is where the file places the
  object and follows the parameters. A turn by an expression, a grounded
  occurrence, an expression that does not translate or a move that does
  not land where the file places the object keep FreeCAD's number, each
  with its reason in the expression's row. Links keep their numbers.
- A clone of such a Body (a base feature) is a linked copy that follows
  the Body's occurrence: its move takes the Body's driven coordinates off
  again (`Off - Off - 30 mm`), so that the copy stays where the clone's
  own placement puts it, as FreeCAD places it, when the parameters change.
- Joint connectors on their elements (`joints.rs`): a side whose
  reference picks a face, an edge or a vertex of a body the import made in
  the component the side's path ends in is that element (`{"body",
  "face"}`, …), as MitCad's joints take a frame from it (a planar face's
  middle, a round face's or a circular edge's axis, a straight edge's
  middle along it, a vertex), with `frame_override.shift` moving that
  frame along its own axes to FreeCAD's connector, so the connector
  follows the element when the part changes. Where the element's z axis
  is not along the connector's (a vertex's), the override also gives
  FreeCAD's axes. A face whose boundary MitCad's body has otherwise (a
  face a hole or pocket cut, its cut edges not the same) is found by its
  surface: a face of the body's solids on the same plane, cylinder, cone,
  sphere or torus. A side on an element of a sketch, of a part's compound,
  of another document, or one MitCad gives no frame stays FreeCAD's frame
  fixed in the part (`joint` is then `partial`), the note says why per
  connector; a joint that does not hold on its elements where the file
  places the parts is tried on FreeCAD's frames.
- Joint limits: `EnableLengthMin`/`Max` with `LengthMin`/`Max` bound the
  slide (`tz`) of a slider or a cylindrical joint, `EnableAngleMin`/`Max`
  with `AngleMin`/`Max` the turn (`rz`) of a revolute or a cylindrical
  joint, with their expressions. They are taken as they are where they
  hold the value at which the file places the parts, else turned round
  (FreeCAD's other sense: `-max` to `-min`), else left out with the
  reason; limits of a kind without that motion (a ball's, a rigid
  joint's) are left out with that reason.

## Not translated (fallback)

With `preserve_history` (*Preserve parametric history*, mitcad#7372,
`core/import-fcstd/src/preserve.rs`) none of these come in as their stored
shapes: a definition that fails or differs stays (`failed` or `partial` in
the report), and an object without one is a placeholder with the reason.
What follows is *Preserve geometry*, the default.

Part sweeps (mitcad#548) through several sections of which one is an
open wire or a wire in no plane (MitCad's loft of curve sections takes no
centre line), and of a section of several wires; Part extrusions
(mitcad#2829) of a spline in no plane whose ends are not its end poles
(a 3D sketch's spline starts and ends at its end control points); binders (no separate binder
feature: sketches project their geometry, see stage 2; features take the
sketch one binds, see above; reported as information when their use is
carried, as described below); Draft and Python objects (`Part::Part2DObjectPython`). The Part extrusions FreeCAD
fails itself (a curved face, a helix or non-planar edges along the
base's normal, tapered or with Solid on) fall back with that reason.

Each fallback has a group in the report (`features[].fallback_group`,
mitcad#539), so that the corpus test shows which kind grows:

- `missing` (missing in MitCad): FreeCAD's definition needs a feature or
  an option the translation does not have yet; its reason says "not
  translated". These are the ones to build.
- `no_counterpart` (no parametric counterpart): a scripted object (a type
  ending in `Python`, such as Draft's `Part::Part2DObjectPython`, whose
  shape comes from a script MitCad does not run), a plain shape
  (`Part::Feature`, without a definition), or an object FreeCAD itself
  failed (its stored shape is invalid, e.g. a modelled thread FreeCAD
  1.0 did not make). These stay fallbacks.
- `other`: translated, but no reading built or gave FreeCAD's shape
  within the check (or an input of it was not found).

The readable report adds the group to each fallback's line and the counts
(`fallbacks by group: 1 missing in MitCad, 4 without a parametric
counterpart, 0 other`); `freecad.corpus` prints them per file and in
total. A file with any of them fails the corpus test unless it is in the
corpus folder's lab queue (mitcad#2739, below).

Translated, but measured off FreeCAD's stored shapes (mitcad#59; the
check's limit is 1e-6, the reference models `pd_helix_more`,
`pd_helix_outside`, `pd_hole_modelled`, `expr_datum_turns`):

| Case | 0.21.2 | 1.0.2 | 1.1.4 | Why |
|---|---|---|---|---|
| Conical helix | 1.8e-7 ✓ | 2e-14 ✓ | 2e-14 ✓ | 0.21.2: by 1.0's construction; by 0.21's (`freecad_0_21`, mitcad#2818) 1e-11 in FreeCAD 0.21.2 |
| Growing helix | 1.4e-6 | 5e-14 ✓ | 5e-14 ✓ | 0.21.2: as above |
| Reversed narrowing, left-handed growing helices | 5.9e-3, 1.9 | ✓ | ✓ | 0.21.2: by 1.0's construction (0.21's left-handed growing helix holds a fifth more); by 0.21's 1e-11 in FreeCAD 0.21.2 |
| Helix cut outside the profile | 3.4e-6, 2.9e-4 | 1.4e-4, 1.2e-4 | 1.4e-4, 1.2e-4 | FreeCAD refines the intersection (Refine): its stored shape lies 1e-5 of the volume and 1e-4 of the size in the centre from the plain intersection of its own helix and support (measured in FreeCAD 1.1); without Refine the conical one matches (9.9e-7). The 0.21.2 file has Refine off: its conical one was off by 1.0's construction; by 0.21's its helix matches 1e-11 in FreeCAD 0.21.2 (mitcad#2818) |
| Modelled ISO metric thread (M6, blind) | 1.3e-6 | FreeCAD fails it | 1.3e-6 | The groove's flanks: FreeCAD sweeps the section by the Frenet frame along a helix approximated turn by turn, MitCad's helix keeps the axis as its binormal (the area differs by 1.3e-6; volumes agree to 3e-7) |
| Modelled Unified thread (1/4 UNC, through) | 2.0e-6 | 1.9e-6 | 2.0e-6 | As above |
| Modelled tyre valve, Whitworth, NPT threads | | | | FreeCAD rounds the tyre valve crests and cuts Whitworth's 55° profile; MitCad's modelled thread is the 60° one, tapered 1:16 for NPT (mitcad#733) |
| Attachment turns about an axis out of the support's plane, or with a shift | | | | MitCad's planes turn about lines in them (an `angle` plane); a turn that also turns the plane within itself has no parametric plane: a fixed plane, FreeCAD's value kept |

Tyre valve threads exist from FreeCAD 1.1; their holes import parametric.

FreeCAD itself fails a revolution up to the first face, a groove up to a
face, and (0.21, 1.0) a draft pulled along an origin axis; the reference
models leave these out.

## Pipe modes, tapers along custom directions, turns to the last face (mitcad#539)

- Pipes (AdditivePipe, SubtractivePipe) in every orientation mode are
  sweeps: Standard keeps the profile's angle to the spine, Fixed is the
  `parallel` orientation, Frenet the sweep's Frenet `frame` (tried first,
  then the Standard reading: along a planar spine they differ only where
  its bend changes side), Auxiliary the `frame` towards the auxiliary
  spine's sketch edges (FreeCAD's `AuxilleryCurvelinear`, in 1.1 `AuxiliaryCurvilinear`, by default on:
  the points at the same fraction of the two lengths; off: where the
  auxiliary spine crosses the plane square to the spine), Binormal the
  `frame` `constant_binormal`. FreeCAD sweeps a pipe in its own placement
  (1.0 and 1.1 take the profile's) and takes `Binormal` there as it is,
  so the import turns it by the pipe's `Placement` (and the Body's); the
  frame keeps that binormal, turning the profile only about it (not the
  sweep's fixed `binormal`, which keeps the path's tangent). MitCad's
  geometry sweeps them with the pipe shell modes FreeCAD sets (OCCT's
  Frenet, auxiliary and constant binormal frames), within 1e-7 mm as
  FreeCAD does; the OCCT port's patch 1030 corrects the curvilinear
  rule's frame's second derivative, which bent the pipe between its
  sections (a bar turned by an auxiliary spine held 784.9 of its
  800 mm³).
- A Pad or Pocket along a custom direction off the sketch normal is an
  `extrude` along that `direction` (no longer a sweep along a fixed line):
  its lengths parametric, along the direction (FreeCAD's over the cosine
  with `AlongSketchNormal`), and its tapers grown in the profile's plane by
  the length along the direction times their tangent, as FreeCAD's
  draft of the profile does (an offset wire moved along the direction, a
  ruled loft). The taper's sign and the direction's are tried both ways.
- A Revolution up to the last face is a revolution through the Body's
  body to its last face; FreeCAD 1.0 and 1.1 compute neither up to the
  first nor up to the last face ("not yet supported"), so no file holds
  one to check. A Groove through all (1.1) is a full turn; FreeCAD 1.0's
  Groove turns by its Angle whatever its Type, so a groove of any other
  type is also read by its angle.
- Reference models: `pd_pipe_modes` (Binormal along a sloped arc, its
  binormal in the pipe's placement; Frenet,
  Auxiliary with and without curvilinear points; variant BarWidth),
  `pd_taper_direction` (tapered pads along custom directions, along the
  normal and the direction, a circle, symmetric, a pocket; variant Taper)
  and `pd_revolution_upto` (a groove through all, a reversed revolution up
  to a face; FreeCAD 1.0 and later; variant GrooveWidth).

## Part sweeps, framed sections, face sections, several faces (mitcad#543)

- `Part::Sweep` of sketches along a sketch's edges (`Spine`) is a new
  body: one section a `sweep`, several a `loft` along the spine as its
  centre line; `Frenet` the Frenet `frame` (tried first, then at right
  angles to the spine: FreeCAD's corrected Frenet frame, which MitCad's
  default frame is along a planar spine), `Solid` off a surface.
- PartDesign pipes through several sections (Transformation Multisection)
  in the Frenet, Binormal and Auxiliary modes are lofts along the spine
  with the mode's frame (the loft's `frame`, the pipe shell's modes as the
  sweep's); the Fixed mode since mitcad#547 (below).
- A section of a loft or a pipe, or the profile of a pipe, that is a
  planar face of a body (`Profile` = (feature, `Face<n>`)) is the loft's
  `face` section or the sweep's `profile_face` (mitcad#543: the sweep of a
  body face, the face found in the body holding the feature's result).
- A Pad, Pocket, Revolution or Groove of several faces (`AllowMultiFace`)
  is one feature per face, the first with the feature's operation, the
  others joined to it (`" (face 2)"`, …; as many as there are since
  mitcad#547).
- Reference models: `part_sweep` (a Part sweep, in the Frenet mode,
  through two sections, as a shell; variant TubeRadius) and
  `pd_pipe_sections` (pipes through two sections in the Frenet, Binormal
  and Auxiliary modes, a pipe and a loft of a block's top face, a pad of
  two faces in FreeCAD 1.0 and later; variant SectionRadius).

## Fixed pipes through sections, Part sweeps of other objects, many faces (mitcad#547)

- PartDesign pipes through several sections in the Fixed mode are lofts
  along the spine with `orientation` `parallel`: the sections keep their
  direction and only move along it (the pipe shell in a fixed frame, as
  FreeCAD builds it).
- `Part::Sweep` along or of objects that are not sketches
  (`sweep_inputs.rs`): a cylindrical Part helix as the spine is a fixed
  `helix` path from its Pitch, Height, Radius, LocalCoord and placement;
  edges of an object with a body here (`(Box, Edge3)`) the body's edges by
  name; edges of an object without one (a Part Line, Circle, Polygon, a
  Draft wire) one straight edge a fixed line, else the edges as fixed
  geometry of a sketch on a fixed plane (the object's placement where
  they lie in it, else the plane through them). A section that is an
  object's closed edges in one plane (a Part Circle, RegularPolygon,
  Ellipse) is such a sketch's one region; an object of one vertex (a Part
  Vertex) a fixed `point` section of the loft. Objects of edges or a
  vertex that only Part extrusions and sweeps use are `included`, without
  a body; the sweep is `partial` (their own sizes are not carried over).
- Profiles of any number of faces (`AllowMultiFace`): one feature per
  face, `" (face 9)"`, `" (face 10)"`, … after the eighth.
- Reference models: `pd_pipe_fixed_sections` (pipes through two and three
  level circles along a rising arc in the Fixed mode; variant
  SectionRadius), `part_sweep_objects` (sweeps along right- and
  left-handed Part helices, a Part arc and a Part line, of a sketch, Part
  circles, a Part hexagon and a Part vertex; variant WireRadius) and
  `pd_many_faces` (a pad of ten faces, FreeCAD 1.0 and later; variant
  Rise).

## Part sweeps: conical helices, edges and sections in no plane, open sections, PartDesign results (mitcad#548)

- One reader of Part helices for extrusions and sweeps
  (`fixed_paths.rs`, `Importer::part_helix`): a cylindrical helix is a
  fixed `helix` path from its sizes; a conical one (Angle) has no fixed
  helix path, so its stored edges (FreeCAD's B-splines of it) are a path
  of `fixed_curves` (a model path of fixed lines, arcs and B-splines).
- A spine of edges in no plane of an object without a body (a plain
  shape's spline, a Draft wire leaving its plane) is a `fixed_curves`
  path.
- One section of an open wire (a Part arc) is a surface sweep of its
  fixed sketch's curves, one of a wire in no plane (a warped Part polygon)
  a surface sweep of `fixed_curves`: FreeCAD makes no caps of either, a
  shell whatever Solid says. Several sections of which one is such a wire
  fall back (MitCad's loft of curve sections takes no centre line), as
  does a section of several wires.
- Spines and sections of PartDesign features' results (`(Pad, Edge<n>)`,
  `(Pad, Face<n>)`): the Body is replayed for them (a Part object's
  operand that is a PartDesign feature replays its Body), the edges and
  faces found in the Body's body. A Part sweep's spine and sections only
  read their objects: they make no copy of a body and use none up (the
  objects stay for the others).
- Reference model `part_sweep_more` (a sweep along a conical Part helix,
  along a spline in no plane, of an open Part arc and a warped Part
  polygon into surfaces, along a PartDesign block's top edge; variant
  WireRadius).

## Pipes along a Body's edges, holes at a feature's circles (mitcad#1087)

- A PartDesign pipe's spine (or auxiliary spine) of edges of a feature of
  its own Body (`(Pocket001, [Edge2, Edge1, …])`, as FreeCAD 1.x saves a
  pipe along edges of the solid it adds to): the path of the body's edges
  by name (`{"body", "edges"}`), found in the body as it is before the
  pipe, as a Part sweep's spine of a body's edges is
  (`Importer::body_edge_path`). A spine of a whole object that is not a
  sketch still falls back.
- A Hole's `Profile` of circular edges of a feature (`(Pad, [Edge47,
  Edge44])`: FreeCAD 1.x drills at circles of the Body's shape): the
  imported sketch whose circles or arcs those edges are (the same centre,
  radius and plane, to 1e-6), the feature's own profile sketch first,
  then the component's other sketches; the hole's points are those curves
  (`sketch_points`), so it follows the sketch. Edges that are not circles
  of one imported sketch fall back.
- A `ShapeBinder` with an empty `Support` holds only a stored copy of a
  shape; it is skipped with a warning (no bound sketch to carry), and a
  sketch attached to its face comes in where FreeCAD placed it, on an
  origin plane parallel to it.

## Chosen circles, points and faces of a sketch; holes off its plane (mitcad#1195)

- A Hole whose `Profile` names edges of its sketch, with `AllowMultiFace`
  (`(Sketch003, [Edge2, Edge3])`), drills at those circles and arcs only
  (before: at every circle of the sketch, also where a pocket of its other
  circles had cut already); vertices of the sketch's shape are the
  sketch's points there, and an element FreeCAD marks missing
  (`?Vertex8`) drills nothing. Without `AllowMultiFace` the whole sketch.
- A Pad's or Pocket's `Profile` of chosen faces of a sketch
  (`(Sketch012, [InternalFace2])`, FreeCAD 26.x; the faces of the areas
  the sketch's curves bound, a ring and the disc inside it apart, kept in
  the sketch's `InternalShape`): the sketch's regions whose inner point
  lies inside those faces' boundaries in the sketch's plane.
- A Hole at circular edges of a feature that lie at one distance along
  the sketch's normal from the sketch whose circles they are (the far end
  of a pad of that sketch): the holes start on the plane through them, a
  fixed plane, at the centres the sketch gives (partial: they do not
  follow a later change of the sketch).
- A tapered hole with a cosmetic thread (a pipe tap hole): the hole with
  its taper, the thread left out with a note (MitCad's thread goes on a
  cylindrical wall; FreeCAD's cosmetic thread adds no geometry).
- External geometry whose link FreeCAD itself lost (the extension's
  missing flag, no `ExternalGeometry` link) stays fixed in place with the
  warning above.
- A Coincident (or a tangency joining two ends) whose points FreeCAD's own
  stored geometry keeps more than 1e-3 mm apart joins nothing (mitcad#1194):
  FreeCAD's solver could not meet it (a join to a stale copy of external
  geometry whose link is gone, `?Face63`, 525.6 mm off) and kept its
  geometry. Joining them moved the solved sketch (226 mm), which was then
  not imported and its pocket fell back; the constraint is left out
  (`FreeCAD's geometry does not meet it`), the sketch partial.

## Carried binders in the report (mitcad#1100)

A binder is `included`, at information level, when every geometric use
survives in an imported sketch's linked projections or in a replayed
feature that actually refers to the bound sketch. The report and a named
information notice identify the binder and how its sketch was carried.
Within the same component a feature can use the original sketch directly;
in another component it uses the linked projecting sketch made for the
binder. This does not add a second object to the report or its counts.

Classification follows accepted definitions and checks their final
projection sources, occurrence links and feature references. Preparing a
binder's sketch while trying a feature is insufficient if that feature
falls back. An unused binder, a failed consumer, an unrecognised geometric
use, or any external link kept only as fixed geometry retains the normal
`skipped` warning, even if another use of the same binder was linked.
An attachment's copied origin plane alone is not evidence that the
binder's geometry was carried. Bodies-only import is unchanged.

## Tests

Documents are kept outside the repository (`MITCAD_FCSTD_CORPUS`).
`tools/freecad-export` makes reference models and dumps with FreeCAD 0.21,
1.0 and 1.1 in the isolated distro
([development.md](../../../docs/development.md#freecad-reference-models-and-corpus)).
The ctest `freecad.corpus` (`tools/cli/CMakeLists.txt`) imports every
document and compares those with a dump; for models with a variant it
changes a parameter in MitCad (`import-fcstd --set`) and compares with the
variant FreeCAD recomputed after the same change. Every document must
come in fully parametric (mitcad#2739): no object and no feature of its
history may fall back to FreeCAD's stored shape, nor in the changed
import. A file whose history fell back fails, with its fallbacks by group
on its line (`fallbacks: 1 missing, 4 no counterpart, 0 other`); the last
line has the totals. The documents known to fall back are listed in the
corpus folder's `lab-queue.txt` and skipped, with one line on them; a
document leaves the queue when the import lab gets it fully parametric,
with its narrow test
([development.md](../../../docs/development.md#the-lab-queue-files-that-fall-back)). Each document is checked
in a child process of its own, several at once (`mitcad_run_parallel`;
`MITCAD_CORPUS_JOBS`, `MITCAD_CORPUS_MEMORY`, `MITCAD_CORPUS_TIMEOUT` as
for the `.f3d` corpus; `MITCAD_CORPUS_JOBS=1` checks them one after
another), and the lines come in the documents' order. The ctest
`freecad.corpus_designs` (`tools/cli/fcstd-designs.cmake`, mitcad#997)
checks single documents found by their content ids under those folders
and the folders beside them (reported documents): no fallback (a document
that falls back is in the lab queue by its content id; the count an entry
could allow, mitcad#1557, went with mitcad#2739), the Body's volume within
the bounds it gives (FreeCAD's within 1e-6 relative), and the outcomes of
the objects listed for it. Its documents are checked several at once too,
the longest first, so the test takes as long as its longest document
(mitcad#7641). A full run for
numbers before and after a change:
`MITCAD_CORPUS_JOBS=8 ctest --test-dir build/dev -R freecad.corpus -V`,
or with a release build's CLI
`cmake -DCLI=build/rel/tools/cli/mitcad-cli -DRUNNER=build/rel/core/mitcad_run_parallel -DWORK=build/fcstd-corpus -P tools/cli/fcstd-corpus.cmake`.
Some models need FreeCAD
1.0 (VarSets, extents up to shapes) or 1.1 (Whitworth and NPT threads). Ellipsoids and skewed cylinders are
B-spline and extrusion surfaces that FreeCAD's own measures integrate less
exactly (up to 4e-4) than MitCad's; the reference check does not compare
those. Nor does it compare the measures of shapes brought in as FreeCAD
stored them where FreeCAD's are those of OCCT's plain fixed Gauss points
(`Kernel::fixed_point_properties`, `placed[].fixed`): MitCad integrates
faces bounded by B-splines of many spans more exactly (mitcad#139; 2e-6 of
the volume on the hydraulic cylinders of the assembly example).

A surface without solids is also compared by which way its faces face
(mitcad#3448): its area and centre do not depend on that, but FreeCAD's
volume of a sheet (the dump's `volume`) is its faces' signed volume, a
third of the integral of `(p - r) · n`, which changes sign when the faces
are turned over. The point `r` is not the origin: the kernel's volume
integration (`BRepGProp::VolumeProperties`) takes the faces about the mean
of the shape's vertices as its edges use them (each vertex as often as an
edge has it), which for a closed shell changes nothing and for an open
sheet decides the number. With `--reference` the import measures each such
place's faces (`placed[].sheet`: the signed volume about the place's
centre and the vector area, in world coordinates, from
`Kernel::signed_volume_about` at four points of each body; a replayed
body's stored shape too, `placed[].stored_sheet`), takes `r` from the shape
FreeCAD stored for the object (`Kernel::vertex_mean`,
`placed[].sheet_reference`), moves the signed volume there and compares it
with FreeCAD's within the place's tolerance of the faces' area times their
reach from that point. A part's or a link array's compound of FreeCAD's
shapes is not read, so its places are not compared so. Faces turned over
are reported as such (`its faces face the other way from FreeCAD's`) and
are a difference whatever the integration; only an invalid shape, or one
FreeCAD's mesh disagrees with, is no reference for them. A plane face
through `r` has a signed volume of zero either way: the check says nothing
there.

