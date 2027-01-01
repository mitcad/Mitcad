# Sheet metal

The model API reference of sheet-metal bodies and features, bends, reliefs and the flat pattern. [README.md](README.md) lists every topic file.

## Sheet-metal bodies

A sheet-metal body is a solid with a sheet domain of its own: a rules
feature ([`sheet_rules`](#sheet_rules)) gives the fabrication values, a base
Face ([`sheet_face`](#sheet_face)) makes the first panels from sketch
regions, and the sheet features that follow (flanges, bends, folds, cuts,
corners, Unfold and Refold, the Flat Pattern) change both the solid and the
domain. The domain holds the panels (planar charts, `{feature, slot}`
identities), the bends, the seams between them (ports) and the lineage of
every boundary curve. Shape and sheet domains are one evaluated result,
cache restoration included. Rules, Face and the folded operations are native
model features. Production Unfold/Refold, Flat Pattern, Sheet Cut and DXF
follow [the sheet-metal contract](../../../../docs/sheet-metal.md).

Sheet faces are named by their domains: `sheet_front(<slot>)` and
`sheet_back(<slot>)` for a panel (`F3:sheet_front(0)`), `sheet_bend_front` and
`sheet_bend_back` for a bend, and `sheet_side<slot>(<curve>)`
(`sheet_bend_side<slot>(<curve>)` on a bend) for the wall along a boundary
curve, whose key is `<S>:sheet_curve(<segment>)` for a sketch curve or
`<G>:sheet_curve(<slot>)` for a generated one; the source curves' aliases stay
on the walls. A picked face or edge is turned into the reference a sheet
feature stores by [`sheet_reference`](#sheet_reference).

A body's sheet `status` ([`sheet_state`](#sheet_state)) is `valid`, `invalid`
after an operation without a sheet adapter, or `blocked` when a failed
operation kept geometry but stops it being used as valid material. A sheet
feature on an invalid sheet (Unfold, a flange) fails naming the feature that
took the sheet meaning away and its reason in words, without internal ids,
and points to Sheet Cut; on a blocked sheet it names the failed feature. A
failed operation blocks only its intended sheet targets, whatever its type (a
Dogbone, a Finger Joint or a Move Face as a Fillet or a Hole), not the bodies
a Thicken thickens or the tools of a Combine's cut across components;
suppression, rollback and Undo remove that failure when it does not apply any
more. An automatic
participant set is a dependency even when empty. Assembly-scoped cuts track
target BodyUid ownership and exclusions. A design without sheet features
keeps ordinary solids. The sheet feature types are MCP model commands
(`add_feature`); the sheet queries are MCP read-only queries (each entry says
so).

#### The folded sheet features

The folded sheet features (Flange, Bend, Fold, Corner Round, Corner Chamfer
and the others that follow a base Face) use `add_feature` and `edit_feature`,
ordinary parameters, preview, Undo and persistence. They consume a valid
native sheet; an invalid or blocked upstream sheet is an error. Body
references edit their component definition, including all occurrences of
that definition. Geometry, semantic domains, ownership and body consumption
publish atomically. A failed or disconnected folded result publishes no
partial pieces and blocks only the intended input sheets.

#### Boundary references

A boundary is `{panel:{feature,slot},curve:SheetCurveId}`. Sketch curves use
`{type:"sketch",sketch:"F2",segment:"c2[c1,c3]"}`; generated curves use
`{type:"generated",feature:"F4",slot:13}`. Optional `piece` and directed
`range:{first,last}` disambiguate a split reference; an optional `at:[u,v]`
(a point of the panel's chart on the piece) chooses among fragments that
share both (a flange's pieces of one edge beside a partial flange:
[`sheet_flange`](#sheet_flange)). A missing or ambiguous reference fails
instead of choosing the first or nearest boundary. The graph records
full-side coplanar adjacency even when the kernel merges physical caps. A
picked wall or edge gives its boundary through
[`sheet_reference`](#sheet_reference).

#### Bend reliefs

A bend that ends inside material gets a bend relief at that end, outside the
bend's axial interval, opening through the moving side to its free boundary.
A feature's explicit `relief` overrides the complete `bend_relief` rule of its
sheet rules ([`sheet_rules`](#sheet_rules)). `width` is the actual positive
clearance; `depth` is the penetration behind the stationary tangent line.

| `type` | Shown as | Shape |
|---|---|---|
| `rectangular` | Rectangular | a flat termination; width and depth above 0 |
| `round` | Round | a semicircular end; its depth includes that tip, so depth must also exceed half the width |
| `slit` | Tear | a slit through the bend zone at the bend's end, which separates the bend's end from the material beside it and removes no material; `width` and `depth` are kept but not used (0 is taken; the rules' check allows 0 for it) |

A flange spanning the whole edge needs no endpoint relief; a `sheet_bend`
joins full-span seams or tangent ports, so no end of its bend lies inside
material and its `relief` cuts nothing (it takes `slit` as the others do).
Face's Bend Edges (`bend_edges`) cuts the rules' bend relief beside a bend
that ends inside the sheet's edge, a Tear too ([`sheet_face`](#sheet_face)).

**Tear.**

- *The clearance.* Material that touched the bend's end over a face would
  give no sound solid, so the slit is `TEAR_CLEARANCE` = 0.00001 mm wide
  (`features/sheet.rs`): the smallest gap a sound body holds, the same as a
  half open corner's seam (the flange's closing corners). It runs from
  0.00001 mm behind the bend's start line (the stationary tangent) out past
  the material, as a Rectangular relief of that width and depth would
  (`folded::bends::relief_tool`). The material it takes is 0.00001 mm times
  (0.00001 mm plus the distance from the bend's start line to the material's
  edge) times the thickness at each end: for a flange at Inside with an outer
  setback of 5 mm on a 2 mm sheet, 0.0001000002 mm³. At position `edge` that
  is the clearance's square behind the edge, which ends the bend's port where
  the bend ends.
- *Its curves* are the feature's generated relief curves (20 to 23 at the
  start, 30 to 33 at the end, as the other shapes'), kept through Unfold,
  Refold and later cuts.
- *In the Flat Pattern* each slit is one cut line in `tears`
  ([`flat_pattern`](#flat_pattern)).
- The free stretch of an edge beside a bend whose relief is a Tear ends the
  Tear's clearance short of that bend. A relief cut beside another bend's end
  there keeps the neighbour's bend whole: a Flange with `relieve_ends` sets its
  end in ([`sheet_flange`](#sheet_flange)), a Fold and Face's Bend Edges refuse
  a relief that would reach the neighbour's seam ([`sheet_fold`](#sheet_fold),
  [`sheet_face`](#sheet_face)).

**Refusals in words.** A `rectangular` or `round` bend relief (or a saved
`tear` slot) whose width or depth is not above 0 is refused, by the feature
where an end lies inside material and by the rules' check: `A Rectangular bend
relief needs a width and a depth above 0. Give it a size, or choose Tear for a
relief that removes no material.` (Round likewise). `add_feature`, and an
`edit_feature` whose stored definition had no such relief, refuse `tear` as a
bend relief: `The saved designs' Tear slot is no longer available for new bend
reliefs. Choose Rectangular, Round or Tear (the type slit), which removes no
material.`

**A saved bend relief of type `tear`** (the rectangular slot of designs saved
with it) keeps its rectangular slot, width, depth and curve references, with
the warning `This saved Tear bend relief cuts a rectangular slot. Choose
Rectangular, Round or Tear to replace it.`; it can be edited in place or
changed to another shape.

Code: `ReliefKind::Slit`, `TEAR_CLEARANCE`, `Relief::cut_width`, `cut_depth`,
`size_refusal` (`core/model/src/features/sheet.rs`), `Document::resolve`
(`core/model/src/document.rs`, the refusal of a `tear`), `relief_tool`,
`beside_ends`, `fold_panel`, `flange_built` (`folded/bends.rs`),
`folded/join.rs`, `folded/relief.rs`. Tests: the model test
`tear_bend_reliefs_are_authored_and_sizeless_slots_refused_in_words`
(`core/model-tests/sheet`), `cli.sheet_tear_relief_fold`,
`cli.sheet_tear_relief_flange`, `cli.sheet_tear_relief_bend_edges` (a Fold, a
Flange and Face's Bend Edges ending inside material with Tear: analytic
volumes and Flat Pattern areas, two tears each, Unfold and Refold, Rectangular
and Round of 0 refused).

#### Ordinary features on a sheet body

Ordinary Booleans, scales and face operations invalidate the sheet meaning
of the bodies they change and keep the solid. An ordinary feature (or a base
feature) that replaces a valid sheet's body goes through the sheet-domain
adapter first:

- **Material changed through the thickness of planar charts** (a cut, a
  hole, a mirror or pattern of them, a rounded or bevelled contour corner):
  each planar chart's outline is read from the result's faces on its front
  surface, the material it lost is removed from the domains as `sheet_cut`
  removes regions (the curves it makes are generated curves of the feature,
  `F<feature>/g<k>`), and the rebuilt sheet must have the result's volume,
  area and centre of mass; the body then stays a valid sheet.
- **Material added in a panel's plane**, through the thickness with walls
  normal to it and touching the panel's material (an Extrude Join of a sketch
  on the sheet's face by its thickness into it), is united with that panel,
  and its edges on the Extrude's profile curves keep those sketch curves'
  identities ([Extrude Joins on a sheet](#extrude-joins-on-a-sheet); Extend:
  [`sheet_extend`](#sheet_extend)).
- **Material removed across folded bends** (an extrusion cut through both
  flanges at a bend, a hole reaching a bend) is applied as `sheet_cut`
  applies its profiles: every chart's footprint is read from the result's
  faces on its front surface (a panel's plane, a bend's cylinder, whose
  faces' own parameter curves map exactly into the bend's developed
  coordinates), the material each chart lost is mapped into the developed
  plane of a panel with the touched bends opened, removed from every chart in
  that plane in one trim whose seams are the registered ports, and the bends
  are folded again. The sheet stays valid: Unfold, Refold and the Flat
  Pattern work, and the flat pattern shows the cut's developed outline. In a
  bend the cut runs through the thickness normal to the material, not along
  the feature's walls: where the rebuilt sheet differs from the feature's
  result (only inside the bends it crosses, and only where the feature cut
  through the material there), the body becomes the rebuilt sheet and the
  feature warns `Extrude2 cuts across a bend: cut normal to the sheet there,
  as Sheet Cut does`.
- **An ordinary Fillet of constant radii, or Chamfer of equal distances**,
  whose edges are all thickness edges at panel corners of a valid sheet, one
  at least beside a bend (a wall's side meeting its bend), rounds or bevels
  them as `sheet_corner_round` and [`sheet_corner_chamfer`](#sheet_corner_chamfer)
  do in the developed outline, so the body stays a sheet whose Flat Pattern
  has them. The feature warns `Fillet1 rounds a corner beside a bend: rounded
  through the thickness in the sheet's flat outline, as Corner Round does`
  (`bevels … as Corner Chamfer does`), and a corner it cannot trim there fails
  with the reason in words. Corners away from every bend go the same way
  without the warning ([Fillet and Chamfer on sheet corners away from
  bends](dress-ups.md#sheet-corners-away-from-bends)).
  Which corners Corner Round and Corner Chamfer take (a round also between
  a straight side and an arc): [sheet_corner_chamfer](#sheet_corner_chamfer).
- **An ordinary fillet or chamfer the domains cannot hold** (a countersink at
  a hole's edge, a rounded surface edge) is kept as a `change` overlay of the
  sheet (`sheet_state.overlays`: `{"feature", "type": "change", "placement",
  "removed"}`): every later sheet feature rebuilds the solid from the domains
  and makes the material it changed again (its body before it against its
  result, moved with the body), and the developed form (Unfold, Refold, Fold,
  Bend, Flat Pattern) is refused, as for straight cuts.
- **Anything else** (material added outside a panel's plane or thickness or
  touching no panel, material added across a bend, a cut in a bend that does
  not go through the material, a bend changed, walls in a panel not normal to
  it, faces on the surfaces broken by a dressup) invalidates the sheet with
  that reason: `ordinary modelling replaced this body and the sheet-domain
  adapter could not re-derive its material: …`. The first operation that took
  the sheet meaning away stays named in `invalidated`.

#### Extrude Joins on a sheet

The sheet-domain adapter keeps a body a sheet when an Extrude's added material
is sheet material: in the plane of a flat panel, through the sheet's thickness
with sides square to it, and touching that panel's material. For example a
sketch on the sheet's top face with a profile sharing part of an edge,
extruded by the thickness into the sheet (Flip), or drawn on the sheet's other
surface and extruded the default way into it. The added material's edges that
lie on the Extrude's profile curves keep those sketch curves' identities, as a
joined Face's do: a Flange on the far edge of the added material names
`{"type": "sketch", "sketch": "<the Extrude's sketch>", "segment":
"c3[c2,c4]"}`, which a recompute or an edit of the sketch keeps. Material a
Join adds in a wall's plane beside another wall: [Joins in a wall's plane
beside another wall](solid-features.md#joins-in-a-walls-plane-beside-another-wall).

**What a Join gives up to stay sheet metal.** An Extrude Join whose material
lies in a flat face's plane, through the thickness, with square sides, gives
up what a sheet cannot hold there before it is united with the face, and the
body stays sheet metal:

- *The reliefs it fills are cut again.* The rules' corner relief at a corner
  of a face of that plane where a Flange's corner cuts it (the rules relieve
  flange corners, neither bend's feature has a relief of its own, no Corner
  Relief feature names the two bends), and the bend relief at both ends of
  each bend leaving such a face (the bend's feature's own relief, else the
  rules'), are cut from the Join's material where it covers them: a relief it
  filled, or material it runs on past a bend's end beside it. The sheet before
  the Join keeps all its material. A Join that only filled a relief adds
  nothing.
- *A wall it runs into rips it by the corner gap.* Where all of its material
  lies on one side of another wall's thickness, with no bend between that wall
  and the face, and touches that wall's surface over its material, the
  material is cut back square to its own face so that its front and back stay
  the corner gap short of that surface. The gap is the sheet's thickness,
  Corner Seam's default. The place is recorded as a corner gap of the sheet
  (`gaps` of [`sheet_state`](#sheet_state)), as Convert to Sheet Metal's rips
  and Corner Seam record theirs, so the Flat Pattern develops the face with
  the gap and a later flange on several edges treats the place as a corner.
- *The body is the re-derived sheet*: the Join's result less the cut material
  (what the body had there before the Join stays). The Extrude's remark says
  so: `The added material runs into another wall of the sheet with no bend
  between them: it is ripped from that wall by the sheet's corner gap, the
  sheet's thickness, so the body stays sheet metal.` and `The added material
  fills a relief beside a bend: the relief is cut again, so the body stays
  sheet metal.`
- Material that runs into a wall's thickness or across a bend at an angle
  makes the body an ordinary solid (the table below), the sheet's reason
  `the added material runs into … at an angle; to join two walls at a corner,
  use Corner Seam`; a taper keeps its own words; a wall run on past its end
  beside another wall's end, clear of it, stays sheet without giving anything
  up. Only an Extrude Join gives material up; a pattern's copy joined to a
  sheet and Sheet Cut's straight first choice, which re-derive a sheet without
  changing the body, refuse a sheet that would need it.

**A Join the adapter cannot take** makes the body an ordinary solid; the
Extrude then has a remark (an `info` notice, listed in its `remarks`;
[Notices](core.md#notices)) that the command panel shows while its preview is
open, so the user can change it before accepting it:

| The added material | Remark (after `This body stops being sheet metal: `) |
|---|---|
| outside the sheet's thickness (extruded away from the sheet) | `the added material lies outside the sheet's thickness. Extrude it the other way, into the sheet, or add it with Face or Extend.` |
| between its surfaces but thinner | `the added material does not go through the sheet's whole thickness. Extrude it by the sheet's thickness, or add it with Face or Extend.` |
| thicker than the sheet | `the added material is thicker than the sheet. Extrude it by the sheet's thickness, or add it with Face or Extend.` |
| running into another wall's thickness or across a bend at an angle | `the added material runs into Flange2 at an angle. To join two walls at a corner, use Corner Seam with Extend Corner, or add the material with Face or Extend.` (`the sheet's other material` where no feature names the face it runs into) |
| tapered | `the added material's sides are not square to the sheet. …` |
| in no flat face's plane | `the added material does not lie in the plane of a flat face of the sheet. …` |
| in a panel's plane, touching no panel | `the added material touches no flat face of the sheet in its plane. …` |
| anything else | `the extrusion's result cannot be read as the sheet's material. …` |

The added material is measured as the Extrude's result less the body before
it (`Kernel::boolean` Cut), its faces parallel to each flat panel against that
panel's front and back surfaces (`sheet/rederive_words.rs`). The sheet's
invalid state keeps the added material's reason (the Flat Pattern's `this body
is no longer sheet metal: Extrude3 changed it … (the added material lies
outside the sheet's thickness)`), except where the adapter's own reason is
more precise (material added across a bend).

Code: `core/model/src/sheet/rederive.rs` (`derive_walls`: the cut, the gaps
recorded, the result compared and the remarks; `said_why`,
`sketch_identities`, `merge_coplanar_panels`),
`core/model/src/sheet/rederive_gaps.rs` (`give_up`, `rip_from`, `expected`),
`core/model/src/sheet/rederive_words.rs`,
`core/model/src/sheet/folded/relief.rs` (`corner_relief_tools`,
`bend_relief_tools`, `relief_region`). Tests: `rederive_gaps.rs` unit tests;
CLI `sheet_extrude_join` (the case flanged on its sketch curve, a Join drawn on
the sheet's surface, one extruded out of the sheet with its remark),
`sheet_extrude_join_gap` (two flanges at a corner; one wall run on past its end
beside the other; the other wall run on into it, ripped by the gap of 2, the
gap recorded and the rest kept; the corner relief filled and cut again; the
Flat Pattern), `sheet_extrude_join_bend_relief` (a Flange set in from both ends
of its edge, the rules' bend relief beside each end of its bend; a Join over
one relief adds nothing: the volume, the Flat Pattern's area and a valid
sheet, with the remark), `sheet_extrude_join_wall` and its reported test.

#### Patterns, mirrors and copies of sheet bodies

A mirror or pattern of a face that made sheet bodies of its own (a
`sheet_face` without `body`, alone in its objects) copies each of those bodies
as a sheet body of the pattern (`F<pattern>.b<k>`), its panels moved by the
element's transform (a mirror turns the material's side with the planes) and
renamed as the pattern's, slots offset by 100000 per copy, rebuilt from the
moved panels.

A pattern or mirror of features may repeat sheet features (a joined
`sheet_face`, `sheet_flange`, `sheet_cut`, corner rounds, chamfers and
reliefs) together with ordinary ones on one valid sheet body. The copies are
made one after another in timeline order and keep the body a sheet: a flange
is built again on the copy of its boundary (the panel boundary of the current
sheet that the element's transform carries the original's boundary onto), its
bend turning to the side the transform carries the original's side to, its
offsets and width turned with the boundary; every other feature repeats the
material it changed (what it added joined, what it removed cut, both moved by
the transform), after which the sheet's domains are re-derived as above. A
straight `sheet_cut` is cut again from the copy of its sketch's plane along the
copy of its direction (re-derived, or an overlay where it crosses a bend), and
the copy of a feature the sheet keeps as a `change` overlay (an ordinary fillet
or chamfer, also on its own in the pattern) is kept as one too, the original's
change moved by the transform. Each copy's domains and curves carry the
pattern's identity, numbered per copy (slots offset by 100000 for each).
Copies of features on several bodies, or on a body that is not a valid sheet,
are made as for ordinary features (the material they changed, without
re-deriving the sheet). Patterns and mirrors of whole sheet bodies:
[Mirrors and patterns of sheet metal bodies](solid-features.md#mirrors-and-patterns-of-sheet-metal-bodies).

A rigid Move or Align transforms the domains, and Component from Bodies
changes their owner atomically. Occurrence placements do not change
component-local domains.

Every piece of a sheet body that an ordinary cut (`extrude`, `revolve`,
`combine` or `hole`) or a `split_body` leaves is a sheet of its own: the
domains are re-derived for each piece from the body before the feature, the
material outside the piece being what it lost, so the pieces keep the panels'
and bends' identities, as the pieces of a `sheet_cut` do. A
piece whose sheet cannot be re-derived is `invalid` with that reason, and the
feature warns (`a piece of the split body is no longer sheet metal: …; later
sheet metal features do not take that piece, so to keep every piece sheet
metal, use Sheet Cut instead`; once where the body itself lost its sheet for
the same reason and the feature's warning says so). Other copies and pieces
that a feature makes from a sheet without an adapter (Move's copies, the
pieces a pattern's cuts leave) report invalid sheet semantics, with the
warning `a body it makes from sheet metal is no longer sheet metal: …`. A
piece or copy of a body that was no sheet, and a solid that a Join leaves on
its own, is no sheet; one of a sheet an earlier feature took away keeps that
feature's reason.

Paste New copies the sheet rules and their parameter-expression dependency
closure, including rules outside the component subtree. The copied rules are
independent by default and precede their consumers. Feature, sketch, body and
panel provenance references are remapped. Save and reopen recompute the
definitions or restore matching geometry and sheet deltas together.

#### The sheet-metal command UI

The Sheet Metal commands, the browser's Sheet Metal folder and the Flat
Pattern export use [`sheet_reference`](#sheet_reference),
[`sheet_seam`](#sheet_seam), [`sheet_corner_edges`](#sheet_corner_edges) and
[`sheet_bodies`](#sheet_bodies), and a Face may bring rules of its own
([`sheet_face`](#sheet_face)). The application's side:
[app/COMMANDS.md](../../../../app/COMMANDS-2.md#sheet-metal).

## Feature definitions

### sheet_rules

Sheet Rules: the fabrication values of sheet-metal bodies. A
[`sheet_face`](#sheet_face) (and every sheet feature after it) refers to an
earlier rules feature; rules features may be shared across components, and
editing shared rules changes all of their consumers. Rules use ordinary
numeric or named parameter inputs; `allowance.k` is dimensionless, all other
rule values below are lengths.

```json
{"cmd": "add_feature","def":{"type":"sheet_rules","thickness":1,
 "bend_radius":2,"allowance":{"type":"k_factor","k":0.4},
 "reference_side":"front","bend_relief":{"type":"round","width":1,"depth":3},
 "corner_relief":{"type":"rectangular","width":1,"depth":3}}}
```

| Field | Meaning |
|---|---|
| `thickness` | The sheet's thickness. |
| `bend_radius` | The inside radius of bends that do not give their own. |
| `allowance` | How bends develop: one of the [allowance methods](#allowance-methods), `k_factor` (`{"type": "k_factor", "k": …}`: the neutral surface `k` of the thickness from the inside), `bend_allowance`, `bend_deduction`, `crease_table`, `kerf_bend`, `bend_table` or `equation` ([Rules: bend table and unfold equation](#rules-bend-table-and-unfold-equation)). |
| `reference_side` | `front` or `back`: with `front` a Face's material runs from sketch offset 0 to `+thickness`, with `back` from `-thickness` to 0 along the sketch normal (a Face's `thickness_side` may change it per Face). |
| `bend_relief` | `{"type", "width", "depth"}` with `rectangular`, `round` or `slit` (Tear: no material removed, its width and depth may be 0); used where a flange, bend or fold ends inside the sheet ([Bend reliefs](#bend-reliefs)). |
| `corner_relief` | `{"type", "width", "depth"}` with `rectangular`, `round` or `tear` (not `slit`); supplies the Corner Relief feature when that has no override, and the relief a Flange cuts by itself where its bend meets another bend at a corner. Corner relief uses `width` for the rectangular and round shapes; `depth` is kept in the definition (it must still be a length above the tolerance). |
| `flange_corner_relief` | Optional `true` or `false`: whether a Flange whose bend meets another bend at a corner cuts `corner_relief` there ([`sheet_corner_relief`](#sheet_corner_relief)). |
| `process` | Optional: `metal`, `board` or `laser_sheet`; left out, the component's material decides ([Sheet process profiles](#sheet-process-profiles)). |
| `kerf` | Optional: the cutting beam's width, mm, at least 0, default 0 ([Sheet process profiles](#sheet-process-profiles)). |
| `flute` | Optional: the board's flute, for a crease table. |
| `standard_box` | Optional: the options of the standard box the rules were made for ([`add_standard_box`](#add_standard_box)). |
| `manufacturing` | Optional: what the shop can cut and bend, for the Manufacturing Check ([Limits for the Manufacturing Check](#limits-for-the-manufacturing-check)). |

Values: lengths must be finite and exceed the modelling tolerance, `1e-7 mm`;
K must be finite in `[0,1]`; `kerf` and a `slit` bend relief's width and depth
may be 0. The rule slots are `thickness`, `bend_radius`, `allowance.k`,
`allowance.allowance`, `allowance.deduction`,
`allowance.rows[i].thickness|allowance|deduction`,
`allowance.slit_length|gap|pitch|slit_width`, `kerf` and the reliefs'
`width` and `depth` (K unitless, the rest lengths). A wrong value fails with
`invalid sheet rule <slot>: <value>`; a Rectangular or Round bend relief
without a size fails in words ([Bend reliefs](#bend-reliefs)), and a `slit` as
the corner relief with `A corner relief is Rectangular, Round or Tear: the
slit of a bend relief's Tear does not relieve a corner.` A `tear` bend relief
is the rectangular slot of designs saved with it; commands refuse it for a
relief they set ([Bend reliefs](#bend-reliefs)).

`flange_corner_relief`: `add_feature` and `edit_feature` of `sheet_rules` set
it to true unless the definition gives `false`. Rules saved without it keep
their flange corners without that relief until the rules are edited. A Flange
cuts the rules' corner relief at its corners with other bends only while it is
true, and only when the rules' process is metal (or left out); the relief
follows rule edits on recompute ([`sheet_corner_relief`](#sheet_corner_relief)).
Imported designs set it to false and keep the file's corners. The walls of a
flange on several edges still meet by their miters and corner gaps.

Rules make no geometry of their own; a Face's `rules` may also be an inline
rules definition, which adds the rules feature with the Face
([`sheet_face`](#sheet_face)).

The `sheet_rules` query gives the rules at the marker:

```json
{"query": "sheet_rules","feature":"F2"}
```

It returns `{feature, status, version, rules}` with the resolved numeric
rules (`status` `valid`, `version` hex); an unavailable rule returns
`{feature, status: "unavailable"}`. Omitting `feature` returns every available
rule output as an array. It is part of MCP's read-only query interface.

Code: `core/model/src/features/sheet.rs` (`SheetRulesDef`, `validate`),
`crate::sheet::rules_query` (`core/model/src/sheet.rs`).

#### Rules: bend table and unfold equation

Two allowance methods of `sheet_rules` (and of a fold's own `allowance` on
`sheet_flange`, `sheet_bend` and `sheet_fold`), beside those of the
[allowance methods](#allowance-methods). Each gives a fold its flat length `A`
at the fold's own angle; the fold engine takes the effective K-factor
`(A / |angle| - r) / t` from it, as for every method, so the Flat Pattern, its
DXF, `export_bend_table` (its `k_factor` and `allowance_mm` columns) and a
drawing's flat pattern view follow the chosen method. The
[`sheet_bodies`](#sheet_bodies) query names it in `allowance`, and the
browser's rules row says "bend table" or "unfold equation".

```json
{"type":"bend_table","values":"allowance","rows":[
  {"thickness":2,"radius":0.5,"angle_deg":90,"value":2.5},
  {"thickness":2,"radius":0.5,"angle_deg":135,"value":3.6}]}
{"type":"bend_table","preset":"steel"}
{"type":"bend_table","csv":"thickness_mm,radius_mm,angle_deg,allowance_mm\n2,0.5,90,2.5\n"}
{"type":"equation","expression":"angle * (radius + 0.44 * thickness)"}
```

**Bend table.** `rows` hold plain numbers, not parameters: `thickness` and
`radius` (the inside radius) in mm, `angle_deg` the bend angle in degrees (90
for a right angle, without a sign), and `value`. `values` is `allowance` (the
default, left out when written: the flat length of the fold) or `deduction`
(the allowance is `2 (r + t) tan(angle / 2) - value`, for folds below 180°). A
fold takes the rows' value as follows, the thickness first, then the radius,
then the angle: rows whose key is the fold's (within 1e-6) narrow the table to
them; else the rows of the nearest key below and above are both taken and the
value is linear between them. So a fold that is a row gets that row's value
exactly. A fold outside the rows is refused in words, naming the range it
misses ("the bend table does not reach a fold of 2 mm sheet with an inside
radius of 0.5 mm bent 90°: its inside radii for 2 mm sheet run from 1 to 4
mm"). The rules check their own thickness and bend radius at 90° (within the
rows' angles) and warn with that message; the features whose folds miss the
table fail with it.

A command may give, in place of `rows`:

- `preset`: a table MitCad ships, `steel`, `stainless_steel` or `aluminium`.
  Its rows are copied into the rules when the command runs, so a later
  version's tables do not change a saved design; `preset` stays as the table's
  name while the rows are the shipped ones, and is dropped when other rows are
  given. The shipped tables are allowances at 5°, 90° and 180° by the
  correction factor of DIN 6935 (neutral surface at `k t / 2` from the inside,
  `k = 0.65 + 0.5 lg(r / t)`, 1 from `r / t = 5`), to three decimals, over
  usual thicknesses (0.5 to 6 mm) and inside radii (0.5 to 8 mm): starting
  values to replace with measured ones.
- `csv`: a table's CSV text (the import). The header names the columns
  `thickness`, `radius`, `angle` and one of `allowance` and `deduction` (any
  order and case, `_mm`, `_deg`, ` (mm)` or ` (deg)` after the name allowed); a
  line per row; commas, semicolons or tabs between cells (with semicolons or
  tabs a decimal comma is read); empty lines and lines starting with `#`
  skipped. The text is read into `rows` and `values` and not kept. A cell that
  is not a number is refused with its line ("line 3 of the bend table's CSV
  text has no radius"). A saved definition that still holds `csv` fails with
  `the bend table's CSV text has not been read into rows: enter the table
  again`.

The rows are checked when the command runs and when the rules evaluate: at
least one; finite numbers; thickness above 0, radius 0 or more, angle above 0°
and below 360° (below 180° in a table of deductions); allowances above 0; no
two rows of one fold with different values. `Allowance::settle`
(`core/model/src/features/sheet.rs`), run by `Document::resolve` for every
command that adds or edits these features, does the reading and checking, so a
wrong table is refused when it is entered. The
[`sheet_bend_table`](#sheet_bend_table) query lists the shipped tables and
gives a table (the export).

**Unfold equation.** `expression` is an expression of the parameter language
([the expression rules](../../../expr/src/lib.rs)) with three names:
`thickness` and `radius` (lengths) and `angle` (the fold's angle, without its
sign). Its result is the fold's flat length: a length, an angle times a length
(an arc, so `angle * (radius + 0.44 * thickness)` is the K-factor 0.44
exactly), or a plain number in mm. It is checked when the command runs, by
evaluating it for a sample fold (2 mm sheet, 2 mm radius, 90°): an expression
that does not read, uses another name ("the unfold equation uses “thicknes”:
it may use thickness, radius and angle only") or gives no length is refused. A
fold for which it gives 0 or less is refused in words. Rolled (curved) faces
need a K-factor with either method.

**In the application.** Sheet Rules (and a Face's or Contour's own rules)
offer **Bend Table** and **Equation** under **Allowance**
([app/COMMANDS.md](../../../../app/COMMANDS-3.md#sheet-rules-bend-table-and-equation-mitcad3122)).

Code: `core/model-leaves/src/sheet/allowance_table.rs` (rows, interpolation, CSV,
shipped tables, the equation), `core/model/src/features/sheet.rs`
(`Allowance::BendTable`, `Allowance::Equation`, `settle`, `fold_allowance`,
`sample_angle`), `core/model/src/document.rs` (`resolve`),
`app/commands/SheetCommands.cpp` (the panel). Tests:
`core/model-leaves/src/sheet/allowance_table_tests.rs` and
`core/model/src/features/sheet_allowance_tests.rs` (`core.model`),
`core/model-tests/sheet/src/sheet_bend_allowance_tests.rs` (mock kernel:
refusals when entered, presets, CSV, the query, the browser's method),
`tools/cli/tests/sheet_bend_table_equation.json` (ctest
`cli.sheet_bend_table_equation`, OCCT: a row's exact allowance, linear between
rows, a table of deductions, the shipped steel table, a fold outside the table,
an equation equal to the K-factor giving the K-factor's flat pattern, and the
K-factor's again after).


### sheet_face

Face: the base face of a sheet-metal body. A `sheet_face` refers to an earlier
[`sheet_rules`](#sheet_rules) feature and closed regions of one sketch in its
owning component; without `body` it makes bodies of its own and does not join
existing solids. A base Face makes no bend or relief.

```json
{"cmd": "add_feature","def":{"type":"sheet_face","rules":"F2",
 "profiles":[{"sketch":"F1","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}}
```

| Field | Meaning |
|---|---|
| `rules` | The rules feature's uid; in `add_feature` and its `preview` also an inline rules definition (below). |
| `profiles` | Closed regions of one sketch (`{"sketch", "region"}`). |
| `body` | Optional: a sheet body the Face joins, in a panel's plane or (with `bend_edges`) by a bend. |
| `panel_slots` | The settled panel slots of the profiles (`{"profile", "slot"}`), written by the model. |
| `thickness_side` | `"default"` (left out when saved), `"flipped"` or `"symmetric"`. |
| `bend_edges` | `true` with `body`: a face in no panel's plane joins the sheet by a bend. |

The Face keeps exact line, arc, ellipse and spline boundaries, holes and
separate islands. Adjacent selected regions form one solid while keeping
their semantic panel identities, also after later folded features, whatever
curve they meet along (an arc or a spline as well as a line). A solid's body
index is its smallest contributing panel slot. Semantic face names include
`F3:sheet_front(0)` and `F3:sheet_back(0)` ([Sheet-metal
bodies](#sheet-metal-bodies)).

#### Face: panel slots

Initial panel slots follow canonical profile-key order. Settled
`panel_slots` in saved definitions keep removed references as tombstones, so
editing the selection order does not reassign a panel. An edit may rename a
reference and keep its panel: a `panel_slots` entry given in the edited
definition with the number of a settled slot and a profile of that definition
takes the slot's place (its body index, face names and what names them stay);
other given entries are ignored, no slot is made up and every settled slot
stays. A definition given without `panel_slots`, or with them as they were,
keeps them as settled.

#### Face: a changed profile

A changed profile is followed as Extrude follows its profiles (see
`SketchOutput::found`): a region key is built from the curves around the
region, so an edit of the outline (a corner rounded, a curve replaced, moved
or added) gives the same region another key. Each profile reference then
finds the region inside the outline its stored key traces on the changed
curves, else the region with the most curves in common, and the Face warns
`region r{…} found as r{…} after a change in Sketch1` (the notice points at
the region). The region found keeps the reference's panel slot, so the
panel's identity, its face names and the later folds, flanges and other sheet
features that name it keep working; the walls are named by the region's
current curve segments, so a wall along a curve the edit left as it was keeps its name.

- A reference that finds no region (its curves deleted) fails with
  `Sketch1 has no profile r{…}`. Curves are known by their ids, which continue
  from the highest one in use: a curve drawn into a sketch emptied of its
  curves and points takes the id `c1` again, and a reference with a `c1` then
  finds that curve's region, as an extrusion's profile does.
- A reference whose region the edit split into pieces fails with
  `region r{…} is split into r{…} + r{…} after a change in Sketch1; select
  the profiles again`, unless each piece other than the main one (the one
  with the most curves in common) is selected by a reference of its own: then
  the main piece keeps the reference's slot and each other piece the slot
  settled for its own reference. The pieces get no slots made up at
  evaluation (panel slots are settled in the definition when the Face is
  edited; a slot given at evaluation could be handed to another region by a
  later edit, renaming panels and bodies without notice). So the Face fails
  until the pieces are selected, and selecting the other pieces (the stored
  reference still selects the main piece) keeps the existing panel's slot and
  names.
- Two references that find the same region (an old key and the current one)
  make one panel, under the reference that names it by its own key.
- A joined Face (`body`) finds its profiles in the same way, but adds every
  piece of a split region (with the warning naming them), as its material
  has no panel identity of its own.

#### Face: joined in a panel's plane

```json
{"cmd": "add_feature","def":{"type":"sheet_face","rules":"F2","body":"F3.b0",
 "profiles":[{"sketch":"F4","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}}
```

A Face with `"body": "F3.b0"` whose sketch lies on the front or back surface
of a planar panel of the body is joined to that sheet in the panel's plane: it
uses the body's rules, and its regions are added to that panel's material
through the thickness (one union, so the regions must touch or overlap the
panel; touching several coplanar panels is refused). The added material has
no panel identity of its own: its sketch curves are the panel's boundaries
(lineage), as a coplanar join leaves no seam. Such a face takes the panel's
thickness and refuses any thickness side but the default: `a face joined in
the plane of a panel takes the panel's thickness; leave its thickness side at
the default`. A face in a panel's plane is joined there whatever `bend_edges`
says.

#### Face: thickness side

`thickness_side` says which side of the sketch plane the material lies on.
The default is the rules' `reference_side` (front: offsets 0 to `+t` along the
sketch normal; back: `-t` to 0); `flipped` is the other side; `symmetric` is
`-t/2` to `+t/2`. A flipped panel keeps its front surface on the sketch plane
with its material running the other way (a chart whose `front_to_back_sign` is
negative), so the panel's reference surface stays the sketch plane; a
symmetric one has its front surface `t/2` below it.

#### Face: Bend Edges

```json
{"cmd": "add_feature","def":{"type":"sheet_face","rules":"F1","body":"F3.b0",
 "bend_edges":true,"profiles":[{"sketch":"F6","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}}
```

With `body` and `bend_edges: true`, a face whose sketch is in no panel's plane
is joined to the sheet by a bend of the rules' radius (Bend Edges). Without
`body` it is refused: `Bend Edges join a face to a sheet: choose the sheet the
face joins`.

- **Parts.** The face's regions joined to each other along whole sides (the
  seams a Face makes between its own panels) are one part. Each part has
  exactly one straight edge along a free straight edge of a planar panel of
  the body (parallel to it, overlapping it, and on the edge's end face or
  within the sheet's thickness of it) and is joined there by a bend of its
  own. The parts are bent one after another, each finding its edge of the
  sheet again, so two tabs along one edge are two bends on the pieces the
  first one leaves.
- **The bend.** The face's regions become panels of the sheet, as a Face's
  own body's would (slots from the settled `panel_slots`), on the side of the
  sketch plane `thickness_side` says, and a bend joins them to that edge as
  Bend joins two placed sheets: the bend's angle is the angle between the
  panel and the face (towards the face's side of the edge), its radius and
  allowance the rules'; both keep their planes, the panel is cut back to the
  bend's tangent line on it and the face to the bend's tangent line on the
  face (unless the face already starts there); the face's panels take the
  bend's front and back surfaces. So a 90-degree face drawn upright on a
  panel's edge with its material over the panel (`y = 0..2` at the edge
  `y = 0` of a `t = 2`, `r = 3` sheet) cuts the panel back by `r + t` and
  starts `r + t` above it; with its material outside the edge, by `r`.
- **Numbering.** The `k`th part (in the order of its first panel's identity)
  makes the Face's bend slot `k`, the curves it generates numbered from
  `100 k`: the panel's cut `10 + 100 k` to `13 + 100 k` (the cut back to the
  tangent line `13 + 100 k`), the reliefs `20 + 100 k` and `30 + 100 k`, the
  bend's strip `40 + 100 k` to `43 + 100 k`, the face's cut back to the bend
  `50 + 100 k` (`53` for one part), the cuts beside the bend `60 + 100 k` and
  `70 + 100 k`.
- **A face edge shorter than the sheet's edge** (a tab on part of it): the
  bend runs only where the face's edge is; at an end of the face's edge inside
  the sheet's edge, the panel takes the rules' bend relief beside the bend's
  end (`bend_relief`: its width beside the end, its depth past the bend's
  tangent line), as a flange with an offset end does.
- **A face edge longer than the sheet's edge**: the bend runs over the whole
  sheet's edge (its ends follow the panel's sides on to the setback line, as
  a flange's whole ends do), and the face is cut back beside the bend, where
  it passes an end of the sheet's edge, by the depth of the rules' bend relief,
  as a flange's wall wider than its edge.
- A face edge that stops short of an end of the sheet's edge by no more than
  the modelling rounding is taken as reaching it. One that stops short of
  where the panel's slanted side meets the setback line is refused (`the
  face's edge at the bend stops short of an end of the sheet's edge where the
  bend starts; …`).
- **A face one bend radius out from the sheet's edge** (its inner surface `r`
  from the edge's end face, within the sheet's thickness of it, so `r <= t`)
  is bent from the sheet's edge itself: the panel is not cut back to a setback
  line, and a tab on part of the edge only takes the rules' bend reliefs
  beside the bend's ends inside the edge (their depth from the edge). The bend
  then runs over the piece of the sheet's edge between the reliefs, which
  `bend_part` finds among the panel's free edges on the edge's line after the
  cut, as a flange at position `edge` does.

So, with `t = 2`, `r = 3` and a rectangular relief 2 wide and 3 deep, a tab 15
wide drawn upright on the middle of a 40 mm edge cuts the panel back by
`r + t = 5` over the tab's width and takes a 2 x 8 relief beside each end of
the bend; a face 50 wide on the same edge bends over all 40 mm and is cut back
3 mm beside the bend over the 5 mm it passes each end.

Refused in words: no such edge (`the face has no straight edge on or near a
free straight edge of the sheet, where Bend Edges would join it`), a part
along no edge of the sheet (`a part of the face meets no edge of the sheet;
Bend Edges join each separate part of the face at an edge of the sheet`), a
part along several edges (bends at two edges of one part would close a loop of
the sheet no flat pattern opens), a part whose edge an earlier part's bend
relief took, a face across the edge's line, a face farther out than the bend
reaches, and a panel or face shorter than the bend's setback. Unfold, Refold,
the Flat Pattern and later flanges treat the bend as any other.

The rules' bend relief beside a bend that ends inside the sheet's edge is cut
whatever its type, a Tear too ([Bend reliefs](#bend-reliefs)). Where the
face's edge ends inside the sheet's edge and that relief would reach the seam
of a bend with the panel (a neighbour past its Tear slit, or the bend of
another part of the face), the Face is refused in words before anything is
cut: `the bend relief beside an end of the face's bend reaches into a bend
beside it on the sheet's edge: a face whose edge stops further from that bend,
or a narrower bend relief in the sheet's rules, leaves that bend whole`. Where
the cut back itself crosses a bend's seam, it goes on through that bend.

#### Face: rules of its own

```json
{"cmd": "add_feature","def":{"type":"sheet_face",
 "profiles":[{"sketch":"F1","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "rules":{"thickness":"2 mm","bend_radius":"1 mm","allowance":{"type":"k_factor","k":0.44},
          "reference_side":"front","bend_relief":{"type":"round","width":1,"depth":2},
          "corner_relief":{"type":"round","width":1,"depth":2}}}}
```

In `add_feature` and its `preview`, a `sheet_face` whose `rules` is a rules
definition (`type` `sheet_rules` may be left out) adds a `sheet_rules` feature
just before the Face and the Face using it: one undo step named after the Face
(`Add SheetFace1`), one recompute, the Face's `uid` and `name` and the rules'
`rules` uid in the answer. The preview evaluates both on a copy and reports the
Face. A saved Face always refers to its rules by uid; `edit_feature` takes no
inline rules (editing the rules is editing their feature, which every Face
using them follows).

#### Face: in the application

The desktop Face panel (`app/commands/SheetCommands.cpp`, `sheetFaceCommand`;
app/COMMANDS.md, "Face: Join, Thickness Side and Bend Edges") sends `body` with
the target's rules, `bend_edges` and `thickness_side`.

Code: `core/model/src/features/sheet.rs` (`SheetFaceDef`,
`FaceThicknessSide`); Bend Edges in `core/model/src/sheet/folded/join.rs`
(`bend_face`, `face_parts`, `sheet_edges_along`, `bend_part`), using the
flange's cut back with its reliefs (`cut_back`, `relief_tool`,
`outline_overreach`, `relief_meets_seam`, `cut_crosses_bend` in
`core/model/src/sheet/folded/bends.rs`); `add_face_bend` takes the bend's slot.

Tests: `core/model-tests/sheet/src/sheet_tests.rs`
(`sheet_face_thickness_side_puts_the_material_on_either_side_or_both`,
`sheet_face_join_options_refuse_what_they_cannot_do_in_words`,
`sheet_face_bend_edges_refuse_a_part_of_the_face_away_from_the_sheet`, on the
mock kernel); `cli.sheet_face_options` (`tools/cli/tests/sheet_face_options.json`
on the OCCT kernel: two flush tabs joined in one feature with their flat
pattern, an edit and recompute, Bend Edges on an upright face and its flipped
side, a block and a sheet of other rules refused as targets, a symmetric
face); `cli.sheet_face_bend_edges_partial`
(`tools/cli/tests/sheet_face_bend_edges_partial.json`: a tab narrower than the
edge with its two reliefs, a face wider than the edge, two tabs along one edge
in one feature, each with its volume and a valid Flat Pattern of the expected
area, an edit to one tab and back); `cli.sheet_face_bend_edges_at_edge`
(`tools/cli/tests/sheet_face_bend_edges_at_edge.json`, `t = 2`, `r = 1`,
reliefs 2 x 3, the face's thickness side flipped so that its sketch plane is
its inner surface: a tab 15 wide on the middle of a 40 mm edge, a relief beside
each end and no setback cut, and a tab 15 wide flush with an end of the edge,
one relief beside its inner end, each with its volume, a valid Flat Pattern of
the expected area and a recompute); `cli.sheet_tear_relief_bend_edges` (Bend
Edges ending inside material with Tear); `cli.sheet_relief_beside_tear_bend`
(Face Bend Edges beside an At Edge flange's Tear, refused 0.5 mm short of the
slit and built 5 mm short; an Inside flange's upright panel would lie in the
face's sketch plane and make it a face joined in that plane); the Linux UI
test `ui-sheet-face-join-test.sh`.

### sheet_flange

Flange: a bend and a wall on a straight free edge (a boundary) of a flat
panel of a sheet body. The flange's `boundary` names the edge; one flange
may also take further edges (`boundaries`) and gets a wall on each.

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},
             "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
 "angle":1.5707963267948966,"length":{"mode":"tangent","value":15},
 "position":"inside","offsets":{"start":3,"end":4},
 "relief":{"type":"rectangular","width":2,"depth":3}}
```

Flange requires a straight free material boundary (the form of a boundary
reference: [Sheet-metal bodies](#sheet-metal-bodies)). Thickness and K
always come from the referenced rules.

**Length.** Length modes are `tangent`, `inner` and `outer`. The straight
length is respectively the entered length, length minus
`r*tan(abs(angle)/2)`, or length minus `(r+t)*tan(abs(angle)/2)`; it must
not be negative, and a straight length of 0 makes a flange of its bend
alone, with no wall (a rolled hem).

**Position.** Positions `inside`, `outside` and the default `bend_line`
place the stationary tangent at minus the outer setback, minus the inner
setback, or minus half the allowance. Position `edge` (the imports'
flanges whose bend starts at the edge) places the stationary tangent on the
selected boundary, so the panel keeps all its material.

**The bend's outer extent.** Two more references (used by the `.f3d`
flanges) use the bend's outer extent `X = (r+t)*sin(min(abs(angle), pi/2))`,
how far its outer surface reaches past the stationary tangent: position
`side_tangent` places the stationary tangent at minus `X`, so the outer
surface touches the side plane through the selected boundary (normal to the
panel) and does not pass it, and length mode `outer_tangent` measures from
the plane touching the outer surface normal to the wall, a straight length
of the entered length minus `X`. At 90 degrees they equal `inside` and
`outer`.

**Angle.** The signed angle is nonzero and less than a full turn either way
(a flange may bend past 180 degrees; Bend and Fold stay at most 180
degrees). A flange of 180 degrees or more is a hem, whose inner and outer
virtual sharps do not exist, so `inner`, `outer`, `inside` and `outside`
refuse it. Its developed length is the bend allowance `abs(angle) (r + K t)`
for any angle. Positive bends move towards the material front-to-back
normal; signs do not change the rule's reference side. Optional `radius`
overrides the inside-radius rule.

**Offsets and width.** Omitted offsets are zero. Start/end are nonnegative
distances along the canonical axial direction `e`, chosen with `e cross
outward = material normal`. They leave positive axial width. Instead of
offsets a flange may take `"width": {"type": "middle", "before": b,
"after": a}`: it covers `b` from the boundary's midpoint towards the start
of `e` and `a` towards its end. Such a width may pass an end of the
boundary: the bend covers the boundary only, and the wall continues past it
beside the bend, cut back at its root by the relief depth so that the
bend's side stays free (the [sheet_reference](#sheet_reference) answer for
a straight boundary gives its `axial` start and end, where these are
measured from). An optional `"root"` in the width sets that cut-back
instead; `0` starts the overhangs at the bend's moving tangent line, beside
the bend's side (the `.ipt` flanges' overhangs); it must not be negative.

**Trim through a neighbouring bend.** Where the flange's trim of its panel
reaches the seam between that panel and a bend (a flange on an edge next to
an earlier flange, or on the side edge of a flange's wall), the trim goes
on through that bend, developed, so the bend ends where the panel ends: a
rectangular relief of the trim's depth at the corner.

**Oblique sides.** Where a side of the panel meets the selected boundary at
another angle than 90 degrees, an end of the whole boundary (no offset, no
overhang) follows that side on to the stationary tangent line: the trim
takes the panel's material beside the bend's end (where the side meets the
boundary at more than 90 degrees, followed while it runs straight inward,
also past a short side before it), so the side runs on to the line at its
own angle, and the bend and its wall span the panel's material along that
line, wider or narrower than the boundary by how far the side leans over
the setback. An end with an offset keeps its relief and its place. With
`keep_width` the wall keeps the boundary's width where a side leans outward
([a wall that keeps the edge's width](#flange-a-wall-that-keeps-the-edges-width)).

**Reliefs.** Endpoints inside material get bend reliefs, the flange's
`relief` in place of the rules' `bend_relief` (the bend reliefs:
[Sheet-metal bodies](#sheet-metal-bodies); a whole edge's ends:
[run and reliefs](#flange-a-straight-run-and-the-reliefs-at-the-edges-ends)).
The flange cuts the rules' corner relief at its corners with other bends
([sheet_corner_relief](#sheet_corner_relief), "Corner Relief: the rules'
relief at flange corners").

**Allowance.** `allowance`: any of the [allowance
methods](#allowance-methods), in place of the rules' for this flange's
bend, its parameter slots under `allowance.`; a `crease_table` without rows
picks the rules' rows in its own `direction` (and `flute`) ([A fold's own
allowance](#a-folds-own-allowance)); with `kerf_bend` a living hinge
([Kerf bends](#kerf-bends-living-hinges)).

On a body of a Contour Flange made with New Component, a Flange (or a Hem)
is added in that component ([sheet_contour](#sheet_contour)). A Glue Flap is
a Flange with a tapered profile ([add_glue_flap](#add_glue_flap)).

The optional fields are left out of a saved definition when not used
(`run`, `relieve_ends` and `keep_width` when false).

| Field | Meaning |
|---|---|
| `body`, `boundary` | The sheet body and the straight free edge the flange is on. |
| `angle` | The signed bend angle, nonzero, less than a full turn either way. |
| `length` | `{"mode", "value"}`: `tangent`, `inner`, `outer`, `outer_tangent`; `to` for a picked end. |
| `position` | `bend_line` (the default), `inside`, `outside`, `side_tangent`, `edge`. A Fold's `bend_end` is refused. |
| `radius` | The inside radius in place of the rules'. |
| `offsets`, `width` | `{"start", "end"}`, or `{"type": "middle", "before", "after", "root"?}` / `{"type": "between", …}`. |
| `relief` | The bend relief in place of the rules' `bend_relief`. |
| `hem` | A hem form ([hem forms](#flange-hem-forms)). |
| `allowance` | The bend's own allowance in place of the rules'. |
| `boundaries` | Further straight edges after `boundary`: one wall on each, all with the flange's `angle`, `length`, `position`, `radius` and `relief` ([several edges](#flange-several-edges)). |
| `corner_gap` | The gap at the corners of a flange on several edges, or between its wall and an existing flange's wall it meets; a length, an expression allowed; left out: the sheet's thickness. |
| `miter` | How two walls meet at a corner: `bisect` (the default), `earlier_runs_past`, `later_runs_past`. |
| `corner_miters` | `[{"edges": [0, 1], "miter": …, "shape"?: …}]`: one corner's miter (and shape) in place of `miter` (and `corner_shape`). |
| `corner_shape` | `miter` (the default), `trim_to_bend`, `weld_gap`, `diagonal`, `trim_walls_to_bend` ([corner shapes](#flange-corner-shapes)). |
| `corner` | `open` or `half_open`: the joint a wall closing against another wall of the sheet makes; left out, the wall's end is free ([closing wall](#flange-the-joint-of-a-closing-wall)). |
| `profile` | A sketch before the flange whose closed region on the bend line is the wall's outline ([profile sketch](#flange-profile-sketch)). |
| `run` | `true`: the edge is the straight run of the boundary ([run and reliefs](#flange-a-straight-run-and-the-reliefs-at-the-edges-ends)). |
| `relieve_ends` | `true`: the bend relief at each end where the panel goes on along the bend line. |
| `keep_width` | `true`: beside a side of the panel that leans outward the wall keeps the edge's own width ([a wall that keeps the edge's width](#flange-a-wall-that-keeps-the-edges-width)). |
| `length.to`, `angle_from`, `width` `between` | Sizes from picked geometry ([picked sizes](#flange-sizes-from-picked-geometry)). |
| `length.to_point`, `width.from_point`, `width.to_point` | `true`: the joint origin picked beside it is read as a point, not as its plane ([picked sizes](#flange-sizes-from-picked-geometry)). |
| `boundary.at` | A point on the picked stretch of an edge in several pieces ([an edge in pieces](#flange-an-edge-in-several-pieces)). |

#### Flange: hem forms

An optional `"hem"` makes the flange a hem whose bends follow from its
sizes: `{"form":"teardrop","gap":g}`, `{"form":"rope","gap":g}` or
`{"form":"double","gap":g,"setback":s}` (parameter slots `hem.gap`,
`hem.setback`), and `flat`, `open` and `rolled` (below). The flange's
`length` is then the hem's length `L`, measured from the plane touching the
first bend's outer surface normal to the panel (the length mode must be
`outer_tangent`), its `radius` (or the rule's) the inside radius `r` of
every bend, and its `angle` gives only the side it folds to (its sign); `t`
is the thickness, `a = r + t`.

- `teardrop`: one bend of `pi + alpha` and a straight wall coming back
  towards the panel: the inner corner of the wall's end lies `g` above the
  panel and its outer corner at `L`, i.e. `s sin(alpha) = r (1 +
  cos(alpha)) - g` and `s cos(alpha) = L - a (1 + sin(alpha))` for the wall
  `s`. The radius must be more than half the gap and `L > 2 a`.
- `rope`: a bend of `pi + alpha` with `cos(alpha) = (g + t) / (2 r + t)`, at
  once a bend of `alpha` the other way, then a wall `g` above the panel,
  parallel to it, of `L - a - (2 r + t) sin(alpha)` (not negative). The
  radius must be more than half the gap.
- `double`: the wall folded back over itself: 90 degrees, a wall of `g + t`,
  90 degrees, a wall of `L - 2 a` over the panel, 180 degrees and a wall of
  `L - a - t - s` back under it, ending `s` short of the first wall.

The forms of the Hem command fold in one bend and set its radius themselves
(the flange's `radius` is not used):

- `flat`: `{"form":"flat"}` or `{"form":"flat","gap":g}`, one bend of 180
  degrees whose inside radius is half the gap and a wall of `L - g/2 - t`
  back over the panel. The gap is the smallest the model builds, 0.1 times
  the thickness unless typed.
- `open`: `{"form":"open","gap":g}`, the same with its gap.
- `rolled`: `{"form":"rolled","angle":a,"radius":r}` (`radius` optional:
  else the flange's, else the rule's), one bend of `a`, more than 180
  degrees and less than a full turn, and no wall; the flange's length and
  its mode are not used. Parameter slots `hem.angle` (an angle) and
  `hem.radius`.

The imports write these forms, so that an edit shows the hem; their bends
and walls are those of the plain flanges the forms stand for: a flat or open
hem the flange of 180 degrees whose inside radius is half its gap, its
length from the outer tangent; a rolled hem the flange of its angle with a
length of 0 from the tangent line (one of 180 degrees or less stays that
flange).

Refused in words, the wall of the hem's edge painted on hover (the
refusal's place): a gap of 0, a length short of the bend's outer radius (`an
open hem's length must be at least its bend's outer radius, 3.0000 mm`), a
rolled angle of 180 degrees or less or a full turn (`a rolled hem's angle
must be more than 180 degrees and less than a full turn`), a radius of 0,
an edge that is not straight (`A hem goes only on a straight edge of the
sheet.`); likewise the teardrop's and rope's radius not more than half the
gap and the lengths of the forms above.

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},
             "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
 "angle":3.141592653589793,"length":{"mode":"outer_tangent","value":0},
 "position":"side_tangent","hem":{"form":"rolled","angle":"270 deg","radius":3}}
```

Each bend is a bend of the flange (`bend` slots 0, 1, ...; strip curves
`40 + 100 k`), each wall a panel of it (`panel` slot `k`; its root curve
`53 + 100 k`, its far end `51 + 100 k`); a bend followed at once by the next
(the rope's) or by no wall joins it directly. Offsets apply; a width past
the boundary needs a flange of one bend and a wall.

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},
             "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
 "angle":3.141592653589793,"length":{"mode":"outer_tangent","value":25},
 "position":"side_tangent","hem":{"form":"teardrop","gap":2}}
```

#### Flange: walls that meet other walls

A flange (or another folded feature) whose walls meet walls of the same
sheet that no bend joins them to is built only where they touch along a
line or at a point: a full open corner, the closing wall's end on the
corner line of the other wall at the exact inside dimension, is accepted as
it is, neither fused nor its faces merged. No clearance is added. Refused:

- walls that touch over a face (a half open corner): `sheet walls
  SheetFlange1 and SheetFlange3 touch over a face, which a sheet body cannot
  hold: leave a seam gap between them`;
- walls that pass into each other (more than 1e-6 mm deep): `sheet walls
  SheetFlange1 and SheetFlange3 pass through each other`.

A wall is named by its feature, a further wall of it `SheetFlange3 (wall
2)`, a bend `SheetFlange1 (bend)`. The kernel's check compares the regions
from the latest back, so the pair it names includes the newest wall that
meets another. See [the sheet-metal contract](../../../../docs/sheet-metal.md).

Each wall is compared with its holes. A tab that goes through a slot in
another wall of the same sheet (a bracket whose end walls' tabs go through
slots in a lip) passes when the slot is there as the flange is built, so a
tab that clears the slot's sides is no wall passing through another. A slot
cut by a later feature does not count: the flange is refused before it,
whatever comes after. So:

- the slot in an earlier wall: cut it (an Extrude cut, Sheet Cut, Hole)
  before the flange whose tab goes through it;
- the slot in the new flange's own wall (the tab is an earlier wall's):
  draw the slot as a hole in the flange's profile sketch
  ([profile sketch](#flange-profile-sketch): holes in it stay holes; Edit
  Profile in the Flange panel).

A flange on one edge whose walls pass into or touch other walls adds what
to change: `. Flip the flange, or make it shorter or narrower (its Length or
Width), so that its wall clears the sheet's other walls.` Where its wall
passes through a wall of another feature, the refusal names that wall (the
one of the pair that is no wall or bend of the flange itself) and both
routes:

`sheet walls SheetFlange2 (wall 2) and SheetFlange3 pass through each other.
Flip the flange, or make it shorter or narrower (its Length or Width), so
that its wall clears the sheet's other walls. Where a tab goes through a
slot, cut the slot in SheetFlange2 (wall 2) before this flange, or draw the
slot as a hole in this flange's profile (Edit Profile).`

Walls that touch over a face and a pair of the flange's own walls get the
first advice only; flanges on several edges or with a Corner Gap have the
advice of their corners ([several edges](#flange-several-edges)).

Code: `wall_clears`, `other_wall`, `advised` in
`core/model/src/sheet/folded/flange_edges.rs` (called by the one-edge
flanges there and in `bends.rs`). Tests: CLI `sheet_flange_tab_slot` (a lip whose 10 mm tab goes
through a slot in the facing wall: refused with the advice while the slot
is cut after it, built and unfolded once the cut is moved before it).

#### Flange: the joint of a closing wall

A `sheet_flange` whose wall closes against another wall of the same sheet
(the last side of a box section) takes `corner`, the joint the two walls
make: `"open"` or `"half_open"` (left out: the wall's end is free; the list
is open for further joints). With a corner the flange's `length` is the
inside dimension of the closed section, measured by `"mode": "inner"`
(other modes, and a `hem` with it, are refused), and the joint sets the
wall's end from the sheet's thickness `t`:

- `open`: the wall ends on the other wall's inner surface, the two walls
  meeting only along the corner line (a full open corner, whose outer V is
  welded); the body holds them as they are.
- `half_open`: the wall reaches `t / 2` further, over half of the other
  wall's end. Walls that touch over a face do not make one sound body, so
  the other wall is cut back by a seam of 0.00001 mm (10 nm,
  `HALF_OPEN_SEAM`) where the wall lies over it (its new end the flange's
  generated curves 60 to 63); that seam is the only clearance. It is the
  smallest seam that is a gap at all, ten times the 1e-6 mm modelling
  tolerance: the check of walls that meet accepts walls 0.0000005 mm apart
  and refuses them at 0.0000001 mm, and gaps from 0.000001 mm to 0.01 mm all
  gave a valid body, a cut through the corner and a hole. The other wall is
  the flat wall normal to the flange's wall whose material lies under the
  wall's last `t / 2` and whose end lies on its surface; none, or more than
  one, refuses the flange.

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F5","slot":0},"curve":{"type":"generated","feature":"F5","slot":51}},
 "angle":1.5707963267948966,"length":{"mode":"inner","value":10},"position":"outside",
 "corner":"half_open"}
```

On a 1 mm sheet with Outside flanges of Inner Length 10 on both long edges
of a 10 mm wide base, this third flange closes the 10 x 10 section: its
wall reaches 0.5 mm over the first wall's end, and the first wall ends
0.00001 mm under it; the inside stays 10 x 10. The Flat Pattern keeps the
two walls at the strip's two ends.

#### Flange: profile sketch

A `sheet_flange` may take `profile`, a sketch before it whose closed region
on the bend line is the wall's outline instead of the rectangle of
`length`, `offsets` and `width`. The sketch is read in the wall's own
sketch frame (`crate::sheet::folded::flange_profile_frame`): its origin on
the wall's root line (the bend's moving tangent line) at the middle of the
selected boundary, `x` along that line (against the boundary's canonical
axial direction `e`) and `y` along the wall away from the bend, on the
wall's front surface. Its `x` axis is the bend line:

- the wall is the one region of the sketch with a straight side on the
  bend line and its material above it (holes in it stay holes; regions
  away from the line are not used). That side, drawn by one line or by
  several in a row, is the bend's span: it lies within the boundary (from
  `-L/2` to `L/2` for a boundary `L` long), and the flange's `offsets` are
  where it leaves the boundary free, with the reliefs a flange with offsets
  gets;
- the rest of the outline may slant, taper, curve (lines, arcs, circles,
  ellipses and splines) or pass the boundary's ends beside the bend (an
  overhang, as a width from the middle makes one; it starts at the bend's
  moving tangent line);
- the outline's curves name the wall's edges (`{"type":"sketch",
  "sketch":"F5","segment":…}`), its side on the bend line is the flange's
  generated curve 53, as the rectangular wall's root.

The flange keeps one bend: a `profile` takes no `offsets`, `width`, `hem`,
`corner` or `run` (refused in words), and its `length` is not used. A
region across the bend line, none or more than one with a side on it, a
side on the line in more than one place, or one past the boundary's ends is
refused in words without ids, as `The flange's profile crosses the bend
line; the wall's outline must stay on the wall's side of it.` Editing the
sketch updates the flange, Unfold and the Flat Pattern; the profile's 2D
outline is used wherever the sketch lies.

The profile sketch's plane follows the wall: it is a construction plane of
the type `flange_wall` (made by [sheet_flange_profile](#sheet_flange_profile)),
which is the wall's sketch frame above, worked out again at every recompute
from the sheet before the plane and the boundary, angle, radius and
position of the flange whose `profile` is a sketch on it (the first such
flange in the timeline). After the sheet's edge moves (a base sketch's
dimension changed) or the flange's angle, radius or position changes, the
sketch lies on the wall when it is opened and shown; its curves stay where
they are in the wall's frame. Until a flange names the sketch (while a new
flange's profile is drawn) the plane is the frame stored with it. A design
whose profile sketch lies on a fixed construction plane of its own (one no
other feature refers to; designs of older versions) gets the `flange_wall`
plane when it is opened, with the same frame, so nothing moves in the
wall's frame. A flange whose sketch the user put on another plane, so that it
does not lie on its wall, warns `The flange's profile sketch no longer
lies on its wall; Edit Profile in the Flange panel puts it back there.`

#### Flange: a straight run and the reliefs at the edge's ends

`"run": true` on a `sheet_flange` of one edge makes its edge the straight
run of its `boundary`: the boundary and the boundaries before and after it
in its loop that continue it in a line and are joined to no other domain (a
face over collinear sketch lines has a wall per line). The flange is then
one bend and one wall along the whole run, its offsets and width measured
along the run (a width from the run's middle), the face cut back along all
of it, as on a body whose edge there is one (the `.f3d` import's flange on
such an edge). A run that is the boundary alone is the plain flange. It is
refused with `boundaries`, a corner gap or miters, a `profile`, and at
position `edge` (the bend needs a setback line to cut back to).

`"relieve_ends": true` gives a flange over its whole boundary (no
`offsets`, `width` or `profile`) the bend relief at each end where the
panel goes on along the bend line (the outline turns away from the
material there, a concave corner, or goes on straight past the end): that
end is an offset end of the relief's width, the relief cut there as at any
offset end, so the bend never meets unbent material. A Tear (`slit`) sets
the end in by its width too and slits the material at the flange's end;
the material between the slit and the corner stays flat (a Tear of no
width: by its clearance). Ends at convex corners stay whole. The `.f3d`
import sets it on its edge flanges (their bend relief). An end beside a
neighbour's Tear slit is no concave corner (the outline turns into the
slit), and `relieve_ends` takes no relief beside an end outside the span:
where the panel's material lies beside the bend's end and a relief there
would reach the seam of a bend with the panel (the neighbour behind its
slit), the end is set in as a concave corner's is, by the relief's width (a
Tear's width too, the slit then at the flange's end and the material up to
the neighbour's slit flat), the relief inside the span. Where the reliefs at
both ends leave no flange, it is refused in words. An end with no bend
beside it is not set in.

`edit_feature` takes the definition as given: an edit that leaves out `run`
or `relieve_ends` removes it. The Flange and Hem panels, which do not show
them, send them back as they were loaded, `run` only where it is not refused
(`tools/ui-sheet-flange-loaded-ends-test.sh`).

A plain `sheet_flange` on a whole edge (no offsets, width or profile; not
At Edge, not `relieve_ends`) cuts the bend relief (`relief`, else the
rules' `bend_relief`) beside an end of the edge, outside the flange's span,
as at an end set off from the edge's end, where the panel's material lies
beside the bend's end: the outline goes on past the end before it reaches
the setback line, as a corner round tangent to the edge does (looked for
halfway to the setback line, half the relief's width past the end). Not
where the trim already follows a straight side past the end (a side at
more than 90 degrees), at a concave corner (`relieve_ends` relieves it
inside the span) or at a square or acute corner.

Beside a bend of the same panel the relief stays out of that bend's seam,
so the neighbour's bend stays whole (a Flange on the stretch of an edge
beside a flange with a Tear relief, such as a Contour Flange on the middle
of the same edge, ends 0.00001 mm from the neighbour's bend, with only the
Tear's slit between them):

- a relief beside a whole end that would reach into the seam of a bend
  with the same panel is cut inside the flange's span, as a concave
  corner's relief is: the new bend ends the relief's width before the end.
  Where the reliefs at both ends leave no flange, the Flange is refused:
  `the bend reliefs at the ends of a … mm boundary leave no flange`;
- a relief at an end set off from the edge's end that reaches into such a
  seam (an offset closer to the neighbour's bend than the relief is wide)
  is refused: `the flange's bend relief at its end reaches into the bend
  beside its edge: a larger offset at that end, or a narrower relief,
  leaves the bend beside it whole`;
- a trim that itself crosses a bend's seam goes on through that bend.

With a Round or Rectangular relief on the neighbour, its notch lies beside
the end and no relief is cut there.

A `sheet_flange` cuts its panel back to the setback line and cuts the bend
reliefs with it, in one planar trim (`cut_back`). Where a side of that cut
goes on along the panel's outline in a line, the panel keeps one edge, and
so one side face, over both (the bend relief of `relieve_ends` at a
concave corner, whose side lies on the line of the corner's other side):

- only pairs of the trim's own making are joined: one edge the trim's tools
  made alone (its lineage has tool sources only) beside one that holds the
  panel's outline (a domain source), straight, end to end, in the same
  direction on one line. Outline edges that were separate before the trim
  (collinear sketch lines) stay separate; so do edges joined to another
  domain, the new boundary the bend is joined to (the feature's generated
  curve 13) and the flange's own boundary;
- the joined edge keeps the outline edge's piece and direction of
  parameters; its lineage record carries both edges' aliases and sources,
  so a reference to either side (the notch side's sketch curve, the
  relief's generated curve) resolves to it;
- a cut across existing bends (`developed_cut`) does not join sides.

Code: `beside_ends`, `relief_meets_seam`, `segment_meets_box`,
`cut_crosses_bend`, `cut_back` and `flange_built` in
`core/model/src/sheet/folded/bends.rs`; `bend_part` in
`core/model/src/sheet/folded/join.rs`; `merge_continued_sides` in
`core/model/src/sheet/folded/sides.rs`. Tests:
`cli.sheet_relief_beside_tear_bend` (a Flange with `relieve_ends` beside an
At Edge flange's Tear, with the rules' Rectangular relief and a Tear of its
own; each sheet valid with both bends and a valid Flat Pattern);
`reliefs_beside_a_tear_relieved_bend_meet_its_seam` (`bends.rs`),
`a_pick_beside_tear_reliefs_names_its_stretch`
(`core/model/src/sheet/pick_tests.rs`), `sides_tests.rs` (no kernel: the
relief's side and the notch's side one edge, references to either
resolving to it; the port line, a joined edge and two outline edges kept);
`cli.sheet_flange_relief_beside_round`
(`tools/cli/tests/sheet_flange_relief_beside_round.json`, OCCT: a flange
whose edge runs on into a corner round of radius 6, 11167.2976 mm3 and
6972.4736 mm2); `cli.sheet_flange_relief_continues_side` (the real kernel:
the panel's outline 8 edges); `cli.f3d_sheet_relief_size`
(a design of `MITCAD_F3D_MODELS` by its content id, an edge flange at an
L-shaped notch's inner corner with the rule's relief of its own size: 18
faces, the replay matching); `cli.sheet_ipt_brackets_reported` (reported
brackets with a bend relief beside a corner round of radius 6; skipped
without their archives).

#### Flange: several edges

A `sheet_flange` may take `boundaries`, further straight boundaries after
`boundary`: one wall on each edge, all with the flange's `angle`, `length`,
`position`, `radius` and `relief`. Edge `k` (0 is `boundary`) has the
flange's bend slot `k` and wall panel slot `k`, its curves numbered from
`100 k` as a single flange's (the bend's strip `40` to `43`, the wall's
sides `50`, `52`, far end `51`, root on the bend `53`).

Edges are connected at their ends: at a common corner of a face, across
the side of a bend between two faces (one end on each of its tangent lines,
at the same place along it), also on faces turned differently, or across a
corner gap the sheet records. Connected edges make a chain or a closed
loop. Edges need not all be connected: each chain, loop or lone edge gets
walls of its own in the one feature, a lone edge's ends free as a single
whole-edge flange's, so the flange builds as the same flanges added one at
a time (each edge whole, without offsets) would (four flanges on the two
ends of two flaps added as one feature build the body the four added one at
a time build); only the walls of one feature do not see each other as
existing flanges. Refused, with the walls of the edges there and the corner
as places:

- more than two edges at one corner: `More than two of the flange's edges
  meet at one corner; at a corner two walls meet, so leave out the edges
  that would make a third.`;
- edges that leave a corner the same way: `Two of the flange's edges meet
  running the same way from their corner; a corner joins edges that leave it
  in different directions.`;
- walls of two groups that run into each other: refused by the
  construction, naming them, with the advice to change the angle, length or
  position or to put those edges in flanges of their own.

**Edges in one line.** Two of the edges that lie next to
each other on one face, the second starting where the first ends and
running on in its line (a straight side split in two: by collinear sketch
lines, or by a [Face joined in the panel's
plane](#face-joined-in-a-panels-plane) whose side continues the panel's),
make no corner. They are one edge of the flange, a straight run: one bend
and one wall along all of it, as on a face whose side there is one edge
(`run`, [a straight run](#flange-a-straight-run-and-the-reliefs-at-the-edges-ends)),
with no miter, no corner gap and no gap recorded between them; the Flat
Pattern shows one wall. The run takes the bend and wall slot (and curves)
of its edge first in the list; the slots of its other edges stay unused.
The run's ends meet the other edges as one edge's do, so a corner at the
run's end is mitred as any corner. [sheet_flange_corners](#sheet_flange_corners)
names a run by its first index, and a `corner_miters` entry is read by run
(one naming two edges of a run is left out, as there is no corner).
Edges in one line on two faces (a seam between them) still meet at a
corner, mitred as walls in one plane are.

The same holds for a [Contour Flange](#sheet_contour_flange) on several
edges.

**Corner gaps the sheet records.** The sheet's state records each corner
gap ([sheet_state](#sheet_state), `gaps`): Convert to Sheet Metal one at
each rip, a flange on several edges one at each corner between its walls.
Two edge ends on the two panels of a recorded gap face each other across
it when both lie at the same place along its line, neither further from it
than the gap and twice the thickness: they are one corner, its point (for a
refusal's places and the [sheet_flange_corners](#sheet_flange_corners)
query) where the two edges' lines come closest. So the rim edges of a
converted tray, or of a tray whose walls are a flange on several edges,
take one flange whose walls meet mitred at the corners. A gap is never
guessed from the ends' distance: ends of panels with no recorded gap
between them meet only as above. At a corner across a recorded gap the
walls are mitred exactly as at a touching corner: Miter, `corner_miters`,
`corner_gap`, a negative `angle` (Flip) and every Position work the same,
and each new wall and bend stays on its side of the corner's bisecting
plane, clear of the gap's other panel.

**Miters.** Where two edges meet, their walls are mitred. Sheet walls are
cut normal to their surfaces, as a laser cuts them, so a miter is a
straight cut of each wall where a plane meets the surface of it that
reaches further:

- `"miter": "bisect"` (the default): the plane bisecting the corner, the
  one through the walls' root lines (where the two lines in the middle of
  the walls' thickness come closest) normal to the difference of the two
  edges' directions away from the corner. Each flange stays on its side,
  `corner_gap / 2` off it: its wall is cut there, and its bend ends square
  where all its material clears the plane. Two walls at an angle then meet
  at most along a line with a gap of 0 (an open corner); two walls in one
  plane (flanges on the sides of two faces that a bend joins, both turned
  to the inside of that bend) meet exactly on the bisecting line and need a
  gap above 0.
- `"earlier_runs_past"` / `"later_runs_past"`: the wall of the edge earlier
  (later) in the list runs on to the other wall's outer surface and the
  other wall ends `corner_gap` short of the passing wall's inner surface;
  both bends end at the bisecting plane as above. Not for walls in one
  plane, and the gap must be above 0 (walls that touch over a face make no
  sound body).
- `corner_miters`, `[{"edges": [0, 1], "miter": "later_runs_past"}]`, sets
  one corner's miter in place of `miter`.

Where a corner shortens a bend, the face beside it is cut back to the
bend's tangent line up to the edge's end (generated curves `70` to `73` at
the edge's start and `80` to `83` at its end, plus `100 k`), across a bend
there as a flange's trim goes on through it; the wall runs on past its
bend's end (its root there free: curves `55` before, `56` after the bend)
to the miter, also beyond the edge's end where the corner lets it (a
hopper's walls leaning outward), the miter's edge the curve `58` at the
edge's start and `59` at its end.

**An existing flange across a bend.** A free end of the flange that meets
an existing flange of the sheet across a bend ends `corner_gap` short of
that flange's wall, which is never cut; a single-edge flange with
`corner_gap` does the same. The end lies at an end of a bend's tangent line
(on either side of the bend), and across the bend lies either a wall of
another flange (the end lies where that flange's bend starts, or on the far
side of a bend from a flange's wall): that wall runs past, and this
flange's wall and bend keep `corner_gap` short of its surface; or a panel
with another flange on the edge that meets this end across the bend (its
bend ends across from the end, at most that flange's setback away, where
its trim cut the bend across back): this flange keeps `corner_gap` short of
that flange's wall, and where the two walls lie in one plane (or touch face
to face) short of the plane square to that flange's edge through the
farthest its wall and bend reach towards this end; walls in one plane need
a gap above 0, else the flange is refused in words. A lip against a flat
wall across the edge's end is built the same way
([lip](#flange-a-lip-against-a-wall-across-the-edges-end)).

A flange on several edges, or with a `corner_gap`, covers each edge whole
with a plain wall: `profile`, `corner`, `offsets` and `width` are
refused, as are Position `edge` and a length that leaves no wall. Of the
hems it takes `flat` and `open`, also at Position `edge`
([hems that meet](#flange-hems-that-meet-at-a-corner)). Every
edit of the edges, the faces they lie on, the length, angle, radius or
position recomputes the miters; Unfold and the Flat Pattern develop the
walls with their gaps. Walls that still meet are refused naming the
flanges: `sheet walls SheetFlange3 and SheetFlange3 (wall 2) pass through
each other. Make the Corner Gap larger, or change the flange's angle,
length or position so that its walls clear each other at the corners.`

The refusals at a corner (walls that still meet, a gap that leaves no room
for a wall or a bend, a miter the corner cannot take, a corner's miter on
edges that do not meet) say what is wrong in words; their `places`
(`docs/ui-conventions.md`, "What a message says") are where it is, in the
flange's body as it was before the flange: the side faces its edges were
picked by (`F3:sheet_side0(F2:sheet_curve(c1[c4,c2]))`), the front face of
an existing flange's wall or bend it meets (`F5:sheet_front(0)`), and the
corner's point. The application paints them while the pointer is over the
message. The Flange panel's per-corner Miter uses
[sheet_flange_corners](#sheet_flange_corners); the Flange and Contour
Flange panels say for each picked edge that takes no flange what it is
(curved, through the thickness at a corner, on a bend, not along the outer
side of a flat face), numbered when there are several (`flangeEdgeRefusal`
in `app/commands/SheetCommands.cpp`).

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c1[c4,c2]"}},
 "boundaries":[{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
               {"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c3[c2,c4]"}}],
 "angle":1.5707963267948966,"length":{"mode":"tangent","value":10},"position":"inside",
 "corner_gap":1}
```

On a 1 mm sheet (inside radius 1, K 0.44) of 40 x 30, these Inside flanges of 10 mm on three edges meet at two
corners: each wall ends on the 45-degree line through the corner, its inner
corner `1/sqrt(2)` mm short of it, and each bend ends where its tangent
line on the face meets that line, shifted the same.

Code: `corners`, `apart`, `mitred` in
`core/model/src/sheet/folded/flange_edges.rs`. Tests: CLI
`cli.sheet_flange_edges` (the box Inside and Outside at gaps 0 and 1,
turned up and down, the earlier edge running past, Flat Pattern areas,
refusals; two opposite edges of a 40 x 30 face: two walls, the volume and
flat area of two single flanges), `cli.sheet_flange_edges_gap` (two lips on
opposite walls of a tray), `cli.sheet_flange_edges_bend` (flanges on the
sides of a face and of an inclined wall that a bend joins: walls in one
plane mitred on the bend's bisecting line; gap 0 refused),
`cli.sheet_flange_edges_existing` (a flange on the inclined wall's side
meeting a plain flange on the face's side across the bend, 1 mm short of it
with the volume and the measured gap, the existing wall uncut, gap 0
refused; the `sheet_flange_corners` query),
`cli.sheet_flange_edges_line` (a side split by a Face joined in the
panel's plane: one wall along it with the volume and flat area of a whole
edge's, a real corner at its end with its gap, the same for a Contour
Flange; unit tests in `flange_edges_line_5746_tests.rs`); the
model's `sheet_edges_tests.rs` (the places of a corner refusal, the corners
found) and unit tests
`without_a_recorded_gap_or_across_panels_that_are_no_neighbours_edges_are_apart`,
`three_edges_at_one_corner_are_refused_with_their_walls_and_the_corner`.

#### Flange: corner shapes

`corner_shape` shapes the corners of a flange on several edges
(`boundaries`); `corner_miters[].shape` sets it for one corner. The Flange
panel's **Corner Shape** offers each (`SheetCornerShape` in
`core/model/src/features/sheet_folded.rs`).

- `miter` (the default): the walls mitred as `miter` says
  ([several edges](#flange-several-edges)).
- `trim_to_bend` (*Trim to Bend*): the corner is opened as the rules'
  corner relief opens it (each bend runs on to the other bend's tangent
  line), and no relief is cut there, whatever the rules' corner relief is:
  the zone where the two bends would cross stays open, the flat pattern's
  corner cut square to both bends' tangent lines. The walls are mitred as
  `miter` says. Only at a touching corner of two edges of one panel whose
  bends leave it on either side of the corner; elsewhere refused: `Trim to
  Bend needs a corner of two edges of one flat face whose bends leave the
  face on either side of the corner; choose another shape for that corner.`
- `weld_gap` (*Weld Gap*): each wall, and its bend, ends the corner gap
  short of the other wall's inner surface; the outer corner stays open.
  Refused in words: walls in one plane (`Walls of the flange that lie in one
  plane leave no corner to weld; …`), walls side by side (`These two walls
  of the flange run side by side at their corner, so they leave no gap to
  weld; …`), a corner gap of 0 (`A Weld Gap corner needs a Corner Gap above
  0; at 0 the walls would touch along a line.`).
- `diagonal` (*Diagonal*):
  - each wall ends square to its edge (a cut normal to the wall, across it
    along the edge) where all of it, on both surfaces and over its whole
    length, clears the corner's bisecting plane half the `corner_gap` off
    it; at a square corner of two walls at 90 degrees its inner corner lies
    `corner_gap / sqrt 2` short of the other wall's inner surface, so the
    two walls' inner corners are the gap apart;
  - each bend ends on the straight line, in its developed strip, from where
    its tangent line on the panel ends (where it meets the other bend's
    tangent line, at the face's corner; or the end of the edge across a
    recorded gap) to the end of its wall on the moving tangent line. In the
    folded body that end is a ruled surface normal to the sheet; in the
    Flat Pattern the corner is a V-shaped notch with straight sides;
  - the panel beside the bend is cut back to the tangent line up to the
    edge's end, as at a mitred corner; the miter is not used, and the
    rules' corner relief at flange corners is not cut there;
  - walls in one plane (lips on the top edges of a tray's walls, whose
    edges face each other across the gap the walls keep): each wall is cut
    on the corner's bisecting plane half the `corner_gap` off it instead of
    ending square, and its bend ends on the moving tangent line where the
    wall's root does. Across a recorded corner gap (the edges on two
    panels) each bend also ends, at each angle, no further than where its
    whole cross-section (both surfaces) keeps half the gap off the
    bisecting plane: of the straight developed line (from where the tangent
    line ends to where the wall's root ends) and that limit, the one nearer
    the bend's middle. A lip turned outward has its bend's outer surface
    towards the corner, so the limit governs all along (on a reported tray
    the end runs from the wall's top edge's end, `47.3586`, the walls'
    square end, to the root's, `52.3586`, as `52.5 - 5 cos(angle) - 0.1414`,
    where the straight line would put the two lips' bends into each other).
    A lip turned inward keeps the straight line. In the strip's chart the
    end is a cubic B-spline through the limit's points at 16 even stations
    and at its kinks (where it crosses the line, where the cross-section's
    point nearest the plane passes to the other surface), within
    micrometres of it; the bend's end in the folded body is a ruled surface
    normal to the sheet.

  Refused: a Corner Gap of 0 (`A Diagonal corner needs a Corner Gap above
  0; at 0 the walls would touch along a line.`), a later step of a section
  (`A Diagonal corner is for a flange with one bend on each edge; choose
  another shape for that corner.`), and the refusals of a flange on several
  edges.
- `trim_walls_to_bend` (*Trim Walls to Bend*): the walls are not mitred:
  each wall, and its bend, keeps to the panel's side of the plane through
  the other bend's tangent line on the panel, square to the panel. At a
  square corner each wall and its bend end square at the other bend's
  tangent line, so neither wall reaches into the corner and the zone where
  the two bends would cross, with the square beyond it up to the edges'
  ends, stays open. The panel beside each bend is cut back to its tangent
  line up to the edge's end, as at a mitred corner, so the panel's corner
  goes with the open zone (in the Flat Pattern a square notch at each
  corner). The miter and the `corner_gap` are not used; the rules' corner
  relief at flange corners is not cut there (a
  [Corner Relief](#sheet_corner_relief) feature on the two bends still is).
  Refused: a corner that is not two edges of one flat face whose bends
  leave it on either side of the corner (`Trim Walls to Bend needs a corner
  of two edges of one flat face whose bends leave the face on either side of
  the corner; choose another shape for that corner.`), a later step of a
  section (`A Trim Walls to Bend corner is for a flange with one bend on
  each edge; choose another shape for that corner.`), and the refusals of a
  flange on several edges.

The imports write these shapes. The `.ipt` import makes a flange on several
edges whose corner settings are its own (a relief shape the style's
settings have, a gap of its own) one flange with Diagonal corners and that
gap. The `.f3d` import of a flange on several edges whose edges meet end to
end (`core/import/docs/f3d-sheet-metal.md`): with the miter option, the
rule's round corner relief is the flange's `trim_to_bend` and a
[sheet_corner_relief](#sheet_corner_relief) of the two bends (the rules'
`round`, a disc of four thicknesses about the bends' centre lines'
crossing, developed through the face, both bends and both walls), the
rule's tear its `diagonal` with the default Corner Gap; without the miter
option and with the rule's trim to bend, one flange with
`trim_walls_to_bend` corners. Each was checked against the file's stored
body after the flange. The `.ipt` import reads the edges of a corner
round's or chamfer's edge set by their names together: where several names
of a set each fit the same edges, as many as there are such names, those
names name those edges (the two corners of a notch cut into a panel's end,
whose two pieces of that end keep one name; `core/ipt/src/naming.rs`,
`Naming::edge_set`).

Code: `core/model/src/sheet/folded/flange_edges.rs` (`corner_rules`,
`mitred`, `Diagonal` with `flat` and `across`, `square_limit`,
`tangent_line_limit`, `angle_limit`, `diagonal_end`, the trapezoid strip in
`edge_flange`, the square cut in `wall_cuts`), `core/model/src/sheet/folded/flange_refs.rs`,
`core/import-sheet/src/sheet.rs` (`sheet_flange`, `as_sheet_corners`,
`flange_corner_shape`, `unmitred_corner_shape`, `corner_relief_kind`).
Tests: `flange_edges_tests.rs` (the wall's square end and the bend's
stationary end of a reported tray's corner; an outward lip's bend end
against the limit's formula, an inward lip's straight line);
`cli.sheet_flange_diagonal_lips` (`tools/cli/tests/sheet_flange_diagonal_lips.json`,
OCCT: the tray with outward lips, 70634.7241 mm3 and Flat Pattern area
28164.0199 mm2); `cli.sheet_flange_trim_walls`
(`tools/cli/tests/sheet_flange_trim_walls.json`: the same tray with Trim
Walls to Bend, 43551.4376 mm3, Flat Pattern 17378.1635 mm2; another gap and
miter change nothing); `cli.sheet_flange_picks` (Trim to Bend on
round-relief rules against the default corner on tear-relief rules, Weld
Gap); the reference designs `cli.f3d_sheet_corner_round`,
`cli.f3d_sheet_corner_nomiter` (found by
content id in `MITCAD_F3D_MODELS`); the unit tests of `mitcad-import-sheet`;
`cli.sheet_ipt_brackets_reported` (reported brackets with their history,
no item left to fall back; skipped without their archives).

#### Flange: a lip against a wall across the edge's end

A `sheet_flange` on the far edge of an existing flange's wall (its curve
`g51`, the top of a tray's wall) makes a lip: a positive `angle` folds it
towards the wall's back, in over the tray where the wall was folded up from
the face, and a negative one (Flip) out. An end of a flange's edge where no
existing flange meets it across a bend, but where another flat wall of the
sheet stands across the edge's line (a lip folded in on a wall that runs
the whole edge meets the tray's end walls), is checked against that wall:
carried along the edge towards the end, the flange's cross-section (its
bend and wall, both surfaces and the middle) comes to the wall's near
surface inside the wall's outline (not on it) before it has gone past the
end, or already lies past that surface by no more than the bend's radius,
two thicknesses and the gap. The flange then ends `corner_gap` (the sheet's
thickness unless it has its own) short of that surface, as an end that
meets an existing flange across a bend does: its bend ends where it clears
the plane, its wall is cut on it, the wall it stands on is cut back to the
lip's tangent line beside the lip's end, and the other wall is never cut.
Walls the flange stays clear of, by however little, are left as they are,
so a lip on a mitred wall whose top ends short of the corner is built
plain.

A plain flange on one edge (no `profile`, `hem`, `offsets`, `width`, `run`,
`relieve_ends` or half open `corner`; not At Edge) that meets such a wall
is built the way a flange with a `corner_gap` is; `corner: open` is kept,
as its Inner Length is all it changes. Any other flange is not checked
against such walls. A lip that still passes into a wall (one long enough to
cross the tray) is refused naming the new flange's wall and the wall it
hits, and what to change ([walls that meet](#flange-walls-that-meet-other-walls)).
Test: CLI `sheet_flange_lip`.

#### Flange: sizes from picked geometry

A flange's sizes may come from picked geometry. The picks are references
(`features/geom_ref.rs`) read as the flange is evaluated, in the frame of
its (first) edge as the input sheet has it; the flange is then built as one
with those sizes typed, so a pick that moves (a construction plane's offset
edited, a face moved) moves the wall on the next recompute. The picks are
the flange's dependencies (`SheetFlangeDef::picked`). A flange with a
`hem`, a `corner` joint or a `profile` takes none: `A flange with a profile
sketch, a hem or a corner joint takes its sizes from them, not from picked
geometry; type its length, angle and width instead.`

- `length.to`: a vertex or point (the wall ends in the plane through it
  square to the wall), a straight edge square to the wall's direction (an
  edge along the flange's edge), or a plane or planar face (the wall ends
  where it reaches it). The end of the wall's outer surface lies on the
  pick, of its inner surface for `length.mode` `inner`; `length.value` is
  not used, the length the mode measures follows from the end. Refused in
  words: an edge that slants along the wall (`The edge the flange's length
  runs to slants along the wall; …`), a plane the wall runs parallel to
  (`The wall runs parallel to the plane its length runs to and never reaches
  it; …`), a pick at or behind the bend (`The geometry the flange's length
  runs to lies at the bend or behind it; …`).
- `angle_from`: a plane or planar face along the flange's edge. With `e`
  the edge's canonical direction, `m` outward and `n` the panel's front,
  the plane's normal `v` (a face's outward normal) takes `n`'s part: the
  wall's direction at angle 0 is `v × e` (the wall parallel to the plane),
  and the angle turns it towards `v`; the panel's own front face gives the
  angle from the panel. The flange's angle from the panel is
  `atan2((v × e)·n, (v × e)·m) + angle`, in (−180°, 180°]. Refused: a plane
  across the edge (`The face or plane the flange's angle is measured from
  does not run along the flange's edge …`), an angle that lays the wall flat
  in the panel's plane (`At this angle from the picked face or plane the
  wall would lie flat in the panel's …`).
- `width: {"type": "between", "from": <ref>, "to": <ref>, "root"?: <len>}`:
  each pick crosses the edge's line at one place (a point square to the
  edge, the place an edge comes nearest to it, the place a plane cuts it);
  the wall runs between the two as the `middle` width with `before` and
  `after` from the edge's middle would, so it may pass the edge's ends
  (`root` as there). Refused: two picks at one place (`The two picks the
  flange's width runs between cross its edge at one place; …`), an edge or
  plane along the flange's edge.
- `length.to_point`, `width.from_point`, `width.to_point` (left out: false):
  a derived part's mount frame (`{"mount": "F7:mount(end_b)"}`) is read as a
  point, its origin, but a joint origin (`"F23"`) as its plane, which a wall
  or an edge not square to it reaches at another place. With `true` the
  joint origin picked as `to` or `from` is read as a point, its origin.
  [Convert to Features](linked-designs.md#convert-to-features) sets it where
  a joint origin takes a frame's place, so that the flange keeps its length
  and width; a joint origin picked as such stays its plane.
  The Flange panel does not show it, and an edit keeps it while the pick
  stays. Of no effect on a face, a line or a point.

Code: `core/model/src/sheet/folded/flange_refs.rs`. Tests:
`core/model/src/sheet/folded/flange_refs_tests.rs` (`core.model`: the angle
from a plane, the length to a point, edge and plane in every length mode,
the width between picks, and their refusals),
`core/model-tests/sheet/src/sheet_options_tests.rs` (mock kernel: the
definitions saved and reopened, the picks as dependencies, the parameter
slots, refusals before geometry), and the OCCT fixture
`tools/cli/tests/sheet_flange_picks.json` (ctest `cli.sheet_flange_picks`:
the length To the plane z = 30 and then 40, the angle from a plane at 30
and then 45 degrees, the width between two planes against offsets and after
one moves, the refusals). Joint origins read as points:
`core/model-tests/links/src/convert_flange_frame_6945_tests.rs` (mock
kernel: the walls' lengths and widths before and after Convert to Features)
and the UI test `tools/ui-sheet-flange-beside-partial-test.sh` (an edit
keeps them so).

#### Flange: an edge in several pieces

A flange or contour flange that covers only part of a straight edge
(offsets, a width) trims the panel there and leaves the edge as free
stretches on its sides. The trim returns each stretch as a line of its own
with the source's piece number and the range 0 to 1, so `piece` and `range`
name all of them alike. A boundary reference then carries `at`, a point of
the panel's chart (the panel's own 2D coordinates, those of its sketch for
a Face) on the stretch:

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},
             "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"},
             "piece":0,"at":[5,2]},
 "angle":1.5707963267948966,"length":{"mode":"tangent","value":10},"position":"inside"}
```

- **Resolving.** Among the pieces the reference names (its own or by an
  inherited alias), the one whose span lies across from the point: a
  straight piece when the point's foot on its line falls between its ends
  (an edit that moves the line square to itself keeps it), a curved one
  when it passes within 1 µm of the point inside its range; a piece itself
  before one that inherited its alias, then the nearest across. So the
  stretch follows the contour flange's offsets, a relief that shortens it,
  regeneration and reopening. A reference without `at` resolves by its
  piece number.
- **Refusals.** No piece holds the point (another flange covers it, or the
  stretch is gone): "the selected piece of the sheet's edge is no longer
  there: select the edge again", also when another stretch of the edge is
  left: the reference is never moved to a neighbouring stretch. Several
  pieces and no point (a reference by piece number alone): "the selected
  edge of the sheet runs in several separate pieces: select the piece you
  mean in the view again".
- **Picks.** [sheet_reference](#sheet_reference) writes `at` only where
  the piece number alone leaves several.
- **Edits.** Flange, Contour Flange, Hem, Extend, Corner Seam and Rip keep
  the boundaries they loaded (`loadedBoundary` in
  `app/commands/SheetCommands.cpp`) and send them with the wall until it is
  picked again in the view, so an edit keeps its stretch.

Code: `core/model-base/src/sheet_charts.rs` (`BoundaryRef::at`),
`core/model/src/sheet/folded/mod.rs` (`boundary`, `held`, `holds`),
`core/model/src/sheet/pick.rs` (`boundary`, `picked_reference`,
`reference_kept`). Tests: `core/model/src/sheet/pick_tests.rs` (a pick on
either stretch, the number alone refused, a stored stretch through edits
and when gone, an edit's stored stretch, saving the point) and the CLI
fixture `cli.sheet_flange_beside_partial_flange`
(`tools/cli/ctests/sheet-flange-beside-partial-flange.cmake`: a Flange on
each stretch beside a contour flange with offsets, the refusals, the Flat
Pattern and an offsets edit, with the real kernel). The picks in the view and the edits through the Flange panel: the UI test
`tools/ui-sheet-flange-beside-partial-test.sh` (app/COMMANDS.md "Flange beside
a partial flange, picked in the view").

#### Flange: sizes in the view

The `preview` (and `edit_feature`'s) of a `sheet_flange` lists
`flange_sizes`: where the Flange panel draws each of its sizes as a
dimension in the view, named by the panel's input. Points and directions
are `[x, y, z]` (mm, unit vectors; the flange's component's coordinates),
each size drawn by the value the panel shows, so that the dimensions follow
the panel without a new query. On one edge:

- `angle`: `{origin, axis, reference}`, a ring on the bend's axis at the
  middle of the bend; the definition's `angle` turns `reference` (the
  panel's flat continuation across the edge, or the Angle From plane's)
  right-handed about `axis` (the edge's canonical direction) onto the
  wall's direction (`FlangeSizes::shown_angle`).
- `length`: `{origin, direction}` along the wall's side at the bend's start
  end: from where `length.mode` measures (the tangent line, the inner or
  outer virtual sharp, the plane touching the bend's outer surface; along
  the inner surface for `tangent` and `inner`, the outer one for `outer`
  and `outer_tangent`) to the wall's end. Only for one bend with its wall
  (no hem, profile or cross-section).
- `start`, `end` (with `offsets`): along the edge, from its start and its
  end towards the flange.
- `relief_width`, `relief_depth`: the bend relief beside the flange's
  start (else its end), the definition's own or the rules': its width
  across it on the bend's start line, away from the bend's end; its depth
  along its middle from the bend's start line on the face (the stationary
  tangent, where `position` puts it) into the panel to the relief's tip. A
  Round relief's half circle lies inside the depth: its center is half the
  width short of the tip. A Tear relief (`slit`) has neither.

A flange on several edges (and one on one edge that keeps a corner gap
short of a wall beside its end, built the same way) lists `angle` and
`length` only, at the first edge of its Edge list (`boundary`), as one
Angle and one Length apply to every edge: placed as for a flange on that
edge alone, its bend from where the wall's root starts to where it ends
there. Not listed for a hem or a flange on a Lofted Flange's sheet. Listed
also when the flange failed after its bend was placed, and kept in the
result store with the result. (A Contour Flange's sizes:
[sheet_contour_flange](#sheet_contour_flange).)

Code: `core/model/src/sheet/folded/flange_sizes.rs` (`flange_sizes`,
`FlangeSizes::shown_angle`), `flange_built` and `flange` in
`core/model/src/sheet/folded/bends.rs`, `edge_flange` in `flange_edges.rs`
(several edges), `FlangeSizes` in `core/model/src/features/sheet_folded.rs`,
`EvalContext::flange_sizes`, `Output::flange_sizes`,
`PreviewReport::flange_sizes`, `core/model/src/store.rs`; the app's
`flangeSizeHandle` (`app/commands/SheetCommands.cpp`). Tests:
`flange_sizes_tests.rs` (a reported flange: Inside at -90 degrees on a
3 mm sheet with a 1 mm radius, Inner Length 15, offsets 0 and 40, a Round
relief 12 x 25: the depth from 4 mm inside the edge to the tip 29 mm inside
it) and the UI test `tools/ui-sheet-flange-sizes-test.sh`. Several edges:
the CLI test `cli.sheet_flange_sizes_edges` (real kernel; the mock kernel
does no sheet trimming, so no mock preview of a flange lists its sizes: two
edges meeting at a corner, `angle` and `length` on the first as for the
flange on that edge alone, no offsets or relief, following a changed Length
and Angle).

#### Flange: on a Lofted Flange's sheet

A Flange or a Hem (`sheet_flange`, with or without `hem`) goes on a
straight edge of a [Lofted Flange](#sheet_lofted_flange)'s chart
(`boundary` a curve `g<1400000+>` of the lofted flange, a piece of the edge
after cuts) that lies on one flat facet:

```json
{"type":"sheet_flange","body":"F5.b0",
 "boundary":{"panel":{"feature":"F5","slot":0},"curve":{"type":"generated","feature":"F5","slot":1400001}},
 "angle":1.5707963267948966,"length":{"mode":"tangent","value":15},"position":"edge"}
```

The chart is laid in the facet's plane and the flange made as on a planar
panel; its setback and reliefs must stay on that facet (cut through the
thickness at right angles to it), so on a facet that narrows away from the
edge use `position: edge` or offsets. The bends and walls are built on a
strip of the facet along the edge, and what the body does not hold of them
(with the wedge where the transition's wall along the profile slants off
the square of the edge) is joined to it; the Flat Pattern (the lofted flange
the fixed panel) lays each flange flat beside its facet, its `bends` entries
with their allowance. Refused in words: an edge that is curved or not on one
flat facet, a flange on several edges or a run of edges, a half open
corner, a flange on the lofted flange's flanges, a setback or relief that
reaches past the folds beside the edge, a bend or wall that runs into the
transition, a fixed panel other than the lofted flange in the Flat Pattern.
Such a flange lists no `flange_sizes`.

Code: `core/model/src/sheet/folded/lofted_flange.rs`; `lofted::developed`
lays the flanges flat. Tests: `lofted_flange_tests.rs`,
`cli.sheet_lofted_flange_sheet_features` (a Flange on a facet's edge against
the facets plus its wall and bend's arc; an open Hem).

### sheet_bend

Bend joins two straight boundaries of sheet panels with a bend: two panels
of one body at a shared coplanar seam, two separate sheet bodies whose
ports are already placed, or two parallel panels of separate bodies by a
jog of two opposite bends (a double bend). It is an ordinary feature
(`add_feature`, `edit_feature`, parameters, preview, Undo, saved with the
design) and works on a valid sheet, as the other folded sheet features do
([Sheet-metal bodies](#sheet-metal-bodies)).

```json
{"type":"sheet_bend","body":"F3.b0","moving_body":"F5.b0",
 "stationary":{"panel":{"feature":"F3","slot":0},
               "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
 "moving":{"panel":{"feature":"F5","slot":0},
           "curve":{"type":"sketch","sketch":"F4","segment":"c4[c3,c1]"}},
 "angle":1.5707963267948966,"port_mode":"tangent_ports"}
```

```json
{"type":"sheet_bend","body":"F3.b0","moving_body":"F5.b0",
 "stationary":{"panel":{"feature":"F3","slot":0},
               "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
 "moving":{"panel":{"feature":"F5","slot":0},
           "curve":{"type":"sketch","sketch":"F4","segment":"c4[c3,c1]"}},
 "angle":0.7853981633974483,"port_mode":"double","fixed":"stationary"}
```

| Field | Meaning |
|---|---|
| `body` | The stationary sheet body. |
| `moving_body` | The moving sheet body; omitted: `body`. |
| `stationary`, `moving` | The two straight boundaries, in the boundary form `{panel, curve}` (with `piece`, `range`, `at` where needed), as `sheet_reference` answers a picked edge. |
| `angle` | The signed bend angle, nonzero and at most 180 degrees (`sheet bend angle must be nonzero and at most 180 degrees`); a double bend's at most 90 degrees. |
| `port_mode` | `virtual_sharp`, `tangent_ports` or `double`; omitted: resolved from the two bodies and saved. |
| `radius` | Overrides the rules' inside radius. |
| `relief` | A bend relief as a flange takes it, `slit` (Tear) included; it cuts nothing, as no end of a Bend's bend lies inside material. |
| `allowance` | The bend's own allowance in place of the rules': any of the [allowance methods](#allowance-methods), its slots under `allowance.`; a `crease_table` without rows picks the rules' rows in its own `direction` (and `flute`) ([A fold's own allowance](#a-folds-own-allowance)). |
| `fixed` | Double bend only: the boundary whose panel stays whole, `stationary` (default) or `moving`. |
| `shape` | Double bend only: `angle` (default), `fix_edges`, `degrees_45`, `degrees_90`, `full_radius`. |
| `extend` | Double bend only: `aligned` or `perpendicular`, for boundaries of different spans. |

`fixed`, `shape` and `extend` are refused without `port_mode` `double`
(`… Extend is chosen only for a double bend`).

**One body, `virtual_sharp`.** The bend inserts the finite allowance strip
at a full shared coplanar seam and moves the unique detachable branch.

**Separate bodies, `tangent_ports`.** Their already placed full-span ports
must agree with the requested radius, angle and material sides. Both
bodies must have the same owner and the same rules reference. Success keeps
the stationary body's id and consumes the moving body once; a failure keeps
both. Graph cycles, another path to the stationary domain, incompatible
ports or too little material fail. A Bend whose moving panel an earlier
bend already joins to the stationary panel (both halves of one bend) is
refused naming that earlier feature, as Fold refuses it
([sheet_fold](#sheet_fold)).

#### Bend: double bend

Port mode `double` joins two parallel panels of separate bodies by a jog:
two opposite bends of `|angle|` each (more than 0, at most 90 degrees,
inside radius `radius` or the rules') and a straight panel between them.
The two straight boundaries face each other (their panels' material on
either side, outward directions opposite), and their panels lie in
parallel planes `h` apart. The first bend starts on the `fixed` boundary,
whose panel keeps all its material, and turns towards the other panel's
plane. With the middle radius `rm = r + t/2` the straight between the
bends is `(h - 2 rm (1 - cos angle)) / sin angle` long and the second bend
ends `2 rm sin angle + straight cos angle` from the fixed boundary, where
the other panel is cut back to (through the bends seamed to it along the
cut, developed, as a flange's trim does).

The shapes (`shape`):

- `angle` (the default): two bends of the bend's `angle` and a straight
  between them; the panel that is not whole is cut back to where the second
  bend ends. A typed `angle` that leaves no straight is refused.
- `fix_edges`: both boundaries stay where they are and neither panel is
  cut back; the two bends' angle follows from how far apart the boundaries
  are, `h` across the panels and `g` along them: the straight between the
  bends is a common tangent of their middle circles through the point
  halfway between the boundaries, `(h/2 - rm) cos a - (g/2) sin a = -rm`
  (`fixed_edges_angle`). Refused when no angle of more than 0 and at most
  90 degrees with a straight of no negative length solves it (`… no double
  bend of at most 90 degrees reaches from one to the other …`).
- `degrees_45`, `degrees_90`: two bends of 45 or 90 degrees, `angle` not
  used.
- `full_radius`: two bends of 90 degrees with no straight between them,
  their inside radius `(h - t) / 2` (the bend's own `radius` not used);
  refused when the faces lie no more than the thickness apart.

A shape other than `angle` whose bends rise the whole distance leaves no
straight: the second bend then starts at the first one's moving tangent
line, as a hem's next bend does (no jog panel). `shape` is left out of a
saved definition when not used.

A moving body whose front surface lies on the other side of the stationary
body's takes the stationary body's front and back (its charts keep their
material coordinates); such a moving body with bends of its own is refused.
The jog's panel is `{feature, slot 0}`, its bends slots 0 and 1 of the
feature. Unfold, Refold and the Flat Pattern develop the jog like any other
bends.

Refused: a straight that would be zero or negative (the panels too close
for the bends), a second bend ending short of the other panel, panels in
one plane, and a jog between panels of one body (it would close a loop of
material, which the sheet model does not develop).

#### Bend: Extend of a double bend

The two boundaries of a double bend cover the same interval along the bend,
or, with `extend`, different but overlapping ones. Without `extend`,
different spans are refused (`The two edges of the double bend cover
different lengths along the bend. Choose Extend Aligned or Perpendicular
…`); boundaries that do not overlap are refused with or without it (`… do
not lie side by side along the bend …`). Boundaries of the same span build
the same with `extend` or without it.

With `extend`, at each end of the span (from the lower of the two
boundaries' starts to the higher of their ends) the face whose boundary
falls short is extended in its own plane to that end, so that both bends
run over the whole span. Each face may fall short at one end and the other
face at the other.

- **The extension** at an end (`sheet/folded/double_extend.rs`) runs from
  the span's end on the boundary's line to the boundary's end, along the
  face's own side there, and back along an added side from the span's end.
  The face's side there must be straight; a curved side, a side a bend or
  another domain is joined to, or a face that goes on along the bend line
  past its boundary's end is refused in words. `perpendicular`: the added
  side at right angles to the face's boundary. `aligned`: parallel to the
  side of the face that reaches that end (its side at that end of its
  boundary, straight and running away from the bend; else refused, `Extend
  Aligned follows the side of the longer face … choose Perpendicular.`).
  The added side runs as deep as the face's own side reaches back from the
  boundary and is closed across to it there; where the two sides meet
  sooner, the extension ends at their crossing (a triangle).
- **One sheet**: each extension is united with the face's chart through the
  thickness (`trim` `union`; its curves are the feature's generated curves
  60 to 63 and 64 to 67 on the fixed face, 70 to 73 and 74 to 77 on the cut
  face), after a check that it does not run into other material of the
  face's body (the kernel's interference query, as Extend's strip,
  `extend::runs_into`). The pieces then on the bend line are joined into
  one edge, the generated curve 68 (fixed face) or 78 (cut face), whose
  lineage keeps the pieces it replaces as aliases; the bend's seam takes it
  as one port. Unfold, Refold and the Flat Pattern develop the added
  material with the rest.
- **Order**: the fixed face is extended before the bends are built on it;
  the face that is cut back (shapes `angle`, `degrees_45`, `degrees_90`,
  `full_radius`) is cut first and extended at its cut boundary, where the
  second bend ends (with `fix_edges`, at its edge).
- The extension is recomputed with the faces: a face made wider or narrower
  along the bend moves the span, and the extension follows.

#### Bend: in the application and tests

The Bend panel's **Extend** row:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#a-double-bends-extend-in-the-bend-panel-mitcad3266).

Code: `folded::bends::bend`, `virtual_bend`, `positioned_bend`
(`core/model/src/sheet/folded/bends.rs`), `core/model/src/sheet/folded/double_extend.rs`.
Tests: `core/model/src/sheet/folded/double_extend_tests.rs` (`core.model`:
which face falls short at each end, edges not side by side refused, the
outlines Perpendicular, Aligned widening, Aligned meeting the face's side,
a face going on along the bend line refused),
`core/model-tests/sheet/src/sheet_options_tests.rs` (mock kernel: `extend`
read and written, refused on a single bend) and the OCCT fixture
`tools/cli/tests/sheet_double_bend_extend.json` (`cli.sheet_double_bend_extend`:
Perpendicular with the moving face shorter, the faces' widths changed by
parameters, each face short at one end, refused without Extend and with
the faces apart, Aligned along a trapezoid's sides and Perpendicular on
it; analytic volumes, extents and flat areas); for the shapes
`core/model/src/sheet/folded/flange_refs_tests.rs` (Fix Edges' angle and its
refusal), `sheet_options_tests.rs` (shapes saved and reopened, refusals
before geometry) and `tools/cli/tests/sheet_double_bend_shapes.json`
(`cli.sheet_double_bend_shapes`: 45 Degrees, 90 Degrees and Full Radius
with analytic volumes, the typed 90-degree angle refused, Fix Edges refused
with the edges level and then at 30 and 24.62 degrees as the moving sheet
moves, Full Radius of inside radius 3).

### sheet_fold

Fold bends a flat panel along a straight sketch line: the line's finite
interval divides the panel into stationary material, a finite allowance
strip and moving material. Board also folds along arcs:
[along a curved line](#sheet_fold-along-a-curved-line).

```json
{"type":"sheet_fold","body":"F3.b0","panel":{"feature":"F3","slot":0},
 "line":{"sketch":"F4","curve":"c1"},"stationary_side":"left",
 "angle":1.5707963267948966,"position":"bend_line",
 "relief":{"type":"round","width":2,"depth":3}}
```

| Field | Meaning |
|---|---|
| `body`, `panel` | The sheet body and its flat panel. |
| `line` | `{sketch, curve}`: a directed straight sketch line on the panel's front or back surface (on the back surface it lies across the thickness at the same place). |
| `chain` | The further curves of a line of several, ids of the same sketch ([along a curved line](#sheet_fold-along-a-curved-line)). |
| `stationary_side` | `left` or `right` of the directed line, always given. |
| `angle` | The signed angle, nonzero and at most 180 degrees. |
| `position` | Where the bend lies against the line: `inside`, `outside`, `bend_line` (default), `edge` (the bend starts at the line), `side_tangent`, as a flange's position ([sheet_flange](#sheet_flange)); `bend_end`: the bend ends at the line and starts its whole allowance before it, so the moving side beyond the line keeps its length. |
| `radius` | Overrides the rules' inside radius. |
| `relief` | The bend relief at an end of the line inside material, as a flange takes it (`slit` for Tear included); omitted: the rules' `bend_relief`. |
| `allowance` | The fold's own allowance in place of the rules': any of the [allowance methods](#allowance-methods), its slots under `allowance.`; a `crease_table` without rows picks the rules' rows in its own `direction` (and `flute`) ([A fold's own allowance](#a-folds-own-allowance)). With `kerf_bend` the fold is a living hinge ([Kerf bends](#kerf-bends-living-hinges)): K 0.5, a least radius from the slit lattice, refused below it. |

Bends already connected to the panel move rigidly with their branch; their
sign, radius and material parity stay as they are.

**Holes and windows.** The line may cross holes and cut windows of the
panel: the bend's two lines then run through material in stretches, each
stretch its own piece of the generated curve (numbered along the bend's
axis) with a seam of its own, and the bend's strip keeps the openings.

**Oblique edges and lines past the outline.** The line may cross edges at
angles other than 90 degrees, or run past the outline: the bend's strip is
bounded by the outline (the crossed edges continued across the strip), so
its two tangent lines can end at different places along the line, and each
seam covers the part of its line that has material. A seam that still
cannot pair is refused with the bend's name and the boundary curve where
the two sides of the seam part.

#### Fold: the ends of the line

- **An end inside material** gets the bend relief.
- **An end on the outline or past it** gets no relief. Where material of
  the panel lies within the bend's reach past that end (an edge oblique to
  the line, such as a line drawn exactly from edge to edge of a trapezoid),
  the bend runs on past the end as far as the outline closes across it (the
  end's own oblique or kinked edges, such as a wall's side running on past
  a corner notch), so that side folds whole and its edges stay straight
  across the strip. Where material comes into the bend's reach again
  further on (another wall of the blank beyond a notch), the bend's extent
  stops halfway between; that material is not cut.
- Where the material within the bend's reach runs on past the end and meets
  material across the line's continuation before the outline closes (a wall
  beside a slot past the end, a notch narrower than the bend), the bend ends
  at the end of the line, torn from that material by a slit the Tear
  clearance (0.00001 mm) wide across the bend, from that clearance behind
  its start line, as a Tear relief is.
- Past the bend's extent, material goes with the side it is joined to: with
  the moving panel when it reaches the bend's moving tangent line through
  material past the end, otherwise with the stationary panel. A seam of an
  earlier bend there goes with the material it lies on. Moving material
  that also runs on around the end into the stationary side is refused:
  `Past an end of the Bend Line, the material on its moving side runs on
  around the end into its fixed side, so the two sides cannot fold apart.
  Cut a relief from the end of the line to the outline, or draw the line to
  where the sides part.`

The Flat Pattern of such a fold is the outline it was folded from, less
the slits' Tear clearance.

#### Fold: refusals

- A line with no material of the panel beside it on one side anywhere along
  it (drawn along an edge of the face, such as the seam between two regions
  of a Face that the bend lines divide, or outside the face) is refused
  before anything is cut: `The Bend Line runs along an edge of the face or
  outside it: the face has no material on the line's fixed side to stay in
  place. ...` (or `moving side to fold`), with the advice to draw the line
  across the face (a Face made from the outline without its bend lines) or
  to bend along that edge with Bend.
- An earlier bend's seam on the panel that lies past the fold's near
  tangent along the line's extent (or an inside end's relief) is refused:
  `fold strip crosses an existing tangent port`. A seam wholly beside that
  extent, past the line's ends where the fold cuts nothing out, stays on
  the panel it is on (a folder blank's flaps fold one by one, beside each
  other's seams).
- A fold whose two sides an earlier bend also joins (a first fold whose
  line crossed both arms of a U- or V-shaped panel, then a fold between the
  arms) cannot turn one half of that bend and keep the other: it is refused
  naming the earlier feature as the browser shows it and what to do
  instead, e.g. `This fold would also have to bend SheetFold1, whose bend
  joins both sides of the fold line. Fold here before SheetFold1, or make
  SheetFold1 with a separate line on each side.`
- A line ending inside material whose end relief would reach the seam of a
  bend with the panel (a line along a neighbour's bend start, ending closer
  to its Tear slit than the relief is wide) is refused before anything is
  cut: `the fold's bend relief at an end of its line reaches into a bend
  beside that end: a fold line that stops further from that bend, or a
  narrower relief, leaves the bend whole`.

Code: `fold_panel`, `relief_meets_seam` in
`core/model/src/sheet/folded/bends.rs`;
`core/model/src/sheet/folded/fold_ends.rs` (`run_on`, `moving_tool`,
`keep_moving`, `no_material_beside`). Tests: `cli.sheet_fold_beside_port`
(flaps folded beside each other's seams), `cli.sheet_fold_bend_ends` (a
blank of three walls with a corner notch and a slot, folded along its
three lines, its Flat Pattern the blank),
`cli.sheet_tear_relief_fold` (a Fold ending inside material with Tear),
`cli.sheet_relief_beside_tear_bend`
(a Fold along an Inside flange's bend start refused 1 mm short of its slit
and built 3 mm short), `reliefs_beside_a_tear_relieved_bend_meet_its_seam`
(`bends.rs`, no kernel) and the unit tests in
`core/model/src/sheet/folded/fold_ends_tests.rs`.

### sheet_extend

Extend moves a straight free edge of a flat panel of a sheet outward in the
panel's plane by `distance`, square to the edge. The strip between the edge
and its moved place is the panel's own material through the sheet's
thickness: the body stays one sheet, and a panel of the same plane the
strip meets becomes one material with it (as material a Join adds between
walls side by side).

```json
{"type": "sheet_extend", "body": "F3.b0",
 "boundary": {"panel": {"feature": "F3", "slot": 0},
              "curve": {"type": "sketch", "sketch": "F2", "segment": "c3[c2,c4]"}},
 "distance": 5}
```

- `boundary` names the edge as a flange's does (the `sheet_reference`
  answer of a picked wall or edge: `panel`, `curve`, and `piece` where the
  curve has several); `distance` is a value above zero (an expression or a
  parameter, editable).
- The strip's curves are generated curves of the Extend: `/0` along the
  old edge (inside the united panel), `/1` the side at the edge's start,
  `/2` the moved edge, `/3` the side at its end. A Flange, Hem or another
  Extend on the moved edge names `{"type": "generated", "feature":
  "<Extend>", "slot": 2}`; the Flat Pattern develops the strip with the
  panel.
- Refused in words: an edge of a panel that is not flat (`only an edge of a
  flat face of the sheet can be extended`), a curved edge (`… this edge is
  curved`), the edge where a bend starts (`this edge is where a bend
  starts; only a free edge of a flat face can be extended`), and a strip
  that would overlap material of the body, its own panel's across a notch
  or a wall or bend in its way (`the extended edge would run into other
  material of the sheet; extend it by less, or pick another edge`; the
  strip alone, built as the sheet builds its panels, against the body with
  `Kernel::interferences`).
- A pattern or mirror of an Extend repeats its material change as for other
  sheet features.

Code: `core/model/src/features/sheet_extend.rs`,
`core/model/src/sheet/folded/extend.rs`; the application's
`app/commands/SheetCommands.cpp` (`sheetExtendCommand`). Tests (OCCT,
`tools/cli/tests/`): `cli.sheet_extend` (an edge of a flat sheet extended,
the Flat Pattern, a flange on the moved edge, the distance edited, a curved
edge refused), `cli.sheet_extend_folded` (a flange's wall extended and
flanged again, the Flat Pattern of both bends, the distance edited, the
edge where a bend starts refused), `cli.sheet_extend_overlap` (an edge of a
U that would run into its other arm refused); the UI's
`tools/ui-sheet-extend-test.sh`.

### sheet_corner_relief

Corner Relief relieves the junction of two bends.

```json
{"type":"sheet_corner_relief","body":"F3.b0",
 "bends":[{"feature":"F4","slot":0},{"feature":"F5","slot":0}],
 "relief":{"type":"round","width":6,"depth":2}}
```

| Field | Meaning |
|---|---|
| `body` | The sheet body. |
| `bends` | The two bends whose junction is relieved. |
| `panel` | The panel held while the junction is developed: one both bends leave, needed only when they share several; without a common panel, one joining either bend (default: the panel next to the first bend on the seam path to the second). |
| `relief` | Overrides the rules' `corner_relief`: `round`, `rectangular` or `tear`. |

The junction is found with a panel held and the bends developed into its
plane: the panel both bends leave. Bends that leave no common panel (their
panels meet through planar seams, other panels or bends) are developed
together with every bend on the seam path between them, holding the panel
next to the first bend on the shortest such path, or `panel`, which must
then join one of the two bends ("joins neither" otherwise). `s` measures
the distance from the tangent line through which the development reaches a
bend (the one on the common panel) into its strip; the `s = 0` lines meet
at the junction `J0` and the centrelines (`s = BA/2`) at `C`, which does
not depend on that choice. The relief is cut from all material in the
panel's developed plane exactly as `sheet_cut` does, then the input
configuration returns.

| `type` | Removed region |
|---|---|
| `round` | disc of diameter `width` centred at `C` |
| `rectangular` | the crossing of two bands of width `width` centred on the two centrelines: for perpendicular bends the square of side `width` centred at `C` with sides along both bends' developed directions, otherwise the parallelogram with sides parallel to both bend lines and `width` across each strip (area `width^2 / sin(angle)`) |
| `tear` | exactly the crossing zone `0 <= s1 <= BA1`, `0 <= s2 <= BA2`, the minimum separation of the two bend zones; no size |

`depth` is used by bend reliefs only. A corner relief is never `slit`:
`A corner relief is Rectangular, Round or Tear: the slit of a bend relief's
Tear does not relieve a corner.` Relief curves are generated curves of the
feature (`F<relief>/g<k>`) and keep that provenance through later cuts,
Unfold and Refold.

Refused: parallel bends (no junction), bends not connected through
registered seams, a relief that removes a whole panel or strip (the flange
is too short for it) or disconnects the sheet, and one reaching a seam of a
third, folded bend. A relief that removes nothing warns `the corner relief
removes no material at the junction`.

#### Corner Relief: the rules' relief at flange corners

A `sheet_flange` whose bend meets another bend at a corner cuts the rules'
`corner_relief` there itself, in the face both bends leave, developed as
`sheet_corner_relief` develops it. The corners are:

- a flange on the next edge of a corner from an earlier one: its trim cuts
  the earlier bend back to its own tangent line, and the two bends' seams
  on the face end at the same point (any bend of the sheet whose seam on
  the face ends where the flange's bend's seam ends, the two not parallel);
- the corners between the edges of a flange on several edges (not a corner
  across a recorded gap, whose bends leave no common face), and where one
  of its bends meets another flange's bend in the same way.

Such a corner leaves the bends' crossing zone open: the earlier bend ends
at the later bend's tangent line and the later bend runs to the earlier
one's. A flange on several edges opens its corners the same way: at a
corner between two of its edges on one face, each bend runs on to the
other bend's tangent line rather than ending where it clears the corner's
bisecting plane (half the Corner Gap off it), as far as its wall covers it
(with a Corner Gap above `sqrt2 r` at a square corner the wall's root ends
first, and the bend with it). The walls keep their miters and gaps. A
reflex corner of the face, a bend past a half turn, or a corner where the
other tangent line would end the bend sooner keep the bisecting plane's
end.

The relief at a flange corner is measured from `J0`, where the two tangent
lines on the face meet (the inner corner of the crossing zone), outward,
not centred at `C` inside a zone that holds no material:

| `type` | At a flange corner |
|---|---|
| `tear` | nothing more: the two bends meet at `J0` |
| `rectangular` | the crossing zone grown by `width` toward the face, `-width <= s1 <= BA1`, `-width <= s2 <= BA2`: each bend ends `width` short of the other's tangent line, and the face loses a square of side `width` at its corner (a parallelogram at an oblique corner), `width^2 + width (BA1 + BA2)` at a square corner |
| `round` | a disc of diameter `width` centred at `J0`: a quarter of it from the face's corner and the end of each bend beside it, `3 pi width^2 / 16` at a square corner while `width / 2 <= BA` |

Every width cuts, the narrower ones too, so the three types differ at every
corner: against Tear, a square corner loses `width^2 + width (BA1 + BA2)`
of flat area for Rectangular and `3 pi width^2 / 16` for Round. The relief
follows rule edits on recompute. The Corner Relief feature's own shapes are
those centred at `C` (above).

The relief is not cut:

- when the rules' `flange_corner_relief` is not true
  ([sheet_rules](#sheet_rules));
- when the rules' `process` is not metal;
- by a flange with a `relief` of its own, or at a bend whose flange, bend
  or fold has one (those corners stay as they are);
- at a corner whose two bends a `sheet_corner_relief` names: that feature
  relieves the corner instead. The flange reads the definitions of the
  Corner Relief features that name its bends (they come later in the
  timeline), so adding, editing, suppressing or deleting one evaluates the
  flange again. A flange on several edges does not open that corner
  either: its bends end at the bisecting plane there;
- at a reflex corner of the face (the bends run on past each other's
  tangent lines).

Its outline is the flange's generated curves `g90` to `g93` of its first
corner, `g190` on for the next. A relief that removes a whole face, bend
or wall, or that reaches a seam of a third folded bend, makes the flange
fail: `… The Corner Relief of the sheet rules does not fit at this flange's
corner: make Corner Relief Width smaller, or give the flange a relief of
its own`. Imported designs set `flange_corner_relief` to false and keep the
file's corners.

The same corner relief is cut where a Corner Seam's trimmed bend meets a
bend of the other wall ([sheet_corner_seam](#sheet_corner_seam)).

Code: `core/model/src/features/sheet_relief.rs`,
`core/model/src/sheet/folded/relief.rs` (`corner_relief_tools`,
`relief_region`, `too_wide`).

### sheet_corner_chamfer

Corner Chamfer bevels corners of a sheet's panels through the thickness, in
the developed outline; `sheet_corner_round` (Corner Round) takes the same
corners and rounds them with `radius` instead of `distances`.

```json
{"type":"sheet_corner_chamfer","body":"F3.b0",
 "corners":[{"panel":{"feature":"F3","slot":0},
   "incoming":{"type":"sketch","sketch":"F2","segment":"c1[c4,c2]"},
   "outgoing":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}}],
 "distances":{"first":2,"second":3}}
```

- **Corners.** Each corner is `{panel, incoming, outgoing}`: two boundaries
  that follow the directed material contour and meet at one vertex
  (`sheet_corner_edges` and `sheet_reference` answer them for picked
  edges). Optional `incoming_piece` / `outgoing_piece` disambiguate source
  pieces. All corners of one feature are found on its input sheet.
- **Sizes.** `distances` is `{"first", "second"}` or `{"first", "angle"}`,
  exactly one of `second` and `angle`. `first` measures away from the
  vertex along `incoming`, `second` along `outgoing`. With `angle` (slot
  `distances.angle`) the bevel leaves the incoming boundary `first` from
  the vertex at that angle; at a corner whose boundaries leave it `beta`
  apart the distance along the outgoing boundary is `first sin(angle) /
  sin(angle + beta)` (`corners::chamfer_second`). The angle must be more
  than 0 (`A corner chamfer's angle must be more than 0 degrees.`) and stay
  under 180 degrees with `beta` (`The chamfer's angle is too large for this
  corner: with the corner's own angle it must stay under 180 degrees.`).
  A round's `radius` must be above 0 (`sheet corner radius must be
  positive`).
- **Boundaries.** A chamfer needs two straight boundaries. A round also
  takes a straight side and an arc of a circle (a round notch meeting a
  panel's straight end): the round's circle is tangent to the straight side
  within it and to the arc's circle within the arc, in the smaller angle
  the two leave the corner at (outside the arc's circle where the material
  lies outside it, inside where it lies inside); refused where no single
  such circle fits (`sheet corner exceeds its adjacent material
  boundaries`). A corner may take a whole adjacent boundary, to
  its far vertex; a longer one is refused, unless the contour continues on
  an arc beyond it: then a round takes that side whole and is tangent to
  the arc.
- **Material.** Convex corners remove material; concave hole corners add
  the bounded wedge and reduce the void. Oversized, degenerate or ambiguous
  corners fail.
- **A corner beside a bend**, where one boundary is the panel's tangent
  line to a bend (a wall's side or a face's side meeting the bend line at
  another angle than 90 degrees), is a corner of the developed outline: the
  bend is opened into the panel's plane, the corner is the one between the
  panel's other boundary and the bend's side, and the round or bevel is
  removed from every chart in that plane as `sheet_cut` removes regions;
  the bend then folds again. The bend's side (and the side of the panel
  beyond the bend, where it runs on in line) is trimmed with the panel's,
  and the Flat Pattern has the rounded outline. Refused in words when it is
  larger than that straight side allows (`The corner beside the bend is
  larger than the bend's straight side allows; make it smaller.`), for an
  inside corner (it would add material across the bend), between two bends
  (Corner Relief's), where the bend's side is not straight there, and where
  it would remove a whole wall or bend. Other tangent-port corners (a seam
  between coplanar panels) are refused. A round there whose other side is
  an arc is tangent to the bend's side and to the arc. A side
  square to the bend line runs on straight into the bend's side, so the
  flat outline has no corner there: refused in words.
- **A corner at a bend's end**, where the panel's side runs
  on along the bend line past the end of a bend over part of the edge (a
  Flange at Edge with offsets; a Tear's slit between them, whose corners
  are this corner), is the inside corner of the developed outline between
  that side and the bend's side. Its round or bevel adds material to the
  bend beyond its end and joins it to the panel's side over the stretch the
  round takes (the slit there closed), as a `sheet_cut` across the bend
  with a rounded corner leaves it; the Flat Pattern has it. Refused in
  words when it takes more than the panel's side or the bend's side allows.
- **Refusals** are worded with the feature's name, what limits the corner
  and what to change (`Corner Round1 cannot round a corner of the sheet
  through its thickness: the round is larger than the sides of the corner
  allow; make it smaller.`), as an ordinary Fillet's on sheet corners.
- Saved `corner_slots` keep removed selections as tombstones, so reordering
  or adding a corner again does not change its provenance.

An ordinary Fillet or Chamfer on a sheet's thickness edges at panel corners
rounds or bevels them the same way
([Fillet and Chamfer on sheet corners away from bends](dress-ups.md#sheet-corners-away-from-bends)).

Code: `core/model/src/features/sheet_folded.rs` (definitions),
`core/model/src/sheet/folded/corners.rs` (`chamfer_second`,
`round_line_arc`). Tests: `core/model/src/sheet/folded/flange_refs_tests.rs`
(the chamfer's second distance and its refusal),
`core/model-tests/sheet/src/sheet_options_tests.rs`,
`tools/cli/tests/sheet_flange_picks.json` (`cli.sheet_flange_picks`: the
chamfer by distance and angle).

### sheet_corner_seam

Corner Seam joins two flat walls of a sheet that meet, or nearly meet, at a
corner. It works on any existing sheet, made by the Sheet Parts commands or
by Convert to Sheet Metal, and edits the flat faces' material (their
charts), as Sheet Cut to a plane does: the walls are cut square to their
surfaces, the body stays one sheet, and the Flat Pattern, Unfold and later
features see the changed outlines
([docs/sheet-metal.md](../../../../docs/sheet-metal.md#corner-seam-and-rip-mitcad3123)).

```json
{"type": "sheet_corner_seam", "body": "F3.b0",
 "edges": [{"panel": {"feature": "F4", "slot": 0}, "curve": {"type": "generated", "feature": "F4", "slot": 52}},
           {"panel": {"feature": "F7", "slot": 0}, "curve": {"type": "generated", "feature": "F7", "slot": 50}}],
 "seam": "overlap", "gap": 0.5, "extend": true}
```

- `edges` names one straight boundary of each wall (the boundary form a
  Flange takes, from `sheet_reference`): the ends of the two walls that
  face each other, the first wall first. The corner's line is where the
  planes of the walls' outside surfaces (each wall's surface away from the
  other wall) meet.
- `seam` (default `symmetric`): `symmetric`, neither wall runs over the
  other and each ends the gap short of the other wall's inside surface;
  `overlap`, the first wall runs on over the second's end to its outside
  surface and the second ends the gap short of the first's inside surface;
  `reverse_overlap`, the second runs over the first; `miter`, both end on
  the plane bisecting the corner (45 degrees at a right angle), half the
  gap off it each way, as Flange's Bisect mitre.
- `gap` (mm, not negative; default the sheet's thickness). An overlap needs
  a gap above 0 (walls that touch over a face make no sound solid).
- `extend` (default false, Extend Corner): each wall first runs on, its
  picked end swept towards the corner's line square to it in the wall's
  plane, past the seam, and is then cut back to it. Without it a wall that
  ends short of the seam is left as it is, with the warning `a wall ends
  short of the seam, so the corner is wider than the gap; turn on Extend
  Corner …`. On a sloped wall (a flange wall's end against a contour
  flange's sloped end) the corner's line runs along the slope, so Extend
  Corner adds a four-sided piece whose sides leave the end's corners square
  to that line, and the other wall's end stays the gap short of the wall.
- The corner gap is recorded in the sheet's state (`gaps` of `sheet_state`,
  as a rip of Convert to Sheet Metal), so a later flange on several edges
  mitres its walls across it and the Flat Pattern holds it.

**Over bends.** A seam whose cut reaches a wall's bend (the seam between the
wall and the bend, e.g. a Symmetric gap or an Overlap gap wider than the
walls' clearance at the corner, or flanges whose bends run on to the
corner) trims the bend with the wall: the bend is developed into the
wall's plane, as a Sheet Cut across bends does, and the wall's cut line
runs on straight across it to its far tangent line, so the face the bend
leaves keeps all its material and the seam between that face and the bend
ends where the bend ends (the rest of the face's edge becomes a free edge).
Where a trimmed bend meets a bend of the other wall at a corner of the face
they both leave, the rules' corner relief is cut there, as a flange cuts it
at its corners ([sheet_corner_relief](#sheet_corner_relief): only when the
rules relieve flange corners, neither bend's feature has a relief of its
own, and the relief is Rectangular or Round). Two Flanges' bends keep the
relief the later Flange cut where its bend met the earlier one: it lies at
the same place, which the trim does not move. The Flat Pattern holds the
trimmed bends. The corner relief at the walls' bends otherwise stays as
their flanges cut it by the rules.

**Refused in words**, the walls painted: both edges on one wall (when the
feature is added), a wall that is not flat or an end that is not straight,
parallel walls, an edge that is not the end of its wall facing the other
wall, walls that run side by side for an overlap or a symmetric seam, a
seam that would remove a wall whole, a seam that would cut across where a
wall joins a flat face beside it in its plane, one through a bend that is
not round, one that would remove a wall's whole bend (`make the gap
smaller`), and a corner relief that does not fit.

The panels: [app/COMMANDS.md](../../../../app/COMMANDS-3.md#corner-seam-and-rip-mitcad3123),
[over bends](../../../../app/COMMANDS-3.md#corner-seam-over-bends-and-rip-at-a-picked-point-mitcad3378).

Code: `core/model/src/features/sheet_seam.rs` (definitions),
`core/model/src/sheet/folded/seam.rs` (`corner_seam`, `across_bends`: the
bend trim and the corner relief). Tests:
`core/model/src/sheet/folded/seam_tests.rs` (the corner of two walls and
where each seam type ends them, the sweep, the cut clipped at a bend's far
tangent line), `core/model-tests/sheet/src/sheet_seam_tests.rs` (mock
kernel: inputs, refusals, round trip), `cli.sheet_corner_seam`
(`tools/cli/tests/sheet_corner_seam.json`; an Overlap whose second wall's
cut trims its bend, the volume and the Flat Pattern),
`cli.sheet_corner_seam_bend_relief` and `cli.sheet_corner_seam_contour_relief`
(the same corner with bends made by Bends with tangent ports, and by
Contour Flanges of one line, the later of which cuts the relief itself;
each also with either bend's feature given a relief of its own, which
keeps the corner), `cli.sheet_corner_seam_sloped_wall` (a flange wall's
end against a 30-degree contour flange's end, Overlap 2 with Extend
Corner: 451.48 mm³ gained, the moved end 14 x 2 on the contour flange's
outside surface, the gap recorded, the Flat Pattern valid).

### sheet_rip

Rip cuts a slit `gap` wide (default the sheet's thickness, above 0) through
the flat face `panel`, square to its surfaces. Like Corner Seam it edits the
flat faces' charts on any existing sheet; the bends are not touched.

```json
{"type": "sheet_rip", "body": "F3.b0", "panel": {"feature": "F6", "slot": 0},
 "mode": "face_extents", "line": {"sketch": "F9", "curve": "c1"}, "gap": 1}
{"type": "sheet_rip", "body": "F3.b0", "panel": {"feature": "F3", "slot": 0}, "mode": "single_point",
 "edge": {"panel": {"feature": "F3", "slot": 0}, "curve": {"type": "sketch", "sketch": "F2", "segment": "c2[c1,c3]"}},
 "offset": 0}
{"type": "sheet_rip", "body": "F22.b0", "panel": {"feature": "F22", "slot": 0}, "mode": "single_point",
 "edge": {"panel": {"feature": "F22", "slot": 0}, "curve": {"type": "sketch", "sketch": "F21", "segment": "c11[c10,c12]"}},
 "point": {"sketch": "F23", "point": "p1"}, "gap": 1}
{"type": "sheet_rip", "body": "F22.b0", "panel": {"feature": "F22", "slot": 0}, "mode": "single_point",
 "edge": {"panel": {"feature": "F22", "slot": 0}, "curve": {"type": "sketch", "sketch": "F21", "segment": "c11[c10,c12]"}},
 "at": 0.3}
```

Modes (`mode`):

- `face_extents`: along the straight sketch line `line` (`{sketch, curve}`,
  as Fold's) on one of the face's surfaces, across the face's whole extent;
- `point_to_point`: between the line's two ends; an end on the face's
  outline (or off it) runs out through the outline, an end inside the
  material ends square there, so the rip opens only that part;
- `single_point`: from a point of the face's straight boundary `edge`,
  square to the edge, across the face. The point is:
  - `point`: a vertex, a sketch point or a construction point (any point
    reference, [References to geometry](core.md#references-to-geometry)),
    taken square onto the edge's line in the face's plane; the rip runs
    through that place and follows it when the model changes;
  - `at`: a point picked on the edge itself, how far along the edge it lies,
    0 at its start and 1 at its end as the face's outline runs, so it keeps
    its place on the edge when the edge changes length (`sheet_reference`
    on a wall picked with `at` answers it as `along`);
  - neither: the edge's middle.

  `offset` (mm) moves the rip along the edge from that point, positive
  towards the end the outline runs to.

Flat faces between the same two surfaces that the face touches (no port
joins them) are ripped with it, each in its own chart, so a rip along the
line where they meet leaves the gap between them. A Single Point rip runs
across its face, so it parts the face; the sheet must stay one piece
through other faces (a face with a hole ripped from the hole's edge parts
only one strip). A rip on a closing flange's wall beside the wall its Open
corner ends on (`corner: "open"`) cuts the closed section free there, and
it then unfolds as an open one; the two sides of such a closed section
only touch where its lid ends on the wall, with no seam, so a rip across
its base would leave two pieces that touch, which the sheet refuses.

Refused when the definition is checked: `point` and `at` together (`starts
from one point`), `at` outside 0 to 1, a point reference that names nothing
or no point, and `point` or `at` on a rip along a sketch line. Refused in
words when the rip is computed: a line that is not on a surface of the
face, a point off its edge or so near an end that the rip would not fit, a
rip that would cut into a bend or a registered seam of the face to the rest
of the sheet, one that would remove a face whole or does not reach its
material, and one that would cut the sheet in two (`the rip disconnects the
sheet into 2 pieces`).

The panels: [app/COMMANDS.md](../../../../app/COMMANDS-3.md#corner-seam-and-rip-mitcad3123),
[the picked point](../../../../app/COMMANDS-3.md#corner-seam-over-bends-and-rip-at-a-picked-point-mitcad3378).

Code: `core/model/src/features/sheet_seam.rs` (definitions),
`core/model/src/sheet/folded/seam.rs` (`rip_line`: the rip's point),
`core/model/src/sheet/pick.rs` (`along`, `line`). Tests: the unit tests of
`seam.rs` (the rip's slot) and `pick.rs` (`along`),
`core/model-tests/sheet/src/sheet_seam_tests.rs` (inputs, the point's
inputs and refusals, round trip), `cli.sheet_rip`
(`tools/cli/tests/sheet_rip.json`; a Single Point rip from a hole's edge of
a frame at a sketch point, following it when it moves, one too near the
edge's end refused, and one at a place on the edge).

### sheet_contour

Contour Flange without an edge: a new sheet bent along an open chain of
sketch lines. The Contour Flange command (Sheet Parts › Create, after Flange)
makes a `sheet_contour` when no edge is picked; on an edge of an existing
sheet the same section is a [sheet_contour_flange](#sheet_contour_flange) on
that sheet. It has `add_feature` and `edit_feature`, ordinary parameters,
preview, Undo and persistence. Its rules are taken as a Face takes them
([sheet_face](#sheet_face)): a `sheet_rules` uid, or the rules' definition
inline (a `sheet_rules` feature is added just before it in the same undo
step). The geometry and its conventions are in
[docs/sheet-metal.md](../../../../docs/sheet-metal.md#implementation-notes-mitcad461).

```json
{"type":"sheet_contour","rules":"F1","sketch":"F2","curves":["c1","c4","c6"],
 "width":50,"side":"right","reverse":false,"radius":3}
{"type":"sheet_contour","rules":"F1","sketch":"F2","curves":["c1","c4","c6","c9"],
 "width":30,"width2":10,"side":"center","new_component":true}
```

| Field | Meaning |
|---|---|
| `rules` | The `sheet_rules` feature (or its definition inline, above). |
| `sketch`, `curves` | Sketch lines joined end to end, in the order the chain runs: the first line runs away from the second; a single line runs from its start. A line touching none of the chain before it starts a further chain (below). An arc between two lines is the bend there ([Arcs in a Contour Flange's chain](#arcs-in-a-contour-flanges-chain)). |
| `width` | The sheet's extent along the sketch's normal (against it with `reverse`); with `symmetric`, its whole width. Above 0. |
| `side` | `right` (the default) or `left` of travel, seen from the sketch's front: the material's side of the chain; `center`: the lines are the sheet's middle (below). |
| `reverse` | The width runs against the sketch's normal (with `width2`, both widths turn). |
| `radius` | The bends' inside radius for this feature only (default: the rules'; the rules keep theirs). Above 0. |
| `width2` | Two Sides: the sheet also runs that far on the other side of the sketch plane, against `width`'s way; 0 or more. |
| `symmetric` | Symmetric: `width` is the whole width, split evenly about the sketch plane. Not with `width2`. |
| `new_component` | New Component (below). |
| `length`, `lines` | Measured: what the lines' lengths are, virtual sharp to virtual sharp or the finished straights ([Contour Flange by Tangent Length](#contour-flange-by-tangent-length)). |

The chain is the sheet's surface on the rules' reference side, the material
on `side` of it. Every corner is the virtual sharp of a bend of `radius`. The
new body is `<feature>.b0`; panel `i` is the straight part of line `i` (slot
`i`, its curves `g<50+100i>` to `g<53+100i>`, `51` at its far end), bend `i`
(slot `i`) joins panels `i` and `i+1`.

- **Centred** (`side: "center"`): half the thickness on each side of the
  lines. The sheet is built from the lines moved half the thickness to the
  left of travel (each line moved square to itself, the corners where the
  moved lines meet) with the material on their right, so its bends, setbacks
  and Flat Pattern are those of that surface.
- **Several chains.** Each chain is a sheet body of its own: chain `k` (from
  0) is `<feature>.b<k>`, its panels and bends in the slots from `1000k`
  (panel `i` of chain `k` is slot `1000k + i`, its curves `g<50+100s>` to
  `g<53+100s>` for its slot `s`).
- **New Component** (`new_component`): the sheet bodies go into a new
  component placed in the feature's own, as an Extrude's New Component; the
  rules and the sketch stay where they are. The bodies' sheet states go with
  them (their owner is the new component) and keep naming the rules, which a
  sheet feature reads wherever they are. A Flange, a Hem or another sheet
  feature on such a body is added in the new component (`add_feature`'s
  `component`; the application's Flange and Hem activate that component on
  the pick), as any feature on that component's bodies; added in the
  feature's own component it fails, the body not being one of that
  component's.

A definition without `side`, `width2`, `symmetric` and `new_component` is a
sheet with the material on the right, one way, one chain, in the feature's
component.

Refused in words: curves that are not lines or do not join, lines in one
line, a line not longer than the setbacks of its bends; with `center`, a line
too short for its moved corners or two lines that turn back onto each other;
`width2` with `symmetric` (`a symmetric contour flange has one width, split
evenly about the sketch plane`); a curve listed twice; a line that touches
the chain before it elsewhere than at its end, chains that meet, more than
1000 chains or a chain of more than 999 lines; a `width` or `radius` not
above 0 and a negative `width2`.

The Contour Flange command offers these options when no edge is picked
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Contour Flange's options").

Code: `core/model/src/features/sheet_contour.rs`. Tests: the mock model's
`core/model-tests/sheet/src/sheet_contour_options_tests.rs` (bounds of a
centred wall, Two Sides, Symmetric and reversed widths, two chains and the
second's slots, New Component, the refusals, a Flange and a Hem in the new
component) and `cli.sheet_contour_options` with its reopen pass (OCCT
volumes, boxes and Flat Pattern areas of each option on a two-line L; a
Flange at the second panel's free end and an open Hem at the first panel's
start added in the new component, `1000 + 200 pi` mm3 and `500 + 90 pi` or
`500 + 80 pi` mm2 of Flat Pattern each).

### sheet_contour_flange

Contour Flange on an edge: the walls and bends of a sketched cross-section
added to an existing sheet along a straight free edge, as one feature on the
same body, with the sheet's rules (its thickness, bend radius, allowance and
reliefs). The Contour Flange command (Sheet Parts › Create, after Flange)
makes it when an edge is picked; without an edge the same section with a
distance is a [sheet_contour](#sheet_contour), a new sheet body.

```json
{"type":"sheet_contour_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
 "sketch":"F4","curves":["c1","c4"],
 "extent":{"type":"offsets","start":4,"end":6},"radius":3}
```

- `body`: the sheet body.
- `boundary`: the edge the section starts on (the Flange form, from the
  [sheet_reference](#sheet_reference) query of a picked edge or side face);
  straight and free, on a flat face of the sheet.
- `sketch` and `curves`: the cross-section, sketch lines joined end to end
  into one open chain, listed in any order. The sketch lies in a plane at
  right angles to the edge that crosses it, and the chain starts on the edge:
  on its corner line on the panel's front surface or on its back surface
  (within 0.001 mm). That surface is the one the chain stands for, carried on
  through the bends: each corner, the first one where the chain leaves the
  panel among them, is the virtual sharp of a bend of the rules' radius (or
  `radius`), and the material stays on the panel's side of the chain. A bend
  towards the panel's back has its front outside: on the front the chain is
  set back from its corners by the outer setback `(r+t) tan(a/2)`, on the
  back by the inner one `r tan(a/2)`, and the other way round for a bend
  towards the front. Line `k`'s wall is its length less the setbacks at its
  two ends; the first bend's tangent line lies its setback inside the panel,
  which is cut back to it, as Flange's position Inside (outer setback) or
  Outside (inner setback) cuts.
- `extent`: the part of the edge the section runs along (none: the whole
  edge). Distances along the edge are measured in its own direction, as a
  flange's offsets are (the `sheet_reference` answer's `axial` start and
  end):
  - `{"type":"offsets","start":s,"end":e}`: all but `s` at the edge's start
    and `e` at its end (Offsets from the Ends); neither negative;
  - `{"type":"width","width":w,"from":ref,"reverse":false}`: `w` (above 0)
    from a point: where `from` (a point: a vertex, a sketch or construction
    point; or a plane crossing the edge: a planar face, a construction or
    origin plane) meets the edge, else where the section's plane crosses it,
    towards the edge's farther end from there (the nearer with `reverse`);
  - `{"type":"between","from":ref,"to":ref}`: between two such points or
    planes, a point taken at its foot on the edge's line.

  A joint origin is its plane, a derived part's mount frame a point, its
  origin. `"from_point": true` and `"to_point": true` beside `from` and `to`
  read a joint origin as a point too, as a
  [flange's picks](#flange-sizes-from-picked-geometry) do: Convert to
  Features sets them where a joint origin takes a frame's place.
- `relief`: the bend relief at an end of the span inside the edge, in place
  of the rules' bend relief, as a flange's offset end gets; it takes the
  same types as a flange's, `slit` (Tear) among them (the bend reliefs are
  in [sheet_rules](#sheet_rules)). An edit to a Tear:

  ```json
  {"cmd": "edit_feature","uid":"F13","def":{"type":"sheet_contour_flange",
   "body":"F3.b0","boundary":{...},"sketch":"F7","curves":["c9","c11"],
   "extent":{"type":"offsets","start":35,"end":50},
   "relief":{"type":"slit","width":0,"depth":0}}}
  ```
- `radius`: the bends' inside radius in place of the rules'; above 0.
- `boundaries`, `miter`, `corner_gap`, `corner_miters`: further edges and
  their corners (below).
- `length`, `lines`, `position`: what the lines' lengths are and where the
  first bend lies on the edge
  ([Contour Flange by Tangent Length](#contour-flange-by-tangent-length)).

The bends are the feature's bend slots `0, 1, …` (strip curves `40 + 100 k`),
the walls its panel slots (curves `50 + 100 k`, the root `53 + 100 k`, the
far end `51 + 100 k`), exactly as a flange's: the sheet unfolds, refolds and
lays flat with them, and its Flat Pattern draws their bend lines. A section
of one line is a flange of that angle and wall in every respect. A Contour
Flange that covers only part of a straight edge (offsets, a width, limits)
leaves the rest of the edge as free stretches, named by `piece` and `at` as
beside a partial flange ([sheet_flange](#sheet_flange)); the Contour Flange
panel keeps the boundaries it loaded when the feature is edited.

**Sizes in the view.** The preview of a Contour Flange on one edge (a
section of one line or several) reports `flange_sizes` as a flange's sizes
in the view ([sheet_flange](#sheet_flange)): `start` and `end` with Offsets
from the Ends, and `relief_width` and `relief_depth` of the relief beside
its first bend's end (its own or the rules', none for a Tear); no `angle` or
`length`, the section's angles and lengths being its sketch's dimensions.
The panel draws them as Flange's. A Contour Flange on several edges reports
none of these. Where a line is measured by its Tangent Length, `lines` gives
every line's finished straight
([Contour Flange by Tangent Length](#contour-flange-by-tangent-length)).

The Contour Flange panel says for each picked edge that takes no flange what
it is (curved, through the thickness at a corner, on a bend, not along the
outer side of a flat face), numbered when there are several
(`flangeEdgeRefusal` in `app/commands/SheetCommands.cpp`).

Refused in words, the sheet left as it was: a curve that is not a line,
lines that branch, do not join into one chain from the edge or close (`The
cross-section's lines are not joined end to end into one chain from the
edge.`); a line listed twice, a line no longer in its sketch, a line with no
length; a sketch not at right angles to the edge or a plane that misses it; a
section that does not start on the edge (or does twice); a first line in the
face's plane, two lines in one line, a bend of 180 degrees, a line too short
for its setbacks (by its number in the section, its length and what the bends
take); a face less deep than the first bend starts inside it; an edge that is not straight on a flat face (`A contour
flange goes on a straight edge of a flat face of the sheet.`); offsets or
limits that leave no width of the edge (`The contour flange's limits leave no
width of the edge: set them apart along it.`), or a width that runs past an
end of it; negative offsets, a width or radius not above 0; the same edge
twice among `boundary` and `boundaries`; a lofted flange's sheet; a contour
roll's sheet.

#### Contour Flange on an edge: chains and loops of edges

```json
{"type":"sheet_contour_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
 "boundaries":[{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c1[c4,c2]"}},
               {"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c3[c2,c4]"}}],
 "sketch":"F4","curves":["c1","c4"],"corner_gap":1,
 "corner_miters":[{"edges":[0,1],"miter":"earlier_runs_past"}]}
```

`boundaries` are further straight free edges. The section runs along all of
them and covers each edge whole: an `extent` with `boundaries` is refused (`A
contour flange on several edges covers each edge whole: choose Edge for its
width.`). As for a Flange on several edges ([sheet_flange](#sheet_flange)),
the edges need not make one chain or loop: each chain, loop or lone edge
gets its walls in the one feature, a lone edge's ends free; edges connected
at their ends are mitred (below), and the rules' corner reliefs apply at
their corners. More than two edges at one corner, or edges that leave a
corner the same way, are refused with the messages a Flange on several
edges gives.

- The section is drawn on the first edge (`boundary`), as on one edge; each
  further edge gets the same bends and walls, set back from the edge as the
  first edge's are.
- **Mitred at every corner.** Each step (a line's bend and the wall after it)
  is cut at a corner as a flange's one wall on several edges is
  ([sheet_flange](#sheet_flange)): `bisect` (the default `miter`) on the
  plane bisecting the corner, half the `corner_gap` (none: the thickness;
  not negative) off it on each side; a wall cut square to its surfaces where
  the plane meets the surface that reaches further, a bend ending square
  where all its material clears the plane. The same section on two edges of
  one face meets on that plane, so the later walls (a lip running outwards
  over the corner, a return) are cut on it too, past the edges' ends where
  they reach out. A later bend also stays within the walls on either side of
  it, so both carry it whole; a wall's far end beyond the bend after it is
  free.
- **Miter and shape per corner.** `miter` for all corners, or `corner_miters`
  (the Contour Flange panel's Corners list, as Flange's):
  `[{"edges":[a,b],"miter":"earlier_runs_past"}]`, `a` and `b` the edges'
  indices (0 the `boundary`, 1 the first of `boundaries`), with an optional
  `shape` (`miter`, `trim_to_bend`, `weld_gap`). Where one wall runs past the
  other, each step's walls do so (the earlier edge's to the other's outer
  surface, the other's ending the gap short of its inner surface). Walls of a
  later step that lie in one plane (the outward lips of a hat section) can
  meet only on the bisecting plane, and are bisected at such a corner
  whatever its miter or shape; Trim to Bend and the rules' corner relief at
  flange corners open the first bends, at the face, as Flange's.
- **Ids.** The bends of the `k`-th of `n` edges are the feature's bend slots
  `k + n s` for the section's step `s`, its walls the panel slots of the same
  numbers (curves `100` per slot as a flange's: the root `53`, the far end
  that carries the next bend `51`, the far end beside that bend `54` and
  `57`), so the first step keeps a flange on several edges' ids. The corner
  gap between the walls of each step is recorded, for a later flange on
  their edges.
- **Refused in words,** the sheet left as it was: a corner whose walls in one
  plane would touch (a Corner Gap of 0 with lips in one plane: `Walls of the
  flange that lie in one plane need a Corner Gap above 0 where they meet`); a
  corner gap that leaves no room for a further bend, or leaves a wall short
  of the bend after it; a corner of `corner_miters` naming edges the feature
  does not have, or the same edge twice (`A corner of the contour flange
  names edges it does not have; a corner is two different edges of the
  flange.`), or edges that do not meet; the refusals of a flange on several
  edges and of a contour flange on one edge.

Code: `core/model/src/features/sheet_contour_flange.rs` (the definition,
`corner_miters`), `core/model/src/sheet/folded/contour_flange.rs` (the
section's bends and walls, then `bends::flange_section`, a flange whose
steps the section gives; a section of several lines on several edges goes
on to `flange_edges.rs`), `core/model/src/sheet/folded/flange_edges.rs`
(`flange_edges_section`, `section_chain`, each step's corner rules and spans
in `edge_flange`, the wall's far end in `wall_polygon`; the groups of edges
that meet none of each other in `apart`), `folded/flange_sizes.rs` (the sizes
in the view). Tests: `flange_sizes_tests.rs` (no kernel),
`contour_flange_tests.rs`
beside it (the chain's order and refusals, the
setbacks on either surface); `flange_edges_tests.rs` (a wall's far end split
around the next bend and refused where a corner leaves it short; a later
bend at the far end of the wall before it);
`core/model-tests/sheet/src/sheet_contour_flange_tests.rs` (mock kernel,
which does not trim panels: the section on one edge and each width accepted,
the parameters, an edit of the section, save and reopen, the refusals; a
two-line section on three edges taken, a corner's own miter saved and
reopened, corners of edges the feature lacks refused);
`tools/cli/tests/sheet_contour_flange.json` (ctest
`cli.sheet_contour_flange`, OCCT:
analytic volumes, centres of mass and Flat Pattern areas of a 3 mm plate with
a two-line section over the whole edge, between offsets 4 and 6, a width and
two limits; the section edited; refusals; saved and reopened);
`cli.sheet_contour_flange_edges`
(`tools/cli/tests/sheet_contour_flange_edges.json`, OCCT: a 1 mm plate, a
section up 10 and 8 outwards along three edges and around all four, analytic
volumes, bounding boxes and Flat Pattern areas; one corner whose earlier edge
runs past; a Corner Gap of 0 refused; the rules' corner relief at flange
corners on the loop).

### sheet_contour_roll

Contour Roll (Sheet Parts › Create › Contour Roll): a rolled sheet made by
turning an open profile about an axis, or carrying it along a path: a
cylinder or cone segment, a ring with a flared or flanged edge, a bent
section (a U or L channel) rolled along a larger curve. A new sheet body
`<feature>.b0` of the rules `rules` (a `sheet_rules` feature, or its
definition inline as for [sheet_face](#sheet_face), made in the same undo
step), or, with `body`, part of an existing sheet (below).

```json
{"type": "sheet_contour_roll", "rules": "F1", "sketch": "F2", "curves": ["c6", "c9"],
 "axis": "c3", "angle": "90 deg"}
{"type": "sheet_contour_roll", "rules": "F1", "sketch": "F2", "curves": ["c6"],
 "axis": "c3", "angle": "360 deg", "gap": 1, "side": "left", "reverse": true,
 "unroll": "developed_length", "developed_length": 300}
{"type": "sheet_contour_roll", "rules": "F1", "sketch": "F2", "curves": ["c6"],
 "axis": "c3", "angle": "90 deg", "unroll": "section_k_factor"}
```

- `curves`: lines and arcs of `sketch` joined end to end, in the order the
  profile runs (the first runs away from the second; a single one runs from
  its start), each picked once. They are the sheet's surface on the rules'
  reference side, as a `sheet_contour`'s chain is; the material lies the
  rules' thickness to the right of the profile seen from the sketch's front
  (`side: "left"`: to its left; `center` is refused: `a contour roll's
  material lies on one side of its profile, right or left`). A corner between
  two lines is the virtual sharp of a bend of the rules' bend radius
  (`radius`: the bends' inside radius), the lines set back from it as a
  Contour Flange's are; arcs are taken as drawn and must run on tangent to
  the curves beside them (`the profile turns a corner beside an arc: …`). An
  arc whose inside radius would be 0 or less is refused (`an arc of the
  profile is tighter than the sheet's thickness: …`).
- `axis`: a line of the same sketch, not one of `curves`. The profile and its
  thickness lie on one side of it (`the sheet would reach the axis: …`).
- `angle`: the rolled angle, more than 0 and at most a full turn (an angle
  within 1e-9 rad of a full turn is a full turn). The roll starts in the
  sketch's plane and turns towards the sketch's front (`reverse`: its back).
  A full turn opens at the sketch's plane by the seam's `gap` (mm, measured
  at the neutral radius; default the rules' thickness); `gap` on a smaller
  angle is refused (`a seam gap is for a full turn: …`).
- `axis` and `angle`, or `path` (below): one of the two is required (`a
  contour roll turns about an axis or runs along a path, not both`, `… needs
  an axis line to turn about, or a path to run along`).
- `unroll`: how the length along the roll is laid flat; the blank's length is
  the turned angle times the neutral radius of the method. The method's
  value is required with it and refused with another method:
  - `k_factor` (default): the mean distance from the axis of the profile's
    neutral line, which lies the rules' K-factor through the sheet from the
    side facing the axis on lines and from the inside of each arc on arcs
    (for one line along the axis exactly the K-factor's neutral radius of the
    roll);
  - `developed_length` with `developed_length` (mm): the blank's length given
    (the radius it implies; for a full turn `(developed_length + gap) / 2π`);
  - `neutral_radius` with `neutral_radius` (mm);
  - `section_k_factor` with `section_k_factor` (0 to 1, default 0.85, the
    middle of 0.80 to 0.95 where a roll-formed U or L section's neutral axis
    typically lies): each roll's neutral radius is `Rin + K (Rout - Rin)`,
    `Rin` and `Rout` the least and greatest distance of the section, its
    thickness included, from the roll's axis. A neutral radius outside the
    section is given by `neutral_radius` or `developed_length` about an axis.

  Rules with measured fold allowances (not a K-factor) are refused, as for a
  curved Convert to Sheet Metal ([sheet_convert](#sheet_convert)).

The body is the section (the profile, its offset by the thickness and its two
ends) turned by the kernel's revolve; its faces are named as a revolve's
(`<feature>:side(c…)`, `start(…)`, `end(…)`; the section's curves are
numbered from `c1` along the front, the end, the back and the start). The
sheet has one panel (slot 0) whose chart is the rolled blank: chart x along
the roll (the angle turned times the neutral radius), chart y across it along
the profile developed (lines at their length, arcs at the K-factor from their
inside). Its embedding is `{"type": "rolled", "centre", "axis",
"radial_start", "angular_direction", "angle_extent", "neutral_radius",
"pieces", "material_left", "k_factor"}` (`pieces`: the profile on the front
in the half-plane coordinates `[r, h]`, each with its chart y `from` and
`to`, an arc with its `centre` and `sweep`). The chart's curves are `g50`
(along the profile's start), `g51` (the roll's end), `g52` (along the
profile's end) and `g53` (the roll's start). The feature informs `rolled at
a neutral radius of R mm: the blank is L mm long and W mm wide`.

The Flat Pattern ([set_flat_pattern](#set_flat_pattern),
[flat_pattern](#flat_pattern), `export_flat_pattern_dxf`) is the blank, each
arc a bend line across it (`bends`: its inside radius, its angle, positive
when its inside is the back, the allowance its developed width, its centre
line and tangent lines from the roll's start to its end). A contour roll of
its own takes [sheet_cut](#sheet_cut) and the holes and cuts of ordinary
features through its thickness, laid into its blank ("Sheet Cut: on a
contour roll's sheet"). Other sheet metal features refuse its sheet in words
(`a contour roll's sheet takes Sheet Cut, and holes and cuts through its
thickness made by other features; other sheet metal features do not take it
yet: edit the contour roll itself`); a roll joined to a sheet's edge takes
Sheet Cut, Corner Round, Corner Chamfer and the holes and cuts of ordinary
features on the roll and on the sheet's flat faces together, and refuses
the others the same way ([A contour roll joined to a sheet: its
cuts](#a-contour-roll-joined-to-a-sheet-its-cuts)). Its front and back faces stand for its panel in picks
([sheet_reference](#sheet_reference)).

#### Contour Roll: along a path

```json
{"type": "sheet_contour_roll", "rules": "F1", "sketch": "F2", "curves": ["c5", "c6", "c7"],
 "path": {"sketch": "F3", "curves": ["c3", "c6", "c8"]},
 "unroll": "section_k_factor", "section_k_factor": 0.85}
```

- `path`: `{"sketch", "curves"}`, lines and arcs of a planar sketch other than
  the profile's, joined end to end in the order picked (the first runs away
  from the second), in place of `axis` and `angle`. One end of the path lies
  in the profile's sketch plane and the path starts there (picked from the
  other end, it is turned round); it leaves the plane square to it (`the path
  does not start on the profile's plane: …`, `the path does not leave the
  profile's plane square to it: …`). The arcs run on tangent to the curves
  beside them: a sharp corner is refused naming it (`the path turns a sharp
  corner where its curves 1 and 2 meet: …`). Each line is a straight run of
  the section at the line's length; each arc rolls the section about the
  arc's centre (the axis square to the path's plane) by the arc's angle; the
  section must stay clear of each arc's centre (`the section reaches the
  centre of an arc of the path: …`). `side` (Flip Side) and `radius` (the
  section's bends) work as about an axis; `reverse` has no effect; `angle`,
  `gap` and `body` are refused with a path (a roll along a path is a sheet of
  its own).
- `unroll` along a path applies to every arc, each about its own centre:
  `k_factor` (each arc's mean distance of the profile's neutral line from its
  axis), `section_k_factor`, `developed_length` (the whole blank's length:
  the lines keep theirs and the arcs share the rest at one section K-factor;
  refused for a path without arcs). `neutral_radius` is refused along a path
  (`… each arc of a path has its own radius`).

The body is the kernel's sweep of the section (numbered as about an axis)
along the path with a constant binormal, the path sketch's normal: its faces
are named as a sweep's (`side(c…)#k` per piece of the path, `start(…)`,
`end(…)`). The sheet has one panel whose chart is the blank: chart y across
the profile developed as about an axis, chart x along the path (each line its
length, each arc its angle times its neutral radius). The embedding is
`rolled` with `path` (each run `from`, `to`, and for an arc its `turn`,
positive to the path's left, `radius`, `neutral_radius`, `inside`,
`outside`); `centre` is the path's start, `axis` the path sketch's normal,
`radial_start` the path's left there and `angular_direction` its start
direction; the pieces are in the coordinates `[a, b]` along those two;
`neutral_radius` is 0 and `angle_extent` the arcs' turns added up. The
feature informs `the blank is L mm long and W mm wide: the path's arcs rolled
at neutral radii of R1 mm, R2 mm`.

The Flat Pattern, `export_flat_pattern_dxf` and a drawing's flat pattern view
show the blank, the profile's arcs as bend lines along it as about an axis,
and each arc of the path as a bend line across it from the blank's one edge
to the other (`bends`: its inside radius `Rin`, its angle, positive when its
inside is the back, its K-factor `(neutral - Rin) / (Rout - Rin)`, its
allowance the arc's length on the blank, the tangent lines at its start and
end, the centre line between them).

#### Contour Roll: joined to a sheet's edge

```json
{"type": "sheet_contour_roll", "rules": "F1", "sketch": "F5", "curves": ["c6"],
 "axis": "c3", "angle": "90 deg", "body": "F3.b0"}
```

With `body`, the roll joins that sheet body instead of making a new one: the
sheet keeps its identifier and becomes one body with the roll. The Contour
Roll panel asks [contour_roll_join](#contour_roll_join) for the sheet when
the profile is picked.

- **Profile.** `curves` is one sketch line along a free straight edge of a
  flat face of the sheet: on the edge's end face (its two ends within the
  thickness, at one depth) from one end of the edge to the other. Anything
  else is refused in words: `a contour roll joined to a sheet has a profile
  of one line, along the sheet's edge`, `the profile does not lie along a
  free straight edge of the sheet: …`, `the profile runs along part of the
  sheet's edge only: …`.
- **Rules.** `rules` must be the sheet's (`the sheet the contour roll joins
  is of another thickness than the roll's rules: …`, or `the contour roll's
  rules are not those of the sheet it joins: …`).
- **The join.** The roll leaves the edge along the sketch's normal
  (`reverse`: against it), as a roll of a new body does. Where that turns the
  face's outward direction (a sketch at an angle to the face), a bend of the
  rules' bend radius (`radius`: its inside radius) starts at the edge, the
  face keeping all its material (as Flange's position `edge`); the roll keeps
  the shape it is drawn with but is moved across the edge so that it starts
  on the bend's far tangent line. Where the roll runs on in the face's
  direction (a sketch at right angles to the face, turning away from it),
  there is no bend: the roll starts on the edge itself, a plain seam. The
  roll's material must carry on the face's (its front the face's front):
  else `the roll does not carry on the sheet's material from its edge: its
  material lies on the other side of the profile; flip the roll's side, or
  reverse it`. A full turn is refused (`a contour roll joined to a sheet
  turns less than a full turn: …`), as is a roll that runs into the sheet
  (`the roll runs into the sheet it joins: …`).
- **The sheet.** The state gains the bend (`<feature>` slot 0, a cylinder
  chart, its tangent lines seamed to the edge and to the roll) and the roll's
  rolled chart (panel `<feature>` slot 0, as a new body's), its start `g53`
  seamed to the bend or to the edge. The body is the sheet with the bend,
  built by the sheet construction, joined with the revolved roll.
- **Flat Pattern.** Laid flat from a flat face of the sheet (the default
  fixed face, the sheet's first): the bends developed as for any sheet, the
  roll's blank (its length along the roll at the unroll method's neutral
  radius, its width the profile's) laid in the plane where the roll starts,
  so the blank is one piece: for a plate with a roll joined by a bend, the
  plate's length, the bend's allowance and the roll's developed length. The
  bend is a bend line of the pattern; the DXF is written as for any sheet.
  The roll's panel as the fixed face is refused (`a curved panel is developed
  only as a sheet of its own`).
- **Later features.** Sheet Cut, Corner Round, Corner Chamfer and the holes
  and cuts of ordinary features take the roll and the sheet's flat faces
  together ([A contour roll joined to a sheet: its
  cuts](#a-contour-roll-joined-to-a-sheet-its-cuts)); other sheet metal
  features refuse the joined sheet in words, and it is changed by editing
  the roll.

Code: `core/model/src/features/sheet_contour_roll.rs` (the definition,
`path`, `section_k_factor`, `RollUnroll::SectionKFactor`, `body`),
`core/model/src/sheet/folded/roll.rs` (the bends, the neutral line,
`along_path`; the joined edge, the placement, the body, `develop_joined` for
the Flat Pattern), `bends.rs` (`add_roll_join`), the chart
`core/model-base/src/sheet_rolled.rs` (`RolledRun`),
`core/model/src/sheet/flat.rs`. Tests: `roll_tests.rs` (the bends, the
neutral line, each unroll method's blank on the mock kernel; a U channel
along line, arc, line with each unroll method against the hand sum `L1 + L2
+ (π/2)(Rin + K (Rout - Rin))`, the path picked from its other end, an L
section, an S of two arcs, a sharp corner, a path off the profile's plane and
Neutral Radius refused, Section K-Factor about an axis; the joined edge found
along all of it, part of it refused, off the end face refused; the roll's
place after a bend of 90 degrees, with its own radius, on tangent without a
bend, the material on the wrong side refused); the feature's checks in
`sheet_contour_roll.rs` (two curves and a full turn refused when joined);
`sheet_rolled.rs` (chart points round and back, and along a path and back);
`tools/cli/tests/sheet_contour_roll.json` (ctest `cli.sheet_contour_roll`,
OCCT: a line and a flaring arc rolled a quarter turn, the volume by Pappus
and the box, the blank's length for each unroll method, the angle and the
sketch edited, a full turn opened by its seam gap, the material on the other
side); `tools/cli/tests/sheet_contour_roll_path.json` (ctest
`cli.sheet_contour_roll_path`, OCCT: a U channel's body along line, arc,
line by Pappus and its box, the blank for each method, its bend lines, the
DXF export, a drawing's flat pattern view, the S path);
`tools/cli/tests/sheet_contour_roll_join.json` (ctest
`cli.sheet_contour_roll_join`,
OCCT: a 100 x 40 x 2 plate and a quarter roll of radius 30 drawn on its edge
in the plate's plane, joined by a bend of 90 degrees: one body of 8000 + 1320
pi, its box; one blank 100 + 2 pi + 14.5 pi long; the query; the angle and
the axis edited; the refusals; the same profile as a new body; reopened).

### sheet_lofted_flange

Lofted Flange: a sheet-metal transition made directly as sheet between two
sketch profiles (ducts, hoods, hoppers), with `add_feature` and
`edit_feature`, ordinary parameters, preview, Undo and persistence. Its rules
are a `sheet_rules` uid or the rules' definition inline, as a Face's. The
geometry and its conventions are in
[docs/sheet-metal.md](../../../../docs/sheet-metal.md#lofted-flange-mitcad2512).

```json
{"type":"sheet_lofted_flange","rules":"F1",
 "profiles":[{"sketch":"F2","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"},
             {"sketch":"F4","curves":["c1"]}],
 "method":"press_brake","facets":4,"seam":0.25,"gap":1,"flip":false}
{"type":"sheet_lofted_flange","rules":"F9","bends":true,"relief":8,"profiles":[…]}
{"type":"sheet_lofted_flange","rules":"F1","method":"die_formed",
 "development":"triangulated","triangles":64,"profiles":[…]}
```

- `profiles`: two, each a sketch's `region` (its outer boundary) or `curves`
  of one sketch joined end to end; both closed or both open, on sketch planes
  (parallel or not). They lie on the sheet's front; the rules' thickness lies
  behind it, outwards of a closed transition, along the surface's normals for
  an open one; `flip` puts it on the other side.
- `method`: `press_brake` (the default) or `die_formed`. Profiles in parallel
  planes that turn one way (convex; lines and arcs) are joined where they run
  in the same direction: a line against a line is a trapezoid, a line against
  a corner or an arc a triangle, a corner against an arc a cone, an arc
  against an arc a cone between the circles. Die formed, that smooth surface
  is the part (it develops exactly); press brake, each cone is cut into flat
  facets: `facets` per region about a corner or an arc (default 4), or
  `chord_tolerance` (mm: as few as keep the chords within it), not both.
  Other profiles (angled planes, not convex, ellipses and splines) are joined
  by triangles between their polylines on the press brake, and refused die
  formed ("a die formed transition is a smooth surface that lies flat without
  stretching, and these profiles have none: …; choose Press Brake to make it
  of flat facets") unless `development` is `triangulated` (below).
- `seam` (closed profiles): where along the first profile the transition
  opens, a fraction of its length from its start (0 to 1); by default along
  the shortest line between the profiles. `gap` (default the rules'
  thickness): both profiles lose half of it each side of the seam.
- The body is `<feature>.b0`, one panel (slot 0) whose chart is the
  development of the neutral surface, K t behind the front (the rules'
  K-factor; kerf-bend rules develop at the middle, measured fold tables are
  refused). Faces `<feature>:lofted_front(i)`, `lofted_back(i)`,
  `lofted_first(i)` and `lofted_second(i)` (the walls along the profiles),
  `lofted_start(0)` and `lofted_end(0)` (the walls at the seam or the open
  ends). [sheet_state](#sheet_state) reports the panel with a `lofted`
  embedding: its rulings in the body and in the chart, and its `lines`.
- The Flat Pattern ([flat_pattern](#flat_pattern)) is the chart laid in the
  plane touching the first ruling: its outline (`regions`: the outline, then
  a loop per hole), the folds between facets as `bends` (each one line, its
  signed `angle`, `radius` 0, `allowance` 0, `up` or `down`; with `bends`,
  below, their radius and allowance) and, die formed, the lines where flat
  regions meet formed ones as `facet_lines`. The DXF writes the bends on
  `BEND_UP` and `BEND_DOWN` and the facet lines on `FACET_LINE`; a drawing's
  flat view draws them as bend lines and thin lines. The lofted flange is the
  Flat Pattern's only fixed panel.
- Refused in words, with places that paint the profile or the region: a
  closed profile and an open one; curves that do not join; profiles that
  meet; the material folding over itself behind a sharp corner (the material
  inwards of a rectangle's corners: "put the material on the other side
  (Flip)…"); a blank that would overlap itself; a gap longer than a profile.

Its sheet takes cuts by ordinary features (Hole, a cutting Extrude), Sheet
Cut ([sheet_cut](#sheet_cut)), and Flange and Hem on a straight edge of a
flat facet ([sheet_flange](#sheet_flange)); every other sheet metal feature
(Bend, Fold, Unfold, corners) refuses it in words: `a lofted flange's sheet
takes Sheet Cut, and Flange and Hem on a straight edge of a flat facet; other
sheet metal features (bends, folds, unfolds, corners) not yet: edit the
lofted flange itself, or cut it with Hole or a cutting Extrude`. A Contour
Flange on an edge refuses it too.

#### Lofted Flange: bends between facets

- **`bends`** (press brake; default false): each fold between facets is a
  bend of the rules' `bend_radius`, a cylinder tangent to the facets beside
  it; the facets are cut back by the setback `R tan(θ/2)` (R the front's
  radius: the rules' radius where the fold's inside is on the front, plus the
  thickness where it is on the back), the bend's ends lie where its cylinder
  meets the profiles' planes. Each bend lies flat at the K-factor from its
  inside (`radius + K t`): the Flat Pattern's `bends` carry `radius`,
  `allowance` (`θ (radius + K t)`), the centre line and the two `tangents`.
  Rules of radius 0 keep the folds sharp. Two arcs' region beside a closed
  transition's seam is cut at one angle on both arcs (no cone fills it).
  Refused in words: a facet narrower than its two setbacks ("use fewer facets
  or a smaller bend radius"), `bends` with `die_formed`.
- **Corner reliefs where bends meet in a point.** With `bends`, a point of a
  profile that is a whole side of a facet with a bend beside it (a tip: a
  rectangle's corner whose facets fan to an arc, a side's triangle whose tip
  lies on a circle, the triangles of a triangulated transition, the triangles
  that fill a seam's gap) gets a corner relief; bends of one radius would run
  into each other there. Every facet meeting the tip is cut straight across,
  between the points `relief` from the tip along its two edges there (laid
  flat, a polygon inscribed in the circle of that radius about the tip);
  every bend through the tip ends on the plane through the points where its
  two neighbours' cuts meet its tangent lines, as square to the bend as such
  a plane can be. The cut's walls are square to the sheet, as the profiles'
  are; the blank's outline runs round the relief (one loop, no hole).
- **`relief`** (mm, with `bends` only): the relief's size; none: the rules'
  `corner_relief.width`. Refused in words: a relief too small for the bends
  at a tip ("the corner relief where these bends meet in a point is too
  small… Make it at least N mm", N the least size rounded up to 0.1 mm), a
  relief reaching past the facets and bends that meet in the point ("the
  corner relief is too large here…"), `relief` without `bends`, a relief that
  is not positive.
- **Blank and body.** The facets are cut back by their setbacks and the
  reliefs, each moved whole to the neutral surface; each bend lies flat at
  `radius + K t` from its axis between its ends. The folded body's volume is
  the thickness times the middle surface's area.

#### Lofted Flange: the approximate development

**`development`** (die formed; `exact` by default): `triangulated` joins
profiles that have no developable surface between them (angled planes, not
convex) by the smooth ruled surface between the points at the same share of
both profiles' lengths (from the seam, less the gap), a band between every
two corners or curve ends, made solid the thickness behind it, and lays it
flat by the triangulation of Convert to Sheet Metal
([sheet_convert](#sheet_convert); `triangles`, default 64, 2 to 4000) at the
neutral surface. The feature says how approximate it is ("laid flat
approximately by N triangles: lengths along its edges differ from the
surface's by up to … mm, across it by up to … mm"); the sheet is a
triangulated pattern as Convert to Sheet Metal's (the Flat Pattern's
`approximation`, its fold lines; sheet features refuse it). Profiles that do
have the exact surface are made exactly, with a remark. `triangulated` with
the press brake and `triangles` without it are refused in words.

#### Lofted Flange: holes, cuts and notches

- **Holes and cuts.** An ordinary feature that cuts the lofted flange's body
  through its thickness (Hole, a cutting Extrude) keeps its sheet: the cut's
  walls met on the front are laid into the chart (on a flat facet exactly, by
  the facet's own map; elsewhere through the rulings' triangles as a spline)
  and taken out of it, so the Flat Pattern shows the hole where it lies laid
  flat (`regions`: the outline, then a loop per hole). Refused in words,
  leaving the body without its sheet meaning: material added ("it adds
  material to the sheet: a lofted flange's sheet takes holes and …"), walls
  that are not at right angles to the sheet or do not go through ("…this one
  is slanted, or does not go through"). [flat_point](#flat_point) maps a
  point of the lofted body into the drawing.
- **Notches.** A cut by an ordinary feature or by Sheet Cut whose walls reach
  the sheet's edge changes the chart's outline: each chain of the walls'
  front edges from edge to edge takes the material on the side the result has
  none, closed along the chart's boundary on that side (from chain to chain
  where several cuts close one notch). Edges already on the chart's boundary
  are earlier cuts' and are left as they are. Refused in words: a cut whose
  edge neither closes nor reaches the sheet's edge, cuts that reach the edge
  and cross each other ("…make them one cut"), a cut that parts the sheet in
  pieces ("…its sheet stays one piece").

Code: `core/model/src/features/sheet_lofted.rs`,
`core/model/src/sheet/folded/lofted.rs` and `lofted_geometry.rs`
(`lofted::developed` lays flanges on its facets flat),
`sheet/folded/lofted_cut.rs` (holes, notches, Sheet Cut), `lofted_flange.rs`
(Flange and Hem on a facet), the refusal of other sheet features in
`sheet/folded/mod.rs` (`refuse_lofted`). Tests: `lofted_tests.rs` (bends
against the facets less their setbacks and the arcs, the bends' depth, the
seam cut at one angle, a point of the body located in the chart, the ruled
transition laid flat with its stated difference measured; a rectangle 120 x
80 to a circle of radius 30 with bends of radius 2: the rules' 2 mm relief
refused with its least size, a size past the circle's chords refused, 8 mm
laid flat against the facets' and bends' areas and a value worked out apart
from the model, no material about the tips), `lofted_cut_tests.rs`,
`lofted_flange_tests.rs`, `cli.sheet_lofted_flange`,
`cli.sheet_lofted_flange_cuts_bends` (the relief as a feature: the refusal,
then one valid sheet whose blank and body match the exact areas less the
reliefs), `cli.sheet_lofted_flange_sheet_features` (a press brake rectangle
to a circle: a developed Sheet Cut, a notch at the rectangle's edge and a
straight Sheet Cut against the facets less the cut-outs; a Flange on a
facet's edge against that plus its wall and bend's arc; an open Hem; a cut on
no facet refused), the UI test `tools/ui-sheet-lofted-flange-test.sh`.

### sheet_cut

Sheet Cut removes material of a sheet-metal body through its thickness. Its
`mode` (the panel's Type) is one of four:

- `developed` (the default; Type Profiles): closed regions of sketches cut
  through the sheet with the named bends developed, so the cut follows the
  material across bends;
- `straight` (Type Straight): an extrusion's cut, the profiles swept along
  the sketch's normal and cut from the folded sheet;
- `plane` (Type To Plane): the free ends of flat faces trimmed to a plane;
- `projected` (Type Projected): the profiles projected along the sketch's
  normal onto the folded sheet and cut there square to the material
  ([Sheet Cut: Projected](#sheet-cut-projected)).

```json
{"type":"sheet_cut","body":"F3.b0","stationary":{"feature":"F3","slot":0},
 "open_bends":[{"feature":"F4","slot":0}],
 "profiles":[{"sketch":"F8","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}
```

| Field | Meaning |
|---|---|
| `body` | the sheet-metal body |
| `mode` | `developed` (default), `straight`, `plane` or `projected` |
| `profiles` | closed regions of sketches (`developed`: of one or several sketches; `straight` and `projected`: of one sketch) |
| `stationary` | `developed`, needed: the flat panel that stays fixed while the bends are developed |
| `second_stationary` | `developed`, optional, saved only when set: a second flat panel cut from the same profiles |
| `open_bends` | `developed`: the bends developed for the cut (bends already open stay open) |
| `extent` | `straight` and `projected`, needed: `{"type": "distance", "distance": d}`, `{"type": "through_all"}` or `{"type": "symmetric"}` |
| `flip` | `straight` and `projected`: sweep against the sketch's normal; `plane`: take away the other side of the plane |
| `plane` | `plane`, needed: an origin or construction plane or a planar face |
| `panels` | `plane`, needed: the flat faces to trim, at least one, each once |
| `surface` | `projected`: the surface the profiles meet, `front` (default), `middle` or `back` |

Refused for every mode by the definition's check, in words: no profiles
(`no profiles selected`) outside the mode `plane`; a `plane` or `panels`
outside it (`only a sheet cut to a plane names a plane and faces to
trim`).

#### Sheet Cut: a developed cut across bends

Each profile's sketch lies on the `stationary` panel or on any plane
parallel to it: in front of it, behind it, inside the material or between
two walls (`core/model/src/sheet/folded/cut.rs`, `sketch_parallel_map`).
Its profiles are projected along the panel's normal into the panel's chart,
the same map a sketch on the face has, so a cut from a parallel plane takes
exactly what the same profiles drawn on the face take, across bends too;
moving the sketch's plane along the normal (an offset edit) leaves the cut
as it is. A sketch not parallel to the face is refused: `the cut's sketch
is not parallel to the face it cuts: draw it on that face or on a plane
parallel to it`. A region whose key a sketch edit removed
resolves as for extrusions, to all pieces of a region the edit split, with
a warning ([Profile references after a sketch
change](sketch-projections.md#profile-references-after-a-sketch-change)).
Regions may have holes, and several contours may overlap.

The listed `open_bends` are developed while `stationary` stays fixed. Every
chart developed into that plane is trimmed in one operation whose seams are
the registered ports, so a contour crossing a tangent line splits both
sides of the seam at the same axial position, and a strip can keep several
material pieces under one bend identity. A contour ending exactly on a
tangent line removes material on one side only: that interval stops being
a seam and becomes a free edge of the other side, also at the seam of a
bend that is not developed, when the panel's boundary keeps one stretch of
it. The input configuration is then restored: charts keep their
coordinates, so the cut is folded with the material and survives a later
Unfold or Refold, rule edits and sketch edits that change which seams it
crosses. The Flat Pattern, Unfold and Refold follow a developed cut.
Fragments of one boundary curve get distinct `piece` numbers ordered by
their midpoints.

**A second face.** `second_stationary` names a second flat panel, such as
the other flange of a U-channel. The same profiles are projected onto it
along its normal and cut there after the first face, in the second
panel's developed plane. Each bend of `open_bends` is developed with the
face nearer to it through the sheet's seams (counted in material domains
crossed; the first face on a tie or when neither reaches it,
`bends_by_panel`), so a channel's flanges each open the bend that joins
them to the web. Every sketch must be parallel to both faces. Refused:

- the same panel twice (`the sheet cut's two faces are the same face`);
- two faces in one plane (`the sheet cut's two faces lie in one plane: one
  of them cuts both`);
- a first face's cut that takes the second face away (`the cut on its first
  face takes away its second face whole`);
- a second face on a lofted flange's sheet (`a sheet cut on a lofted
  flange's sheet cuts one face: a second face is not taken`);
- `second_stationary` with the modes `straight` and `plane`.

Profiles that reach one face only warn `the cut profiles do not reach the
material of one of its two faces`.

**Pieces and removed domains.** A domain the profiles cover completely is
removed with its ports; a removed bend also loses its record and its open
state, so a later Unfold or Refold of it fails (`not a bend of this
sheet`). When the cut disconnects the material, every connected piece
becomes a body with its own sheet state (its charts, ports, bends, open
bends and lineage): the first piece in geometric order (centre of mass,
then the lower corner of the bounding box) keeps the body's id, the others
become the Cut's bodies `F<cut>.b0`, `F<cut>.b1`, … in the same component.
A Flat Pattern item stays with the original body id.

**Refused** (besides the above): no `stationary` (`a developed sheet cut
names its stationary panel`); an `extent` or `flip` (`a developed sheet
cut goes through the material; it has no extent or flip`); a cut that
reaches a seam to material that is not developed (`the cut reaches the
seam between … and …; open that bend for it`, or `open the bend between
them`); profiles removing all material (`the cut removes all material of
the sheet`). Profiles that touch no material warn `the cut profiles do not
reach the sheet material`.

**Patterns and mirrors.** A `rectangular_pattern` or `mirror` whose objects
are a developed `sheet_cut`, whatever plane its sketch lies on, with
`stationary` alone or with `second_stationary`, repeats it on the sheet as
every developed cut is repeated (`core/model/src/sheet/replay.rs`,
`repeat`): the material the cut removed, moved by each copy's transform,
is cut from the current sheet, and the sheet's domains are re-derived
across the bends the copy touches (`sheet/rederive.rs`, `rederive_change`:
`sheet/rederive_bends.rs`'s `across_bends` first, as the adapter
re-derives an ordinary cut across bends, then the planar charts; a
two-face copy develops both flanges and their bends into one plane; a
Straight cut's copy tries `rederive_from`, the planar charts, first). Each
copy removes what the original removed, in the walls and in the bends; a
mirror about a channel's mid-plane carries a one-flange cut onto the other
flange; the sheet stays valid and the Flat Pattern holds every copy's
cutout at the original's developed size, also after a reopen.

Tests: `core/model/src/sheet/folded/cut_parallel_4772_tests.rs` (the map
at the offsets 0, the thickness, between, between two walls and outside,
the same as the on-surface map where that applies; a sketch facing the
other way; a sketch not parallel; the bends shared between two faces);
`cli.sheet_cut_parallel` (`tools/cli/ctests/sheet-cut-parallel.cmake`: a
U-channel cut from its
mid-plane, from an off-centre plane, from a wall's face and from outside
it, on one wall and on both, previewed, mirrored, its plane moved, a sketch
square to the walls refused, the Flat Pattern's cutouts, reopened);
`cli.sheet_cut_parallel_patterns`
(`tools/cli/ctests/sheet-cut-parallel-patterns.cmake`: a U-channel, a
10 x 3 cut from its mid-plane across one flange's bend patterned along the
bends, mirrored across them and mirrored onto the other flange, a cut on
both flanges patterned and mirrored, each copy's volume, the sheet's
validity and the Flat Pattern's area and cutouts, reopened).

#### Sheet Cut: Straight

With `"mode": "straight"` the cut is an extrusion's: the profiles of one
sketch, anywhere, swept along the sketch's normal (`"flip": true` against
it) from the sketch's plane as far as `extent`, are cut from the folded
sheet. It has no `stationary`, `second_stationary` or `open_bends`.

```json
{"type":"sheet_cut","body":"F3.b0","mode":"straight","extent":{"type":"through_all"},
 "flip":true,"profiles":[{"sketch":"F7","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}
{"type":"sheet_cut","body":"F3.b0","mode":"straight","extent":{"type":"symmetric"},
 "profiles":[{"sketch":"F6","region":"r{c1}"}]}
```

- `distance` and `through_all` sweep to one side of the sketch's plane
  (`flip` chooses which). `through_all` reaches past the sheet's bounding
  box projected on the sketch's normal: past its farthest point by a
  quarter more and 1 mm, at least 1 mm off the plane.
- `symmetric` sweeps through all on both sides of the sketch's plane, each
  side by the rule of `through_all`, so one sketch between two walls (a
  channel's flanges, a bracket's or a tube's sides), in their middle or
  not, cuts both. `flip` makes no difference to it; the application neither
  shows nor saves it.
- The copies a pattern or mirror makes, one by one or cut at once, take the
  same rule from the copy of the sketch's plane: a pattern of a symmetric
  cut repeats the holes in both walls. A pattern whose copies are all of one
  straight `sheet_cut` cuts the copies clear of the bends' seams in one
  operation and the others one by one after them: the same result as one
  copy after another.

Where the result is still the sheet's material changed through its
thickness, the domains are re-derived from it as for an ordinary feature.
Where the cut crosses a bend or an inclined panel its walls follow the
sweep, which the domains cannot hold: the cut is kept in
`sheet_state.overlays` (its profiles, frame, direction, extent with the
sweep's `start` and `end`, and the volume it removed) and is cut again from
the solid every later sheet feature rebuilds. A rebuild in which it would
remove more material than it did (material added later in its way) is
refused (`<cut> would also change material added after it (… mm3 more)`).
Unfold, Refold, Fold, Bend and the Flat Pattern of a sheet with such a cut
are refused, as its developed form does not exist (`<the operation> needs
the sheet's developed form, which <cut> does not have (a straight cut
through a bend or an inclined panel)`); the overlays of a Punch and a Bead
keep the developed form.

Refused: no extent (`a straight sheet cut needs an extent`); a `stationary`,
`second_stationary` or `open_bends` (`a straight sheet cut opens no bends and
holds no panel`); profiles of several sketches (`a straight sheet cut's
profiles lie in one sketch`); a distance not above zero (`a straight sheet
cut's distance must be positive`); a cut that leaves several pieces (`the
straight cut leaves <n> pieces of the sheet`).

Code: `core/model/src/features/sheet_cut.rs` (`SheetCutExtent::Symmetric`),
`core/model/src/sheet/folded/cut.rs` (`straight_range`, used by
`straight_cut_on` and `straight_cuts_at_once`; `with_overlays`). Tests:
`core/model/src/sheet/folded/straight_range_4697_tests.rs` (the sweep of
All, flipped or not, Symmetric from off the middle, the middle and outside
the sheet, a Distance; saved as `{"type":"symmetric"}`),
`cli.sheet_cut_straight_symmetric`
(`tools/cli/ctests/sheet-cut-straight-symmetric.cmake`: a U-channel with
walls of different heights; circles on the YZ plane and on a plane in the
channel's middle cut both walls, previewed and added; a pattern of three
along y cut at once, a pattern of one copy and a mirror repeat both holes;
All cuts the taller wall and, flipped, reaches no material; the Flat
Pattern holds the 13 holes).

#### Sheet Cut: on a lofted flange's sheet

```json
{"type":"sheet_cut","body":"F5.b0","stationary":{"feature":"F5","slot":0},
 "profiles":[{"sketch":"F7","region":"r{…}"}]}
{"type":"sheet_cut","body":"F5.b0","mode":"straight","extent":{"type":"through_all"},
 "profiles":[{"sketch":"F12","region":"r{c1}"}]}
```

On the sheet of a [sheet_lofted_flange](#sheet_lofted_flange) the lofted
flange is the fixed panel (`stationary` names it, also when it comes from a
pick of any of its front or back faces: [sheet_reference](#sheet_reference);
left out with `straight`), and `open_bends` must be empty. A developed cut's sketch lies on
the front or the back of a flat facet (else refused: `the cut's sketch does
not lie on the front or the back of a flat facet of the lofted flange`), and
its profiles are cut through the thickness at right angles to that facet. A
straight cut sweeps the profiles along the sketch's normal, as on any sheet.
Either way the sheet follows the result as for an ordinary feature's cut
(holes, cut-outs, notches, walls at right angles through the sheet; the
notch rules are in the `sheet_lofted_flange` entry, "Lofted Flange: holes,
cuts and notches"); a cut the sheet does not take is refused in words, never
kept as an overlay. A cut across a fold onto the next facet has slanted
walls there and is refused. A second face is not taken (see "A second
face" above).

Code: `core/model/src/sheet/folded/lofted_cut.rs`. Tests:
`lofted_cut_tests.rs`, `cli.sheet_lofted_flange_sheet_features` (a developed
and a straight Sheet Cut on a press brake rectangle to a circle against the
facets less the cut-outs; a cut on no facet refused).

#### Sheet Cut: on a contour roll's sheet

```json
{"type":"sheet_cut","body":"F3.b0","stationary":{"feature":"F3","slot":0},
 "profiles":[{"sketch":"F6","region":"r{c1}"}]}
{"type":"sheet_cut","body":"F3.b0","mode":"straight","extent":{"type":"through_all"},
 "profiles":[{"sketch":"F8","region":"r{c1}"}]}
```

On the sheet of a [sheet_contour_roll](#sheet_contour_roll) of its own (not
joined to a sheet's edge) the roll is the fixed panel (`stationary` names
it, as a pick of its front or back face gives it; left out with
`straight`). The sheet follows the cut as a lofted flange's does: the body is
the cut's result, and the cut's walls met on the front are laid into the
rolled blank by the chart's map (a straight edge as a line, others as a
spline), so [flat_pattern](#flat_pattern) and `export_flat_pattern_dxf` show
them. Holes and cuts of ordinary features through the roll's thickness
(Hole, a cutting Extrude) are taken the same way.

- A developed cut's sketch lies on the front or the back plane of a flat
  region of the roll, where a line of the profile lies at right angles to
  the axis (along a path, to the path's plane); its profiles are cut through
  the thickness at right angles to it. A sketch on a curved region is
  wrapped onto it ("Sheet Cut: on a contour roll's curved regions" below);
  a sketch on neither is refused.
- `open_bends` names arcs of the roll's profile the cut crosses
  ([Across Bends on flanges and
  rolls](#across-bends-on-flanges-and-rolls)); a second face
  and a `stationary` of another feature are refused (`… cuts the roll:
  pick a face of the roll`).
- The cut's walls run through the thickness at right angles to the sheet
  (0.01 mm), else `a cut in a contour roll's sheet runs through its
  thickness at right angles to it: this one is slanted, or does not go
  through`; a cut that adds material, parts the sheet or takes it all is
  refused in words.

Code: `core/model/src/sheet/folded/lofted_cut.rs` (`Developed`,
`rolled_cut`), `core/model/src/sheet/folded/roll.rs` (`flat_side`,
`is_rolled`), `core/model/src/sheet/folded/mod.rs` (`read_rolled`),
`core/model/src/sheet/rederive.rs` (`adapted`). Tests: `roll_tests.rs`,
`lofted_cut_tests.rs`, `cli.sheet_contour_roll_cut` (a flat ring rolled a
quarter turn: a developed Sheet Cut, a straight one and an Extrude's hole,
each a loop of the blank of the area the chart's map gives; a sketch off
the flat regions and a slanted cut refused).

#### Sheet Cut: on a contour roll's curved regions

A developed `sheet_cut` on a contour roll of its own also takes a sketch
on a curved region of the roll: the cylinder a line of the profile along
the axis turns into, or the cone a slanted line turns into (a roll about
an axis; along a path only the flat regions). The sketch lies on a plane
touching that region's front or back along one of its lines within the
roll's turn, or on that curved face itself (a sketch on a cylindrical or
conical face, whose surface is the region's). Each region of the profile
is wrapped onto the touched surface as an emboss's wrap lays it (lengths
and angles on the surface the sketch's: a cone by its development laid
against it along the touching line), sunk through the thickness and a
little past it along the surface's normals and raised a little out of it,
so its walls are square to the sheet; the sheet is re-derived from the
result as for any cut (the front edges laid into the blank by the roll's
map).

- A profile that reaches past its region (onto an arc of the profile)
  without that arc in `open_bends` is refused: `the cut reaches past the
  curved region of the contour roll its sketch lies on: …`; with it, the
  cut is carried across ([Across Bends on flanges and
  rolls](#across-bends-on-flanges-and-rolls)).
- A sketch on neither a flat nor a curved region: `the cut's sketch does
  not lie on the front or the back of the contour roll: draw it on a flat
  region (…), on a plane touching a curved region (…) along one of its
  lines, or on that curved face`.
- A straight cut through a curved region is slanted to the sheet and
  refused as on the flat regions.
- `open_bends` on a lofted flange's sheet names folds the cut crosses
  ([Across Bends on flanges and
  rolls](#across-bends-on-flanges-and-rolls)). A roll joined
  to a sheet's edge takes cuts on the roll and on the sheet's flat faces
  together ([A contour roll joined to a sheet: its
  cuts](#a-contour-roll-joined-to-a-sheet-its-cuts)).

Code: `core/model/src/sheet/folded/roll.rs` (`curved_side`,
`CurvedSide`), `core/model/src/sheet/folded/lofted_cut.rs` (`Through`,
`wrapped_tool`, `cut_through`). Tests: `roll_tests.rs`
(`a_sketch_touching_a_curved_region_wraps_onto_it`),
`cli.sheet_contour_roll_curved_cut` (a U section rolled about an axis:
circles on planes touching its cylinder and its cone, each a loop of the
blank of the area worked out apart from the model; a cut past its region
refused).

#### Sheet Cut: To Plane

```json
{"type":"sheet_cut","body":"F3.b0","mode":"plane","plane":"F8",
 "panels":[{"feature":"F4","slot":0},{"feature":"F5","slot":0}]}
```

Mode `plane` trims the free ends of flat faces (panels) of a sheet to a
plane: `plane` is an origin or construction plane or a planar face,
`panels` the faces to trim, and the material on the side the plane's
normal points to is taken away (`"flip": true`: the other side). It trims
only the free ends of planar panels.

Each panel is cut along one straight line of its chart, so its cut wall
stands at right angles to its material, and the line lies where the plane
meets the surface that reaches further past it: both the front and the
back keep to the plane's kept side. On a wall inclined to the plane one
surface's edge lies on the plane and the other's is short of it by the
thickness times the cosine of the angle between the wall and the plane's
normal (a 1 mm wall at 70 degrees to a horizontal plane: 0.342 mm); a wall
at right angles to the plane is cut on the plane on both surfaces. The cut
is an edit of the panel's chart, as a developed cut's, so the sheet stays
valid, later sheet features work on it, and the Flat Pattern holds the trimmed
outline. Editing the plane (a construction plane's offset) moves the cuts.

Refused in words by the definition's check: `profiles`, `stationary`,
`second_stationary`, `open_bends` or an `extent` (`a sheet cut to a plane
takes no profiles, fixed face, bends or extent`); no plane (`a sheet cut to
a plane needs its plane`); no panels (`a sheet cut to a plane needs the flat
faces to trim`); a panel twice (`a face to trim is selected more than
once`). Refused when it is built, with the face painted: a plane whose
taken side reaches the panel's bend (`the plane would cut into the bend of
a selected face; Sheet Cut to a plane trims only the free ends of flat
faces, so pick a plane that leaves the bend whole, or turn Flip to keep the
bend's side of it`) or a seam to another panel (`the plane would cut where
a selected face joins the rest of the sheet; Sheet Cut to a plane trims
only the free ends of flat faces`), and a plane that would leave a panel
nothing, such as a panel parallel to the plane past it or through its
thickness (`the plane would remove a selected face whole; Sheet Cut to a
plane trims only the free ends of flat faces, so turn Flip to keep the
face's side of the plane, or pick another plane`). A panel the plane does
not reach, or one parallel to it on its kept side, stays as it is with a
warning (`the plane does not reach the material of a selected face; it
stays as it is`, `a selected face lies parallel to the plane on its kept
side; it stays as it is`).

The command: Sheet Cut's Type To Plane (`app/COMMANDS.md`). Code:
`core/model/src/sheet/folded/plane_trim.rs` (`chart_cut`, `plane_trim`),
`core/model/src/features/sheet_cut.rs` (`check_plane`). Tests: `core.model`
(`plane_trim_tests.rs`: the line on both surfaces of an inclined wall,
flipped, a wall at right angles, a parallel panel),
`core/model-tests/sheet` (`sheet_cut_plane_tests.rs`: the definition's
refusals, a parallel panel refused whole or left with a warning, the round
trip), `cli.sheet_cut_plane` (four flanges at 70 degrees trimmed to z = 30
by one cut: the cut faces square to the walls with their edges at 30 and
30 - 0.342, the Flat Pattern's blank, the plane moved to 25, flanges of the
trimmed length the same volume, a 90-degree flange, the refusals).

### sheet_punch

Punch places a form at points of one flat face of a sheet-metal body, one
form at each point: a form of the built-in library (a louver, a dimple, a
knockout, a lance or a flanged hole) or a form of the user's own made as a
component, as a rule a library part inserted with options, whose options
are then the form's sizes. It works with `add_feature` and `edit_feature`,
ordinary parameters, preview, Undo and persistence. The geometry and its
conventions are in
[docs/sheet-metal.md](../../../../docs/sheet-metal.md#punch-mitcad3121).

```json
{"type":"sheet_punch","body":"F3.b0","sketch":"F9","points":["p1","p2","p3","p4"],
 "form":"louver","length":30,"width":10,"height":4,"open_side":"right",
 "angle":"90 deg","direction":"out","clearance":5,"flat":"footprint"}
{"type":"sheet_punch","body":"F3.b0","sketch":"F8","points":["p1","p2","p3","p4"],
 "form":"component","tool":"F5.b0","cutter":"F7.b0"}
{"type":"sheet_punch","body":"F3.b0","vertices":[{"body":"F3.b0","vertex":"V{…}"}],
 "form":"dimple","diameter":12,"depth":3}
```

| Field | Meaning |
|---|---|
| `body` | the sheet-metal body |
| `sketch` | a sketch on the front or back surface of one of its flat faces; may be left out when the points are all `vertices`: the first vertex then decides the face and the surface the forms stand out of, and `angle` turns the forms from the face's own x axis (the axis a sketch made on the face gets) |
| `points` | the sketch's points (`"p3"`) or the centres of its circles and arcs (`"c5"`), or coordinates in it (`[x, y]`): one form at each; all on the face holding the first |
| `vertices` | optional: vertices (`{"body", "vertex"}`) of bodies of the punch's component lying on the panel's front or back surface (within 0.00001 mm) and on its material: one form at each too, after the sketch's points |
| `form` | `louver`, `dimple`, `knockout`, `lance`, `flanged_hole` or `component` (a form of the user's own) |
| `tool` | with `component`, needed: the body pressed into the sheet, the form's outside, read in its own component's coordinates, standing on that component's XY plane (the face) and rising along its Z axis (out of the face, as `direction` says); its X axis is the form's length (`angle` turns it) |
| `cutter` | with `component`, optional: a body cut through the sheet as it is, in the same coordinates (a hole, a slot, a louver's opening) |
| `length`, `width` | a louver's or a lance's length (along the form, at `angle`) and width (across), on the face |
| `height` | how far a louver, a lance or a flanged hole's collar stands out of the face |
| `diameter` | a dimple's diameter on the face (its lips' virtual sharps), a knockout's disc, a flanged hole's hole (at the collar's top) |
| `depth` | how far a dimple stands out of the face (its top) |
| `draft` | a dimple's wall (default 30 degrees) or a flanged hole's collar (default 0) slanted from square to the face; a slanted collar is a countersunk form |
| `radius` | the inside radius of a dimple's bends (default: the rules' bend radius) |
| `tabs`, `tab_width`, `slot` | a knockout's tabs holding its disc (1 to 12, default 2), each tab's width on the disc's rim (default twice the thickness) and the slots' width (default the thickness) |
| `open_side` | a louver's open side, `left` (default) or `right` of its length seen from the side it stands out of |
| `direction` | `out` (default): the forms stand out of the sketch's face; `in`: out of the other surface (the face pressed in) |
| `angle` | the forms' length from the sketch's x axis (default 0) |
| `clearance` | how far every form keeps clear of the face's bends (default twice the thickness and the rules' bend radius) |
| `flat` | how the Flat Pattern draws the forms: `formed` (default: the outline on the face and the inner lines, a louver's or a lance's creases where its ends reach the top, a dimple's top, a knockout's slots, a flanged hole's hole and collar), `footprint` (the outer outline only) or `mark` (a cross at each point, along the form's axes) |

`tool`, `cutter`, `vertices` and `sketch` are left out of the saved
definition when not used. A built-in form takes only its own sizes
(`length`, `width`, `height` for a louver or a lance; `diameter`, `depth`,
`draft`, `radius` for a dimple; `diameter`, `tabs`, `tab_width`, `slot` for
a knockout; `diameter`, `height`, `draft` for a flanged hole) and needs the
ones without a default; another is refused (`a dimple takes a diameter, a
depth, a draft and a bend radius`). Sizes are measured on the side the form
stands out of.

**The built-in forms.** The sheet keeps its thickness: each form's other
surface is its standing surface offset by the thickness. A louver rises
across its width from its closed side to `height` at its open side, sheared
open there, and its ends ramp down to the face at 45 degrees along its
length; a lance is raised whole by `height` and sheared along both long
sides, its ends ramping at 45 degrees (a height below the thickness is a
half-shear); a dimple's wall slants by the draft to a flat top, its bends
round; a knockout cuts a ring of slots around its disc, broken by its tabs;
a flanged hole is a collar of the sheet's thickness with the hole through
it.

**A form of a component.** The tool body `T` is pressed in a thickness
thick, as a dimple is: `T` is joined (less anything below the sheet's
middle), and the region under `T`'s surface moved a thickness into the
material is cut: the box under the face, from the other surface, less the
air outside `T` grown by the thickness on every side
(`Kernel::offset_solid`, its corners sharp). The cutting body is cut as it
is. Both are made once in the component's coordinates and placed at every
point by the punch's frame (`u` the component's X, `v` its Y, `w` its Z).
A punch of a component's form takes no sizes of its own: a change of the
component's options (`set_component_parameters`) or of a parameter its
bodies use changes its bodies and the punch follows, as it reads them
where it is in the timeline (the component's features come before it).

**The sheet's state.** The body stays a sheet: the punch is kept in the
sheet's state (`sheet_state`'s `overlays`, `{"type":"punch","feature":…,
"panel":{…},"side":"front","points":[…],"u_axis":[…],"v_axis":[…],
"shape":{"form":"louver",…},"flat":"formed","clearance":4,"thickness":1}`,
the points and axes in the panel's chart, `side` the surface the forms
stand out of) and pressed again wherever the panel lies, so Unfold, Refold,
a flange, a later cut or a rules edit keep it. A component's form is kept
as `"shape":{"form":"component","tool":"F5.b0","cutter":"F7.b0",
"min":[-6,-6],"max":[6,6]}`: the box it covers on the face in its frame
(the tool's box grown by the thickness, with the cutting body's), its
footprint for the checks (edges, bends, other forms, beads) and for the
Flat Pattern's `footprint`; and the punch's `outline`, where the tool meets
the face (a section 0.0001 mm above it) and where the cutting body crosses
the sheet's middle, as lines, arcs and circles in the form's frame (a curve
of another kind as lines along it). A `sheet_fold` whose line leaves all of
a punch's forms on its moving side gives the punch to the moving panel.

**The Flat Pattern.** The Flat Pattern keeps the blank flat and lists the
forms (the `forms` of [flat_pattern](#flat_pattern)); the DXF draws them on
the layer `FORM`, as `flat` says. A
component's form draws its `outline` as `formed` (its footprint when it has
no outline); `mark` is a cross of half its reach, at most 2.5 mm a side, as
for the built-in forms. A sheet without forms has no `FORM` layer and an
empty `forms`. A sheet shown flat (`set_flat_pattern` with `shown`) shows
its forms as each punch's `flat` says: the application draws
`flat_pattern`'s `forms` on the pattern's viewed surface (`frame`), as the
DXF's layer `FORM` does.

**Face names:** the built-in form at the `k`-th point (from 1) has its
section curves keyed from `10000 k`: a louver's or a lance's section across
from `c<10000 k + 1>` (its hood), the surface under it from `+101`, its
section along from `+201` and the surface under it from `+301`; a dimple's
top from `+1`, the surface under it from `+501`; a flanged hole's collar
from `+1`, its hole from `+501`; a knockout's `j`-th slot (from 0) from
`+100 j + 1`. So the first louver's hood is `F10:side(c10001)`, the surface
under it `F10:side(c10101)`. A component's form at the `k`-th point names
the faces of its joined tool `<punch>:inst<2k-1>(<face>)` and those of its
cut tool `<punch>:inst<2k>(<face>)`.

**Refused, in words:**

- a sketch that is not on a flat face of the sheet (`a punch's sketch must
  lie on a flat face of the sheet`); a vertex off every flat face of the
  sheet (`a punch's vertices must lie on a flat face of the sheet, on its
  material`) or, with sketch points, off the sketch's face;
- a point off the face, or a form running over the face's edge, a hole or a
  cutout (`a punched form runs off its face`); a form nearer a bend of its
  face than the clearance (`a punched form is too near a bend of its
  face`); forms over each other or a bead of the face (`punched forms
  overlap`);
- sizes that make no form (a louver or a lance not longer than twice its
  height, a louver too low to open, a dimple without a top or whose bends do
  not fit, too many or too wide tabs, a draft of 90 degrees or more);
- other material of the sheet in a form's way, also from a later change
  (`other material of the sheet lies in the way of a punched form`);
- a Fold whose bend runs through a form or between the forms of one punch;
- a form of a component without a tool body (`a form of a component needs
  the component's tool body`), the sheet as its own tool, the same body as
  tool and cutting body, a tool or cutting body given to a built-in form,
  sizes given to a component's form (`a form of a component takes its sizes
  from the component's options, not from the punch`); a tool body that does
  not reach its component's XY plane, covers nothing on it or cannot be
  pressed in (not one solid: `the form's tool body could not be pressed
  into the sheet: make it one solid standing on its component's XY
  plane`); its bodies gone from the component at the punch (`the form's
  tool or cutting body is no longer in its component at the punch`).

In the application: Punch (`app/commands/SheetCommands.cpp`), with Form From
Component, its options, and vertices picked as points.

Code: `core/model/src/features/sheet_punch.rs` (the definition; `tool`,
`cutter`, `vertices`, the optional `sketch`), `core/model-leaves/src/sheet/punch.rs`
(the forms' sections, footprints and drawings; `PunchShape::Component`,
`SheetPunch::outline`), `core/model/src/sheet/folded/punch.rs` (the solids,
the checks, the rebuild, Fold; `place`, `component_tools`),
`core/model/src/sheet/flat.rs` (`FlatForm`),
`core/model/src/sheet/flat_dxf.rs` (`FORM`), `app/commands/SheetCommands.cpp`
(Punch), `app/MainWindowSheet.cpp` (`showFlatForms`), `app/OcctViewer.cpp`
(`setFlatForms`). Tests: `core.model` (`sheet/punch_tests.rs`: each form's
surfaces a thickness apart, the louver's opening, the knockout's slots,
footprints, outlines and marks, a component's form's footprint, outline and
mark, the refusals), `core.model.sheet` (`sheet_punch_tests.rs`: the state,
save and reopen, a size and a point edited, the Flat Pattern's forms in the
three ways and the DXF layer following them, a sheet without forms, the
refusals; `sheet_punch_form_tests.rs`: a library part with options as a
form at four points, kept, saved and reopened, following its option, the
Flat Pattern's three ways; a dimple at a vertex without a sketch; the
refusals), `cli.sheet_punch` (louvers and dimples at four points of plates
and of their flanges with OCCT, each a thickness thick, a later cut
rebuilding them, the DXF's form layer in the three ways, a form near a bend
and one off its face refused), `cli.sheet_punch_form` (OCCT: a component's
boss and pin at four points, the volumes, the boss's height changed), the UI
test `tools/ui-sheet-punch-test.sh` (dimples picked at four points, the
plate shown flat with the forms formed, as footprints and as center marks,
the form changed to a component's).

### sheet_bead

Bead presses stiffening ribs into a flat face of a sheet-metal body along
lines and arcs of a sketch on that face, with `add_feature` and
`edit_feature`, ordinary parameters, preview, Undo and persistence. The
geometry and its conventions are in
[docs/sheet-metal.md](../../../../docs/sheet-metal.md#bead-mitcad2645).

```json
{"type":"sheet_bead","body":"F3.b0","sketch":"F4","curves":["c1","c4"],
 "profile":"trapezoid","width":10,"depth":3,"angle":"60 deg",
 "direction":"in","ends":"run_out","run_out":12,"radius":1.5}
```

| Field | Meaning |
|---|---|
| `body` | the sheet-metal body |
| `sketch` | a sketch on the front or back surface of one of its flat faces (the bead's face) |
| `curves` | the sketch's lines, arcs and circles: the centre lines. Those meeting end to end make one bead; separate chains are separate beads of the feature |
| `profile` | `round` (default: a circular arc across, at most half as deep as it is wide), `u` (flanks normal to the face, a bottom of radius `width / 2`), `v`, `trapezoid` (flanks at `angle`, a flat crown) |
| `width` | across the bead on its face, between the lips' virtual sharps |
| `depth` | from the face to the crown's virtual sharp |
| `direction` | `out` (default): the face stands out, a rib on its side; `in`: the face is pressed in, the rib on the other side |
| `ends` | `round` (default: the section turned half a turn about the end) or `run_out` (a straight ramp from the face up to the crown) |
| `run_out` | a run-out's length along the centre line between its virtual sharps (default: the width) |
| `angle` | a trapezoid's flank angle to the face (default 60 degrees) |
| `radius` | the inside radius of the bead's bends (default: the rules' bend radius) |

The sheet keeps its thickness: across the bead the other surface is the
face's curve offset by the thickness (each bend of the bead has the inside
radius `radius`, so the face has `radius + thickness` where it is the
outside). Along a line the section is swept straight, about an arc it turns
about the arc's centre, a corner between two lines turns it on the corner's
outer side, a round end turns half of it half a turn. Corners may join lines
and arcs alike (the outline's inner side cut back where the offsets cross).

The body stays a sheet: the bead is kept in the sheet's state
(`sheet_state`'s `overlays`, `{"type":"bead","feature":…,"panel":{…},
"side":"front","chains":[…],"section":{…}}`, the centre lines in the
panel's chart) and pressed again wherever the panel lies, so Unfold,
Refold, a flange or a rules edit keep it. A `sheet_fold` whose line leaves a
bead on its moving side gives the bead to the moving panel (`panel` becomes
the fold's), so it folds with it. The Flat Pattern keeps the blank flat and
lists the beads (`flat_pattern`'s `beads`: `feature`, `direction` `up` when
the bead stands out of the viewed side, `outline` and `centerlines` as
lines and arcs in flat coordinates); the DXF draws them on the layer
`BEAD`.

**Face names:** element `k` of the bead (its lines and arcs in order, then
its corners and ends, from 1) sweeps the face's section curves as
`side(c<1000 k + j>)` and the other surface's as `side(c<1000 k + 500 +
j>)`, `j` from 1 at the first lip: a round bead's crown on its first line is
`F5:side(c1002)`, the surface under it `F5:side(c1502)`. A line across bends
counts as one element per face it runs on: a round bead's crown in the bend
its first line crosses is `side(c2002)`, on the face beyond `side(c3002)`.

#### Bead: free edges and holes

A bead may cross its face's free edges, running off the outline or across a
hole or cutout, made before or after it: it is pressed only on the face's
material (its joined tool cut down to the face's outline swept through the
sheet), so the form ends square to the face there, and a later `sheet_cut`
or hole through a bead cuts through the form. Such a bead must change the
sheet as it changes its face alone (a plate of the face's outline); the
Flat Pattern draws its outline and centre lines only on the face's
material.

#### Bead: across bends

A straight line of a bead may run across a bend of its face, at right
angles to the bend and right through it. Its centre line stays in the
panel's chart; past the panel it goes on as the sheet lies unfolded (a line
sketched on the panel's plane past the bend runs its remaining length along
the bend's developed strip and the face beyond; a line sketched across the
bend of an unfolded sheet lies where it was drawn). Each part is pressed on
the face it runs on, in that face's current place: in a folded bend the
section is turned about the bend's axis, `z` radial, so the face and the
surface under it follow the bend's inner and outer radii a thickness apart;
in an unfolded bend it is swept straight. A bead pressed towards the inside
of a bend needs an inside radius larger than its depth (`the bend's inside
radius of 2 mm cannot take the bead's depth of 3 mm`); pressed towards the
outside any radius above zero takes it. Arcs, corners and ends keep clear
of bends by half the width (a run-out end by its ramp too); a bead across a
bend keeps clear of the sheet's free edges and holes by half its width, and
must change the sheet as it changes the faces it runs on alone (those faces
and the bends between them). The Flat Pattern draws its outline and centre
line on through the bend's developed strip, at the developed length (the
bend's allowance), not cut at the seams.

#### Bead: refusals

Refused, in words:

- a sketch that is not on a flat face of the sheet (`a bead's sketch must
  lie on a flat face of the sheet`); curved faces and the faces of a Lofted
  Flange take no bead;
- a centre line that branches or doubles back, an arc tighter than half the
  bead's width, lines or arcs at a corner too short for the width;
- sizes that make no section (a round bead deeper than half its width, a
  trapezoid without a crown, bends that do not fit); a run-out the line at
  its end cannot hold;
- an end or corner within half its width of a bend (`the bead reaches a bend
  of its face at an end or a corner`), a bead running along a bend without
  crossing it (`the bead runs along a bend of its face`), a bend crossed at
  an angle or by an arc (`a bead crosses a bend only along a straight line at
  right angles to the bend`), a bend whose inside radius cannot take the
  depth of a bead pressed towards its inside, a bead across a bend near the
  sheet's edges or holes;
- a free edge running along the bead's lip within 0.01 mm without crossing
  it (`an edge or hole of the face runs along the bead's lip`), centre lines
  entirely off the face, beads that overlap (`beads overlap`), other
  material of the sheet in the bead's way (`other material of the sheet lies
  in the bead's way`, also from a later change that puts it there), and a
  Fold whose bend runs through a bead (`the fold's bend runs through a
  bead`).

Code: `core/model/src/features/sheet_bead.rs` (the definition),
`core/model-leaves/src/sheet/bead.rs` (the section, the centre lines, the outline),
`core/model/src/sheet/folded/bead.rs` (the solid, the checks, the rebuild),
`core/model/src/sheet/folded/bead_bend.rs` (across bends),
`app/commands/SheetCommands.cpp` (Bead). Tests: `core.model`
(`sheet/bead_tests.rs`: every profile's surfaces a thickness apart within
1e-9 mm, the chains, the outline, the refusals;
`sheet/folded/bead_bend_tests.rs`: a bead across a bracket's 90-degree bend,
its parts, the thickness within 0.000001 mm in the panels and the bend, the
radius refusal, the Flat Pattern's path), `core.model.sheet`
(`sheet_bead_tests.rs`: the state, save and reopen, edits, the Flat
Pattern's beads and the DXF layer, the refusals, a bead off the edge and a
corner with an arc drawn on the face's material), `cli.sheet_bead` (a
straight, an arc and an L-shaped bead on a plate: volumes, the thickness
measured between crown and the surface under it, a rules edit, the Flat
Pattern, a flange that rebuilds the sheet, a cut through a bead, a bead near
the flange's bend refused; on a second plate a bead off the edge, a corner
between a line and an arc, a cut across a bead, and a Fold that carries a
bead, each a thickness thick; on a bracket a bead across its bend a
thickness thick in the plate, the bend and the flange, its path on the Flat
Pattern, and one pressed towards the bend's inside refused) and the UI test
`tools/ui-scripts/sheet-bead.mitcad-ui`.

### sheet_perforate

Perforate cuts round holes on a grid through a sheet-metal body, as a
developed cut with every bend open, with `add_feature` and `edit_feature`,
ordinary parameters, preview, Undo and persistence. The geometry and its
conventions are in
[docs/sheet-metal.md](../../../../docs/sheet-metal.md#implementation-notes-mitcad461).

```json
{"type":"sheet_perforate","body":"F3.b0","diameter":5,"pitch":10,"margin":5,
 "pattern":"square","stationary":{"feature":"F3","slot":0},
 "outline":{"profiles":[{"sketch":"F4","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}}
```

| Field | Meaning |
|---|---|
| `body` | the sheet-metal body |
| `diameter` | the holes' diameter |
| `pitch` | the distance between neighbouring holes' centres |
| `pattern` | `staggered` (default) or `square` grid |
| `margin` | how far each hole's edge keeps from every edge, cut-out and bend tangent line (default: the diameter) |
| `stationary` | the panel whose chart, developed with all bends, holds the grid (default: the sheet's lowest panel, as the Flat Pattern's) |
| `outline.profiles` | optional: closed regions of one sketch on a flat face of the sheet (`r{t<n>}`: a whole text's letters), the field the holes fill; without it the whole sheet |

The grid starts at the developed material's lower left corner (with an
outline, the clipped outline's lower left), a margin and a radius in; a
hole is kept where it lies on a panel, on no bend, and `margin` or more
from every edge, cut-out and bend tangent line (with an outline, from its
outer and inner loops too). The outline's profiles are clipped to the
panels they lie on and follow those panels into the development. The holes
are generated curves `g<k>` of the feature. The feature tells how many holes
it cuts (`The perforation cuts <n> holes.`).

Refused: a diameter not above zero, a pitch at most the diameter or a
negative margin (`a perforation needs a positive diameter, a pitch larger
than it and a margin not below zero (diameter …, pitch …, margin …)`); an
open profile; an outline outside the sheet's flat faces (`the perforation
outline must overlap a flat face of the sheet`); a sheet whose overlays
have no developed form (a Straight cut through a bend or an inclined panel,
a fillet or chamfer the sheet keeps as an overlay: `Perforate needs the
sheet's developed form, …`); more than 100000 holes (`the
perforation would cut more than 100000 holes`, or `the perforation's pitch
is too small for the sheet's size` when the grid alone is too large).

Code: `core/model/src/features/sheet_perforate.rs` (the definition,
`check_sizes`), `core/model/src/sheet/folded/perforate.rs` (the grid).
Tests: `core/model-tests/sheet/src/sheet_more_tests.rs`,
`core/model/src/sheet/folded/perforate.rs` (the grid), the CLI fixtures
`sheet_contour`, `sheet_convert`, `sheet_perforate` with their reopen
passes, `sheet_perforate_outline` with a DXF check, `sheet_convert_tray`,
and the `.solidcraft` test designs `sheet-contour-perforate` and
`sheet-convert` (`cli.import_solidcraft`).

### sheet_convert

Convert to Sheet Metal: a body becomes a sheet of the rules, keeping its
uid. `face` is the first panel's front (slot 0), the material behind it; it
stays where it is. It takes its rules as a Face does: a `sheet_rules` uid,
or the rules' definition inline (a `sheet_rules` feature is then added just
before it in the same undo step). It is added and changed with
`add_feature` and `edit_feature`, takes ordinary parameters, previews,
undoes and is saved with the design; the geometry and its conventions are
in [docs/sheet-metal.md](../../../../docs/sheet-metal.md#implementation-notes-mitcad461).
The feature takes one of four routes, by the body and the fields given:

- with `bends`: the planar faces reached from `face` across the picked
  edges are the panels, each picked edge the virtual sharp of a bend
  ([Convert to Sheet Metal: a plate and picked bends](#convert-to-sheet-metal-a-plate-and-picked-bends));
- without `bends`, on a plate of the rules' thickness behind a planar face:
  the plate becomes one panel (same subsection);
- without `bends`, on a body that is no plate of the picked face: the bends
  the body has formed as cylindrical faces are found and kept
  ([Convert to Sheet Metal: across formed bends](#convert-to-sheet-metal-across-formed-bends)),
  walls that meet without a bend are ripped, hardware is set aside and
  countersunk holes are developed at one diameter
  ([Convert to Sheet Metal: walls that meet, items set aside and countersinks](#convert-to-sheet-metal-walls-that-meet-items-set-aside-and-countersinks));
- `face` on a cylinder or a cone, or `development` `triangulated`: the
  curved face is developed exactly
  ([Convert to Sheet Metal: cylindrical and conical faces](#convert-to-sheet-metal-cylindrical-and-conical-faces),
  [Convert to Sheet Metal: mitred gores and eccentric cones](#convert-to-sheet-metal-mitred-gores-and-eccentric-cones))
  or approximately
  ([Convert to Sheet Metal: approximate development by triangulation](#convert-to-sheet-metal-approximate-development-by-triangulation)).

```json
{"type":"sheet_convert","rules":"F1","body":"F5.b0","face":"F5:side(c1[c12,c4])",
 "bends":["E{F5:side(c1[c12,c4])|F5:side(c12[c10,c1])}"],"radius":3}
```

| Field | Meaning |
|---|---|
| `rules` | The sheet's rules: a `sheet_rules` uid, or the rules' definition inline. |
| `body` | The body converted; it keeps its uid. |
| `face` | The first panel's front (slot 0): a planar face, or a cylindrical or conical one (or a surface within 1e-6 mm of one). |
| `bends` | Edges between two planar faces that become bends (none: no picked bends). |
| `radius` | The bends' inside radius in place of the rules'. |
| `rips` | Edges picked as rips; each must be an edge the conversion rips anyway (below). |
| `corner_gap` | The gap between the faces at a rip, and the strip left out where a closed curved face is opened; default the rules' thickness, above 0. |
| `miter` | How the faces meet at a rip: `bisect` (default), `earlier_runs_past` or `later_runs_past` (earlier and later in the order the faces are reached). |
| `development` | `exact` (default) or `triangulated`. |
| `triangles` | The triangles of a `triangulated` development: a whole number from 2 to 4000, default 64. |
| `faces` | Further faces developed with `face` by triangulation; refused without `triangulated`. |
| `countersinks` | The diameter a countersunk hole through the sheet is developed at, without `bends`: `smallest` (default) or `largest`. |

#### Convert to Sheet Metal: a plate and picked bends

Without `bends` the body must be a plate of the rules' thickness behind the
face: the sheet built from the face must have the body's volume and centre
of mass. Otherwise, and when the body has no formed bends
([below](#convert-to-sheet-metal-across-formed-bends)), the refusal names
the body's whole volume divided by the face's area as such: an average over
the whole body, no measured wall thickness (`the body is not a plate of its
rules' thickness … mm behind the face: the body's whole volume divided by
this one face's area is … mm, …`). A picked rip on such a plate is refused
(`a rip edge must lie between two of the converted faces; without bends only
the picked face is converted`).

With `bends` (edges between two planar faces), the faces reached from
`face` across them are panels with the rules' thickness behind them, each
bend edge the virtual sharp of a bend of `radius` (default: the rules').
Panel `k` is the k-th face reached (slot 0 the picked face), bend `k` the
bend that reached panel `k+1`. The bends of `bends` are sharp edges of the
body.

Every other edge between two panels is a rip (a tray from a solid: the base
picked, its four edges the bends, the four corners ripped). `rips` may name
such edges too; each must lie between two panels and not be a bend. At a
rip the panels are cut apart as the walls of a flange on several edges are
at a corner ([sheet_flange](#sheet_flange)): `miter` and `corner_gap` say
how. A panel is cut normal to its surfaces where the cutting plane meets the
surface that reaches further. The bends at a rip's ends end square where all
their material clears that plane, the panel before them cut back to the
tangent line beside them (a corner relief). A bend runs only as far as both
its faces reach its tangent lines: a wall whose ends are not square to its
bend (a vertical side wall on an inclined base) converts, running past the
bend at one end and ending short of the edge's end at the other.

```json
{"type":"sheet_convert","rules":"F1","body":"F2.b0","face":"F2:bottom",
 "bends":["E{F2:bottom|F2:side0}","E{F2:bottom|F2:side1}",
          "E{F2:bottom|F2:side2}","E{F2:bottom|F2:side3}"],
 "corner_gap":1,"miter":"bisect"}
```

Refused: a face across a bend that is not planar, a bend edge that is not
straight, does not join the picked face through the others or closes a loop
(leave it out of the bends to rip it open), a picked rip that is no edge
between two panels or is a bend (`a rip edge must lie between two of the
converted faces, and not be a bend`), a rip whose cut takes a face away
whole, faces at a bend that leave no room for it along the edge.

Code: `core/model/src/features/sheet_convert.rs` (the definition),
`core/model/src/sheet/folded/convert.rs` (`plate`, the picked bends and
rips). Tests: the CLI fixtures `sheet_convert`, `sheet_convert_reopen` and
`sheet_convert_tray`.

#### Convert to Sheet Metal: across formed bends

`sheet_convert` with no `bends`, on a body that is no plate of the picked
face, converts across the bends the body has formed as cylindrical faces
(an imported sheet-metal component, which comes in as a solid with its
bends). From `face`, each cylindrical face tangent to a panel along a
straight edge of its axis' direction that leads on, tangent along another
such edge, to one flat face is a bend, and that face the next panel, its
front on the same side of the sheet.

```json
{"type":"sheet_convert","rules":"F1","body":"F3.b0","face":"F3:side(c1[c12,c4])"}
```

The bend keeps the body's geometry: its inside radius is the body's (the
front cylinder's radius on the bend's inside, less the thickness on its
outside); the face after it is placed by the flange construction from the
tangent line and must lie in the body's plane. The bends are developed by
the rules' allowance at that radius, the faces' holes and cut-outs in the
panels' outlines.

- **Tangent lines of other lengths.** The flat faces on the two sides of a
  bend may touch it over different stretches of its axis (shorter, longer
  or offset): the corners of a tray whose walls run past its base, where
  the bend's ends are cut obliquely across it. The bend's strip runs along
  each tangent line as far as the face there does, its ends joining the
  ends of the two edges: straight lines in the development, helices on the
  bend's two cylinders (the strip of a fold across edges oblique to its
  line). Where both faces run the whole bend the strip is a rectangle. A
  face touching a bend along no length is refused (`a flat face beside a
  formed bend touches it along no length`).
- **Return folds.** A bend whose face after it runs straight back along the
  face before it is a bend of 180 degrees to the side of its axis (positive
  where the front is its outside): the open hem of a flange (one bend of
  180 degrees whose inside radius is half the gap between the walls),
  developed by the rules' allowance as that hem is. A bend that does not
  turn, or turns away from its axis's side, is refused (`a formed bend does
  not turn between its flat faces by an angle of more than 0 and at most
  180 degrees about its axis`).
- **Ends that are not straight.** A bend whose ends are not straight
  between its tangent lines' ends (within 0.01 mm, the import's tolerance:
  an end in two oblique pieces meeting on the bend's middle, an end cut
  across the bend at a mitred corner of two flanges' bends) has the strip
  of the body's own bend faces: its front cylinder's faces as the geometry
  kernel develops them into the bend's chart
  (`Kernel::sheet_cylinder_footprint`, exact: no curve sampled or
  approximated), between the tangent lines. Bends whose ends are straight
  are developed by their tangent lines as above.
- **Bends longer than the faces beside them.** A bend may run on past the
  end of the flat face before it, of the face after it or of both, at one
  end or at both: its cylinder's edge along the tangent line is free there.
  Its strip is then the body's own bend face as above, with the free pieces
  in its ends, and each panel ends where its face does. The two seams cover
  only the stretches where a panel meets the bend, the bend's
  `axial_interval` ([sheet_state](#sheet_state)) all its material, and the
  Flat Pattern's outline keeps the free ends. A face that meets one bend
  cylinder in several stretches (a cut-out of the face up to the tangent
  line that leaves the cylinder whole) is still refused.
- **Bends split by a cut-out.** Coaxial pieces of a front cylinder between
  the same two flat faces (a hole or cut-out across the whole bend) are one
  bend with a stretch for each piece, as a fold across a cut window has
  them; its strip is the pieces' faces as they develop. A piece of a bend
  that leads from the same panel, over the same cylinder, to a face in the
  plane of the face the first piece leads to makes that face a piece of the
  same panel: a window cut across a run of bends and panels (a wrap whose
  bends and the panels between them a cut-out crosses entirely) gives each
  panel an outline of one region per piece, the bends found from it are
  split the same way, and the sheet is the run's two sides with the window
  between them, as one flat strip with a window folds. Refused in words,
  with the bend's face painted: a bend split in pieces that a rip where
  walls meet would also shorten, and a split bend whose pieces do not end
  where its flat faces' edges do.
- **A hole or pocket inside a bend.** Where a bend's cylinders do not cover
  its strip, the inner loops of the body's faces on the bend's front and
  back cylinders (a hole drilled into the bend, through it or blind, square
  to a flat face rather than to the bend) are read in the bend's developed
  coordinates (the angle times the neutral radius, from the faces' own
  parameter curves), and what either cylinder lost is cut through the
  bend's thickness square to the material, as an ordinary cut across a bend
  with square walls is (`sheet::rederive`: the bend opened beside a panel it
  joins, the cut made in that plane, the bend folded again). The Flat
  Pattern has the hole developed at the bend's neutral radius. The
  cylinders' faces with their holes must cover the strip, else the strip's
  refusal stands (a cut-out reaching the bend's edges is no hole inside
  it). A hole drilled across a return fold is cut through the fold at its
  two openings. Warning: `a hole or pocket inside a bend does not go
  through the sheet square to it: the sheet cuts it through the bend's
  thickness, square to the material, and the Flat Pattern develops it at
  the bend's neutral layer`.
- **Faces leaning a few degrees off square.** A face beside a flat face
  that leans off square to it by at most 5 degrees (ends cut across a bent
  component from a sketch on its wall, square to the wall and a few degrees
  off square to the base) is cut square: the sheet is cut along the picked
  side's edges (the faces' outlines on that side, the bends' strips between
  their tangent lines: straight in the flat at the ends' true angle,
  helices on the bends). Warning: `faces at the edges of the sheet lean up
  to … degrees off square to it: the sheet is cut square to its faces
  there, along the edges of the picked face's side`. The hole and lean
  warnings are in words only: the faces they are about are the body's
  before the conversion, which the sheet replaces.
- **Faces leaning more than 5 degrees.** A face leaning more (a bevelled or
  chamfered edge, an end sawn across both flanges and the bend), a cone (a
  countersink beside a flat face, unless taken as a countersink below) and
  a hole drilled at a slant are refused naming the face: `a face of the
  body beside one of its flat faces is cut … degrees off square to it: a
  sheet's edges, holes and rounded corners are cut square to its faces, so
  the body is no such sheet there`, and `… is cone-shaped (a countersink):
  …`. A bend's end cut across it on such a plane is refused with this
  message, not as a bend whose cylinders are not its strip. The limit is a
  rule of the sheet: a sheet's side faces are normal to its material (each
  chart's region swept through the thickness); a cut whose walls are not
  normal is held only as an overlay on the solid, which the Flat Pattern
  refuses, and cutting such an end square would make a sheet that is not
  the body (a wedge up to the thickness times the lean's tangent short of
  it). Edges that keep an angle through the thickness, with a Flat Pattern
  that develops them, would be a feature of their own.

**The check.** The sheet must be the body: its volume and centre of mass.
When it is not, the refusal says why where it finds it, with the face
painted:

- a bend's cylindrical face whose area is not the strip's at its radius
  (`radius x sweep x the mean length of the two tangent lines`, the front
  face alone, the other cylinder's faces together): `a formed bend is not
  the strip between the edges of its flat faces: a cylindrical face of it
  covers … mm², the strip … mm²; a hole or a cut-out in the bend, or ends
  not cut square across the sheet, keep it from developing exactly`;
- a face beside a flat face cut off square or cone-shaped (above);
- otherwise the volume refusal; across formed bends with ripped walls,
  items or countersinks: `the body is not a sheet of even thickness across
  its formed bends, besides the walls ripped where they meet, the items set
  aside and the countersunk holes: …`.

A body of exact edges is compared exactly. A body whose faces are stored
trimmed by approximated curves does not close exactly, and the integrals of
its faces miss the strips along those edges (an imported bend's end cut
obliquely across it may be a cubic patch whose rails approximate the bend's
arcs up to 0.05 mm inside its cylinders, its edges carrying that
tolerance). Where neither reason above is found, the sheet and the body are
then compared as the `.ipt` import compares an item's change with the
file's (`Kernel::changed_volume`): the faces that differ, integrated about
one point, must agree within the slack their edges' tolerances leave (a
third of each edge's length times its tolerance beyond 1e-7 mm times its
distance from that point), and the centres of mass within twice that slack
times the body's size over its volume. Where a hole inside a bend is cut
square, the sheet may also differ from the body by the cuts' material (each
cut's developed area times the wall between the two cylinders; none where
the hole already went through square); where leaning faces are cut square,
by the wedges between those faces and the square cut (for each face half
the thickness times its area times the sine of its lean); the centres of
mass by twice that over the body's volume times its size. A leaning face
whose wedges do not account for the difference is refused as a face cut off
square.

Refused also, in words, with the bend's cylindrical face painted:

- a formed bend with no cylindrical face about the same axis on its other
  side (`… the body is not a sheet of even thickness there`);
- a wall of another thickness than the rules': the message gives the
  wall's thickness measured between the bend's two cylinders, so that rules
  of that thickness can be chosen;
- `radius` other than the bend's inside radius (the message gives it), or
  rules whose bend (a crease table) gives another radius;
- a bend that meets more than one flat face on its far side;
- formed bends that close a real loop (`the formed bends of the body close
  a loop: a flat sheet cannot fold into it`).

Code: `core/model/src/sheet/folded/convert/formed.rs` (`reach`, `convert`,
`body_strip`, `snapped`, the strip, lean and countersink checks, the
slack of approximated edges). Tests: CLI `sheet_convert_formed` (an L, t=2,
K=0.3, its outer corner rounded 5 and its inner corner 3, a hole of 10
through the base and a half-round notch at its end, picked on its outer
bottom face: volume `6000 + 125 pi`, bend radius 3, signed angle 90
degrees, Flat Pattern area `3000 + 52.5 pi`, and on its inner face, the bend
turning the other way; an own radius of 1, rules 3 thick and the inner
round suppressed refused); `sheet_convert_formed_channel` (a C channel 1.6
thick, inside radius 1.6, rules K 0.47: the web reached across the first
bend and the top flange across the second, picked on the base's inner and
outer faces, bends -90 and +90 degrees, Flat Pattern `8232 - 44.330625
pi`); `sheet_convert_formed_trimmed`
([tools/cli/ctests/sheet-convert-formed-trimmed.cmake](../../../../tools/cli/ctests/sheet-convert-formed-trimmed.cmake):
the trapezoid of `sheet_fold_oblique` folded 90 degrees, its tangent lines
`50 - 0.9 pi` and `50 + 0.9 pi` long, converted from the narrow side's
front and back into one bend of radius 3 with the blank 1000, and with K 0.5
into `1000 + 10 pi`); `sheet_convert_formed_hem` (a flange folded back 180
degrees, inside radius 1, t 2, K 0.3, made of a box and two cylinders:
signed angle `pi` picked outside and `-pi` inside, the blank `3000 + 80
pi`; a hole drilled across the fold converts, cut through the fold at its
two openings, with the warning); `sheet_convert_formed_bend_hole` and
`sheet_convert_formed_lean`
([tools/cli/ctests/sheet-convert-formed-off-square.cmake](../../../../tools/cli/ctests/sheet-convert-formed-off-square.cmake):
an L angle 2 thick, inside radius 2, K 0.4, with a blind hole of 2 drilled
square to its base into the bend's outside, picked on either side: the
sheet less the cut through the wall and the blank less the hole developed at
the neutral radius, with the warning, exact with the hole suppressed; the
same angle with both ends cut 2 degrees off square to its base, picked on
either side: its volume and the blank `48 (60 + 1.4 pi)`, with the warning;
ends 10 degrees off square refused); `sheet_convert_formed_kinked_end` (a
V end with its kink on the bend line) and `sheet_convert_formed_split`
(the window of `sheet_fold_window` across the bend), both from either side;
`sheet_convert_formed_past_ends`
([tools/cli/ctests/sheet-convert-formed-past-ends.cmake](../../../../tools/cli/ctests/sheet-convert-formed-past-ends.cmake):
the L of `sheet_convert_formed` with its faces cut 10 short of the bend's
end, both and then the base alone: the bend 50 long, its seams 40, the blank
`2400 + 90 pi`; a window up to the tangent line refused);
`cli.sheet_convert_formed_2150_reported` (a reported STEP enclosure with
bends 254 long between faces 244 long: ten bends, its blank and the places of
its openings; skipped without the archive);
`cli.sheet_convert_formed_1329_reported`
(`tools/cli/sheet-convert-formed-1329-reported-test.py`: four reported
components imported as the report opens them, with their imported rules,
picked on either side of the largest face: a cover with six bends and a
hood with four, their blanks 26515.0866 and 54851.8076 mm²; a door with four
bends of 2.5, a blind hole drilled into a bend, its blank 176579.0704 mm²
with the hole's warning; a bracket with two bends of 2, ends cut about 2
degrees off square, its blank 5746.4340 mm² picked inside and 5744.8913 mm²
outside, with the lean's warning; skipped without the archive);
`cli.sheet_convert_formed_1562_reported` (four reported components and a
reported flat blank, each converted component's own bends' inside radii
printed beside its rules' radius; a reported wrap whose window crosses a run of bends
and panels converts with its Flat Pattern; a reported leg whose ends are
sawn 12.5 degrees off square across its flanges and bend is refused naming
the face cut off square; skipped without `MITCAD_MITCAD_REPORTED`).

#### Convert to Sheet Metal: walls that meet, items set aside and countersinks

`sheet_convert` with no `bends`, across the bends the body has formed and on
a plate, converts sheet-metal components that arrive (as STEP files, for
example) with more on them than the sheet. Each change succeeds with a
warning in words whose places (points) show on hover; whatever else keeps
the body from being a sheet still refuses it.

```json
{"type":"sheet_convert","rules":"F1","body":"F3.b0","face":"F3:side(c1[c12,c4])",
 "corner_gap":2,"miter":"bisect","countersinks":"largest"}
```

- **Walls that meet without a bend** (closed corners: two flanges joined at
  a corner with no relief; an end wall resting on a flange; a flange
  running into another's bend), across formed bends, are found where the
  body's faces meet: an edge between the front or back face of one panel (a
  plane a thickness behind its front, facing the other way) and the front
  or back face of another panel no bend joins to it, or a cylinder of a
  bend that is not its own. Two panels that both end there are ripped as at
  a rip of picked bends
  ([above](#convert-to-sheet-metal-a-plate-and-picked-bends)): on the plane
  bisecting their faces through the line their front planes meet on, half
  the `corner_gap` (default: the thickness) off it each way, or one running
  past the other as `miter` says. A panel that ends on the face of another
  running on past it on both sides ends the gap short of that face; a bend
  that ends on a panel's face (its axis square to it) does too; a panel
  resting on another's bend is cut back the gap from where it touches it.
  The bends beside such a place end where their sections keep to what the
  panels cut there keep to: each tangent line as far as the whole section
  there does, the end straight between them in the development (a helix on
  the cylinders) where every section between does too (checked at 16
  stations), else square where all the bend's material does. A panel's
  tangent line past the bend's end is cut back the gap (a relief), all
  panels before any bend is made. Each place where two panels are cut apart
  is a corner gap of the sheet. Warning: `walls of the sheet that meet
  without a bend between them are ripped apart by the Corner Gap at <n>
  places, …`. `rips` are taken: each must be an edge of such a place, else
  `a rip edge must lie where two walls of the sheet meet without a bend
  between them`. Refused in words: a gap of 0, walls that pass through each
  other, walls face to face, a rip that leaves no room for a bend.
- **Hardware and formed features** (nuts, studs and standoffs fused into
  the body; embossed bosses, formed countersinks, dimples): the body's
  faces that are none of the sheet's (its panels' front and back faces, its
  bends' cylinders and the faces beside them, the faces along a panel's
  edges and holes: square to it, or leaning at most 5 degrees, within its
  thickness) make up pieces of their own. A piece that reaches out of its
  panel's thickness and meets only the panels' faces (no edge of the sheet,
  no bend) is an item, set aside; pieces of one item on a panel's two faces
  (a boss's recess and bump) are one item where their boxes meet. The sheet
  and its Flat Pattern keep the hole an item leaves through the sheet: the
  smaller of its loops on the panel's two faces. Warning: `<n> items on the
  sheet are set aside as forming operations: …`.
- **The mounting hole of fused hardware.** A press-in nut's shank is
  shorter than the sheet is thick, so the body keeps the wall of the
  mounting hole between the sheet's face and the shank's end. A face along
  the panel's holes (square to it, within its thickness), or a face in the
  plane of its back, that borders an item and otherwise only the panel's
  front or back faces (a back face only the back) is the item's: the wall
  above a shank's end, the end of a shank flush with the back whose seam
  stays. The item then meets the panel along the mounting hole, and the
  sheet keeps the smaller of its loops: the mounting hole, larger than the
  bore, where the head sits on the other side.
- **Hardware with no trace of its mounting hole.** A shank flush with the
  sheet's face is merged into it by the join, and the item's loop there is
  its bore. Where the loop the sheet keeps is a circle whose item face runs
  on past the panel's other face, and points along its axis across the
  whole item all lie outside the body (`Kernel::points_inside`; a boss's
  recess has a bottom), the hole kept is the item's own bore, and the
  conversion warns in words, its places the items: `an item set aside is
  fused into the sheet with no trace of the hole it is mounted in: the sheet
  and the Flat Pattern keep its bore, which may be smaller; cut the mounting
  hole there with a Hole of its diameter` (`<n> items set aside are …` for
  several). A Hole or an Extrude cut through the sheet afterwards keeps it a
  sheet with the cut in its Flat Pattern.
- **Countersunk holes through the sheet**: a piece of cones about one axis
  square to its panel, within its thickness, is a countersink; the front
  face's circle about that axis becomes the cone's smallest (`countersinks`
  `smallest`, the default) or largest (`largest`) radius within the sheet.
  Warning: `<n> countersunk holes are developed as round holes at their
  smallest diameter within the sheet: …` (`largest diameter` with
  `largest`).

The same items and countersinks are taken on a plate (no bends formed). The
sheet is then checked against the body except where those are: the
material one has and the other lacks (`Kernel::removed_material`, each way,
worked out where they differ by more than 0.01 mm) must lie in the boxes of
the items (their faces' boxes grown by the thickness), the countersinks and
the rips (their edges' box grown by the largest bend's radius, twice the
thickness and the gap), all but the slack of the body's edges' tolerance and
the material of the cuts of holes inside bends. A body that differs
elsewhere is refused (`the body is not a sheet of even thickness across its
formed bends, besides the walls ripped where they meet, the items set aside
and the countersunk holes: …`; on a plate `the body is not a plate of even
thickness behind the face, besides the items set aside …`).

Code: `core/model/src/sheet/folded/convert/contacts.rs` (the places where
walls meet: `find`, `panels_meet`, `bend_meets`),
`core/model/src/sheet/folded/convert/aside.rs` (`analyse`: the faces taken
into an item, `Loop`, `explained`, `Zone`, `bore`, `Aside::warn`),
`core/model/src/sheet/folded/convert/formed.rs` (`convert`: the rips cut,
the bends' ends, `section_limit`, the reliefs, the check) and
`core/model/src/sheet/folded/convert.rs` (`plate`).

Tests, in [tools/cli/ctests/sheet-convert-formed-4088.cmake](../../../../tools/cli/ctests/sheet-convert-formed-4088.cmake):
`cli.sheet_convert_formed_closed_corners` (a 60 × 40 × 20 box shelled 2
with its top open, its bottom edges rounded 5 outside and 3 inside: four
formed bends, its corners ripped Bisect by the thickness, the sheet's
volume and blank, a picked corner rip taken, a picked rip where no walls
meet refused), `cli.sheet_convert_formed_touching` (a channel whose lip
rests on its base, the lip ending the gap short of it) and
`cli.sheet_convert_formed_aside` (an L with a nut, an embossed boss and two
countersunk holes, each case's volume and blank, the countersinks at their
smallest and their largest diameter, the bore warning; DXF exported). In
[tools/cli/ctests/sheet-convert-formed-4189.cmake](../../../../tools/cli/ctests/sheet-convert-formed-4189.cmake):
`cli.sheet_convert_formed_nut_mounting_hole` (the L of
`sheet_convert_formed_aside` with a mounting hole 5, a nut's shank 5 from
0.5 above the outer face and its head 8 on the inner face, its bore 3: the
sheet and its blank with the hole 5; a nut without a trace of its hole, the
bore 3 and the warning: `cli.sheet_convert_formed_aside`).

#### Convert to Sheet Metal: cylindrical and conical faces

```json
{"type":"sheet_convert","rules":"F1","body":"F3.b0","face":"F3:side(c2[c1,c3])","corner_gap":2}
```

A `face` on a cylinder or a cone (no `bends`, no `rips`; stored so, or as a
spline or another surface within 1e-6 mm of it), with every other face of
the body on the same surface (a cylinder split into pieces), becomes the
one panel (slot 0) of a sheet whose chart is the faces developed at the
neutral surface of the rules' K-factor (K = 0.5 for kerf-bend rules;
measured allowances are refused, as they do not apply to rolled material):
a cylinder unrolled (`u` the angle times the neutral radius, `v` along the
axis), a cone unrolled into a fan about its apex (`SheetEmbedding::Cone`,
lengths and angles of the neutral cone kept). Its outline and holes are the
faces' edges developed and the pieces united: generators and circles round
the axis from their exact ends (lines, a cone's circles arcs about the
apex), other edges as B-splines within 1e-8 mm of their exact development.
A closed face (once round, or pieces that meet again round the axis) is
opened at its seam: a strip `corner_gap` wide (default: the thickness;
above 0) along the seam's generator is left out, half each side.

The body must be a plate behind the face: the sheet of the whole face has
the body's volume and centre of mass, or every other face of the body lies
on the surface the thickness behind the face or is a wall meeting it and the
face; in the second case the walls (a hole drilled along one direction) are
cut normal to the material, as in the flat pattern, and the feature warns by
how much the sheet differs from the body. The Flat Pattern is the chart laid
in the plane touching the face at its first boundary point.

Faces of another surface are refused naming them: one that bends two ways
(a sphere, a torus, most spline faces; the Gaussian curvature reported)
cannot be laid flat without stretching; a spline face that bends one way
but is no cylinder, cone or cone of generators through one apex
([below](#convert-to-sheet-metal-mitred-gores-and-eccentric-cones)) is no
surface the exact development takes (`development` `triangulated` lays it
flat approximately). A curved face across a bend is refused too. Ordinary
features on a curved sheet take its sheet meaning away (make holes before
converting).

Code: `core/model/src/sheet/folded/curved.rs`. Tests: the CLI fixtures
`sheet_convert_curved`.

#### Convert to Sheet Metal: mitred gores and eccentric cones

```json
{"type":"sheet_convert","rules":"F1","body":"F22.b0","face":"F22:side(c1)"}
```

**Oblique cuts.** On the gore of a mitred elbow, an edge of the face that is
no generator and no circle round the axis (an oblique cut) and whose face
across it is a plane meeting the generators is developed where that plane
meets the neutral surface, each point moved along its generator, and a
generator ending at it ends there too: a gore of a tube of neutral radius
`r` cut at the angle `a` keeps the known stretch-out, the cut `r tan(a)
cos(s / r)` off a straight line at the developed length `s` from the heel.

**Eccentric cones.** A face stored as a spline or a ruled surface whose
straight lines meet at one apex over a circle (an eccentric cone or
frustum, such as a ruled loft between two circles in parallel planes)
becomes the panel of a sheet whose chart (`SheetEmbedding::ObliqueCone`,
`ObliqueConeEmbedding`) is the development of its neutral surface by its
generators: each generator keeps its length, the developed angle between
neighbouring generators is the angle between them, and the curve the
generators start from on the neutral surface (no cone: the apex moved along
the cone's normals) develops as it is. Its plate check is the kernel's (the
faces behind the front at the thickness along the cone's normals, the rest
walls meeting both). Closed, it is opened at its seam as a cone is. The
faces next to the picked face that lie on the same cone (the same apex and
generators, within 1e-5 mm), such as the two faces of a loft between two
circles each drawn as two arcs, are part of its panel: developed together by
their generators, joined along their shared generators, and a closed set of
them is opened where they meet again. A ruled surface whose lines do not
meet at one point is refused naming it.

**Elbows modelled as one body.** Each gore converts as a body of its own.
On a gore of a mitred elbow modelled as one body (the gores joined, or
segments combined), when the picked cylinder or cone meets another cylinder
or cone at a mitre joint (an edge between the two in one plane, their axes
at an angle whose sine is at least 1e-3), the faces reached from the picked
face across joint after joint are the gores' fronts, the body is split at
every joint's plane, and each gore converts as its own sheet as a gore body
does (its cut ends developed where their planes meet the neutral surface).

```json
{"type":"sheet_convert","rules":"F1","body":"F32.b0","face":"F32:side(c2[c1,c3])"}
```

The picked face's gore keeps the body; every other gore becomes a body of
the feature (`F48.b0`, `F48.b1`, … in the order of their faces' names) in
the body's component, its panel slot the next number. Each has its own Flat
Pattern, the joints the seams between their blanks. A joint's plane that
also crosses another part of the body (an elbow turning through more than
half a turn) is refused in words (`… joint also crosses another part of the
body; split the body into its segments …`).

Code: `core/model/src/sheet/folded/curved.rs`. Tests: the CLI fixture
`sheet_convert_mitred` (an elbow of three gores joined into one body, a
frustum of two faces, half and whole) and `geometry.sheet_mitred_oblique`
(the two faces' generator and edge lengths at the neutral surface).

#### Convert to Sheet Metal: approximate development by triangulation

```json
{"type":"sheet_convert","rules":"F1","body":"F5.b0","face":"F5:side(c1[c4,c2])",
 "development":"triangulated","triangles":96,
 "faces":["F5:side(c3[c2,c4])","F5:side(c2[c1,c3])","F5:side(c4[c3,c1])"]}
```

With `development` `triangulated`, faces that do not lie flat exactly (a
square-to-round or rectangle-to-round transition's warped faces, a loft's
faces between two sections) are laid flat approximately, as duct work lays
them out. `face` and the further `faces` (each joined to the next along a
whole edge across the strip they form, in any order; a face that does not
continue it is refused naming it) are cut by straight lines from one edge
of the strip to the other (the faces' shared edges, a loft's lines between
its sections) into thin quadrilaterals, each split along its shorter
diagonal, and the `triangles` (shared by the faces' lengths) are laid flat
one by one, keeping their sides' lengths at the neutral surface (the rules'
K-factor from the faces' inner side). A strip that closes on itself is
opened at the first face's first edge across it, `corner_gap` (default the
thickness, above 0) wide. The body must be a plate of the thickness behind
the faces (its volume within 3 % of theirs; else `… pick every face of its
front, or split the body first`). Without `triangulated`, `faces` is
refused; with it, `bends` and `rips` are. One flat, cylindrical or conical
face asked to be triangulated is developed exactly, with the information
`the face is flat, cylindrical or conical and lies flat exactly: it is
developed exactly, and the approximate development is not needed`.

The feature informs how approximate the pattern is, for example `laid flat
approximately by 96 triangles: lengths along its edges differ from the
faces' by up to 0.012 mm, across it by up to 0.087 mm`. The Flat Pattern
gives the same as its `approximation` (`method` `triangulation`,
`triangles`, `edges`, `across`, `seam`, `holes`, `folds`;
[flat_pattern](#flat_pattern)), and `export_flat_pattern_dxf` with
`"folds": true` writes the fold lines. The folded body stays as it was;
sheet features refuse the sheet (`the sheet is laid flat approximately, by
triangulation: …`), `flat_point` has no place on the body for it
([flat_point](#flat_point)), and ordinary features take its sheet meaning
away. The kernel samples each face over its parameters
(`Kernel::sheet_face_grid`, with `edge_steps` for the boundary).

- **Holes and faces cut out of their surfaces.** Faces may have holes and
  may be cut out of a larger surface (their outer boundary off their
  surface's parameter lines). Each point of a face's boundary, sampled with
  the face, is laid out with the triangle of its strip it lies in, keeping
  its place on the triangle's plane. A hole becomes a hole of the pattern;
  the edges of a face cut out of its surface make the pattern's outline
  with the other faces' edges, joined end to end (refused when they do not
  join: such a face must keep the whole edges it shares with the faces
  beside it). Every such edge is measured as the strip's edges are and
  counts in `edges`. Fold lines are kept only where there is material.
- **Faces meeting at an angle.** Where two faces meet at an angle, their
  points at the neutral surface behind the edge they share lie apart; the
  strip runs through their mean, the difference shared out evenly along
  each face, so the pattern near such an edge does not depend on the
  count, and `edges` falls with more triangles. `across` does not: on faces
  that are not developable a pattern keeping the rails and the rungs
  stretches the lines between the rails, and fewer, wider triangles hide
  part of that stretch, so `across` climbs with the count towards the
  faces' own stretch and settles there (a transition offset 1 mm behind
  its faces: 1.129 mm at 24 triangles, 1.346 at 48, 1.384 at 128).
- **Planar faces among curved ones.** A planar face (its sampled points
  within 1e-6 mm of one plane: the triangles of a square-to-round built of
  planes and cones, the trapezoids of a tapered duct) is laid out between
  two edges of its outer wire: the straight edges it shares with the faces
  beside it (the same ends within 0.01 mm as a straight edge of a planar
  neighbour or a bounding line of another face's grid). With one such edge
  (the strip ends with the face) the strip leaves a triangle at its
  opposite corner and a face of more edges at the edge across from it. Its
  grid runs between those edges, its two other sides at equal steps of
  their length, its lines across straight; its holes are placed in that
  grid.
- **Fans: edges that meet.** A strip whose two edges meet where it starts
  lays its first quadrilateral as one triangle (the pattern's y axis then
  runs to the next straight line's far end). Where the edges meet at a
  straight line across the strip that has shrunk to a point between its
  ends (two faces that meet at a point, such as a loft between two sections
  that touch there), the strip is split at that point into two fans: the
  one before ends at the point, the next starts from it, laid beside the
  first and turned about the point so that its corner there opens away from
  the first's. The pattern is one outline that passes through the point
  twice, touching itself there only; both fans are measured as any strip is
  and count in `edges` and `across`. The pattern is laid K t behind the
  faces: where the edges meet on the faces, the faces' points behind them
  are moved to one point by a shift shared out along each face, so the
  edges behind them stay smooth up to the point; the kernel's grid gives a
  fan's tip the surface's normal also where its side collapses to the point
  only within a rounding (the derivative across it is noise there). A
  meeting point inside one face is split only where a line of the face's
  grid across the strip runs through it; a line across shorter than 0.01 mm
  passes through the point, and two lines across that point more than a
  right angle apart pass on either side of it. Refused: edges that run
  together over a stretch (`the strip's edges meet along a stretch of it:
  …`), and edges that meet at a point inside one face that no line across
  the strip of that face's grid runs through (between two of its lines, or
  on a line that is not one of the strip's straight lines across), the face
  shown: `the face's edges meet at a point inside it that no line across
  the strip runs through: …; split the face at that point (…)`.
- **Fans as pieces of the pattern.** A pattern split where its edges meet
  is two fans touching at that point. Its material is a region of each fan
  (the outline's lobes, each through the point once, with the holes inside
  it), and its Flat Pattern builds a blank of each fan and shows them
  together (the kernel builds no one sheet of material that touches itself
  at a point); `area` and `volume` are both fans'.
- **Square-to-round of triangles and cones.** A die formed Lofted Flange
  between half a square's outline and the half circle opposite it (a half
  triangle, a corner's cone, a triangle, a cone, a half triangle; open
  profiles, so no seam splits a face; the material outside, `flip`)
  converts by triangulation in one strip, its Flat Pattern valid in one
  region. A point where a rail is one point along a face is placed exactly
  there, also behind the faces where the cones beside a triangle put the
  rungs they share with it a little apart. Ordinary modelling features
  cannot build that body: a surface loft of curve sections takes no point
  section (a triangle is a line against a point, a cone a point against an
  arc), and a ruled loft between the whole square and the circle joins each
  side to a quarter of the circle by a ruled band that is neither.

Code: `core/model/src/sheet/folded/triangulated.rs`. Tests:
`sheet/folded/triangulated_tests.rs` (a hole and a face cut out of a
cylinder; fans from one point and two fans meeting midway, their edges
against the faces' within the stated deviation; the transition's deviation
stepped from 24 to 128 triangles; a square-to-round of four planes and four
cones, the planes as the kernel gives them, laid flat in one strip; a strip
of a face cut out of its surface and an ordinary face, its outline joined;
`rails_meeting_inside_a_face_between_its_rungs_are_found`: one face whose
edges cross between two lines across, on a line that is no rung, on a rung,
seen either way along, the fans meeting at their ends not),
`geometry.sheet_face_grid`, the CLI fixture `sheet_convert_triangulated` (a
transition with a round hole through two faces; a duct tapered from a
rectangle with one rounded corner, its four planes and a cone in one strip;
a fan from one point and two fans meeting midway, made by a surface loft
between sections that meet at a point or at an inner joint of each,
thickened 2 mm, -2 mm and 2 mm symmetric, converted by triangulation,
`edges` under 0.5 mm; the square-to-round above, its Flat Pattern without
diagnostics and its DXF with the folds).

### sheet_unfold

Unfold: a timeline feature of a valid native sheet that develops chosen bends
in the evaluated body itself, keeping every panel, bend and curve identity,
so later features, cuts and a [sheet_refold](#sheet_refold) work on the same
named material. With no bends it lays a curved panel flat.

```json
{"type":"sheet_unfold","body":"F3.b0","stationary":{"feature":"F3","slot":0},
 "bends":[{"feature":"F4","slot":0}]}
{"type":"sheet_unfold","body":"F3.b0","stationary":{"feature":"F4","slot":0},"bends":[]}
```

| Field | Meaning |
|---|---|
| `body` | the sheet-metal body |
| `stationary` | the panel that stays fixed: a planar panel, or with `bends` empty a curved panel |
| `stationary_at` | optional; with `bends` arcs of a contour roll, the point `[x, y]` of the roll's blank (mm along it and across it) whose region of the roll stays fixed, as [`sheet_reference`](#sheet_reference) answers a pick (`blank_at`); left out, the roll's start stays ([chosen arcs of a Contour Roll](#unfold-of-a-contour-rolls-chosen-arcs)). Of no effect otherwise |
| `bends` | the distinct bends to open; empty: the curved `stationary` panel is laid flat |

**Opening bends.** Unselected bends keep their folded shape and move rigidly
with their panels. The labelled panel/bend graph is traversed from the fixed
panel across the registered tangent ports; coplanar panels whose boundaries
meet along a curve (a disc of a Face filling a round hole of another of its
regions, which no straight port pairs) are one material and move together. A
developed bend becomes the neutral strip `[0, BA] x axial` in the tangent
plane of the side it is reached from: the front surface continues the
neighbouring front surface, developed lengths are neutral-surface lengths
`|angle| * (r + K*t)`, and the panel beyond follows it rigidly. These fail
explicitly: a bend already open, a bend selected twice, a missing or stale
bend record (its allowance does not match the current rules), a stationary
domain that is not a planar panel, material not connected to the fixed panel
through registered seams, and a second graph path whose placement does not
close (a non-developable cycle). Coplanar developed material of distinct
panels and strips must not overlap (shared seams are not overlaps); a
self-overlap names both domains. Folded configurations are checked for
collisions by the constructed solid. The [sheet_state](#sheet_state) query's
`opened` lists each open bend with the Unfold that opened it (`by`) and its
fixed panel (`stationary`).

**Laying a curved panel flat** (`bends` empty). `stationary` is a curved
panel (a cylindrical or conical face converted to sheet metal,
[sheet_convert](#sheet_convert)). The panel's chart is already its
development (`u` round the axis at the neutral radius, `v` along it); it keeps
its material coordinates, curve identities and lineage, and its embedding
becomes the plane the Flat Pattern lays it in (touching the face's front where
its outline starts, `curved::developed`). [sheet_state](#sheet_state)'s
`opened_panels` lists `{"panel", "by", "folded"}`: the panel, the Unfold and
the embedding it had, moved with the body (a Move, a copy). The body is then
an ordinary planar sheet: a sketch on its front, an Extrude cut, a Hole,
`sheet_cut`, `sheet_perforate` and the other features that cut a flat panel
re-derive or trim its chart in those coordinates. Refused in words (no ids):
an empty `bends` with a flat fixed face (`the fixed face is flat: select the
bends to open; Unfold with no bends lays a curved face flat`), a panel laid
flat already, a curved panel that is not the sheet's one face or has bends,
an eccentric cone, a lofted transition, a rolled profile or a sheet laid out
by triangulation (the Flat Pattern lays those flat).

Nested and partial Unfold/Refold operations are ordinary timeline features:
suppression, rollback, Undo and reopening give the configuration of the
features before the marker. Each Unfold and Refold rebuilds from the current
material and never restores an old shape.

Code: `core/model/src/features/sheet_unfold.rs` (`SheetUnfoldDef`),
`core/model/src/sheet/folded/develop.rs` (`unfold`, `laid_flat`),
`OpenedPanel` (`core/model-base/src/sheet_charts.rs`),
`SheetState::opened_panels`. Tests: `develop_tests.rs` (the chart kept, the
flat touching the face, openings wrapped at their developed places, a moved
body, the refusals); `tools/cli/tests/sheet_unfold_curved.json` and its
`_reopen` (the real kernel: a quarter tube laid flat, a ring of eight circles
and a Hole cut, refolded, its Flat Pattern; undo, redo, an earlier edit,
reopening; an ordinary sheet's Unfold of a bend).

### sheet_refold

Refold: closes bends an earlier [sheet_unfold](#sheet_unfold) of the same
body opened, or folds back the curved panel it laid flat.

```json
{"type":"sheet_refold","body":"F3.b0","unfold":"F5",
 "bends":[{"feature":"F4","slot":0}]}
{"type":"sheet_refold","body":"F3.b0","unfold":"F5"}
```

| Field | Meaning |
|---|---|
| `body` | the sheet-metal body |
| `unfold` | an earlier `sheet_unfold` of the same body |
| `bends` | the subset to close; empty or left out: every bend still open by that Unfold |

**Bends.** A bend opened by another Unfold, or one not open, is refused.
Refold holds the panel that the Unfold held, so it restores the folded
placement exactly. It rebuilds the cylinder from the bend's own radius, angle,
K and material-side parity at the current material; it never restores an old
shape, so material edited while the bend was open is folded with it.

**A curved panel laid flat.** Refold of that Unfold, with `bends` empty, gives
the chart its `folded` embedding back: what was cut while it lay flat is
wrapped onto the face at the same `u` and `v`, the same places round and along
it, and the Flat Pattern shows it. Editing the cuts earlier in the timeline,
undo, redo and reopening give the same correspondence. Refused in words: a
Refold with `bends` of such an Unfold (`the Unfold laid a curved face flat
and opened no bends: leave the bends empty to fold the face back`), of a face
that is not the sheet's one face any more (a flange, bend or face added), of
a bead or punch pressed into it, of material reaching past the cylinder's
development, and of an Unfold whose face is not flat any more.

Code: `core/model/src/features/sheet_unfold.rs` (`SheetRefoldDef`),
`core/model/src/sheet/folded/develop.rs` (`refold`, `folded_back`). Tests:
those of [sheet_unfold](#sheet_unfold).

### finger_joint

Finger Joint: laser-sheet plates that meet at an edge get alternating
fingers along it (`core/model/src/features/finger_joint.rs`).

```json
{"cmd": "add_feature","def":{"type":"finger_joint","bodies":["F1.b0","F2.b0"],
 "finger_width":12,"clearance":0.1}}
```

| Field | Meaning |
|---|---|
| `bodies` | The plates, at least two. With more than two, every pair that meets is joined. |
| `finger_width` | The fingers' width, mm; 2.5 times the joint's thickness when left out. |
| `count` | The number of fingers, a whole number from 1 to 1000; left out, the odd count nearest to the joint's length over `finger_width` (the larger on a tie). |
| `flip` | The second plate in `bodies` takes the end fingers in place of the first. |
| `end_margin` | mm, default 0: kept whole at each end for the plate that takes the end fingers. |
| `clearance` | mm, default 0.1: the other plate's slots are wider by it on each side along the joint. |

Slots are `finger_width`, `count`, `clearance` and `end_margin` (the count
unitless).

**Where plates meet.** Plates whose faces lie along the component's axes
are planned exactly from their boxes. Two such plates meet where their
boxes overlap (a corner prism: each plate drawn to the outside of the
joint) or touch (one plate's end against the other's face). The joint's
region is the overlap, or for touching plates the end's footprint taken
through the other plate's thickness, and runs along its longest side.

Plates at any other angle are planned from their slabs (each plate's
largest planar face, its axes and its thickness behind it): where two
plates' solids overlap, the overlap is divided along the line their planes
meet on (the cross product of their normals); each segment's slab, wider by
the clearance, is kept to the overlap and cut from the plate that does not
own it; a third plate's overlap at a joint's end is kept by the first of
the three. Plates at an angle that only touch, one's end on the other's
face, are joined where the end meets the face: the end plate's slab carried
on past its end runs into the other plate there, and the end plate grows
its fingers into it as for touching plates.

**Fingers.** The joint's length is divided into `count` fingers. The first
plate in `bodies` (the second with `flip`) takes the fingers at both ends
of an odd count; `end_margin` keeps that much at each end whole for it.
Each plate's fingers keep their size and the other plate's slots are wider
by `clearance` on each side along the joint, so every finger has the
clearance on both sides. Touching plates: the end's plate grows its fingers
into the other plate, which loses them with the clearance. Where three
plates meet (a box's corner) the part of the joint inside the third stays
with the plate listed first of the three. Both bodies keep their ids.

**Refused** in words: fewer than two plates; plates that neither overlap
nor touch ("the plates do not meet: …", "the two plates do not meet: …");
a count that is not a whole number from 1 to 1000; "the fingers (… mm) are
too narrow for the clearance of … mm on each side"; a plate its slots cut
apart.

In the application, Finger Joint is offered for laser sheet only
([sheet_process](#sheet_process)).

Tests: `cli.sheet_laser_joints` (volumes, OCCT).

### t_nut_slot

T-Nut Slot: the screw-and-nut joint of laser sheet, beside Mortise and
Tenon's tab and slot (`core/model/src/features/t_nut_slot.rs`).

```json
{"cmd": "add_feature","def":{"type":"t_nut_slot","body":"F7.b0","face":"F7:side1",
 "mating_body":"F8.b0","screw_diameter":3,"slot_length":12,"nut_width":5.5,
 "nut_thickness":2.4,"nut_distance":6}}
```

From the planar end face `face` of `body`, both through the plate's
thickness:

- a slot `screw_diameter` plus the `clearance` (default 0.1 mm) on each side
  wide and `slot_length` deep;
- a pocket across it, `nut_width` plus the clearance on each side wide and
  `nut_thickness` plus the clearance on each side deep, its near side
  `nut_distance` from the face;
- in `mating_body` (optional), the screw's hole: a cylinder of the slot's
  width along the face's normal through that plate.

The face's axes are Mortise and Tenon's (x along its longest straight
edge). `count` slots (default 1) lie in the middles of equal shares of the
face's length.

Refused in words: a face that is not planar; "the nut must be wider than the
screw"; "the nut's pocket reaches past the slot's end: make the slot
longer"; slots that do not fit along the face.

In the application, T-Nut Slot is offered for laser sheet only
([sheet_process](#sheet_process)).

### flat_pack

The six plates of a laser-cut box made from a box solid
(`core/model/src/features/flat_pack.rs`); [add_flat_pack](#add_flat_pack)
adds it with a cut sheet of its plates.

```json
{"type":"flat_pack","body":"F1.b0","thickness":6,"finger_width":15,"clearance":0.1}
```

- `body` must be a rectangular block along the component's axes (its
  volume that of its box); else it is refused ("Flat Pack takes a box: …").
  Its box is the outside of the flat pack, or with `inside` the room inside
  it.
- The plates are the bottom, the top, the front (smallest y), the back, the
  left (smallest x) and the right: the bodies `F<feature>.b0` to `.b5` in
  that order, each drawn to the outside of its edges, with
  [finger_joint](#finger_joint)'s plan at every edge (a corner of three
  plates kept by the first in that order). The block is removed.
- `finger_width` defaults to 2.5 times the thickness, `clearance` to 0.1 mm.
- A side not longer than twice the thickness is refused.

A Flat Pack is edited as any feature (`edit_feature`): its plates are made
again, and its cut sheet keeps its parts.

Tests: `cli.sheet_flat_pack` (OCCT).

## Commands

### sheet_flange_profile

Makes a flange's profile sketch on the wall where the flange puts it (Edit
Profile in the Flange panel), or moves the plane of the profile a
definition names onto the wall. The sketch is the flange's `profile`
([sheet_flange](#sheet_flange), its profile sketch).

```json
{"cmd": "sheet_flange_profile",
 "def":{"type":"sheet_flange","body":"F3.b0",
        "boundary":{"panel":{"feature":"F3","slot":0},
                    "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
        "angle":1.5707963267948966,"length":{"mode":"tangent","value":15},
        "position":"inside"}}
```

`def` is a `sheet_flange` definition as `add_feature` takes it (its values
may be expressions), read against the sheet at the timeline marker (while a
Flange is edited the marker stands just before it). The command adds a
hidden `flange_wall` construction plane on the wall and a sketch on it
(`Plane1`, `Sketch2`), both at the marker, before the flange, in one undo
step `Add Sketch2 as a flange's profile`. The sketch holds the wall the
flange's length and width give: a rectangle over the part of the boundary
the bend covers, its two corners on the bend line fixed there, its sides
vertical, its far side horizontal and its length along the wall a dimension
(a flange without a wall starts with 10 mm). A width from the middle that
passes the boundary's ends gives the wall as the flange builds it: the
side on the bend line over the boundary, and beside it
each overhang, stepped out at its root (the width's `root`, or the bend
relief's depth) and reaching past the end up to the wall's length; 8 lines
with both overhangs, 6 with one, each side but the one on the bend line
vertical or horizontal, the wall's length the distance from the bend line
to the far side. Unchanged, it gives the flange as it was. (An overhang
with a root of 0 runs along the bend line past the boundary, which a
profile does not take: such a sketch is refused until its overhangs are
stepped up from the bend line.)

For a `def` that has a `profile` already, the command makes that profile's
plane a `flange_wall` plane (a fixed plane of an older design) with its
stored frame where the definition's angle, radius and position put the
wall, in one undo step `Move Plane1 onto the flange's wall`; nothing when it
is such a plane there already. A sketch that is not on a fixed or
`flange_wall` plane of its own is refused. Once the flange is in the
timeline, the plane follows the flange as it is there.

Result: `{"sketch":"F5","plane":"F4","added":2}` (`added`: the features it
put before the flange, 0 when it moved the plane). The flange then names the
sketch: `"profile":"F5"`.

### set_flat_pattern

Creates or changes a sheet-metal body's Flat Pattern item
([Flat Pattern items](#flat-pattern-items)). An MCP model command.

```json
{"cmd": "set_flat_pattern","body":"F3.b0","stationary":{"feature":"F3","slot":0},
 "x_axis":{"type":"panel_x"},"reference_side":"front"}
{"cmd": "set_flat_pattern","body":"F3.b0","shown":true}
```

Arguments: `body` (uid or name), and any of `stationary` (the fixed panel),
`x_axis` (`{"type":"panel_x"}`), `reference_side` (`front` or `back`, Seen
From) and `shown` (show the developed solid in place of the folded body).
Omitted fields keep their previous values; a new item fixes the body's first
panel, the panel's own x axis and the front side, and is not shown. Where the
fixed panel's feature gives the sheet no panel any more, a `set_flat_pattern`
without `stationary` fixes the sheet's first panel. A call that gives
`stationary`, `x_axis` or `reference_side` (Edit Flat Pattern's OK) gives the
item the frame of the Seen From side (`seen_side`) and moves what its drawings'
Flat Pattern views keep with the blank in the same undo step; one that gives
only `shown` (Show Flat Pattern) keeps the frame and carries nothing
([Seen From and the drawing's frame](#seen-from-and-the-drawings-frame)).
On a lofted flange's or a contour roll's sheet, `face` (a face name) is the
face picked as the Fixed Face: the blank lies in the plane touching it (see
[The Flat Pattern by the picked face](#the-flat-pattern-by-the-picked-face));
a call with `stationary` and no `face` drops the face kept, one with neither
keeps it.

Setting the same values again is no undo step; each change is one undo step
(`Edit Flat Pattern`, or `Show Flat Pattern` / `Show Folded Body` for `shown`)
that recomputes nothing. Refused for a body that has no sheet state at the
marker and for a panel the sheet does not have. The refusals a person reads
name the body as the browser does, never by its uid (`the chosen fixed panel is
not a panel of Bracket`).

Code: `core/model/src/document/flat_patterns.rs` (`set_flat_pattern`),
`core/model-api/src/lib.rs` (`set_flat_pattern`).

### remove_flat_pattern

Removes a sheet-metal body's Flat Pattern item; the body then develops with
the settings a new item would get. An MCP model command.

```json
{"cmd": "remove_flat_pattern","body":"F3.b0"}
```

One undo step that recomputes nothing. A body without an item is refused in
words, the body named as the browser names it (`Bracket has no Flat
Pattern`). Code: `core/model/src/document/flat_patterns.rs`.

### set_bend_order

Sets the order a press brake makes a sheet's bends in, or makes it automatic
again ([Bend Order](#bend-order)). An MCP model command.

```json
{"cmd": "set_bend_order", "body": "F3.b0", "bends": [{"feature": "F6", "slot": 0}, {"feature": "F4", "slot": 0}], "first": 1}
{"cmd": "set_bend_order", "body": "F3.b0", "automatic": true}
```

The bends given take the numbers from `first` (1 when left out) on, in the
order given; the other bends keep their order around them (one bend with
`first` moves it to that number). The whole order in force is kept, with a
new Flat Pattern item's settings when the body has none. `automatic: true`
takes the order away (nothing to do when the body has no item). One undo step
(`Bend Order`, `Automatic Bend Order`); the same order again is none. The
answer is `bend_order`: `[{"number": 1, "bend": {...}}, …]`, the order in
force.

Refused in words: a pick that is no bend with a line on the Flat Pattern, a
bend picked twice, a `first` that leaves the picks no room (`the first number
of the picked bends is from 1 to 3: the sheet's bends are numbered up to 4`),
no bends without `automatic`, `automatic` with bends or `first`, and a body
that is no sheet or whose Flat Pattern cannot be made (the Flat Pattern's
refusal).

Code: `core/model/src/sheet/bend_order.rs`,
`core/model/src/document/flat_patterns.rs`; tests under
[Bend Order](#bend-order).

### add_flat_pack

```json
{"cmd": "add_flat_pack","body":"F1.b0","thickness":6,"finger_width":15,"width":1000,"height":600}
```

Turns a box solid into the six plates of a laser-cut box: the
[flat_pack](#flat_pack) feature and a cut sheet with its plates nested
(`add_cut_sheet` with `nest`), one undo step "Flat Pack". `body` and
`thickness` are needed; `inside`, `finger_width` and `clearance` are the
feature's; `width`, `height` and `kerf` (0 to 10 mm) are the cut sheet's, as
[`add_cut_sheet`](manufacturing.md#cut-sheets) takes them (the plates have no
Sheet Rules, so without `kerf` the cut sheet says that it needs one).
The answer has the feature's `uid`, its `bodies`, the cut sheet's `drawing`
and its `warnings`. A refused Flat Pack leaves nothing. In the application,
Flat Pack is offered for laser sheet only ([sheet_process](#sheet_process)).

### add_standard_box

```json
{"cmd": "add_standard_box","style":"fefco_0201","length":300,"width":200,"height":150,
 "board":"c_flute"}
```

Makes a board box of a standard style from its options
(`core/model-api/src/sheet_process.rs`, the folders in
`core/model-api/src/sheet_process/folder.rs`): board rules (`process`
`board`, a measured `bend_deduction`), the blank's outline as a sketch, its
creases as another, a Face of the blank, a Fold at every crease and the
Flat Pattern item; one undo step "Standard Box". A refused box leaves
nothing. The answer names the `rules`, `outline`, `creases`, `face`, `body`
and `folds` (and `component`, below). In the application, Standard Box is
offered for board only ([sheet_process](#sheet_process)).

**Options.** `style`, `length`, `width` and `height` are needed; the sizes
are inside sizes, mm. `board` is one of the [sheet_process](#sheet_process)
query's `boards`: `folding_carton` (0.5 mm), `e_flute`, `b_flute`,
`c_flute`, `bc_flute` (corrugated board, BC double wall), `polypropylene_3`,
`polypropylene_4` and `polypropylene_5` (corrugated polypropylene, 3, 4 and
5 mm); its thickness, flute and crease deduction are taken unless
`thickness`, `flute` or `deduction` are given (the deductions are starting
values: calibrate them from a folded sample). Without a board `thickness`
is needed and the deduction defaults to the thickness. `radius` (the
creases' inside radius) defaults to an eighth of the thickness, `glue_flap`
to 30 mm, `tuck` to a third of the height, at most 20 mm (a folder's:
below), `tabs` (0 to 12, a folder's locking tabs on each turned over wall)
to the style's. `"folded": false` leaves the blank flat with its creases.
With `"component": true` the box is made in a new component of its own,
activated (`FEFCO 0201 Box`, `ECMA A20 Carton`, `FEFCO 0203 Box`,
`FEFCO 0206 Box`, `FEFCO 0421 Box`, `FEFCO 0426 Box`, `FEFCO 0427 Box`,
`FEFCO 0470 Box`, `FEFCO 0471 Box`): a component to save into a library;
the answer names it as `component`. The options are kept in the rules
(`standard_box`: the style, sizes, board and the rest but `folded` and
`component`), so the box is a component with options that
[edit_standard_box](#edit_standard_box) changes.

**Slotted boxes and the tuck end carton.**

- `fefco_0201`, the regular slotted box: four flaps at each end, each half
  the width deep less the thickness.
- `ecma_a20`, the reverse tuck end carton: a closing panel with its tuck at
  the top of one long side and at the bottom of the other, dust flaps on the
  short sides (its tuck and lock flaps).
- `fefco_0203`, the full overlap slotted box: every flap is drawn the width
  deep, so that each long panel's flap covers the whole end. It is built the
  width less the thickness deep, as meeting flaps stop a thickness short of
  the middle; the short panels' flaps, which the drawing also gives the
  width deep, are kept to half the length less the thickness where the
  width is more than half the length, so that they do not overlap each
  other.
- `fefco_0206`, the slotted box whose short panels' flaps meet at the
  middle (half the length deep less the thickness) under long panels' flaps
  that overlap fully (the width deep less the thickness).

In a full overlap box (0203, 0206) the long panels' flaps lie one over the
other: the second long panel's (the last, beside the glue flap) creases lie
a thickness and a seam gap further out than the first's, its flap
outermost.

The blank (`blank`): the four side panels along x (short, long, short, long)
and the glue flap after the last. Creases fold at their middle, so two
creases are a wall's straight plus one allowance apart; the long panels'
end creases lie a thickness further out than the short panels', so their
flaps fold over the short panels'; the glue flap folds under the first
panel's free edge and touches it inside; slots between the flaps are a
thickness wider than the creases' strips. The slots reach half a crease
strip into the band, and the walls' creases run past the blank at both
ends, through the slots, so the whole side past a wall's crease folds with
it. The folds run: the short panels' flaps, then the long panels' (a stack
outermost first, tucks before their closing panels; of a full overlap box
the first long panel's before the second's), the glue flap, then the walls
from the far end, so that each crease lies on the flat remainder of the
blank's panel when it folds and no earlier bend's seam lies past a crease's
near tangent along its line (a fold refuses that).

Sheets that lie against each other in the folded box keep a seam gap (a
tenth of the thickness, at least 0.05 mm), as a sheet body holds no two
walls touching over a face: the long panels' flaps over the short panels',
the glue flap inside the first panel, a tuck inside its wall. The first
panel's flaps keep half a slot off its free edge, the glue flap and its
crease a thickness clear of the flaps' creases, and a tuck end's dust flaps
clear of the tucks. Flaps that touch each other or a panel (the glue flap,
a tuck inside the opposite wall) build.

**Folders** (FEFCO 04): a base W by L with walls on its sides and a lid
hinged on the back wall; no glue flap.

- `fefco_0421`: the end walls turned over into the box and locked by tabs
  into slots in the base, the front and back walls' dust flaps (half the
  width deep less the thickness) folded between the end walls' layers, the
  lid with a tuck inside the front wall.
- `fefco_0427`: the 0421 with ears on the lid, folded down inside the end
  walls, and a front flap as deep as the box with ears inside the lid's.
- `fefco_0426`: the front wall turned over and locked by tabs into slots
  along the front of the base, the end walls single with corner flaps that
  fold between the front wall's layers and inside the back wall, the lid
  with ears and a front flap as deep as the box.
- `fefco_0470`: the end walls hung on the back wall's ends, each with a
  floor flap lying on the base and turned over with a tab into a slot in
  the floor flap, the front wall's end flaps (the width deep) between the
  end walls' layers, the lid with a tuck.
- `fefco_0471`: the 0470 with a front flap as deep as the box with ears.

Where the FEFCO drawings leave room, a folder is read so: `length`, `width`
and `height` are the usable inside, inside a double wall's inner layer; a
turned over wall is two square creases with the wall's top between them
(the drawings' double crease), its layers a thickness and two seam gaps
apart for the flaps between them, the inner layer's free edge a seam gap
above the base (or the floor flap) with its tabs reaching half the
thickness into their slots, each slot the tab with a seam gap round it. A
wall's `tabs` (default 2; 3 for 0426, 1 for 0470 and 0471; at most what
leaves each tab twice the thickness wide) split it into `2 tabs + 1` equal
parts, the tabs on every second from the first. `tuck` is the lid's tuck or
front flap depth below the lid (default a third of the height, at most
20 mm, for 0421 and 0470; the height less the thickness for the front
flaps), refused where it would reach the base. The lid spans the inside
from the back wall to the front flap (inside the front wall), its ears a
thickness and a gap inside the end walls, a front flap's ears another
thickness and gap in; the drawings' rounded ear and flap corners are cut
as chamfers; corner flaps and floor flaps are the height deep, at most half
the length (a floor flap at most the width); the 0471 front flap's ears
keep clear of the inner end walls in the blank, so on a box taller than it
is wide they cover the flap's lower part. Every panel keeps a radius and a
seam gap clear of the bends and walls it lies beside.

A folder's blank is a tree of panels on the base: each panel's crease lies
half a crease strip out from its parent's edge, on a tongue as wide as the
crease, and the panel is as wide as its crease, so that past a crease's
ends no material lies in its strip. A crease spans exactly its panel's root
and its parent's tongue, so that along the fold's stationary tangent line
the parent's material is the tongue's cut alone (a parent edge on that
line within the crease would come in more stretches than the strip's one:
"the material along its stationary tangent line comes in 3 stretches"). A
panel with side flaps is half a seam gap wider at its root on each such
side, out to just past its strip, so that those flaps' seams, which lie on
its body's sides, fall inside the band that folds with it and not on the
band's edge, where the fold's cut would meet them edge on and lose them
("sheet port boundary is missing"). The folds run leaves first (each crease
on the flat remainder when it folds), in an order worked out from the
blank: a fold comes after the folds whose seams would otherwise lie past
its near tangent along its line's extent, and after those whose flat panels
lie in its strip, on its moving side or on the lines through its ends.
Sizes whose blank would run onto itself or leave a panel no room are
refused in words.

Tests: `cli.sheet_board_box` folds and unfolds the first two styles;
`cli.sheet_board_0421` folds, unfolds, edits and writes the die line of a
folder in corrugated board and corrugated polypropylene.

### edit_standard_box

```json
{"cmd": "edit_standard_box","rules":"F1","height":200}
```

Makes a standard box's rules (`rules`, needed), blank outline and creases
again from its options ([add_standard_box](#add_standard_box)) with those
given changed (null takes an option away), one undo step "Edit Standard
Box". The box's Face and Folds name the same curves and follow. The rules,
the sketches, the Face and the Folds it keeps are edited together and the
box is built again once.

- Options that give the blank other lines within the style (another number
  of a folder's `tabs`) are taken too: the outline and creases sketches are
  made again with the new lines; the Face is edited to name the new
  outline's region, keeping its panel slot 0 and body `.b0` through its
  `panel_slots` (its key changes with the number of lines); a Fold whose
  crease the new blank does not have is deleted (refused in words when a
  later feature uses it); a new crease gets a Fold after the box's last;
  the box's later features stay where their references survive.
- A flat box (made with `"folded": false`, no Folds) is edited the same
  way: its creases sketch, the one `add_standard_box` made after the
  outline, is made again with the new creases, so the flat blank and its
  drawing show the new box's crease lines, and it stays flat (no Folds are
  added).
- Another `style` is refused: "another style changes the shape of the box's
  blank: make the box again". A refused edit changes nothing and leaves no
  Redo step: the undo and redo steps stay as they were.

The answer has the box's `rules`, `outline`, `creases`, `face` and
`folds`.

### add_glue_flap

A **Glue Flap** is a Flange whose wall is tapered, as glue flaps are:

```json
{"cmd": "add_glue_flap","taper":15,"inset":2,"def":{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c6[c5,c7]"}},
 "angle":1.5707963267948966,"length":{"mode":"tangent","value":30},"position":"inside"}}
```

`def` is a [sheet_flange](#sheet_flange) definition. `add_glue_flap` makes
the flange's profile sketch on its wall
([sheet_flange_profile](#sheet_flange_profile)), turns its rectangle into a
trapezoid (its root along the edge `inset`, default 0, in from each end,
its sides slanting in by `taper` degrees, default 15, 0 to 60) and adds the
flange with that `profile`, one undo step "Glue Flap". The answer has the
flange's `uid` and its `profile`. A taper and inset that leave no flap are
refused in words; a refused glue flap leaves nothing, not its profile's
plane and sketch either. In the application, Glue Flap is offered for
board only ([sheet_process](#sheet_process)).

Tests: `cli.sheet_glue_flap` (OCCT).

### nest_cut_sheet

```json
{"cmd": "nest_cut_sheet","drawing":"CutSheet1","gap":5}
```

Nests every part of the cut sheet `drawing` with [Nest
Parts](manufacturing.md#a-nests-layout)' engine (`add_cut_sheet` with
`"nest": true` does the same): the parts largest first, by their true
outlines, each on the first sheet where it fits at its lowest, then leftmost
place, also inside the holes of others.

| Field | |
|---|---|
| `drawing` | the cut sheet |
| `gap` | the room between the parts, mm or an expression, not negative; left out as it was nested last, 5 mm the first time |
| `edge` | the room from the sheet's edges; left out the same as a `gap` given, else as it was nested last |
| `sheets` | the most sheets there are, at least 1; left out: as many as needed. An offcut is not counted |

What is packed is the path of each part's cut ([its
kerf](manufacturing.md#kerf-compensation-on-cut-sheets)), so `gap` and `edge`
are the material left between two cuts and beside the sheet's edges: parts
`gap` 5 cut with a kerf of 1.5 lie 6.5 mm apart, and a wide kerf never cuts
into the neighbor.

A part with a grain (its own `grain`, else a BUILD panel's) turns only so that
it runs along the sheet's `grain`; the others take any quarter turn. A cut
sheet with an `offcut` fills it first; its further sheets are whole ones of
`width` × `height`.

**Further sheets.** Parts that do not fit on the sheet go on to further cut
sheets of the same size, kerf and settings, made in the same undo step beside
it (`CutSheet2`, `CutSheet3`, …, or the sheet's own name with a number); each
part keeps its id. None is left past the edge: a part larger than an empty
sheet refuses the nesting (`A component is larger than the sheet, with its
grain and the room from the edges: make the sheet larger.`), and so do parts
that need more than `sheets` (`The components need more sheets than there are:
allow more sheets or make them larger.`). A part whose outline cannot be
worked out keeps its place. In the application's job a nesting that takes long
shows how far it has come, and Cancel leaves the design as it was.

The answer: `drawing`, `sheets` (this one first, then the further ones, each
`{"drawing", "name", "parts", "used"}`: how many parts it has and how much of
it they cover, 0 to 1) and all their `warnings`. One undo step, "Nest the
components of CutSheet1". What the layout was nested with is kept, and `cut_sheet`
says when it is [out of date](manufacturing.md#a-cut-sheets-lengths). A layout
saved in a design stays as it is until it is nested again.

Code: `core/model-api/src/cut_sheets/packing.rs` (`nest_sheet`),
`core/model-drawing/src/nesting.rs`. Tests:
`core/model-tests/sheet/src/cut_sheet_system_7222_tests.rs` (mock kernel) and
`cli.nest_flat_patterns_job` (OCCT: three bent parts whose rules have a kerf
nested and written as DXF, a small part in the hole of a large one, and the
files of cut sheets saved with a kerf of their own, or none, byte for byte).

## Queries

### sheet_state

```json
{"query": "sheet_state","body":"F3.b0"}
```

One sheet body's state at the marker: the state's `schema` and `algorithm`
version numbers, `body`, `owner`, `status`, hex
`version` and `shape_generation`, `rules`, `rules_version`, the reference-frame
`panels` projection, the authoritative `charts`, `bends`, `joins`, `opened`
and curve `lineage`, `invalidated`, `blockers`, textual `diagnostics` and
`notices`, and when present `opened_panels`, `overlays`, `gaps`,
`cut_walls`, `copiers` and `approximation`. Omitting `body` returns an array of every current sheet entry.
A missing or unavailable body returns `{body, status: "unavailable"}`; a state
that does not match the body's geometry or owner adds the diagnostic `sheet
state does not match current geometry`.

- `panels`: each has `id: {feature, slot}`, a component-local sketch `frame`,
  and `region.loops`, each with named exact curve segments.
- `charts`: a tagged panel or bend domain id, exact bounded material curves
  and a plane or cylinder embedding. A plane's `front_to_back_sign` is
  `positive` or `negative`; it is independent of chart winding and stays
  explicit when a bend is opened by the geometry primitives. The developed
  chart of an opened bend keeps its chart coordinates: `u` along the neutral
  strip from its stationary-side tangent line (`u = 0`) to the moving side
  (`u = BA`), `v` along the axis.
- `bends`: a bend's `folded_embedding` is its cylinder while folded and, while
  it is open, the cylinder that refolding would build while holding its
  `u = 0` side. A kerf bend's record carries its slit lattice (`lattice`;
  [Kerf bends](#kerf-bends-living-hinges)).
- `opened`: each bend open in the evaluated sheet, with the Unfold that opened
  it (`by`) and its fixed panel (`stationary`).
- `opened_panels`: each curved panel an Unfold laid flat, `{"panel", "by",
  "folded"}`: the panel, the Unfold and the embedding it had, moved with the
  body (a Move, a copy) (`OpenedPanel` in
  `core/model-base/src/sheet_charts.rs`).
- `gaps`: the sheet's corner gaps, each with the two panels on either side
  (`panels`: the face that holds the kept material and the wall, or a corner's
  two walls), the corner's line in the folded sheet (`line`) and the gap
  (`width`). Convert to Sheet Metal records one at each rip (the rip's edge), a
  flange on several edges one at each corner between its walls (the line in
  the corner's bisecting plane along the walls from where their roots meet),
  and Corner Seam and an Extrude Join ripped from a wall record theirs. A later
  flange on several edges mitres its walls across a recorded gap (finding
  corners across it: [`sheet_flange`](#sheet_flange)), and the Flat Pattern
  develops the face with the gap. A state without `gaps` (saved by an older
  version) reads as one with none; such a design records them when it is
  recomputed, its geometry the same.
- `cut_walls`: the walls ordinary features cut into the flat panels and, square
  to the sheet, across its bends, each `{"domain", "curve", "face"}`: the panel
  or bend, the curve the cut gave it and the wall by the cut's own name
  (`"F5:side(c1)"`; a wall through a bend has an entry in each panel and bend). References find a wall by them
  under its other name ([Names after a sketch
  change](core.md#names-after-a-sketch-change)). A wall
  of a sheet's copy (a mirror's or a pattern's) has `"copy"` too, its name
  as the copier named it (`"F6:inst1(F5:side(c1))"`): on the copy, and in a
  sheet the copy was joined into, that name finds it, and the name in `face`
  means it on the copy alone. A wall that a Combine brought from another sheet
  has `"of"`, the body it was on. A state
  saved by an older version has none until it is recomputed.
- `copiers`: on a copy of a sheet, the mirrors and patterns it was copied by,
  each `[feature, role]` (`["F6", "inst1"]`), the last one first. The copy has
  the copier's names (`F6:inst1(F3:sheet_back(0))`) until a sheet feature
  builds it again, then the sheet's (`F3:sheet_back(0)`); references find its
  faces, walls and rims by either.
- `overlays`: the material changes the domains cannot hold, by `type`: a
  `change` (an ordinary fillet or chamfer, `{"feature", "type": "change",
  "placement", "removed"}`, [Ordinary features on a sheet
  body](#ordinary-features-on-a-sheet-body)), a `straight` Straight
  [`sheet_cut`](#sheet_cut) through a bend or an inclined panel, a `punch`
  ([`sheet_punch`](#sheet_punch)) and a `bead` ([`sheet_bead`](#sheet_bead)).
  Punch and bead overlays keep the developed form; a Straight cut's overlay
  and a `change` overlay block Unfold, Refold, Fold, Bend, Perforate and the
  Flat Pattern. An overlay carried to a copy of the body names the body it was
  made on as `source`.
- `status` is `valid`, `invalid` after an operation without a sheet adapter,
  or `blocked` when a failed operation kept geometry but stops it being used
  as valid material. Invalidity takes precedence when both causes exist;
  `blockers` still reports every responsible failed feature.
- `invalidated` names the first operation that took the sheet meaning away;
  later operations on the invalid body do not replace it.
- `diagnostics` are the messages of `invalidated` and the blockers; `notices`
  gives them with their levels: what invalidated the sheet an error, what
  blocks it a warning, each about its feature.

Feature previews additionally report `sheet_states` from the preview result;
querying the committed document does not publish the preview. It is part of
MCP's read-only query interface.

Code: `crate::sheet::state_query` (`core/model/src/sheet.rs`),
`Document::sheet_state_json` (`core/model/src/document/flat_patterns.rs`).

### sheet_bodies

```json
{"query": "sheet_bodies"}
```

Every sheet-metal body at the marker, for the browser's Sheet Metal folder:
`body`, `name`, `status`, `reason` (for a sheet a feature took away, which
feature and why, in words, as a sheet feature on the body is refused; else
null), `rules` and `rules_name`, the resolved `thickness`,
`bend_radius`, `allowance` (the rules' allowance method's type, such as
`k_factor`, `bend_table` or `equation`), `k_factor` (null for a method other
than a K-factor), `process` and `kerf`, the numbers of `panels`, `bends` and
`open` bends, and `flat_pattern`: null without a Flat Pattern item, else its
`status` (with `area` and `bends` when valid, `diagnostics` otherwise: the
reason in words, as [`flat_pattern`](#flat_pattern) gives it), `shown`,
`stationary`, `reference_side` and `face` (the face picked as the Fixed Face
on a lofted flange or a contour roll, else null). For a sheet laid flat by triangulation
([`sheet_convert`](#sheet_convert) with `development` `triangulated`) it gives
the Flat Pattern's `approximation` (`method`, `triangles`, `edges`, `across`,
`seam`, `holes`) without the `folds`. The browser's rules row names the
allowance method ("bend table", "unfold equation"). It is an MCP read-only
query.

### sheet_reference

```json
{"query": "sheet_reference","body":"F3.b0","face":"F3:sheet_side0(F2:sheet_curve(c2[c1,c3]))"}
{"query": "sheet_reference","body":"F3.b0","edge":"E{F3:sheet_front(0)|F3:sheet_side0(F2:sheet_curve(c2[c1,c3]))}","at":[5,10,0]}
```

What a face or edge of a sheet body picked in the view stands for, in the form
the sheet features store (faces named by their domains: [Sheet-metal
bodies](#sheet-metal-bodies); the boundary form: [Boundary
references](#boundary-references)). Arguments: `body`, `face` or `edge`,
optional `at` (a point of the pick in the body's coordinates) and optional
`boundary` (a stored reference on the same wall, which an edit loads). On a
contour roll `blank_at` (`[x, y]`, a point of its blank) instead of `face` and
`edge` asks where that point lies on the body.

- On a sheet a feature took away (`invalid`), a pick that cannot be answered
  is refused with that feature and why (`this body is no longer sheet metal:
  Extrude1 changed it …`), not as a wall that is not its own; so are
  `sheet_seam` and `sheet_flange_corners`.
- The answer has `body` and `domain` (`{kind, id}`). Only the walls along a
  contour roll with a section of arcs alone have no `domain`: they answer
  `wall` and the arc the roll runs along as `bend` ([picking an
  arc](#unfold-of-a-contour-rolls-chosen-arcs)).
- A front or back face of a lofted flange on one of its folds (picked with
  `at` within the bend's lines, or beside a sharp fold), or of a contour
  roll on an arc of its profile, adds `fold` (`{feature, slot}`): the bend
  as the Flat Pattern numbers it, which a Sheet Cut's `open_bends` takes.
  That name as a bend's face (`F5:sheet_bend_front(0)`)
  answers the lofted flange's or the roll's panel with the same `fold`, and
  where the bend lies on the body (an edit loads a Sheet Cut's Across Bends
  so): a roll's arc as `face`, the front face of the piece of
  the roll's section it turns (`<F>:side(c<k>)`), a lofted flange's fold as
  `at`, a point of its front on the fold's line where the blank has material
  (its middle first, then points nearer its ends). That face, or a front face
  picked at that point, answers the same `fold`.
- A wall, or the edge between a wall and its own panel's surface, adds
  `boundary` (the Flange/Bend form `{panel, curve, piece?}`), `pieces` (how
  many pieces of the curve the panel has) and `straight`. For a straight
  boundary the answer gives its `axial` start and end, from which a flange's
  `width` (`middle`, `before`, `after`) is measured.
- A wall picked with `at` (a point picked on a straight edge) also answers how
  far along the edge it lies as `along` (0 at its start, 1 at its end as the
  face's outline runs), and gives the straight boundary's ends in its own
  direction as `line` (`{"start": [x, y, z], "end": [x, y, z]}`, on the face's
  front surface). A Rip's `single_point` `at` takes `along`
  ([`sheet_rip`](#sheet_rip)).
- The edge between two walls of one panel adds `corner` (the Corner
  Round/Chamfer form, incoming and outgoing in the contour's direction, with
  pieces when the curves have several) and `straight`.
- The edge between a panel's wall and a bend's side
  (`E{F6:sheet_bend_side0(…)|F6:sheet_side0(…)}`) answers the panel's corner
  between that wall and its tangent line to the bend.
- The edge between the side walls of two different panels whose names give no
  corner (a wall's side named after another panel whose side lies in one plane
  with it, as the far corner of a channel's second flange) is found by where
  the edge runs, as an edge named after an ordinary feature is: the panel
  corner whose thickness edge it is.
- **An edge in several pieces.** When a curve has several pieces, `at` chooses
  the nearest, and the answer's `boundary` carries `at` (the middle of the
  picked piece, a point of the panel's chart) only where the piece number
  alone leaves several pieces (a flange's edge in several pieces:
  [`sheet_flange`](#sheet_flange)). With no point picked, a given `boundary`
  chooses the piece (the answer's `boundary` is the stored one) or the query
  refuses a stored piece that is gone (`the selected piece of the sheet's edge
  is no longer there: select the edge again`); without either, `piece` is left
  out, `straight` says whether the pieces are all straight (so the Flange's
  own refusal reaches the panel), and the feature reports the ambiguity.
- **Joined caps.** The kernel joins the coplanar caps of panels that meet at a
  seam into one face named after one of them (on a flat sheet of several
  panels in one plane the whole front is one face). On a panel's surface, an
  `at` outside the named panel's material that lies on another panel's surface
  picks that panel. The edge between a panel's wall and such a face answers
  the wall's boundary, as for the edge between the wall and its own panel's
  surface (the panel named by the cap and the wall's panel lie in one plane),
  `straight` for a straight one.
- An edge an ordinary feature named (a thickness edge at a panel corner) is
  named by where it runs: the corner whose vertex it joins on the front and
  back surfaces. A straight edge such a feature named on a panel's front or
  back surface (the outline of material a Join added to a panel in its plane)
  is the boundary it runs along: the answer of a picked wall (`boundary`,
  `pieces`, `straight`, `axial`) with its `domain` and the `surface` it lies on
  (`front`, `back`), when exactly one straight boundary piece of the panels'
  charts holds both its ends. A planar face such a feature named, with `at`, is
  the panel whose surface holds that point on its material (`domain`).
- **Walls an ordinary feature named** (what an Extrude, a Hole or
  a Combine cut, or the sides of what an Extrude joined, `F5:side(c1)` until a
  sheet feature builds the body again) answer as a wall with the sheet's own
  name, straight or curved: the side face, and its edges on the panel's front
  and back. They add `flat_face: true`, which says the pick is a wall of a
  flat face. A wall is told by where it runs, or where a rounding took its rim
  by the sheet's record of the cut's walls. A side face that runs on through a
  bend is the panel's or the bend's that `at` lies on; without `at` it answers
  `flat_face` alone. An edge where a bend or another panel joins on is no such
  wall.
- **One edge along several pieces.** Where the body has one edge or side face
  along several pieces of the panel's outline (a Join whose side goes on from
  the panel's in one line), `boundaries` lists them all in the outline's order,
  and `boundary` is the piece at the point picked. A
  [`sheet_flange`](#sheet_flange) on the whole edge takes one with `run`, or
  all of them.
- **A wall's name on the body.** With a stored `boundary` and the wall's name
  by the sheet, the answer adds `face`, the name the body at the marker has
  for that wall, where it is another (`F5:side(c1)` for
  `F3:sheet_side0(F5:sheet_curve(0))`).
- A [sheet_lofted_flange](#sheet_lofted_flange)'s front and back faces
  (`<F>:lofted_front(<i>)`, `<F>:lofted_back(<i>)`, one for each region of
  the transition) are its one panel, `{"kind": "panel", "id": {"feature":
  "<F>", "slot": 0}}`. A [sheet_contour_roll](#sheet_contour_roll)'s faces
  named after its section's front and back curves (`<F>:side(c<k>)`, `k`
  from 1 to the profile's pieces `m` and from `m + 2` to `2m + 1`) are the
  roll's panel; the lines across the section's ends and the roll's start and
  end are no surface and fail. So Sheet Cut's and
  [set_flat_pattern](#set_flat_pattern)'s `stationary` come from a pick of
  either body's face; the Flat Pattern keeps the chart's own layout.
- A face of another kind, a domain the sheet does not have, or a body that is
  no sheet at the marker fail.

It is an MCP read-only query. Code: `core/model/src/document/flat_patterns.rs`
(`sheet_reference_json`), `core/model/src/sheet/pick.rs` (`boundary`,
`picked_reference`, `reference_kept`, `coplanar_panels`,
`between_panel_walls`, `along`, `line`, `parse_face`, `rolled_face`,
`developed_fold`, `fold_on_body`), `core/model/src/sheet/pick_walls.rs` and
`core/model/src/document/sheet_walls.rs` (walls an ordinary feature named).
Tests: `cli.sheet_ordinary_walls`, `core/model/src/sheet/pick_walls_tests.rs`,
`core/model/src/sheet/pick_tests.rs` (a bend's name of a roll's arc and of a
lofted flange's fold: `a_developed_folds_name_says_where_it_lies_on_the_body`)
and the unit tests of `pick.rs` (`along`;
`a_wall_on_a_joined_cap_of_coplanar_panels_is_its_panels_boundary`).

### sheet_seam

```json
{"query": "sheet_seam","body":"F3.b0","stationary":{"feature":"F3","slot":0},"moving":{"feature":"F3","slot":1}}
```

The two boundaries of the registered seam two panels of a sheet body share (a
coplanar seam a Bend can fold), the `stationary` panel's first. No such seam,
or several, fail. It is an MCP read-only query.

### sheet_corner_edges

```json
{"query": "sheet_corner_edges","body":"F3.b0","corners":[{"panel":{"feature":"F6","slot":0},
 "incoming":{"type":"generated","feature":"F6","slot":53},
 "outgoing":{"type":"sketch","sketch":"F5","segment":"c2[c1,c3]"}}]}
```

The thickness edge each corner of a `sheet_corner_round` or
[`sheet_corner_chamfer`](#sheet_corner_chamfer) (the form
[`sheet_reference`](#sheet_reference) answers, pieces included) lies on in the
body at the marker, in the corners' order: `{"body": "F3.b0", "edges":
["E{F6:sheet_bend_side0(F6:sheet_curve(40))|F6:sheet_side0(F5:sheet_curve(c2[c1,c3]))}"]}`.
It is the body's edge between a wall along one of the corner's curves and
another wall, of the same panel for a corner between two walls, or the side of
a bend for a corner beside a bend (whose tangent line to the bend has no wall),
that `sheet_reference` names as that corner (the edge's middle choosing among
pieces). A wall that an Extrude, a Hole, a Combine or another ordinary feature
left in the sheet carries that feature's name (`F5:side(c1)`) until a sheet
feature builds the body again: a corner at such a wall is the edge that runs
through the thickness there, named as the body names it
(`E{F5:side(c1)|F5:side(c4)}`), the edge `sheet_reference` answers with that
corner. A corner the body has no edge for is `null`: one the feature's own
round or bevel took away (asked after it), or curves that do not meet. Where
the kernel lists no edge between two walls of the body, a corner between two
walls is the edge named after the walls of its curves. A body that is no sheet
at the marker fails, as for `sheet_reference`. The command UI asks it when it
edits a Corner Round or Corner Chamfer, once the timeline is rolled back to the
feature, so the view highlights the corners where the feature finds them
([app/COMMANDS.md](../../../../app/COMMANDS-2.md#sheet-metal)). It is an MCP
read-only query.

### sheet_flange_corners

The corners a flange on several edges would have, for the Flange panel's
per-corner Miter and Corner Shape ([sheet_flange](#sheet_flange), several
edges).

```json
{"query": "sheet_flange_corners","body":"F3.b0",
 "edges":[{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c1[c4,c2]"}},
          {"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}}]}
```

`edges` are the boundaries as the definition gives them (`boundary`, then
`boundaries`), on the sheet at the timeline marker. The answer is `{"body":
…, "corners": [{"edges": [0, 1], "at": [x, y, z]}, …]}`: each pair of the
edges that meet, by their indices, and the corner's point (the middle of
the two ends on the front surface; across a recorded corner gap, where the
two edges' lines come closest). Edges that meet none of the others have no
corner, nor have edges of one face that run on from each other in one
line: their run is one edge, named by its first index, and
its ends meet the others; more than two edges at one corner are refused in words (`More than
two of the flange's edges meet at one corner; …`). The panel takes a picked
corner (an edge or a vertex) as the corner nearest the pick. Tests:
`cli.sheet_flange_edges_existing`, the model's `sheet_edges_tests.rs` (the
corners found).

### contour_roll_join

```json
{"query": "contour_roll_join", "sketch": "F5", "curves": ["c6"]}
```

Which sheet body a [sheet_contour_roll](#sheet_contour_roll) with this
profile (`sketch`, `curves`) would join: `{"body": "F3.b0"}`, or `{"body":
null}` when the profile is not one line or lies along no free straight edge
of a flat face of a valid sheet, on the edge's end face from one end of the
edge to the other (a sheet of a contour roll or a lofted flange is not
offered). The Contour Roll panel asks it when the profile is picked and gives
the roll that `body`.

Code: `core/model/src/document/flat_patterns.rs` (the query),
`core/model/src/sheet/folded/roll.rs` (the edge). Tests: the query in
`tools/cli/tests/sheet_contour_roll_join.json` (ctest
`cli.sheet_contour_roll_join`).

### flat_pattern

The Flat Pattern of a sheet-metal body as evaluated at the marker
([Flat Pattern](#flat-pattern)). An MCP read-only query.

```json
{"query": "flat_pattern","body":"F3.b0"}
```

Omitting `body` lists every item. Every bend is developed while the fixed
panel stays where it is, seen from the item's Seen From side
([Seen From and the drawing's frame](#seen-from-and-the-drawings-frame)).

**A valid answer** has `status: "valid"`, the source `sheet_version`,
`stationary`, `x_axis`, `reference_side`, `thickness`, the 3D `frame` of the
drawing on the viewed surface in the body's coordinates (`origin`, `x_axis`,
`y_axis`, `normal`; its normal away from the material), `regions` (the union
of all developed charts: one closed material region, exterior loop first,
then holes, as exact bounded curves), the developed `area`, the developed
solid's `volume`, 2D `bounds`, `domains` (`domain` and `to_flat`, each chart's
isometry into the drawing), `bends`, `settings` (the item's, its kept
`bend_order` among them) and `bend_order`. Each bend has `bend`, signed
`angle`, `radius`, `k_factor`, `allowance`, `direction` (`up` when its inside
is on the viewed side, otherwise `down`), `centerlines` at `u = BA/2` and
`tangents` at `u = 0` and `u = BA`, each line clipped to the bend's remaining
material; a kerf bend's also has `slits`, the slits in place of reliefs
([Kerf bends](#kerf-bends-living-hinges)). `bend_order` is `{"set": false, "bends": [{"number": 1, "bend":
{"feature": "F5", "slot": 0}}, …], "automatic": [{"feature": "F5", "slot":
0}, …]}`: `set` whether an order is kept, `bends` the order in force with
numbers, `automatic` the sheet's bends in their automatic order (also while an
order is set; empty for a sheet without bends).

A valid answer also has:

- `tears`: each Tear bend relief's slit as one cut line `{start, end,
  length}`, from the middle of its mouth on the outline to the middle of its
  bottom, in flat coordinates (a notch of the outline whose bottom is the Tear
  clearance long between two sides square to it). The outline and its area
  keep the notch as the body has it. The blank of a fold whose bend ends at a
  line torn by a slit is the blank less the slits' Tear clearance.
- `forms`: one per punch (`feature`, `form`, `"component"` for a component's
  form, `flat`, `direction` `up` when the forms stand out of the viewed side,
  `points`, and `curves` as lines, arcs and circles in flat coordinates); empty
  without forms ([sheet_punch](#sheet_punch)).
- `beads`: `feature`, `direction`, `outline` and `centerlines` as lines and
  arcs in flat coordinates ([sheet_bead](#sheet_bead)).
- `approximation`, for a sheet laid flat by triangulation
  ([sheet_convert](#sheet_convert) with `development` `triangulated`):
  `method` (`triangulation`), `triangles`, `edges` (the largest difference, mm,
  of a length along the pattern's edges from the faces'), `across` (of a
  length across it: the faces' lines between the edges, the straight lines
  between them, the diagonals not laid), `seam` (opened at a seam), `holes`
  (the number of holes laid out) and `folds` (`start`, `end` in flat
  coordinates and `angle` in degrees, positive folded towards the side seen:
  where two triangles meet at 0.01° or more; kept only where there is
  material). A pattern split where its strip's edges meet is two fans touching
  at a point: the Flat Pattern builds a blank of each fan and shows them
  together, and its `area` and `volume` are both fans'.

**Other answers.** A sheet without a body or sheet state at the marker gives
`status: "unavailable"`; an invalid sheet, a stale or inconsistent
development, a self-overlap or a developed solid that does not build gives
`invalid`; a later failure that blocks the sheet gives `blocked`. They return
`diagnostics` and no `regions`, so nothing can be exported from them. For an
invalid or blocked sheet the one diagnostic says why in words, as a sheet
feature on that sheet does: the feature that took the sheet meaning away by
its name, its reason and what can be done, without internal ids:

- a change that only removed material points to Sheet Cut (`this body is no
  longer sheet metal: Extrude2 changed it in a way its sheet metal cannot hold
  (the cut keeps the cutter's walls, …); to cut across bends, use Sheet Cut
  instead`); so does a change without a sheet-metal form, such as a Scale;
- one that added material points to the sheet's features that add it (`…
  (it adds material where it crosses a bend); to add material to sheet metal,
  use Face, Flange or Extend instead`);
- an import's fallback, the body its file stores in place of an item the
  import could not rebuild (a base feature that replaces the body), says so,
  why that body is no sheet and that the feature's import note gives the
  import's reason (`this body is no longer sheet metal: the import could not
  rebuild Flange5 and took the body the file stores for it, which its sheet
  metal cannot hold (the file's body adds material outside the sheet's flat
  faces); the feature's import note says why it was not rebuilt; to unfold the
  finished part, convert it with Convert to Sheet Metal`); where the feature
  carries the import's note (`Stands in for Flange4 (sheet walls … pass
  through each other. …)`), the diagnostic names the import's own reason from
  it instead, the first item's reason in its brackets, its first sentence
  (`this body is no longer sheet metal: the import could not rebuild Flange4
  (sheet walls Flange4 (bend) and Flange4 (bend 4) pass through each other)
  and took the body the file stores for it, which its sheet metal cannot hold
  (the file's body adds material outside the sheet's flat faces); to unfold
  the finished part, convert it with Convert to Sheet Metal`); without a note
  (a base feature made by a script) it points to the note. A sheet feature's
  refusal on such a body is its own;
- the feature that failed on a blocked sheet (`this body's sheet metal is
  blocked: Move1 failed on it`).

The browser's Flat Pattern row shows that diagnostic. The sheet's stored
diagnostics with the features' ids are its `causes` (`feature`, `message`),
for agents. Every other diagnostic is in words too: the body is "this body",
the walls a failed development names are named by their features as the
timeline names them (`SheetFlange3`, `SheetFlange3 (wall 2)`, `SheetFlange1
(bend)`), the feature of an overlay by its name; the same diagnostics with the
ids (`body F3.b0 has no Flat Pattern`, `panel F6 slot 0 does not develop flat:
…`) are its `details`, given only where they differ.

Code: `core/model/src/sheet/flat.rs` (`evaluate`, `current`,
`fingerprint`), `core/model/src/sheet/flat_tears.rs`,
`core/model/src/sheet.rs` (`refusal_noted`, `stood_in_reason`,
`FeatureWords::noted`), `core/model/src/document/flat_patterns.rs`
(`flat_pattern_json`, `flat_feature_note`). Tests: `flat_tears_tests.rs` (no
kernel), `sheet.rs` (`refusal_tests`).

### flat_point

Maps between a Flat Pattern's drawing and its body. An MCP read-only query.

```json
{"query": "flat_point","body":"F3.b0","flat":[2.8,10]}
{"query": "flat_point","body":"F3.b0","model":[3.5,10,-0.5]}
```

With `flat`, a drawing position, it answers the point of the body (`model`, on
the front surface); with `model`, a point of the body inside its material, the
drawing position (`flat`). Both answers have the `domain`, its `chart`
coordinates and the material `depth` from the front surface. A point outside
the material fails. On a sheet laid flat by triangulation
([sheet_convert](#sheet_convert) with `development` `triangulated`) a pattern
point has no place on the body: `flat` is refused (`the pattern is laid flat
approximately, by triangulation: its points have no exact place on the body`,
`core/model/src/sheet/flat.rs`). The DXF export and what the command UI asks follow the
same mapping.

### bend_table

The bend table of a sheet's Flat Pattern without a file. An MCP read-only
query.

```json
{"query": "bend_table", "body": "F3.b0"}
```

Arguments: `body`, and optional `reference_side` (`front` or `back`, for this
answer only). It answers what [export_bend_table](#bend-table-export) writes
in JSON: `bends` and `rows`, in the [bend order](#bend-order), each row with
`order`, its bend's number. An invalid or blocked sheet gives the Flat
Pattern's refusal. Code: `core/model-api/src/lib.rs` (`Query::BendTable`).

### sheet_bend_table

The bend tables MitCad ships, and the table of a rules feature or an allowance,
for the Bend Table allowance method of [sheet_rules](#sheet_rules). An MCP
read-only query.

```json
{"query": "sheet_bend_table","rules":"F1"}
{"presets":[{"id":"steel","label":"Steel","rows":264},…],
 "values":"allowance","preset":"steel","rows":[{"thickness":0.5,"radius":0.5,"angle_deg":5,"value":0.058},…],
 "csv":"thickness_mm,radius_mm,angle_deg,allowance_mm\r\n0.5,0.5,5,0.058\r\n…"}
```

Without arguments it lists the shipped tables (`presets`: `id`, `label`,
`rows`). With one of `rules` (sheet rules whose allowance is a bend table),
`allowance` (an allowance as the rules take it, with `rows`, `preset` or
`csv`: what a panel has) or `preset` (a shipped table's id) it also gives that
table (the export: `values`, `preset`, `rows`, `csv`), settled as a command
would settle it. Rules of another method are refused (`the allowance is a k
factor, not a bend table`).

Code: `core/model-api/src/sheet_bend_allowances.rs` (`bend_table_json`).
Tests: `core/model-tests/sheet/src/sheet_bend_allowance_tests.rs` (the query).

### sheet_process

```json
{"query": "sheet_process","component":"C0"}
```

`component` is optional (the active one when left out; MCP read-only). The
answer gives the profile of the component's newest sheet rules at the
marker (suppressed rules left out), else of its material, and the commands
the profiles filter:

```json
{"component":"C0","rules":"F1","process":"board","label":"Board","source":"rules",
 "commands":[{"command":"sheet.corner_relief","available":false,
   "reason":"Corner reliefs are for metal sheet; this part's sheet rules are for board."},
  {"command":"sheet.glue_flap","available":true}, …],
 "boards":[{"id":"c_flute","name":"Corrugated C flute 4 mm","thickness":4,"flute":"C","deduction":4}, …]}
```

- `rules` is null when the component has no sheet rules; then every
  command is available.
- `source` is `rules` (the rules name their `process`), `material` (the
  material's or its class's profile) or `default` (metal).
- `commands`: each filtered command with `available`, and when it is not
  available the `reason` in words, as the disabled command's tooltip shows
  it ("Finger joints are for laser-cut sheet (plywood, MDF, acrylic); this
  part's sheet rules are for board."). Filtered: Corner Relief and Hem
  (metal); Jog (metal and board); Glue Flap, Standard Box and Export Die
  Line (board); Finger Joint, T-Nut Slot, Kerf Bend and Flat Pack (laser
  sheet). The other sheet
  commands are offered for every profile.
- `boards`: the board profile's boards (`id`, `name`, `thickness`, `flute`,
  `deduction`), which [add_standard_box](#add_standard_box)'s `board` names.

Each sheet body's profile, allowance method and kerf: the
[sheet_bodies](#sheet_bodies) query. The profiles themselves: [Sheet process
profiles](#sheet-process-profiles).

Code: `sheet_process_json` in `core/model/src/document/flat_patterns.rs`,
`PROCESS_COMMANDS`, `fits` and `BOARD_PRESETS` in
`core/model-leaves/src/sheet/process.rs`.

## Sheet Walls of cuts by other features

An `extrude`, a `revolve` or a `combine` with the operation `cut`, and a
`hole` (which always cuts), take `sheet_walls`, the walls they leave in a
folded sheet's material. The Extrude cut's field
and its messages are described in
[An Extrude cut's walls in sheet metal](solid-features.md#an-extrude-cuts-walls-in-sheet-metal);
a Hole and a Revolve cut take the same two values (`features/hole.rs`,
`features/revolve.rs`; the sheet-domain adapter, `sheet/rederive.rs`
`sheet_walls`):

```json
{"type": "hole", "placement": {"type": "plane", "plane": "xy", "points": [[250, 2, 0]]},
 "flip": true, "diameter": 12, "extent": {"type": "through_all"},
 "participants": ["F3.b0"], "sheet_walls": "square"}
{"type": "revolve", "profiles": [...], "axis": "z", "extent": {"type": "full"},
 "operation": "cut", "participants": ["F9.b0"], "sheet_walls": "square"}
```

- The choice matters where the cut is not square to the sheet: a hole or a
  revolution across a bend or through an inclined face. A simple hole
  normal to one flat face is cut from that face's material domain as a
  `sheet_cut` is, whatever `sheet_walls` names
  ([hole](holes-machine-elements.md#hole)).
- `square`: the walls are rebuilt square to the local faces; the body is
  the rebuilt sheet and keeps its Flat Pattern. A cut that does not go
  through the material is refused in words.
- `cutter`: the hole's or the revolution's own walls. Where they are not
  square, the body stops being sheet metal, with the warning `the cut
  keeps the cutter's walls, …`, which the preview and the Flat Pattern show.
- A Revolve with another operation and `sheet_walls` is refused (`only a
  cut chooses the walls it leaves in sheet metal`).

**In a bend** (every cut that chooses its walls: Extrude, Combine, Hole,
Revolve; `sheet/rederive_bends.rs`): `square` removes what the cutter took
on either surface of the bend, as on a flat face: where one surface's loss
holds the other's, that loss alone, else both. Both footprints are taken in
the bend's developed coordinates (the angle times the neutral radius), so
the rebuilt wall is radial through the thickness and no sliver of the
bend's inner surface stays inside the cutter. Where the losses cannot be
cut, the cut's warning gives the reason in the preview (`its walls cannot
be made square to the sheet, so the body is no longer sheet metal: …`).

**A cut without `sheet_walls`** (an `extrude` or `revolve` cut, a `combine`
cut or a `hole` saved without the field) is cut square in the bends it
crosses and keeps the cutter's walls elsewhere. When that leaves the sheet
body without a valid sheet, the feature succeeds with a warning (status
`warning`) that the panel's preview and the Timeline show: `the body is no
longer sheet metal and has no Flat Pattern: <reason>`. Where the
re-derived sheet is not the cut's result (the adapter's reason `the result
is not the sheet's material changed through its thickness (…)`, with
volumes), the reason is given in words in its place, in the warning and in
the sheet's invalidation, and so in the Flat Pattern's diagnostic too: `the
cut keeps the cutter's walls outside the bends, and they do not go through
the sheet's thickness square to the material, so the sheet cannot be
flattened; choose the Sheet Walls Square to Sheet to keep it sheet metal`.
A reason the adapter already gives in words is kept as it is. Other
features that replace a sheet body without `sheet_walls` (fillets, joins,
moves, an import's stored bodies) say it in their own ways; a cut that
keeps a valid sheet warns nothing.

Code: `adapt`, `cuts_material` and `legacy_cut_reason` in
`core/model/src/sheet/rederive.rs`; `sheet/rederive_bends.rs`. Tests:
`cli.sheet_cut_square_walls_hole_revolve`
(`tools/cli/tests/sheet_cut_square_walls_hole_revolve.json`: a through
hole and a Revolve Cut, each a cylinder of diameter 12 square to a face,
across its bend and through a flange at 70 degrees: with `square` a valid
sheet whose Flat Pattern has the hole and no interference with the cutter
as a body of its own, so nothing of the bend's back surface is left inside
it; with `cutter` no sheet and the Flat Pattern refused; without the field
no sheet), `cli.sheet_cut_square_walls` (a circle across a bend cut from
the wider back surface's loss there; a cut without the field warns),
`core.model-tests.sheet` (`sheet_walls_tests.rs`:
a Revolve Join refused, a hole's unknown walls, the choice of holes and
Revolve cuts through saving and opening again) and the UI design
`tools/ui-scripts/sheet-walls.json`.

### Corners of lofted flanges and rolls

A `fillet` or a `chamfer` on an edge through the thickness of a lofted
flange's flat facet or of a contour roll's flat region (a roll of its
own) is re-derived as a cut: its faces stand square to the sheet, and the
blank loses the rounded or bevelled corner (by the facet's map exactly,
by the roll's map on a roll). Where the edge of such a face ends within
the sheet's tolerance (0.1 nm) of the chart's edge, the cut is closed
along the boundary without a line or a piece of no length.

`sheet_corner_round` and `sheet_corner_chamfer` take these corners too
([Corner Round on lofted flanges and
rolls](#corner-round-on-lofted-flanges-and-rolls)).

Code: `core/model/src/sheet/folded/lofted_cut.rs` (`cut_tools`,
`closing`), `core/model/src/sheet/rederive.rs` (`regions`). Tests:
`lofted_cut_tests.rs`, `rederive_tests.rs`,
`cli.sheet_contour_roll_dressups` (a flat ring's corners by Fillet and
Chamfer) and `cli.sheet_lofted_flange_dressups` (a press brake lofted
flange with bends: its free corners by Fillet and Chamfer, the sheet's
state and faces printed when one fails).

## Flat Pattern

A sheet-metal body's Flat Pattern is its developed blank: every bend
developed while one panel stays where it is. The [set_flat_pattern](#set_flat_pattern)
and [remove_flat_pattern](#remove_flat_pattern) commands keep its settings,
the [flat_pattern](#flat_pattern) and [flat_point](#flat_point) queries read
it, [set_bend_order](#set_bend_order) and [bend_table](#bend_table) give the
order its bends are made in, and the exports below write it to files. To
develop a sheet in the timeline itself, use [sheet_unfold](#sheet_unfold) and
[sheet_refold](#sheet_refold).

### Flat Pattern items

A Flat Pattern is a derived document item, one per sheet-metal body, saved in
the design file (`flat_patterns`). It is not a timeline feature and never a
body: body lists, occurrences and physical properties do not see it, and all
occurrences of a component share it. It is evaluated on demand at the timeline
marker from the body's current sheet state, so edits made after it was set are
included. Repeated queries reuse the evaluation while the sheet state, the
rules, the settings and the algorithm stay the same.

Its settings (`FlatPatternDef`, `core/model/src/sheet/flat.rs`):

| Field | Meaning |
|---|---|
| `stationary` | the panel that stays fixed and defines the 2D frame (`{"feature","slot"}`) |
| `x_axis` | `{"type":"panel_x"}`, the fixed panel's own material x axis (the one value) |
| `reference_side` | Seen From: `front` (default) or `back`, the material surface the drawing looks at |
| `shown` | the application shows the developed solid in place of the folded body (a display choice, written only when true) |
| `bend_order` | the bends in the order they are made, first first; left out while the order is automatic ([Bend Order](#bend-order)) |
| `seen_side` | the frame looks from the Seen From side ([Seen From and the drawing's frame](#seen-from-and-the-drawings-frame)); written only when true |

A body without an item develops with the settings a new item would get: its
first (lowest) panel, the panel's x axis and the front side. Where the fixed
panel's feature gives the sheet no panel any more (the sheet made again, such
as by Convert to Sheet Metal on the body an import's fallback stored), the
item develops from the sheet's first panel. `shown` and `bend_order` are not
part of the evaluation (its fingerprint leaves them out): the developed blank,
its bend lines and its DXF file are the same with any order or none, shown or
not.

Paste New and inserting a copy of a design copy the items of the copied
bodies, split pieces `F<cut>.b<k>` included, with their settings and the fixed
panel's feature mapped to its copy; each copy has its own item. A component
copied as bodies (made from bodies, or linked) has no sheet state and no item.

The browser's Flat Pattern row of a sheet shows the item and, for a pattern
that is not valid, the diagnostic that says why
([flat_pattern](#flat_pattern)).

### Seen From and the drawing's frame

`reference_side` (Seen From) names the material surface the drawing looks at,
and the drawing looks at it from outside the sheet. The drawing is in the
fixed panel's material coordinates (its chart), so it does not move with the
body and does not depend on which bends the timeline has opened. Its `frame`
lies on the named surface with its normal away from the material, and the
outline, the bend lines, the forms and the Flat Pattern views are drawn as
seen along it; up bends (inside on the viewed side) rise towards the eye.
Whichever panel is fixed, the blank of the same side is the same way round. A
Face's material lies along its sketch's normal (front on the sketch, back at
`+thickness`), so a Face's Flat Pattern seen from the front is seen from below
the sketch, mirrored against the sketch as drawn; from the back it is the
sketch as drawn. The chart is mirrored (`x -> -x`) where the eye looks
against the front frame's normal (`mirrors_chart`).

An item carries `seen_side: true`. An item without it (saved by an older
version) keeps its frame: the fixed panel's front frame, on the back surface
with its x axis reversed for `back`, so a design opened again draws, exports
and cuts as it did. Any [set_flat_pattern](#set_flat_pattern) that gives
`stationary`, `x_axis` or `reference_side` (Edit Flat Pattern's OK) sets
`seen_side`; one that gives only `shown` (Show Flat Pattern) keeps the item's
frame (`FlatPatternDef::keeps_frame`). A body without an item takes
`seen_side` as a new item does. Where an edit changes the frame of such an
item (a Face fixed), its drawings' Flat Pattern views lay the blank mirrored
and carry what they keep with it, as for another fixed panel
([What is drawn in a Flat Pattern view follows its
blank](drawing-views.md#what-a-view-keeps-follows-its-blank)):
details' circles, breaks, annotations, drawn items and local sections,
mirrored onto the same features, in the same undo step. Turning such an item
from its front to its back mirrors its views twice (the Seen From's turn and
the frame's), so their picture and contents stay. A Flat Pattern view has no
views projected or cut from it (the drawing's check refuses them: "a Flat
Pattern view has no projected or section views"), so its details are all that
share its coordinates and follow its blank.

Cut sheets' and die lines' marks (`MarkFrame`) are laid in the frame's
coordinates as they are, without turning them over again.

Code: `core/model/src/sheet/flat.rs` (`FlatPatternDef::seen_side`,
`FlatPatternDef::keeps_frame`, `mirrors_chart`, the frame in `evaluate`),
`core/model/src/document/flat_patterns.rs` (`set_flat_pattern`,
`flat_settings`), `core/model/src/file/v2.rs` (`FlatPatternIn`),
`core/model-api/src/drawing_annotations/flat_flip.rs`
(`FlatFlipOps::fixed_panel_moves`), `core/model-api/src/cut_sheets.rs`,
`core/model-api/src/sheet_process.rs`. Tests:
`core/model-api/src/drawing_annotations/flat_flip_views_4967_tests.rs`
(mock kernel: a Face seen from its front below and from its back above; an
item without `seen_side` keeps its frame, Show keeps it, Edit Flat Pattern
gives the frame of the side and carries a drawn line and a detail mirrored,
undo and redo; turned to its back it keeps its picture; projected and section
views of a Flat Pattern view refused), `sheet_flat_tests`,
`flat_pattern_view_tests`, `flat_pattern_flip_4696_tests`, and
`cli.drawing_flat_pattern_fixed_panel` (OCCT: an L with a Face and a Flange,
each panel fixed, from each side: the frame on the named surface, its normal
away from the material, the Face's chart the same way round in both blanks;
the Flat Pattern view's detail, circle and line following the Flange fixed, a
half turn).

### Showing the Flat Pattern

With `shown` true the application shows the developed solid in place of the
folded body. The solid comes from `analysis_shape`
`{"shape":"flat_pattern","body":"F3.b0"}`, in the body's coordinates (the
fixed panel where it is folded); null for a pattern that is not valid. A
sheet shown flat shows its punched forms on the viewed surface. Showing and
hiding is an undo step labelled `Show Flat Pattern` or `Show
Folded Body` that evaluates nothing again.

### Bend Order

The order a press brake makes a sheet's bends in, numbered from 1, kept with
the sheet's Flat Pattern item (`bend_order`, left out while the order is
automatic). Only the bends with a line on the Flat Pattern are numbered (those
the bend table lists).

- **Automatic order** (no order set): from the outside in, the bend whose
  line lies farthest from the middle of the blank's bounds first (the
  distance from that point to the line through each piece of the bend's
  centre line, the farthest piece's); bends as far out (within 0.01 mm) by
  the length of their lines, the shorter first, then by id. It does not
  depend on the viewed side.
- **A set order** lists bends; the order in force is its bends that the
  sheet still has, in its order, then the others in their automatic order.
  So a bend removed later is passed over and the others close up, and a bend
  added later takes the next number.

[set_bend_order](#set_bend_order) sets or clears it; the
[flat_pattern](#flat_pattern) query's `bend_order` and the
[bend_table](#bend_table) query give it; the bend table export, a Flat Pattern
view's bend notes and a drawing's bend table follow it.

In the application the Bend Order panel numbers the bend lines of a sheet
shown flat with the automatic order while *Automatic Order* is checked, before
OK (`tools/ui-sheet-bend-order-flat-test.sh`, app/COMMANDS.md).

Code: `core/model/src/sheet/bend_order.rs` (`numbered`),
`core/model/src/document/flat_patterns.rs`. Tests:
`core/model-tests/sheet/src/sheet_bend_order_tests.rs` (the automatic order
of a bracket's four bends, a set order with a bend removed and bends added,
picks moved to their numbers and the refusals, the bend table's rows and CSV
column, a sheet without bends with `automatic` empty; on the mock kernel the
command's refusals in words, the order saved and opened with the Flat Pattern
and the same blank and DXF with it), `cli.sheet_bend_order`
(`tools/cli/tests/sheet_bend_order.json`, OCCT: a 100 x 60 bracket with four
flanges in its automatic order F5, F7, F4, F6 and two set orders, F6, F4, F5,
F7 among them, through the `bend_table` and `flat_pattern` queries and a
drawing's Flat Pattern view with its numbered notes and a bend table; a bend
deleted and one added), `cli.drawing_flat_pattern_view` (the numbered note)
and `app/tests/drawing_tools.cpp` (the Bend Table tool).

### Bend notes and bend tables on drawings

A Flat Pattern view's bend notes start with the bend's number (`1: UP 90°
`number`. The bend table on a drawing view
(`bend_table`), a row per bend in the bend order: [Tables on drawing
views](drawing-annotations.md#tables-on-drawing-views). Code:
`drawing_flat.rs` (`bend_numbers`).
(`bend_numbers`), `tables_def.rs` (`BEND_COLUMNS`, `check_bends`).

### DXF export

```json
{"cmd": "export_flat_pattern_dxf","body":"F3.b0","path":"flat.dxf",
 "units":"mm","version":"r2000","tangents":false,"reference_side":"front"}
```

Writes the body's (uid or name) Flat Pattern to a `.dxf` file: the item's
settings, or those a new item would get when the body has none (its lowest
panel, the panel's x axis, the front); `reference_side` views the other side
for this file only. Only a valid pattern is written; an invalid, blocked or
unavailable one fails with its reasons and writes nothing. The refusal a
person reads names the body as the browser does, or says "this body" or "this
sheet" when it has no name at the marker, never by its uid: `the Flat Pattern
of Bracket is invalid: this body is no longer sheet metal: Scale1 changed it
…`; its detail for agents (the text after the error's `[placed: …]` line) has
the body's uid, the reasons with their ids and each cause as `[F5: …]`.

The drawing is made from the evaluated outline and bend lines, never from the
solid: each cut contour once (no front/back duplicates), with consecutive
pieces of one line or circle that chart seams split joined again (a straight
edge across a bend is one `LINE`, a hole one `CIRCLE`); exact arcs, ellipses
and splines are kept.

| Layer | Entities | Colour |
|---|---|---|
| `CUT_OUTER` | the exterior contour | 7 |
| `CUT_INNER` | holes and other inner contours | 6 |
| `BEND_UP` | centre lines (`u = BA/2`) of bends whose inside is on the viewed side | 3 |
| `BEND_DOWN` | centre lines of the other bends | 1 |
| `BEND_TANGENT` | with `tangents`: lines at `u = 0` and `u = BA` | 8 |

More on these layers and on layers of their own:

- **Tear slits**: the DXF closes the contour across each Tear notch's mouth
  and draws the slit's line on the contour's cut layer, so the slit is cut
  once (`sheet/flat_dxf.rs`); the cut sheet and a Flat Pattern view draw it
  so too ([Tears on the cut sheet and in Flat Pattern
  views](manufacturing.md#flat-pattern-parts-marks-and-tears)).
- **Kerf bends**: a kerf bend's slits are written on `CUT_INNER`
  ([Kerf bends](#kerf-bends-living-hinges)).
- **Forms and beads**: punched forms on the layer `FORM` (as each punch's
  `flat` setting says; no such layer without forms) and beads on `BEAD`
  ([sheet_punch](#sheet_punch), [sheet_bead](#sheet_bead)).
- **Triangulated patterns**: with `"folds": true`, a pattern laid flat by
  triangulation also has the lines its triangles fold along on `BEND_UP` and
  `BEND_DOWN` (the approximate development of [sheet_convert](#sheet_convert)).
- **Process profiles**: a sheet with a process profile is written on the
  profile's layers (metal `CUT_OUTER`, `CUT_INNER`, `BEND_UP`, `BEND_DOWN`;
  board `CUT`, `CREASE`, `CREASE_REVERSE`; laser sheet `CUT_OUTER`,
  `CUT_INNER`, `SCORE`, `ENGRAVE`; [Output layers](#output-layers)); the die
  line export is under [Die lines](#die-lines).

The layers of the table are declared even when empty. Coordinates are the pattern's frame
([Seen From and the drawing's frame](#seen-from-and-the-drawings-frame)), so
the drawing stays put when the body is edited, and are written in `units`
(the design's length unit when left out; `mm`, `cm`, `m`, `in`, `ft` and the
other units `set_units` reads; `unit` is an older name of it) with `$INSUNITS`
and `$MEASUREMENT` set
([DXF units](import-export.md#the-length-unit-of-dxf-files)).
`version` is `r2000` (default) or `r12`. The answer has `path`, `body`, `unit`
and `units` (both the unit written), `stationary`, `reference_side`,
`entities`, `layers` (`name`, `entities`), `bends` (`up`, `down`) and `bounds`
(in the unit). `mitcad-cli export-flat` runs it; MCP's `model_export` takes
`format: "dxf"` with `flat_pattern` (the body) instead of `sketch`. It is a
file IO command.

### Bend table export

```json
{"cmd": "export_bend_table","body":"F3.b0","path":"bends.csv",
 "format":"csv","reference_side":"front"}
```

Writes a UTF-8 CSV or JSON file from the same evaluated Flat Pattern as the
DXF export, including its fixed panel and viewed side. An explicit
`reference_side` applies only to this export. The command accepts a body uid
or name. Without `format`, a `.json` path selects JSON and other paths select
CSV. An invalid or blocked sheet gives the Flat Pattern's refusal.

Each centre-line piece is a row, in the sheet's [bend order](#bend-order). A
cut-out that splits a bend gives multiple rows with the same bend id. The
columns carry the body and rule names, thickness, K-factor, bend id, signed
rotation from flat, direction from the viewed side, inside radius, allowance,
line length, start and end coordinates, the included angle between the two
sides, and last `order`, the bend's number in the bend order. Lengths are in
millimetres and angles in degrees, as the names `thickness_mm` and `angle_deg`
indicate; the `k_factor` and `allowance_mm` columns follow the rules'
allowance method. The JSON file has the number of written bends and a `rows`
array whose `bend` preserves the Flat Pattern's `{feature, slot}` id. CSV uses
`feature:slot` for that id. Its text fields are quoted and a leading
apostrophe protects names that a spreadsheet could read as formulas. The
result gives `path`, `body`, `format`, `reference_side`, `bends` (the number
of distinct written bends) and `rows` (the number of line pieces). It is a
file IO command; the [bend_table](#bend_table) query gives the same rows
without a file.

## Sheet process profiles

A sheet part's **process profile** says what it is made of and how. Its
sheet rules hold it, together with the rules that go with it: the allowance
method, the kerf and the flute. The logic that depends on the process is in
the profile (`core/model-leaves/src/sheet/process.rs`): the commands it offers
(the [sheet_process](#sheet_process) query), its output layers and its
joint defaults.

- `metal` (the default): folds with a bend allowance; hems and reliefs.
- `board` (cardboard, corrugated board, folding carton, corrugated
  polypropylene): folds at creases, with a crease table or a measured
  allowance or deduction per fold; glue flaps
  ([add_glue_flap](#add_glue_flap)), standard boxes
  ([add_standard_box](#add_standard_box)), die lines.
- `laser_sheet` (plywood, MDF, acrylic): plates are ordinary solids of the
  sheet's thickness, joined by finger joints ([finger_joint](#finger_joint)),
  T-nut slots ([t_nut_slot](#t_nut_slot)) or mortises and tenons. Its
  parts do not fold in the fold engine; its one bend is a kerf bend (a
  living hinge, [Kerf bends (living hinges)](#kerf-bends-living-hinges)).

```json
{"cmd": "add_feature","def":{"type":"sheet_rules","process":"board","flute":"C",
 "thickness":4,"bend_radius":0.5,
 "allowance":{"type":"crease_table","rows":[
   {"thickness":4,"flute":"C","direction":"across","deduction":3.2},
   {"thickness":4,"flute":"C","direction":"along","side":"inner","allowance":5.1}]},
 "kerf":0.1,"reference_side":"front",
 "bend_relief":{"type":"round","width":1,"depth":2},
 "corner_relief":{"type":"round","width":1,"depth":2}}}
```

The [sheet_rules](#sheet_rules) fields of the profile:

| Field | Meaning |
|---|---|
| `process` | `metal`, `board` or `laser_sheet`. Left out, the rules' component's material gives it: the material's own `sheet_process` (`create_material` and `edit_material` take it, null takes it away), else its class's (metal for Metal, laser sheet for Wood and General Plastic), else metal. Board is never taken from a class: a board material says so by its own `sheet_process`. |
| `kerf` | mm, at least 0, default 0: the width the cutting beam takes away. Cut sheets compensate each part for its own rules' ([Kerf compensation of cut sheets](#kerf-compensation-of-cut-sheets)), and a kerf bend's slits take it as their width when the lattice gives none. |
| `flute` | The board's flute, for the crease table. |

The Materials window's **Sheet Process** (By Class, which names the class's
profile, or Metal, Board, Laser Sheet) sets a material's `sheet_process`
(`edit_material`).

### Allowance methods

Every method of a rules feature's (or a fold's own) `allowance` gives a fold
an effective K-factor, the neutral surface's place in the thickness, so the
fold engine, Unfold and the Flat Pattern develop each fold the same way. A
measured value is of a 90 degree fold; other angles use the same neutral
radius (`allowance / (pi / 2)`), so the K-factor is
`(allowance / (pi / 2) - r) / t`.

- `{"type":"k_factor","k":0.44}`: K in `[0,1]`.
- `{"type":"bend_allowance","allowance":3.5}`: the measured flat length of
  a 90 degree fold.
- `{"type":"bend_deduction","deduction":0.2}`: the measured deduction of a
  90 degree fold; the allowance is `2 (r + t) - deduction`. A nearly sharp
  crease (a deduction close to 0) needs more than K = 1 gives: the neutral
  surface then lies outside the material, which the fold engine takes (the
  kernel maps the bend's chart by any positive neutral radius). A deduction
  for which the fold develops to 0 mm or less is refused in words ("the
  measured fold gives no bend allowance: …").
- `{"type":"crease_table","flute":"C","direction":"across","rows":[…]}`:
  each row is `thickness`, optional `flute`, `direction` (`along` or
  `across` the flutes, `any` when left out), `side` (`inner` when the
  sheet's front ends up inside the fold, `outer`, `any`) and exactly one of
  `allowance` and `deduction` (of a 90 degree fold). A fold takes, among the
  rows whose flute (the table's, else the rules' `flute`), direction and
  side match (a row's missing flute and `any` match everything), the one of
  the nearest thickness, a more specific one first. A fold closing towards
  the front (a negative angle) is `inner`; a reverse crease (a fold whose
  inside is on the sheet's back) is matched as `inner` or `outer` by its
  side. A table needs rows; a row with both values or neither fails the
  rules. No row for a fold is refused in words ("the crease table has no row
  for a fold of 4 mm board of flute C across the flutes with the front
  outside the fold").
- `{"type":"kerf_bend","slit_length":20,"gap":3,"pitch":1.5}` (optional
  `slit_width`, else the rules' `kerf`): a living hinge, [Kerf bends (living
  hinges)](#kerf-bends-living-hinges).
- `{"type":"bend_table",…}` and `{"type":"equation","expression":…}`: the
  allowance by a table of thickness, radius and angle, or by an expression
  (bend tables and unfold equations, with the
  [sheet_bend_table](#sheet_bend_table) query).

Rule slots are `allowance.k`, `allowance.allowance`, `allowance.deduction`,
`allowance.rows[i].thickness|allowance|deduction`,
`allowance.slit_length|gap|pitch|slit_width` and `kerf`: ordinary
parameters (K is unitless, the rest are lengths).

### A fold's own allowance

[sheet_flange](#sheet_flange), [sheet_bend](#sheet_bend) and
[sheet_fold](#sheet_fold) take `allowance`, any of the [allowance
methods](#allowance-methods), in place of the rules' for that fold (a
per-bend override, its slots under `allowance.`). A `crease_table` without
rows picks the rules' rows in its own `direction` (and `flute`, when it
names one):

```json
{"type":"sheet_fold","body":"F3.b0","panel":{"feature":"F3","slot":0},
 "line":{"sketch":"F4","curve":"c1"},"stationary_side":"left",
 "angle":1.5707963267948966,"allowance":{"type":"crease_table","direction":"along"}}
```

### Output layers

A profile writes each meaning on its preset's layer (`OutputPreset::of`):

| Profile | Layers |
|---|---|
| metal | `CUT_OUTER`, `CUT_INNER`, `BEND_UP`, `BEND_DOWN` |
| board (the die line) | `CUT` (outer and inner), `CREASE`, `CREASE_REVERSE` (a reverse crease: a fold whose inside is on the sheet's back) |
| laser sheet | `CUT_OUTER`, `CUT_INNER`, `SCORE`, `ENGRAVE` |

### Kerf bends (living hinges)

```json
{"type":"sheet_fold","body":"F3.b0","panel":{"feature":"F3","slot":0},
 "line":{"sketch":"F4","curve":"c3"},"stationary_side":"left",
 "angle":1.5707963267948966,"position":"bend_line",
 "allowance":{"type":"kerf_bend","slit_length":20,"gap":3,"pitch":1.5}}
```

A kerf bend is laser sheet's one bend: a Fold (or Flange or Bend) whose
allowance, its own or the rules', is `kerf_bend`. Its neutral surface lies
in the middle of the thickness (K 0.5), so the strip unfolds to its
mid-thickness length.

- **Radius.** At least the lattice's least, `t p / (2 w) - t / 2`
  (`SlitLattice::min_radius`: a row's slit, `w` wide, closes at most by its
  width, so the inside surface may shorten by at most `w / p`). A fold
  without a radius of its own takes the larger of the rules' radius and
  that least; a smaller radius of its own is refused in words ("the kerf
  bend's radius (5 mm) is smaller than its slit lattice bends to (6.5 mm):
  space the slits closer or widen them").
- **Slit width.** `w` is the lattice's `slit_width`, else the rules'
  `kerf`; without either the bend is refused.
- **The slits.** The bend's record carries the lattice (`lattice` of the
  [sheet_state](#sheet_state)'s bend), and its Flat Pattern bend
  ([flat_pattern](#flat_pattern)'s `bends[].slits`) has the slits in place
  of reliefs and its centre line: rows `pitch` apart across the developed
  strip (as many as fit, centred), each row's slits `slit_length` long with
  `gap` between them and from the strip's material ends (its chords:
  openings of the strip are kept), every other row shifted by half a
  period, pieces shorter than the gap left out. The Flat Pattern DXF and a
  cut sheet write the slits on the inner cut layer (`CUT_INNER`) in place of
  the bend line.

Tests: `cli.sheet_kerf_bend` (OCCT).

### Die lines

```json
{"cmd": "export_die_line","body":"F4.b0","path":"box.pdf"}
```

`export_die_line` writes a sheet's Flat Pattern as a die line: `dxf` with
the layers of its profile's output preset (board: `CUT`, `CREASE`,
`CREASE_REVERSE`; for cutting tables), or `pdf` (a page at 1:1 with a
10 mm margin: cuts solid, creases dashed, reverse creases chain-dotted).
The format is `format`, else the path's extension; another one is refused
("…: a die line is written as DXF or PDF"; CF2 is not written). `marks`
([Marks and profile layers](#marks-and-profile-layers)) are laid on the
Flat Pattern's fixed panel. The answer has `path`, `format`, `body`,
`process` and the DXF `layers` with their entity counts. A sheet without a
valid Flat Pattern is refused with its reasons ("the sheet has no die line:
…"). In the application, Export Die Line is offered for board only.

Code: `export_die_line` in `core/model-api/src/sheet_process.rs`.

### Marks and profile layers

A cut sheet's part takes `marks` (`add_cut_sheet_parts` with the parts,
`edit_cut_sheet_part` in place of the part's):
`[{"sketch":"F9","kind":"engrave"}]`, `kind` `engrave` or `score`. Each
sketch's curves and text outlines (construction curves left out) are laid
on the part along the face it is seen along (on a Flat Pattern part, in its
fixed panel's plane, mirrored for a back view) and placed with it.
`export_cut_sheet` writes them on the part's profile's engrave and score
layers (`ENGRAVE`, `SCORE` for laser sheet and metal; `PRINT`, `SCORE` for
board) and as SVG layers. A Flat Pattern part's bend lines take its
profile's bend layers (`BEND_UP` and `BEND_DOWN` for metal, `CREASE` and
`CREASE_REVERSE` for board, `SCORE` for laser sheet), and a kerf bend's
slits are cut on `CUT_INNER` in place of its line. A part's profile is its
body's sheet rules', else its component's material's, else metal.
`export_die_line` takes `marks` too.

### Kerf compensation of cut sheets

A cut sheet takes each part's kerf from the part's own Sheet Rules, or has one
of its own for every part ([Kerf compensation on cut
sheets](manufacturing.md#kerf-compensation-on-cut-sheets)). `export_cut_sheet`
moves each loop's path half the kerf away from the material, outer loops
out and holes in, so the beam leaves each part at its size
(`cut_sheet::kerf_compensated`): each piece is moved along its normals, a
line as a line and an arc as an arc about its centre, other curves as the
lines of their points; where two lines meet the corner is mitred, a mitre
longer than four times the offset bevelled; where an arc meets another
piece the path turns about the corner outside it, or both end where they
cross inside it. A slit no wider than the kerf is written once, as its
centre line ([Kerf compensation on cut
sheets](manufacturing.md#kerf-compensation-on-cut-sheets)).

### Arcs in a Contour Flange's chain

A [sheet_contour](#sheet_contour)'s `curves` may hold a sketch arc between
two of its lines: the arc is the bend at their corner. It has
to be tangent to both lines at its ends, the chain running on along it, and
to turn as they do (an arc at a chain's end, two arcs in a row, an arc that
is not tangent or that runs the long way round are refused in words). The
corner is the lines' virtual sharp and the arc is the bend's surface on the
chain, so its inside radius is the arc's radius where the chain is the
bend's inside (the material on the side away from the arc's centre) and the
arc's radius less the thickness where the chain is its outside; with
`side: center` the arc is the middle, the inside radius the arc's less half
the thickness. An arc not larger than that is refused. The lines' panels
are the lines as drawn; `radius` and the rules' bend radius shape only the
corners where two lines meet. Panels and bends keep their slots by the
lines and corners (an arc takes no slot of its own).

```json
{"type":"sheet_contour","rules":"F1","sketch":"F2","curves":["c3","c6","c8"],"width":50}
```

(`c3` a line from (0, 0) to (40, 0), `c6` a quarter arc of radius 10 about
(40, 10) on to (50, 10), `c8` a line up to (50, 40): with the material on the
right a bend of inside radius 10 at the corner (50, 0), panels 40 and 30.)

The Contour Flange command's *Section* takes such arcs too; on an edge
([sheet_contour_flange](#sheet_contour_flange)) the section stays lines
only. The `.sldprt` import reads a base flange whose profile draws an arc
between its walls as such a chain (`core/sldprt/README.md`).

Code: `core/model/src/sheet/folded/contour.rs` (`chains_of`). Tests: its
unit tests (`contour_tests.rs`: the corner and radius of an arc's bend, the
chain listed either way, refusals) and `cli.sheet_contour_arc` (OCCT
volumes, boxes, bends and Flat Pattern areas with the material on either
side, centred, and with a corner of two lines after the arc).

### Unfold and Refold of a Contour Roll

A Contour Roll's Flat Pattern has a face for each straight and each bent
region, as a flange's has, and Unfold lays the roll flat whole.

- **The blank's faces.** The developed solid of a Flat Pattern whose sheet
  has a Contour Roll (of its own, along a path or about an axis, or joined
  to a sheet's edge) has the roll's front and back faces divided at its
  bends' tangent lines (the limits of each arc of its section and of its
  path, where they lie inside the material and once each,
  `Kernel::split_faces_along_curves`): each straight and each bent region
  is a face of its own (`<F>:sheet_front(0)#k`, `sheet_back`), still one
  blank of the same size, thickness, area and volume. The bends, their
  lines, the DXF and the bend table are as before.
- **Unfold with no bends** (`sheet_unfold`, `bends` empty) on a Contour
  Roll of its own lays the whole roll flat, as its Flat Pattern lays it:
  the roll's chart keeps its material coordinates (its arcs opened at their
  developed lengths) in the plane touching the roll where its blank starts,
  and the sheet records the rolled chart for the Refold (`opened_panels`).
  `stationary` is the roll's panel (`{"feature": <roll>, "slot": 0}`, which
  the `sheet_reference` query answers for the roll's front and back faces).
  The flat sheet then takes the other sheet metal features as any flat
  sheet does.
- **Bends.** An Unfold with bends on a roll opens chosen arcs of it and
  keeps the others rolled ([Unfold of a Contour Roll's chosen
  arcs](#unfold-of-a-contour-rolls-chosen-arcs)). A roll
  joined to a sheet's edge is refused, as by every sheet metal feature.
- **Refold** (`sheet_refold` of that Unfold, `bends` empty) gives the
  rolled body back exactly as it was just before the Unfold and the rolled
  chart with it. The kernel's sheet construction builds no rolled chart
  (the roll's feature builds its body), so the sheet must not have changed
  while it lay flat; a cut, an extension, a flange or a move made in
  between is refused in words: "the contour roll was changed while it lay
  flat (cut, extended, given a flange or moved): Refold folds a contour
  roll back only as the Unfold laid it flat; make the change before the
  Unfold or after the Refold".

```json
[{"type":"sheet_unfold","body":"F4.b0","stationary":{"feature":"F4","slot":0},"bends":[]},
 {"type":"sheet_refold","body":"F4.b0","unfold":"F5"}]
```

Code: `core/model/src/sheet/flat.rs` (`split_at_tangents`),
`core/model/src/sheet/folded/develop.rs` (`unfold`, `laid_flat`,
`rolled_back`). Tests: `roll_tests.rs`
(`a_path_rolls_flat_pattern_has_a_face_for_each_straight_and_bent_region`:
the U channel along a line, an arc and a line, its blank 543.533 x 70.566
with the path arc from 100 to 443.533 and both section bends;
`a_contour_roll_unfolds_whole_and_refolds_as_it_was`: along that path and
about an axis, the flat body's size, the rolled body back after the
Refold, undo, redo, a reopened design, Bends refused).

### The Flat Pattern by the picked face

On the sheet of a [sheet_lofted_flange](#sheet_lofted_flange) or a
[sheet_contour_roll](#sheet_contour_roll) of its own, the Flat Pattern's
blank is laid in the plane of the face picked as its Fixed Face, not in
the frame of the body's chart. [set_flat_pattern](#set_flat_pattern) keeps
the pick in `face` (a face name, saved in the design file with the item);
the Flat Pattern command's *Fixed Face* fills it from the pick of a front
or back face of either body.

```json
{"command":"set_flat_pattern","body":"F5.b0","stationary":{"feature":"F5","slot":0},
 "face":"F5:lofted_front(2)"}
```

- **The point.** The face's centroid, moved onto the face (the nearest
  point of it), is the picked point.
- **A lofted flange.** The facet of the lofted flange holding that point
  (its triangle of the rulings, within twice the thickness of it) stays
  where it is: the blank lies in that facet's plane, its x and y axes the
  facet's, its normal toward the side the face was picked on. A press
  brake lofted flange picked on its second facet gives a blank in the
  second facet's plane.
- **A contour roll.** The blank lies in the plane touching the roll at the
  picked point: its x axis along the roll's profile there, its y axis
  along the roll's width, its normal the roll's at that point. A roll
  picked on a flat region keeps that region in place.
- **Without `face`** (older designs, or a `stationary` given alone) the
  blank keeps the chart's own frame as before. A face the body no longer
  has is left out the same way.

The blank's shape and area do not depend on the face: only its place and
frame. Drawings' Flat Pattern views follow the blank's frame
([Seen From and the drawing's frame](#seen-from-and-the-drawings-frame)).

Code: `core/model/src/sheet/flat.rs` (`FlatPatternDef::face`,
`picked_point`), `core/model/src/sheet/folded/lofted.rs` (`facet_frame`,
`with_flanges`), `core/model/src/sheet/folded/curved.rs` (`developed`),
`core/model/src/document/flat_patterns.rs` (`set_flat_pattern`). Tests:
`cli.sheet_lofted_flange_across_bends` (a press brake lofted flange's Flat
Pattern by its second facet: the blank's normal and area worked out apart
from the model), `cli.sheet_contour_roll_across_bends` (a U section rolled
about an axis, picked on a flat region).

### Across Bends on flanges and rolls

A developed [sheet_cut](#sheet_cut) on a lofted flange's sheet or on a
contour roll's sheet (a roll of its own about an axis) takes
`open_bends`: the folds of the lofted flange or the arcs of the roll's
profile the cut crosses, numbered as the Flat Pattern numbers its bends
(`{feature, slot}`: the lofted flange's k-th fold line, the roll's k-th
arc). A pick of a fold's or an arc's face gives the bend
([sheet_reference](#sheet_reference) answers `fold`).

```json
{"type":"sheet_cut","body":"F5.b0","stationary":{"feature":"F5","slot":0},
 "open_bends":[{"feature":"F5","slot":0}],
 "profiles":[{"sketch":"F7","region":"r{c1}"}]}
```

- **The profile.** The sketch lies on a flat facet of the lofted flange
  (its front or back plane), or on a flat or curved region of the roll as
  for a cut within one region. Its profile is laid into the body's chart
  (by the facet's map, or the region's) and carried on across the listed
  folds or arcs in the developed blank: lengths along the sheet are the
  profile's.
- **The cut.** Each segment of the profile is followed on the sheet by
  its points on the front and the back (and a little past each), joined
  into the cut's walls; the walls stand square to the sheet in every
  region they cross, a fold or an arc included. The body is the part the
  cut leaves on the stationary side; the sheet is re-derived from it as
  for any cut, the walls met on the front laid into the blank, so the
  Flat Pattern shows the profile as drawn.
- **Refusals.** A cut that runs across a fold or an arc not listed: `the
  cut runs across a fold of the lofted flange that Across Bends does not
  list: add that bend, or keep the cut within the facet its sketch lies
  on` (for a roll, `… an arc of the contour roll's profile …`). A listed
  bend that is none, or one of another feature: `a bend listed in Across
  Bends is not a fold of the lofted flange: …` / `… is not an arc of the
  contour roll's profile: …`.
  A roll along a path (`a sheet cut on a contour roll along a path does not
  cross the arcs of its profile: …`) and a roll joined to a sheet (`… does
  not cross the arcs of its profile or the bend to the sheet: …`) refuse
  `open_bends`. A cut that adds material, parts the sheet or takes it all
  is refused in words as within one region.

Code: `core/model/src/sheet/folded/lofted_cut.rs` (`sheet_cut`,
`rolled_cut`, `cut_across`, `ChartMap`, `listed_bends`, `folds_crossed`,
`arcs_crossed`), `core/model/src/sheet/pick.rs` (`fold_of`). Tests:
`cli.sheet_lofted_flange_across_bends` (a press brake lofted flange with
bends: a circle across its fold, the Flat Pattern's area less the circle's
worked out apart from the model; a slot that is no fold refused) and
`cli.sheet_contour_roll_across_bends` (a U section rolled about an axis: a
circle across an arc of the profile; an arc not listed and a slot that is
no arc refused).

### Corner Round on lofted flanges and rolls

[sheet_corner_round](dress-ups.md#sheet_corner_round) and
[sheet_corner_chamfer](#sheet_corner_chamfer) take the free corners of a
lofted flange's blank and of a contour roll's blank (a roll of its own or
one joined to a sheet): the corners are picked on the body as on any
sheet, their sides the outline curves of the body's chart.

- The corner's edge through the thickness (from the corner's point on the
  front to its point on the back, within 0.01 mm) is rounded or bevelled
  on the body by the round's radius or the chamfer's distances (or
  distance and angle, from the incoming side), so the trimmed corner
  stands square through the thickness.
- The sheet is then re-derived from the body as for a cut: the blank
  loses the rounded or bevelled corner by the chart's map, and the Flat
  Pattern shows it.
- A corner with no straight edge through the thickness is refused: `the
  corner has no straight edge through the sheet's thickness: a corner of
  a lofted flange or a contour roll is rounded or bevelled where its sides
  meet square to the sheet`. A size the corner's sides cannot hold is
  refused in words as on other sheets.

Code: `core/model/src/sheet/folded/corners.rs`
(`developed_body_corners`), `core/model/src/sheet/folded/lofted_cut.rs`
(`ChartCorner`, `trimmed_corners`). Tests: `cli.sheet_developed_corners`
(a press brake lofted flange's free corners and a flat ring rolled about
an axis: each Corner Round and Corner Chamfer's volume and Flat Pattern
area worked out apart from the model).

### A contour roll joined to a sheet: its cuts

A contour roll joined to a sheet's edge (`body` on
[sheet_contour_roll](#sheet_contour_roll)) keeps one sheet with the roll's
rolled chart and the sheet's flat panels. Sheet Cut, Corner Round, Corner
Chamfer and the holes and cuts of ordinary features through the thickness
(Hole, a cutting Extrude) take both together:

- A developed `sheet_cut`'s `stationary` is the roll's panel or a flat
  panel of the sheet; each profile's sketch lies on a flat or curved region
  of the roll, or on the front or back plane of a flat face of the sheet.
  The profiles of one cut may lie on both.
- The body is the cut's result. The sheet is re-derived from it with every
  chart at once: the walls met on the roll's front are laid into the
  roll's blank by its map, those on a flat face into that panel; the bend
  between them is kept. The walls must stand square to the sheet on each
  (`… a contour roll joined to a sheet …` / `… a flat face of the sheet the
  contour roll joins …` in the refusals of slanted cuts, of cuts that add
  material, part the sheet or take it all).
- `open_bends` is refused (`a sheet cut on a contour roll joined to a sheet
  does not cross the arcs of its profile or the bend to the sheet: draw
  each cut within one region of the roll, or on a flat face of the
  sheet`).
- Other sheet metal features refuse the joined sheet in words, naming what
  it takes (`a contour roll joined to a sheet's edge takes Sheet Cut,
  Corner Round and Corner Chamfer, and holes and cuts through its
  thickness made by other features, on the roll and on the sheet's flat
  faces; other sheet metal features do not take it yet: edit the contour
  roll itself`).

Code: `core/model/src/sheet/folded/lofted_cut.rs` (`Developed::Plane`,
`Developed::all`, `rederived`, `rolled_cut`, `panel_side`),
`core/model/src/sheet/folded/mod.rs` (`read_rolled`,
`JOINED_ROLL_REFUSAL`), `core/model/src/sheet/rederive.rs` (`adapted`).
Tests: `cli.sheet_contour_roll_joined_cut` (a plate with a roll joined by
a bend: one Sheet Cut with a hole on the plate and one on the roll, then a
cutting Extrude on the plate; the volumes and the Flat Pattern areas and
loops worked out apart from the model).

### sheet_bump_bend

Bump Bending makes a smooth turn on a press brake as a series of small
bends (hits), every bend line straight and parallel across the whole width
of one continuous sheet. The
designer gives the turn wanted; MitCad works out the number of hits, each
hit's angle, the bend lines' places and spacing, the flats between them
and the developed lengths. The target is one of two sources, kept as a
live reference (an edit of it rebuilds the hits):

- **An existing bend** (`body`, `bend`): the bend is replaced in its
  sheet. Its strip and seams go; the two walls beside it stay on their
  lines and run on to the first and the last hit; the hits and the flats
  between them are the feature's bends `0..n` and panels `1..n`. The bend
  must lie between two flat walls, be closed (not unfolded at that point),
  uninterrupted by holes across its lines, not a kerf bend and turn less
  than 180 degrees.
- **A sketched profile** (`rules`, `sketch`, `curves`, `width`, `side`,
  `reverse`, as a standalone [sheet_contour](#sheet_contour)'s): lines
  joined end to end, and between two of them a curve tangent to both: an
  arc, or another open curve that turns one way (an elliptical arc, a
  spline). The result is a new sheet body (`b0`) whose every such curve is
  a series of hits; a corner where two lines meet stays a single bend of
  the rules' radius.

```json
{"type":"sheet_bump_bend","body":"F3.b0","bend":{"feature":"F4","slot":0},
 "tooling_radius":2,"count":9}
{"type":"sheet_bump_bend","rules":"F1","sketch":"F6","curves":["c3","c6","c8"],
 "width":800,"tooling_radius":2,"max_angle":"10 deg"}
```

| Field | Meaning |
|---|---|
| `body`, `bend` | An existing bend's sheet body and the bend (`{feature, slot}`). |
| `rules`, `sketch`, `curves`, `width`, `side`, `reverse` | A profile's rules, sketch, curves (in the order the chain runs: the first runs away from the second), the sheet's extent along the sketch normal, the material's side (`right`, default; `left`; `center`) and the width against the normal. |
| `tooling_radius` | **Tooling Radius**: every hit's inside radius; none: the rules' bend radius. |
| `min_radius` | **Minimum Inside Radius**: the smallest the tooling makes; a Tooling Radius below it is refused. |
| `count` | Manual: the **Number of Bends** of each turn, a whole number from 1 to 1000; none: Automatic. |
| `max_angle` | Automatic: the **Maximum Angle per Bend**, above 0 and below 180 degrees. |
| `deviation` | **Maximum Deviation** of the formed inside profile from the target's, mm; none: 0.5. |
| `compare` | Keeps the target's and the formed inside sections as two polylines (the [feature_inputs](core.md#feature-inputs) query's `edges`), shown while the feature is selected or hovered on the timeline. Off by default. |

The target's inside radius `R`, total angle `A` and thickness come from
the source and the rules: the bend's radius and angle, or the profile's
curve, whose inside is the curve itself where the material lies away from
its centre, the curve less the thickness where the material lies on the
centre's side, less half the thickness for `center`. The flats are fitted
tangent to the target's inside, the two end walls kept on their lines,
and each corner where two flats meet is rounded at the Tooling Radius `r`.
A turn of `n` hits turns `A / n` at each, the sign kept. For a circular
target the flats are tangent at equal steps:

- the formed inside lies farthest from the target at the middle of each
  rounded corner, `(R - r) (sec(A / 2n) - 1)`;
- every flat between two hits is `2 (R - r) tan(A / 2n)` long on the
  inside, and each wall runs on `(R - r) tan(A / 2n)` past where the
  target's turn began;
- each hit's allowance follows from its angle, radius and the thickness by
  the rules' allowance method (with a K-factor `(A / n)(r + K t)`), so the
  developed pitch of the bend lines is a flat plus an allowance.

Along another curve the flats are tangent where the curve's tangent has
turned by those equal steps; the deviation is then measured between the
formed inside polyline and the curve's inside, both ways, and a turn takes
at most 200 hits.

**Automatic** (no `count`) takes the fewest hits that the Maximum Angle
per Bend allows whose deviation stays within the Maximum Deviation (up to
1000 hits). **Manual** takes the count and builds it even where it leaves
more than the deviation: a warning then says how far. Either way the
feature's information says what was made: `8 bends of 11.25° each, 19.3043
mm flats between them; the formed inside profile lies within 0.474 mm of
the desired one`. The reported case: a 90 degree turn of 100 mm inside
radius with a 2 mm tool leaves 0.620 mm with seven hits and 0.474 mm with
eight, so Automatic makes eight hits of 11.25°, nine with a 10° cap; nine
hits (Manual) at K 0.44 and 2 mm thickness have flats of 2 x 98 x tan 5° =
17.1478 mm, allowances of (π/18)(2 + 0.88) = 0.5027 mm and a developed
pitch of 17.6504 mm.

Each hit is an ordinary bend of the sheet: [Flat Pattern](#flat-pattern),
[Bend Order](#bend-order), the [bend table](#bend-table-export), a
drawing's bend notes and the [DXF export](#dxf-export) list every hit,
and the target's own bend is gone from the sheet.

Refused in words, the source left as it was: a Tooling Radius below the
Minimum Inside Radius or not smaller than the target's inside radius (the
flats would be shorter than the setbacks), flats or walls not longer than
their bends' setbacks (a curve tighter in places than the Tooling Radius),
no count of hits within the Maximum Deviation, a turn of 180 degrees or
more, a curve that is not tangent to its lines, turns back, or ends the
profile, two curves in a row, curves not joined as one chain, a closed
curve, a profile without a curve, and values out of range (checked when
the command is given).

Code: `core/model/src/features/sheet_bump.rs` (the definition),
`core/model/src/sheet/folded/bump.rs` (`plan_circular`, `facet`,
`chain_of`, `on_bend`, `on_profile`); a profile's sheet is built by
`contour::chain_sheet` with each hit's inside radius. Tests: the unit
tests `bump_tests.rs` (the count, angle and deviation of the reported
turn, the flats' places turning either way and on the outside, an
elliptical turn, the refusals) and `cli.sheet_bump_bend` (OCCT: the
reported sheet, its Flat
Pattern's blank and pitch, the bend table, a drawing's bend notes, the
DXF, edits, undo, suppression, comparison lines, refusals, profiles
turning either way and along an ellipse, saved and opened again).

## Insert Sheet Parts

Insert Sheet Parts (the Sheet Parts tab's **Insert Sheet Parts…**) makes
sheet parts, each in a component of its own, from a 2D drawing (DXF, DWG or
SVG) of flat parts: a cut sheet of a laser, a router's or a boat builder's
panels. It is two commands, so that the closed profiles can be chosen by
hand in between, as Extrude's profiles are picked in a sketch:

| Command | Fields | Result |
| --- | --- | --- |
| `sheet.insert_source` | `path` (a `.dxf`, `.dwg` or `.svg` file), `plane`, `occurrence`, `context` (as `sketch.create`'s), `unit` (of a DXF or DWG drawing that names none: `mm` by default, `cm`, `m`, `in`, `ft`), `scale` (an SVG drawing's, 1 by default), `at` (where the drawing's origin goes in the sketch, [0, 0] by default), `layers` (the layers read; all when left out), `bend_layers` (layers of bend lines: read as construction lines), `gap_tolerance` (mm, 0 to 10, 0.01 by default), `name` (the sketch's; `<file> Sheet` by default) | `sketch`, `name`, `format`, `unitless`, `curves`, `record`, `layers`, `regions`, `automatic`, `bend_lines`, `texts`, `open_ends`, `duplicates_removed`, `gaps_closed`, `warnings`; undo step `Insert Sheet Parts from <file>` |
| `sheet.parts_from_sketch` | `sketch` (the source sketch), `profiles`, `layers`, `thickness`, `material`, `process`, `bend_radius`, `bend_lines`, `texts`, `keep_layout` (false), `layout_margin` (mm, 10), `same_shapes` (true), `with_source_step` (false) | `components`, `parts`, `parameters`, `layout`, `source`, `warnings`; undo step `Insert Sheet Parts` (with `with_source_step` the source step's) |

| Query | Fields | Result |
| --- | --- | --- |
| `sheet_source_info` | `path`, `unit`, `scale` | `format`, `unitless`, `layers` (`{name, entities, texts}`), `curves`, `texts`, `bounds`, `warnings`: what the panel shows of a drawing before its source sketch is made |

```json
{"query": "sheet_source_info", "path": "/drawings/hull-panels.dxf"}
```

### Insert Sheet Parts: the source sketch

```json
{"cmd": "sheet.insert_source", "plane": "xy", "path": "/drawings/hull-panels.dxf",
 "layers": ["PLY10", "PLY15"], "bend_layers": [], "gap_tolerance": 0.05}
```

- The drawing is read in millimetres: a DXF as Insert DXF reads it (blocks
  expanded), a DWG's whole model space as a drawing's clip goes into a
  sketch (`drafting_to_sketch`; hatches and dimensions stay out), an SVG's
  paths as lines, splines, arcs and ellipses on one layer `0` (an SVG has
  no layers) at its `scale`. Dimensions, points and the DXF's own
  unsupported entities are not read.
- Texts are set aside, not inserted: a text's glyphs in a sketch are
  profiles, and a glyph inside a part would be a hole. The answer's `texts`
  (`{text, at, layer}`) name the parts they lie in.
- Curves drawn twice (a line either way round, a circle, an arc, to a
  nanometre) are kept once (`duplicates_removed`). Two loose ends of
  profile curves, each the other's nearest and within `gap_tolerance`, are
  joined (`gaps_closed`): a line's end moves onto the other curve's end,
  else a short line closes the gap. The sketch's own joining of ends
  closer than a ten-thousandth of a millimetre stays.
- One new sketch holds every chosen layer's curves; a bend layer's are
  construction lines, so that they divide no profile.
- `record` says which entity of the drawing (`entity`, its index among the
  curves read), on which `layer`, became which `curve` (`c<n>`); `layers`
  lists each chosen layer's `curves`, its `regions` and whether it holds
  `bend_lines`; `bend_lines` are the bend layers' lines.
- `regions`: each profile of the sketch as `{region, layer, depth,
  automatic, label, loops, area, bounds}`: `layer` the layer of most of its
  outline's curves, `depth` how many outlines lie around it, `label` the
  text inside its outline and outside its holes. The automatic recognition
  takes each profile of even depth: an outermost outline with its holes,
  and a part drawn inside another's hole, but not a hole's own disc.
  `automatic` lists those keys. It is not foolproof: the application lets
  the user add or remove any profile by a click.
- `open_ends`: each end of a profile curve that no other curve meets,
  `{curve, layer, at, gap, reason}`: `gap` the distance to the nearest
  other loose end (null when there is none), `reason` in words for the
  pointer's tooltip ("This outline does not close: its end is 0.05 mm from
  the nearest loose end. A Gap Tolerance of at least that closes it.").
  Such an outline makes no profile.
- One undo step; the panel's Cancel takes it back. When the drawing cannot
  be inserted into the new sketch, or a cancel stops it, the sketch goes
  too: the design, Undo and Redo are as before the command. A file IO command:
  refused to external clients, as `sketch.import_dxf`.

### Insert Sheet Parts: the parts

```json
{"cmd": "sheet.parts_from_sketch", "sketch": "F1",
 "profiles": [{"region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}", "layer": "PLY10"}],
 "layers": [{"name": "PLY10", "thickness": "10 mm", "material": "plywood_birch"}],
 "texts": [{"text": "Side", "at": [90, 60], "layer": "PLY10"}], "keep_layout": true}
```

| Field | Meaning |
| --- | --- |
| `profiles` | the chosen profiles of the source sketch, as a Face takes them (`{"sketch", "region"}`, `sketch` may be left out), each with its `layer` and optionally its own `name`, `thickness` and `material` |
| `layers` | `{name, thickness, material, process, bend_radius}` per layer: `process` `metal`, `board` or `laser_sheet` (left out, the material decides: wood and plastics are Laser Sheet), `bend_radius` the inside radius (the thickness when left out) |
| `thickness`, `material`, `process`, `bend_radius` | for the parts whose layer gives none |
| `bend_lines` | `{curve, stationary_side, angle}`: a straight line of the source sketch inside a part (a bend layer's, or any line picked), the side of the directed line that stays (`left` by default) and the signed angle (90 degrees by default) |
| `texts` | the source's `texts`: a part is named by the text inside it |
| `keep_layout` | a cut sheet and nests with the parts where the drawing has them (below) |
| `same_shapes` | parts of one shape as occurrences of one component (below) |
| `with_source_step` | when the last undo step is the source sketch's, this command joins it: one undo takes back the sketch and the parts |

For each chosen profile (its outline with its holes):

- A component named by the text inside its outline (the first line; one
  on the part's own layer first), else by its layer and a number (`PLY10
  1`, `Sheet Part 1` without a layer), made free as components are
  (`Side (2)`). It is placed where the drawing has the part on the source
  sketch's plane: its origin at the lower left corner of the part's box,
  its axes the sketch's.
- In it a sketch `<name> Outline` of the part's loops on its XY plane, each
  profile segment as it is (a piece of a longer curve as that piece),
  Sheet Rules (thickness the layer's shared parameter, K-factor 0.44,
  round reliefs as wide and deep as the sheet is thick, the layer's
  `process`), the material on the component, and a Face of the loops. The
  layer's thickness is a user parameter `Thickness_<layer>` (group Sheet
  Parts; `Sheet_Thickness` for parts without a layer) that every part of
  the layer shares: changing it changes them all. A part's own thickness
  goes into its rules as it is.
- Its bend lines (those whose middle lies inside its outline and outside
  its holes) as construction lines of its sketch, so that they divide no
  region, and a Fold (`sheet_fold`) along each in the order given, at the
  line (`bend_line`), fixed on the side given of the panel `{"feature":
  <Face>, "slot": 0}`: give each line the side that keeps the wall that
  stays. The blank is kept: the folded part's size follows the rules'
  allowance, not the drawing. A part whose process does not fold is
  refused ("A sheet part of the Laser Sheet process does not fold: draw a
  Kerf Bend there, or make its layer Metal or Board."), as is a bend line
  inside none of the chosen profiles.

The source sketch is hidden: it keeps the drawing's layout. The parts are
one undo step; a feature that fails refuses the command, naming the part,
and nothing of it is kept, nor of one that is cancelled: the design, Undo
and Redo are as before it. Refused in words: no profile, a profile chosen
twice or no longer in the sketch, a part without a thickness ("Give a
thickness for every layer of the chosen profiles, or one for all of them."),
a bend line that is no straight line.

### Insert Sheet Parts: parts of one shape

With `same_shapes` (the default) parts of the same layer and settings,
without bend lines, whose outlines and holes are the same shape within
0.01 mm, turned, moved or mirrored, are one component with an occurrence at
each place, so that the Bill of Materials counts them. A mirrored part is
the component turned over: its occurrence turns it about an axis in the
sheet's plane and lifts it by the thickness, so it lies in the same slab.
`same_shapes: false` gives each part a component of its own. A component's
`occurrences` (`{occurrence, mirrored}`) say where its copies are.

### Insert Sheet Parts: Keep Layout

With `keep_layout` the parts are also laid out as the drawing has them, for
the laser and the router; the components stay free to move and join for
assembly:

- A cut sheet in the source sketch's component, as large as the parts' box
  with `layout_margin` round it, each part placed (`add_cut_sheet_parts`'
  `at`) with the middle of its box where the drawing has it: a flat part
  seen along its top face (`sheet_back(0)`, a mirrored copy's
  `sheet_front(0)`), turned back to the drawing's way round when the
  sketch's plane is not seen with the design's X across it; a folded part
  as its blank (`flat`), its Flat Pattern seen from the back, which is the
  blank as drawn.
- A CAM nest per thickness of the flat parts (`nest_parts` with `places`,
  [Nest Parts](manufacturing.md#nest-parts)): one sheet of the same size,
  each copy where the drawing has it, its setup machining them there.
  Folded parts are left out of the nests, with a warning. The source
  sketch may be in any component: each part goes to the nest by its
  occurrence path from the root (`O1/O4`). Of a component placed several
  times the nest takes its first placement, the one its cut sheet is seen
  in, so each profile is cut once.

`layout` answers `{cut_sheet, width, height, margin, parts: [{part,
component, occurrence, place}], nests: [{nest, thickness, copies}]}`.

Code: `core/model-api/src/sheet_parts.rs`, `sheet_parts/source.rs`,
`sheet_parts/parts.rs`, `sheet_parts/shapes.rs` (gaps, duplicates, open
ends, the same shapes), `core/sketch/src/dxf.rs` (`DxfInsert::entity_curves`,
the record). Tests: `core/model-tests/api/src/sheet_parts_5795_tests.rs`
(a DXF of three panels, one with two holes, one on another layer; the same
sheet as DWG and SVG; profiles added and removed by hand, a hole's disc
clicked in; an open outline reported and a gap closed by the tolerance; a
line drawn twice; parts of one shape as occurrences, also mirrored; bend
lines refused on Laser Sheet and outside the parts; one undo; Cancel),
the unit tests of `sheet_parts/shapes_tests.rs`, and `cli.sheet_parts`
(`tools/cli/sheet-parts-test.py`: the components' bodies of 10 and 15 mm at
the drawing's places, the cut sheet's and the nests' places within 0.01 mm,
also with the source sketch in Component1 of a new design and in a turned
component placed twice, the holes Drill finds, a steel blank folded along
two bend lines whose Flat Pattern is the blank).

### Unfold of a Contour Roll's chosen arcs

Unfold opens chosen arcs of a Contour Roll of its own and keeps the others
rolled; Refold rolls them back.

- **The roll's arcs.** A roll's arcs are its bends in the Flat Pattern, by
  the same ids `{"feature": <roll>, "slot": k}`: the arcs of its section
  (its bent corners and drawn arcs) in order across the blank, then the
  arcs of its path in order along it; a roll about an axis has its turn
  about the axis as its last arc.
- **Picking an arc.** The `sheet_reference` query on a front or back face
  of the roll (`<roll>:side(c<k>)`) answers the roll's panel as `domain`
  and, where the pick lies on an arc, that arc as `bend`: a face of an arc
  of the section is that arc wherever it is picked; on a face of a line of
  the section, about an axis the turn, along a path the path's arc the
  point `at` lies on (no `bend` on a straight run, or without `at`). The
  bend's own face name (`<roll>:sheet_bend_front(<slot>)`) answers the
  same, with where the arc lies on the body, so that an edit loads it as a
  face the body has. An arc of the section is also answered as `fold` (a
  Sheet Cut's Across Bends) with its `face`. A path's arc and the turn
  about an axis have no `fold`, and the turn is no bend of the Flat
  Pattern; they are answered with `face`, the front face of a line of the
  section (the one that rises most along the axis or the path plane's
  normal), and `at`, a point of it on the arc where the blank has material:
  a pick of that face at that point is the same arc.
- **A section of arcs alone** (a half circle, say) has no line, and each of
  its front and back faces lies on an arc of the section and on the arc the
  roll runs along. Such a pick is the section's arc, as `bend`; where the
  roll runs along an arc there too, `other_bend` names that one (about an
  axis the turn; along a path the arc `at` lies on). The arc the roll runs
  along is picked on the walls along the roll at the section's two ends, the
  thickness of the sheet: `<roll>:side(c<n+1>)` at its end and
  `<roll>:side(c<2n+2>)` at its start, for a section of `n` arcs. They
  answer `wall` (`"start"` or `"end"`) and that arc as `bend` (none on a
  straight run of the path, or without `at` along a path), and no `domain`:
  they are no surface of the panel. The bend's own face name answers such a
  wall as `face`, with `at` a point on it in the middle of the thickness
  where the blank reaches that end of the section. The walls of a section
  with a line are no picks.
- **A place on the blank.** A pick on a front or back face with `at` also
  answers `blank_at`, the point `[x, y]` of the roll's blank under it (mm
  along the blank from the roll's start and across it from the profile's
  start, to 1e-6 mm). `{"query":"sheet_reference","body":"F4.b0",
  "blank_at":[493.5,8]}` answers the other way: the roll's panel as
  `domain`, the front `face` the point lies on and the point there as `at`
  (a point past the blank is taken at its edge).
- **Unfold** (`sheet_unfold`, `stationary` the roll's panel, `bends` arcs
  of the roll) lays each chosen arc straight: a section arc becomes a line
  of its developed width along the direction it starts in, a path arc a
  straight run of its developed length, the turn about an axis a straight
  run along the direction the roll turned towards. Without `stationary_at`
  the roll's start stays where it is; what lies past an opened arc moves
  rigidly with it. With it, the region of the roll that holds that point of
  the blank stays instead (a piece of the section along a run of the path;
  about an axis, along the whole turn) and the rest moves, the roll's start
  too. A region the arcs change (an arc opened itself, or a part of the
  section whose radius changes) stays along the line it starts from. The body
  is the section with those arcs straight, revolved about the axis or swept
  along the path as the roll's own body is (its faces keep their names),
  and the roll's chart records the arcs (`opened`: their slots) and maps
  its blank onto the roll as it lies; the sheet records them as opened by
  the Unfold. The blank, its material and the Flat Pattern stay as they
  were. An arc open already and a bend that is no arc of the roll are
  refused in words.
- **Refold** of that Unfold (`bends`: some of its arcs, or none for all it
  still holds open) rolls them back the same way, the region the Unfold
  held fixed in place; with no arc left open, the body is the roll's own
  again, where it was. (Unfolds that hold different regions give the roll
  back where it was when they are refolded in the opposite order.)
- **Cuts** on the roll (Sheet Cut, and the holes and cuts of ordinary
  features through its thickness) are carried onto the body built again,
  cell by cell of the blank (a piece of the section along a run of the
  path; about an axis, along the whole turn). A cell that keeps its shape
  moves rigidly, and the material the cuts took from it moves with it,
  exactly as the cut made it, whatever the cell's surface. A cell an
  Unfold lays flat (its arc opened, a line of the section along a straight
  run) loses what its blank lost there, through the thickness at right
  angles to it. A cell a Refold rolls back gets its cuts from the roll as
  it was before the Unfold, as long as they are still the ones it had
  then; cuts made while the roll's arcs lay open elsewhere roll back with
  their cells. On any other cell the cuts are built from the blank's
  cut-outs on the cell as it lies (a cylinder, a cone, a torus or a flat
  ring), through the thickness at right angles to the sheet: a cut made or
  changed on an arc while it lay open and rolled back with it, and a cut
  on a cell an Unfold or a Refold bends another way (a bend of the section
  along an arc of the path, one of the two opened; a part of the section
  that an opened bend moves nearer to or farther from the centre of the arc
  it runs along, an arc of the path or the roll's axis, so that its radius
  changes). A cut that would part the sheet in pieces is refused in words.
- **The whole roll.** An Unfold with no bends still lays the roll flat
  whole, with any arcs open as they lie, and its Refold gives that back;
  while the roll lies flat, arcs are neither opened nor rolled back (`the
  contour roll lies flat: its arcs are opened or rolled back while it is
  rolled; refold the Unfold that laid it flat first`).

```json
[{"type":"sheet_unfold","body":"F4.b0","stationary":{"feature":"F4","slot":0},
  "stationary_at":[493.5,8],"bends":[{"feature":"F4","slot":0},{"feature":"F4","slot":2}]},
 {"type":"sheet_refold","body":"F4.b0","unfold":"F5","bends":[{"feature":"F4","slot":2}]}]
```

Code: `core/model-base/src/sheet_rolled.rs` (`arcs`, `laid`),
`core/model/src/sheet/folded/roll_open.rs`, `roll.rs` (`rolled_body`),
`core/model/src/sheet/pick.rs` (`rolled_arc`). Tests: `roll_tests.rs`
(`chosen_arcs_of_a_path_roll_open_and_roll_back`: the U channel along a
line, an arc and a line with its path arc opened, a straight run 100 +
343.533 + 100 long, with a section bend opened, with both, each rolled
back; `chosen_arcs_of_an_axis_roll_open_and_roll_back`: the same about an
axis; `picks_on_a_rolls_faces_name_its_arcs`), `sheet_rolled.rs`
(`opened_arcs_lie_straight`), the UI test
`tools/ui-sheet-contour-roll-arcs-test.sh`. The cuts carried:
`core/model/src/sheet/folded/roll_cuts.rs` (`plan`, `carried`), `roll.rs`
(`cell_body`); tests in `roll_tests.rs`
(`holes_in_a_path_rolls_flanges_ride_with_its_arcs_opened_and_rolled_back`,
`holes_on_arcs_lie_flat_or_roll_back_as_they_were`,
`a_cut_rolls_body_is_built_again_with_its_cuts`) and the CLI test
`cli.sheet_contour_roll_arcs_cut` (holes through a flange of the U channel
with its path arc and a section bend each opened and refolded, one of them
cut while the path arc lay open, by volume). The fixed region:
`roll_open.rs` (`held`), `sheet_rolled.rs`
(`region_start`), `pick.rs` (`arc_on_body`, `blank_point`, `blank_place`);
tests in `roll_tests.rs`
(`the_fixed_run_of_a_path_roll_stays_when_the_arc_before_it_opens`), the CLI test
`cli.sheet_contour_roll_arcs_fixed` (the bodies' boxes) and the UI test
`tools/ui-sheet-contour-roll-arcs-edit-test.sh`. The cuts built on bent
cells: `core/model/src/sheet/folded/roll_bent.rs`; tests in `roll_tests.rs`
(`holes_on_cells_bent_another_way_are_walled_from_the_blank`,
`a_holes_walls_reach_past_the_cells_side`) and the CLI tests
`cli.sheet_contour_roll_arcs_bent` and `cli.sheet_contour_roll_arcs_cone`.
A section of arcs alone: `pick.rs` (`rolled_wall`, `other_arc`,
`wall_place`); tests in `roll_tests.rs`
(`the_walls_of_a_half_circle_section_pick_the_paths_arc`) and `pick_tests.rs`
(`a_turn_lies_on_a_wall_the_blank_still_has`), and the UI test
`tools/ui-sheet-contour-roll-half-circle-test.sh`.

#### Bump Bending: the replaced bend's reliefs

The reliefs of an existing bend follow its hits. At each end
of the bend's seam on a wall where the wall's material goes on beside the
end (a bend that ends inside the sheet, such as a flange on part of an
edge), the hits take the relief of the replaced bend's feature: its own
(a Flange's, a Bend's, a Fold's or a Contour Flange's `relief`), else the
rules' `bend_relief`.

- The material the old relief took beside the end is given back, and the
  relief is cut again from the outermost hit's seam: its depth behind the
  hit's line, its width beside the end, out past the material, as a
  Flange cuts it. The old bend's reliefs are not left in the walls. When
  the material given back does not join the wall, the feature fails: `the
  bend relief beside an end of the replaced bend could not be filled in
  again: try a Round bend relief for the replaced bend` (that material
  overlaps the wall beside a Round relief's tip; it only touches the edges
  of a square one).
- Where the wall's material beside the end stops before that line, the
  old relief is filled in and none is cut, as nothing lies beside the
  hits' ends. A flange on part of an edge at `edge` is such a bend: the
  panel's edge is the old bend's line, and the first hit lies `(R - r)
  tan(A / 2n)` past it. Set into the sheet (`outside`, `inside`), the
  panel goes on beside the hits: the relief slots start the relief's
  depth behind the first hit.
- Where an outermost hit meets another bend at a corner of its wall, the
  rules' corner relief is cut there as at a Flange's corner (when the
  rules relieve flange corners). The first hit usually lies farther from
  the other bend than the corner relief reaches: the corner's notch then
  stays where it was, beside the other bend's end.
- Each wall runs on to the first hit over the stretch of its edge where
  the bend met it, not over the whole edge. A corner relief cut with the
  bends developed can shorten the bend across its whole width up to its
  wall and leave the wall's edge whole; the hits then span the bend as
  it was, and the wall's edge beyond them stays where it was.

A hit's relief is the one a later Join cuts again beside its ends
(`bend_relief_tools`). With the reported values (a 100 mm bend on 700 mm
of an 800 mm sheet's edge, the rules' relief 2 wide and 3 deep, nine hits
of a 2 mm tool): at `edge` the blank is the panel's whole 800 x 800 and
the flange's 700 x (158.8539 + 192); set 100 mm in, each relief slot
reaches 103 - 8.5739 mm into the panel instead of 103.

Code: `core/model/src/sheet/folded/bump.rs` (`end_relief`,
`reliefs_follow`), `relief.rs` (`bend_relief_of`, `corners_with`). Tests:
`bump_tests.rs` (the ends at `edge`, set into the sheet and over a whole
edge, a first hit closer than the relief's depth),
`cli.sheet_bump_bend_reliefs` (the flat pattern's area and the DXF at
`edge` and set in, Automatic, the flange's own relief, suppression) and
`cli.sheet_bump_bend_corner` (a bend meeting another flange's at a
relieved corner).

### Sheet Cut: Projected

With `"mode": "projected"` the profiles of one sketch, on any
plane, are projected along the sketch's normal onto the folded sheet and cut
there square to the material, across every flat face and bend they meet. The
cut names no faces and no bends: they are found from where the projection
meets the sheet. It is an ordinary edit of the sheet's domains, never an
overlay, so Unfold, Refold and the Flat Pattern follow it, where a
[straight cut](#sheet-cut-straight) through a bend or an inclined face keeps
walls that slant.

```json
{"type":"sheet_cut","body":"F3.b0","mode":"projected","surface":"front",
 "extent":{"type":"through_all"},"flip":true,
 "profiles":[{"sketch":"F4","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}
```

| Field | Meaning |
|---|---|
| `surface` | `front` (default), `middle` or `back`: the surface of the sheet the projection meets, by the sheet's own sides (the rules' `reference_side`); `middle` lies at half the thickness, not at the K-factor's surface |
| `extent` | needed, as a straight cut's: `distance`, `through_all` or `symmetric` along the sketch's normal |
| `flip` | project against the sketch's normal |
| `profiles` | closed regions of one sketch |

- What is cut is every part of the chosen surface that lies inside the
  projected profile within the extent, through the whole thickness, so its
  place on an inclined face depends on `surface`.
- A projection that meets the sheet in separate places (a channel's two
  flanges) cuts each one within the extent.
- A place in a bend at the bend angle `phi` lies at `u = phi (r + K t)` in
  the Flat Pattern whichever surface it was found on, with the rules'
  K-factor or the effective one of a bend table, an allowance or an
  equation. An edit of the K-factor moves the flat cutout; the folded cut
  stays.
- The cut's walls are named by the sketch curves they are projected from, as
  a developed cut's.

Refused, in words: no extent (`a projected sheet cut needs an extent`); a
`stationary`, `second_stationary` or `open_bends`; profiles of several
sketches (`a projected sheet cut's profiles lie in one sketch`); a distance
not above zero; `surface` in another mode; a profile whose projection meets
no sheet within the extent (`a profile's projection does not meet the sheet
within the cut's extent: …`); an edge of a profile whose projection runs
along the chosen surface, within 1 degree and 0.001 mm (an edge on the
surface of a flange parallel to the direction, or on a bend's outline seen
along it), as the place it meets that surface is not defined (`an edge of
the profile, projected along the sketch's normal, runs along the surface of
<the face> instead of crossing it, …`); a sheet with curved faces (a lofted
flange, a contour roll, a converted cylinder or cone).

Code: `core/model/src/sheet/rederive_projected.rs` (`projected_cut`),
`rederive_bends.rs` (`cut_lost`, shared with ordinary cuts across bends),
`core/model/src/features/sheet_cut.rs` (`SheetCutSurface`). Tests:
`rederive_projected_tests.rs`, `core/model-tests/sheet`
(`sheet_cut_projected_6262_tests.rs`), `cli.sheet_cut_projected`
(a slot across a 90-degree bend on each surface; K 0.42, K 0.3 and
a bend table; Unfold and Refold), `cli.sheet_cut_projected_bends` (two
profiles across two bends and three flat faces, both legs of a roof cut from
one sketch, a mirror), `cli.sheet_cut_projected_beside` (an edge on a
flange's surface refused, a slot past the flange, a sketch in the middle of
the thickness).

#### Flange: a wall that keeps the edge's width

`"keep_width": true` on a `sheet_flange` is for an edge beside a side of the
panel that leans outward, such as a chamfered corner: at the setback line the
panel is wider than the edge (by the setback for a chamfer of 45 degrees).
The trim follows that side as without it, and the bend starts on the panel
as wide as the panel is there. The wall, and with it the bend's moving
tangent line, keeps the edge's own width; the bend's end runs from the
panel's corner on the fixed tangent line to the wall's corner on the moving
one, straight in the flat pattern. Without `keep_width` the bend and its
wall are both as wide as the panel at the setback line.

It acts at each end of the whole edge on its own, and only at a free end
whose side leans outward: a square or narrowing side, an end with an offset,
an overhang or a bend relief, an end at a corner with another wall of the
flange and an edge flanged At Edge are as without it. It goes with several
edges, a corner gap, a run and hems (the first bend's ends).

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},
             "curve":{"type":"sketch","sketch":"F2","segment":"c1[c4,c2]"}},
 "angle":"30 deg","length":{"mode":"outer","value":5},
 "position":"inside","keep_width":true}
```

On an edge of 34 mm beside a 6 mm chamfer, with a thickness and an inside
radius of 1 mm, the setback is 0.536 mm: the bend is 34.536 mm wide on the
face and 34 mm on the wall. The `.ipt` import sets it on its flanges. The
Flange panel does not show it and keeps it when the flange is edited.

Code: `kept_span`, `slanted_strip` and `flange_built` in
`core/model/src/sheet/folded/bends.rs`; `edge_flange` in
`core/model/src/sheet/folded/flange_edges.rs`; `sheet_flange` in
`core/import-sheet/src/sheet.rs`. Tests: `cli.sheet_flange_beside_chamfer`
(`tools/cli/tests/sheet_flange_beside_chamfer.json`: one chamfered corner
and both, on one edge and with a corner gap, the wall's corners rounded
after it, and the flange without it, with the exact volumes and Flat
Pattern areas), `core/model/src/sheet/folded/keep_width_6439_tests.rs`.

### sheet_fold: along a curved line

A sheet of board folds along one smooth line of arcs and straight parts,
with one angle all along it. The definition is
[`sheet_fold`](#sheet_fold)'s; `chain` names the line's further curves:

```json
{"type":"sheet_fold","body":"F3.b0","panel":{"feature":"F3","slot":0},
 "line":{"sketch":"F4","curve":"c6"},"chain":["c3","c8"],
 "stationary_side":"left","angle":"60 deg"}
```

| Field | Meaning |
|---|---|
| `line` | `{sketch, curve}`: the first curve, a line or an arc. The whole line runs the way this curve does (an arc counter-clockwise), which says what is `left` and `right`. |
| `chain` | The other curves of the same sketch, in any order and direction; left out for one curve. |
| `angle` | The angle between the two sides' planes across the crease, more than 0 and less than 180 degrees, signed as a straight fold's; the same all along the line. |
| `position`, `radius`, `relief`, `allowance` | Not used: a crease has no bend radius and takes no length from the blank. |

A chain whose curves are all on one straight line is an ordinary fold along
that line. With an arc in it the fold is a crease:

- **The shape.** Every length on the middle of the sheet is kept. Along a
  straight part the sides are planes, along an arc of radius R the two sides
  are cones that meet in an arc of radius R cos(angle / 2), as long as the
  drawn one. The front and the back are each half the thickness from the
  middle and meet in a sharp edge, so the solid's volume is the blank's area
  times its thickness. The walls stand square to the sheet: planes and cones
  where the blank's edge is straight across the line or parallel to it,
  otherwise surfaces ruled between the front's and the back's edge.
- **What stays.** The middle of the drawn line and the direction of the
  fixed side there.
- **Beyond the line's ends** the sheet folds on as the end piece runs: a
  straight part straight on, an arc on round its circle.
- **Names.** The faces are the panel's: `F3:sheet_front(0)#13`,
  `F3:sheet_back(0)#12` and `F3:sheet_side0(…)#13`, numbered by the line's
  curve they lie along (twice the number of its id, one more on the right of
  the line), so they stay when the angle, the thickness or a size changes.
  Where an edge of the blank crosses the crease at a slant its two walls end
  a little apart, and the strips of the joint between them are the fold's,
  `F5:sheet_crease(0)`.
- **Holes** across the line are drawn in the blank or cut between a
  [sheet_unfold](#sheet_unfold) and a [sheet_refold](#sheet_refold), both
  with no `bends`: Unfold with the panel as `stationary` lays the whole
  sheet flat where the blank was drawn, Refold folds it back.
- **Flat outputs.** The [flat_pattern](#flat_pattern) is the drawn blank. Its
  one bend has `crease`, the line's pieces on the material (`{"type":"arc",
  "center","radius","start_angle","end_angle"}` and `{"type":"line","start",
  "end"}`), in place of `centerlines`. The die line, the Flat Pattern's DXF
  and a cut sheet draw them as arcs and lines on the crease layers (`CREASE`,
  `CREASE_REVERSE`); the `cut_sheet` query's bend line of an arc has `arc`
  (`center`, `radius`, `start`, `sweep`), a drawing's Flat Pattern view's
  `arc` (`center`, `middle`, on the sheet). The bend order and the bend table
  leave a crease out: they are for a press brake.

**Refused**, in words and where a place says it with the places marked, also
when a later edit of the sketch, the angle or the rules brings it about:

| Case | The message says |
|---|---|
| Sheet rules of metal or laser sheet, or without a Process | `A press brake folds along straight lines only: …`; the Process Board is chosen in the [sheet_rules](#sheet_rules) (`"process":"board"`) |
| A corner between two curves, curves that do not join, three at one point | the bend line has a corner; its curves do not join end to end |
| A spline or an ellipse; a closed line; one that crosses itself | what to draw instead |
| A line that ends inside the sheet, or leaves it and comes back | draw it from edge to edge |
| A side wider than the inside of an arc has room for, a side narrower than the joint | which side, and what to change |
| A sheet that would turn 360 degrees round or more, sides that would run into each other | the turn in degrees; the angle, the line or the sides to make smaller |
| An edge of a hole along the line, or crossing it at a slant where an arc ends | move the edge |
| A face with bends, beads or punched forms, a sheet of several faces or pieces, a second fold along a curved line | make the fold on one flat face |
| Any other sheet metal feature or cut on the folded sheet | make it before the fold, or between an Unfold and a Refold |

Splines, closed lines, different angles at the two ends and several curved
folds on one sheet are not made.

Code: `core/model-base/src/sheet_creased.rs` (the folded shape in closed
form), `core/model/src/sheet/folded/creased.rs` (the line and the feature),
`creased_blank.rs` (the blank beside the line), `creased_body.rs` (the
solid's faces), `Kernel::exact_body` (`geometry/src/exact_body.cpp`). Tests:
`sheet_creased_tests.rs`, `creased_tests.rs`, `core.model.sheet`
(`sheet_curved_fold_6787_tests.rs`), `geometry.exact_body`,
`cli.sheet_curved_fold` (`tools/cli/sheet-curved-fold-test.py`).

### sheet_swept_flange

A flange of an open profile carried along connected edges of one flat face
of a sheet, joined to it. The edges may be lines, arcs and other curves; a sharp
corner between two of them is rounded, in the flange and in the face.

```json
{"type":"sheet_swept_flange","body":"F3.b0","sketch":"F4","curves":["c4","c5"],
 "path":[{"panel":{"feature":"F3","slot":0},
          "curve":{"type":"sketch","sketch":"F2","segment":"c7[c12,c8]"}},
         {"panel":{"feature":"F3","slot":0},
          "curve":{"type":"sketch","sketch":"F2","segment":"c8[c7,c9]"}}],
 "tangent_chain":true,"radius":"4 mm","k_factor":0.4,
 "transverse_radius":"6 mm","transverse_k_factor":0.3}
```

- `sketch`, `curves`: the flange profile, sketch lines and arcs joined end
  to end, in a plane square to the path at one of its ends. It starts on
  the edge's corner there, on the face's front or back, and is that surface
  of the sheet carried on. A corner between two lines is a bend. Where the
  first line leaves the face at an angle the bend starts at the edge.
- `path`: free edges of one flat face that follow each other along its
  outline, in any order; two ends are needed. `tangent_chain` (default
  false) goes on along the edges that run on tangent.
- `radius`, `k_factor`: the inside radius and the K-factor of the bends
  along the flange (longitudinal). `k_factor` lays the profile's arcs flat
  too.
- `transverse_radius`: the least radius the flange has where a sharp corner
  of the path is rounded, by an arc tangent to the two edges, whether they
  are lines, arcs or other curves. A picked arc or curve keeps its shape and
  is only shortened there.
  `transverse_k_factor`: the K-factor through the thickness where the path
  turns.

Each of the four left out is the sheet's rules' (their bend radius, their
K-factor). Radii are positive, K-factors from 0 to 1. Rules that develop by
a table, an equation or measured allowances give no K-factor, so the flange
needs its own.

**The sheet** stays one body and gets the panel `{"feature":F,"slot":0}`,
whose chart (`"type":"swept"`) is the blank beside the face in the face's own
coordinates. Its boundary references are `{"type":"generated","feature":F,
"slot":n}`: 1 across the path's start, 2 across its end, `1000 + i` along the
path's run `i` (one for a curve that turns both ways, by the first of its
runs), and `2000 + 4 i + p` on the free edge, `p` 1 for the straight
part of a straight run, 0 and 2 for its parts before and after that which a
turn is laid flat over, 0 for a curved run, 2 and 3 for the parts at its start
and its end which the turn beside it is laid flat over. The arcs that round the
face are
`5001`, `5002`, …. The first free corner is `1` to `2001`.

**The Flat Pattern** keeps the area of the formed neutral surface where the
path turns, and the profile's developed length beside straight edges. The
latter is exact. A flange that turns cannot be laid flat without stretching,
so `flat_pattern` (and a drawing's flat view in `drawing`) then has

```json
"approximation":{"method":"area","transitions":[
 {"bend":{"feature":"F5","slot":1},"turn":-0.5236,"inside_radius":6,
  "formed_area":1217.906,"blank_area":1217.906,
  "formed_edge":42.261,"blank_edge":51.238,"strain":-0.1752}]}
```

one entry for each turn: `turn` in radians (positive about a center on the
flange's side), the area of the neutral surface over it and of the blank
there, and the free edge's length formed and on the blank; `strain` is how
far that edge is stretched (negative: shrunk). They are taken over the part of
the path the turn is laid flat over: its arc and parts of the edges beside it,
straight or curved. What a tighter turn takes of an arc or a curve is counted
with that turn. The pattern's `bends` are the
profile's arcs (slots from 0, along the flange) and then the path's turns
(across it), each with its own radius, K-factor and allowance. A bend along a
path that turns has `"curved":true`: its center line is a curve drawn as
short lines, with one note in a drawing.

**Sheet features on it.** `sheet_cut` on a flat part of the flange or on the
sheet's flat faces (also across the edge between them, where the profile
starts in the face's plane), `sheet_corner_round`, `sheet_corner_chamfer`, and
holes and cuts through the thickness by other features. `sheet_unfold` lays
the flange flat whole: `bends` empty or any of its bends, together with other
bends of the sheet that are listed; `stationary` a face of the sheet or the
flange's panel, with `stationary_at` the point of it that stays.
`sheet_refold` forms it again as it was; it is refused if the sheet was
changed while the flange lay flat.

**Refused, in words:** a closed path; edges of several faces, or ones that do
not follow each other; a sharp corner beside an arc or a curve where no arc
of the radius fits; radii the path has no room for; a flange that reaches
past the center of a turn; a turn towards the flange whose blank would fold
over itself (a steep corner with short edges beside it, or beside an arc that
itself turns towards the flange); a blank that would run over itself or over
the face; a profile that stays in
the face's plane; a second swept flange on the sheet; other sheet metal
features while the flange is formed; a cut across the flange's bends. A free
edge stretched by more than 40 % is a warning.

Code: `core/model/src/features/sheet_swept_flange.rs`,
`core/model/src/sheet/folded/swept.rs`, `swept_map.rs`,
`core/model-base/src/sheet_swept.rs`. Tests: `swept_tests.rs`,
`swept_map_tests.rs`, `cli.sheet_swept_flange_curved`,
`_stepped`, `_chain`, `_corner` and `_edits` (OCCT).

#### Folding: a sheet between its flat pattern and the finished part

The `sheet_folding` query gives a sheet body at a stage of its
folding. It reads the body and its Flat Pattern as they are (a new item's
settings when it has none) and changes nothing.

```json
{"query": "sheet_folding", "body": "F3.b0", "percent": 40}
{"query": "sheet_folding", "body": "F3.b0", "fold": 2, "degrees": 45, "collision": true}
```

| Field | Meaning |
|---|---|
| `body` | the sheet-metal body |
| `percent` | the place on the way: 0 the flat pattern, 100 (the default) the finished part. Each step has an equal part of it |
| `fold`, `degrees` | instead of `percent`: a fold by its number in the Bend Order turned by so many degrees (its whole angle when left out), the folds before it done |
| `together` | true: every fold by the same share of its angle. Not with `fold` |
| `mesh` | `none` (the default), `full` (lists), `packed` (base64 of 32-bit little-endian numbers) or `moved` (packed `points` and `normals` alone: the triangles are the same at every stage) |
| `collision` | true: also look for the first stage, from the flat pattern to this one, at which the sheet runs into itself |

The answer:

| Field | Meaning |
|---|---|
| `percent`, `together`, `steps` | the place, and how many steps the folding has |
| `folds` | each fold: `number` in the Bend Order (null without a bend line, and for rolled and formed faces together), `bend`, `degrees` in the finished part (signed as the bend's angle), `turned` at this stage, `open` (an Unfold leaves it flat), `from` and `to` (the part of the way it turns in, percent) |
| `fold` | the step under way: `step`, `numbers`, `degrees` now, `of` the whole angle, `walls` (indices of the bends and faces that turn); null with `together` |
| `volume`, `bounds` | of the stage, mm³ and mm, in the body's component |
| `notes` | what the stage does not show, or shows another way, in words |
| `mesh` | `points`, `normals`, `triangles`, `owners` (each triangle's panel or bend), `lines` (the sheet's edges as pairs of points), `walls` (`domain` and `name` of each owner) |
| `collision` | null, or the first one: `percent`, `fold` as above, `at` (where they meet), `walls` (the two: `owner`, `domain`, `name`) |
| `collision_notes` | what the search does not look at, in words |

**The stage.** A bend turned by the share `s` of its angle lies on the
neutral radius `Rn / s`, so its developed length `BA = |angle| Rn` is the
same at every stage whatever the allowance method; at 0 it is the Flat
Pattern's strip and at 100 the bend's cylinder. A stage's volume differs
from the part's by `BA width t (t/2 - K t) / Rn (1 - s)` for each bend. A
rolled face turns the same way, a cone and a lofted transition strip by
strip between their generators or rulings; both ends are exact. Folds on one
line that hold the same two walls turn together.

**The collision.** The walls are looked at 0.01 mm in from their surfaces
and free edges, so that walls that only touch pass. Tools and dies are not
looked at. With `collision` a live query runs as a model job
([Long live queries as model jobs](core.md#long-live-queries-as-model-jobs)).

**Refused**, in words: a body that is no sheet or whose Flat Pattern is not
valid, a sheet with no folds, one laid flat approximately (by triangles),
one folded along a curved line or with a swept flange, a
ring of walls that does not stay closed while its folds turn, a fold there
is not and an angle past the fold's own.

Code: `core/model/src/sheet/folding.rs` (`FoldingPlan`, `Stage`),
`Document::folding`, `core/model-api/src/sheet_folding.rs`. Tests:
`core/model/src/sheet/folding/tests.rs`,
`core/model-tests/sheet/src/sheet_folding_tests.rs`, `cli.sheet_folding`
and `cli.sheet_folding_box`.

### The Sheet Rules Library

Sheet rules made once and used in every design: in **This
project** (`project`), **My library** (`user`) and **Built-in** (`built_in`:
common thicknesses of steel, stainless steel and aluminum, read only).

**Files.** One JSON file per item in `sheet-rules/` of the user's library
folder (`MITCAD_PRINT_LIBRARY_DIR` or the one the application sets) and in
`print-library/sheet-rules/` of the project:

```json
{"format": "mitcad-sheet-rules", "schema": 1, "rules": [
  {"id": "t0123456789ab", "version": 1, "name": "Shop 1.5",
   "category": "Brake", "material": {"id": "steel", "name": "Steel"},
   "rules": {"thickness": 1.5, "bend_radius": 2,
             "allowance": {"type": "bend_deduction", "deduction": 2.9},
             "reference_side": "front",
             "bend_relief": {"type": "round", "width": 1.5, "depth": 3.5},
             "corner_relief": {"type": "round", "width": 1.5, "depth": 3.5},
             "process": "metal"}}]}
```

- `rules` has every field of a `sheet_rules` definition as fixed numbers in
  mm. A bend table is its rows, a shipped table's too, never a path.
- `id` is unique in its place and has nothing to do with the file's name.
  `name` is unique in its place, one line of at most 100 characters.
  `category` (free text) and `material` may be left out; the material is a
  label that never sets a body's.
- `version` is 1 when made and rises with each change of a value; another
  name, category or material does not raise it.
- A file that cannot be read, is of a newer `schema`, or holds an id or a
  name another file of the place has is reported (`problems`) and left out;
  the others load. The folders are read on every call. An exported file has
  the same form with any number of items.

**Choosing library rules.** The `rules` a sheet feature is added with (those
that take new rules inline: `sheet_face`, a sheet of its own from
`sheet_contour_flange`, `sheet_contour_roll`, `sheet_lofted_flange`,
`sheet_bump_bend` and `sheet_convert`) and a `sheet_rules` definition itself
may name them:

```json
{"cmd": "add_feature", "def": {"type": "sheet_face",
 "profiles": [{"sketch": "F1", "region": "r{…}"}],
 "rules": {"library_rules": {"library": "user", "id": "t0123456789ab",
                             "project": "<project folder>"}}}}
```

Such a command is of the file IO class. The model adds a `sheet_rules`
feature with a full copy before the feature, in its undo step, named as the
library's rules (`Shop 1.5 (2)` when the design has that name); for a
`sheet_rules` definition the query `default_feature_name` says that name
beforehand ([The name a feature takes by
default](core.md#the-name-a-feature-takes-by-default)). `library_rules` gives every value, so other fields
beside it are refused; `project` is needed only for `project`. The copy
keeps where it came from:

```json
"origin": {"library": "user", "id": "t0123456789ab", "name": "Shop 1.5",
           "version": 1}
```

A design never reads a library to rebuild. `declined` in an origin is the
newer version the design kept its own values over. An `edit_feature` that
changes a value takes the origin away; one that changes none, whether it
names the origin or not, keeps it.

**Queries** (class file IO; `project` is the project's folder):

- `sheet_rules_library` (`project`, `body`): `places` in the order This
  project, My library, Built-in, each with `library`, `title`, `folder` and
  `rules` (`id`, `version`, `name`, `category`, `material`, `rules`,
  `library`, `read_only`, `for_material`, and `file` and `stamp` but for
  built-in ones), by category and name; `problems` (`library`, `file`,
  `message`, `text`); `design`: the design's rules but a standard box's
  (`feature`, `name`, `origin`, `rules` evaluated, and `update`, the newer
  item offered); `material`: the material of `body`, or without it of new
  bodies of the active component, which `for_material` compares with.
- `sheet_rules_library_import` (`library`, `path`, `clashes`, `project`):
  what Import… would do, nothing written.

**Commands** (namespace `sheet_rules_library.`, class file IO; each that
writes a file or the design is one undo step that takes the file back too;
the values in `rules` may be expressions and are stored evaluated; `stamp`
as the query gave it: refused when the file changed since):

- `new` (`library`, `rules`: `name`, `category`, `material`, `rules`),
  `edit` (`library`, `id`, `rules` with the fields that change, `stamp`;
  `"material": null` takes the material away), `delete` (`library`, `id`,
  `stamp`; designs keep their copies). Built-in rules are refused.
- `duplicate` (`library`, `id`, `to`): a copy with an id of its own, version
  1 and a free name in `to` (the same place when left out); built-in rules
  too. **Duplicate** and a library item's **Copy to** in the interface.
- `save` (`feature`, `library`, `rules`): the design's rules `feature` with
  their values now as a new item, named as the feature or as `rules` says;
  parameters they follow stay the design's. The design's rules then come
  from that item. A standard box's rules are refused.
- `export` (`library`, `ids`, `path`): all of the place without `ids`.
  Answers `path` and `count`.
- `import` (`library`, `path`, `clashes`: `keep_existing`, `replace` or
  `keep_both`): the file is checked whole first; items the place has with
  other values follow the one choice and are refused without it. Answers
  `added`, `replaced`, `matched`, `kept`, `clashes`, `files`.
- `update` (`features`, all offered when left out): the design's rules take
  the newer values, all or none; their sheets recompute. `keep`
  (`features`): they keep theirs, and that version is not offered again.
- `sheet_rules_library.detach` (`feature`), of the class Model, as it reads
  no file: the design's rules forget their origin and are offered no update.

```json
{"cmd": "sheet_rules_library.detach", "feature": "F2"}
```

The design changes only by `save`, `update`, `keep` and `detach`: an edit in
the library changes none.

Code: `core/model/src/sheet_rules_library.rs`,
`core/model/src/document/sheet_rules_library.rs`,
`core/model-api/src/sheet_rules_library.rs`. Tests:
`core/model/src/sheet_rules_library_tests.rs`,
`core/model-tests/sheet/src/sheet_rules_library_6984_tests.rs`.

### Contour Flange by Tangent Length

A [sheet_contour](#sheet_contour)'s and a
[sheet_contour_flange](#sheet_contour_flange)'s section is read by default
from virtual sharp to virtual sharp: a line's finished straight is shorter
than the line by the setbacks of the bends at its ends. Three optional fields
say otherwise; each is left out of a definition at its default, so a design
saved before them is unchanged.

```json
{"type":"sheet_contour","rules":"F1","sketch":"F2","curves":["c1","c4","c6"],
 "width":50,"length":"tangent",
 "lines":[{"curve":"c4","length":"virtual_sharp"}]}
{"type":"sheet_contour_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
 "sketch":"F4","curves":["c1","c4"],"length":"tangent","position":"inside"}
```

- `length` (Measured): `virtual_sharp` (Virtual Sharp, the default), or
  `tangent` (Tangent Length): each line is as long as its finished straight,
  between the tangent lines of the bends at its ends, or a tangent line and
  a free end.
- `lines` (the panel's Lines list): lines of the section with a reading of
  their own, `{"curve":"c4","length":"virtual_sharp"}`. It decides that
  line's straight alone. A curve outside `curves`, one listed twice and an
  arc are refused.
- `position` (Position, on an edge only): where the first bend lies against
  the edge, as a flange's: `bend_line`, `inside`, `outside`, `edge` (At
  Edge), `side_tangent` (Tangent to Side). Left out, Section Start: the
  section's start is the first bend's virtual sharp, whatever `length` says.
  The walls are the same at every position. On several edges `edge` is
  refused, as a flange's is.

Under `tangent` the section's first point stays where it is drawn and every
line keeps its direction; the virtual sharps after it follow from the
straights, the thickness, the radius and the angles. An edit of the
thickness, the bend radius or an angle so keeps every such straight and moves
what comes after it. At an arc
([Arcs in a Contour Flange's chain](#arcs-in-a-contour-flanges-chain)) the
lines beside it are tangent lengths as drawn, whatever `length` says. The
Flat Pattern, the reliefs and the ids are as for the same sheet drawn from
virtual sharp to virtual sharp.

**Straights in the view.** Where any line is measured by its Tangent Length
the preview's `flange_sizes` has `lines`, one entry per line in the section's
order (each chain's after the one before):
`{"origin":[x,y,z],"direction":[x,y,z],"length":l}`, along the wall's front
face from the bend before it, in mm in the feature's component; on several
edges those of the first edge. A `sheet_contour` gives `lines` alone.

**Refused in words,** nothing shortened or moved to fit: a line measured
virtual sharp to virtual sharp that its bends use up, by its number and
length (`contour line 2 (30.0000 mm) is not longer than the setbacks of its
bends`; on an edge `Line 2 of the cross-section, 1.5 mm long, is too short
for the bends at its ends`); on an edge a face less deep than the first
bend's start (`The bend of the section's first line would start 43 mm inside
the edge, but the face is only 35 mm deep there`); walls that meet, with the
lines they are and their straights after it (`Lines 1 and 4 of the section
have straights of 40 mm and 50 mm.`); two lines that turn back onto each
other.

Code: `SheetContourLength`, `SheetContourLine` in
`core/model/src/features/sheet_contour.rs`; `finished_chain` in
`core/model/src/sheet/folded/contour.rs`, `steps` and `holds` in
`contour_flange.rs`, `contour_lines.rs` beside them. Tests:
`contour_tests.rs`, `contour_flange_tests.rs`, `contour_lines_tests.rs` (no
kernel), `core/model-tests/sheet/src/sheet_contour_tangent_7307_tests.rs`
(mock kernel), `cli.sheet_contour_tangent` and
`cli.sheet_contour_flange_tangent` with their reopen passes (OCCT),
`tools/ui-sheet-contour-tangent-test.sh`.

### sheet_jog

A step in a sheet along one straight sketch line: two bends of the same angle
in opposite directions with a flat wall between them, one feature with the
sheet's own panels and bends. Both bends are the
[Fold](#sheet_fold)'s.

```json
{"type":"sheet_jog","body":"F3.b0","panel":{"feature":"F3","slot":0},
 "line":{"sketch":"F4","curve":"c1"},"stationary_side":"left",
 "offset":"10 mm","measure":"outside","angle":"90 deg","position":"bend_line"}
```

| Field | Meaning |
|---|---|
| `body`, `panel` | the sheet and the flat face to step |
| `line` | one straight sketch line on the face's front or back: the first bend's |
| `stationary_side` | `left` or `right` of the directed line: the side that stays |
| `offset` | how far the moved part steps, more than 0, measured as `measure` says |
| `measure` | `outside` (the default), `inside` or `overall`, see below |
| `angle` | both bends' angle, more than 0 and at most 90 degrees; 90 when left out |
| `position` | where the first bend lies against the line, as a Fold's (`bend_line`, `inside`, `outside`, `edge`, `bend_end`) |
| `flip` | true: the step rises towards the sheet's front instead of its back |
| `radius`, `relief`, `allowance` | of both bends, in place of the rules', as a Fold's |
| `keep_length` | true (the default): the sheet keeps its length along the fixed face; false: it is folded from the blank as it is |

**The offset** is a distance between two parallel faces. With `h` from a
surface of the fixed face to the same surface of the moved one and the
thickness `t`:

| `measure` | From, to | `offset` |
|---|---|---|
| `outside` | the fixed face's outer side, the one the step rises from, to the moved face's outer side | `h` |
| `inside` | the clear step: the fixed face's outer side to the moved face's side towards it | `h - t` |
| `overall` | the whole height, both thicknesses with it | `h + t` |

![The offset measured Outside, Inside and Overall](../../../../docs/images/jog/offset-measured.svg)

**The sizes.** With the angle `a`, the inside radii `r1` and `r2` and
`m = r1 + r2 + t` the two bends rise `m (1 - cos a)` by themselves. The wall
between them is `w = (h - m (1 - cos a)) / sin a` long, and the step spans
`p = m sin a + w cos a` along the fixed face. It takes `b1 + w + b2` of the
blank, `b1` and `b2` the bends' allowances.

- **`keep_length`**: the moved part stays where the flat sheet had it, and the
  blank gets the difference `b1 + w + b2 - p`, which the Flat Pattern shows.
  The material is added across the middle of the step, or where the first bend
  ends when that lies further. What crosses that place goes straight on
  over the added length: a side square to the line is longer, a hole becomes
  longer with it, an oblique side gets a straight piece. Beyond it the bends,
  walls, beads and punched forms on the sheet move along. Where the step takes
  less than it spans (a small K-factor and hardly a wall), the blank gets
  shorter the same way.
- **Without it** the blank stays as it is and the part gets shorter by that
  difference.

**The least offset** is the one with no wall, `w = 0`: the second bend starts
where the first one ends. A smaller one is refused with it: `The offset is too
small for the step's two bends: the least that fits is 8 mm. A smaller angle
or bend radius needs less.`

**The preview** lists `flange_sizes` as [a flange's](#flange-sizes-in-the-view):
`angle` on the first bend's axis (turning from the fixed face onto the wall,
the other way round about its `axis` with `flip`), `offset`
(`{origin, direction}`: from the surface it is measured from, where the
second bend ends), and in place of `offset`, when it is too small,
`least_offset`: the least one that fits, in mm as `measure` measures it,
rounded up to 0.001 mm.

**What it makes.** The bends are `{"feature":F,"slot":0}` (along the line) and
`{"feature":F,"slot":1}`; the panels are `{"feature":F,"slot":0}`, the wall (none
at the least offset), and `{"feature":F,"slot":1}`, the moved part. These names
and the moved part's boundaries stay when the offset, the angle or the line
changes, so features on it stay. [sheet_unfold](#sheet_unfold) and
[sheet_refold](#sheet_refold) take the two bends together or one by one; the
Flat Pattern, the Bend Order, bend notes, bend tables and the DXF have both, one up and
one down.

Holes across the line, oblique sides, a line past the outline or one that ends
inside the face (with the bend relief there), bends beside it and what moves
along are as for a Fold, at both bends.

**Refused, in words:** a sheet of the Laser Sheet process, which does not fold;
a curved line; an offset below the least; a sheet that ends inside the step; a bend, a bead
or a punched form across the step; with `keep_length` a closed spline across
the step, and a blank to be shortened with corners all along the step; and what
a Fold refuses.

Code: `core/model/src/features/sheet_jog.rs`,
`core/model/src/sheet/folded/jog.rs` (`step`, `lengthen`), `fold_panel` in
`bends.rs`. Tests: `jog_tests.rs` and `sheet_jog_tests.rs` (no kernel),
`core/model-tests/sheet/src/sheet_jog_7240_tests.rs`, `cli.sheet_jog` (OCCT)
and the UI test ui-sheet-jog.

### Flange: hems that meet at a corner

A Flange with the `hem` form `flat` or `open` goes on several edges
(`boundaries`), and on one edge beside a hem the sheet has already. The
flange of 180 degrees at Position `edge` without a `hem`, as imports make it,
is such a hem too. At an outside corner of one flat face, where two edges end
at one point:

- each leg is cut on the line that halves the corner, `corner_gap / 2` off it
  (left out: the sheet's thickness; it must be above 0);
- each bend runs on, square, to the corner of the two bends' tangent lines
  (Position `edge`: the face's own corner). The part of its moving line that
  its leg leaves is a free edge (strip curves `44 + 100 k` before the leg's
  root and `45 + 100 k` after it).

The corner's gap is recorded as any corner's (`gaps`), the rules' corner
relief is cut there as at any flange corner, and Unfold, Refold and the Flat
Pattern hold the cut legs.

**A hem beside one that is there.** Where a new hem on a whole edge would lie
on the leg of a hem on the next edge, both legs are mitered: the new Flange
cuts the standing leg too, with its own `corner_gap`. Legs that lie clear of
each other (cut back before, or on two heights a thickness or more apart)
stay as they are, and `corner_gap` does nothing.

Refused in words, the walls and the corner as places: another `hem` form on
several edges (`A hem on several edges, or with a corner gap, is Flat or
Open; …`); a gap of 0 (`Hems that meet at a corner need a Corner Gap above
0; …`); another `miter` or `corner_shape` at such a corner; at Position
`edge` an inside corner or one across a bend or a gap (`At Edge, hems meet
only at an outside corner of one flat face, …`; `side_tangent` miters hems
there as it miters any walls).

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c1[c4,c2]"}},
 "boundaries":[{"panel":{"feature":"F3","slot":0},"curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}}],
 "angle":3.141592653589793,"length":{"mode":"outer_tangent","value":10},"position":"edge",
 "hem":{"form":"open","gap":3},"corner_gap":1}
```

Code: `core/model/src/sheet/folded/flange_hems.rs`, `mitred` and `edge_flange`
in `flange_edges.rs`. Tests: `cli.sheet_hems_meet`, `cli.import_solidcraft`
(`format-102-corners-path-hem`).

## Limits for the Manufacturing Check

What a shop can cut and bend out of a sheet, kept with the Sheet Rules for
the [Manufacturing check](construction-measure.md#manufacturing-check).
Nothing here changes a sheet's shape.

```json
{"type": "sheet_rules", "thickness": 2, "bend_radius": 3, "…": "…",
 "manufacturing": {"hole_to_bend": {"times": 2.5}, "smallest_hole": {"length": 3},
                   "largest_blank": {"width": 1250, "length": 2500}, "longest_bend": 1200}}
```

| Field | Meaning | Left out |
|---|---|---|
| `hole_to_bend` | The least distance from a hole to where a bend starts. | 2 thicknesses |
| `hole_to_edge` | The least material between a hole and the sheet's edge. | 1.5 thicknesses |
| `smallest_hole` | The smallest hole or slot, across it. | 1 thickness |
| `smallest_web` | The least material between two holes. | 1 thickness |
| `largest_blank` | `{"width", "length"}`: the largest sheet the machine takes, either way round. | not checked |
| `longest_bend` | The longest bend the press makes. | not checked |

Each of the first four is `{"times": …}`, a multiple of the thickness, or
`{"length": …}`. The values are parameter inputs as the rules' others
(slots `manufacturing.hole_to_bend.times`, `manufacturing.longest_bend`, …)
and each is more than 0, the two distances `hole_to_bend` and
`hole_to_edge` at least 0. Rules without the field, in files saved before it
was there too, read as the defaults, and the file keeps none. The rules of
the [library](#the-sheet-rules-library) have them as well.

Code: `core/model/src/features/sheet_limits.rs`. Tests:
`core/model-tests/sheet/src/manufacturing_method_7292_tests.rs`,
`core/model/src/sheet_rules_library_tests.rs`.

## Solids that are plates: detect_sheet_parts and convert_sheet_parts

The query `detect_sheet_parts` lists every solid of the design and says which
are plates; it changes nothing. The command `convert_sheet_parts` makes sheet
parts of the given ones, one [Convert to Sheet Metal](#sheet-metal) step for
each in its own component, all in one undo step.

```json
{"query": "detect_sheet_parts", "limits": {"min_thickness": 1, "max_thickness": 50, "min_width_ratio": 3}}
{"cmd": "convert_sheet_parts", "bodies": ["F3.b0", "F4.b0"]}
```

A solid is a plate when its largest flat face has flat parallel faces
opposite, all at one distance, that together are as large, when the face's
area times that distance is its volume with the center of mass halfway, when
that distance is within `min_thickness` (1 mm) and `max_thickness` (50 mm),
and when its shorter side is at least `min_width_ratio` (3) thicknesses.
Holes and openings straight through are allowed; a groove, a pocket, a step
or a bevel makes it no plate.

Each row has `body`, `name`, `component`, `component_name`, `quantity` (how
many the design places), `material`, `state` (`plate`, `uncertain`,
`not_plate` with a `reason`, or `sheet_part` for one that is a sheet part
already), `convertible`, `proposed` (a certain plate, not imported),
`imported`, `thickness`, `width` and `height` (the plate's sides) and
`locked`, why a plate cannot be converted here (it is a linked design's).
`to_convert` counts the proposed ones.

A converted body keeps its uid, name and place. It gets its component's Sheet
Rules of the same thickness, or new ones; a thickness made with a parameter
gives rules that follow the parameter. A repeated component is converted
once. The answer lists `converted` (`body`, `name`, `feature`, `rules`),
`failed` (`body`, `name`, `reason`; the others are converted all the same),
`already` (`body`, `name`) and the new `rules`.

Code: `core/model/src/document/sheet_parts.rs`, `core/model-api/src/plates.rs`.
Tests: `core/model-tests/sheet/src/sheet_parts_detected_tests.rs`,
`cli.saw_plan`.

## Saw plans: plan_saw_cuts, saw_plan and search_saw_savings

A saw plan is a cut sheet of another kind: rectangular sheet parts cut from
sheets with straight cuts from edge to edge, as a table or panel saw cuts
them. It lies among the drawings (`kind` `cut_sheet`, `saw_plan` true) with a
page for each different sheet. Cut sheets of outlines are laid out as before.

```json
{"cmd": "plan_saw_cuts", "name": "Plywood", "kerf": 4, "trim": 0,
 "stocks": [{"width": 1220, "height": 2215, "count": 10}],
 "parts": [{"body": "F3.b0", "grain": "length"}, {"body": "F4.b0", "count": 14},
           {"body": "F5.b0", "left_out": true}]}
{"cmd": "plan_saw_cuts", "drawing": "D1"}
{"cmd": "search_saw_savings", "drawing": "D1", "parameter": "depth", "from": 600, "to": 610, "step": 1}
{"cmd": "export_saw_plan", "drawing": "D1", "path": "plan.pdf"}
```

`plan_saw_cuts` without `drawing` makes a plan, of every visible sheet part
when `parts` is left out; with it, the fields given are changed and the plan
is computed again, with `drawing` alone from the design as it is now.

| Field | Meaning | A new plan's |
|---|---|---|
| `stocks` | The sheets there are: `width`, `height`, `count` (for each thickness and material; as many as needed when left out), `thickness` (only for parts of it) | one of 1220 × 2440 |
| `kerf` | What the saw takes away | 4 mm |
| `trim` | What is sawn off each edge of a sheet first | 0 |
| `narrow` | A strip over narrower than this is warned about | 10 mm |
| `parts` | `body`, `count` (the design's when left out), `grain`, `left_out`, `around` | every visible sheet part |

`grain` is the side of the part that runs along the sheet's longer side:
`length`, `width` or `free`. A part `left_out` is listed, not sawn. A part
that is not a rectangle is refused unless `around` saws the rectangle around
it. Lengths may be expressions with parameters. Parts of each thickness and
material get sheets of their own.

The layout takes the fewest sheets (of several sizes then the least area),
then leaves the largest piece over in one when it is at least a quarter of its
sheet, then has the least sawing: few cuts and fence settings, a sheet ripped
into strips rather than cut across whole. The same plan always gives the same layout. `bound` is a number of
sheets no plan can go below: `optimal` says that `count` reaches it. A part
larger than every sheet is refused by name.

The answer, and the query `{"query": "saw_plan", "drawing": "D1"}`: `count`,
`groups` (`thickness`, `material`, `count`, `bound`, `optimal`, `used`,
`largest_left_over`, `sheets` with `title`, `copies`, `parts`, `left_over`,
`steps` and `notes`), `warnings`; the query also has the plan's fields,
`not_in_plan` (visible sheet parts the plan does not know), `out_of_date`
(what has changed since it was computed) and `plates_to_convert`. The query
`saw_plan_parts` answers what a new plan would start with.

`search_saw_savings` tries a parameter's values and answers `values` (`value`,
`sheets`, `bound`, or a `problem`) and `changes`, where the number of sheets
changes (`last`, `sheets`, `next`, `next_sheets`). The design is as it was
afterwards. `export_saw_plan` writes the pages as a PDF; `export_drawing`
writes them as PDF or SVG.

Code: `core/model-drawing/src/straight_cuts.rs` (the layout),
`core/model-drawing/src/saw_pages.rs` (the pages),
`core/model-api/src/cut_sheets/saw.rs`. Tests: `straight_cuts_tests.rs`,
`saw_pages_tests.rs`, `sheet_parts_detected_tests.rs`, `cli.saw_plan`.
