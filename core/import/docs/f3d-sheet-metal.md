# The .f3d import: sheet metal

Sheet metal features of the file replayed as native sheet metal. Part of
the [.f3d import](f3d.md) notes; the [import
documents](../README.md#documents) list the other topics.

## Sheet metal

Sheet-metal items (mitcad#211) of the `.f3d` and the `.ipt` import
(`core/import-sheet/src/sheet.rs`) come from the decoders as the dump's sheet items
(`SCHEMA.md`, *Sheet metal*) and replay as MitCad's native sheet
features (`reference/sheet-metal.md`, *Sheet rules and base Face*, *Folded sheet
features*), each checked against its own history state as any other item:

- **A face** (the `.f3d` base flange, the `.ipt` face that makes a new
  body): `sheet_face` of its sketch's regions (those its decoded loops
  select, else those of its measured profile), the material on the side of
  the sketch's plane the decoder gives (the reference side `front` along
  MitCad's sketch normal, `back` against it), with the rules: the first
  face of a rule of the file makes a `sheet_rules` feature named
  `Sheet rules <rule>` in the face's item (its own timeline row, before
  the face), and later faces of that rule and side use it. The rules'
  values are the file's parameters (the thickness parameter, the bend
  radius and reliefs as expressions of it), so a changed thickness
  rebuilds the sheet. The corner relief's type is the rule's corner relief
  shape where MitCad has it (round `round`, square `rectangular`,
  mitcad#3807). The bend relief's type is the rule's straight bend relief
  `rectangular` (mitcad#3848), its tear MitCad's Tear (`slit`,
  mitcad#4446): the file's tear removes no material; at a concave corner
  its flange ends the rule's relief width short of the corner, the tear
  there 0.01 mm wide reaching 0.01 mm behind the bend's start line, the
  material between it and the corner flat, as `relieve_ends` builds a
  Tear *(verified: the tear variant's stored body, its faces and
  19386.87 mm³; MitCad's slit is its clearance, 0.00001 mm, wide)*. The
  rule's inputs the decoder did not read or MitCad has
  no type for (a round bend relief, cut as a rectangular one; a tear or trim-to-bend corner
  relief, the latter carried by the mitred flange's own corner shape
  instead, mitcad#3820; the corner relief's depth, which the files have no field for and
  MitCad does not use) make the item `inferred`, with a note. A K-factor
  the decoder did not read takes the Sheet Rules default 0.44 and is
  named in that note, so the sheet metal is still built (mitcad#4241).
  A Face's panels take its sketch regions' loops with the gaps between
  their segments that the sketch takes as one vertex (up to 1e-5 mm, the
  sketch's resolution and the gap a profile face heals) closed exactly, a
  line's end moved onto the next segment's (mitcad#4267: an imported
  outline whose two lines end 3e-6 mm apart). The decoded loops
  (`_f3d_profile_loops`) are those of every profile source of the
  sketch, as an extrusion's: a base flange may keep each selected profile
  in a source of its own (mitcad#4267: a plate and the thin bars across its
  cutouts). A profile loop older than the sketch's last edit whose curves
  left in the sketch do not close is closed with lines where its deleted
  curves were, as a shortened curve's gap is (mitcad#3766, mitcad#4267: a
  plate's two side lines deleted when its outline was widened). Such loops
  whose pieces walk end to end are first joined with one another as one
  band (mitcad#4220, exact); only where they do not join is each closed
  on its own. A loop that also names a piece its curve no longer has is
  closed on its own at once (the `.sldprt` rule that leaves loops whose
  records disagree with their cuts open applies to loops with no deleted
  curves). Such a
  selection is not exact but *inferred* (`profiles::mapped_with`'s third
  value, `RegionSet::inferred`): the item using it (an extrusion,
  revolution, sweep, emboss or coil) reports its inputs as inferred, not
  unknown. The pieces of its curves that the deleted curves cut off (a
  record of piece 2 of a curve that has one now) count as the same edit.
  A loop incomplete for any other reason stays unknown.
- **A flange on one edge** (`sheet_flange`): the `.f3d` edge flange's edge
  is found in the replay by its geometry (its names found in the
  history), among the bodies of the item's own component (mitcad#4267:
  another component's wall may have an edge at the same place), and
  `sheet_reference` names the panel boundary it lies on;
  the flange turns towards the side of the face the edge was selected on,
  to the other side when its flip byte is set; position (`inside`,
  `outside`), length datum (`inner`, `outer`, `tangent`), angle, length
  and radius are read (`read`). The `.ipt` flange's edges are read by
  their topological names (mitcad#242, `core/ipt/README.md`, *Topological
  names*): the decoder finds each in the ASM history state the flange
  starts from and gives its ends; the import finds the edge of its replay
  there and `sheet_reference` names its boundary. Its position and length
  datum are told from the stored path (which must start towards one of
  the edges read) and the length's points (`inferred`: the file's own
  fields for them are not found); a width extent of the file (offsets from
  the edge's two ends) becomes the flange's `offsets`, the start offset
  the one at the boundary's axial start.
  An `.f3d` flange on several edges is one `sheet_flange` per edge in its
  item, except a flange whose edges meet end to end in the file's order
  with the miter option (mitcad#3807), or without it and with the rule's
  trim to bend (mitcad#4385, below): that is one `sheet_flange` on all of
  them (`boundaries`, `reference/sheet-metal.md`, *A flange on several edges*), its
  walls mitred on the plane bisecting each corner with a gap of the
  thickness, followed in the same item by a `sheet_corner_relief` of the
  two bends at each corner when the rule's corner relief shape is square
  (the rules' `corner_relief` `rectangular`, its size the rule's
  expression of the thickness): the file's square relief is a square of
  that size centred where the two bends' centre lines cross in the flat
  pattern, the point `C` of the Corner Relief *(verified: the square
  corner's stored body, its relief from 2.173 mm inside the face's tangent
  lines; volume and faces as stored)*. The rule's trim to bend is the
  flange's own `corner_shape` `trim_to_bend` (mitcad#3820): each bend runs
  on to the other's tangent line, the zone where they would cross stays
  open and nothing else is cut *(verified: the trim to bend corner's
  stored body, its volume and faces as stored)*. The rule's round relief
  (mitcad#4385) opens the corner so too and cuts a disc of the rule's size
  about `C`, developed through the face, both bends and both walls: the
  flange's `trim_to_bend` followed by a `sheet_corner_relief` of the two
  bends (the rules' `corner_relief` `round`). The disc reaches past where
  the default miter would end the bends (each bend's end runs on the disc
  from 1.30 mm short of the other's tangent line on the face to 2.17 mm
  short of it at the bend's centre line), so with the miter the replay
  kept material the file has not *(verified: the round corner's stored
  body)*. The rule's tear (mitcad#4385) mitres the walls a thickness apart
  and ends each bend on the straight line, in the flat pattern, from the
  inner corner of the two bends' tangent lines on the face to its wall's
  end: the flange's `corner_shape` `diagonal` with the default Corner Gap
  (the thickness) *(verified: the tear corner's stored body)*. Without
  the miter option and with the rule's trim to bend (mitcad#4385) neither
  wall is mitred: each wall and its bend end square at the other bend's
  tangent line on the face, the corner left open, which is the flange's
  `corner_shape` `trim_walls_to_bend` *(verified: the unmitred corner's
  stored body)*; unmitred corners with another relief shape are not seen
  and stay one flange per edge. Its ends take
  no bend relief (MitCad's flange on several edges has none). Bend position `tangent` (4, the bend tangent to the side face) is
  MitCad's position `side_tangent` and height datum 3 its length mode
  `outer_tangent` (mitcad#242: both measured from the bend's outer extent,
  defined up to the 180-degree hems) *(verified: the hems on two edges and
  the 90-degree flanges of both designs give their states)*. Widths are
  measured from the edge's midpoint: `EdgeWidth` both ways, `EdgeWidth_1`
  towards the file's edge's start point and `EdgeWidth_2` towards its end,
  as the flange's `width` (`middle`), which may be wider than the edge
  *(verified: the partial flanges of both designs, one wider than its
  edge, give their states)*. Bend position Adjacent (3: the bend starts
  at the edge, outside the panel, which keeps all its material) is
  MitCad's position `edge` (mitcad#4378) *(verified: the adjacent
  variant's stored body reaches the bend's outer extent past the edge and
  holds 1.25 cm³ more than the tangent variant's, the panel's strip)*.
  From cadmpeg's format description (mitcad#4378, *not seen in the test
  sets*): a flange on several edges with a width per edge (`EdgeWidth`,
  or an `EdgeWidth_1`/`EdgeWidth_2` pair per edge) takes each edge's own
  owners, in source order; an edge whose wrapper has the signed
  `EdgeOffset_1`/`EdgeOffset_2` (from the file's edge's start and end, a
  negative one narrowing the wall) becomes the flange's `offsets` where
  both narrow, else a `middle` width from the edge's midpoint; offsets
  measured from picked faces, points or planes are a `between` width when
  they are zero and are refused otherwise (MitCad's flange runs between
  the picks themselves). A to-object flange (`ToObjectOffset`) runs its
  wall to the construction plane or point its target group selects (the
  length's `to`), refused with an offset from it.
- **A hem** (`.f3d`, mitcad#1364): its form is the stored form code
  checked against its parameters (mitcad#4378: gap and length make it open
  or flat, angle and radius rolled, gap, length and radius teardrop or
  rope, gap, length and setback double): the code's form where they agree
  *(verified: all six reference hems)*, else the parameters' form, with a
  note, and where they leave two (open or flat) one candidate of each, the
  file's result telling them apart. Its bend position Adjacent is the
  flange's `edge` as an edge flange's, and its Flip byte turns it to the
  other side. An open or flat hem folds its wall back
  over the panel in one bend of 180 degrees, so it is a `sheet_flange` of
  angle 180 degrees on its edge (found and turned as an edge flange's)
  whose `hem` is `open` or `flat` with the hem's gap (mitcad#2112; the
  bend's inside radius half the gap, which the flange held as an
  expression of the gap's parameter before), its length the hem's length
  measured from the bend's outer surface (`outer_tangent`), at position
  `side_tangent` (`read`, with a note) *(verified: the bodies' volumes of the reference models' open
  hem, gap 2 mm, and flat hem, gap 0.02 mm, both on a 2.5 mm sheet: the
  flat hem's gap is its inside diameter too)*. The other forms
  (mitcad#1378) fold over the panel at the same position, their lengths
  from the same plane:
  - a **rolled** hem is one bend of its angle (past 180 degrees) and
    radius with no wall: a `sheet_flange` whose `hem` is `rolled` with
    that angle and radius (mitcad#2112; before it, and still for an angle
    of no more than 180 degrees, a `sheet_flange` of that angle and
    radius, its length 0 from the bend's tangent line, mode `tangent`)
    *(verified: the reference model's rolled hem, 270 degrees, radius 3
    mm)*;
  - a **teardrop** or **rope** hem is a `sheet_flange` whose `hem` is that
    form with the hem's gap, its radius the hem's radius, its length the
    hem's: the teardrop's one bend passes 180 degrees and its wall comes
    back so that the inner corner of its end lies a gap above the panel and
    its outer corner at the length; the rope's bend passes 180 degrees by
    as much as a second bend of the same radius turns back, its wall a gap
    above the panel, parallel to it, ending at the length *(verified: the
    reference models' teardrop and rope hems, radius 2 mm, gap 1 mm,
    length 10 mm: their stored faces and volumes)*;
  - a **double** hem is a `sheet_flange` whose `hem` is `double` with the
    hem's gap and setback, every bend's inside radius half the gap: two
    bends of 90 degrees with a wall of gap + thickness between them, a wall
    over the panel to the 180-degree fold, whose outer surface lies at the
    hem's length, and a wall back under it ending the setback short of the
    first wall's inner surface *(verified: the reference model's double
    hem, gap 2 mm, length 10 mm, setback 1 mm: its stored faces and
    volume)*.
- **A cut** (`.ipt`, mitcad#242): `sheet_cut` of mode `straight` (the
  file's cut with neither of its two sheet options set goes straight along
  the sketch's normal, through a bend too) with the file's extent and
  direction, when it goes into the material at least the thickness
  *(verified: the two cuts reaching a bend give their states, one within
  7e-7 of the volume)*. Where it crosses a bend the model keeps it as an
  overlay of the sheet. A cut with its slot-31 option (across the bends,
  mitcad#280) is a developed `sheet_cut` with every bend opened, the panel
  whose surface holds the sketch staying *(verified: the one such cut)*;
  one with the slot-33 option is not translated.
- **Ordinary items on a sheet** (mitcad#242): an extrusion, hole, mirror,
  library feature or fallback whose result is the sheet's material changed
  through its thickness keeps the sheet valid (the model's sheet-domain
  adapter, `reference/sheet-metal.md`), so the sheet items after it replay natively.
- **Corner rounds and chamfers** (`.ipt`): each edge set's edges read by
  their names (mitcad#242) and found in the replay as an external dump's
  fingerprints are, each a corner of a panel's contour by
  `sheet_reference`, as `sheet_corner_round` / `sheet_corner_chamfer`
  (`read`). An edge not found by its name makes the item fall back with
  the edge and the reason; the history state is not searched for others.
- **Bends** (`.ipt`, mitcad#242, mitcad#280): its two edges read by their
  names and found in the replay. Edges of parallel panels of two sheet
  bodies with the bend record's kinds 3 and 5 are a double bend:
  `sheet_bend` of port mode `double`, two 45-degree bends, the radius its
  parameter, the fixed edge the one the stored axis and direction point
  away from its panel's material, the body the file's bend works on kept
  *(verified: the corpus's four bends, each joining a strip of a joined
  face to a flange's wall)*. Edges of panels of one sheet body that meet at
  no seam would close a loop and are refused; other kinds, and a single
  bend between two bodies (its angle and sides not decoded: none in the
  test files), are not translated.
- **Folds** (`.ipt`, mitcad#280): enumeration 1 with both first booleans
  false is `sheet_fold` at position `edge` on the sketch line lying on the
  decoded line, of the panel whose surface holds it, the material right of
  the line (seen along the sketch's normal) staying and the other side
  turning against the sketch's normal; other options are not decoded
  (`core/ipt/README.md`).
- **A face joined to the sheet** (`.ipt`, mitcad#242): its material lies
  along the decoded direction from its sketch's plane, against it for the
  plate's side 1. Where that slab is a panel's (the sketch on the panel's
  front or back surface), the face is a `sheet_face` joined to the sheet
  body, which adds its regions to the panel it touches (`read`) *(verified:
  the two joined faces the corpora reach with a valid sheet; #211 took
  them for double bends because it did not read the side)*. A face whose
  bend part lists nothing and whose material lies in no panel's plane
  touches no material of the sheet: its regions are new sheet bodies with
  the sheet's rules (mitcad#280) *(verified: the corpus's joined face of
  two strips, which double bends join to the sheet after it)*. A face bent
  onto the sheet (its bend part's items not decoded) falls back with that
  reason. No pairs of edges are offered as candidates.
- **Holes** through a sheet: MitCad's simple hole through a planar panel
  cuts the sheet's material domain (`reference/holes-machine-elements.md`, *hole*), so the body
  stays a sheet for the items after it.
- **An Unfold and its Refold** (`.f3d`, mitcad#2117): the Unfold's
  stationary face and its bends' faces are read by their names, found in
  the history state before it (as an edge flange's edge), found in the
  replay by their geometry and named by `sheet_reference`: the stationary
  face must lie on a panel and each bend face on a bend, each bend taken
  once (the file names both cylinders of a bend). It is a `sheet_unfold`
  of those bends about that panel (`read`). The file's Refold names its
  body only (a group item pairs it with its Unfold): it is a
  `sheet_refold` of the last `sheet_unfold` of its body, closing every
  bend that Unfold still holds open (`read`). Both are checked against
  their history states as any other item.
- A sheet item on a body whose sheet is no longer valid (an earlier item
  fell back and its base feature replaced the body, or an ordinary
  feature changed it) is not translated: it falls back, its note naming
  the item that first took the sheet meaning away (`its sheet body … is no
  longer a valid sheet: <item> took its sheet meaning away`; the sheet
  state keeps that first item, `reference/sheet-metal.md`, *sheet_state*). It is never
  replayed as an ordinary cut, rounding or chamfer instead. An `.f3d`
  edge flange or hem, which names no body, is checked before its edges
  are looked for (mitcad#2117): its body is the only valid sheet body,
  or, where none is valid any more, the only sheet body there is; an
  edge found on a body whose sheet is gone gives the same note.
- A file's straight edge over collinear sketch lines (mitcad#2117): the
  file's base flange has one edge where its profile has two lines in a
  line, MitCad's face a wall per line, so no one edge of the replay is the
  file's. The edge is then found as the replay's edges end to end (the
  lookup of edges the replay splits, as a thread's), and the flange is a
  `sheet_flange` on the first with `run` (`reference/sheet-metal.md`, *A flange along a
  straight run*): one bend and one wall along the whole run *(seen: the
  reported design's first edge flange, its 250 mm edge two walls of
  125 mm in the replay)*.
- An `.f3d` edge flange's ends where the panel goes on along the bend line
  (a concave corner) carry the rule's bend relief inside the flange's span:
  each such `sheet_flange` has `relieve_ends` (`reference/sheet-metal.md`, *A flange
  along a straight run*) *(verified: the reported design's first edge
  flange, whose four such ends each lose a relief of the rule's width,
  through the setback and the relief's depth past it: 827.4 mm³ in all)*.
  Hems do not take it. The relief's side on the line of the corner's
  other side is one side face with it, as the file's body has
  (mitcad#3877; `cli.f3d_sheet_relief_size` and
  `cli.f3d_sheet_relief_straight` check the edge flanges at an L-shaped
  notch's inner corner for the stored 18 faces).
- An `.f3d` flange's edge that is not found in the replay names the first
  deviation in its note: where the decoder found the edge in the file's
  history, its middle and length there, and the replay's nearest edge to
  that middle with its distance and length (mitcad#2117).
- A flange on an edge of material an ordinary Join added to a panel in its
  plane (the model's sheet-domain adapter keeps the sheet valid, but the
  Join's own face names): `sheet_reference` names the edge by where it
  runs, the boundary along it and the surface (front or back) it lies on,
  which turns the flange as a sheet face's name would (mitcad#2117,
  `reference/sheet-metal.md`, *sheet_reference*). An Unfold's stationary face named
  after such a Join is the panel whose surface holds its point.

The stream's records ([*From the descriptions to the decoder*](f3d-undecoded.md#from-the-descriptions-to-the-decoder), cadmpeg's
*BaseFlange*, *EdgeFlange* and *Hem* layouts; `core/f3d-design/src/build/sheet.rs`):

| Record | Fields read |
|---|---|
| Base flange (`7AFA0A65…`, `Face<n>`) | its profile's sketch and loops; its thickness (f64 at offset 123, the rule's) *(verified: both designs)* |
| Edge flange (`7AFA0A65…`, `EdgeFlange<n>`) | found by the marked angle and height owners `p` (the holders of `FlangeAngle` and `FlangeHeight`): before them `u32` bend position (1 outside, 2 inside, 3 adjacent, 4 tangent to the side face), `u32` edge count, a wrapper reference per edge, the settings reference, `u32` height datum (1 inner, 2 outer, 3 tangent to the bend's outer surface *(verified, mitcad#242)*); after them a `u32`, at `p + 26` a flip byte (0, 1) *(verified: two flanges of each design, one flipped, give their states)*, at `p + 37` the inside bend radius (f64, cm), or, in another layout, at `p + 28` right after the flip byte and a zero byte (mitcad#4267) *(seen: the four flanges of GitHub #1473's case, `p + 37` there holding a reference)*; before the bend position (64 bytes with one edge, 80 with two) a byte, the miter option (1 on, 0 off), then the list header `u32 1`, `u32 1`, `u32` edge count, `u32 3` (mitcad#3807) *(seen: 1 in every flange of the test sets but the variant made without the option)*; width owners `EdgeWidth`, `EdgeWidth_1`/`_2` (distances from the edge's midpoint, mitcad#242) |
| Hem (`7AFA0A65…`, `Hem<n>`, mitcad#1364) | its parameters by their roles (`HemGap`, `HemLength`, `HemRadius`, `HemAngle`, `HemSetback`), their holders the marked owners of the fixed section at base `b`: `u32` bend position (4, tangent to the side face *(seen: every hem)*), `u32` edge count 1, the edge wrapper and settings references, the owners from `b + 41`; at `b + 66` (two owners) or `b + 76` (three) a `u32` form (1 open, 2 rolled, 3 double, 4 teardrop, 5 rope, 6 flat *(ours: one hem of each form in the reference models)*), then a byte and the rule's inside bend radius (f64, cm); its edge as an edge flange's |
| Unfold (`EC187027…`, `Unfold<n>`, mitcad#2117) | its input slots (`2CA5A1CD…`, each `u32 n`, n references, then the slot key `2DF7DA30…`, `u32 0` and `u32` role) in the order the record names them: the bends' faces (role 16, face inputs `5662F619…`, both cylinders of each bend), the stationary face (role 16, one face input), the body (role 4, a body input `9716F783…`); then a reference to the sheet-metal rule's holder (`E75C86D6…`) *(seen: one Unfold, its 24 faces the 12 bends of three edge flanges)* |
| Refold (`483D584F…`, `Refold<n>`, mitcad#2117) | one input slot, the body (role 8), and the rule's holder; no bend and no reference to the Unfold: the group item `99F375B3…` (`UnfoldRefoldGroupMode`, no ASM state) names both *(seen: the Unfold's pair)* |
| Sheet-metal rule (`B42ED662…`) | expressions with their values in order (bend radius, relief width, relief depth, two more), five GUID texts, `u32 0` and the corner relief shape (`u32`: 0 round, 1 square, 2 tear, 3 trim to bend, mitcad#3807 *(verified: the four corner variants of the reference models; 3 in every other rule)*), the corner relief size, the K-factor (in the version 302 layout, an f64 four bytes after the corner relief size's value with the material's name right after it), the material, the thickness text and a reference to the thickness parameter *(seen: one rule; the order of the relief fields is taken from their default expressions)*. A rule of record version 330 has no GUID texts there: after the relief width's value a `u32` (6) and the corner relief shape, and the K-factor right after the corner relief size's value, the material's name after it (mitcad#4241, mitcad#4267) *(seen: the five rules of GitHub #1473's case, K-factor 0.44)*. A later writer keeps the K-factor in an unfold rule the rule refers to (`B4439D38…`, named like `Linear (k=0.44)`): the f64 right after its root part, else the `k=` of its name; the rule itself then has the material's name where the K-factor was (mitcad#2117) *(verified: the reported design's Unfold, its developed bends as long as the file's)* |

Edge recipes of some flanges have names with a nonzero word after their
operations (`0x04000102`, `0x04000022`, `0x04000042`): the recipe reader
reads it over, as the blobs' own names have a word there
(`core/f3d-decode/src/recipe.rs`; the design corpus comparison is
unchanged).

A flange whose trim reaches an earlier bend's seam (flanges on adjacent
edges, a flange on the side edge of a wall) trims that bend too, developed
(`reference/sheet-metal.md`, *Folded sheet features*) *(verified: the `.f3d` designs'
two-edge flange on the walls' side edges and the `.ipt` multi-edge
flanges below give their states)*. An `.ipt` flange on several edges is
one `sheet_flange` per edge read by its name, in the file's order, with
the inputs its path gives (the edges on the surface the path's edge is
on); every edge must be read, or the flange is not translated
(mitcad#242; the candidate search among the panel's boundaries #211 used
until then is gone). A rounding or chamfer of the file whose every edge is a
corner of a valid sheet's panel is tried first as sheet corners (the same
geometry, the body stays a sheet).

Not translated yet, with the reason in each item's note:
- faces bent onto the sheet (their bend part's items not decoded);
- `.ipt` flanges on several edges with corner settings of their own (the
  corners their walls make, `core/ipt/README.md`, *Corner settings*);
- `.ipt` bends closing a loop of material, bends of other kinds, folds
  with other options or across holes (MitCad's fold needs one
  uninterrupted line), cuts with the slot-33 option;
- `.f3d` widths other than those above (an `EdgeOffset_1`), the `adjacent`
  position, bends and folds.

## Flat patterns kept beside the design (mitcad#4318)

A file may keep the flat pattern of each sheet-metal component in an asset
folder of its own beside the design's (`FlatPatternAssetSubType`, the
next ones `FlatPatternAssetSubType_2`, `_3`, ...; the asset's manifest
gives that type): the developed blank as a body, with a design segment and
a body history of its own. No body record of the design names these
bodies and no timeline item makes them. Until mitcad#4318 the stored
geometry read every asset's body blobs (`StoredFile::new`,
`core/ffi-imports/src/f3d_import.rs`), so the flat patterns' bodies were among
the history's states and the stored design's final bodies; the replay
makes nothing for them, and the last fallback brought them in as stored
bodies at the end, so a design whose every item replayed counted as
`replaced` (GitHub #1473's metal case: four flat patterns, bodies 17 to
20 of 20).

They are now kept out of the bodies the replay must give: the blobs of a
flat pattern's asset (`BodyBlob::in_flat_pattern`,
`core/f3d-file/src/container.rs`) are not read, and the report counts
the flat patterns (`history.flat_patterns`). The decision, rather than
MitCad's unfold standing for them and compared with them: a flat pattern
is no body of the design but a view derived from a sheet-metal body, and
MitCad has the same as a Flat Pattern item derived from the body's sheet
state when it is asked for, which occurrences, body lists and physical
properties never see (`core/model/src/document/flat_patterns.rs`). A
stored flat pattern among the design's bodies would be a body that no
MitCad design has; and comparing MitCad's unfold with it needs the link
from the asset to its sheet-metal body and the fixed face and side the
file unfolds from, which the decoder does not read yet (the assets'
design segments are not decoded: `find_design_streams` takes the design's
asset only). The design corpus has no other file with such assets, so the
corpus results do not change. Tests: `core.f3d-file`
(`tells_the_flat_patterns_blobs_from_the_designs`), `core.import`
(`the_flat_patterns_are_counted_and_kept_out_of_the_bodies`),
`cli.f3d_reported_metal_flanges`.

