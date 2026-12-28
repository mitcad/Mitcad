<!-- SPDX-License-Identifier: MIT -->
# Sheet metal: model and geometry contract

This is the implementation contract for mitcad#125,
starting with mitcad#205.
The parent remains open until the complete acceptance map at the end is
satisfied. Native folded modelling, Unfold/Refold and the derived Flat Pattern
are implemented through phase mitcad#208, the production Cut and the reliefs
through mitcad#209, the command UI and the Flat Pattern DXF through
mitcad#210; the import phase (mitcad#211) is in progress, see the
[import contract](#import-contract).

Phase mitcad#206 implements native `sheet_rules` and `sheet_face` definitions,
exact bounded planar domains, paired shape/state cache results and the
`sheet_state`/`sheet_rules` queries. Phase mitcad#207 adds editable Flange, Bend,
Fold, Corner Round and Corner Chamfer, exact cylindrical support surfaces,
paired thickness boundaries, tangent ports and `sheet_trim_domain`. Its
geometry tests exercise partial opening and cuts across both bend seams. The
native JSON details are in
[the document API](../core/model-api/src/reference/sheet-metal.md#sheet_rules).
Phase mitcad#208 adds `sheet_unfold`, `sheet_refold` and the Flat Pattern item
(`set_flat_pattern`, `remove_flat_pattern`, the `flat_pattern` and `flat_point`
queries); see
[its API section](../core/model-api/src/reference/sheet-metal.md#flat-pattern)
and the [implementation notes](#implementation-notes-mitcad208). Phase
mitcad#209 makes `sheet_cut` the production Cut (several sketches and contours,
removed domains, split bodies) and adds `sheet_corner_relief`; see
[its notes](#implementation-notes-mitcad209). Phase mitcad#210 adds the Sheet Metal
command group, the browser's rules and Flat Pattern rows, the folded/flat
display and `export_flat_pattern_dxf`; see
[its API section](../core/model-api/src/reference/sheet-metal.md#the-sheet-metal-command-ui)
and [its notes](#implementation-notes-mitcad210). The leftovers of these phases
(corner reliefs without a common panel or at non-perpendicular bends, copies of
Flat Pattern items and split pieces, design diffs of Flat Pattern items) are in
[their notes](#implementation-notes-mitcad125-gaps).

## Scope and architectural boundary

A sheet-metal body has a constant material thickness, explicit fabrication
rules, labelled planar panels and cylindrical bends, and a correspondence
between its folded and developed material domains. Face, Flange, Bend, Fold,
Cut, Corner Round, Corner Chamfer, Unfold and Refold are separate editable
timeline features. A whole-body Flat Pattern is a derived browser item with
DXF export. Native modelling, the command UI and parametric `.ipt` and `.f3d`
import are all part of the parent scope.

The initial allowance law is a K-factor. A table of measured bend allowances
can be added as another typed law later. The Bend Table export instead
reports the bends already calculated for a particular sheet. The
initial surface family is planar panels and constant-radius cylindrical bends.
Since mitcad#2435 a cylindrical or conical face converts into a curved panel
of its own ([notes](#implementation-notes-mitcad2435)). Doubly curved,
variable-thickness and stretched material, embossing and
arbitrary B-rep-to-sheet recognition are outside this contract; beads
(mitcad#2645) are kept as forms on a flat blank, not developed
([notes](#bead-mitcad2645)). Unsupported
surfaces must produce a specific error, never an approximate flat pattern
reported as exact. Since mitcad#2442 the user may ask for an approximate
development by triangulation of faces that do not lie flat exactly (duct
transitions); such a pattern says so and how far its lengths are from the
faces' ([notes](#implementation-notes-mitcad2442)).

The [model architecture](architecture.md#the-model) remains intact:

- `core/model` owns parameters, definitions, semantic sheet state, references,
  timeline evaluation and cache policy. It does not inspect OCCT topology.
- `Kernel` receives resolved values and semantic construction specifications;
  `geometry` constructs and validates the named B-rep and trim correspondence.
  The CXX bridge transports data and errors. Shapes remain immutable.
- The application uses JSON commands and queries through the existing
  [command framework](../app/COMMANDS.md). It cannot maintain a second sheet
  model or derive an export by inspecting viewport triangles.
- `core/dxf` writes the evaluated flat contours and bend information. The flat
  result is not a detached sketch that can drift away from its source body.

Existing extrusion, Boolean, profile, split, transform and naming operations
are useful construction tools. An affine transform with a zero scale, a
projection of the folded silhouette, or rigidly moving faces while discarding
the bend zones does not implement unfolding.

## Units, rules and material orientation

Lengths are millimetres and angles are radians in resolved model/kernel data,
following existing APIs. User expressions retain their units and persistent
`ParamId` references. Rule fields are not `BodyAttributes`: visibility,
appearance and material metadata do not own geometric parameters.

`SheetRulesDef<P>` is a parameter-owning `sheet_rules` timeline feature. A Face
refers to an earlier rules feature. The browser's Edit Rules action edits that
feature and identifies every body using it. By default, creating a first Face
creates a private rule feature and the Face in one command checkpoint; an
explicit selection can reuse existing rules. Creating or editing a shared rule
must not silently fork it. Changing to independent rules is a separate explicit
action, with one Undo step. A missing or suppressed rule is an error.

| Field | Meaning and validation |
|---|---|
| `thickness` | Positive finite distance, greater than modelling tolerance. |
| `bend_radius` | Default inside radius; positive and resolvable by the kernel. A zero-radius mathematical crease is not silently substituted for a bend. |
| `allowance` | Initially `{type: "k_factor", k: P}` with finite, dimensionless `0 <= k <= 1`. |
| `reference_side` | `front` or `back`: the named material surface lying on the base sketch. |
| `bend_relief` | A rectangular or round slot and default dimensions for a flange, bend or fold that ends inside the sheet. |
| `corner_relief` | A shape and size for the Corner Relief feature and for the corners where a Flange's bend meets another bend (mitcad#2342). The walls of a flange on several edges still meet by its mitres and corner gaps. |
| `flange_corner_relief` | Optional version flag (mitcad#2342): true when flanges cut `corner_relief` at their corners. Rules saved without it keep their corners until edited; adding or editing rules sets it. |

The sketch's right-handed frame defines positive normal `n`. Front-to-back
material direction is `+n`: with `reference_side = front`, the front is at
offset 0 and the back at `+thickness`; with `back`, front is at `-thickness`
and back at 0. These are stable material labels, not a reclassification by
current outward normal. Flipping the reference side therefore relocates the
material relative to the sketch and invalidates dependent geometry.

For an oriented bend edge let `e` follow the stored edge direction and `m` point
outward from the stationary panel, chosen so `e cross m = n`. A positive bend
angle rotates the moving panel's outward tangent towards `+n`; a negative angle
rotates it towards `-n`. `angle` is this signed rotation from the flat state,
not the included angle between walls. The inner material side follows from the
sign and is stored in the bend correspondence. It is not guessed again after a
mirror, imported reference resolution or a topology reorder.

For inside radius `r`, thickness `t`, K-factor `K` and rotation `theta`:

```text
neutral radius Rn = r + K*t
bend allowance BA = abs(theta) * Rn
inner setback Si = r * tan(abs(theta)/2)
outer setback So = (r+t) * tan(abs(theta)/2)
```

For the initial cylindrical-bend topology, require
`angular_tolerance < abs(theta) < pi - angular_tolerance`. Setbacks
become singular as the angle approaches pi. A flange of up to and including
180 degrees (a hem) is supported since mitcad#242: its half-cylinder bend is
an ordinary chart, and its length and position are measured from the bend's
outer extent instead of the virtual sharps, which a 180-degree bend does not
have (see the [notes](#implementation-notes-mitcad242)). All frames must be finite and
orthonormal, and `r`, `t` and `Rn` must exceed linear tolerance. A positive
radius does not guarantee that a short flange fits.

These formulas define a manufacturing allowance, not an elastic deformation
model. For `K != 0.5`, folded solid volume need not equal developed area times
thickness. Tests must not impose that false invariant.

The side, sign, dimension and placement conventions here are MitCad design
decisions. Importers must translate source conventions explicitly; similarly
named fields do not imply equivalent measurements.

## Persistent definitions and evaluated state

Keep definitions separate from results. Proposed logical types are:

```text
RuleRef = FeatureUid
PanelId = { feature: FeatureUid, slot: u32 }
BendId  = { feature: FeatureUid, slot: u32 }
DomainRef = Panel(PanelId) | Bend(BendId)
SheetDefinition = { body: BodyUid, rules: RuleRef }

SheetState = {
  schema: 2, body, owner: ComponentUid, shape_generation,
  rules: RuleRef, rules_version,
  panels: map<PanelId, PanelDomain>,
  charts: material regions and current Plane/Cylinder embeddings,
  bends: map<BendId, BendDomain>,
  joins: labelled panel/bend adjacency,
  trims: named material-domain contours with provenance,
  opened: map<BendId, { by: FeatureUid }>,
  correspondence: chart boundaries and per-bend material-side parity
}
```

`PanelDomain` holds its material frame, bounded 2D region including holes, front
and back surface roles and boundary labels. `BendDomain` holds its two panel
boundaries, inside radius, signed angle, resolved allowance, finite axial
interval, `inner_is_front` parity and trimmed material chart. A contour crossing
a boundary has a shared identity on both charts; it is not two independently
fitted curves. A joined
sheet component can have several panels and bends but one coherent thickness
and rule binding. Disconnected pieces require distinct body identities and
sheet-state entries.

The tagged domain category is persistent: panel slot 0 and bend slot 0 of the
same feature are different domains. An opened bend retains its Bend identity
when its embedding becomes planar. `charts` is authoritative for reconstruction;
the existing `panels[].frame` query keeps the base Face reference-plane meaning.
A planar chart instead carries its resolved front frame and explicit
`front_to_back_sign` (`positive` or `negative`). At material depth `q`, its map is
`front_origin + u*x_axis + v*y_axis + q*sign*cross(x_axis,y_axis)`, for `0 <= q <= t`.
Resolve the rule's reference-side offset once when adapting Face. Opening a
bend can reverse this sign without reversing the material chart or applying
that offset again.

The body's B-rep and `Versioned<SheetState>` form one evaluated result. Add a
sheet change channel to `FeatureOutput`/cached `Output` and a sheet-state map to
recompute's environment/result. `Set`, `Remove`, `Invalidate` and rigid-transform
changes must be explicit; omission on an arbitrary body replacement must not
preserve old metadata. Final publication validates that every live sheet entry
belongs to a live body with the same owner and shape generation.

Apply each shape change and its sheet delta in the same recompute change loop,
after determining the final owner override. Extend `Env`, `Recomputed`, forked
results, memory-cache comparison/fingerprints, `StoredRead`, result-store
`VariantHead`/restore and memory accounting together. A shape-generation match
is required even when a reused `BodyUid` is unchanged; the ID alone cannot prove
that the sheet metadata belongs to the current geometry.

Rule outputs need their own versioned environment entries and dependency reads.
`Read::SheetRules(rule, version-or-missing)` and
`Read::Sheet(body, version-or-missing)` complement existing body/sketch/placement
reads. A missing input is still a read, so failure-cache entries recover after
Undo or reference repair. Parameter values, rules, reference side, semantic
domains, opened bend set, tolerance policy and construction algorithm version
participate in result fingerprints. Inherited values must be read from the
bound versioned rules output through the evaluation context, not from ambient
document defaults or a previously copied numerical constant.

### Names and topology changes

The creator and an allocated semantic slot identify a panel or bend. The slot
is recorded in the feature's settled definition/provenance mapping, survives
parameter edits and is never reused for a different input after deletion.
Initial allocation follows canonical source reference order; OCCT traversal,
floating-point face ordering and a display label cannot allocate identities.
Reordering a selection does not rename the same bend. Ambiguous input edits
fail with the missing reference and candidate choices rather than binding to
the nearest face.

Use the existing name grammar with new roles, for example
`F3:sheet_front(0)`, `F3:sheet_back(0)`, `F4:sheet_bend_front(0)` and
`F4:sheet_bend_back(0)`. The bend's `inner_is_front` field identifies which
material side is inside. Boundary roles include their source segment or semantic
slot. Edges and vertices continue to derive their names from meeting faces.
Boolean history carries aliases and deterministic piece suffixes as it does
for existing features. A `PanelId`/`BendId` refers to the entire semantic domain,
including trimmed pieces; it is not an alias for one transient B-rep face.

Add a typed `SheetCurveId`/lineage record for domain boundaries generated by
bends, reliefs and cuts. The current sketch `SegmentKey` identifies sketch or
glyph curves; generated trims must not borrow unused sketch entity IDs. A
lineage records its producing feature, semantic operation slot, source
boundary IDs and parameter intervals. Recomputing a split may change intervals
and piece suffixes while retaining the originating curve identity.

A boundary reference identifies its panel, typed curve and, where needed,
source-piece selector and bounded parameter interval. Composite sketch aliases
can label several curves. An operation requiring one boundary rejects an
ambiguous alias rather than selecting the first curve. Geometry returns local
fragment tokens and proven source spans; the model allocates persistent IDs.
Source spans describe coverage, not an affine map to an output curve's parameter.
An exact conic-to-spline conversion may change that parameterization.
Fragments of one curve can carry the same piece, each a curve with a range of
its own (a cut along an existing side leaves two, mitcad#2117), so a source
span can lie in several by parameter: then the output edge decides, the
fragment its geometry lies on, or the names of every fragment it lies on; a
span on none of them stays an ambiguous alias.

If a cut disconnects a sheet, retain the original `BodyUid` for the first piece
under the existing deterministic body-split convention and allocate other
bodies from the cutting feature. Publish a domain-to-body lineage map and move
the appropriate semantic domains to each output atomically. Preserve references
only when their target is unique; references to removed or ambiguous domains
fail. Every result stays in the input body's owning component. A semantic
selection is the pair `BodyUid + PanelId/BendId`: after a split, the same origin
slot can have domains in several bodies. Never resolve an ambiguous pair by
taking the first surviving face.

### Other operations and assemblies

| Operation | Required treatment of sheet state |
|---|---|
| Sheet feature | Publish new shape, domains and correspondence together. |
| Rigid body move | Transform all panel/bend frames and named geometric maps along with the shape. |
| Component/occurrence placement | Keep body-local sheet state unchanged; apply the placement only at the assembly boundary. |
| Component copy / Paste New | Copy the rule dependency closure by default; remap body, rule, parameter, feature, panel and bend references. Same-document rule sharing requires an explicit choice. |
| Body pattern/copy or mirror | Preserve semantics only through a sheet-aware copy/handedness adapter with deterministic names; otherwise invalidate the copied result explicitly. Mirrors and patterns of bodies have that adapter, as new bodies and joined (mitcad#1450). |
| Arbitrary Boolean, scale, shell, generic fillet or face edit | Invalidate affected sheet semantics unless a tested adapter updates the domains; never retain an old flat result. |
| Planar through Hole / contour edit | A sheet-aware adapter may translate it to the same material-domain cut operation. Until that exists, invalidation is explicit. |
| Remove body | Remove its sheet state and make its flat item unavailable. |

Invalidation is per actual affected `BodyUid`, not merely per feature-owning
component. This matters for assembly cuts and split outputs owned by another
component. Unchanged bodies retain their states. An invalidated body remains
ordinary solid geometry and reports the first operation that invalidated its
sheet meaning; it cannot continue through sheet commands or export a fabricated flat
pattern without an explicit supported reconstruction.

Sheet modelling edits a component definition. Multiple occurrences therefore
show the same edited sheet; UI selection must say so. Occurrence-specific sheet
editing is not implied. All incoming assembly selections carry a checked full
occurrence path. Convert once to the owning component's coordinates; reject an
ambiguous omitted path. A component-instance pattern shares one sheet state,
not one independently updated state per occurrence. Linked components remain
read-only. A flat result is not counted as another physical assembly instance.

Copying a component must collect rule dependencies outside its component
subtree; copying only subtree-owned features is insufficient. Insertion from
another document always remaps the required rule/parameter closure, even when
source and destination happen to have equal textual IDs. The copied rules must
precede their consumers in the destination timeline.

## Feature contracts

Each feature has its own JSON `type`, reference validation, parameter mapping,
dependency declaration and editable command. Features consume the previous
sheet state at their timeline position. They cannot refer to a later feature,
use themselves as a stationary panel, or silently fall back to all bends or
another body when a reference disappears.

### Face

`sheet_face` resolves closed coplanar sketch regions, including holes, against
a rules feature and creates material at the specified reference side. Touching
regions can form one connected sheet; separate islands create distinct sheet
bodies with independent flat items. Preserve internal labelled panel boundaries
when selected adjacent regions are intentionally distinct, even if the B-rep
merges their coplanar faces. Reject self-crossing contours, zero-width material
and thickness offsets which cannot produce a valid solid.

Analytic example: a 40 by 20 rectangle with a radius-2 circular hole and
`t = 1` has developed area `800 - 4*pi`, identical front/back outline, and
volume `800 - 4*pi`. Changing thickness changes volume and back offset while
retaining the panel and hole identities.

### Flange

`sheet_flange` selects a straight free boundary of a panel, the signed angle,
length and its measurement mode, inside radius or rule default, placement,
end offsets and relief overrides. The free straight wall length `Lstraight`
is derived from the entered `L`:

| `length.mode` | Measurement | `Lstraight` |
|---|---|---|
| `tangent` | Moving tangent line to free edge along the wall. | `L` |
| `inner` | Virtual sharp intersection of inner planes to free edge. | `L - Si` |
| `outer` | Virtual sharp intersection of outer planes to free edge. | `L - So` |

Position uses a signed distance along `m` from the selected boundary to the
stationary tangent line: `inside = -So`, `outside = -Si`,
`bend_line = -BA/2`. Thus the selected line is respectively the outer virtual
corner, inner virtual corner, or centreline of the developed bend allowance.
These definitions, and dimension arrows on the preview, are authoritative;
the words inside/outside alone do not define geometry.

Start/end offsets shorten the edge's oriented axial interval and must leave
positive usable width. The kernel checks `Lstraight > tolerance`, enough base
material for the selected setback, valid relief intersections, and collisions.
It reports which length/offset/radius fails; it does not clamp the user's value.

A flange may take several connected edges, one wall each, mitred where
they meet with a corner gap ([a flange on several
edges](#a-flange-on-several-edges-mitcad1872)).

Its length may run To a picked vertex, edge or plane, its angle be
measured from a picked face or plane, and its width run Between two picks
along the edge (mitcad#3125): the picks are read as the flange is
evaluated and turned into the length, angle and width above, so the wall
follows them. The corners of a flange on several edges may be Trim to
Bend or Weld Gap; a double bend may be shaped Fix Edges, 45 Degrees, Full
Radius or 90 Degrees; Corner Chamfer takes a distance and an angle
(`core/model-api/src/reference/sheet-metal.md`, "Sheet Parts options").

For `r=2`, `t=1`, `K=0.4`, `theta=pi/2`, `BA=1.2*pi`, `Si=2` and `So=3`.
An entered length 12 gives straight lengths 12, 10 and 9 for tangent, inner
and outer respectively. A stationary tangent length 30 plus a tangent flange
length 12 develops to `42 + 1.2*pi = 45.769911...`. Position offsets are
`-3`, `-2`, and `-0.6*pi`; test these independently from the length mode.

### Bend and Fold

`sheet_bend` works on two named planar panel domains and their registered
straight tangent ports: an unambiguous full-span boundary pair with compatible
thickness and parallel axes, or a labelled common virtual-sharp seam. A port
contains a panel ID, oriented domain boundary, axial interval and material-side
orientation. Arbitrary face tangent planes do not establish this pairing.
Introduce a finite-width cylindrical bend while holding the stationary panel
and moving exactly the detachable moving graph branch. The implementation
must cover both a labelled coplanar seam and a compatible pair of already
positioned faces. A second graph path between those branches is an error.
Missing overlap, incompatible radius/angle or a required trim outside selected
material produces a diagnostic; nearby faces are not automatically connected.

The native definition may supply a distinct `moving_body` for already positioned
ports. Both bodies must have the same owner and rules binding. Success preserves
the stationary body ID and consumes the moving body atomically; a failed merge
blocks both intended inputs. Omitting `moving_body` selects the same body.
The settled `port_mode` is `virtual_sharp` for a common coplanar seam or
`tangent_ports` for an already positioned pair. Parameter edits do not silently
change this interpretation or move a fixed pair to match a new radius.

`sheet_fold` uses a straight sketch line on a panel to create that partition
and bend. The line is resolved in the panel's material coordinates and has an
explicit stationary side. The bend-line placement convention is the same as
Flange. The moving connected region is determined from the adjacency graph,
not from a world-axis test. The line partitions one planar domain into two
panels and a `BA`-wide strip. Apply endpoint reliefs before verifying that the
moving side connects only through the new bend. A line ending inside material
without sufficient relief, curved/branched lines and inadequate material are
rejected; a curved line on board is a fold of its own kind ([Fold along a
curved line](#fold-along-a-curved-line-mitcad6787)).

For two coplanar regions totalling 60 mm across a full-width seam, a centred
Fold using the rule above consumes `BA/2` from each planar side. Fully developing
it again restores the original 60 mm outline. A Bend on an already positioned
90-degree pair instead measures its two tangent lengths plus `1.2*pi`; it must
not assume that the sum of its folded bounding-box dimensions is the blank
length. Both operations must be tested with reversed sign and stationary side.

### Corner Round, Corner Chamfer and reliefs

Corner Round and Corner Chamfer modify a named material contour through the
whole thickness. They are not a generic fillet on only one thickness edge.
A radius-2 round of an external square corner removes developed area
`4 - pi`; a 2 by 3 chamfer removes area 3. Internal contour corners and holes
have explicit orientation and must not be confused with external corners.
Corner references store the ordered incoming and outgoing semantic curves.
Chamfer's first and second distances follow those boundaries away from the
corner. Rounding or chamfering a concave hole corner reduces the void and adds
material; the corresponding external corner removes material.

A corner beside a bend (mitcad#1765), whose one boundary is the panel's
tangent line to a bend, is a corner of the developed outline: the bend is
opened into the panel's plane (`reconfigure`), the corner is taken between
the panel's other boundary and the bend's side at the vertex, and the tool
is removed from every chart in that plane with `developed_cut`, as Sheet
Cut removes its profiles; the bend then folds again. The straight side the
corner may take runs along the bend's side and on along boundaries in line
with it (the side of the panel beyond the bend). An inside corner there
would add material across the bend and is refused, as is a corner between
two bends. An ordinary Fillet or Chamfer on such a corner's thickness edge
(`corner_at` finds the corner) goes the same way
(`folded::dressup_corners`), so the body stays a sheet. CLI:
`cli.sheet_corner_beside_bend`.

The corner at the end of a bend whose panel side runs on along the bend
line past the bend's end (mitcad#5653: a flange over part of an edge at
Edge, a Tear's slit, the clearance square, between the bend's end and the
panel's side) is the inside corner of the developed outline between that
side and the bend's side. `corners::bend_end` finds it: a port to a bend
ending within 0.001 mm of the corner's vertex (so the slit's own corners,
which the view offers, are that corner), with a straight panel side on the
bend line beginning within 0.001 mm of the port's end; the bend's side
there is read with the bend developed. Its round or bevel is material added
to the bend beyond its end, within its developed width, as a Sheet Cut with
a rounded corner leaves it: a strip along the panel's side over the stretch
the round takes is cut and added again, so that the side there is one
boundary and the slit is closed; the tool is united with the bend's chart
(the bend developed, `planar_map`); and `join_along` adds a port for each
stretch where a straight boundary of the panel and one of the bend lie on
the bend line together, its axial positions those of the bend's port that
ends there, carried on along the line. Refused in words when the round
takes more than the panel's side or the bend's side allows. A corner
beside a bend whose other side is an arc is rounded between the bend's side
in the developed outline and the arc (`round_beside_arc`, removed with
`developed_cut`); such a corner is found before the line-arc round of a
panel without a bend, which would round it against the tangent line. A
side square to the bend line runs on straight into the bend's side: there
is no corner in the flat outline, and the refusal says so. Corner Round and
Corner Chamfer word every refusal as `corner_limit` does for an ordinary
Fillet (`corner_refusal`). A corner's two sides are found as they meet
(`corners::corner_sides`): when its curve and piece do not name a side
alone (the panel's side keeps one piece number on its stretches on both
sides of a bend over part of it, mitcad#3726), the one place in the
panel's outline where the incoming curve runs into the outgoing one is the
corner, as the view picks it. CLI: `cli.sheet_corner_bend_end`.
On a reporter's design that builds one bracket twice, once with a Sheet Cut
Across Bends whose rectangle's corner on the bend line is rounded and once
as a Face and a Flange At Edge with a Start Offset and a Tear (mitcad#5734),
Corner Round of the cut's radius on the second body's corner gives the first
body's volume and Flat Pattern area within 0.01 %, and the Flat Pattern's
arc there has the cut's radius and sweep, and its centre and ends lie as far
from the bend's tangent lines, within 0.01 mm.

An ordinary Fillet or Chamfer on corners away from every bend (mitcad#3456:
the inside corners at the back of a flange's relief) goes the same way when
each corner lies between two straight boundaries of its panel that no port
(seam or bend tangent line) joins: `apply_all` trims the panel as Corner
Round does, the result is the ordinary feature's own shape, so it does not
warn, and a round or chamfer larger than the corner's sides fails with that
limit in words (`corners::corner_limit`). Corners on a port or on an arc
are left to the ordinary feature and the sheet-domain adapter. Should such
a Fillet or Chamfer still be kept as an overlay, the developed-form refusal
says that it rounds (bevels) corners through the thickness that the flat
outline could not take and points to Corner Round (Corner Chamfer)
(`EdgeChange::RoundsCorners`, `BevelsCorners`), instead of the surface-edge
wording. CLI: `cli.sheet_relief_corner_fillet`,
`cli.sheet_relief_corner_cases`.

Rectangular relief is a finite-width slot with a straight end; round relief is
a slot with a semicircular end, with its entered depth measured to the furthest
tip. Both enter the bend region far enough to separate the moving material
from adjacent stationary material. Validate width, depth, available material
and tangency. A tear slits the bend zone through the thickness and leaves
the material on both sides intact. The chart kernel trims positive-area
regions and a slit of no width would leave coincident opposing walls in a
single solid, so the Tear bend relief (`slit`, mitcad#4052) is a slot of
the explicit smallest clearance a sound body holds, 0.00001 mm, and the
flat pattern draws it as a single cut line ([Tear bend relief
(mitcad#4052)](#tear-bend-relief-mitcad4052)). Saved Tear bend reliefs
(`tear`) keep their original rectangular slots and contour references
with a compatibility warning, shown as Legacy Tear Slot.

Corner Relief acts on the selected junction of labelled bends. It follows
the bound Sheet Rules unless the feature specifies its own relief. Flanges
on several edges use their own mitres and corner gaps. Every
relief contour retains its producing feature and endpoint provenance through
unfolding, cuts and refolding. Tests cover all three shapes and short-flange,
overlapping-relief and disappearing-junction failures.

## Development, cuts and refolding

For a bend use an orthonormal local basis: `e` along its axis, `a` the starting
radial direction and `b` the direction of increasing angular coordinate. The
basis carries the chosen bend direction. Let `u` be distance along the neutral
strip, `v` distance along the axis and `q` distance from the inside surface.

```text
0 <= u <= BA, 0 <= q <= t, phi = u / (r + K*t)
folded(u,v,q) = centre + v*e + (r+q)*(a*cos(phi) + b*sin(phi))
local neutral coordinates = (u, v, q-K*t)
```

Material-side parity is essential. If `q_front` measures from front towards
back, then `q = q_front` when `inner_is_front`, otherwise `q = t-q_front`.
The neutral offset from front is correspondingly `K*t` or `(1-K)*t`. Opposite
bend signs in a Z sheet can have opposite parity; a signed radial basis alone
does not preserve front/back identity. Opening a strip embeds its thickness
relative to the stationary panel's reference surface using this parity and
offset. Do not align every bend's neutral plane to one global Z plane when
`K != 0.5`; align the actual front/back tangent ports. A flat outline uses
developed in-plane distances and is independent of that display thickness
origin.

The axial interval and 2D `(u,v)` domain are trimmed. This is a nonlinear map;
each panel uses a rigid placement, but a bend zone becomes a finite-width
neutral strip with its own boundary correspondence. Curve splitting at chart
seams and parametric curve transport must preserve endpoints and orientation
to the documented modelling tolerance. A tessellated outline is not the
authoritative result. Exact lines/arcs are retained where possible; otherwise
use bounded-error analytic/spline representations with explicit tolerance.

Traverse the labelled graph from the stationary panel. Shared boundaries must
agree by construction. Test closure along non-tree adjacency; a non-developable
cycle cannot be resolved by silently dropping an edge or overlapping material.
Check self-intersection between developed domains, including overlaps between
panels, bend strips, holes and reliefs. Intentional common seams are not
overlaps. Report involved panel/bend IDs and prevent valid/export status.

`sheet_unfold` names a stationary panel and an explicit nonempty set of bends.
It changes the actual evaluated body to a partially developed configuration,
retaining original bend definitions and named material charts. Unselected
bends retain their folded geometry and move with their connected panels.
Opening one bend must not implicitly open all bends. Unsupported selections
which have no consistent stationary/moving partition fail.

`sheet_refold` names the earlier Unfold and the nonempty subset it closes
(default: all still open bends of that Unfold). It reconstructs current trimmed
material in the stored folded configuration. It must not restore an old B-rep
snapshot: cuts made after Unfold must survive. Nested/partial unfold operations
track which feature opened each bend; Refold cannot close a bend owned by an
unrelated open operation or reopen an already closed bend.

A curved panel without bends (a cylinder or cone converted to sheet metal) is
laid flat by a `sheet_unfold` that names it as the stationary panel with no
bends (mitcad#3393). Its chart is already its development, so only its
embedding changes: to the plane of its Flat Pattern, the folded embedding kept
in `opened_panels` with the Unfold. Cuts made on the flat trim the same chart
in the same `(u, v)`, and the Refold of that Unfold gives the chart its folded
embedding back, so they are wrapped onto the same circumferential and axial
places. Material that is no longer the one panel (a flange, a bend, another
panel), a bead or punch, or material past the cylinder's angle cannot be
wrapped and is refused in words. CLI: `cli.sheet_unfold_curved`.

`sheet_cut` is a thickness-normal material cut. It names the sheet, the sketch
regions, a stationary panel and the bends opened to interpret that sketch.
It can run on an explicitly unfolded body or internally open selected bends,
cut the developed material, then restore the input open/folded configuration.
The sketch plane must be parallel to the selected panel: on one of its surfaces
or at any offset from it (mitcad#4772); its profiles are projected along the
panel's normal into that panel's developed plane only, not through unrelated
folded panels. A second selected panel parallel to the first (a channel's other
flange) is cut from the same profiles in its own developed plane.
Split its boundary across panel and bend charts, subtract through `q`, and
reconstruct all affected surfaces and wall faces. No radius adjustment or
clipping of a sketch to the nearest planar face may stand in for this operation.

### Mandatory early proof

Before completing the folded-feature family, implement an OCCT-backed narrow
proof using two planar panels, one finite cylindrical bend and labelled charts:

1. Use `t=2`, `r=3`, `K=0.3`, angle 90 degrees, width 20 and planar tangent
   lengths 30 and 15, with the base sketch at Z=0 and `reference_side=back`.
   Base material occupies `x=[-30,0], y=[0,20], z=[-2,0]`;
   the outgoing flange occupies `x=[3,5], y=[0,20], z=[3,18]`. One bend basis is
   `centre=(0,20,3), e=(0,-1,0), a=(0,0,-1), b=(1,0,0), v=[0,20]`.
   Assert `BA=1.8*pi`, flat length `45+1.8*pi`, folded volume `1800+80*pi`
   and flat volume `1800+72*pi`. The volume difference is expected. Entered
   inner/outer lengths 18/20 must each produce a 15 mm straight flange.
2. In developed coordinates, cut rectangle `u=[-2,BA+2], v=[8,12]`, crossing
   both tangent seams. Its flat removed area is `4*(BA+4)`; folded removed
   volume is `4*(8+4*pi)`. Verify continuous cut walls, seam agreement and
   retained IDs, not only these scalar measures.
3. Cut a radius-4 circle centred at `(BA/2,10)`, also crossing both seams.
   Inverse-map the inner and outer cut boundaries to the source circle within
   tolerance. Assert cylinder radii 3 and 5, corresponding radial cut-wall
   generators, a closed valid solid and no uncut patch inside the bend. This
   distinguishes true bend transport from rotating planar faces alone.
4. Unfold/refold without a cut and compare the full named geometry with the
   original folded reference. Repeat with reversed angle, changed K/thickness
   and the stationary panel on the other side; add a contour tangent to a seam.
5. Extend to a U/Z sheet with opposite bend signs and `K=0.3`: open only B1,
   cut across B1, refold B1 and open it again to recover the same mask. The
   stationary panel stays fixed; B2 retains its radius, sign and parity and is
   carried rigidly with its panel. Inconsistent cycles, overlapping bend strips
   and flat self-overlap must fail explicitly.

If chart-boundary transport or tear topology fails this proof, revise this
contract and the construction seam before building UI around it. A Face/Flange
implementation does not justify postponing the cross-bend requirement.

### Implementation notes (mitcad#208)

Decisions made while implementing Unfold, Refold and the Flat Pattern:

- **Graph development lives in the model** (`sheet/folded/develop.rs`). The
  traversal starts at the fixed panel and crosses `joins`. A panel, or a bend
  whose configuration does not change, is carried by the rigid motion of the
  domain it is reached from. A changing bend is rebuilt from the material
  station of the side it is entered from: the front-surface point at that
  tangent line, the unit `u` direction, the axis and the front-to-back
  direction. Its developed chart is the plane through that station (front
  surface continuing the neighbour's front surface; the strip has the
  neutral length `BA` on both surfaces), and its folded chart is the cylinder
  with the bend's own radius, `Rn`, angle and `inner_is_front`. The other
  side's rigid motion maps its old station onto the new one. Chart regions,
  curves, ports and identities never change; the kernel only reconstructs.
  The sign-independent invariant `dot(front_to_back, u x axis)` is preserved by
  every chart, so ports keep matching front-to-front and back-to-back.
- **Which side a port lies on** is read from the bend chart (`u = 0` or
  `u = BA` within `1e-6 mm`), never from the bend's stationary/moving labels,
  so either neighbour can be the fixed side.
- **Closure.** A domain reached a second time must receive the same rigid
  motion at that port, within `1e-6 mm` at the port point and one millimetre
  around it; otherwise the configuration is a non-developable cycle. Material
  not reachable through registered seams is refused, never dropped.
- **Stale records.** Before developing, every bend record must match the rules
  the sheet is evaluated with (`r`, `Rn = r + K*t`, `BA = Rn*|angle|`, parity,
  rules version). A mismatch is reported as a stale development.
- **Recorded fixed panel.** `opened[].stationary` stores the panel each Unfold
  held; Refold holds the same panel, so Unfold followed by Refold is the
  identity up to rounding and the folded placement is restored exactly. A
  Refold of bends opened against different panels is refused. The
  `folded_embedding` of an open bend is the cylinder refolding would build
  while holding its `u = 0` side; only its intrinsic values are used.
- **Self-overlap.** Planar charts are grouped by plane and front direction.
  Within a group every pair whose 2D bounding boxes overlap by more than
  `1e-6 mm` in both directions is intersected by `sheet_trim_domain`; a common
  area above `max(1e-6 mm2, 1e-9 * smaller area)` names both domains. Shared
  seams have no area. Folded configurations rely on the kernel's collision
  check of the constructed solid.
- **Walls that meet (mitcad#1409).** Where the folded solid's walls meet
  (the collision check finds faces that meet, or the solid checker refuses
  the solid), every pair of material regions whose boxes meet is compared,
  each region built on its own: a common volume above `1e-6 mm * t^2`
  (deeper than the tolerance over a square of the thickness) refuses the
  sheet naming both walls ("pass through each other"); else a common area
  of their surfaces above `1e-6 mm * t` between regions no port joins
  refuses it as a face contact ("touch over a face ... leave a seam gap").
  Walls that touch only along a line or at a point, such as a full open
  corner closed by welding at the exact inside dimension, are kept as they
  are: not fused, their faces not merged, the corner line an edge of each
  wall. A face contact (a half open corner, the closing wall lying on the
  other wall's end) is refused because the one solid it makes is not
  sound: the solid checker refuses it, and holes, cuts and fillets on it
  fail. Nothing adds a clearance: the body is built at the entered
  dimensions or refused. CLI `sheet_open_corner`. Each region is built
  with its holes (`MaterialRegion`'s loops after the exterior), so a tab
  through a slot that is in the sheet when the wall is added passes
  (geometry test `sheet tab through a window`, CLI
  `sheet_flange_tab_slot`); a slot a later feature cuts does not count,
  and a flange on one edge refused for passing through another feature's
  wall says to cut the slot there first or draw it as a hole in its own
  profile (mitcad#5004).
- **Flat Pattern.** One `FlatPatternDef` per body in `DocState::flat_patterns`
  (file field `flat_patterns`), with `stationary` (default: the body's lowest
  panel when the item is created), `x_axis` (only `panel_x`, the panel's own
  material axis) and `reference_side`, the surface the drawing is seen from,
  from outside the sheet (mitcad#4967, `seen_side`): the frame lies on that
  surface, its normal away from the material, its `x` reversed against the
  fixed panel's front frame where that frame looks from the other side (a
  Face's front, whose material lies along its sketch's normal, is seen from
  below); an item saved before keeps its old frame, the front frame (`back`
  mirroring `x`), until it is edited. It is evaluated at
  the marker by developing every bend from the current state, so the drawing
  is the same whichever bends the timeline has open. The outline is the kernel
  union of all developed charts mapped into the fixed panel's chart: one
  closed region is required. Centre and tangent lines are clipped by exact
  chords of the strip's chart (tangent lines just inside the strip, reported
  on the seam). Up means the bend's inside is on the viewed side. The
  developed solid is built and measured for validation and display
  (`Document::flat_pattern_shape`) but never published as a body. Evaluations
  are cached per body under a fingerprint of the sheet state, shape, owner,
  rules versions, settings and algorithm versions; a refusal is cached with
  its diagnostics under the same key. The item also keeps the sheet's bend
  order (`bend_order`, mitcad#3124, `sheet/bend_order.rs`): the bends'
  numbers for the bend table, the flat pattern's bend notes and a drawing's
  bend table, automatic (from the outside of the blank in) until set. The
  fingerprint leaves it out, as `shown`: an order changes nothing the
  pattern is made of.
- **Minimal Cut (the cross-bend proof).** `sheet_cut` develops the named
  bends holding a panel, maps the sketch (on that panel's front or back
  surface) into its chart, and trims every chart in the developed plane with
  one `sheet_trim_domain` call whose seams are the ports between them. The
  trim's ports replace those joins; seams to material outside the plane must
  survive whole and are rebound by geometry, because lines return with their
  own normalized parameters. Fragments of one curve receive distinct `piece`
  numbers ordered by midpoint. Embeddings are then restored. The CLI fixtures
  `sheet_cut_proof` and `sheet_cut_partial` reproduce contract proofs 2 and 5
  with the analytic volumes (folded `4*(8+4 pi)`, developed `2*4*(BA+4)`) and
  recover the same mask after Refold and a second Unfold.
- **Trim loops.** A trim whose operation frame is a reflection returned
  clockwise exteriors; trimmed charts are now normalized to counter-clockwise
  exteriors and clockwise holes, which boundary normals rely on (a second
  Flange on the opposite edge of a U failed before).
- **Not yet covered.** Paste New does not copy Flat Pattern items, and design
  diffs do not list them (both done later, see the mitcad#125 gap notes). The
  DXF export and command UI are mitcad#210.
- **Hooks for mitcad#209 (production Cut).** Extend `sheet/folded/cut.rs`:
  `develop::reconfigure` opens the bends a cut needs while a chosen panel
  stays fixed; `planar_map`, `then` and `inverse` give each developed chart's
  isometry (`TrimDomain::to_operation`); `cut::settle` installs a multi-domain
  trim result with lineage, unique pieces and orientation and returns the
  piece of each edge token for the trim's ports. Still to add there: several
  sketches and reliefs, results split into several bodies (body allocation),
  domains removed completely, and stable references after adjacency edits.
  `check_overlaps`, `chart_point` and `chart_coordinates` validate and map
  results.

### Implementation notes (mitcad#209)

Decisions made while implementing the production Cut and the reliefs:

- **One cut operation** (`sheet/folded/cut.rs`, `developed_cut`): the listed
  bends are developed from the fixed panel, every chart in its plane is
  trimmed by the tool regions in one `sheet_trim_domain` call whose seams are
  the ports between them, the result is settled (lineage, unique pieces,
  orientation) and the input embeddings are restored. `sheet_cut` and
  `sheet_corner_relief` differ only in where the tool regions come from.
- **Several sketches and contours.** Each profile is mapped from its own
  sketch frame into the fixed panel's chart; each sketch must lie on that
  panel's front or back surface. Profiles resolve like extrusion profiles: a
  region key that no longer exists after a sketch edit takes the regions
  inside the outline it traces now (all pieces of a split region), else the
  region with the most curves in common, with a warning, so a dimension edit
  that changes which seams a contour crosses keeps the cut. Tools may overlap; holes in a region are kept.
- **Cuts ending on a tangent line.** A tool boundary lying exactly on a seam
  removes material on one side only. The trim now ends the seam there instead
  of refusing it: the interval is no longer a port and the surviving side
  keeps it as a free edge (`geometry/src/sheet_trim.cpp`, `synchronize`). This
  also covers contours tangent to a seam and the tear corner relief.
- **Domains removed completely.** A chart without material left is removed with
  its lineage and ports. A removed bend loses its record and its open state;
  later features naming it fail ("not a bend of this sheet"). A removed domain
  whose seam leads to material that is not developed is refused, because the
  intent at that seam is ambiguous; open that bend for the cut.
- **Split bodies.** `publish_pieces` builds the cut state once; every solid the
  kernel returns is one piece with the material regions of its membership.
  The pieces are ordered by centre of mass, then the lower corner of the
  bounding box (rounded to 1e-6 mm, as the kernel orders Boolean pieces); the
  first keeps the input `BodyUid`, the others become `F<cut>.b0`, `b1`, ...
  owned by the input body's component. `partition` gives each piece its
  charts (regions renumbered in order), the ports between its regions, the
  records and open states of its bends and the lineage of its domains; a port
  joining two pieces is an inconsistent result. The same chart identity can
  then exist in two bodies; a semantic selection is the pair of body and
  domain. An Unfold opened against a panel that went to another piece cannot
  be refolded in this piece (its fixed panel is missing) and fails explicitly.
  The Flat Pattern item stays with the original body id; a pattern whose fixed
  panel went to the other piece is `invalid` and names the missing panel.
- **Bend reliefs** are those of #207 (Flange end offsets, Fold lines ending
  inside material): rectangular slots of the entered width and round slots
  whose depth includes the tip. A saved bend `tear` retains the same
  square-ended slot it made in earlier versions and is shown as **Legacy
  Tear Slot** when editing it.
  Their contours are generated curves of the bend feature and keep that
  provenance through later cuts, Unfold and Refold; the CLI fixture
  `sheet_corner_relief` cuts across a Flange's relief slot with the bend open.
- **Corner relief** (`sheet/folded/relief.rs`, `sheet_corner_relief`). The two
  bends must leave one common panel (selected with `panel` when ambiguous).
  With both developed, `s` is the distance from each tangent line on that
  panel into its strip; the tangent lines meet at `J0`, the centrelines
  (`s = BA/2`) at `C`. Round: disc of diameter `width` at `C`. Rectangular:
  square of side `width` at `C`, sides along both strips (perpendicular bends
  only). Tear: exactly the crossing zone `0 <= s1 <= BA1, 0 <= s2 <= BA2`,
  the minimum separation of the two bend zones. The placement at the
  centreline intersection is a MitCad decision; importers translate other
  placements explicitly. `depth` is used by bend reliefs only; the corner
  relief's size is `width`. Sheet Rules keeps the old corner-relief depth
  field in the definition and hides it in the panel. Defaults come from the bound rules'
  `corner_relief`. A relief that removes a whole domain ("the flange is too
  short for it") or disconnects the sheet is refused, as is one reaching a
  seam of a third, folded bend; a relief that removes nothing warns.
- **Tests.** Model: `partition` on hand-built L and Z charts, the junction
  geometry, definition refusals and multi-sketch definitions (mock kernel).
  OCCT (CLI fixtures, some with reopen passes, analytic volumes and flat
  areas): `sheet_cut_multi` (two sketches, four contours across one and two bends of
  the Z, a hole, a contour ending on a tangent line, an adjacency edit, a rule
  edit, errors), `sheet_cut_split` (a wall removed completely, the strip
  removed so the sheet becomes two bodies, a failing Unfold of the removed
  bend, a cut of all material refused) and `sheet_corner_relief` (all three
  shapes, the refusals, a cut across a bend relief, Unfold/Refold, a K edit).
  `geometry.sheet_trim` covers a cut ending on a tangent line.
- **Not covered yet.** Corner reliefs at junctions of bends on different
  panels (a bend joining two bends directly), non-perpendicular rectangular
  corner reliefs, and Paste New/copies of split pieces beyond the generic
  sheet-state copy rules (all done later, see the mitcad#125 gap notes). The
  command UI and DXF export are mitcad#210.
- **Corner relief at flange corners** (mitcad#2342,
  `relief::flange_corner_reliefs`). A Flange cuts the rules' `corner_relief`
  where its bend meets another bend at a corner of the panel both leave: a
  flange on the next edge (the two bends' seams on the panel end at one point,
  not parallel) and the corners between the edges of a flange on several edges.
  The junction is developed as for the Corner Relief feature, with the same
  `J0` and `C`. Both constructions leave the crossing zone open: a later
  flange's trim cuts the earlier bend back to its tangent line, and a flange on
  several edges opens a corner it relieves (mitcad#2411, `flange_edges::Opened`:
  each bend runs on to the other's tangent line, as far as its wall's root
  covers it, instead of ending where it clears the bisecting plane; a reflex
  corner, a bend past a half turn or a corner where that line would end the
  bend sooner keep the bisecting plane). So the relief is measured from `J0`
  outward (mitcad#2411, `relief::Placement::Corner`): Tear adds nothing (the
  bends meet at `J0`), Rectangular removes the crossing zone grown by the
  width toward the panel (`-w <= s <= BA` on both strips: the bends end `w`
  short of each other's tangent line, the panel loses a `w` square at its
  corner), Round a disc of diameter `w` centred at `J0`. Every width cuts, so
  the three types differ at every corner (mitcad#2342 centred them at `C`,
  where a width under the narrower allowance cut nothing). A reflex corner
  (the bends' middles past each other's tangent lines) is not relieved.
  Corners are not relieved when
  the rules' `flange_corner_relief` is not true (a version flag that `resolve`
  sets on add and edit, so saved designs keep their corners until their rules
  are edited), when the process is not metal, by a flange (or at a bend of a
  flange, bend or fold) with its own `relief`, across a recorded corner gap,
  or when a `sheet_corner_relief` names the two bends. That feature relieves
  the corner instead; the flange reads its definition through
  `Read::CornerReliefs`, like the flange-wall plane's `Read::WallFlange`.
  Imports set the flag false. CLI fixtures: `sheet_flange_corner_relief` (two
  flanges on adjacent edges), `sheet_flange_edges_corner_relief` (a flange
  on three edges) and `sheet_flange_corner_relief_types` (the reported case:
  a flange on four edges, the reporter's rules, Rectangular, Round and Tear of
  1 mm and the flag false, by analytic volumes and flat areas): Rectangular,
  Round and Tear, widths under and over the allowance, the flag, a flange's
  own relief and the override, by analytic flat areas. The fixtures of the
  miters themselves (`sheet_flange_edges`,
  `_gap`, `_bend`, `_existing`, `sheet_flange_on_wall` and the
  `sheet-flange-edges` UI script) give their rules `flange_corner_relief`
  false and keep the corners designs made before have. Unit tests:
  `relief::tests` (the grown zone), `flange_edges` tests (where an opened
  bend ends).

### Implementation notes (mitcad#210)

Decisions made while implementing the command UI and the DXF export:

- **Commands on the model API.** The Sheet Parts tab (Sheet Metal until mitcad#2602; a group of the Solid tab
  until mitcad#1975)
  (`app/commands/SheetCommands.cpp`, [app/COMMANDS.md](../app/COMMANDS-2.md#sheet-metal))
  has Sheet Rules, Edit Sheet Rules, Face, Flange, Bend, Fold, Corner Relief,
  Corner Round, Corner Chamfer, Sheet Cut, Unfold, Refold, Flat Pattern and
  Show Flat Pattern, in that order and in sections (mitcad#1778); Export Flat
  Pattern is on the Laser tab. It keeps no sheet model: picks
  are faces and edges named by their domains, which the `sheet_reference`
  query turns into panels, bends, boundaries and corners (`at` chooses among
  pieces of one curve, and between panels whose coplanar caps the kernel
  joins into one face), and `sheet_seam` into the two boundaries of a
  coplanar seam (a Bend picked as two flat faces, or the joined face clicked
  on each side of the seam). Previews, Cancel and Undo are the framework's.
- **The first Face's rules.** "New Rules" (the default while the design has no
  rules) sends the rules' definition inline in the Face's `add_feature`; the
  model adds a `sheet_rules` feature just before the Face in the same undo
  step (also in `preview`), so Cancel leaves nothing and Undo takes both. With
  rules in the design the Face preselects the newest; reusing rules is the
  explicit choice of one of them. Inline rules get round reliefs of 1 x 2 mm;
  the Sheet Rules command and its edit expose all fields.
- **Editing rules from the browser.** A sheet metal body's row lists its rules
  (`SheetRules1 (2 mm, R 3 mm, K 0.3)`) and its Flat Pattern; double-click or
  Edit Sheet Rules opens the rules feature's edit, which every sheet using
  them follows (no silent fork). The values are the `sheet_bodies` query's.
- **Folded/flat display.** `FlatPatternDef.shown` (saved, an undo step,
  outside the evaluation's fingerprint) makes the application show the
  developed solid (`analysis_shape` `flat_pattern`) in place of the folded
  body; picks on it name the same domains. It is per item, not per window.
- **Stationary choice.** Flat Pattern, Unfold, Cut and Fold take a flat face of
  the sheet (front or back): the domain is the panel either way.
- **DXF.** Made from the evaluated outline and bend lines (`sheet/flat_dxf.rs`),
  never from the solid: each contour once, the pieces chart seams split joined
  again, layers `CUT_OUTER`, `CUT_INNER`, `BEND_UP`, `BEND_DOWN` and optional
  `BEND_TANGENT` always declared, `$INSUNITS` and coordinates in the chosen
  unit, the pattern's frame. Up/down follow the viewed side, so exporting the
  back reverses them and mirrors `x`. Without an item the export uses a new
  item's settings rather than refusing. The export writes the design's length
  unit unless `units` names another (mitcad#1408); the application's save
  dialog offers the units as file types, the design's first.
- **Tests.** Model: `sheet/flat_dxf_tests.rs` (seam joining, hole circles,
  layers, inches, round trips through `mitcad-dxf`), `sheet/pick_tests.rs`,
  `sheet_ui_tests.rs` (inline rules and Undo, picks, sheet metal bodies, the display
  choice, export refusals). CLI with OCCT: `sheet_flat_dxf` (the contract L
  with a hole: contours, bend line, back view in inches with tangents, then K,
  thickness and radius edits changing the drawing; reopened), `export_flat`.
  Windows UI: `app.ui-windows-sheet` and `app.ui-windows-sheet-ops` (Fold,
  Bend, Corner Round and Chamfer, Corner Relief, Sheet Cut, Unfold and Refold
  with analytic volumes and areas, timeline edits and Undo). MCP: `cli.mcp`.
- **Not yet covered.** Paste New does not copy Flat Pattern items and design
  diffs do not list them (left from mitcad#208; done in the mitcad#125 gap
  notes); the command panels have no
  manipulators; Fold and Bend previews show the result, not the bend line's
  arrows of the contract. macOS uses the same Qt panels
  ([macos-shared-qt.md](macos-shared-qt.md)).

### Implementation notes (mitcad#125 gaps)

Decisions made while closing the leftovers of mitcad#208 to mitcad#210:

- **Junctions without a common panel** (`sheet/folded/relief.rs`). The
  junction is always taken in a development: a panel is held and the two
  bends, with every bend on the seam paths from that panel to them, are
  developed into its plane. When the bends leave a common panel nothing
  changes. Otherwise (their panels meet through planar seams, further panels
  or other bends) the held panel is the one next to the first bend on the
  shortest seam path to the second (breadth-first over `joins` in their stored
  order), or the selected `panel`, which must join one of the two bends
  ("joins neither" otherwise); every bend on the paths is opened. `s = 0` of a
  strip is the tangent line through which that development reaches it. The
  rule stays the centreline intersection: `C` and the crossing zones are the
  same whichever tangent line is `s = 0` and whichever adjacent panel is held,
  since the development is rigid up to that choice. The junction lies where the
  developed strips' lines cross, so it can fall where only one strip has
  material; a relief that removes nothing still warns. Parallel bends and
  bends not connected through registered seams are refused.
- **Rectangular relief at non-perpendicular bends.** The rectangular relief is
  the crossing of two bands of width `width` centred on the two centrelines,
  `|s1 - BA1/2| <= width/2` and `|s2 - BA2/2| <= width/2`, the same
  construction as the tear (the crossing of the two strips) at the relief's
  size. For perpendicular bends it is the earlier square of side `width`
  ; otherwise a parallelogram with sides parallel to both bend
  lines, `width` across each strip and area `width^2 / sin(angle)`. A rotated
  rectangle would leave a slot side that is not parallel to either bend line,
  which no flange edge or press-brake tool follows; the parallelogram keeps
  every side on a line of one bend.
- **Seams of trimmed panels.** A flange, fold or corner operation trims its
  panel with `sheet_trim_domain`, which returns lines with their own
  parameters, possibly traversed the other way. Registered seams of a trimmed
  domain whose boundary survives whole are now bound to it again (the Cut's
  `rebind`), so a flange on a panel with a planar seam to another panel works;
  seams that still evaluate to the same points are left untouched, and seams
  the trim shortened stay for the reconstruction to refuse.
- **Paste New of Flat Pattern items and split pieces** (`document/copy.rs`).
  Copying a component (Paste New, inserting a copy of a design) copies the
  Flat Pattern item of every copied body, split pieces `F<cut>.b<k>` included,
  with its settings (also `shown`) and the fixed panel's feature mapped to its
  copy. The pieces themselves are the copied Cut's bodies, evaluated with their
  own sheet states, owners and copied rules. A component copied as bodies has
  no sheet state and no item.
- **Design diffs** (`diff/`) list Flat Pattern items by body uid as
  `flat_patterns` (`Flat Pattern of <body>: added`, `deleted`, or the changed
  fields `stationary`, `x_axis`, `reference_side`, `shown`), counted in the
  summary (`+1 flat pattern`) and listed under "Flat Patterns" in the text.
- **Tests.** Model: `relief.rs` (junction, side independence, the
  parallelogram's corners and area, the held panel and seam paths without a
  common panel), `sheet_flat_tests.rs` (Paste New copies the item with its
  settings, independent, saved, one undo step), `diff/tests.rs`. OCCT (CLI
  fixtures, analytic volumes and flat areas):
  `sheet_corner_relief_paths` (flanges on two panels joined by a planar seam:
  round, square and tear reliefs, every adjacent panel held giving the same
  result, a panel joining neither refused, Unfold/Refold, a K edit),
  `sheet_corner_relief_angled` (flanges at `sin a = 3/sqrt(10)`: the
  parallelogram `sqrt(10)/3 * width^2` and the tear zone `BA^2 sqrt(10)/3`,
  either bend order, a K edit) and `sheet_copy_pieces` (Paste New of a split
  sheet with two Flat Patterns, independent copied rules, Undo/Redo).

### Implementation notes (mitcad#242)

Decisions made while closing the import gaps of mitcad#211:

- **Hems and the outer extent.** A flange's angle may reach 180 degrees
  (and since mitcad#1378 pass it, below).
  `X = (r+t) sin(min(|angle|, 90 degrees))` is how far the bend's outer
  surface reaches past its stationary tangent line. Position
  `side_tangent` puts the tangent line at `-X` (the outer surface touches
  the side plane through the selected boundary and does not pass it);
  length mode `outer_tangent` measures from the plane touching the outer
  surface normal to the wall (straight length `L - X`). At 90 degrees they
  are `inside` and `outer`; at 180 degrees the virtual sharps do not exist
  and `inside`, `outside`, `inner` and `outer` are refused. The `.f3d`
  flanges "tangent to the side face" with the height datum 3 are these.
- **Widths from the middle.** `width: {type: middle, before, after}`
  measures from the boundary's midpoint along the canonical axial
  direction. A width past an end of the boundary is a wall wider than its
  bend: the bend covers the boundary, and the wall's overhang is cut back
  at its root by the relief depth, so the bend's side face stays free (a
  rectangular notch; the moving chart's root edge stays the bend's port).
- **Faces joined in a panel's plane.** `sheet_face` with `body` adds its
  regions to the panel whose front or back surface holds its sketch (one
  union through the thickness, the sheet's rules). A coplanar join leaves
  no seam, so the added material has no panel identity; its sketch curves
  become the panel's boundaries through the trim's lineage. The `.ipt`
  joined faces that #211 took for double bends are such joins (their
  plate's side was not read).
- **Faces joined by Bend Edges** (mitcad#3128). `sheet_face` with `body` and
  `bend_edges`, its sketch in no panel's plane and one straight edge along a
  free straight edge of a planar panel: the face's regions become panels
  (their settled slots), and a bend of the rules' radius joins them to that
  edge, both planes kept, the panel cut back to the bend's tangent line and
  the face to its own, as a positioned Bend of two placed sheets would. A
  Face's `thickness_side` (default, flipped, symmetric) places its material
  about the sketch plane; a flipped panel keeps its front surface on the
  sketch plane with a negative material parity. Since mitcad#3381 the face's
  edge may cover part of the sheet's edge (the bend over that part only, the
  rules' bend reliefs beside its ends in the panel, as a flange's offset
  ends) or pass its ends (the bend over the whole edge, the face cut back
  beside it by the relief's depth, as a flange's overhanging wall), and
  each separate part of the face (its regions joined along whole sides) is
  joined by a bend of its own (Face bend slot `k` for the `k`th part); a
  part along no edge or along several is refused, as two bends of one part
  would close a loop no flat pattern opens.
- **The sheet-domain adapter** (`sheet/rederive.rs`). An ordinary feature on
  a valid sheet metal body (also an import's base feature) is followed by a
  re-derivation: per plane of planar charts, the result's faces on the front
  surface give the new outline (exact edge curves mapped into the chart);
  the lost material is removed with the Cut's trim (seams, lineage, pieces);
  the rebuilt sheet must have the result's volume, area and centre of mass.
  Through-thickness changes (cuts, holes, their mirrors and patterns,
  library cut features, contour corners) keep the sheet, and so does
  material added in a panel's plane through the thickness, walls normal to
  it, touching the panel (a Join extruded by the thickness into the sheet,
  a joined copy of a face; [Extend and Joins that stay
  sheet](#extend-and-joins-that-stay-sheet-mitcad3117)); material added
  outside a panel's plane or thickness or touching no panel, changed
  bends, slanted walls and dressups of surface edges invalidate it with
  that reason. A change that removes material from a folded bend is
  a cut across bends (`sheet/rederive_bends.rs`, mitcad#1628): the result
  must hold no material the input did not; every chart's footprint comes
  from the result's faces on its front surface (a bend's from the kernel's
  `sheet_cylinder_footprint`, the faces' parameter curves mapped affinely
  into the bend chart: `u` the angle times the neutral radius, `v` the
  axial position); in a bend the cut must also leave the back surface
  where it left the front; the lost material of all charts that develop
  into one plane with the touched bends open is merged into one set of
  tools and cut by `developed_cut`, as Sheet Cut does. The rebuilt sheet
  is the body's material: where it differs from the feature's result
  (only inside the touched bends; anything else is refused with the
  volume that differs), the body becomes the rebuilt sheet and the feature
  warns that the cut is normal to the sheet there. A sheet feature on an
  invalid sheet names the feature and its reason in words and points to
  Sheet Cut (`EvalContext::require_sheet`). The Flat Pattern of an invalid
  or blocked sheet gives the same text as its reason, shown in the
  browser's Flat Pattern row, from the one helper `sheet::refusal`
  (mitcad#1636); the ids stay in its `causes`. CLI `sheet_cut_across_bend`.
  The Flat Pattern's other reasons, its export refusals and the refusals
  of `set_flat_pattern` and `remove_flat_pattern` are in words as well
  (mitcad#1639): the body by its name as the browser shows it, or "this
  body", walls and overlays by their features' names; the ids are in the
  `details` of the `flat_pattern` query and in the error's detail. The
  browser's Flat Pattern row says it with one whole message per status
  ("Flat Pattern of Bracket is invalid: …", `is blocked`, `is
  unavailable`), its reasons translated as model messages. Test:
  `sheet_flat_tests::flat_pattern_errors_name_the_body_in_words`.
- **Patterns and mirrors of sheet features** (`sheet/replay.rs`). Copies in
  timeline order on the working sheet: a flange is rebuilt on the copy of
  its boundary (found by geometry in the current sheet, front or back
  surface; side and axial direction from the transform); other features
  repeat their material change (exact booleans of their before and after
  bodies) and the adapter re-derives the domains, now also uniting added
  coplanar material with the panel it touches. Spline edges the sheet
  construction gives straight and circular walls are read back as lines
  and arcs. Copies' identities are renumbered per copy. A straight cut is
  cut again from the copy of its sketch plane (an overlay of the copy where
  it crosses a bend), and a feature kept as a `change` overlay is copied as
  one (its placement the copy's transform). A developed cut that crosses
  bends, on one face or on two and from a sketch on any parallel plane, is
  repeated as its material change and re-derived across the bends it
  touches (mitcad#4914): each copy takes what the original took, also when a
  mirror carries it onto the other flange of a channel, and the Flat Pattern
  holds each copy's cutout. CLI `sheet_pattern_straight_cut`,
  `sheet_mirror_dressup`, `sheet_cut_parallel_patterns`.
- **Straight cuts and overlays.** `sheet_cut` mode `straight` is an
  extrusion's cut. Re-derived where possible; otherwise (walls following
  the sweep through a bend or an inclined panel) kept as a `SheetOverlay`
  of the state and cut from every rebuilt solid, with a guard against
  cutting material added later. A sheet with overlays has no developed
  form: Unfold, Refold, Fold, Bend and the Flat Pattern refuse it. The
  `.ipt` cuts are straight cuts (both of their sheet options unset).
  Ordinary fillets and chamfers the adapter cannot re-derive are kept as
  `change` overlays: the material the feature changed (exact booleans of
  its input and result, read again from the timeline's results at every
  rebuild, moved with the body), with the same guard and refusals.
- **Relief depth.** Any positive depth behind the stationary tangent
  separates the moving material; the earlier minimum of one thickness was a
  convention that rules of half a thickness (the `.f3d` default) do not
  follow. The depth runs from the stationary tangent (the bend's start
  line on the face, where the position puts it) to the relief's tip
  (`relief_tool`, `back = tangent - depth`); a Round relief's half circle
  lies inside it, its center half the width short of the tip. The Flange
  panel draws it there, with the flange's other sizes (mitcad#3717,
  `core/model-api/src/reference/sheet-metal.md` "A flange's sizes in the view").
- **Tests.** CLI `sheet_flange_hem` (a 180-degree hem: volume `2000 +
  160 pi`, flat area `1000 + 72 pi`; `side_tangent` with `outer_tangent` at
  90 degrees; a wall 24 wide on a boundary of 20 with root notches of the
  relief depth; a partial width with reliefs half a thickness deep), the
  adjusted `sheet_flange_geometry` and `sheet_fold_reliefs`;
  `sheet_face_join` (a 20 x 4 strip joined to a 40 x 20 panel, a flange on
  the strip, a thickness edit, a face apart refused), `sheet_adapter` (an
  ordinary cut keeps the sheet, a flange after it, a thickness edit, a boss
  invalidates it) and `sheet_cut_straight` (a straight
  cut in the panel as a domain edit; one through a bend as an overlay:
  `40 + 4 (12.5 asin 0.6 - 3)` removed; a later developed cut; Unfold and
  the Flat Pattern refused), `sheet_mirror` (a joined strip and a hole
  mirrored, a flange after them, a thickness edit), `sheet_mirror_flange`
  (a flange mirrored onto the opposite edge, following a length edit),
  `sheet_corner_whole` (a corner chamfer along a whole boundary),
  `sheet_dressup_overlay` (an ordinary chamfer kept as an overlay through a
  later flange and a thickness edit, Unfold refused) and
  `sheet_curved_seam` (two regions of one Face meeting on a half circle,
  a flange on the bigger one: `800 + 15 pi + 200`, one body).
- **Panels meeting on a curve.** Panels of one plane may touch along a
  boundary no bend port pairs (two regions of one Face meeting on an arc,
  a spline or a straight seam that is not a bend). The general
  construction sews each group of panels joined by ports into its own
  shells, so coincident walls of such a seam are never sewn together, and
  then fuses solids that share a panel plane and touch (the sum of their
  volumes must be kept, otherwise the regions overlap and the sheet is
  refused). The fused solid keeps every panel's identity.

### Implementation notes (mitcad#280)

- **Double bends.** `sheet_bend` with port mode `double` joins two parallel
  panels of separate bodies whose straight boundaries face each other by a
  jog: two opposite bends of the entered angle (at most 90 degrees) and a
  straight panel between them. The jog is built from the fixed boundary:
  the first bend at the fixed panel's port (the flange construction with
  the tangent line on the boundary), the straight panel, the second bend
  from the straight's far port; the second bend's moving plane must be the
  other panel's (front surface on its front surface, within `1e-6 mm`).
  With `h` the distance between the panels' planes and `rm = r + t/2`, the
  straight is `(h - 2 rm (1 - cos a)) / sin a` long and the jog's run
  `2 rm sin a + L cos a`. The other panel is cut back to the run with the
  flange's trim (`cut_back`), through the bends seamed to it along the cut,
  developed; the cut stops `1e-4 mm` past the panel's boundary, because in
  that development other panels (a base panel's corner beyond a relief
  notch) can lie just beyond it. Unfold, Refold and the Flat Pattern
  develop the jog as any bends (`1300 - 100 sqrt 2
  + 25 pi` folded, `1300 - 100 sqrt 2 + 24 pi` developed, with both
  boundaries fixed in turn, a thickness edit, a turned-over moving
  body).
- **Loops of material.** The `.ipt` double bends that #242 took for
  loop-closing bends join a separate island to the sheet: the joined face
  before them adds strips that touch no material (their own bend part
  lists no edge, and their history state holds them as separate lumps of
  the body), so each double bend closes no loop. A double bend between
  panels of one body would close one; the folded construction could build
  it, but Unfold, Refold and the Flat Pattern develop a tree and refuse a
  second path to a domain unless it closes exactly, so such a bend is
  refused with that reason instead of building a sheet that has no
  developed form.
- **Front and back of the moving body.** Two bodies made from sketches with
  opposite normals have their front surfaces on opposite sides. A double
  bend joins front to front: the moving body's charts take the stationary
  body's labels (each frame moved to the other surface, the material
  direction reversed, the material coordinates kept). A moving body with
  bends is refused then (their inside sides would change).
- **Copies of faces that make bodies.** A pattern or mirror whose objects
  are faces that made new sheet metal bodies copies each body as a new sheet metal body
  of the pattern: the panels' frames moved by the element's transform (a
  reflection reverses the frame's handedness, so the material direction
  keeps its image by reversing the parity), the domains renamed as the
  pattern's (slots offset by 100000 per copy) and the solid built again
  from them (CLI `sheet_double_bend_mirror`: a strip and its mirror joined
  to a panel's two ends by double bends, `1400 - 200 sqrt 2 + 50 pi`).
- **Cuts ending on a folded seam.** A developed cut (also the adapter's
  re-derivation of an ordinary cut) whose contour ends on the seam of a bend
  that is not developed, removing material on the panel's side only,
  shortens the seam to the stretch the panel's boundary keeps; the bend's
  boundary keeps the rest as a free edge (its chart is outside the cut's
  plane and does not change). A cut that leaves the boundary in more than
  one stretch along the seam still asks for the bend to be opened. CLI
  `sheet_cut_on_seam`.
- **The adapter and walls in a panel's plane.** The re-derivation reads a
  plane's material from the result's faces on its front surface; faces the
  sheet names as thickness walls of other domains (the ends of a box's side
  flanges in the plane of its end wall's outside) are skipped, so an
  ordinary cut on such a box keeps the sheet.
- **Corners of one feature on its input.** A corner round's or chamfer's
  corners are all found on the sheet before the feature, then each trims
  its panel: an earlier corner's trim renumbers the pieces of the curves a
  later corner names. A boundary reference to a piece prefers that piece
  to another piece that inherited its alias when it was split off.
- **Rounds past a short side.** A round whose tangent length exceeds one
  side of its corner, where the contour continues on an arc beyond that
  side (an earlier round), takes that side whole: the round's circle is
  tangent to the other side's line and to the arc's circle (the one
  solution touching the line within its side and the arc within its
  extent), the material between the contour and the round removed or added.
  CLI `sheet_corner_round_past`: `358 - (16 - 4 pi)` after a radius-4 round,
  then `+ 0.170772982484` for a radius-1 round below it.
- **Fold lines on the back surface.** A fold line may lie on the panel's
  front or back surface: across the thickness it is the same line. CLI
  `sheet_fold_back`: `800 + pi` either way.

### Implementation notes (mitcad#288)

- **Folds across holes and cut windows.** A fold line that crosses holes or
  cut windows leaves the bend's lines (the stationary panel's new boundary,
  the strip's two sides and the moving panel's new boundary) in stretches.
  Each stretch gets its own piece number of its generated curve, in the
  order of the axial coordinate (as a developed cut numbers its fragments),
  and each pair of stretches facing each other is a seam of its own over
  its part of the axial interval; the strip keeps the openings, so the
  window stays a window through the bend. The pairs must cover the same
  axial intervals (they come from one line through the same material).
  Unfold, Refold and the Flat Pattern develop such a bend as any other (the
  several seams between one panel and its bend close by construction). CLI
  `sheet_fold_window`: a 60 x 20 panel (`t = 2`, `r = 3`, `K = 0.3`) with
  a 10 x 4 window across the fold, `2320 + 6.4 pi` folded, `2320` and the
  window again developed; a window across one line only, `2360 + 7.2 pi +
  8/9` on either side; a thickness edit.
- **Folds across oblique edges (mitcad#1424).** The bend's strip of a Fold is
  the panel's material between the two tangent lines, so where the line
  crosses an edge at another angle than 90 degrees the strip ends on that
  edge, and its stationary and moving tangent lines end at different axial
  positions. Each seam covers the part of its line that has material (the
  stationary panel's new boundary pairs with the strip's first side, the
  strip's second side with the moving panel's), not the whole length of the
  line; a bend built from a rectangle (Flange, Hem, Bend) still has sides
  over its whole interval. The bend's `axial_interval` is the interval its
  strip's material covers. Each end of the line is classified from the
  material on the normal just past it (1e-5 mm): material on both sides of
  the line there is an end inside material (relief as before); otherwise
  material past the end within the bend's reach (beyond the stationary
  tangent line: the line drawn exactly from edge to edge of a trapezoid
  whose moving side widens, or whose stationary side widens into the
  strip) lets the strip, the moving panel and the stationary panel's cut
  run on past that end, bounded by the outline; with none, the bend ends
  at the end of the line. The relief no longer follows the panel's
  bounding box (a line ending on the outline of a panel rotated in its
  sketch asked for a relief that cut nothing). A seam whose sides still do
  not pair names the bend and the boundary curve of its strip where they
  part. CLI `sheet_fold_oblique`: a trapezoid folded across its slanted
  sides at 90 and 40 degrees (`2000 + 100 BA/9`), the line from edge to
  edge and past both edges, either side fixed, centred or from the line,
  the flat pattern its outline, opened and folded back.
- **Fold lines ending on relief notches (mitcad#4595).** A blank's bend
  lines end on its relief notches, and past such an end other walls of the
  blank often lie within the bend's reach (the next wall beyond a corner
  notch, a wall beside a slot). The strip, the moving panel and the
  stationary cut of an end that reaches the outline ran on over the whole
  panel, so those walls were cut into the bend. Now the bend runs on past
  the end only as far as the outline closes across it (the end's own
  oblique or kinked edges), its extent stopping halfway to where material
  comes into its reach again; where the material within reach runs on and
  meets material across the line's continuation first, the bend ends at
  the end of the line, torn from that material by a slit the tear
  clearance wide (as a Tear relief, mitcad#4052). The material past the
  bend's extent goes with the side it is joined to: the moving tool takes
  all of it and its regions that do not reach the bend's moving tangent
  line stay with the stationary panel; material joined to both sides around
  the end is refused in words. Unchanged when the bend runs on as the
  panel's (mitcad#1424). A line with no material of the panel on one side
  (along an edge of the face, such as the seam of two Face regions the bend
  lines divide) is refused naming the Bend Line and the missing side.
  `core/model/src/sheet/folded/fold_ends.rs`; CLI `sheet_fold_bend_ends`.
- **Flanges on edges with oblique sides (mitcad#1576).** A flange set back
  into its panel (Inside, Outside, Bend Line, the side tangent) cut the
  panel with a rectangle over the selected boundary only. Where a side met
  the boundary at less than 90 degrees, the panel's new boundary along the
  setback line was shorter than the bend ("one side of the seam ends at
  2.8868 mm and the other at 0.0000 mm" for a 60 degree side and Inside);
  at more than 90 degrees the cut left a sliver of the panel beside the
  bend's end, a step in the outline. An end of the whole boundary (no
  offset, no overhang) now follows the panel's outline from that end while
  it runs straight inward (a side, or a short side and the next one) to
  its crossing of the setback line: the cut reaches as far past the end as
  that outline does, so the side runs on to the line at its own angle, and
  the bend and its wall span the panel's new boundary along the line (the
  developed width is the panel's width there, not the boundary's). An
  outline that turns before the line (an arc, a joined boundary, a side
  parallel to the boundary) is cut as before. CLI `sheet_flange_oblique`:
  plates whose edge meets a side at 60, 75, 105 or 120 degrees at one end
  or both, a 3 mm square side before a side that narrows the plate, and a
  short side at more than 90 degrees before one; Inside, Outside and Bend
  Line each: volume `2 A + 4 pi w + 30 w` (t 2, r 3, a 15 mm wall; `A` the
  plate's area past the setback line, `w` its width there) and the flat
  pattern `A + (BA + 15) w` in one outline whose sides run straight.
- **A wall that keeps the edge's width (mitcad#6439).** With the flange's
  `keep_width` (the `.ipt` import's flanges) a side that leans outward from
  the edge's end, such as a chamfered corner's, widens the bend on the panel
  only: the wall keeps the edge's width, and the bend's end is the straight
  line in its strip from the panel's corner on the fixed tangent line to the
  wall's on the moving one (a trapezoid strip, as a Diagonal corner's,
  mitcad#3520). The panel's trim is the same with and without it. CLI
  `sheet_flange_beside_chamfer`; the reported part is
  `cli.ipt_sheet_flange_reported`.
- **Patterns of straight cuts with many copies.** A pattern whose copies
  are all of one straight sheet cut cuts the copies that keep clear of the
  bends' seams (the box of each copy's tool does not reach a seam's line on
  the front or the back surface) at once: one boolean of all their tools
  and one re-derivation of the domains, the result the same as cutting
  them one after another; the copies that reach a seam are cut one by one
  after them as before (an overlay where one crosses a bend). A vent
  pattern of 228 copies on a folded sheet took over a minute copy by copy
  and takes about ten seconds so. CLI `sheet_pattern_holes`: 60 copies of
  a 2 x 2 cut in a 60 x 40 panel, `4320`, a flange after them and a
  thickness edit.
- **The intersection check of many holes.** The check that a folded
  sheet's charts do not intersect compares every pair of faces whose boxes
  meet; the walls of hundreds of holes each meet their panel's caps, and
  the check took most of a minute. The charts with their holes filled (the
  interior loops that carry no port) hold all of the sheet's material, so
  where they do not intersect the sheet does not either: they are checked
  instead, and only where they intersect (material through a window) is
  the sheet itself checked (`geometry/src/sheet_chart.cpp`).
- **Walls kept apart by planes (mitcad#2444).** That check intersects
  every pair of faces of the solid whose boxes meet, and the charts' sides
  are ruled B-spline faces: on a plain 200 x 100 plate it took 90 to 95
  percent of each Flange preview (0.12 s for a flange on one edge, 0.37 s
  on three, 0.55 s for the fourth wall, in a debug build). Before it runs,
  each pair of the shell's material regions is looked at through its exact
  support function (the most of `m . x` over the region's material: exact
  for straight and circular sides, over the poles of the exact B-spline
  form for other curves; a bend along its outline at its inside and
  outside radius, exactly along straight chart sides, a curved side such
  as a relief's arc in 32 pieces each by its chart box): a plane among the
  shell's caps' planes, the planes of its straight sides, its bends' end
  and port planes, the global axes and the planes halfway between one of
  each region's (the bisecting plane of a corner, which separates its two
  bends and is no side's plane, as walls are cut normal to their surfaces)
  that has two regions no port joins more than four
  tolerances apart on its two sides, or two a port joins at most touching
  within the tolerance, shows that they cannot meet. When that is shown
  for every pair, the check could find nothing and is not run; otherwise
  it runs as before (in parallel, about three times as fast on the plate),
  so what is refused and kept is unchanged. A region on its own is the
  validity check's. With `MITCAD_LOG_TIMING` each construction says how its
  shells were found not to meet (`shells kept apart by planes 1, checked
  for collisions 0`), and names the first pair it could not show apart.
  On the reported plate, step by step as the panels send it (`mitcad-cli
  run --timings`), every shell is kept
  apart by planes and the Flange previews take, in a Linux debug build,
  before and after: one edge 153 and 42 ms, two edges 287 and 34 ms, three
  edges 410 and 49 ms, the fourth wall 607 and 64 ms, an edit's preview 622
  and 63 ms, the Flat Pattern 425 and 52 ms; the body is the same (volume,
  area, faces and edges). OK takes what the preview computed (under 1 ms in
  the model).
- **Only the walls planes do not keep apart are checked (mitcad#2536).** A
  folded box whose tabs go through slots of its base (the corrugated board
  folders) has a pair of regions no plane keeps
  apart once a tab is in, and every Fold after it then paid, by the
  construction's path, for the whole check: the sheet built with its holes filled, the self-interference
  check of all of it (up to 230 faces), which the tab then meets in the
  filled base; every region of it sewn on its own, checked and compared by
  booleans pair by pair, only to name the walls that met in a construction
  whose refusal was thrown away; and then the sheet itself built and
  checked whole. 1.7 to 7.8 s for each of the box's Folds, growing with
  each. Now the check looks at the faces of the regions not kept apart from
  the rest of their shell only (a tab and the base it goes through): a
  face of any other region is on its own side of a plane from every region
  of the shell, so it meets nothing, and two walls that meet are two of
  those regions, which are all the naming compares. The construction with
  the holes filled checks its shells and stops (it names nothing, and any
  collision there only means the sheet itself is checked), and is built
  only when the regions the check looks at hold 16 holes or more (a vent
  pattern; a few slots cost the check less than building the sheet a second
  time). The self-interference check no longer runs OCCT's validity check
  of the solid a second time. What is refused and kept is unchanged
  (geometry test `sheet tab through a window`: a tab through a window of
  the base, 2 mm clear, kept with one hole and with 17; across the base's
  material, refused naming the base and the tab's panel). With
  `MITCAD_LOG_TIMING` a construction says how many of its shells' regions
  were checked (`checked for collisions 1, 2 of 7 regions checked`) and
  marks the one with the holes filled (`Timing sheet chart shape (holes
  filled)`).
- **Regions are compared in convex pieces where their hulls overlap
  (mitcad#6782).** A plane keeps two regions apart only where it keeps their
  convex hulls apart, and a blank's base reaches round its neighbours: with
  one flap folded, the flap beside it still flat puts the folded one's bend
  inside the base's hull, and a tab through a slot is inside it for good.
  So the self-interference check still ran at all but one to three of each
  Standard Box's Folds and was most of a box's time. Two regions whose
  hulls overlap are now cut into convex pieces (`convex_pieces`: trapezoids
  between the levels of the outline's points, its holes left out of them,
  and each stretch of a curved side as a piece of its own), and planes are
  looked for between the pieces (`pieces_apart`) with the same distances:
  four tolerances, or touching within one where a port joins the two. When
  every piece of the one is kept from every piece of the other, the regions
  cannot meet and are not checked; a pair left over is checked as before, so
  what is refused and kept is unchanged. At no Fold of the FEFCO 0201, 0203,
  0421 and 0427 boxes is a region left to check. An outline over 600 points
  is taken with its holes filled, and more than 1024 pairs of pieces beside
  each other are left to the check. `SheetChartGeometry::regions_checked`
  says how many regions were checked (geometry tests `sheet tab through a
  window`, `sheet tab through a round window`, `sheet flap beside a
  tongue`); the CLI tests of those boxes (`sheet_board_box`,
  `sheet_board_0421`) fail when a Fold checks any.
- **Double bends in the Bend panel.** The panel's Bend Type (Bend, Double
  Bend) writes `port_mode: "double"` and Whole Face the `fixed` boundary;
  editing a double bend (the `.ipt` import's) loads both, so an edit keeps
  it a double bend. The angle of a double bend has no Flip (the jog turns
  towards the other face). UI test `tools/ui-sheet-double-bend-test.sh`.

### Implementation notes (mitcad#461)

Contour Flange, Convert to Sheet Metal and Perforate
([their API](../core/model-api/src/reference/sheet-metal.md#feature-definitions)),
built from the same charts, bends and trims as the features above, so their
sheets unfold, refold and have a Flat Pattern:

- **Contour Flange** (`sheet/folded/contour.rs`). The chain of sketch lines
  is the sheet's surface on the rules' reference side (the front for
  `front`, the back for `back`); the material lies on the chosen side. A
  corner turning towards the material has that surface outside the bend:
  the lines on both sides are set back from the corner by the outer
  setback `(r+t) tan(a/2)`; one turning away has it inside, set back by
  `r tan(a/2)` (`a` the turn). Each panel is the rectangle of its line's
  straight length by the width; each bend is built as a flange's bend
  with its tangent line on the panel's end. A line not longer than its
  setbacks, lines in one line and a turn of 180 degrees are refused. CLI
  `sheet_contour`: the chain (0,0)-(40,0)-(40,30)-(70,30), t=2, r=3,
  K=0.3, 50 wide: setbacks 3 and 5, straights 37, 22 and 25, `8400 + 400
  pi` folded, `8400 + 360 pi` developed, the material on the left, the
  width reversed, back rules, a thickness edit (`4300 + 175 pi`), one line,
  the refusals, a flange on its last panel, reopened. An arc of the chain
  between two lines, tangent to both (mitcad#5489), is the bend at their
  virtual sharp with the arc as its surface on the chain: inside radius the
  arc's (chain inside) or the arc's less the thickness (chain outside), the
  panels the lines as drawn; CLI `sheet_contour_arc` (`7000 + 550 pi`
  folded for a quarter arc of 10 between lines of 40 and 30, 50 wide,
  t=2). Its options
  (mitcad#3317): a centred wall (`side: center`) is built as the chain
  moved half the thickness to the left of travel (each line moved square
  to itself, the corners where the moved lines meet) with the material on
  its right, so the setbacks, bends and Flat Pattern follow from that
  surface as above; Two Sides (`width2`) and Symmetric move the panels'
  origin back along the width's way by the part beyond the sketch plane;
  every chain of the section (a line touching none of the chain before it
  starts the next) is published as a body of its own, `b<k>`, its panels
  and bends from slot `1000k`. CLI `sheet_contour_options`: the two-line
  L (0,0)-(40,0)-(40,30), `128 + 4 pi` per mm of width on Side 1, `120 + 4
  pi` on Side 2, `124 + 4 pi` centred, Two Sides 30 and 10, Symmetric 40,
  two chains, an own radius of 5 and a new component, each with its Flat
  Pattern, reopened; on the new component's body a Flange and an open Hem
  added in that component (mitcad#3430: the body's sheet state is owned
  by the component it went into, its rules read from the root).
- **Convert to Sheet Metal** (`sheet/folded/convert.rs`). The picked face
  is the first panel's front; outlines are read exactly from the body's
  edges (the sheet-domain adapter's curve reading). Without bends the
  body must be a plate of the rules' thickness: the sheet of the face must
  have the body's volume and centre of mass (within `1e-6` relative). With
  bends, the faces reached across the bend edges are panels with the
  rules' thickness behind them: a shell of that wall thickness keeps its
  walls, a solid becomes the sheet of its faces. A bend edge is the
  virtual sharp on the front, so both faces are cut back by the setback of
  the side the front is on (outer where the bend turns towards the
  material, inner otherwise); the face across is built where the bend puts
  it and must lie in that plane, its edge along the bend running the whole
  bend. The rules' thickness always governs: MitCad's sheet state has one
  thickness, its rules'; an import makes rules of the thickness its file
  measured. Every other edge between two panels is a rip (mitcad#1949):
  the panels are cut apart there with the corners of a flange on several
  edges (mitcad#1872): the bisecting plane of the two faces with half the
  corner gap (default the thickness) each way, or one face running on to
  the other's far surface (earlier or later in the order the faces are
  reached), cut normal to the sheet where the plane meets the surface that
  reaches further. The bends at a rip's ends end square where all their
  material clears that plane; the panel before such a bend is cut back to
  its tangent line beside it (a corner relief). A bend runs only as far
  as both faces reach its tangent lines, so a wall whose ends are not
  square to its bend (a vertical side wall on an inclined base) converts,
  running past the bend at one end and short of the edge's end at the
  other. All panels are placed first, from the faces as the body has
  them; then cut at the rips, then back to their bends' tangent lines;
  the bends are made last, between the cut panels. Not supported, each
  refused with the edge or face: loops of bends (leave an edge out of the
  bends to rip it open), curved faces, chamfers or rolled bends picked as
  bends, a rip that cuts a face away whole. CLI `sheet_convert`: a 40 x
  20 x 2 plate (1600, a 3 thick one refused), an L of 2 thick walls bent
  at its outer edge (`6000 + 200 pi`, radius 1: `6400 + 100 pi`), a solid
  block becoming a U channel (`3600 + 240 pi`, flat `30 (60 + 3.6 pi)`),
  then an L with a rip, the unconnected bend refused, reopened. CLI
  `sheet_convert_tray`: a level tray from a 60 x 40 x 20 box (walls `2 +
  sqrt 2` and bends `5 + sqrt 2` short of each corner, flat `4260 - 120
  sqrt 2 + 1.8 pi (160 - 8 sqrt 2)`), picked rips, the rip refusals, and
  an inclined tray (the base rising 6 over 60, vertical walls, a level
  rim) with its flat pattern. The panel is Convert to Sheet Metal in the
  Sheet Parts tab (`app/COMMANDS.md`); UI test
  `tools/ui-sheet-convert-test.sh`.
- **Formed bends** (`sheet/folded/convert/formed.rs`, mitcad#2962). A
  body whose flat faces are joined by cylindrical faces (an imported
  sheet-metal part comes in as such a solid) converts without bend
  edges when it is no plate of the picked face: from the picked face,
  every cylinder tangent to a panel along a straight edge of its axis'
  direction that leads on, tangent along another such edge, to one flat
  face is a bend, that face the next panel. The wall is measured between
  the front cylinder and the cylinder about the same axis on the
  material's side and must be the rules' thickness (refused naming the
  wall's thickness otherwise); the inside radius is the body's (the
  front's radius on a bend's inside, less the thickness on its outside),
  which an own bend radius and the rules' bend (a crease table) must
  give. Each face across a bend is built by the flange construction from
  its tangent line with setback 0 and must lie in the body's plane. The
  bend's strip runs along each tangent line as far as the face there does
  (mitcad#3830): where the two faces' edges have other lengths or are
  offset (a tray's corners, the walls running past the base), its ends
  join the edges' ends, straight in the development and helices on the
  bend, as a fold across oblique edges has them (mitcad#1424); where the
  body's bend ends otherwise (in oblique pieces, or cut across at a
  mitred corner), its strip is the body's bend faces as the kernel
  develops them, exactly, and coaxial pieces of a bend that a hole or
  cut-out across it splits are one bend with a stretch each (mitcad#4514),
  and where such a window runs on across whole panels, the faces in one
  plane its pieces lead to are pieces of one panel (mitcad#4602);
  a bend of
  180 degrees (a return fold) is the open hem of a flange. A hole or
  pocket inside a bend (an inner loop of its cylinders' faces) is cut
  through the bend square to the material, developed at the neutral
  radius, and faces beside the flat faces leaning at most 5 degrees off
  square are cut square along the picked side's edges, each with a
  warning (mitcad#3886). A sheet that is not the body otherwise names a
  face cut off square beside a flat face where it finds one (an end cut
  across a bend at a slant first, or a hole cut straight through a bend
  along one panel's normal and on into the next panel, whose walls there
  lean off square to it, mitcad#4602), else a bend whose cylinder is not
  its strip (a cut-out reaching its edges). Ends leaning more than 5
  degrees stay refused (decided in mitcad#4668 on GitHub #1562's leg,
  sawn on one plane 12.5 degrees off square across both flanges and the
  bend): a sheet's side faces are its charts' regions swept through the
  thickness (see Normal cuts), a cut with walls that are not normal is
  only a `Straight` overlay on the solid, which the Flat Pattern refuses,
  and cutting the end square would leave the sheet a wedge up to `t tan
  a` (0.22 `t` there) short of the body. Taking such ends would need
  sheets whose edge faces keep an angle through the thickness, on the
  panels and across the bends, and a Flat Pattern that develops them: a
  feature of its own, not a wider limit. CLI
  `sheet_convert_formed_trimmed` and `sheet_convert_formed_hem`, and
  `cli.sheet_convert_formed_1329_reported` on GitHub #1329's four
  parts, and `cli.sheet_convert_formed_1562_reported` on GitHub #1562's
  four (two convert; the two whose end or hole is cut at a slant are
  refused, naming the face). The sheet's volume and centre of mass
  must be the body's (`1e-6` relative), as a plate's, or, for a body
  whose faces are stored trimmed by approximated curves (edges with a
  tolerance), within the slack those edges leave, as the `.ipt` import
  measures a change (mitcad#235, mitcad#3830). The development is
  the rules' (K-factor or allowance) at that radius. Loops of formed
  bends and rips are refused. The plate refusal now calls the body's
  volume over the face's area what it is, an average and no wall
  thickness. CLI `sheet_convert_formed`: the L of `sheet_convert` with
  its outer corner rounded 5 and its inner 3, a hole and an end notch,
  picked outside and inside (`6000 + 125 pi`, flat `3000 + 52.5 pi`),
  an own radius, rules 3 thick and a missing inner round refused. CLI
  `sheet_convert_formed_channel`: a chain of two bends (the reported
  bracket's section, GitHub #824: a C channel 1.6 thick, inside radius
  1.6, K 0.47, holes through both flanges and a notch), picked inside and
  outside (`13171.2 - 66.321 pi`, both bends' signed angles alike, flat
  `8232 - 44.330625 pi`), rules 2 thick refused naming the 1.6 wall.
- **Perforate** (`sheet/folded/perforate.rs`). The holes are real: cut
  through the material as a developed cut with every bend open, so the
  body, the Flat Pattern, the DXF (`CUT_INNER` circles) and every measure
  have them, and later features work on the sheet with its holes. The
  grid lies in the chart of the stationary panel (default the lowest,
  as the Flat Pattern's) with the whole sheet developed, from the lower
  left corner of the developed material's box, `margin + d/2` in; a hole
  is kept on a panel, off every bend's strip, and `margin + d/2` or more
  from every boundary of the material and of the strips (seams between
  panels of one plane are inside the material). A sketch Outline is
  clipped to the flat faces it lies on and developed with those panels.
  The grid starts at the developed outline's lower left and the margin
  applies to its outer and inner loops. One trim and one solid
  take all holes; fields of thousands of holes are possible but each hole
  is part of the B-rep. CLI `sheet_perforate`: an L contour flange,
  staggered 33 holes (`9400 - 212.5 pi`), square 28 (`9400 - 150 pi`), the
  Flat Pattern (`4700 - 85 pi`), Unfold, a thickness edit, reopened.
  CLI `sheet_perforate_outline` checks the clipped field and the DXF holes.

### Implementation notes (mitcad#1378)

Hems past 180 degrees, for the `.f3d` rolled, teardrop, rope and double
hems:

- **Bends past half a turn.** A flange's signed angle may be anything
  short of a full turn (`BendMetrics::past_half_turn`); Bend and Fold keep
  the 180-degree limit. The bend's cylinder covers its angle (the
  geometry's chart check allows less than `2 pi`), its developed strip is
  the allowance `|angle| (r + K t)` as for any bend, its outer extent `X
  = r + t`, and its virtual sharps do not exist (`inner`, `outer`,
  `inside`, `outside` refused). Model points past 180 degrees map back to
  their chart coordinates (`chart_coordinates` goes on past `pi`).
- **A flange of its bend alone.** A straight length of 0 (within the
  tolerance) leaves no wall: the bend's moving tangent line is a free
  boundary (the strip's curve `41`), its record naming that line as its
  moving boundary. A rolled hem is such a flange of 270 degrees.
- **Hem forms.** `sheet_flange` with `hem` (`teardrop`, `rope`,
  `double`) works its bends and walls out from the gap, setback, radius
  and the hem's length (`flange_steps`, `hem_steps`; the formulas are in
  `reference/sheet-metal.md`). Bend `k` of the flange is its bend slot `k`, the wall
  after it its panel slot `k`; the next bend starts at that wall's far end
  (`51 + 100 k`), or at once on the bend's moving tangent line where no
  wall follows (the rope's two bends meet directly: a seam between two
  bends). The teardrop's angle has no closed form: it is the root of
  `(r (1 + cos a) - g) cos a = (L - (r + t)(1 + sin a)) sin a` on `(0, pi/2)`,
  found by bisection. Checked against the stored bodies of the `.f3d`
  reference hems (t 2.5, on a 17500 mm3 panel 100 wide): teardrop
  (r 2, gap 1, length 10) 20402.855, rope (the same sizes) 20561.79,
  double (r 1, gap 2, setback 1, length 10) 22784.292, rolled (r 3,
  270 degrees) 21131.913 mm3, which these formulas give to the stored
  digits.
- **Tests.** Model: `bends.rs` (`a_flange_bend_turns_past_half_a_turn_with_its_allowance`,
  `hem_forms_give_their_bends_and_walls`), `develop_tests.rs`
  (`chart_coordinates_go_on_past_half_a_turn`). Import: `import-sheet`
  `hems_past_half_a_turn_are_flanges_with_their_form`
  and the ctest `f3d.reference_hems` (the six reference hems parametric
  and verified).

### Implementation notes (mitcad#1383)

The Flange panel edits what the `.f3d` and `.ipt` imports give a flange:

- **Hem form.** Hem (None, Teardrop, Rope, Double; Flat, Open and Rolled
  since mitcad#2112) with Gap and a double
  hem's Setback reads and writes `hem`. With a hem the panel hides Angle
  and Measured and writes the length mode `outer_tangent` and an angle of
  180 degrees to the side of the loaded angle and Flip (the model takes
  only the angle's sign, and the import's angle is that 180 degrees).
- **Width.** Width (Whole Edge, Offsets from the Ends, From the Middle)
  replaces the Offsets from the Ends check: From the Middle reads and
  writes `width` (`before`, `after`, and `root` with Own Overhang Root),
  which the panel dropped before.
- **Choices.** Measured adds Outer Tangent Length (`outer_tangent`) and
  Position adds Tangent to Side (`side_tangent`), the imports' flanges'
  references, which an edit had replaced by the first choice. The Angle
  takes more than 180 degrees and the Length 0 (a rolled hem) as the
  model does; the model refuses what it cannot build.
- **Test.** `tools/ui-sheet-flange-hem-test.sh`: a teardrop hem loaded and
  kept by an edit, changed to rope in the panel, loaded and kept (the
  double hem in `tools/ui-sheet-hem-test.sh`), a flange of 90 degrees
  whose width from the middle
  passes the edge's ends (root 0, then 3), a rolled hem of 270 degrees
  and length 0; volumes as `cli.sheet_hem_forms` and
  `cli.sheet_flange_hem`, the saved definitions read back.

### Corner joints of a closing flange (mitcad#1410)

A flange whose wall closes against another wall of the same sheet (the
last side of a box section closed by welding) takes a corner joint,
`corner` (reference/sheet-metal.md, "Corner joints of a closing flange"). Its length
is then the closed section's inside dimension (length mode `inner`), and
the joint sets the wall's end from the thickness `t`:

- **Open** (`open`): the wall ends on the other wall's inner surface; the
  two walls meet only along the corner line, which a sheet body holds as
  it is (mitcad#1409). The inside dimension is exact.
- **Half Open** (`half_open`): the wall reaches `t / 2` further, over half
  of the other wall's end. Walls that touch over a face give no sound
  solid (OCCT's checker refuses it and booleans and fillets on it fail,
  mitcad#1409), so the flange cuts the other wall back by a seam of
  0.00001 mm (10 nm, `HALF_OPEN_SEAM`) where its wall lies over it. That
  seam is the only clearance: the smallest that is a gap at all, ten times
  the 1e-6 mm modelling tolerance (the contact check accepts walls
  0.0000005 mm apart and refuses them at 0.0000001 mm; gaps from
  0.000001 mm to 0.01 mm all gave a valid body, a cut through the corner
  and a hole). The inside dimension stays exact; the other wall's end is
  the flange's generated curves 60 to 63.
- The other wall is found by geometry: the flat wall normal to the
  flange's wall whose material lies under its last `t / 2` and whose end
  lies on its surface. None, or more than one, refuses the flange. The
  joint belongs on the wall that closes the section, added last.
- The list is open for further joints (flush, overlap).
- **Panel.** Corner (None, Open, Half Open) on the Flange panel, beside
  Hem (one or the other); with a corner Measured is hidden and the panel
  writes Inner Length. Tests: `cli.sheet_flange_corner` (Open and Half
  Open on a 1 mm sheet, 10 x 10 inside, Outside flanges by Inner Length:
  valid bodies, volumes, flat patterns with the walls at the strip's
  ends, a cut through the half open corner and a hole);
  `tools/ui-sheet-flange-corner-test.sh` and the ctest
  `app.ui-windows-sheet-corner` (the corner loaded and kept by an edit,
  Half Open chosen, saved and read back, None showing Measured).

### Implementation notes (mitcad#1442)

- **A second path names the feature that closes it.** A Fold (or a
  virtual-sharp Bend) whose moving side reaches its stationary panel
  another way too, through an earlier bend, is refused (no rigid fold can
  turn one half of that bend and keep the other). `branch()` in
  `sheet/folded/bends.rs` returns the path it found (`SecondPath`: the
  domains from the moving branch's start to the stationary panel); the
  refusal names the features of the bends on it (with none, of its panels
  besides the stationary one; never the feature being made) as the
  browser shows them, and says what to do instead: "This fold would also
  have to bend SheetFold1, whose bend joins both sides of the fold line.
  Fold here before SheetFold1, or make SheetFold1 with a separate line on
  each side." A feature that is not a fold is to be changed so that it
  does not join both sides; a Bend's refusal says to bend before it or to
  choose panels it does not join. The sheet's internal graph is no longer
  named.
- **Tests.** Model: the refusal's unit test in `bends.rs` (the path, the
  features on it, the messages). CLI `sheet_fold_loop`: a U-shaped panel
  (`3600`), a first fold across both arms (`3600 + 2 pi`) and a second
  fold between the arms, refused naming the first.

### Implementation notes (mitcad#1450)

- **Copies of sheet bodies** (`sheet/body_copy.rs`, called from the body
  branch of `features/pattern.rs::repeat`). A mirror's or pattern's copy of
  a valid sheet body (orthogonal transform) is a new
  sheet body whose state is the source's carried by the transform
  (`SheetState::transformed`): planar frames moved (a reflected frame's
  normal `x × y` points the other way, so the chart's
  `front_to_back_sign` is turned to keep the material's image), cylinders
  moved with their basis as given (the construction reads its handedness,
  `uv_sign` in `geometry/src/sheet_chart.cpp`; the development's stations
  are linear in it), ports and lineage unchanged (they are chart
  coordinates). The shape is the copy itself; its domains keep their
  identities (semantic selections are body plus domain, as after a split),
  and `pick::parse_face` reads `F6:inst1(...)` as the name inside.
- **Joining a copy.** With `combine` the copy's domains and curves are
  renamed as the pattern's (slots derived from the identity they replace,
  below; ports' tokens after the sheet's) and appended to the sheet; for
  each copy panel
  coplanar with a sheet panel (`planar_map`), the union of their regions
  decides: apart (as many regions), overlapping (less area than both:
  refused), or touching (fewer regions): the copy panel's regions are
  mapped into the sheet panel's chart, every reference to the copy panel
  (ports with their spans moved as the curves move, bends' boundaries,
  opened bends, lineage with the moved curves' generations) made to the
  sheet panel, and the panel united with them by `trim_with_lineage`, whose
  `rebind_ports` binds the ports to the united boundaries. The merged sheet
  is built again and compared with the generic join of the halves.
- **Fold ports on the moving panel.** A Fold's moving panel is a trimmed
  copy of the folded panel; the kernel may return a boundary it keeps
  running the other way (the union of a join returned such lines), so the
  ports the moving panel takes are bound again to its boundaries by
  position (`cut::rebind`) before the branch moves.
- **Tests.** CLI `sheet_mirror_body`, `sheet_mirror_body_join`;
  `pick_tests.rs` for the copies' face names.

### Implementation notes (mitcad#1462)

- **Stable slots of a joined copy.** A joined copy's domain and curve
  slots were numbered `100000 k + n` by their rank in sorted order, so an
  upstream edit that added or removed a domain renumbered the others and a
  later feature naming one of them pointed elsewhere. Each slot is now
  derived from the copy and the identity it replaces
  (`body_copy::slot`): the 64-bit FNV-1a hash of `<copy key>/<identity>`
  (`F3.b0/1/F5.p0`; the key `copy_key` is the source body, the inner
  patterns' `feature:index` steps of a pattern of patterns, and the
  element's index), its two halves xor-ed to 32 bits and placed at 100000
  or above (the pattern's own low slots, a united seam's curves, are never
  met). A slot taken already (by a copy joined before, or a clash) gives
  the next free one, in the sorted order of the copy's identities.
- **Change overlays on copies.** `SheetOverlayKind::Change` holds an
  optional `source`, the body the fillet or chamfer changed, when it is not
  the sheet's own; `body_copy::image` sets it, so `cut::with_overlays`
  reads the change from the body it was made on and moves it by the
  overlay's placement (the copy's transform after any before). A sheet
  with such an overlay is copied as a new body and joined like any other.
- **Patterns of patterns of bodies** (`repeat_body_places` and its
  `combine_any` twin). The copy's sheet is the sheet the body had before
  the inner pattern (`body_copy::source_before`: the `Set` state of the
  last result before it that set the body, carried by the rigid moves
  (`SheetChange::Transform`) since; none after ordinary
  modelling), carried by the element's transform after the place's steps.
  With `combine` a copy that touches its body is joined to the body's
  current sheet; one that does not is a sheet of its own.
- **`combine_any`** (`join_any_sheets`). `join_any` also names the bodies
  a copy reached. A copy of a sheet that touches one sheet, whole, is
  joined to it as with `combine` (any sheet of the pattern: the original,
  a copy that stayed a body of its own); the sheets of the bodies the
  copies may join are kept as the joins leave them.
- **Warnings instead of silent invalid sheets.** A scaled copy (scaling
  changes the thickness) stays an ordinary solid, `the scaled copies of
  sheet F3.b0 are not sheet metal bodies`; a join that makes a sheet an
  ordinary solid (a scaled copy joined to it, one copy joining several
  bodies at once, a copy partly apart, a copy that is not a sheet) warns
  `F3.b0 is no longer a sheet metal body: <why>`. These are collected and
  settled when the joined bodies are final (`body_copy::settle`): a body
  the adapter re-derives (`rederive::rederive_joined`, what `adapt` would
  do; flat material joined in a panel's plane) is a sheet and no warning
  is given; the others are warned about and invalidated as before
  (`complete_changes`, the adapter).
- **Tests.** CLI `sheet_copy_stable_slots`, `sheet_copy_overlay`,
  `sheet_copy_scaled`, `sheet_copy_patterns`, `sheet_copy_join_any` (see
  the [API section](../core/model-api/src/reference/solid-features.md#mirrors-and-patterns-of-sheet-metal-bodies));
  the slots and the overlay's `source` in `body_copy.rs`'s unit tests.

### Implementation notes (mitcad#1558)

- **Bends across the mirror plane.** `body_copy::joined` united only
  coplanar panels, so a bend that crosses the mirror plane and its image
  stayed two bend domains whose end walls met in the plane, and the
  construction failed ("sheet chart produced an empty material solid").
  The merge now goes over every copy chart: `chart_map` gives the copy
  chart's map into a sheet chart, `planar_map` for panels (and for bends
  opened flat), `cylinder_map` for folded bends whose records agree
  (angle, radius, K, allowance): one axis within the modelling tolerance,
  the same radii, angle and material side, and the same arc (`u` kept) or
  that arc run back (`u -> BA - u`); `v` moves along the axis, reversed
  where the axes are opposite (a mirror across the axis). The union then
  decides as for panels. `redirect` takes any domain: a bend's seams are
  moved into the target bend's axial coordinate (each seam's axial map and
  interval by the affine map that takes its ends on the copy bend to the
  mapped `v`), the copy's bend record is dropped and the target's axial
  interval covers both, an open state goes with the bend.
- **Seams side by side.** The planar union keeps collinear edges split
  (`SimplifyResult(false, true)` in `sheet_trim.cpp`), so along a united
  tangent line the sheet's and the copy's stretches stay two boundary
  pieces, each with its own seam to the bend; the construction pairs each
  and joins them at their common vertex. Where a union does return them
  as one piece, its rebinding (one curve only) leaves the other seam on a
  piece that is gone: `reseat` binds such sides again by position.
- **Combine.** `features/combine.rs` gives a join of sheets to
  `body_copy::combined`: every body a valid sheet (its own component), each
  tool merged in order by `joined` (the generic union so far and the tool
  as the halves' join; a tool's own fillet or chamfer overlay reads its
  change from the tool). A refusal keeps the generic join and gives
  `body_copy::not_combined`: the adapter's re-derivation
  (`rederive_joined`), else an invalid sheet naming the reason, where
  before the adapter's "material added" said nothing of it.
- **Tests.** CLI `sheet_mirror_bend_join`;
  the bend charts' maps in `body_copy.rs`'s unit tests.

### A flange's profile sketch (mitcad#1648)

A Flange may draw its wall with a sketch instead of the rectangle of its
length and width (GitHub mitcad/Mitcad#237): `profile` names a sketch
before the flange whose closed region on the bend line is the wall's
outline (reference/sheet-metal.md, "A flange's profile sketch").

- **The sketch's frame.** The wall's chart has `x` along the wall from the
  bend's moving tangent line and `y` along the boundary from where the
  bend starts. The profile is read in a frame of its own, independent of
  the bend's span: origin on the moving tangent line at the middle of the
  boundary, `x` along the line against the canonical axial direction `e`,
  `y` along the wall (`flange_profile_frame`). Its normal is the chart's,
  so sketch `(x, y)` is chart `(y, L/2 - start - x)`, a quarter turn, for
  a boundary `L` long and a bend starting `start` along it
  (`ProfileWall::chart`). The 2D outline is what counts: a sketch whose
  plane no longer lies on the wall (an angle edited since) still gives the
  same wall, and the flange warns.
- **The wall.** The region with a straight side on the sketch's `x` axis
  and material above it; that side (one or more lines in a row) becomes
  the generated curve 53, the bend's moving port, as the rectangular
  wall's root, and the rest keeps the sketch's curve names. The side's
  ends give the bend's span and so the offsets (`start = L/2 - x1`, `end =
  L/2 + x0`) with their reliefs; the outline's reach past the boundary's
  ends is an overhang beside the bend (one bend and its wall). The ends of
  a whole boundary keep the profile's span: the outline's following of
  oblique panel sides (mitcad#1576) is left to the profile. A region across
  the line, none or several on it, a side in pieces or past the boundary's
  ends are refused in words.
- **Making it.** `sheet_flange_profile` reads the flange's definition on a
  copy of the document (its values may be expressions), computes the frame
  against the sheet at the marker, and adds a hidden `flange_wall`
  construction plane and a sketch on it with the rectangle of the current
  length and width, its corners on the bend line fixed (one undo step); a
  width from the middle past the boundary's ends gives the outline
  `wall_region` builds instead (mitcad#5465, `flange_profile_layout`: the
  side on the bend line over the bend's span, each overhang's step at the
  root and its reach past the end up to the wall's length, 8 or 6 lines,
  its far side at the wall length dimensioned from the bend line), so the
  profile as it opens gives the flange as it was; for
  a definition with a profile it puts that profile's plane back onto the
  wall (a fixed plane becomes a `flange_wall` plane). The Flange panel's
  Edit Profile runs it and opens the sketch while the panel waits
  (app/COMMANDS.md, "Flange").
- **Following the wall** (mitcad#1776, GitHub mitcad/Mitcad#310). A
  `flange_wall` plane (`sheet/folded/profile_plane.rs`) is the wall's
  sketch frame of the first flange whose `profile` is a sketch on it,
  worked out at every recompute from the sheet before the plane and the
  flange's boundary, angle, radius and position; until a flange names such
  a sketch it is its stored frame. The plane comes before the flange, so it
  reads the flange's definition, not its result: the read
  `Read::WallFlange` (the flange's uid and definition fingerprint) makes
  the cache, the resume after appended features and the result store
  evaluate it again when the flange changes or comes to name the sketch.
  A design opened with a profile on a fixed plane of its own (no other
  feature refers to it, no links, not flipped) gets the `flange_wall`
  plane with the same frame (`DocState::settle_flange_profiles`). The
  warning that the sketch no longer lies on its wall stays for a sketch on
  any other plane.
- **Tests.** `sheet_profile_tests.rs` (the mock kernel, which trims no
  sheet domains: the sketch made on the wall with its rectangle, one undo
  step, a side slanted 10 degrees by an angle dimension to the bend line,
  the flange naming its profile, saved and reopened, a profile across the
  bend line refused without ids, offsets refused, the plane moved back for
  another angle and refused for a sketch on no fixed plane of its own; the
  plane following the wall after the Face is narrowed and the angle
  changed, within 1e-6 mm of a profile made anew there; an earlier
  design's fixed plane made a flange-wall plane when opened, or on Edit
  Profile when another sketch shares it; a width from the middle past the
  edge drawn with its overhangs, one overhang with the width's own root, a
  width within the edge as its rectangle);
  CLI `cli.sheet_flange_profile` (volumes and Flat Pattern areas of the
  rectangular and the tapered wall, the Face narrowed and the angle changed
  without a warning, the warning for a profile on the XY plane; a width
  past the edge whose fresh profile keeps its volume and Flat Pattern);
  `tools/ui-sheet-flange-profile-test.sh` and the ctest
  `app.ui-windows-sheet-flange-profile`.

### A flange on several edges (mitcad#1872)

One Flange may take several straight edges connected at their ends
(GitHub mitcad/Mitcad#337: flanges on adjoining edges of a vertical and
an inclined face, refused one at a time because their walls passed
through each other). `boundaries` follow `boundary`; edge `k` makes bend
and wall slot `k` with curves from `100 k` (reference/sheet-metal.md, "A flange on
several edges"). `sheet/folded/flange_edges.rs`:

- **Corners.** Two edges meet where an end of each coincides, or where
  the two ends lie on the two tangent lines of one bend at the same axial
  place (the sides of two faces that a bend joins). Connected edges make
  a chain or loop; edges that meet none of the others (mitcad#4051) make
  groups of their own, each with its walls and its free ends as a single
  flange's (`apart` picks the refusal's advice for walls of two groups
  that run into each other); more than two edges at one corner are
  refused in words, the edges' walls and the corner as places. The flange's own
  geometry for each edge (its port frame and the wall's plane from the
  construction at the edge's start) is worked out on the input sheet, so
  the corners do not depend on the order the edges are built in.
- **Edges in one line** (mitcad#5746, `runs`). Two picked edges next to
  each other in a loop of one face, the second starting where the first
  ends and running on in its line (a straight side split in two, as by a
  Face joined in the face's plane whose side continues the face's), are no
  corner: they are one edge of the flange, its port frame from the run's
  start to its end (`edge_frame`), one bend and one wall along all of it,
  as a flange with `run` (mitcad#2117), no miter, no corner gap and no
  recorded gap between them. The run takes the slot of its edge first in
  the list (the `sheet_flange_corners` query names it by that index too;
  `corner_miters` are read by run, one between two edges of a run left
  out). Edges in one line on two faces (a seam between them) still meet at
  a corner mitred as before.
- **Miters as half-spaces.** A corner gives each of its two flanges a
  half-space (`Keep`) its material keeps to. Bisect: the plane through
  the point where the walls' mid-thickness root lines come closest,
  normal to `u_i - u_j` (the edges' directions away from the corner),
  `g / 2` off it on each side. A wall running past: the passing wall up
  to the other wall's far surface, the other wall `g` short of the
  passing wall's near surface; both bends keep the bisecting half-space,
  the cut-back one the near-surface one as well.
- **Existing flanges** (mitcad#1877, `existing_walls`). A free end that
  lies at an end of a bend's tangent line, on either side, meets what
  lies across the bend: a wall of another flange (the end where that
  flange's bend starts, or across a bend from a flange's wall) keeps the
  end `g` short of its near surface (the existing wall runs past); a
  flange on the panel across whose bend ends across from the end (its
  stationary tangent line's end, in the middle of the thickness, on the
  other tangent line of the bend across, at most its setback away on the
  side of its wall, where its trim cut the bend across back) keeps it
  `g` short of that flange's wall: of its near surface at an angle, and
  where the walls lie in one plane (or touch face to face) of the plane
  square to its edge through the farthest its wall's chart and its bend
  reach towards the end (a gap of 0 refused). Only the new flange keeps
  to these; the existing ones are never cut.
- **Normal cuts.** A sheet's side faces are normal to its surfaces (the
  chart's region is swept through the thickness), so a true bisecting
  cut of two walls at an angle, oblique through the thickness, is not a
  sheet. Each wall is cut on the straight line where the half-space's
  plane meets whichever of its two surfaces reaches further (a half-plane
  of its chart); each bend ends square where its whole cross-section
  (radii `r` to `r + t` over its angle, `bend_limit`) clears the plane.
  Walls in one plane (both flanges turned to the inside of the bend
  between their faces) are cut exactly on the bisecting line; walls at an
  angle meet, at a gap of 0, along one line (an open corner, mitcad#1409);
  the gap is exact where they come closest.
- **Face and wall.** The bend covers the edge between its limits; the
  face is cut back to the tangent line over the bend and, past a
  shortened end, on to the edge's end (curves `70 + 100 k` at the start,
  `80 + 100 k` at the end), through a bend there by the developed cut
  (`cut_back`, whose tool curves now take a slot). The wall is the
  rectangle of its length over the bend, run on past a mitred end (also
  past the edge's end, up to its length plus the bend's radius, two
  thicknesses and the gap) and clipped by its half-planes; its root over
  the bend is the port `53`, the root beyond the bend free (`55`, `56`),
  the miters `58` and `59`. A free end follows the face's side as a whole
  edge does (mitcad#1576). Unfold and the Flat Pattern develop the walls
  as charts, so the gaps stay.
- **Limits.** Profile, the hem forms other than Flat and Open, corner joint, offsets and width belong to a
  single plain flange and are refused with several edges or a corner
  gap, as are At Edge (no material to cut back at a corner; hems of those
  two forms take it, their bends running to the corner) and a length
  with no wall; a pattern copy joined to the sheet does not repeat a
  flange on several edges. Walls that still meet are refused by the
  construction naming the flanges, with the advice to widen the gap or
  change the angle, length or position.
- **Places** (mitcad#1877). Each end's rule keeps the places of its
  corner: the side faces the two edges were picked by (`wall_name`, as
  the input sheet has them), an existing flange's wall's front face, the
  corner's point. The refusals at a corner (in `corner_rules`,
  `edge_flange`, `wall_polygon`) carry them as a `FeatureError`'s places,
  in the input body (`flange_edges` puts them there); a refusal of the
  construction that names meeting walls (`panel F6 slot 1`, read by
  `walls_named` before `name_walls` names them) gets, through
  `publish_placed`, each wall's place (one of this flange's walls: its
  edge's side face; another's: its front face) and the places of the
  corner whose rule names them all. The panel paints them on hover.
- **Per-corner Miter in the panel** (mitcad#1877). The Flange panel's
  Corners rows each pick a corner (an edge or a vertex there); the
  `sheet_flange_corners` query (`edge_corners`: the corners of the edges
  by the same `corners` rule, with the middle of the two ends) maps the
  pick to the nearest corner's two edges, written as `corner_miters`. An
  edit's rows keep their two edges until a corner is picked.
- **Tests.** CLI `cli.sheet_flange_edges` (a 40 x 30 box, three edges,
  Inside and Outside at gaps 0 and 1, turned down, the earlier edge
  running past, one corner's own miter, Flat Pattern areas, refusals) and
  `cli.sheet_flange_edges_bend` (the sides of a face and of an inclined
  wall that a 45-degree bend joins, walls in one plane mitred on the
  bend's bisecting line at gaps 1 and 2, the edges in either order; gap 0
  and a wall running past refused); `cli.sheet_flange_edges_existing`
  (mitcad#1877: a flange on an inclined wall's side meeting a plain
  flange on the face's side across the bend, walls in one plane, the
  volume and the 1 mm gap measured, the existing wall uncut, gap 0
  refused, `sheet_flange_corners`); the mock kernel's
  `sheet_edges_tests.rs` (the definition saved and reopened, the gap a
  parameter, refusals before any geometry, the places of a corner
  refusal, the corners found); the UI
  `tools/ui-sheet-flange-edges-test.sh` and the ctest
  `app.ui-windows-sheet-flange-edges`.

### The Hem command (mitcad#2112)

A hem in one step: **Hem** (Sheet Metal, Create, after Flange) folds a
straight edge back on itself in a form and its sizes, and makes a
`sheet_flange` with `hem`, which Flange edits too.

- **Forms in the model.** `hem.form` adds `flat` (an optional gap, 0.1
  times the thickness by default), `open` (its gap) and `rolled` (its
  angle, past 180 degrees and short of a full turn, and an optional
  radius). Flat and open are one bend of 180 degrees whose inside radius is
  half the gap and a wall back over the panel to the length from the
  outer tangent plane; rolled is one bend of its angle and no wall
  (`hem_steps`, `folded_back`). They give the same bends and walls as the
  flanges the imports made of these hems before (a flange of 180 degrees
  of half the gap; a flange of the rolled angle with a length of 0), so
  the imported bodies do not change; the imports now write the forms
  (a rolled hem of 180 degrees or less stays the plain flange), and an
  edit shows the hem. The flange's own radius is not used by these forms.
- **Refusals.** A hem's refusal (these forms' and the teardrop's, rope's
  and double's) is a failure in words whose place is the wall of the
  hem's edge in the input sheet, painted on hover (`hem_refusal`): a gap
  of 0, a length short of the bend's outer radius, a rolled angle out of
  its range or a radius of 0, a gap the teardrop's or rope's radius cannot
  make, an edge that is not straight.
- **Command.** Hem's panel: Edge (a straight edge or side face of one
  sheet), Form (Flat, Open, Teardrop, Rolled, Rope, Double; Flat by
  default), Length (not for Rolled) with a handle on the view from the
  side plane through the edge (Tangent to Side), Own Gap and Gap (Flat:
  off, the default gap; Open, Teardrop, Rope, Double: the Gap), Own Bend
  Radius and Bend Radius (Rolled, Teardrop, Rope, Double; off: the rules'
  radius; Rolled writes it into `hem.radius`), Angle (Rolled, 270 degrees
  by default), Setback (Double), Flip (the side it folds to), Position (At
  Edge, Tangent to Side; Tangent to Side by default), Width as Flange's,
  and Own Bend Relief. The length is measured from the outer tangent
  (`outer_tangent`) and the angle is 180 degrees to the side of Flip.
  Hem is registered before Flange with `canEdit`: a flange with a hem on
  one edge, at the edge or tangent to the side, without profile or corner,
  opens in Hem (double-click, Edit Feature); Flange edits the others and
  offers the six forms in its Hem choice (Flat, Open and Rolled after the
  earlier ones; with Rolled its Angle is the bend's and its Length hidden).
  The sheet process profiles offer Hem for metal (`sheet.hem`,
  `process.rs`).
- **Several edges (mitcad#7348).** Flat and Open go on several edges, and
  beside a hem that is there: at an outside corner of one face both bends run
  on to where their tangent lines cross and only the legs are cut on the
  bisecting plane, so a leg's root covers its bend in part and the rest of
  the bend's moving line is free (`flange_hems.rs`). A standing hem's leg is
  cut only where the new one, square, would lie on it. The other forms go on
  one edge. CLI `sheet_hems_meet`.
- **Tests.** Model: `bends.rs`
  (`flat_open_and_rolled_hems_are_the_imports_flanges`: the steps equal
  the imports' flanges', the default gap, the refusals, the forms read
  back, the slots), `process.rs` (Hem metal's). OCCT: CLI
  `sheet_hem_forms` (the open, flat and rolled hems and the flanges the
  imports made of them give the same volumes, bends and flat areas on the
  35 x 20 panel; an edit through all six forms; refusals; the Double hem
  unfolded, its flat volume, and refolded). Import:
  `import-sheet` `an_open_hem_is_the_flanges_open_hem` and
  `hems_past_half_a_turn_are_flanges_with_their_form`. UI:
  `tools/ui-sheet-hem-test.sh` with the ctests `app.ui-windows-sheet-hem`
  and `app.ui-macos-sheet-hem` (all `tools/ui-scripts/sheet-hem.mitcad-ui`:
  a Flat hem made on a side face, changed to Open, Rolled and Double by
  Edit Feature, the volumes, the Double hem loaded and kept by an edit, an
  Open hem on two edges that meet), and
  `tools/ui-sheet-flange-hem-test.sh` (Flange's Hem makes a teardrop,
  which then opens in Hem).

### Implementation notes (mitcad#2435)

Convert to Sheet Metal of cylindrical and conical faces, and their Flat
Patterns (`sheet/folded/curved.rs`):

- **Curved panels.** A picked face stored as a cylinder or a cone becomes
  panel slot 0 of a sheet of its own. A cylinder's chart is the existing
  `SheetEmbedding::Cylinder` on a panel domain (`u` the angle times the
  neutral radius, `v` along the axis); a cone's is the new
  `SheetEmbedding::Cone` (`ConeEmbedding`): the development of the neutral
  cone about its apex, chart `(x, y)` at `hypot(x, y)` from the apex along
  the generator and the developed angle `atan2(y, x)`, which is that angle
  over `sin(half_angle)` about the axis; `neutral_depth` (K t) from the
  inner surface. The chart is the cutting blank: its lengths are the
  neutral surface's. The neutral surface follows the rules' K-factor (0.5
  for kerf-bend rules); measured fold allowances, deductions and crease
  tables are refused for a rolled face, as they do not describe rolling.
- **Reading the faces.** Every face of the body on the picked face's
  cylinder or cone belongs to the panel: the reported neck, extruded from a
  loft's round end, is a cylinder split into four faces by the loft's side
  edges, and stored as splines. `Kernel::sheet_face_development`
  (`geometry/src/sheet_develop.cpp`) takes the faces on one surface as
  `face_geometry` recognises it (stored so, or as a spline, extrusion or
  revolution within 1e-6 mm of it) and develops their edges from their 3D
  curves: the angle round the axis runs on continuously along each wire (a
  seam edge is met at both ends of the turn), the faces are turned by whole
  turns to meet at their shared edges, and where they meet again round the
  axis they stay apart (that is the seam of a closed panel). A generator
  (one angle all along) is a line and a circle round the axis (one height on
  a cylinder, one distance from the apex on a cone) a line or an arc about
  the apex, from their exact ends; other edges are cubic B-splines through
  their exact development within 1e-8 mm (as an emboss wraps onto a cone,
  mitcad#473), one for each span where the edge's curve is twice
  continuous (a spline's knots of lower continuity change its speed, which
  no cubic through evenly spaced points follows). Faces stored as splines
  are each recognised on their own (the body's faces are read with
  `Kernel::recognised_face_geometries`), so pieces of one surface are gathered
  within 1e-4 mm of the picked face's axis and radius and checked by their
  points within 1e-5 mm of its surface. The faces' developments are united where they share edges.
  The chart starts at the least angle; the material side is read from the
  picked face's normal. Faces running to a cone's apex, not joined, or on
  several surfaces are refused.
- **Construction.** `geometry/src/sheet_chart.cpp` builds a cone panel's
  caps on two cones moved along their normals (the same parameters at the
  same generator point), its parameter curves and both rails cubic
  B-splines through the exact images at the same parameters (so the walls
  pair the rails pole by pole), refined until within a quarter of the
  tolerance, each boundary read at its own parameter (a line's length, an
  arc's angle; never a rational spline's, whose speed changes at its knots); the chart's `(x, y)` turns against the caps' `(angle,
  distance)`, so its loops are reversed there. Ports never join a cone
  panel.
- **Closed faces and seams.** A face (or the faces) once round its axis is
  opened at its seam edge (or where the faces meet again): a strip `corner_gap` wide (default the thickness, above 0),
  half each side of the seam, of constant width along the seam's generator
  (parallel lines in the development), is left out, and a cylinder's chart
  is rebased to start at 0 (its angle must stay under a turn).
- **Plate check.** The sheet of the whole face (a closed face in two halves,
  each less than a turn) must have the body's volume and centre of mass.
  Where it has not, the body is still a plate when every other face lies on
  the surface the thickness behind the face or is a wall meeting both: then
  walls not normal to the material (a hole drilled along one direction)
  are cut normal to it, as the blank cuts them, and the feature warns by
  how much the sheet differs from the body. Anything else is refused as no
  plate (a solid, or a body of several surfaces such as a whole
  transition: shell it and split the developable part off first).
- **Faces that cannot lie flat.** A face that is no plane, cylinder or cone
  is refused naming it. `Kernel::face_bending` gives the largest Gaussian
  curvature over a grid of points inside the face: above `1e-6 / size^2` the
  face bends two ways and the refusal says the material would have to
  stretch (with the curvature as a radius) and to form the part another way
  or design it of developable pieces; below, the face is a spline that may
  lie flat but is no surface the sheet develops yet. The reported
  transition (a loft from a 250 x 80 rectangle to a circle of 75, 100 high,
  a neck of 30 on it) has twisted spline sides bending two ways (Gaussian
  curvature up to 1/(66.7 mm)^2 on the broad sides, 1/(231.9 mm)^2 on the
  narrow ones): each is refused naming it. Its neck is the part that
  develops exactly: shelled 2 inside and split off above the loft, its four
  faces convert into one blank.
- **Flat Pattern.** `curved::developed` lays the curved panel's chart in the
  plane touching its front at the chart's first boundary point (the chart
  is the development already, so the outline, area and DXF come from it
  unchanged). A curved panel among other walls is not developed.
- **Not yet** (follow-ups, beyond the ticket's Wanted): bends, rips and
  flanges joining a curved panel, panels on several surfaces in one sheet
  (planes and cones of a transition joined), ordinary features on a curved
  sheet (its sheet meaning is lost with a reason; make holes before
  converting), choosing where a closed panel's seam lies, Unfold.
- **Tests.** Model: `curved_tests.rs` (a cone's chart and its inverse,
  rebasing, the back surface, the tangent plane). OCCT: `geometry.sheet_curved`
  (conical panels of K 0.5 and 0.3 against `t (A + d cot(a) phi (rho2 -
  rho1))`, a cylindrical panel, a cone's and a cylinder's face developed,
  curvatures), CLI `sheet_convert_curved` (a tube and a frustum, open and
  closed, with K 0.5 and 0.3: folded volumes and blank areas against the
  analytic ones, DXFs; a hole developed; a sphere and a solid cylinder
  refused).

### Mitred elbows and eccentric cones (mitcad#2491)

Duct work: the gores of a mitred elbow and eccentric (oblique) cones and
frusta, added to mitcad#2435's cylinders and cones.

- **Oblique cuts at the neutral surface.** An edge of the faces that is no
  generator and no circle round the axis, whose face across it is a plane
  meeting the generators (the sine of its angle to them at least 1e-3), is
  developed where that plane meets the neutral surface: each point moved
  along its generator to the plane (`on_wall` in
  `geometry/src/sheet_develop.cpp`), and a generator that ends at such an
  edge's vertex ends there too. A gore of neutral radius `r` cut at the
  angle `a` then keeps the known stretch-out: the cut `r tan(a) cos(s / r)`
  off a straight line at the developed length `s` from the heel, not the
  front's radius (mitcad#2435 projected every edge of the front along the
  normals; circles and generators, and edges along other walls such as a
  drilled hole's, still are, so mitcad#2435's blanks are unchanged). Each
  gore converts as a body of its own: an elbow modelled as one body is
  split into its gores at its mitre joints (mitcad#2559, the next
  section). The gores' cut walls are not normal to the
  material: the sheet cuts them normal to it, with mitcad#2435's warning.
- **Eccentric cones.** A face that is no plane, cylinder or cone (a ruled
  spline, a loft between two circles) is tried as an oblique cone
  (`oblique_of`): the straight lines along one of its parameters meet at
  one point (least squares, each within 1e-5 mm of it), their directions
  from it lie on a quadric cone (the least eigenvector of their moments),
  and that cone's circular section (a cyclic plane, the one most square to
  the generators, halfway along the face) is its circle; a grid of the
  face's points lies within 1e-5 mm of the cone so found. Twisted ruled
  surfaces and lofts that bend two ways are refused as before, naming the
  face.
- **The oblique chart.** `SheetEmbedding::ObliqueCone`
  (`ObliqueConeEmbedding` in `core/model-base/src/sheet_oblique_cone.rs`,
  `geometry::ObliqueConeEmbedding` and `detail::ObliqueDevelopment` in
  `geometry/src/sheet_oblique_cone.{hpp,cpp}`): the front cone (its apex,
  its circle, the angle round the circle from `radial_start`) and the
  neutral depth. The neutral surface, the cone moved `d` along its normals
  `n`, is developable but no cone: `N(theta, rho) = apex + d n(theta) + rho
  g(theta)`, `g` the unit generator. It develops as `chart(theta, rho) =
  base(theta) + rho (cos phi, sin phi)` with `phi' = |g'|` and `base' = -d
  (n . g'') / |g'| (-sin phi, cos phi)`, `base(0) = d c(0) (1, 0)`, `c = -(n
  . g'') / |g'|^2` (on a cone of revolution `base` is `d cot(half angle)`
  along the generator, the neutral apex, and the chart is mitcad#2435's).
  Model and kernel integrate it the same way: the classical Runge-Kutta
  rule from angle 0 at steps of a turn over 4096 (the kernel keeps the
  nodes, the model integrates when it reads the chart). A chart point is
  read back by its generator: the angle where the point lies on the
  generator's developed line (Newton's steps in a bracket from the
  developed angle). The frame of the generator at an angle (`frame`: the
  isometry from the generator along x from `base - d c` to the chart) is
  the identity at 0 and a turn about the origin on a cone of revolution;
  rebasing the chart to start at another angle maps it by that frame's
  inverse.
- **Construction.** The caps are B-spline surfaces in (angle, distance
  along the generator), of degree 3 through the exact surface points at
  evenly spaced angles (more until within a sixteenth of the tolerance)
  and of degree 1 along the generators; the boundaries are fitted on them
  as on a cone (`cone_rails`). The chart turns against (angle, distance);
  the caps' own normals are read against the cone's outward one.
- **Plate check, seam and Flat Pattern.** The kernel reports whether the
  body is a plate behind the face (`SheetFaceDevelopment::plate`): every
  other face at the thickness behind it along the cone's normals (its
  points' feet on the generators found by Newton's steps, within 1e-4 mm)
  or a wall meeting the face and such a back. A closed face is checked in
  two halves cut along the generator halfway round its developed angle
  and opened at its seam by the same strips as a cone's, in the frames of
  the seam's generator at both ends of the turn. The Flat Pattern lays the
  chart in the plane touching the front at its first boundary point, along
  and across the generator there.
- **Tests.** OCCT: `geometry.sheet_mitred_oblique` (the three gores of a
  90-degree elbow of centre-line radius 60, cut at 22.5 degrees, one of
  them turned into its place: both seams' lengths, the stretch-out at 63
  generators, the heel and the throat within 1e-6 mm; an eccentric frustum
  from a circle of 60 to one of 30 offset 20: apex, seam lengths, both
  edges' developed lengths against the neutral surface's curves in the end
  planes, the developed area; a twisted ruled surface refused). Model:
  `sheet_oblique_cone.rs` (a cone of revolution develops as one, an
  eccentric cone keeps lengths, chart points at a depth and back, rebasing).
  CLI `sheet_convert_mitred` (the middle gore and an end gore as bodies:
  folded volumes and blanks `Lm (39 pi - 1) - 4 19.5^2 tan(a) sin(1 / 39)`
  and the end gore's half of it; the eccentric frustum shelled 1, its half and whole
  converted against the integral of the neutral surface's area; a loft
  from a square to a circle refused).

### One-body elbows and cones of several faces (mitcad#2559)

Follow-up of mitcad#2491: an elbow modelled as one body and an eccentric
cone whose side the kernel stores as several faces convert without a
manual split (`sheet/folded/curved.rs`).

- **Mitre joints.** Before the panel is developed, the picked cylinder's
  or cone's edges to other cylinders or cones whose axes are at an angle
  (the sine at least 1e-3, `MITRE_SINE`) are read as polylines; an edge
  whose points lie within 1e-4 mm of their least-squares plane and that is
  no straight line is a mitre joint (`mitred_gores`, `plane_of`). The
  faces reached from the picked face across joint after joint are the
  gores' fronts (the outer or the inner faces, whichever the picked one
  is); every joint's plane, each once, splits the body (`Kernel::split_body`
  with the plane, the cut faces `<feature>:split`), a plane leaving a
  piece whole where it does not divide it. Each piece must hold exactly
  one front; otherwise (a joint's plane crossing another segment, as in an
  elbow turning through more than half a turn) the feature is refused in
  words. A body whose picked face meets no mitre joint converts as before.
- **The gores' sheets.** Each piece converts exactly as a gore body does
  (mitcad#2491: its front's cylinder or cone developed at the neutral
  surface, its cut ends where their planes meet it, the plate check, the
  seam opened by the corner gap). The picked face's gore keeps the body;
  every other gore is published as a body of the feature
  (`BodyUid::new(feature, k)`, in the order of their fronts' names) owned
  by the body's component, its panel slot `k + 1`. Each is a sheet of one
  curved panel with its own Flat Pattern; the joints are the seams between
  the blanks.
- **Cones of several faces.** On an oblique cone the panel's faces grow
  from the picked face across shared edges (`oblique_fronts`): each
  neighbour that is no plane, cylinder or cone joins when the kernel
  develops it with the faces found so far as one oblique cone (its points
  on the picked face's generators within 1e-5 mm). The kernel already
  develops several faces of one cone together (mitcad#2491's tracks,
  turned to meet at their shared edges); their developments are united as
  a split cylinder's are, and a closed set is opened where the faces meet
  again.
- **Tests.** OCCT: `geometry.sheet_mitred_oblique` adds the eccentric
  frustum whose side is two faces (its sections two arcs each, meeting at
  a quarter turn either side): developed as one panel, its four generator
  lines 70 long, both edges as long as the neutral surface's curves in
  the end planes and the area the one face's, within 1e-5 mm and 1e-2
  mm². Model: `curved_tests.rs` (a joint's ellipse spans its plane, from
  all or half of it; a straight edge or a saddle curve spans none). CLI
  `sheet_convert_mitred`: the 90-degree elbow of three gores joined into
  one body converts from its middle gore's face into three sheets with
  the gore bodies' volumes and blanks (the middle `Lm (39 pi - 1) - 4
  19.5^2 tan(a) sin(1 / 39)`, the ends half of it), each with its Flat
  Pattern; the frustum of two faces, half (the one face's volume and
  blank) and whole (opened along a generator 70 long).

### A lip on the top edge of a wall (mitcad#2445)

A Flange on the top edge of a tray's wall (a return flange, the lip of a
C channel) folded in over the tray passes into the end walls' tops where
its wall runs the whole edge: the lip's Bend Line setback leaves its level
wall 0.13 mm below the walls' tops for t = r = 1. It was refused as two
walls passing through each other.

- **Walls beside an end** (`flange_edges::walls_beside`). An end of a
  flange's edge that meets no existing flange across a bend is checked
  against every other flat panel of the sheet that stands across the
  edge's line: the flange's cross-section at the end (points across its
  bend and along its wall, on both surfaces and in the middle), carried
  along the edge, meets that panel's near surface inside its outline (by
  more than 0.001 mm) before it has gone past the end, or lies past that
  surface by no more than `r + 2t + gap`. The flange then keeps the
  corner gap short of that surface with the keep of an existing flange's
  wall (`short_of`). Panels the flange stays clear of, by however little,
  give none: such sheets build as before.
- **One edge.** `bends::flange` hands a plain flange on one edge to the
  route of a flange with a corner gap (`flange_edges`) when an end meets
  such a panel (`meets_wall_beside`); an open corner joint is allowed
  there, as it only sets the Inner Length. Its refusals of walls that meet
  say what to change (Flip, the Length, the Width; for a flange on
  several edges, the Corner Gap). Every other flange builds as before.
- **The pair named.** The kernel's search for walls that meet
  (`meeting_walls`) runs from the latest region back, so a refusal names
  a new wall and the wall it meets.
- Test: `cli.sheet_flange_lip` (a 200 x 100 tray: a lip folded in on the
  long wall, its ends 1 mm short of the end walls; out; on a short wall
  both ways; the flat patterns; a lip that crosses the tray refused naming
  itself and the wall it hits); the model test
  `a_lip_keeps_the_gap_short_of_a_wall_beside_its_end`.

### Implementation notes (mitcad#2442)

Convert to Sheet Metal with `development: triangulated`: faces that are
not exactly developable laid flat approximately, as duct work lays out a
transition (`sheet/folded/triangulated.rs`):

- **An explicit choice.** Only with `development: triangulated`. One flat,
  cylindrical or conical face still goes through the exact development
  (mitcad#2435 and the planar convert), with an information notice that
  the approximation was not needed. Further faces (`faces`) are laid flat
  with the picked one only by triangulation; bend and rip edges are
  refused with it.
- **The strip.** `Kernel::sheet_face_grid` (`geometry/src/sheet_face_grid.cpp`)
  samples each face over its surface's parameter bounds: points, unit
  normals out of the body (a little way in where the surface has none, at
  an apex) and the face's own area; each piece of a face the kernel split
  (a loft from a rectangle to a circle splits a side where the circle has
  a vertex) is a face of the strip of its own. The faces form one strip between two
  edges (the *rails*, a loft's sections), cut by *rungs* from rail to
  rail: across the edges the faces share (a rung of one face within 0.01 mm
  of a rung of the next, in any order and either way round), else the
  face's parameter lines that run round it (a face closed on itself), else
  its straighter parameter lines (a loft's or a ruled face's straight
  lines). A face that does not continue the strip is named. A strip that
  closes on itself is opened at the picked face's first rung (or the first
  face's that the strip runs through), the corner gap (default the
  thickness, above 0) wide, half each side along the rails. A face cut out
  of its surface, or with holes, is laid out by its boundary since
  mitcad#2558 (below).
- **The triangles** (`triangles`, default 64, 2 to 4000) are shared among
  the faces by their mean rail lengths, at least two each; a face's rungs
  lie every 8th line of a grid sampled 8 times finer along the strip and
  16 steps across it. Each quadrilateral between two rungs is split along
  its shorter diagonal, and the triangles are laid flat in order, each
  keeping its three sides' lengths (the circle intersection of the two
  known corners), turned as the faces' front shows it. A rung two faces
  share is the mean of their points (since mitcad#2558 with the difference
  shared out along each face). A rung of no length (the rails meet) is
  laid at the strip's start or end (mitcad#2558) and between its ends
  (mitcad#2574); a pattern that crosses itself is refused.
- **The neutral surface** is the rules' K-factor times the thickness from
  the faces' inner side, the side whose surface (the front, or the surface
  the thickness behind it) has the smaller area; K 0.5 for kerf-bend rules,
  measured allowances refused, as for curved panels. The body must be a
  plate behind the faces: its volume within 3 % of the thickness times the
  faces' area at the middle of the material ("pick every face of its front,
  or split the body first").
- **The deviation** (`SheetApproximation`, stored in the sheet state) is
  measured, at the neutral surface, against the faces sampled 8 times
  finer along the strip and 16 steps across it, each length corrected for
  its chords' error (Richardson's extrapolation, the error falling with the
  square of the step): `edges` is the largest difference of the pattern's
  rails and end rungs (the seam's before it is opened) from the faces'
  lengths; `across` the largest of the lines of the faces between the rails
  (the pattern's points on each rung at the share of the face's line across
  it), the rungs between (straight in the pattern, curved on a face that
  bulges), and the diagonals not laid (the pattern's against the faces'
  chords: the twist a warped face needs). The convert says them in an
  information notice; the Flat Pattern gives them as `approximation`
  (`method`, `triangles`, `edges`, `across`, `seam`, `folds`), the
  `sheet_bodies` query without the folds, and the Browser's Flat Pattern
  row in its tooltip.
- **The sheet.** Its one panel's chart (slot 0) is the pattern, a polygon of
  generated curves `g<2000000+>`, on the plane touching the strip's first
  point, the first rung along the chart's y axis, seen from the front. The
  folded body is the body as it was: the kernel builds no folded sheet from
  the pattern. Sheet features refuse such a sheet (`folded::read`), ordinary
  features take its sheet meaning away with the reason, and the Flat
  Pattern's points have no exact place on the body (`flat_point` refuses).
- **Fold lines.** Where two triangles meet at 0.01° or more, with the
  angle (positive: folded towards the front). The DXF export writes them
  as bend lines on `BEND_UP` and `BEND_DOWN` with `folds: true` (the
  application asks when it exports such a pattern); a closed strip's seam
  is the outline's two end edges.
- **Since.** Holes, faces cut out of their surfaces and rails meeting
  where the strip starts or ends: mitcad#2558; the plane triangles of a
  square-to-round built of planes and cones in one strip with its cones,
  and rails that meet between the strip's ends: mitcad#2574 (both below);
  edges meeting inside one face between its rungs refused, and the fans
  and a square-to-round in the CLI fixture: mitcad#2600 (below).
- **Tests.** Model: `triangulated_tests.rs` (a cylinder's face laid flat as
  its rectangle of chords with its folds, a square-to-round face and a
  rectangle-to-round transition with an offset whose stated deviation is
  the measured one, faces given in any order and way round, the seam
  opened, faces that do not join the strip, more triangles closer). OCCT:
  `geometry.sheet_face_grid`. CLI `sheet_convert_triangulated` (both
  transitions shelled and converted, their Flat Patterns approximate, a
  DXF with folds, refusals, sheet features refused, a tube asked to be
  triangulated developed exactly). UI: the Linux UI test
  `sheet-convert-triangulated` and its Windows and macOS twins.

### Implementation notes (mitcad#2558)

Holes, faces cut out of their surfaces and fans in the triangulated
development (`sheet/folded/triangulated.rs`):

- **Boundaries.** `Kernel::sheet_face_grid` takes `edge_steps`: above 0,
  each piece's wires come with it (`SheetFaceWire`: the outer wire and the
  holes, `BRepTools_WireExplorer` order, edges of no length left out), each
  edge at `edge_steps` (64) equal steps of its parameter on the face, its
  points' places in the grid, the points and the normals. A face whose
  outer wire runs along its grid's four bounding lines (within 10⁻⁵ of the
  grid's size) fills it, holes or not; an edge off them makes the face *cut
  out of its surface* (the area test of mitcad#2442 is kept only for a
  kernel that gives no boundary). The plate test takes each face's own area
  (less its holes) grown or shrunk as its grid's is.
- **Laying out.** A boundary point at the neutral surface is laid out with
  its strip's quadrilateral (by its place along the grid), through the
  triangle in which its barycentric coordinates on the triangle's plane are
  least negative; a point on a rail at a rung is that rung's end. Holes are
  holes of the pattern's region (generated curves after the outline's). The
  outline of a strip with a face cut out of its surface is joined end to
  end (within 0.1 mm) from the other faces' rails and end rungs and that
  face's edges: an edge along a rail through the rungs' ends it passes, one
  along the strip's first or last rung straight, a rung shared with the
  face beside it left out, any other edge as its laid-out points. A hole
  that crosses the outline or another hole, and an outline that does not
  join, are refused. Fold lines are clipped to the material.
- **Measured.** Each hole's edge and each edge of a face cut out of its
  surface: the pattern's polyline as drawn against the edge's length at the
  neutral surface (Richardson's correction from every second point), in
  `edges`; such a face's rails and end rungs (no edges of it) go to
  `across`. The Flat Pattern's `approximation` gives `holes`.
- **Fans.** A rung whose ends lie within 0.01 mm at the neutral surface is
  one point (the rails meet). At the strip's start the first quadrilateral
  is one triangle laid from the line to the next rung's second-rail end,
  which is the pattern's y axis (`Layout::axis` 3; the chart's frame
  follows); at the end it lays as before. Rails meeting between the ends
  were refused (laid since mitcad#2574, below). A fan from a point (a rail
  of no length) lays as before.
- **The deviation against the count.** At a rung two faces share at an
  angle `a`, their points `d` behind it lie `2 d sin(a/2)` apart (1.4 mm at
  a right angle 1 mm behind). The strip ran through their mean, and the
  measure moved each face's line there within its last fine step: the
  pattern took the difference over the face's last strip, the measure over
  an eighth of it, so their difference grew as the strips got shorter (64
  triangles 0.207 mm, 98 triangles 0.360 mm on the CLI fixture's
  transition). It did not come from how the triangles are shared out
  (each face's share never falls as the count grows). Now each face's points
  at the neutral surface are moved towards the mean evenly along the face
  (`Neutral`), the stations and the lines measured alike, so the pattern
  near such a rung does not depend on the count and the edges' deviation
  falls with it. The pattern still gives such a rung no bend allowance of its own
  (a sharp corner of the faces is laid as the faces' neutral lengths meeting
  at the mean).
- **The deviation across does not fall (mitcad#2585).** `across` is the
  largest of the inner rungs', the diagonals not laid and the lines
  between the rails. The faces of the offset transition are not
  developable (straight lines from a rectangle's side to a quarter circle
  at the same share of each), so a pattern that keeps the rails and the
  rungs stretches the lines between the rails: the middle line of a long
  side about 1.38 mm. Fewer, wider triangles cut across the twist and the
  pattern's line through few rungs is short, which hides part of that
  stretch; with more triangles `across` climbs towards it and settles
  (1.129 mm at 24 triangles, 1.346 at 48, 1.364 at 64, 1.380 at 98, 1.384
  at 128; the diagonals' part falls, 0.857 to 0.048 mm). It is the faces'
  own departure from developable, not an effect of how the triangles are
  shared out, and no count can make it fall.
- **Tests.** Model: `triangulated_tests.rs`
  (`more_triangles_do_not_give_a_worse_pattern`: the offset transition 1 mm
  behind its faces at 24, 48, 64, 98 and 128 triangles, the edges'
  deviation not rising by more than 0.002 mm from one count to the next and
  the one across settling, no rise larger than the one before and no count
  above the finest; a round hole and
  a face cut out of a cylinder, their laid lengths within the stated
  deviation and the folds only on the material; a fan whose rails meet
  where it starts and one from a point, the stated deviation the arcs'
  chords' error). CLI `sheet_convert_triangulated`: the offset transition
  with a 16 mm hole through both long sides (two holes, `edges` under
  0.5 mm, a DXF). A fan thickened from a surface loft between an arc and a
  line from one point was left out of it from mitcad#2585 (Thicken failed
  on that surface: a side of no length that was no degenerated edge) and
  is back since mitcad#2600, after mitcad#2584's loft fix (below).

### Implementation notes (mitcad#2574)

Rails meeting between the strip's ends, planar faces in a strip, and the
outline of a strip that mixes a face cut out of its surface with others
(`sheet/folded/triangulated.rs`):

- **Rails meeting midway.** A station between the strip's ends whose rung
  has no length (its ends within 1e-9 mm at the neutral surface, where
  `Neutral` has already made the rails one point within 0.01 mm) splits
  the strip into two fans (`Layout::pinches`). The quadrilateral after it
  is one triangle, laid as the first of a fan from a point: the next
  rung's second-rail end at its distance from the point, then its
  first-rail end by the triangle's sides, both turned about the point so
  that the middle of the new fan's corner there points against the middle
  of the corner of the fan before. Each corner is under 180 degrees, so
  the two fans meet at the point only. The outline is the strip's as
  before, through the point twice, its two lobes running round the same
  way (the region's area is their sum); the self-crossing check lets the
  sides that end at such a point touch there (`crosses_itself_but`). The
  two fans share no triangle edge, so there is no fold between them.
  Both fans' rails, rungs and lines across are measured as any face's.
  Where two faces share such a rung, every way across the next face
  matches it, so `chain` takes the one that runs round as the face before
  does (the sign of (along x across) . normal one line in from the rung):
  the rails stay on their sides, and the outline touches itself at the
  point rather than crossing there.
  A rung of no length followed by another is refused ("the strip's edges
  meet along a stretch of it"); a degenerate diagonal (the rails crossing
  between two rungs) now says "the strip's edges cross between two of its
  lines across: use more triangles". A meeting point inside a face is a
  station only where the face's grid has a rung through it (the kernel
  samples a face at equal steps of its parameters), so the typical case
  is two faces meeting at a point, as a loft whose sections touch there
  makes them.
- **Planar faces.** `plane_rungs` takes the faces' first look sampled with
  their boundaries (`edge_steps` 64 now in the first look too): a face is
  planar when its normals agree within 1e-9 and its points lie within
  1e-6 mm of the plane through its first point. A straight edge of its
  outer wire (every sampled point within 0.01 mm of the chord) is a rung
  when another face of the strip has a line with the same ends (either
  way round, within 0.01 mm): a planar face's straight edge, any other
  face's grid's four bounding lines. Two such edges are the first and the
  last rung; one alone is the first, the last a triangle's opposite corner
  (the rails meet there) or the edge across a face of more edges.
  `plane_grid` builds the grid between them: the first rail the wire's
  edges from the first rung's start to the last rung (in reverse), the
  second those from the first rung's end, each resampled at equal steps of
  its length (a rail of no edges is its corner, as a triangle's apex),
  the lines across straight, the normals the plane's, the area the face's.
  Its outer wire's points are placed exactly on the grid's bounding lines
  (the rails at their share of the rail's length, the rungs at their share
  of the rung's), so the face fills its grid and is not cut out; a hole's
  points are placed through the triangle of a cell they lie in. The size
  is the kernel's for the face's orientation (columns and rows swapped
  where the strip runs along its rows). A face without a closed outer wire
  of three edges or more, or without a shared straight edge, keeps the
  kernel's grid as before.
- **The mixed strip.** A strip of an ordinary face and a face cut out of
  its surface joins its outline from the ordinary face's rails and end
  rungs and the cut face's edges, the rung they share left out; a model
  test now covers it.
- **Tests.** Model: `triangulated_tests.rs`
  (`rails_meeting_between_the_ends_split_the_strip_into_two_fans`: two
  twisted fans meeting at the origin, the split station, the second fan's
  corner opening away from the first's, each rail against the faces'
  length within the stated deviation, the outline through the point twice
  and the lobes' areas adding up;
  `a_square_to_round_of_planes_and_cones_lies_flat_in_one_strip`: four
  plane triangles as the kernel gives a plane (a rectangle of axes turned
  0.4 rad holding the triangle) and four oblique corner cones, which do
  not chain as sampled; their grids from the edges chain round, planes and
  cones in turn, the sides laid at 2 A, the quarters as chords, the stated
  deviation the measured one;
  `a_strip_of_a_cut_out_face_and_an_ordinary_face_has_one_outline`). CLI
  `sheet_convert_triangulated`: a rectangle with one rounded corner
  extruded with a 10 degree taper and shelled (four trapezoid planes and a
  cone in one strip, `edges` under 0.5 mm, a DXF), and two fans thickened
  from a surface loft between two arcs and two lines that meet at the
  origin (`edges` under 0.5 mm, a DXF; left out from mitcad#2585, back
  since mitcad#2600).

### Implementation notes (mitcad#2600)

The fans back in the CLI fixture, a square-to-round of triangles and cones
there, and edges meeting inside one face:

- **The loft where sections meet.** `join_meeting_ends`
  (`geometry/src/surface_sweeps.cpp`) looks at both ends of every edge of
  the open sections, not only the chains' ends: ends of different sections
  within the loft's tolerance (1e-7 mm) are moved onto one point (a line's
  end, the sketch's own point, where one ends there), both edges at an
  inner joint together, and `with_meeting_points` makes the loft's side of
  no length there a degenerated edge. Two arcs through a point lofted to
  two lines through the same point (the rails meeting midway) had, between
  their two faces, a side as long as the arc's end rounding (as the single
  fan had before mitcad#2584), which the offset of Thicken cannot follow.
  Joined, each fan has its own degenerated edge at the point and the two
  share only that vertex (ShapeFix leaves them as two shells).
- **Thicken part by part.** OCCT's offset refuses a sheet whose faces are
  not joined through edges (`BRepOffset_NotConnectedShell`, at both sides,
  both joins and the symmetric half-way offset), while each fan alone
  thickens. `thicken` (`geometry/src/surfaces.cpp`) now splits the sheet
  into parts joined through edges (`connected_parts`, degenerated edges
  joining nothing), thickens each with the same offset (`thick_part`) and
  fuses the parts' solids (`joined_solids`, the faces' names carried
  through the fuse). The two fans touch at the point and stay two solids,
  their volumes adding up; Thicken's `new_body` keeps the solids of one
  surface body in one new body (`features/thicken.rs`; the extrusion's
  operation would make a body of each solid, the second fan's then not in
  the body converted). The fixture thickens both fan
  lofts 2 mm, -2 mm and 2 mm symmetric.
- **A square-to-round in the fixture.** The Lofted Flange die formed is
  the feature that builds triangles and corner cones in one body; the
  fixture uses open profiles (half a square's outline, from the middle of
  a side round two corners to the middle of the opposite side, and the
  half circle opposite it), so that no seam and gap cut a triangle or a
  cone into new bands, with the material outside (Flip: along the open
  profiles' normals it lies inside the square's corners, which it cannot
  follow, "the material folds over itself here"), and converts the five
  front faces
  (`lofted_front(0)` to `(4)`: half triangle, cone, triangle, cone, half
  triangle) by triangulation, and lays it flat (its Flat Pattern and DXF;
  see "A point rail laid flat" and "A tip one point behind the faces"
  below, mitcad#2883 and mitcad#2935). Ordinary modelling features do not build such
  a body: a surface loft of curve sections refuses a point section ("a loft
  of curve sections has only curve sections", `features/loft.rs`), which a
  triangle (a line against a point) and a cone (a point against an arc)
  would each need, and a ruled loft between the whole square and the
  circle joins a side to a quarter of the circle by a ruled band that is
  neither a plane nor a cone.
- **Rails meeting at the neutral surface.** `neutral` made a line
  across one point where its two ends lay within `MEET` at the neutral
  surface. Behind a point where two fans meet, each fan's normals are its
  own (and they differ along the line across at a tip), so the points K t
  behind it lay apart (0.91 mm at 1 mm behind the fixture's fans): the
  strip was not split there and was laid through a neck, its edges 1.06 mm
  off. A line across whose ends meet on the face (within `MEET`) is now one
  point at the neutral surface too, so the strip is split there
  (`Layout::pinches`). Where two faces share such a line, or the strip
  starts or ends with one, both rails' ends are shifted to the mean of
  their points behind it through the shift `Neutral` shares out evenly
  along each face, as at any shared rung. The points of the line are
  still made one where they lie within `MEET` (a rung inside one face).
- **The normal at a fan's tip.** The fixture's first fan has its tip at
  one corner of its surface collapsed within a rounding (1e-14 mm): there
  the derivative across the collapsed side is noise, and the kernel's grid
  (`normal_at`, `geometry/src/sheet_face_grid.cpp`) took its cross product
  with the other derivative as the normal ([0, 0, 1], against
  [-0.49, 0.57, -0.66] at the tip's other corner and the line before). The
  point 1 mm behind it lay 1.92 mm from the one before (0.64 mm along the
  rest of the rail): the rail kinked there, the face's measured rail grew
  longer than the pattern's chords through the rungs, and `edges` came
  out at 0.76 mm and, with the tip's shift taken from that point, 1.07 mm.
  A derivative under 1e-9 of the other now counts as none, so the normal
  is taken a little way towards the middle, as at an exact tip.
- **Fans as pieces of the pattern.** The outline of a split strip runs
  through the point twice; `pattern_regions` makes a region of each lobe
  (`lobes`: the outline cut where it passes through a point again, each
  lobe through it once; the holes go to the lobe they lie in, the curves
  numbered on across the regions), and `summary` counts the holes of all
  of them. The Flat Pattern (`flat::evaluate`) takes as many regions as
  the triangulated chart has and builds a blank of each region on its own
  (`Kernel::sheet_shape` refuses material touching at a point, "sheet
  islands have zero-width material contact", and a loop through a point
  twice is no face's outline), the developed solid the compound of the
  blanks and its volume their sum. Patterns that do not touch themselves
  are one region as before.
- **Edges meeting inside a face.** `rails_meet_between_rungs` finds, on
  each face's fine grid as the strip sees it, a line across shorter than
  `MEET` (0.01 mm) inside the face that is not one of the strip's rungs
  (every `FINE`th line), or two neighbouring lines across, both longer,
  pointing more than a right angle apart (a smooth face's line across
  turns over where its edges cross between them). `convert` refuses such
  a face with the face shown; the agent's text names it and the lines. The
  strip is split into two fans only at a rung (`Layout::pinches`);
  splitting a face's grid at an arbitrary point would need the kernel to
  sample the face at chosen parameters (`Kernel::sheet_face_grid` samples
  equal steps). Rails meeting at a face's first or last line, or on a rung
  inside it, are not refused.
- **Tests.** OCCT: `geometry.sheet_face_grid` (a planar triangle whose
  tip's poles lie 1e-13 mm apart, every normal the plane's). Model:
  `triangulated_tests.rs`
  (`rails_meeting_inside_a_face_between_its_rungs_are_found`;
  `rails_meeting_between_the_ends_split_the_strip_into_two_fans` also
  1 mm behind the faces, and its outline's two lobes). CLI
  `sheet_convert_triangulated`: the fan from one point and the two fans
  meeting midway, each thickened three ways and converted (`edges` under
  0.5 mm, DXFs), and the square-to-round converted and laid flat (`edges`
  under 0.5 mm, DXF; since mitcad#2935).
- **A point rail laid flat (mitcad#2883).** Where one of the strip's
  rails is one point along a face (a triangle's tip on the circle, a
  cone's at a corner), each line across that face places that point again
  from the two it shares with the triangle before. The height of the
  triangle over its laid side was `sqrt(ac² - x²)`: with the point one of
  the side's ends, that is the root of the rounding of two squares of
  about the side's length squared, and in about one case of twenty the
  point lay up to 2 µm beside itself. The outline then went out and back
  there by edges the kernel takes for none (shorter than its tolerance,
  1e-7 mm) or by a spike of no area. The height is now taken from the
  triangle's area in Kahan's stable form, which is 0 where the point is an
  end of the side, and the outline's points closer than the sheet's
  tolerance are one. Tests: `triangulated_tests.rs`
  (`a_point_at_an_end_of_the_laid_side_lies_there`; the square-to-round
  of planes and cones has no side shorter than 0.1 mm).
- **A tip one point behind the faces (mitcad#2935).** With the point
  placed exactly, the Flat Pattern of the converted die-formed Lofted
  Flange still failed where the kernel builds the blank of the laid-flat
  outline (`construct` in `geometry/src/sheet_chart.cpp`: "sheet charts do
  not close into manifold shells", 16 edges left open). The traces below
  showed the stretch: the middle triangle's tip on the circle, one point
  on the face and behind it, lay at the neutral surface as a line of
  0.76 µm in 7 steps of 1.09e-7 mm (with 32 triangles 4 steps of
  1.9e-7 mm, "the sheet chart solid produced an invalid shape"; with 16
  steps of 3.8e-7 mm, which happened to build). The cones beside the
  triangle have normals at the line they share with it about 1e-6 from
  the triangle's, so the points 1 mm behind the tip at its two rungs lay
  that far apart, and `neutral` shared the difference out along the face
  as at any rung. The steps were just over the sheet's tolerance
  (1e-7 mm): the outline kept them as sides, and the blank's walls on
  them did not sew. Now a rail that is one point along a face (within
  `MEET` on the face and behind it) is one point at the neutral surface:
  the rungs at both ends of the face (of consecutive such faces) are moved
  to the mean of theirs, a rung where the rails meet keeping its point,
  and the face's points on that rail are that point. Behind a cone's tip
  at a corner the normals turn and the rail is an arc of the depth's
  radius, which stays as it is. Tests: `triangulated_tests.rs`
  (`a_triangles_tip_is_one_point_behind_it_where_the_faces_beside_it_differ_a_little`:
  a cone, a triangle and a cone 1 mm behind, the cones' normals turned
  2e-6 at the triangle); CLI `sheet_convert_triangulated`: the
  square-to-round's Flat Pattern valid in one region, `edges` under
  0.5 mm, and its DXF.
- **Traces for the blank that does not sew (mitcad#2935).** Two
  environment variables write what is needed to find the stretch on the
  standard error, and change nothing else. `MITCAD_TRACE_TRIANGULATED`
  writes each strip laid flat as one line `triangulated layout: {json}`:
  each face's first and last station (`spans`), the stations' ends at the
  neutral surface (`ends`), laid flat (`flat`, vertex `2 s` on the first
  rail, `2 s + 1` on the second) and the outline made of them.
  `MITCAD_TRACE_SHEET_SEW` makes a sheet chart construction whose walls do
  not sew into closed shells (`construct` in
  `geometry/src/sheet_chart.cpp`) write the material loops it was given
  (each edge's curve and its chart points) and every edge the sewing left
  open or shared by more than two faces, with its ends, its length and the
  faces it bounds (the walls are named by the outline's curves), as lines
  starting `sheet sew:`. `MITCAD_TRACE_SHEET_TRIM` (mitcad#3088) makes a
  chart trim whose output edge does not match exactly one span of a
  source edge (the refusal `sheet boundary history has ambiguous
  bounded-curve correspondence`, `source_span` in
  `geometry/src/sheet_trim.cpp`) write the output edge's curve type,
  range and ends, the source's curve type, piece and range, and the
  candidate parameters it found, as lines starting `sheet trim:`; a bend
  whose material curve lies outside its angle interval (`region_faces` in
  `geometry/src/sheet_chart.cpp`) writes that edge's span and every edge
  of its region, as lines starting `sheet bend:`.

### Lofted Flange (mitcad#2512)

A transition made directly as sheet between two sketch profiles, for
ducts, hoods and hoppers (`sheet_lofted_flange`,
[its API](../core/model-api/src/reference/sheet-metal.md#sheet_lofted_flange);
`features/sheet_lofted.rs`, `sheet/folded/lofted.rs` and
`lofted_geometry.rs`).

- **Profiles.** A sketch's region (its outer boundary) or curves of a
  sketch joined end to end, both closed or both open, on sketch planes. The
  second is turned to run the way the first does (round the same way, or
  from the end nearer the first's start). The profiles lie on the sheet's
  front; the thickness lies behind it, outwards of a closed transition,
  along the surface's normals for an open one (Flip: the other side).
- **Regions (strips).** The transition is a sequence of regions from the
  first profile to the second, each between a piece of the first (a point,
  a segment or an arc) and a piece of the second; its lines at the same
  fraction of both pieces are straight lines of the surface (rulings). A
  region of points and segments is flat (a triangle or a trapezoid), a
  point against an arc a cone, two arcs a cone between circles in parallel
  planes (a cylinder for equal radii). Every region develops without
  stretching.
- **Matched profiles.** Profiles in parallel planes that turn one way
  (convex: lines, arcs and corners all turning left) are joined where they
  run in the same direction: a line against a line is a trapezoid (their
  segments are parallel), a line against a corner or a point of an arc a
  triangle, a corner against an arc a cone, an arc against an arc a cone
  between the circles; corners against corners fold. This is the classic
  developable transition (a rectangle to a circle is four triangles and
  four corner cones, tangent to each other): **die formed** it is the part,
  and its blank is exact. On the **press brake** each cone is cut into flat
  facets: triangles from the corner to the arc's chords, or trapezoids
  between both arcs' chords at the same angles (parallel, so flat), by a
  count per region (default 4) or as few as keep the chords within a chord
  tolerance. Every facet is exact, so the blank is.
- **Other profiles** (on angled planes, not convex, ellipses or splines):
  the press brake cuts them into polylines the same way and joins them by
  triangles, each time across the shorter diagonal. Die formed they have no
  such surface and are refused in words, unless the Approximate development
  is chosen (below, mitcad#2560).
- **Seam and gap.** A closed transition opens along a ruling: the shortest
  (sampled over each region and refined), or the one through the point at
  the `seam` fraction of the first profile's length (a corner's: the one
  after its fan). Both profiles lose `gap / 2` (default the thickness) each
  side of it, measured along them. Where the two cut points fall in one
  flat region its new edge joins them; where they fall in different regions
  (the cut on the circle of a rectangle-to-circle transition lies in a
  corner's cone, the one on the rectangle in a side's triangle), triangles
  and cones from the farther cut point fill the part between (still
  developable; they meet the next region at slight folds, 2.45 degrees for
  the test's rectangle 120 x 80 to a circle of radius 30, 70 up). Two
  arcs' region is trimmed at the same angle on both arcs (a cone from the
  farther point fills the rest), so the gap there is at least `gap` on both
  profiles.
- **Depth and folds.** The surface `h` behind the front is the regions
  moved along their normals; where two regions meet at a fold both end on
  the mitre (`(n1 + n2) / (1 + n1 . n2)`), so a flat region stays flat and
  exactly `h` behind its front. A curved region meeting a fold keeps a flat
  sliver between its own moved ruling and the mitre. Folds are signed as
  bends are: positive towards the back; a fold's inside is on the front
  when the surface turns away from the material. Folds sharper than 170
  degrees are refused; where the moved surface would run backwards (the
  material on the inside of a sharp corner's fan, a rectangle's corners
  with the material inwards) it is refused as the material folding over
  itself.
- **Blank.** The chart is the development of the neutral surface, `K t`
  behind the front (the rules' K-factor; kerf-bend rules at the middle;
  measured fold allowances are refused, as for a rolled face, mitcad#2435).
  Flat bands are laid down exactly; a curved band is laid down as a strip
  of thin triangles at 1024 and 2048 steps, extrapolated (Richardson), its
  edges cubic B-splines through 129 stations with their tangents. The
  chart is checked not to overlap itself. Since the area of a developable
  surface moved along its normals grows linearly with the distance (folds
  meeting on mitres too), the folded body's volume is the thickness times
  the middle surface's area: with K 0.5 the blank's area times `t`.
- **Folds are sharp** unless Bends is on (below, mitcad#2560). The facets
  meet at folds without a bend radius (the bend table reports radius 0 and
  no allowance); a profile's sharp corner folds sharply (a rectangle to a
  rectangle folds about 89 degrees at its corners).
- **Body.** The folded body is built of B-spline patches sewn into one solid
  (`Kernel::patch_body`): the front and the back of every band, the walls
  along both profiles and at the seam or the open ends. Flat bands are
  bilinear patches (exactly planar); curved ones cubic along the profiles
  (through 129 exact stations with their tangents, within about 1e-6 mm)
  and straight across.
- **Sheet state and Flat Pattern.** One panel (slot 0) with a
  `SheetEmbedding::Lofted` chart: the neutral surface's rulings in the body
  and in the chart, the lines the Flat Pattern marks, the neutral depth and
  K-factor. The Flat Pattern lays the chart in the plane touching the first
  ruling: the folds are its bend lines (`bends`, one line each, with their
  angles, up or down), die formed the lines where flat regions meet formed
  ones are `facet_lines`; the DXF has them on `BEND_UP`/`BEND_DOWN` and
  `FACET_LINE`, a drawing's flat view draws them as bend lines and thin
  lines.
- **Not yet** (follow-ups): sheet features other than Sheet Cut, Flange
  and Hem on its sheet (refused in words; those three and notches:
  mitcad#2575 below), import from other files. (Bends where folds meet in
  a point open a corner relief, mitcad#2576, below.)
- **Tests.** `lofted_tests.rs` (chains; a rectangle to an offset rectangle
  as four exact trapezoids; concentric circles laid flat into an annular
  sector, every station on its circles about the apex; eccentric circles'
  rulings and profile lengths kept; a rectangle to a circle in triangles and
  corner cones, faceted, more facets a larger blank, inwards refused; the
  seam and the gap's lengths; angled planes triangulated; a profile turning
  both ways not matched), `cli.sheet_lofted_flange` (the Done-when cases:
  blanks against exact areas, volumes against `t` times the middle
  surface's area, bend and facet lines, DXFs, refusals) and the UI test
  `tools/ui-sheet-lofted-flange-test.sh` with its Windows and macOS twins.

#### Holes, bends and the approximate development (mitcad#2560)

- **Holes and cuts** (`sheet/folded/lofted_cut.rs`, called by the sheet
  adapter of ordinary features). The cut's walls are the result's faces
  that are not the lofted flange's own; their edges on the front (every
  sample on the transition's front within 0.1 µm, found over the rulings'
  triangles moved to the front, each ruling at its own depth) are laid
  into the chart: on a flat facet by the facet's own map, exactly (a
  circle stays a circle), elsewhere as a spline through 65 laid points with
  their tangents. Every front edge moved the thickness along the material
  direction must lie on a back edge of the walls (0.01 mm, the imports'
  tolerance; a back edge's ends taken on twice the thickness along it,
  since the transition's walls along the profiles are set off at the back
  by the folds' mitres, mitcad#2575): the walls run through the sheet at
  right angles to it. The
  front edges join into closed loops, each taken out of the chart by a
  sheet trim (the chart's curves keep their identities); the body stays
  the feature's result. Refused in words, the body then without its sheet
  meaning: material added, slanted walls or a pocket (a cut reaching the
  sheet's edge is a notch, mitcad#2575 below). The inverse of the chart's map
  (`lofted::located`, `chart_coordinates`) also serves `flat_point` on the
  lofted body.
- **Bends** (`bends`, press brake). At each fold between facets a cylinder
  strip tangent to both: the front's radius R is the rules' radius where
  the fold's inside is on the front and that plus the thickness where it is
  on the back; the facets are cut back `R tan(θ/2)` along the fold (the
  setback), the cylinder's lines run parallel to the fold, and the bend's
  ends are where they meet the profiles' planes (ellipse arcs: the bend
  rounds the profiles there). The joins are smooth, so the surface at
  any depth is the facets moved along their normals and the cylinders'
  radii changed by the depth: exact. The facets lie flat at K t behind the
  front, each bend at K t from its inside (`(1 - 2K) t` deeper where its
  inside is on the back, each ruling stored with its depth), so the bend's
  width in the blank is its allowance `θ (r + K t)`. The Flat Pattern's
  bend has the rules' radius, that allowance, its centre line and its two
  tangent lines. Where two folds meet in a point of a profile (a sharp
  corner's fan, the tip of a triangle against an arc, the press brake's
  triangulated transitions) bends of one radius would run into each other:
  no cylinder pair closes there without stretching, so a corner relief
  opens there (mitcad#2576, below). A facet too narrow for its two
  setbacks is refused in words. Beside the seam two arcs'
  region is cut at one angle on both arcs, so no cone's fan of facets meets
  in the seam's cut point.
- **Approximate development** (`development: triangulated`, die formed).
  Profiles without a developable surface are joined by the ruled surface
  between the points at the same share of both profiles' lengths, from the
  seam (`seam`, or the shortest line) less `gap / 2` each side; a band
  between every two places where either profile has a corner or another
  curve begins, so each band is smooth (a crease along the line from a
  corner). The front's bands are B-spline patches (exact lines across,
  cubic through 129 exact stations along, the inner knots twice so they
  are smooth by their knots too). The body is made by the transition
  itself (`ruled_body`), not by the kernel's offset, which cannot offset
  faces along a crease that fades out to a smooth join, as each crease
  from a corner of one profile to a smooth curve of the other does: each
  band's back is its front moved the thickness along its normals; at a
  crease both backs are stretched (where they part) or cut back (where
  they cross) to the line where they meet, found in the plane square to
  the crease at each place along it, so the corners are sharp on the
  back as an offset with sharp joins makes them; the walls run from the
  front's sides to the back's; the backs are bicubic patches through
  129 by 17 stations with their derivatives. The faces are sewn into one
  solid. The bands are the faces of mitcad#2442's strip: their grids (the
  triangles shared by their lengths, 16 steps across) are laid flat at K t
  behind the front, and the feature says how far the pattern's lengths
  along the edges and across differ from the surface's. The sheet is the
  triangulated pattern's, as Convert to Sheet Metal makes it (a plane
  chart, `approximation`), so sheet features refuse it and ordinary
  features take its sheet meaning. Profiles with the exact surface are
  made exactly, with a remark.
- **Tests.** `lofted_tests.rs` (an L's bend: the facets less their
  setbacks and the arc at the middle; a rectangle's corner bends, their
  depth with the material inwards; two
  arcs cut at one angle at the seam; a point of the body located in the
  chart and back, a circle staying a circle; the ruled transition between
  a square and a circle on angled planes, its bands joined and on the
  profiles, laid flat with the stated difference measured, its patches
  smooth by their knots, and made solid both ways: every face's edge an
  edge of another, the backs the bands' offsets, two backs meeting at each
  crease) and
  `cli.sheet_lofted_flange_cuts_bends` (a hole of diameter 10 through a
  rectangle-to-circle's facet: the blank exactly its area less; the L and
  the rectangles with bends of radius 2 against the facets less their
  setbacks and the bends' arcs, volumes t times the blank at K 0.5; the
  rectangle to the circle with bends and corner reliefs, below; a square
  to a circle on angled planes die formed refused, then laid flat
  approximately).

#### Corner reliefs where bends meet in a point (mitcad#2576)

The owner's choice for press brake bends whose folds meet in a point of a
profile: the bends stop short of the point and a relief cut opens there,
in the flat and in 3D (`sheet/folded/lofted_relief.rs`, called by
`lofted_geometry::bent`). A stretched blend at the point (a non-developable
patch laid flat by triangulation) is not built; it may come later as a
second choice.

- **Tips.** With `bends`, every point of a profile that is a whole side of
  a facet with a bend beside it: a rectangle's corner whose facets fan to
  an arc, a side's triangle whose tip lies on a circle, the triangles of a
  triangulated transition, the triangles that fill a seam's gap where they
  meet a circle.
- **The cut.** Every facet meeting a tip is cut straight across between
  the points the relief's size from the tip along its two edges there:
  laid flat, the relief's edge is a polygon inscribed in the circle of that
  radius about the tip, the bends' ends between its sides. Every bend
  through the tip ends on the plane through the points where the cuts of
  the facets beside it meet its two tangent lines, the plane as square to
  the bend's axis as a plane through both points can be (its section of
  the cylinder is a `Section` like the profiles' ends). The walls of the
  cut are square to the sheet (the front's edge moved along the normals),
  as the profiles' walls are, so the blank's cut folds into the body's.
- **How.** Each facet beside a bend or a tip is cut as a convex polygon
  (`Outline`, its edges marked as the first profile's side, the last
  ruling, the second profile's side or the first ruling): by the planes of
  the bends' setbacks (the tangent lines), then by the reliefs' cuts (on
  the side of the profile the tip lies on). Its corners along both sides,
  from the first ruling to the last, are made strips again: one strip of
  two points or segments, or triangles across the shorter diagonals (all
  in the facet's plane, so they meet flat). Each bend's ends are checked to
  be the corners where the facets beside it end (and set to them exactly).
- **Size.** The feature's `relief`, or the rules' `corner_relief.width`.
  Every bend through a tip must reach the cut on both facets beside it: the
  end of each tangent line towards the tip (where it meets the other
  tangent line or the profile's side) must be cut away, so the least size
  is the size whose cut passes through the farthest such end; a smaller
  relief is refused in words with that size plus 0.01 mm, rounded up to
  0.1 mm. A size not shorter than a facet's edge at the tip, or a cut that
  reaches past a bend or the facet's other side, is refused as too large.
- **Blank and body.** Facets lie flat exactly, each moved whole to the
  neutral surface (the joins beside bends are tangent); a bend lies flat
  at `r + K t` between its ends. The volume is still the thickness times
  the middle surface's area.
- **Tests.** `lofted_tests.rs`
  (`bends_meeting_in_a_point_open_a_corner_relief`: a rectangle 120 x 80
  to a circle of radius 30 70 up, 4 facets a corner, opened at its
  shortest line with a gap of 2, bends of radius 2 at t 2 and K 0.5: the
  rules' 2 mm refused with "at least 6.4 mm", 30 mm refused as too large;
  8 mm: 20 bends, no material within half the relief of the rectangle's
  corners and the circle's points, the blank against the facets' areas
  and the bends' lines integrated over their angles, and against 21616.688
  worked out apart from the model) and `cli.sheet_lofted_flange_cuts_bends`
  (the same transition as a feature: the rules' relief refused, then with
  `relief: 8` one valid sheet, its blank 21616.688 and its volume t times
  it, one outline loop, 20 bends of radius 2, its DXF).

#### Sheet Cut, notches, Flange and Hem (mitcad#2575)

- **Notches** (`lofted_cut.rs`). The walls' front edges laid into the chart
  are joined end to end. Edges whose points all lie on the chart's boundary
  (within 0.1 µm) are earlier cuts' walls and are left out; faces of the
  sheet's own domains (the lofted flange, its flanges and hems) are not
  walls. Closed loops are holes and cut-outs as before. An open chain must
  end on the boundary at both ends (a region's loop, found by the nearest
  point of its edges): a point a hundredth of a millimetre beside the
  chain's middle on each side, half the thickness deep, is classified in
  the result, and the chain is turned so the side without material is on
  its left. Since the chart's loops keep their material on the left too,
  the material taken away is the chain, then the loop on from its end to
  the next chain's start ahead on that loop (no other chain's end before
  it), and so on until the first chain closes the round; the loop's
  pieces are cut out of its edges at the places' parameters. All tools are
  taken out in one sheet trim (the outline keeps its curves' identities
  where they stay). A side that cannot be told, chains that cross, a chain
  whose end lies off the boundary, and a result of more regions than before
  (the sheet parted) are refused in words.
- **Sheet Cut** (`lofted_cut::sheet_cut`, the straight cut in
  `cut::straight_cut_on`). Developed: each sketch's plane must be the
  front or the back plane of a facet (the rulings' triangles at the front,
  within 1 µm and parallel to 1e-9); its profiles are extruded at right
  angles to the facet from a little before the surface to a little past
  the other one and cut from the body one sketch after another; straight:
  the overlay's tool. The sheet is then [`rederived`] as for an ordinary
  feature, with no overlay fallback: what it does not take is refused.
- **Flange and Hem** (`lofted_flange.rs`, called by `bends::flange`). The
  edge (a straight boundary piece of the lofted chart) must lie in the
  chart outline of one pair of rulings that is flat: its four corners at
  the front on the plane of one of its triangles and mapped by that
  triangle's frame onto their chart points (0.1 µm). The sheet is copied
  with the lofted chart's embedding replaced by that frame as a plane
  (front, material side), and the ordinary flange runs on the copy: port
  frame, setback trim, reliefs, bends, walls, hem steps. Then:
  - the chart before and after the flange's trims: the material it lost
    (a sheet trim's difference) must lie in the facet's outline (else
    refused: a setback that reaches past the folds, typical for a
    triangle's base with the default bend-line position); it is extruded
    at right angles to the facet and cut from the body;
  - the new domains and their ports, joined to the lofted chart at one
    edge piece: the sheet construction builds them on a strip of the facet
    along that edge (the band the thickness wide clipped to the facet's
    outline, the edge keeping its piece so the port's span holds); what
    the body does not hold of them (a boolean cut by the body: the bends
    and walls, and the wedge between the bend's start and the transition's
    wall along the profile, which the mitres at the folds set off at the
    back so it is not square to the facet) is one solid, overlapping the
    body by no more than the strip's slab (else they run into the
    transition: refused), and is joined to the body, which must gain
    exactly its volume;
  - the sheet keeps the trimmed chart with its lofted embedding again,
    plus the new bend and wall charts and ports.
  The Flat Pattern (`lofted::developed`, the lofted flange's panel the
  fixed one) lays the lofted chart in the tangent frame as before and, for
  each port on the lofted chart, the domains reached from it: a copy of
  the sheet with only them and the lofted chart (in the plane of the
  edge's facet) is unfolded with every bend open (`reconfigure`), and each
  developed chart is carried into the tangent frame by its map into the
  lofted chart's coordinates.
- **Tests.** `lofted_cut_tests.rs` (a notch's chain from edge to edge, a
  hole's closing; places on a square's boundary and the boundary between
  them both ways; an earlier cut on the boundary), `lofted_flange_tests.rs`
  (the strip clipped to a triangle facet, keeping its edge) and
  `cli.sheet_lofted_flange_sheet_features` (the rectangle to the circle:
  a developed Sheet Cut on the short side's facet, a notch at the long
  side's edge and a straight Sheet Cut, the blank exactly the facets less
  them; a Flange at a short side's edge, the blank plus its wall and its
  bend's arc at K 0; an open Hem at the other; a developed cut on no facet
  refused).

#### Faces as picks, and Contour Roll's cuts (mitcad#5356)

- **Picks.** `pick::parse_face` takes a lofted flange's `lofted_front(i)`
  and `lofted_back(i)` as the surface of its one panel (slot 0), so Sheet
  Cut's Face and the Flat Pattern's Fixed Face take any front or back face
  of the transition (the cut's direction comes from the facet its sketch
  lies on, not from the face picked). A contour roll's faces are the
  revolve's `side(c<k>)`: `pick::rolled_face` takes the section's front
  curves (`k` 1 to `m`, `m` the roll's pieces) and back curves (`m + 2` to
  `2m + 1`) as its panel's surface; the lines across the section's ends and
  the roll's start and end are walls no sheet feature takes on a roll. The
  UI (`SheetCommands.cpp`, `isPanelSurface`) accepts them where a flat
  face of a sheet is taken as its panel: Sheet Cut's Face, the straight
  cut's Body and the Flat Pattern's Fixed Face; the other sheet features
  keep their picks.
- **Cuts on a contour roll** (`lofted_cut.rs`, `Developed`). A roll of its
  own (its chart the sheet's only one; `folded::read_rolled`) is cut as a
  lofted flange's sheet is: developed from a sketch on the front or the
  back plane of a flat region (`roll::flat_side`: a line piece of the
  section at constant `h`, the plane across the axis within 1 µm and
  parallel to 1e-9), straight along the sketch's normal, or by an ordinary
  feature's hole (`rederive::adapted`); the sheet is then `rederived`. A
  body point lies on the roll's chart when `RolledEmbedding::coordinates`
  maps it back onto itself within 0.1 µm (not past the profile's ends);
  the material direction is the chart's tangent frame's. A cut's front
  edge is laid as a line where its 65 laid points lie on one (0.1 nm, in
  order), otherwise as the spline through them; its walls must be square
  to the sheet as on a lofted flange (0.01 mm), so a cut through a curved
  region from a straight sketch is refused in words. The Flat Pattern is
  the chart with its holes (`curved::developed`).
- **Curved regions of a roll** (mitcad#5373, `roll::curved_side`,
  `lofted_cut.rs` `Through::Wrapped`). A line piece of the section that is
  not at constant `h` turns into a cylinder (constant `r`) or a cone (its
  apex where the line meets the axis, half angle `atan(|dr| / |dh|)`);
  its front, or its back (the line moved `t` along the back normal), is a
  surface a developed cut may be drawn on. A sketch plane touches it when
  its normal is the surface's at an angle within the roll's turn
  (`|n . axis - n_h| <= 1e-6`, the rest that angle's radial direction
  times `n_r`) and its origin lies on the plane through the line there
  (1 µm); a sketch on a curved face matches when its development's axis
  is the roll's and its cylinder's radius (1 µm) or its cone's apex and
  half angle are the surface's. The cut is the kernel's wrap
  (`features::developed::wrapped_regions`, `EmbossWrapSpec`): a cylinder
  from the sketch plane itself (it is parallel to the axis), a cone from a
  carrier frame in the plane through the touching line parallel to the
  axis, the sketch's coordinates across the line and along it carried
  over and its origin at the height of the sketch origin's foot on the
  line, so the development laid against the cone there is the touching
  plane. Each region is wrapped twice, sunk `t + over` towards the other
  surface and raised `over` out of the touched one (`over = min(0.01 t,
  0.01)`), joined into one tool and cut: the tool lies clear of both
  surfaces and its walls stand along the normals. Every sampled point of
  the regions must fall within the line across the roll (1 µm), else the
  cut is refused in words (it would cross an arc). The sheet is then
  `rederived`: the chart gets the cut by the roll's map (chart x the angle
  times the neutral radius), so a circle on a cylinder of radius `R`
  becomes an ellipse stretched `R_n / R` along the roll.
- **Corners** (mitcad#5373). Fillet and Chamfer on an edge through the
  thickness come to `rederived` as an ordinary feature's change: at a
  corner of a flat facet (its walls along the profiles and across the
  rulings stand square to it) or of a roll's flat region (the start or end
  face and the cylinder at the profile's end, both containing the axis'
  direction) the new face is square to the sheet, and the blank loses the
  corner, exactly by a facet's map, by the roll's map on a roll. Corner
  Round and Corner Chamfer take these corners since mitcad#5792 (below).
- **Across Bends, picked corners, the picked face, a joined roll**
  (mitcad#5792).
  - *Across Bends* (`lofted_cut::cut_across`): the sketch is laid into
    the chart (`ChartMap`: a lofted facet's isometry, or a roll region's
    map extended along the roll), its profile followed there and carried
    across the listed folds or arcs (`listed_bends`; folds and arcs not
    listed but crossed refuse, `folds_crossed`, `arcs_crossed`). Each
    profile segment is sampled (64 points), each point taken to the front
    at a little past the front and to the back a little past the back
    (`Developed::extended`, a lofted chart extended past its triangles
    barycentrically), and the two rows joined by `Kernel::ruled_bands`
    into a tube of cubic Hermite B-splines; `split_body` parts the body
    by it and the piece holding the stationary side's material stays.
    The sheet is re-derived (`rederived`) as for any cut. On a fold's
    bend the rulings' triangles are chords of the bend, their normals up
    to half a step off the bend's (about 0.012 mm through 2 mm on a quarter
    turn of 128 steps, over the 0.01 mm square test): there the tube's
    points and the square test take the two rulings' directions mixed by
    where the point lies (`in_bend`, `bend_pair_at`, `bend_normal`), and
    the result's edges are located on the triangles between the rulings'
    own front points (`bend_located`): moved along one ruling's direction,
    as `located` moves them, the second front point lies 0.0125 mm aside,
    and a back edge across the bend misses the 0.1 µm depth test. A
    slanted refusal says how far off square the wall it found is. Where
    a profile crosses a line the chart's map turns at (a bend's tangent
    lines, a sharp fold, a roll's boundary between a flat region and an
    arc: `Developed::kinks`), its image turns too, at the front and the
    back by different angles, as only the bend stretches them. A tube
    smoothed over the turn between equal steps leaned 0.015 mm out of
    square; a tube with a crease on the turn left the front edges on a
    contour roll unclosed. The tube therefore stays smooth and has two
    steps 0.025 mm either side of each crossing (`kinked_steps`, `TURN`),
    which take the turn within 0.05 mm: about a micrometre out of square.
    The front edges of a cut that crosses from face to face end at the
    kernel's vertices only within its tolerance: laid into the chart,
    each chain's edges are made to meet exactly before its loops are
    closed (`snapped`). Picks of a
    fold's or an arc's face answer `fold` (`pick::fold_of`), the Flat
    Pattern's numbering of its bends.
  - *Corner Round and Corner Chamfer* (`corners::developed_body_corners`,
    `lofted_cut::trimmed_corners`): the corner's sides are the chart's
    outline curves; the edge through the thickness at their shared
    vertex (its front and back points within 0.01 mm) is filleted or
    chamfered by the kernel (a chamfer by distances or distance and angle
    from the incoming side's wall), and the sheet re-derived.
  - *The Flat Pattern by the picked face* (`FlatPatternDef::face`,
    `flat::picked_point`): the face's centroid moved onto it; a lofted
    flange lays the blank in the frame of the rulings' triangle holding
    it (`lofted::facet_frame`), a roll in the frame touching it there
    (`curved::developed`).
  - *A joined roll* (`Developed::Plane`, `Developed::all`): its sheet's
    flat panels are charts of their own beside the roll's; `rederived`
    lays the front edges met on each chart into that chart (slots offset
    by `CHART_SLOTS` per chart) and checks their squareness there. Sheet
    Cut takes sketches on either (`rolled_cut`, `panel_side`); Across
    Bends stays refused on it (the bend to the sheet and the roll's arcs
    as one carried profile).
- **Tests.** `pick_tests.rs` (the lofted names; a roll's front and back
  names and its walls refused), `roll_tests.rs` (`flat_side` on a ring
  and a cylinder; a mock roll's faces picked as its panel),
  `lofted_cut_tests.rs` (a roll's points located on its chart and back, a
  radial edge laid as a line, a circle as a closed spline, laid points on
  a line), `cli.sheet_lofted_flange_sheet_features` (the lofted faces as
  picks), `cli.sheet_contour_roll_cut` (a ring: a developed Sheet Cut, a
  straight one and an Extrude's hole, each a loop of the blank of the area
  the chart's map gives; a sketch off the flat regions and a slanted cut
  refused) and `ui-sheet-lofted-flange-cut` (Sheet Cut and Flat Pattern
  picking a lofted flange's face). mitcad#5373: `roll_tests.rs`
  (`curved_side` on a cylinder and a cone, front and back, a curved face),
  `cli.sheet_contour_roll_curved_cut` (a U section: circles on its
  cylinder and its cone), `cli.sheet_contour_roll_dressups` and
  `cli.sheet_lofted_flange_dressups` (Fillet and Chamfer at the corners;
  Corner Round and Corner Chamfer refused).

### Bead (mitcad#2645)

A bead is a stiffening rib pressed into one flat panel along a centre line
of sketch lines and arcs (`sheet_bead`, reference/sheet-metal.md "Bead"). It is a form,
not a development: the blank stays flat and the Flat Pattern draws the
bead on it, while the folded body has the bead pressed in with the sheet's
thickness kept.

- **What the sheet keeps.** The sketch lies on the panel's front or back
  surface (the bead's face, `side`); its lines and arcs are mapped into the
  panel's chart and joined end to end into chains (several chains are
  several beads of one feature). The state keeps the bead as an overlay of
  its own kind, `SheetOverlayKind::Bead` (`sheet/bead.rs`: the panel, the
  face, the chains, the resolved section), which, unlike the straight cut
  and change overlays, keeps the developed form: Unfold, Refold, Fold,
  Bend, Perforate and the Flat Pattern do not refuse it. Every rebuild
  (`folded/cut.rs` `with_overlays`) presses it again where the panel lies
  then (`folded/bead.rs` `remade`), so it moves with Unfold and Refold and
  follows a flange elsewhere on the sheet. Mirrors and patterns of the body
  carry it in the chart; a joined copy renames its panel with the others.
- **The section** (`sheet/bead.rs` `BeadSection::section`). Across, in
  the plane of `s` (across) and `z` (the press direction from the face),
  the face's curve is the profile's polyline (round: one arc through the
  lips and the depth) with every corner rounded so that the bend's inside
  radius is `radius` (default the rules' bend radius): a corner whose
  inside is on the face has `radius` on it, one whose outside is on the
  face `radius + thickness`; a U's bottom is a half circle of the width on
  the face. The other surface is that curve offset by the thickness
  towards the material, piece by piece (lines parallel, arcs concentric),
  so the two are a thickness apart everywhere and leave their planes at
  the same half width. A run-out's ramp along the centre line is built the
  same way from the polyline face, end, crown.
- **The solid** (`folded/bead.rs` `tools`). Two tools: the region between
  the face's plane and the face's curve, and the region between the other
  plane and the other curve, each reaching half a thickness past its plane
  away from the press direction. They are swept along each line (a prism)
  and turned about each arc's centre; at a corner between two lines the
  half section turns about the corner on its outer side by the angle the
  centre line turns (the region where the corner itself is nearest), and
  at a round end it turns half a turn; a run-out's prism is intersected
  with the region under its ramp swept across. The pieces of each tool are
  united. Standing out, the face's tool is joined and the other's cut;
  pressed in, the other's is joined and the face's cut: in both, the
  material left between the two curves is the band of constant thickness,
  and where two legs overlap (the inner side of a corner) the deeper of
  their surfaces wins on both sides. Only existing extrusions,
  revolutions and booleans are used; the input shapes are not modified.
- **Checks** before any geometry, in words: the sketch on a flat face, the
  chains (no branch, no doubling back), arcs wider than half the bead,
  run-outs held by the lines at the ends, the outline closing at every
  corner, the centre lines on the panel's material, and the bead clear of
  the panel's other beads by its half width (at a run-out end by the
  ramp's foot) and of the bends' ports unless it runs across them (below,
  mitcad#2748); free edges may cross it (below). The
  volume a bead adds less what it removes is kept; a rebuild that brings a
  bend near the bead, or changes another volume, is refused by the
  feature that rebuilds, with the reason.
- **The Flat Pattern** (`flat.rs` `FlatBead`, `flat_dxf.rs` `BEAD`): per
  bead its outline on the face (the offsets of the centre lines by the
  half width, the inner sides cut back at corners, arcs about the outer
  sides of corners and the round ends, a line across at a run-out's foot)
  and its centre lines, in flat coordinates; `up` when it stands out of
  the viewed side. They are drawn on the DXF layer `BEAD`, not cut.
- **Free edges** (mitcad#2682, `folded/bead.rs` `check_clear`,
  `pressed`). The panel's edges are told apart: an edge joined to the
  rest of the sheet (a port of `joins`: a bend's seam) must stay clear of
  the bead by its reach, while a free edge (the outline, a hole, a cutout,
  made before or after the bead) may cross it. A free edge whose nearest
  distance to the centre lines lies within 0.01 mm below the half width
  or the reach (it runs along the lip without crossing) is refused, as
  the form would leave slivers. A bead that crosses a free edge has its
  joined tool intersected with the panel's chart regions extruded through
  the sheet (well past the bead on both sides), so it adds material only
  on the panel: the form ends square to the face at the edge, as a hole
  punched through a formed bead does; the cut tool is left whole (past
  the edge it cuts air). Its volume check is then the change the same
  tools make in a plate of the panel's regions and the thickness (the
  panel alone): equal within a millionth of the body, or other material
  of the sheet (a hem, a flange's wall) lies in the bead's way and it is
  refused. So a bead runs off the panel's edge (its end beyond the edge
  is simply left out), and a later `sheet_cut` or hole through a bead
  cuts through the form when the sheet is rebuilt. The Flat Pattern's
  outline and centre lines are split where they cross the panel's
  boundary (exact line and arc crossings, other curves by points) and
  kept where their middle lies on the material (`bead.rs` `kept_inside`).
- **Corners with arcs** (mitcad#2682). A corner may join lines and arcs
  alike: the solid already turns the half section about the corner from
  the end tangent of one piece to the start tangent of the next; the
  outline's inner side is cut back where the two offsets (lines or
  concentric arcs) cross nearest the corner, within both (`bead.rs`
  `crossings`, `along`, `part`).
- **Fold** (mitcad#2682, `folded/bead.rs` `folded_beads`, called by
  `bends.rs` `fold_panel`). The fold splits the panel into the
  stationary panel (its id) and the moving one (the fold's), whose chart
  keeps the panel's coordinates. A bead wholly on the moving side (its
  reach past the bend strip's far tangent) is given to the moving panel
  and folds with it; one on the stationary side or beside the line's
  extent stays; one the strip runs through is refused in words.
- **Across bends** (mitcad#2748, `folded/bead_bend.rs`). A bead whose
  reach comes to a seam of its panel (`reaches_bend`) is laid across the
  sheet: the sheet's state is developed with the panel fixed
  (`develop.rs` `reconfigure`, every bend open) and each face's chart is
  mapped into the panel's (`chart_maps`, `planar_map`), the maps the Flat
  Pattern lays the faces out with. Each line and arc is cut where it
  crosses a seam and each part given to the face holding its middle. The
  checks, in words: a part in a bend is a line crossing it from seam to
  seam at right angles (within a cosine of 1e-6); ends, corners and a
  run-out's ramp lie on panels, clear of every seam by the reach; every
  seam within the reach is crossed by a line; no free edge of any face
  within the reach (the free-edge clipping above is for beads on one
  panel); not off the material; clear of all beads of the sheet (theirs
  mapped into this chart). A bead pressed towards a bend's inside (`press`
  towards the back where the inside is the back, or towards the front
  where it is the front) needs `radius > depth`: the material at the crown
  reaches the radius less the depth from the axis; pressed outwards any
  radius above zero, and the tools' margin past the far surface is
  `min(t / 2, radius / 2)` for all parts so the cross-sections meet. Each
  part is pressed in its face's current place (`Placed` with the map from
  the panel's chart to the face's): a flat face (a panel, or a bend
  unfolded now) sweeps the section straight; a folded bend
  (`BendPlace::turn`) revolves it about the bend's axis from the smaller
  developed length by `(u1 - u0) / neutral radius`, the region's frame at
  the face's surface there with `x` along the axis and `y` radial (the
  press direction), so both surfaces of revolution keep the thickness
  between them and meet the panels' prisms at the seams. The volume check
  is the change the same tools make in the faces it runs on alone
  (`Across::faces_alone`: `sheet_shape` of those charts and the ports
  between them), so Unfold and Refold, which change the volume a bead in a
  bend changes, are not taken for material in its way. The Flat Pattern
  draws the outline and centre line in the panel's chart through the
  faces mapped into it (`on_sheet`: the seams do not split the drawing,
  free edges do), so the path in a bend has the bend's allowance as its
  length.
- **Not supported yet:** a bead across a bend at an angle (its section
  would follow a helix about the bend's axis) or by an arc, a bead across
  a bend crossing free edges of the faces, and
  a bead off a flat panel (a curved panel or a Lofted Flange's facets:
  `on_panel` takes plane charts only, and the Flat Pattern would have to
  develop the form on the curved surface).
- **Tests.** `core.model` `sheet/bead_tests.rs` (every profile both ways:
  the surfaces a thickness apart within 1e-9 mm, smooth, the band's area
  the face's length times the thickness; refusals; chains; the outline;
  corners with arcs cut back where the offsets cross; drawings kept on a
  region's material),
  `core.model.sheet` `sheet_bead_tests.rs` (mock kernel: the state, save
  and reopen, edit, Undo, the Flat Pattern's beads and the DXF layer
  `BEAD`, refusals in words, a bead off the plate's edge drawn on the
  plate and a corner with an arc accepted), `cli.sheet_bead` (OCCT: a straight round
  bead standing out, a quarter-arc trapezoid bead pressed in, an L-shaped
  U bead on a plate; their volumes, the crown and the surface under it
  measured a thickness apart, a thickness edit, the Flat Pattern's beads,
  a flange that rebuilds the sheet, a sheet cut through a bead, a bead
  near the flange's bend refused; on a second plate, mitcad#2682: a bead
  off the plate's edge, a corner between a line and an arc, a cut across
  a bead, a Fold carrying a bead to its moving panel, each measured a
  thickness thick; mitcad#2748 on a bracket: a bead across its 90-degree
  bend measured a thickness thick in the plate, the bend and the flange,
  its path on the Flat Pattern, and one pressed towards the bend's inside
  refused for the radius), `core.model` `sheet/folded/bead_bend_tests.rs`
  (a hand-built bracket: the parts and the faces' maps, the section placed
  in the panels and turned in the bend checked against the faces' charts
  and a thickness apart within 0.000001 mm, the radius refusal and the
  other refusals, the Flat Pattern's path at its developed length) and
  the UI test `tools/ui-scripts/sheet-bead.mitcad-ui` (Linux, Windows,
  macOS).

### Sheet Cut to a plane (mitcad#2675)

An extrusion's cut through an inclined flange keeps the sheet (the
adapter re-derives it, with a warning where the walls differ), but its
wall follows the cut's direction. Trimming flanges to a height needs a
cut square to each wall: `sheet_cut` mode `plane` names a plane, the
panels to trim and the side kept (`flip`).

- **The line.** For each panel, with `k` the unit normal into the kept
  side, the chart's frame `(o, x, y)` on the front, `n` the frame's normal
  and `s` the parity's sign, the front keeps `k . (o + u x + v y - p) >= 0`
  and the back, a thickness `t` along `s n`, the same plus `t s (k . n)`.
  Both hold on the half-plane `(k . x) u + (k . y) v >= k . (p - o) +
  max(0, -t s (k . n))`: one straight line of the chart
  (`plane_trim::chart_cut`), the line of the surface that reaches further
  past the plane. The panel's walls are built normal to its chart, so the
  cut is square to the material; on a wall at angle `a` to the plane's
  normal the other surface's edge is `t cos a` short of the plane (0.342
  mm for 1 mm at 70 degrees). A panel parallel to the plane has no line:
  it is kept whole when both surfaces are on the kept side, else refused.
- **The trim.** The half-plane taken away, as a quadrilateral far larger
  than the panel (as Convert to Sheet Metal's rip `clip` builds it), is
  removed from that panel's chart alone (`trim`, the panel's ports bound
  again where their boundary survives whole), curves numbered `10 k` on
  for the `k`-th panel. The state is published as a developed cut's
  (`publish_pieces`), so the Flat Pattern, Unfold and later features see
  the new outline.
- **First scope: free ends.** Before the trim, the ends of every port of
  the panel (its bend, a seam to a coplanar panel) are tested against the
  line: one in the part taken away is refused (the bend can only be cut
  with its bend opened, which a developed Sheet Cut does). A panel left
  without material is refused; one the plane does not reach stays with a
  warning. Messages say what is wrong in words and paint the panel's
  front face; the panel's id is in the detail.
- **Tests.** `plane_trim_tests.rs`, `sheet_cut_plane_tests.rs` (mock
  kernel) and `cli.sheet_cut_plane`: four flanges at 70 degrees (t = 1,
  r = 1, K = 0.44, position edge, offsets 5) on a 100 x 80 face reaching
  z = 50, one cut to the plane z = 30: each cut face's normal along its
  wall, its edges at 30 and 30 - cos 70, the body's box, the Flat
  Pattern's bounds `100 + 2 (BA + L')` by `80 + 2 (BA + L')` with `L' =
  (28 + cos 70) / sin 70`; the plane moved to 25; flanges of tangent
  length `L'` the same volume as the trimmed ones; a 90-degree wall cut
  on the plane on both surfaces; the bends and a whole face refused.
- **The command and its UI test (mitcad#2733).** Sheet Cut's Type To
  Plane builds `mode: plane`; its Type Straight builds `mode: straight`
  (profiles of one sketch, the body, `extent` through all or a distance,
  `flip`), so a straight cut, such as the `.ipt` import's, loads in its
  own mode rather than as a developed cut without its stationary panel.
  The preview is the trimmed sheet without a marker of the kept side: a
  panel with a port can keep only the side that holds it (the other is
  refused by the free-ends test above), and on a panel without one the
  trimmed preview shows what remains, which Flip swaps.
  `tools/ui-sheet-cut-plane-test.sh` runs the cut of
  `cli.sheet_cut_plane` through the panel (the four walls picked in the
  view, the plane in the Browser), moves the plane to 25 and checks the
  cut faces' boxes and the Flat Pattern's bounds against the CLI test's
  numbers, reopens the cut (Flip refused in words) and reopens a straight
  cut as Straight.

### Contour Roll (mitcad#3126)

A rolled sheet made from an open profile turned about an axis, not only
by converting a solid's cylindrical or conical face
(`features/sheet_contour_roll.rs`, `sheet/folded/roll.rs`; the JSON in
`reference/sheet-metal.md` "Contour Roll (mitcad#3126)").

- **Profile and section.** The curves (lines and arcs of one sketch) are
  read in the half-plane of the axis line, `[r, h]`: `r` from the axis
  towards the profile, `h` along it. The profile is the sheet's surface
  on the rules' reference side and the material lies on the chosen side,
  as for the Contour Flange: a corner between two lines becomes a bend of
  the rules' radius whose virtual sharp is the corner (front radius `r +
  t` turning towards the material, `r` turning away, the lines set back
  by `rho tan(a/2)`); arcs stay as drawn and must be tangent to their
  neighbours. The section is the profile, its offset by `t` towards the
  material (arcs change radius about their centres) and the two ends; it
  must stay clear of the axis.
- **Body.** The kernel's `revolve` of the section, in the frame
  `(radial_start, axis)`, about `radial_start × angular_direction`, so
  that the roll turns from the sketch's plane towards
  `angular_direction` (the sketch's normal; Reverse: against it). A full
  turn is `2π − gap / R` (the seam's gap at the neutral radius `R`).
  Nothing is built by the sheet construction: the FFI refuses a
  `rolled` chart, as a lofted one.
- **Chart.** One panel, `SheetEmbedding::Rolled`
  (`model-base/src/sheet_rolled.rs`). Chart y runs across the blank along
  the developed profile (a line its length, an arc `|sweep| (r_in + K t)`);
  chart x along the roll, `phi R`. A chart point is the front profile's
  point at y, moved `depth` along the profile's normal towards the back,
  turned by `x / R` (`RolledEmbedding::point`; `coordinates` is its
  inverse, `tangent` the frame the Flat Pattern lays the blank in through
  `curved::developed`). It is not an isometry of the folded surface: the
  blank is what is rolled, and the method decides at which radius its
  length is kept.
- **Unroll methods.** `k_factor`: `R` is the mean over the blank's width
  of the distance from the axis of the profile's neutral line (on a line
  the K-factor through the sheet from the side facing the axis; on an arc
  the arc's own neutral radius about its centre), so a single line along
  the axis gives the K-factor's neutral radius of the roll exactly;
  `developed_length`: `R = L / angle` (a full turn `(L + gap) / 2π`);
  `neutral_radius`: `R` given. Lines at an angle to the axis (cone and
  flange parts) are stretched or compressed by the roll; the blank keeps
  the length at `R` only, as a roll formed on rolls does.
- **Flat Pattern.** `curved::developed` lays the chart flat (one panel, no
  bends of the sheet state); each arc of the profile is a `FlatBend`
  across the blank (`flat.rs`): its inside radius, its angle (positive
  when its inside is the back), its allowance the arc's developed width,
  the centre line and the tangent lines from x = 0 to the blank's length.
  The developed solid's front and back faces of the roll are divided at
  the tangent lines (mitcad#5719, "Contour Roll: tangent lines, the
  blank's faces and Unfold" below).
- **Other features.** `folded::read_any` refuses a rolled sheet in words
  for every sheet metal feature but Sheet Cut and Unfold with no bends;
  the sheet is changed by editing the contour roll. Sheet Cut and the
  holes and cuts of ordinary features through its thickness are taken
  (mitcad#5356, see "Faces as picks, and Contour Roll's cuts" under Lofted
  Flange). Unfold lays the whole roll flat and Refold rolls it back
  (mitcad#5719, below); an Unfold with Bends opens chosen arcs and keeps
  the others rolled (mitcad#5722, below). Flanges on its edges and
  corners are follow-ups.
- **Tests.** `roll_tests.rs`, `sheet_rolled.rs`'s own test,
  `sheet_contour_roll.rs`'s checks and `cli.sheet_contour_roll` (see
  `reference/sheet-metal.md`).

#### Joined to a sheet's edge (mitcad#3216)

With `body`, the roll joins that sheet (`reference/sheet-metal.md` "Contour Roll joined
to a sheet's edge (mitcad#3216)").

- **The edge.** The profile is one line on the end face of a free straight
  edge of a planar panel (`roll::edges_along`: both ends within the
  thickness at one depth, the edge's `PortFrame` coordinates `m ≈ 0`,
  `0 ≤ n ≤ t`, and `e` from 0 to the edge's width, within `1e-6` mm, the
  rounding Bend Edges allows). Part of an edge, another depth at each end
  or several edges are refused in words. The rules are the sheet's.
- **The bend.** The roll's start direction `angular_direction` (the
  sketch's normal, or against it) is measured in the edge's port frame:
  `a = atan2(d·n, d·m)`. `a ≈ 0` (within `1e-9`): a plain seam between the
  panel's edge and the roll's start; else a bend of `a` (positive towards
  the back, as a flange's) at Flange's position `edge`
  (`bends::construction` at 0: the panel keeps its material), of the rules'
  radius or the roll's `radius`. The roll's front-to-back direction at its
  start must be the panel's carried through the bend,
  `−sin a m + cos a n`; otherwise the material lies on the other side and
  the roll is refused.
- **The roll's place.** The roll is revolved as drawn but translated
  across the edge (no component along it) by the vector from its front
  start point to the bend's far tangent line (or the edge itself): the
  `RolledEmbedding`'s `centre` moves with it. The profile on the edge is
  where the roll would start without the bend.
- **The sheet.** `bends::add_roll_join` adds the bend strip and the
  rolled chart with their ports (the roll's side `g53`, its chart y mapped
  onto the edge's axial coordinate, stretched by the width ratio, which is
  1 within `1e-6`). The body: the sheet construction builds every chart
  but the rolled one (and no port to it), the result goes through
  `cut::with_overlays` and is joined with the revolve; the join must be
  one piece whose volume is the two volumes' sum (no overlap).
- **Flat Pattern.** From a planar fixed panel, `develop::reconfigure`
  opens the bends and carries the rolled chart rigidly with the bend's
  far side; `roll::develop_joined` then replaces each rolled chart with
  the plane touching it at chart `(0, 0)` (`RolledEmbedding::tangent`),
  where the straight start lies on the developed bend's far tangent line.
  The blank is then built by the sheet construction from planar charts as
  for any sheet. A rolled fixed panel in a joined sheet is refused by
  `curved::developed`.
- **Tests.** `roll_tests.rs` (`a_joined_rolls_profile_runs_along_a_whole_edge`,
  `a_joined_roll_starts_where_its_bend_ends`), `sheet_contour_roll.rs`'s
  checks, `cli.sheet_contour_roll_join`.

#### Along a path, and the K-factor across the section (mitcad#5243)

GitHub #1707 asked for a bent section (a U or L channel bent on a press
brake) rolled along a larger curve of lines and arcs, with a K-factor of
its own for the roll and one blank. With `path` (`reference/sheet-metal.md` "Contour
Roll along a path (mitcad#5243)") in place of `axis` and `angle`:

- **The path.** Lines and arcs of a planar sketch other than the
  profile's (`roll::chain` with the path's words), ordered as picked and
  turned so that the path starts at its end on the profile's plane (within
  `1e-6` mm; the other end on it reverses the chain). It must leave the
  plane along its normal (`|T × n| ≤ 1e-6`) and run on tangent from each
  curve to the next (a turn above `1e-6` rad is refused naming the
  ordinal of the two curves).
- **The section.** The profile is read in the section's coordinates `[a,
  b]`: `a` along `L = N × T` (the path's left, `N` the path sketch's
  normal, `T` its start direction), `b` along `N`, from the path's start
  (a `HalfPlane` with those axes); bends, offset and front as about an
  axis (`roll::built_section`, shared by both).
- **Each arc.** A left turn (positive sweep about `N`) has its axis at `a
  = R`, a right one at `a = -R`; the section's least and greatest distance
  from it are `Rin = R - max a`, `Rout = R - min a` (left) or `R + min a`,
  `R + max a` (right), the thickness included; `Rin ≤ 0` is refused.
- **Unroll.** `k_factor`: each arc's mean distance of the front's neutral
  line from its axis (the front mirrored or shifted into the arc's
  half-plane, then `neutral_moment` as about an axis); `section_k_factor`:
  `Rin + K (Rout - Rin)` for every arc, K default 0.85, also offered about
  an axis (`Rin`, `Rout` the section's least and greatest `r`);
  `developed_length`: the one section K for which the lines plus the arcs
  give the length, `K = (L - Σ lines - Σ θ Rin) / Σ θ (Rout - Rin)`;
  `neutral_radius` refused.
- **Body.** The kernel's sweep of the section along the path's curves in
  the frame `(origin, L, N)`, `PathFrame::ConstantBinormal(N)`, the
  profile at the path's start (`extent1` 1).
- **Chart.** The rolled embedding with `path` (`RolledRun`s: chart x
  `from`, `to`, an arc's signed `turn`, `radius`, `neutral_radius`,
  `inside`, `outside`); `centre` the path's start, `axis` `N`,
  `radial_start` `L`, `angular_direction` `T`, `neutral_radius` 0.
  `RolledEmbedding::point`, `tangent` and `coordinates` walk the runs
  (a straight run translates the section along its direction; an arc
  turns it about `N` through its centre by `x / neutral_radius`);
  `coordinates` takes the run whose section holds the point nearest the
  profile.
- **Flat Pattern.** As about an axis, plus a `FlatBend` per arc of the
  path from the blank's one edge to the other at the run's start and end
  and its middle: its inside radius `Rin`, its K-factor `(neutral - Rin) /
  (Rout - Rin)`, its allowance the run's length, its inside on the front
  when the front faces the axis in the middle of the blank.
- **Not joined.** A roll along a path makes a sheet of its own (`body`,
  `gap` and `angle` refused with `path`).
- **Tests.** `roll_tests.rs` (`a_u_channel_runs_along_a_path_of_line_arc_line`,
  `an_l_section_runs_along_a_path`,
  `a_path_of_two_arcs_rolls_each_about_its_centre`,
  `the_section_k_factor_places_an_axis_rolls_neutral_radius`),
  `sheet_rolled.rs` (`chart_points_follow_the_path_and_come_back`),
  `sheet_contour_roll.rs`'s checks and `cli.sheet_contour_roll_path`.

### Extend and Joins that stay sheet (mitcad#3117)

GitHub #1057 asked for an Extend, and for material added with a sketch and
Extrude to stay sheet metal, so that Flange and Fold take it.

- **Extend** (`sheet_extend`, `sheet/folded/extend.rs`) moves a straight
  free edge of a flat panel outward in the panel's plane by `distance`,
  square to the edge (outward: right of the edge's direction, the material
  being on the left of every loop). The strip is the rectangle between the
  edge and its new place in the panel's chart, its curves generated curves
  of the feature (`/2` the new edge, `/1` and `/3` its sides), united with
  the chart by the trim with lineage as a joined Face is; a panel of the
  plane it then meets is merged as the adapter merges one
  (`merge_coplanar`). It is no new panel and no new seam: Flange, Hem,
  Fold, Unfold and the Flat Pattern take the new edge and the strip as the
  panel's. The edge must belong to a flat panel and be straight and free
  (not a bend's port); the strip alone, built by the sheet construction,
  must not overlap the body (`Kernel::interferences`), so a strip that
  would run into the panel's own material or a wall or bend is refused in
  words, as are the other cases.
- **Joins that stay sheet.** The adapter's rule is unchanged: added
  material stays sheet where the result's faces on a panel's front surface
  give it, it goes through the thickness with walls normal to the
  material, and it touches that panel (`derive`, mitcad#242). The reported
  case (a sketch on the sheet's face, a profile sharing part of an edge,
  Extrude Join by the thickness into the sheet) is such material; what was
  missing was a stable name for its edges: the outline's edges were
  generated curves numbered in the order of the result's faces. The edges
  of an Extrude's added material that lie on its profile curves now keep
  those sketch curves' identities (`sketch_identities`), as a joined Face's
  do, so a Flange on the added material's far edge names a sketch curve a
  recompute or an edit keeps. A sketch curve the sheet already has gets
  pieces after its own.
- **When it cannot stay sheet, it says so first.** An Extrude Join the
  adapter cannot take still makes the body an ordinary solid; the Extrude
  now has a remark in words that its preview shows
  (`sheet/rederive_words.rs`): the added material (the result less the
  body before it) is measured, face by face, against the flat panels'
  front and back surfaces (the panels whose thickness it reaches first):
  outside the thickness (extruded away from the sheet: "Extrude it the
  other way, into the sheet"), thinner or thicker than the sheet ("Extrude
  it by the sheet's thickness"), tapered, in no flat face's plane, or in a
  panel's plane but touching none; each points to Face and Extend. The
  invalid sheet keeps that reason in place of the rebuild's volumes;
  a more precise reason of the adapter (material added across a bend) is
  kept.
- **Joins in a wall's plane beside another wall** (mitcad#5114, cloud
  report #1965; reference/solid-features.md "Joins in a wall's plane beside another
  wall"). A Join drawn on a flange wall up to a slanted wall's outside
  surface stays the wall's material: added material is a flat face's only
  where the result's faces on its back surface cover it too
  (`through_thickness`), so the Join's side lying in the slanted wall's
  front plane is no longer read as material of that wall. The words tell
  a piece's own sides from the faces it shares with the body before it:
  a taper of its own sides keeps "not square", and square sides ending
  against a bend or wall at an angle say that the material runs into that
  feature, pointing to Corner Seam (`Misfit::RunsInto`). Re-cutting
  reliefs a Join fills and ripping a Join from a wall it runs into came
  with mitcad#5177 (next item). Tests: CLI `sheet_extrude_join_wall`,
  `rederive_words.rs` unit tests.
- **What a Join gives up to stay sheet** (mitcad#5177, follow-up of
  mitcad#5114; reference/sheet-metal.md "What a Join gives up to stay sheet metal").
  Before an Extrude Join's material in a flat face's plane is united with
  the face, the adapter (`sheet/rederive_gaps.rs#give_up`, called from
  `derive_walls`) takes from it:
  - the reliefs it fills: the rules' corner relief at each corner of a
    face of the plane where a Flange's corner cuts it
    (`folded/relief.rs#corner_relief_tools`, the corner found by the two
    bends' seams ending at it, as the relief leaves them), and the bend
    relief of each bend leaving such a face at both ends of its seam (the
    bend's feature's own relief, else the rules', as `relief_tool` cuts it
    for a Flange; `bend_relief_tools`). Only the Join's own material is
    cut: the sheet before it keeps all its material, so a relief is cut
    only where the Join filled it, or where its material runs on past a
    bend's end beside it;
  - a corner gap from each wall it runs into with no bend between them:
    all of the added material lies on one side of that wall's thickness
    and some of it touches the wall's surface over its material
    (`rip_from`). What lies past the line beyond which its front or back
    would come nearer to that surface than the gap is cut, square to its
    own face; the gap is the sheet's thickness, as Corner Seam's default.
    The place is recorded as a corner gap of the sheet (`SheetGap`,
    mitcad#2098) between the face that holds the kept material and the
    wall, along the line where they touched, as Convert to Sheet Metal's
    rips and Corner Seam record theirs. Material that runs into a wall's
    thickness, or across a bend, is not cut and keeps the reasons above.

  The body is then the re-derived sheet, which must be the Join's result
  less the cut material: the result less the prisms of the cut regions
  through the thickness, less what the body before the Join had there
  (`expected`). The Extrude's remark says what was given up (`The added
  material runs into another wall of the sheet with no bend between them:
  it is ripped from that wall by the sheet's corner gap, the sheet's
  thickness, so the body stays sheet metal.`, `The added material fills a
  relief beside a bend: the relief is cut again, so the body stays sheet
  metal.`). A Join whose material only filled a relief adds nothing. The
  adapter's other callers (a pattern's copy joined to a sheet, Sheet Cut's
  straight first choice) do not cut: only an Extrude Join does, and a
  sheet that would differ from their result is refused there. A Corner
  Relief feature's own relief at a corner it names is not cut again.
  Tests: CLI `sheet_extrude_join_gap` (a Join running a flange wall on
  into the joined wall beside it, ripped by the gap of 2 with the gap
  recorded; a Join filling the rules' corner relief, which is cut again;
  the Flat Pattern), CLI `sheet_extrude_join_bend_relief` (a Join over the
  rules' bend relief beside a Flange's end adds nothing; the volume and the
  Flat Pattern's area are as before), `rederive_gaps.rs` unit tests (the
  cut line, walls clear of or beside the material, a half-plane clip).
  Corner Seam with Extend Corner is no stand-in for such a Join where a
  wall meets a sloped wall (CLI `sheet_corner_seam_sloped_wall`, the
  sheet of the report of mitcad#5114). The seam's corner line follows the
  slope, and the wall runs on square to it, so it gains a slanted
  four-sided piece rather than its full height up to the sloped wall's
  outside surface.
- **Tests.** CLI `sheet_extend` (a flat sheet's edge extended, its Flat
  Pattern, a flange on the new edge, the distance edited, a curved edge
  refused), `sheet_extend_folded` (a flange's wall extended and flanged
  again, both bends developed, the edge where a bend starts refused),
  `sheet_extend_overlap` (an edge of a U that would run into its other
  arm), `sheet_extrude_join` (the reported case flanged on its sketch
  curve, a Join on the sheet's front surface, one extruded out of the
  sheet with its remark); the UI test of the command.

### Punch (mitcad#3121)

Punch places forms of a small built-in library at points of one flat
panel (`sheet_punch`, reference/sheet-metal.md "Punch"): louvers, dimples, knockouts,
lances and flanged holes. Like a bead it is a form, not developed: the
Flat Pattern keeps the blank flat and draws the forms, while the folded
body has them pressed in with the sheet's thickness.

- **The punch** (`folded/punch.rs` `punch`). The sketch lies on a panel's
  front or back surface; its points (sketch points, centres of circles
  and arcs, or coordinates) are mapped into the panel's chart, the first
  one deciding the panel, every one on its material. The forms' `u` axis
  is the sketch's x axis turned by `angle`, mapped into the chart; `v` is
  `u` a quarter turn counter-clockwise seen from the side the forms stand
  out of (`w x u` in 3D, so a louver's open side does not depend on the
  chart's parity). The state keeps it as an overlay of its own kind,
  `SheetOverlayKind::Punch` (`sheet/punch.rs` `SheetPunch`: the panel, the
  standing side, the points, the axes, the resolved sizes, the Flat
  Pattern's choice, the clearance, the thickness); `develops()` is true,
  so Unfold, Refold, Bend, Perforate and the Flat Pattern do not refuse
  it. Every rebuild (`with_overlays`) presses it again where its panel
  lies then (`folded/punch.rs` `remade`), after the checks, and refuses a
  rebuild that changes another volume than it did when it was made.
- **The forms' frame and sizes** (`sheet/punch.rs`). Each form is built in
  its frame at its point: `u`, `v`, and `w` out of its standing surface
  (the sketch's face for `direction: out`, the other surface for `in`),
  the material between `w = -t` and `w = 0`. Sizes are measured on the
  standing surface. Defaults: a dimple's draft 30 degrees and the rules'
  bend radius; a collar's draft 0; a knockout's two tabs twice the
  thickness wide and slots the thickness wide; the clearance twice the
  thickness and the bend radius.
- **The solids** (`folded/punch.rs` `tools`). Two tools per form, as a
  bead's: the region between the standing surface's plane and its curve
  (joined) and the region between the other surface's plane and its
  curve, the standing curve offset by the thickness into the material
  (cut), each reaching half a thickness past its plane away from `w`; the
  material left lies between the two curves, a thickness apart. A
  **louver** is the common part of its section across (a line from its
  closed side on the face to `height` at its open side; the surface under
  it the line offset by `t`, from where it meets the other surface's
  plane to the open side) swept along `u`, and its section along (the
  face rising at 45 degrees from each end to `height`, the surface under
  it the polyline offset by `t` with mitred corners) swept along `v`:
  where the hood under the open side stands above the face's plane, the
  cut tool reaches through the sheet and the louver is open. A **lance**
  likewise, its section across a flat top at `height`, sheared along both
  sides; a height below the thickness leaves the bridge joined to the
  panel through its walls (a half-shear). A **dimple** turns its half
  section a full turn about `w`: the face's curve (the lip round, a wall
  slanted by the draft, the top round, a flat top) rounded as a bead's
  section with the inside radius `radius` (`radius + t` where the face is
  outside), the other surface its offset. A **knockout** cuts its slots
  (an outer and an inner arc and two radial lines between tabs) through
  the thickness. A **flanged hole** joins a collar (inner surface from the
  hole's radius at the top `height`, slanted out by the draft, the wall
  `t / cos(draft)` wide across) and cuts the hole through the collar and
  the sheet, a full turn each. The tools of all points are united, then
  joined and cut once.
- **The checks** (`folded/punch.rs` `check_clear`). Each form's footprint
  (a louver's or a lance's rectangle, a round form's circle of its reach:
  a dimple's lip, a knockout's slots' outside, a flanged hole's collar
  outside or hole at the far surface, whichever is larger) must lie on
  the panel's material: its point inside, no free edge within 0.01 mm or
  inside it. A bend's seam must stay `clearance` or more from it. Forms of
  the punch and of the panel's other punches may not overlap (within
  0.01 mm), nor come within a bead's reach of the panel's beads.
- **Fold** (`folded/punch.rs` `folded_punches`, called by `fold` beside
  `folded_beads`): a punch whose forms all lie on the moving side goes to
  the moving panel; one the bend strip runs through, or with forms on
  both sides, is refused.
- **The Flat Pattern** (`flat.rs` `FlatForm`, `flat_dxf.rs` `FORM`): per
  punch its form, its Flat Pattern choice, `direction` (`up` when the
  standing side is the viewed one), its points and its curves in flat
  coordinates: `formed` the outline and inner lines (a louver's or a
  lance's rectangle and the two creases where its ends reach the top, a
  dimple's lip and the edge of its flat top, a knockout's slots, a
  flanged hole's collar base and hole), `footprint` the footprint only,
  `mark` a cross along `u` and `v` of half its reach, at most 2.5 mm a
  side. `drawing_with_punches` draws them on the layer `FORM`, which the
  drawing has when there are some; the blank's contours and bend lines
  are as without forms.
- **Forms of the user's own** (mitcad#3265, `folded/punch.rs`
  `component_tools`): `form: component` takes a component's body (`tool`,
  as a rule a library part with options) as the form's outside, read in
  its component's coordinates, which are the form's frame (X `u`, Y `v`,
  Z `w`), and presses it in a thickness thick as a dimple is: the tool is
  joined (less what reaches below the sheet's middle) and the region
  under its surface moved a thickness into the material is cut, made as a
  box from the other surface's plane less the air outside the tool grown
  by the thickness (`Kernel::offset_solid` of a box from the face less
  the tool: the face's plane goes to `w = -t`, the tool's surface a
  thickness in, its corners sharp, so the material left is a thickness
  thick across the form). An optional `cutter` body is cut as it is. Both
  are made once in the component's frame and placed at every point
  (`transform_shape`, the joined tool's faces `inst<2k-1>`, the cut's
  `inst<2k>`). The punch reads the bodies where it stands in the
  timeline, so a change of the component's options moves the forms. The
  shape keeps the bodies and the box the form covers (`min`, `max`: the
  tool's box grown by the thickness, with the cutter's), its footprint for
  every check; the punch keeps its `outline` (the tool's section just
  above the face and the cutter's at the sheet's middle, as lines, arcs
  and circles), which the Flat Pattern draws formed.
- **Vertices as points** (mitcad#3265, `folded/punch.rs` `place`): a
  vertex of a body of the punch's component on a panel's front or back
  surface (within 0.00001 mm) and material is a point; with sketch points
  every vertex must lie on the sketch's panel, with vertices only the
  first decides the panel and the standing surface, and `angle` turns
  from the face's own x axis (`DatumPlane::on_plane`).
- **On screen**: a sheet shown flat draws the `flat_pattern` query's
  `forms` on the pattern's viewed surface (`MainWindow::showFlatForms`).
- **Not yet**: a form across a bend, on a curved face or on a Lofted
  Flange's faces is refused.
- **Tests**: `core.model` `sheet/punch_tests.rs` (each form's surfaces a
  thickness apart within 1e-9 mm, the louver's opening, the knockout's
  slots, the footprints, outlines and marks in the chart, the size
  refusals), `core.model.sheet` `sheet_punch_tests.rs` (the mock kernel:
  the state, save and reopen, a size and a point edited, a dimple pressed
  in standing out of the back, the Flat Pattern's forms formed, as
  footprints and as marks with the DXF's `FORM` layer following, a sheet
  without forms unchanged, the refusals in words without ids) and
  `cli.sheet_punch` (OCCT: louvers and dimples at four points of two
  brackets' plates and flanges, each measured a thickness thick, the Flat
  Pattern's forms, a size and a point edited, a later cut rebuilding the
  forms, the DXF's form layer in the three ways, a dimple near a bend and
  one over an edge refused).

### Contour Flange on an edge (mitcad#3127)

GitHub mitcad/Mitcad#877; the JSON in `reference/sheet-metal.md`, "Contour Flange on an
edge". A cross-section's bends and walls added to a sheet along a straight
free edge, built as a flange whose bends and walls the section gives
(`sheet/folded/contour_flange.rs`, `bends::flange_section`):

- **The section on the edge.** The sketch's normal is parallel to the
  edge's axial direction `e` (within a sine of `1e-6`); its plane crosses
  the edge's line at `s` (within the edge, `0.001 mm` either side). The
  chain starts at the one line end within `0.001 mm` of the edge's corner
  line on the panel's front surface, or on its back (the front point plus
  `t n`); it is put in order from there (lines in any order; a branch, a
  line apart, a closed chain refused).
- **Bends and walls.** Each line's direction is the angle `phi` in the
  plane `(m, n)` (the port frame's outward and front-to-back directions),
  from `m` towards `n`; bend `k` turns by `phi_k - phi_(k-1)` (`phi_(-1) =
  0`), a flange's signed angle, as the flange's later bends are measured
  in the frame at the wall's far end, which turns with the section. The
  chain's surface is outside a bend towards the back if it is the front
  (`(angle > 0) != back`): set back by `(r+t) tan(a/2)` there, else by `r
  tan(a/2)`. Wall `k` is line `k` less its two setbacks; the first bend's
  tangent line is its setback inside the panel (position Inside for the
  outer setback, Outside for the inner). A section of one line is a
  `SheetFlangeDef` of that angle and tangent length and goes through
  `flange` (several edges, mitred, and the wall beside an end among it);
  a longer one through `flange_section` with one step per line, on one
  edge, its ends free, or on several edges through
  `flange_edges::flange_edges_section` (mitcad#3380, below).
- **The span.** `extent` becomes the flange's `offsets`: Offsets as they
  are; a Width from the point's (or the section plane's) station towards
  the farther end (the nearer with `reverse`); Between from the stations of
  two limits (a point's foot on the edge's line, a plane's crossing of
  it). Stations within `0.001 mm` past an end are at the end.
- **Several edges, several lines (mitcad#3380).** `flange_edges` builds
  every step of the section on each edge (`section_chain`: each step's
  bend and wall as if along the whole edge, its axial coordinate the
  edge's; step `s` of edge `k` of `n` is slot `k + n s`). The corner rules
  (`corner_rules`) are worked out per step from that step's walls: the
  same section on two edges of one face meets on the plane bisecting the
  corner, through which each step's root lines pass, so every wall is
  clipped by it in its own chart and every bend ends where all its
  material clears it (`bend_limit` on the step's cylinder). A later step
  whose two walls lie in one plane is bisected at an overlap or weld gap
  corner (they can meet only so); the rules' corner relief and Trim to
  Bend open only the first bends. A later bend also keeps the keeps of the
  walls before and after it, so the wall before it covers it on its far
  end (`wall_polygon`'s far port `51`, the rest `54` and `57`) and the
  wall after it on its root. At a free end a later bend ends where the
  first does; a free end that meets an existing flange or a wall beside
  it keeps every step short of it (the section's every step sampled by
  `walls_beside`).
- **Tests.** `contour_flange_tests.rs` (no kernel: the order of the chain
  and its refusals, the setbacks of a chain on the front and on the back,
  the stations), `core/model-tests/sheet/src/sheet_contour_flange_tests.rs`
  (mock kernel), `tools/cli/tests/sheet_contour_flange.json` with its
  `_reopen` pass (OCCT: t = 3, r = 3, K = 0.3; a 35 x 20 plate, the section
  up 20 and 15 outwards from the edge's back corner; whole edge `3120 +
  270 pi`, its Flat Pattern `(52 + 3.9 pi) 20`; offsets 4 and 6, a width
  of 12 from the section's plane, between a point and a plane, each with
  its centre of mass; the last line edited; refusals leave the plate's
  2100; one line; saved and opened again);
  `cli.sheet_contour_flange_edges` (mitcad#3380: t = 1, r = 1, K = 0.44, a
  40 x 30 plate, the section up 10 and 8 outwards (walls 7 and 6) along
  three edges and around all four, Bisect with a gap of 1: per edge of
  length `L` with `m` mitred ends walls `13 (L - m G) + 30 m` and bends
  `(L - m (1 + G)) + (L - m G)` wide, `G = g / sqrt 2`; one corner whose
  earlier edge runs past; a gap of 0 refused; the rules' corner relief on
  the loop).

### Corner Seam and Rip (mitcad#3123)

Until now corner seams and rips existed only inside other commands:
Flange's mitres and corner joints, Convert to Sheet Metal's rips. Corner
Seam (`sheet_corner_seam`) and Rip (`sheet_rip`) work on an existing
sheet (`folded/seam.rs`; reference/sheet-metal.md "Corner Seam and Rip"). Both are
domain edits of flat panels' charts, as Sheet Cut to a plane: the walls
are cut square to their surfaces (`plane_trim::chart_cut`, the line where
the plane meets the surface that reaches further), the state is published
as a developed cut's (`publish_pieces`, one piece required), so the Flat
Pattern, Unfold and later features see the new outlines.

- **The corner.** Two flat walls, each picked by the straight end that
  faces the other. Each wall's outside surface is the one away from the
  other wall (by the side of the other's middle); the corner's line is
  where the planes of the two outside surfaces meet; each wall's inward
  direction lies in its plane, square to the line, towards its material.
  A picked end farther from the line than the wall's middle is refused.
- **The seam** is a half-space per wall (`Half`): Symmetric, each wall
  the gap short of the other's inside surface; Overlap, the first wall to
  the second's outside surface and the second the gap short of the
  first's inside surface (Reverse Overlap the other way); Miter, the
  plane bisecting the inward directions through the corner's line, half
  the gap off it each way (Flange's Bisect). At a right angle with
  thickness `t` and gap `g` the walls end, measured from the corner's
  line, at `t + g` (Symmetric), `0` and `t + g` (Overlap) and `t + g /
  sqrt 2` (Miter, whose walls' nearest corners are `g` apart). An overlap
  needs `g > 0` (walls touching over a face make no sound solid,
  mitcad#1409); a wall running parallel to the other's surface cannot end
  against it.
- **Extend Corner** first unites with each wall the quadrilateral its
  picked end sweeps towards the corner's line, square to it in the wall's
  plane, `4 t + g + 1` past it, then cuts back to the seam; the wall runs
  past its bend's end there, its root free (as a flange on several edges'
  walls, mitcad#1872). Without it a wall that does not reach the seam is
  left with a warning.
- **Bends** (mitcad#3378). Where the part cut away reaches a wall's
  bend, the bend is trimmed with the wall in one developed cut
  (`cut::developed_cut`, the wall held, its reached bends opened into its
  plane): the region beyond the wall's cut line, clipped at each bend's
  far tangent line (`across_bends`: the seam between wall and bend moved
  away from the wall by the bend's developed width, neutral radius times
  angle), so the panel the bend leaves keeps all its material; the
  kernel's seam-aware trim ends the bend's seam to that panel where the
  bend now ends, the rest of the panel's edge free (a tool edge on a
  tangent line removes one side only). Then, when the rules relieve
  flange corners, the rules' corner relief is cut where a trimmed bend
  meets a bend of the other wall (`relief::flange_corner_reliefs`),
  except between two Flanges' bends: the later Flange cut it at the same
  place already. A seam that would cut across a seam of the wall to
  another panel in its plane, through a bend that is not round
  (cylindrical), or remove a wall or its whole bend is refused in words.
- **The gap** is recorded as a `SheetGap` (the corner's line along the
  picked ends' extent, the gap), replacing one between the same panels,
  so a later flange on several edges mitres across it (mitcad#2098).
- **Rip.** A slot `gap` wide about a line of the face's chart: a sketch
  line on a surface of the face extended both ways past the face's
  bounds (Face Extents); the line's two ends, an end whose outside
  neighbour (0.001 mm along the line) is off the material running out
  `gap + 1` past it (Point to Point); or from a point of a straight
  boundary (its middle, a picked `point` projected onto the boundary's
  line in the face's chart, or `at` times its length from its start,
  mitcad#3378; plus `offset`) square to it, into the material, past the
  face's bounds (Single Point). Flat panels between the same two
  surfaces that touch the face (a vertex of one within 0.000001 mm of a
  vertex of the other; no port joins them) are cut with it, each by the slot mapped into its own chart. A slot
  that runs into a port of a cut panel is refused, as is one that leaves
  a panel empty, removes nothing, or parts the sheet.
- **Not supported:** a rip through a bend, a curved
  panel or a registered seam between panels (Sheet Cut cuts across
  bends); a zero-width rip (a Tear: the charts hold only material of
  positive area).
- **Tests.** `folded/seam_tests.rs` (the corner of two walls of a box,
  where each seam type ends them, refusals, the sweep, the slab test and
  the slot), `sheet_seam_tests.rs` (mock kernel: inputs, refusals before
  any trim, round trip), `cli.sheet_corner_seam` (a box of four Flanges at
  the edge with open corners, t = 1, r = 1, K = 0.44, no flange corner
  relief: each seam type with Extend Corner at one corner, the facing
  ends' faces, the volumes `8000 + 270 pi + 9000` plus the extensions, the
  Flat Pattern areas; without Extend Corner a warning; mitcad#3378: an
  Overlap of gap 1.5 whose second wall's cut trims its bend by 0.5),
  `cli.sheet_corner_seam_bend_relief` and
  `cli.sheet_corner_seam_contour_relief` (mitcad#3588: the same corner
  and the same volumes and Flat Pattern areas with the bends made by
  Bends, two wall faces moved onto the face's edges and joined with
  tangent ports, and by Contour Flanges of one line up 32 from the edges
  of 2 mm strips, set back onto the face's edges; a Contour Flange of one
  line is built as a flange, so the later one cuts the relief at the
  corner itself, `4 + 3 pi` and `4 + 4 BA`, and the seam's trim of that
  bend falls inside it; in both, either bend's feature with a relief of
  its own keeps the corner, as the flag off does) and
  `cli.sheet_rip`
  (the closed 10 x 10 section of `cli.sheet_flange_corner`, its lid with
  an Open corner ripped free of the wall it ends on along y = 0.5, gap 1:
  100 mm3 less, its Flat Pattern 100 smaller; a 30 x 1 slot inside the
  lid; a rip across the lid's bend and a Single Point rip that would part
  the opened section refused; a converted plate ripped inside and from
  its edge; mitcad#3378: on a frame (a face with a hole), a Single Point
  rip from the hole's edge at a sketch point that follows the point when
  it moves, one too near the edge's end refused, and one at a place along
  the edge; a rip across a closed section's base is not possible, since
  its lid only touches the wall it ends on and the two pieces would
  touch with no seam), and the UI
  test `ui-sheet-corner-seam-rip` (both panels). Two lids made to meet end to end are not a closed section
  MitCad builds: the second lid's end would touch the first over a face,
  which gives no sound solid (mitcad#1409), so that flange is not made.

### Combine Cut across an assembly's sheets (mitcad#3176)

(A Hole and a Revolve cut take `sheet_walls` too, mitcad#3377; with
`square` every such cut removes what either surface of a bend lost, as
on a flat face: `core/model-api/src/reference/sheet-metal.md`, "Sheet Walls of Hole
and Revolve cuts".)

A Combine Cut takes `sheet_walls` as an Extrude cut does (mitcad#3088),
and with `cut_scope` it cuts the occurrences of an assembly with one solid
tool (`core/model-api/src/reference/solid-features.md`, "A Combine Cut across the
components of an assembly"). The sheet-domain adapter (`sheet/rederive.rs`)
takes the sheets such a cut reaches where they are:

- **Other components.** A sheet of another component than the Combine's
  is read in its own component (`read_owned`, `before_of`): its state and
  the cut's result are both in that component's coordinates, so its walls
  are made square to its own faces whatever its placement; before, the
  adapter could not read it and the sheet was lost.
- **Machined pieces.** The piece an assembly cut leaves at an occurrence
  of a linked or shared component (mitcad#2131) continues the sheet of the
  body it cut there (`sheet_source`): the definition's, or the one earlier
  piece cut again. Re-derived, the piece has a valid sheet of its own (its
  owner the pieces' holder); refused, an invalid copy with the reason
  (`invalid_copy`). Several earlier pieces cut at once give no sheet.
- **Bodies it cannot square.** With `square` the rows of the Affected
  components say where the tool's own walls are cut (`walls`): a body
  without a sheet (a solid, a weld's bead, an imported body), one whose
  sheet an earlier change invalidated (a fused weldment, which also gives
  the feature's warning), and a sheet whose rebuild is refused (the
  adapter's reason in the warning).
- **Tests.** `core/model-tests/assembly/src/combine_assembly_cut_tests.rs`
  (mock kernel), `tools/cli/tests/combine_sheet_assembly_cut.json` (OCCT).

### Combine Cut of Target Bodies (mitcad#3230)

The scope of such a cut may name its bodies (`bodies`, the panel's Target
Bodies): one cutter through folded sheets at any angle and ordinary
solids picked one by one. The adapter treats each named sheet as above,
square to its own faces with its Flat Pattern; a solid gets the ordinary
cut. Tests: `core/model-tests/assembly/src/combine_target_bodies_tests.rs`
(mock kernel).

### Tear bend relief (mitcad#4052)

A bend relief of the type `slit` (the panels' **Tear**) separates a bend's
end inside material from the material beside it and removes no material
(reference/sheet-metal.md, "Tear bend relief, and Contour Flange's sizes in the view").

- **Construction.** The early proof's concern was the zero-width slit: in
  the folded body the bend's end face and the side of the material beside
  it would lie in one plane over an area (from the bend's start line to
  the material's edge), which is no sound solid (mitcad#1409), and the
  chart kernel trims positive-area regions only. The Tear is therefore a
  slot of an explicit clearance, `TEAR_CLEARANCE` = 0.00001 mm, the
  smallest gap a sound body holds: the half open corner's seam
  (`HALF_OPEN_SEAM`, measured in mitcad#1410: gaps of 0.000001 mm to
  0.01 mm gave valid bodies, cuts and holes through them). It is
  `relief_tool`'s rectangle of that width and depth: from the clearance
  behind the stationary tangent line out past the panel, beside the
  bend's end, so the slot's back wall does not run on in line with the
  bend's seam. Kernel operations only (the planar chart trim the other
  reliefs use); the inputs are not modified.
- **Where it is cut.** Every bend relief: a Flange's offset ends and the
  material beside a whole edge's end (`beside_ends`), a concave corner's
  ends (`relieve_ends`, the span set in by the relief's width as for the
  other reliefs, the slit at the flange's end and the material between
  it and the corner left flat, as the `.f3d` file's tear has it,
  mitcad#4446; a Tear of no width sets the span in by the clearance), a Fold line's
  inside ends (the slit runs on through the moving side to its free
  boundary, as a Rectangular relief does), Face's Bend Edges beside a
  bend that ends inside the edge (and its cut back beside the bend by the
  clearance), a Contour Flange's first bend (built as a Flange). At
  position Edge it is the clearance's square behind the edge: no material
  lies beside the bend's end past its start line, and the square ends the
  edge's port where the bend ends. A Bend (`sheet_bend`) has no end
  inside material.
- **Beside a bend past its slit** (mitcad#4415, mitcad#4484). The free
  stretch of an edge beside a Tear-relieved bend ends the clearance short
  of that bend, so a bend relief cut beside a new bend's end there would
  cut into the neighbour's seam (the port's sides would no longer have
  the same length, an internal error). `relief_meets_seam` finds such a
  relief: the relief's box (from its back, the depth behind the new
  bend's start line, out past the material, over its axial interval)
  holding a point of a seam between the panel and a bend. Then a
  Flange's relief beside a whole end (`beside_ends`) is cut inside the
  span; with `relieve_ends` that end is set in as a concave corner's
  (`end_set_in`: a Tear's width, the slit at the flange's end); a
  Flange's offset end, a Fold line's inside end and Face Bend Edges' end
  inside the edge are refused in words. Where the trim itself crosses a
  bend's seam (`cut_crosses_bend`), the cut goes on through that bend as
  before (mitcad#211).
- **Volume.** The material taken at each end is `c (c + a) t` with `c`
  the clearance, `a` the distance from the bend's start line to the
  material's edge (the setback for a Flange, the panel's extent past the
  line for a Fold) and `t` the thickness: for a Flange at Inside on a
  2 mm sheet with an outer setback of 5 mm, 0.0001000002 mm3 per end.
- **Flat Pattern.** The developed outline holds the slit as a notch
  whose bottom is the clearance long between two sides square to it
  (the bend's side and the side of the material beside it, in one line
  when flat). `flat_tears` finds such notches and the pattern lists each
  as `tears` (one line from the middle of the mouth to the middle of the
  bottom, `c + a` long). The DXF closes the contour across the mouth and
  draws that line on the contour's cut layer. The outline (`regions`) and
  the area keep the notch. The cut sheet and a drawing view of the Flat
  Pattern draw the slit as the DXF does (mitcad#4188): the cut sheet's
  outline (`flat_dxf::outline_loops`) is closed across the mouth and the
  tear is an open cut line of the part (on the inner cut layer of its
  DXF; a plasma torch's cutting check refuses it in words, as a kerf
  bend's slits); a Flat Pattern view leaves out the projected edges of
  the notch (its bottom, its shorter side and the longer side's part
  between the mouth and the bottom, `drawing_flat::with_tears`) and draws
  the tear's line in their place. Rectangular, Round, corner and Legacy
  Tear Slot reliefs are drawn as they are.
- **Provenance.** The slot's curves are the feature's generated relief
  curves (20 to 23, 30 to 33), carried through Unfold, Refold and cuts
  as the other reliefs'.
- **Tests.** `cli.sheet_tear_relief_fold`, `cli.sheet_tear_relief_flange`,
  `cli.sheet_tear_relief_bend_edges` (rules t = 2, r = 3, K = 0.3:
  volumes and Flat Pattern areas with the clearance's material, two
  tears each of the expected length, Unfold and Refold, Rectangular and
  Round of size 0 refused in words),
  `cli.sheet_tear_relief_outputs` (mitcad#4188: the Flange's cut sheet
  part of one outer loop of 8 pieces and two cut lines, the plasma
  check's Tear problem, a Flat Pattern view with two tear lines;
  Rectangular reliefs none), `flat_tears_tests.rs` (also the cut sheet's
  outline of lines and of a loop with a curve), `drawing_flat_tests.rs`
  (a view's notch edges left out, other shapes' edges and wider notches
  kept), `flange_sizes_tests.rs`.

### Trim Walls to Bend corners (mitcad#4385)

A flange on several edges may leave a corner unmitred
(`SheetCornerShape::TrimWallsToBend`, reference/sheet-metal.md "Trim Walls to Bend
corners"): in `corner_rules` both the wall and the bend of each edge get
the other edge's `tangent_keep` (the plane through the other bend's
tangent line, square to the panel), so each ends where it reaches that
plane; nothing is mitred, the corner is not opened for the rules' corner
relief (`mitred` leaves it out of `opened`) and the corner gap is not
used. It needs a corner that Trim to Bend could open (`opens`) and one
step (a later step refuses it, as a Diagonal corner). The `.f3d` import
gives it to a flange on several edges without the miter option whose
rule trims the corner to the bend; its round corner relief is Trim to
Bend with the Corner Relief feature's round disc centred at `C`, its tear
corner Diagonal (core/import/docs/f3d-sheet-metal.md). Tests:
`cli.sheet_flange_trim_walls` and the reference designs
`cli.f3d_sheet_corner_round`, `_tear`, `_nomiter`.

### Holes through several panels (mitcad#5234)

A simple hole in a valid sheet is a cut of the material domain of the panel
it starts on, so the body stays a sheet (`sheet::folded::cut::hole_cut`). A
hole deeper than the sheet (a distance past the thickness, or through all)
goes on through every panel parallel to that one whose whole thickness its
axes pass within the depth (`panel_crossing`): the bracket whose holes are
drilled from one side wall through the opposite one gets its holes in both
walls, each plane cut once, the further circles numbered after the first
panel's. Before, such a hole was cut from its first panel only. Where a
deeper hole also reaches material no panel's cut takes (a bend, a panel at a
slant, a panel it ends inside), the volume the domain cuts remove is less
than its tool takes from the body (`removes_less`, by more than a hundredth
of one hole through the sheet), and the hole is an ordinary cut, as a hole
reaching a bend was before. Tests: `hole_through_panels_tests` (the
crossings) and `cli.sldprt_feature_dimension_reported` (a reported
bracket's six holes through both walls, its replay the stored body).

### Contour Roll: tangent lines, the blank's faces and Unfold (mitcad#5719)

GitHub #1793 (MitCad 0.93.0) found no tangent lines in a drawing's Flat
Pattern view, one face on each side of a path-rolled blank where a flange's
blank has a face for each flat region and each bend, and Unfold refusing a
contour roll.

- **Drawing.** The Flat Pattern stored each bend's tangent lines
  (`FlatBend::tangents`, the DXF's optional `BEND_TANGENT` layer) but the
  view drew only its centre lines and the kernel's projection of the blank,
  which leaves out the seams between developed faces in one plane
  (`raise_smooth_edges`). `FlatPattern::drawn_tangents` gives the lines of
  every bend that has a strip (no kerf bend, no bend of no allowance) cut
  to the material (`interior_lines`: cut where they cross an outline or a
  hole, a piece kept where material lies `1e-5` mm to each side of it, so
  nothing runs over a cut-out or along the outline, each piece once within
  `1e-6` mm). `drawing_flat.rs` adds them as smooth edges of the blank (its
  index among the shapes projected, so a body's own choice of tangent edges
  keeps or drops them, mitcad#5158) when the view draws tangent edges,
  placed by the pattern's frame and the view's placement as the bend lines
  are; the `drawing` query lists them (`tangent_edges`, `tangent_lines`).
  The DXF of the Flat Pattern itself is as it was.
- **The blank's faces.** The kernel builds the developed blank of a
  roll from one planar chart, so its front and back are one face each.
  After the blank is built, `flat.rs` (`split_at_tangents`) divides the
  roll panel's `sheet_front` and `sheet_back` faces along the roll's bends'
  tangent lines inside the material (`Kernel::split_faces_along_curves`,
  the lines on the seen surface through the pattern's frame and the same
  lines the thickness behind it): each region a face `#k` of its own, the
  shape, its volume and the blank's outline unchanged. A path's limits
  cross the section's: the lines form a grid. A refusal of the split fails
  the Flat Pattern in words; there is no undivided fallback.
- **Unfold.** `develop::unfold` takes a Contour Roll of its own with no
  bends through `read_rolled` (mitcad#5356's guard, which refuses a joined
  roll) and `laid_flat`, which now takes a rolled chart as it takes a
  cylinder's: `curved::developed` lays it in the plane touching it at the
  chart's first boundary point (the blank's start), the chart keeps its
  material coordinates, and `opened_panels` keeps the rolled embedding.
  Bends on a roll were refused in words here; mitcad#5722 opens them
  (below).
- **Refold.** The sheet construction builds no rolled chart, so
  `develop::rolled_back` gives the body back as it was just before the
  Unfold (`EvalContext::body_before`) with the rolled embedding, when the
  sheet is the one the Unfold left (its charts, bends, joins and overlays
  equal to the Unfold's result, read from the history); a sheet cut,
  extended, flanged or moved while it lay flat is refused in words.
- **Tests.** `flat_tests.rs`, `roll_tests.rs`
  (`a_path_rolls_flat_pattern_has_a_face_for_each_straight_and_bent_region`,
  `a_contour_roll_unfolds_whole_and_refolds_as_it_was`),
  `flat_pattern_view_tests.rs`
  (`a_flat_pattern_view_draws_its_bends_tangent_lines_with_tangent_edges`)
  and the UI test `tools/ui-sheet-contour-roll-unfold-test.sh`.

### Bump Bending (mitcad#5823)

`sheet_bump_bend` makes a turn of large radius as hits of the tooling, all
bend lines parallel across one panel's width
([its API](../core/model-api/src/reference/sheet-metal.md#sheet_bump_bend)).
The fit is worked out in the plane across the bend lines
(`sheet::folded::bump`): flats tangent to the target's inside, the end walls
on their lines, each corner rounded at the Tooling Radius; a circular turn
in equal steps (deviation `(R - r)(sec(A/2n) - 1)`), another curve where its
tangent turns by equal steps, its deviation measured. Automatic takes the
fewest hits within the Maximum Deviation and the angle cap, Manual its
count. The sheet is built from real panels and bends, so development,
allowances, Bend Order, the bend table and the DXF need nothing of their
own:

- an existing bend: its strip, record, seams and lineage leave the
  `SheetState`; each wall beside it is united with a strip
  `(R - r) tan(A/2n)` wide along its edge, as Extend unites one (generated
  curves `0..3` and `4..7`); the hits are built from the fixed wall's new
  edge by the bend construction of a flange (`construction`,
  `add_bend_strip`), the flats as panels `1..n-1`, and the last hit closes
  on the other wall's new edge, checked where the construction places it,
  as a positioned bend's is. The downstream branch keeps its embeddings;
- a profile: the chain of a standalone Contour Flange
  (`contour::chain_sheet`) whose curves are replaced by the hits' virtual
  sharps, each corner given its inside radius outright (`Chain::inside`).

The replaced bend's reliefs follow the hits (mitcad#6029): at each end of
its seam on a wall where the wall's material goes on beside the end,
`reliefs_follow` unites the old relief's notch back into the wall (up to
where the new relief begins, found by probing the material beside the end,
`end_relief`) and cuts the relief of the bend's feature again from the
outermost hit's seam with a Flange's `relief_tool`; the rules' corner
relief is cut where an outermost hit meets another bend at a corner
(`relief::corners_with`, `flange_corner_reliefs`). `bend_relief_of` gives a
hit its source bend's relief, so a later Join cuts it again. Each wall runs
on over its seam with the bend (`seam_ends`, from the joins' spans), not its
whole edge: a corner relief cut with the bends developed can take the
bend's end off up to its far seam and leave the wall's edge whole. The
wall's edge is the one the seam names, not the bend record's: that cut
trims the walls in the same operation, which may split the edge where the
shortened strip ends and number its pieces again, and the span is read on
it to 1e-6 mm (the trim returns lines and seams with their own
parameters). Where
the material beside a relief stops is taken at the outline's own corner:
`flat::contains` counts points within 1e-7 of the outline as material, and
a refill that overshoots the outline by the trim's tolerance leaves the
wall's outline open.

Tests: `bump_tests.rs` (no kernel) and `cli.sheet_bump_bend`,
`cli.sheet_bump_bend_reliefs`, `cli.sheet_bump_bend_corner` (OCCT); the
panel in both layouts:
`tools/ui-sheet-bump-bend-test.sh`.

### Contour Roll: Unfold and Refold of chosen arcs (mitcad#5722)

Follow-up of mitcad#5719: an Unfold with Bends on a Contour Roll of its own
opens chosen arcs and keeps the others rolled.

- **Arcs as bends.** A roll's sheet state has no bends; its arcs are
  numbered as the Flat Pattern numbers its `FlatBend`s
  (`RolledEmbedding::arcs`: the section's arcs across the blank, then the
  path's arcs along it; about an axis the turn last, which the Flat
  Pattern does not list), ids `{feature: <roll>, slot: k}`.
- **Picks.** `pick.rs` (`rolled_arc`) maps a pick on a front or back face
  (`side(c<k>)`, the section's front piece `k - 1` or the back's run
  backwards) to an arc: an arc piece is that section arc; a line piece is
  the turn about an axis, or along a path the path run the pick point lies
  on (`RolledEmbedding::coordinates`), when that run turns. The
  `sheet_reference` answer keeps the panel as `domain` (Fixed Face and
  Sheet Cut's Face still take it) and adds `bend`. The bend's face name
  `sheet_bend_front(<slot>)` answers the same arc, with a face of the body
  that an edit loads for it (mitcad#6200, below).
- **The chart.** `RolledEmbedding::opened` holds the opened slots; the
  pieces and runs stay as rolled, so the Flat Pattern, its bends and its
  DXF are unchanged. `RolledEmbedding::laid` gives the roll as it lies: an
  opened section arc becomes the line along its start tangent of the arc's
  developed width (the chart's `to - from`, so the chart stays an isometry
  across the blank where it was), the pieces after it turned back by the
  arc's sweep about its end and moved to the line's end (`Rigid2`); an
  opened path arc becomes a straight run of its developed length, the runs
  after it chained on from it by `run_frames`; the turn about an axis
  becomes one straight run along `angular_direction` from the plane the
  roll starts in. `point`, `tangent`, `coordinates` and `back_normal` map
  through it, so cuts' placing (`lofted_cut.rs`, `flat_side`) and
  `curved::developed` see the roll as it lies. The roll's start (chart x
  0 and the profile's start) stays fixed, unless the Unfold has a point of
  its Fixed Face (`stationary_at`, mitcad#6200, below).
- **The body.** `roll::rolled_body` builds the body exactly from the laid
  chart: the section (front pieces, the back the thickness towards the
  material) revolved about the axis by `angle_extent`, or swept along the
  runs (lines, and arcs as conics about their centres) with the constant
  binormal of the path plane, as the roll's feature builds it; the turn
  opened, the section extruded along `angular_direction`. The kernel calls
  carry the roll's uid and the runs keep the path curves' names
  (`RolledRun::curve`), so the faces keep their names and a Refold of all
  arcs gives the roll's own body. A section laid across the axis, or
  across an unopened path arc's centre, is refused in words.
- **Unfold and Refold.** `roll_open.rs`: `open` checks the arcs (of this
  roll, not open yet), records them in the chart and in `state.opened`
  (`OpenedBend` by the Unfold, the roll's panel fixed) and builds the
  body; `roll_back` rolls back the chosen arcs the Unfold holds open (none
  chosen: all) the same way. The section revolved or swept again carries
  no cut; mitcad#5728 (below) carries the cuts of a cut roll onto it. An
  Unfold with no bends lays a partly opened
  roll flat whole as before; while it lies flat (`opened_panels` with a
  rolled embedding), Unfold and Refold of arcs are refused in words.
- **Tests.** `roll_tests.rs`
  (`chosen_arcs_of_a_path_roll_open_and_roll_back`,
  `chosen_arcs_of_an_axis_roll_open_and_roll_back`,
  `picks_on_a_rolls_faces_name_its_arcs`), `sheet_rolled.rs`
  (`opened_arcs_lie_straight`, and the path test's opened arc) and the UI
  test `tools/ui-sheet-contour-roll-arcs-test.sh`.

### Contour Roll: cuts carried onto opened and rolled-back arcs (mitcad#5728)

Follow-up of mitcad#5722: an Unfold or Refold of chosen arcs of a roll
whose blank was cut (Sheet Cut, and the holes and cuts of ordinary
features through its thickness, mitcad#5356) carries the cuts onto the
body built again (`roll_cuts.rs`).

- **Cells.** The blank is divided into cells: a piece of the stored
  section (`pieces[j]`, chart y `from..to`) along a run of the path
  (`path[i]`, chart x `from..to`; about an axis, the whole length). Their
  rectangles are the same in every state of the roll; a cell is bent
  across (its piece an arc as the roll lies) and along (its run an arc,
  or about an axis the turn rolled). An Unfold or a Refold changes a cell
  by a rigid motion unless it opens or rolls back the cell's own piece or
  run, or an opened section arc before the piece moves it nearer to or
  farther from the centre of the arc it runs along (a path arc, or the
  axis), which changes its radius.
- **Which cells.** `touched`: the edges of the chart's material not on
  the blank's outline are the cut-outs' edges; a cell holds a cut where
  one passes through its rectangle (samples a quarter of the narrowest
  cell apart, the polyline's segments clipped to it) or its middle lies
  off the material (even-odd count). A cell taken in too many costs only
  empty Booleans.
- **The plan** (`plan`), per cell: the same bending as the roll lies now
  and as the new chart lays it: `Moved` (the rigid motion from the frames
  of `tangent` at its middle, checked at four more points on the front and
  the back); laid flat by an Unfold (its piece a line along a straight
  run): `Flat`, grouped by the plane (the frame whose `point` of a chart
  point is the chart's map there, an isometry); rolled back by a Refold:
  `Moved` from the roll as it was before the Unfold (the last sheet and
  body before it), when the cell was bent the same there and its cut
  edges are the same (every sample of either set within 1 µm of the
  other's curves, and its middle on the material in both or neither).
  The same bending without a rigid motion (`motion` finds the points off
  by more than 0.1 µm per metre: the radius changed) falls through to
  the next cases. Any other cell is `Bent` (mitcad#6201, below): an
  Unfold or a Refold that bends a cut cell another way, a Refold of a cell
  whose cuts were made or changed while it lay open.
- **The body** (`carried`): `rolled_body` of the new chart, then each
  tool cut from it. `Moved`: the source roll built uncut by `rolled_body`
  (the same kernel calls as its body's base, so their faces coincide)
  less the source body is the material the cuts took; its common part
  with the cell's slab (`roll::cell_body`: the cell's piece between 0.01
  mm before the front and 0.01 mm past the back, revolved, extruded or
  swept along the one run as the roll's body is) moved by the motion is
  the tool: the cut's own walls, exact on every surface. `Flat`: the
  cells' rectangles (0.01 mm past the blank's outline where they lie on
  it) extruded through the thickness in the plane, less the chart's
  material extruded a little further, is the tool: the blank's cut-outs
  there, exactly as the chart holds them. A tool that would part the
  sheet is refused in words.
- **Tests.** `roll_tests.rs`
  (`holes_in_a_path_rolls_flanges_ride_with_its_arcs_opened_and_rolled_back`:
  the U channel along a line, an arc and a line with a hole in each
  flange, the path arc opened, then a section bend opened, each refolded,
  every hole corner where the chart puts it;
  `holes_on_arcs_lie_flat_or_roll_back_as_they_were`;
  `a_cut_rolls_body_is_built_again_with_its_cuts`: with the mock kernel,
  uncut the roll's own body, cut that body less the tools) and the CLI
  test `cli.sheet_contour_roll_arcs_cut` (by volume, on the real kernel).

### Contour Roll: the fixed region of opened arcs, and their edits (mitcad#6200)

Follow-up of mitcad#5722: the roll has one panel, so the Unfold's
`stationary` alone does not say which part of it stays.

- **The point.** `SheetUnfoldDef::stationary_at` is the point of the blank
  (chart coordinates) where the Fixed Face was picked. The chart is the same
  whatever arcs are open and wherever the roll lies, so the point keeps its
  region when the roll is moved or its arcs are opened elsewhere. `None` (every
  Unfold saved before) keeps the roll's start.
- **Holding it.** `roll_open::held` lays the roll with its new arcs open and
  moves the whole chart frame (`RolledEmbedding::transformed`) by the rigid
  motion that takes the frame of the chart's map at the start of the point's
  region (`region_start`: the piece of the section along the run of the path)
  back to where the roll had it. A region that keeps its shape stays whole. An
  arc opened itself, and a region whose radius the arcs change, is held along
  the line it starts from: the result does not depend on where in the region
  the click fell. Everything built from the chart (`rolled_body`, the cuts of
  `roll_cuts.rs`, later picks) follows the moved frame.
- **Refold.** `OpenedBend::stationary_at` keeps the point, and `roll_back`
  holds the same region. When the arcs open are then those the roll had before
  the Unfold and its frame lies within `1e-9` of the one it had, that frame is
  taken as it was (`settled`), so the roll's own chart comes back bit for bit.
- **Edits.** `pick.rs` (`arc_on_body`) places a path's arc or the turn about
  an axis on a line of the section, with a point on the arc; `blank_point` and
  `blank_place` give the point of the blank under a pick, rounded to `1e-6`
  mm so that an edit's point gives the stored one again, and the face and
  point back.
- **Tests.** `roll_tests.rs`
  (`the_fixed_run_of_a_path_roll_stays_when_the_arc_before_it_opens`,
  `a_fixed_region_past_two_opened_arcs_stays_and_rolls_back`,
  `holes_ride_with_their_regions_past_a_fixed_one`, and the picks' and the
  axis roll's tests), the CLI test `cli.sheet_contour_roll_arcs_fixed` (by the
  bodies' boxes, on the real kernel) and the UI test
  `tools/ui-sheet-contour-roll-arcs-edit-test.sh`.

### Contour Roll: cuts on regions the arcs bend another way (mitcad#6201)

Follow-up of mitcad#5728: the cells of a cut roll its plan can neither move
rigidly, lay flat nor give back as they were (`Carry::Bent`): a cut made or
changed on an arc while it lay open and rolled back with it, a bend of the
section along a path arc with one of the two opened, and a part of the
section an opened bend moves nearer to or farther from the centre of the
arc it runs along. Their cuts are built from the blank's cut-outs on the
cell as it lies (`roll_bent.rs`): a cylinder, a cone, a torus or a flat
ring.

- **The slab.** `roll::cell_body` of the cell from 0.01 mm before the front
  to 0.01 mm past the back: its sides are the roll's own surfaces and the
  walls square to the sheet where the cell ends, so the tools of two cells
  beside each other, whatever their kind, meet in the same surfaces.
- **The walls** (`walls`). Each stretch of a cut-out's edge that enters the
  cell (more than 2e-6 mm within its sides; an edge along a side divides
  nothing) becomes a band of `Kernel::ruled_bands` between its two images
  by the chart's map, 0.02 mm before the front and 0.02 mm past the back, at
  the same parameters: every straight line of the band is a normal of the
  sheet. The images are not lines or conics in general (a circle of the
  blank on a cone or a torus is no curve of a closed form a kernel has), so
  they are cubic splines through points of the map with its own
  derivatives, halved until each cubic lies within 0.1 µm of the map, the
  tolerance the kernel itself lays curves onto surfaces with. A corner of
  the edge stays one, and a spline edge's knots are joints.
- **Past the cell.** The bands use the map of the cell alone, continued past
  its ends (`cell_chart`: its piece of the section and its run, the chart
  coordinates kept), so an edge that runs on into the next cell crosses the
  slab's side without turning on it; an edge that ends on a side is carried
  straight on past it. They reach at most 1 mm past, a quarter of the
  cell, of the way round to its other end and of the way to the centre it
  runs about (`margin`).
- **The tools** (`tools`). `Kernel::split_body` parts the slab by the
  bands; a piece whose points on the slab's front and back lie on a
  cut-out in the blank (most of them, `on_cut_out`) is taken out of the
  body. A cell wholly in a cut-out is its slab.
- **Which cells.** A chart edge is also sampled where it turns back along or
  across the blank (`sampled`), so a hole that bulges over a cell's side
  between two samples is found in that cell.
- **Still refused, in words.** A cut that would part the sheet in pieces;
  an arc of the section whose inside radius is under 0.01 mm, and a section
  that comes within 0.01 mm of the centre it turns about, as the slab (0.01
  mm deeper than the sheet) would turn inside out there; a wall the kernel
  cannot build or split by. Nothing is approximated or left out instead.
- **Tests.** `roll_tests.rs` (`holes_on_arcs_lie_flat_or_roll_back_as_they_were`:
  the plan of both kinds; `holes_on_cells_bent_another_way_are_walled_from_the_blank`:
  the walls on a torus, a ring and two cylinders;
  `a_holes_walls_reach_past_the_cells_side`) and, by volumes worked out
  apart from the model, `cli.sheet_contour_roll_arcs_cut` (a hole cut on
  the open path arc rolled back), `cli.sheet_contour_roll_arcs_bent` (the
  section bend along the path's arc as a torus, a ring and a cylinder, a
  hole over the bend's end, the far flange carried out to a cylinder) and
  `cli.sheet_contour_roll_arcs_cone` (a roll about an axis, its cone opened
  to a ring).

### Contour Roll: picks on a section of arcs alone (mitcad#6290)

Follow-up of mitcad#6200: with no line in the section every front and back
face is an arc of it (`rolled_arc`), so the path's arcs and the turn about an
axis need a face of their own.

- **The walls.** The two lines that close the section at its ends sweep the
  sheet's thickness along the whole roll (`side(c<n+1>)` and
  `side(c<2n+2>)` for `n` pieces). They cross every run of the path and lie on
  no arc of the section, so a pick on one means only the arc the roll runs
  along (`pick.rs`: `rolled_wall`, `arc_along`). `sheet_reference` answers
  them with `wall` and `bend` and without `domain`, so that no input for a
  panel's surface takes them. They are picks only where the section is arcs
  alone (`arcs_alone`, of the roll as it was rolled): with a line in the
  section they stay refused.
- **The curved faces** keep the section's arc and name the other one a pick
  there could mean as `other_bend` (`other_arc`); the panel says which it took.
- **Edits.** `arc_on_body` places the arc on a wall (`wall_place`): the
  section's start first, its end where a cut took the blank's edge away there,
  the arc's middle first, in the middle of the thickness.
- **Tests.** `roll_tests.rs`
  (`the_walls_of_a_half_circle_section_pick_the_paths_arc`,
  `the_walls_of_a_half_circle_section_pick_the_turn`), `pick_tests.rs`
  (`a_turn_lies_on_a_wall_the_blank_still_has`) and the UI test
  `tools/ui-sheet-contour-roll-half-circle-test.sh`.

### Sheet Cut projected along the sketch's normal (mitcad#6262)

A straight cut through a bend or an inclined panel leaves walls that follow
the sweep, which the domains cannot hold; a developed cut unrolls its sketch
along the bend. `sheet_cut` mode `projected` projects the profiles straight
along the sketch's normal onto the folded sheet and cuts square to the
material where they meet it.

- **The hits.** The sheet's solid is built from its charts alone and the
  swept profiles are cut from it by the kernel. What each chart lost on the
  chosen surface is read back as an ordinary cut across bends is
  (mitcad#1628): a panel's faces on that surface (exact edges mapped into the
  chart), a bend's from `sheet_cylinder_footprint` (the faces' own parameter
  curves, affine into the chart), subtracted from the chart's regions. So
  nothing is sampled, and several hits, holes in profiles and the extent's
  ends come out of the one boolean.
- **The surface.** The front and the back are the solid's own. The middle is
  the back of the sheet's front half: the same charts with half the
  thickness, a bend's inside radius `r + t/2` where its front is outside, `r`
  where it is inside. The neutral radius stays the chart's. A sketch lying in
  the middle of a panel's thickness starts its sweep on that surface, so the
  half behind it is asked too.
- **The development.** A bend's chart holds `u = phi (r + K t)`, and the
  footprint maps the angle by the chart's neutral radius whatever radius the
  hit was read on: the chosen surface's own radius never enters the
  development, and K, a bend table or an equation only change the neutral
  radius.
- **The cut.** `rederive_bends::cut_lost`, shared with ordinary cuts across
  bends: the hits of all charts that develop into one plane, the bends they
  lie in or end on opened, are one set of tools of one `developed_cut`; what
  lies in another plane follows in the next. The state is published as a
  developed cut's (`publish_pieces`); there is no overlay. Before it the
  hits' curves take the identities of the sketch curves they are projected
  from, each piece its own number.
- **Not defined.** A wall of the sweep that is parallel to the chosen surface
  and lies on it (within 1 degree and 0.001 mm) has no line where it meets
  it: a profile's edge on the surface of a panel parallel to the direction,
  or on a bend's outline seen along the direction (where the curve's
  direction in the sketch is the axis's). `Sweep::grazes` finds these places
  before the boolean, on the material and within the extent only, and names
  the face. A wall that passes a panel parallel to the direction is no such
  place: the panel's part inside the sweep is cut away.
- **Each profile meets the sheet.** A hit belongs to the profile that holds
  one of its inner points seen along the direction; a profile without one is
  swept alone to be sure (two profiles that touch give one hit), and refused
  when it meets nothing.
- **Tests.** Expected numbers are integrals over the hits, worked out apart
  from the model: `cli.sheet_cut_projected` (a slot over a 90-degree bend, t
  = 4.75, r = 8: volume, centre of mass and flat area on each surface, for K
  0.42, K 0.3 and a bend table, Unfold's centre, Refold),
  `cli.sheet_cut_projected_bends`, `cli.sheet_cut_projected_beside` and
  `tools/ui-sheet-cut-projected-test.sh`.

### Folding: the stages between flat and finished (mitcad#6759)

Folding (Sheet Parts › Inspect, the `sheet_folding` query) shows a sheet
between its flat pattern and the part (`core/model/src/sheet/folding.rs`).
Nothing is stored and no feature is computed again.

- **The plan.** `Document::folding` makes a `FoldingPlan` once from the
  body's sheet state and its evaluated Flat Pattern, and keeps the last one
  while the body, its Flat Pattern settings and its Bend Order stay. The
  plan is the panel and bend graph from the fixed panel, each domain's map
  between its two embeddings, the folds in the Bend Order, and a drawing.
- **The map of a bend.** Turned by the share `s` the strip lies on the
  neutral radius `Rn / s`, its length `BA` kept, written with `sin(x) / x`
  so that nothing is lost near 0. What lies beyond moves rigidly with the
  strip's other tangent line. The allowance method only enters through the
  bend's own `Rn`.
- **Curved faces.** A cylindrical panel is one bend; a Contour Roll keeps
  its chart with each arc at `1 / s` of its radius
  (`RolledEmbedding::partly`); cones and lofted transitions are strips
  hinged at their generators or rulings, and what a strip is not flat by
  grows in with `s`.
- **The drawing** (`folding/mesh.rs`) is cut into triangles once, in the
  charts and along the lines the maps bend at
  (`mitcad_geom2d::region_triangles`), so a slider's step only moves
  points: no kernel is asked. Beads and punched forms are not in the
  charts: their faces are read once from the body's mesh and put into the
  chart of the panel they are in (`folding/forms.rs`).
- **The collision** (`folding/collision.rs`). Within a step the walls that
  hold still among themselves are one rigid piece. A pair of pieces is
  looked at again only when the longest way they can have come nearer is as
  long as the gap between them was, so none is passed over; the first
  crossing is halved down to where it began. A bend and the walls beside it
  are left out where the bend turns no more than half a turn between them,
  and a rolled or formed face is not looked at against itself.
- **Rings.** Folds on one line in a ring of walls (a flange with a cut-out
  through its bend) turn together. A ring that does not stay closed in
  between is refused in words.
- **Folds along a curve.** A sheet folded along a curved line (`Creased`)
  or with a Swept Flange (`Swept`) turns about no straight bend line: it
  is refused in words before the plan is made.
- **Tests.** `sheet/folding/tests.rs` (both ends within 0.000 001 mm for an
  L, a U, a box with corner reliefs, a board carton and curved faces, the
  volume between them, a collision against its own closed form, 50 folds: the
  time of a slider's step on them is in the check's log as `measured:`, goal
  50 ms, with a limit),
  `cli.sheet_folding`, `cli.sheet_folding_box`, the app.unit test
  `sheet_folding_stage` and the UI test ui-sheet-folding.

## Kernel seam

Add one sheet-metal family to `core/model-base/src/kernel.rs`, using default
`KernelError::Unsupported` methods. Put concrete OCCT construction, history and
transport in a new geometry family with corresponding bridge files. Logical
interfaces use two new operations; model-side graph helpers compose them into
the feature commands. Concrete Rust lifetimes and FFI transport wrappers can
follow existing families, but both inputs and labelled outputs are required:

```text
sheet_trim_domain(SheetTrimSpec) -> SheetTrimResult
sheet_shape(SheetShapeSpec) -> SheetGeometry<Shape>

SheetTrimSpec = { operation, named_2d_domains, named_tool_loops, seam_pairs,
                  tolerance }
SheetTrimResult = { closed_domains, curve_lineage, seam_splits,
                   surviving_paired_intervals, diagnostics }
SheetShapeSpec = { thickness, patches, tangent_ports, tolerance }
SheetGeometry = { solids, domain_membership, naming_history, diagnostics }
```

`sheet_trim_domain` performs union/difference/intersection of bounded named
planar material domains, returning closed loops and provenance of generated
segments. Ordinary body Booleans do not currently provide this output. The
operation splits matching seam curves consistently and exposes disconnected
domains; it cannot discard all but the first piece.
Difference and intersection apply to each named subject while reconciling its
paired seams. Union accepts one subject domain so added material has an explicit
owner. Output boundaries retain their actual bounded support and traversal;
lines use normalized support parameters, conics unwrapped radians and splines
their knot parameters. Every surviving seam interval names both retained sides.

`sheet_shape` receives resolved values and immutable domains. A planar patch
contains its tagged semantic ID, resolved front frame, material parity and
trimmed domain. A cylindrical
patch contains its ID, axis/radial frame, `r`, signed angle, K, material-side
parity and trimmed neutral domain. Tangent ports pair oriented boundaries with
front/back correspondence. Construct genuine inner/outer cylindrical surfaces,
their trimmed wires and thickness walls, sew them and validate the result.
Return every solid with domain membership; the model allocates any split
`BodyUid`s and validates ownership before atomic publication. The kernel cannot
assign document IDs, mutate rules, read UI state or write files.

The model owns graph traversal, opened-bend configuration and semantic IDs. It
turns Face/Flange/Bend/Fold into patch/domain edits, uses `sheet_trim_domain` for
reliefs/corners/cuts, and constructs either folded or partially developed
patches through `sheet_shape`. Flat contours come from the same resolved
domains. Frame, port, chart and geometry validation occur before reporting
success. The initial proof must demonstrate that this seam carries enough
information; missing transport information must extend it, not be hidden in
an opaque mutable OCCT object outside the versioned state.

For OCCT construction, the cylindrical chart follows the documented
[`Geom_CylindricalSurface` parametrization](https://dev.opencascade.org/doc/refman/html/class_geom___cylindrical_surface.html),
using surface `U=u/Rn` and `V=v`. OCCT also provides
[`BRepBuilderAPI_MakeEdge` overloads for a 2D curve on a surface](https://dev.opencascade.org/doc/refman/html/class_b_rep_builder_a_p_i___make_edge.html).
These establish the construction primitives, not a ready-made sheet-metal
algorithm. Our implementation maps named chart curves to cylinder pcurves and
keeps their common parameter on both thickness surfaces. General cut curves
need not be conics in 3D; do not independently resample their two wall rails by
arc length. Radial material generators must still correspond.

[`BRepLib` supplies 3D-curve construction and SameParameter operations](https://dev.opencascade.org/doc/refman/html/class_b_rep_lib.html).
Check their success and measured approximation error against the selected
tolerance; retain exact support cylinders while allowing bounded approximation
of general 3D edges/walls. Apply repair operations only to newly built shapes,
preserving immutable input handles. Existing named-solid/sewing helpers can be
reused, but native sheet construction must not depend on importer internals.

The same transport operation is used for internal Cut and explicit
Unfold/Refold. Do not implement a second inverse by heuristically recognizing
faces in the unfolded B-rep. The API must carry curves/domains sufficiently to
rebuild trimmed cylindrical faces and cut walls, not only a list of rigid
transforms. Detailed diagnostic codes distinguish missing reference, bad rule,
short flange, inconsistent seam, non-developable cycle, collision, flat overlap,
unsupported surface and invalid solid. Cancellation and out-of-memory are
global operation failures, never optional per-face diagnostics to ignore.

## Proposed JSON surface

The following definitions illustrate the intended native schema. IDs assume
earlier objects in the document; these are schema examples rather than a
single executable script. Number slots use existing `ValueInput` conventions
and resolve to `ParamId` in saved feature definitions. A missing optional
override inherits the rule; an explicitly invalid value is not an inheritance
request. Unknown enum variants are errors.

```json
{"type":"sheet_rules","thickness":1,"bend_radius":2,
 "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
 "bend_relief":{"type":"round","width":1,"depth":3},
 "corner_relief":{"type":"rectangular","width":1,"depth":3}}
```

```json
{"type":"sheet_face","rules":"F2",
 "profiles":[{"sketch":"F1","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}
```

Panel/bend references below are typed semantic IDs, not traversal indices.
Boundary selections retain typed source curves even when a coplanar Boolean
removes the corresponding physical edge. A UI selection must resolve to that
semantic reference before creating the feature.

```json
{"type":"sheet_flange","body":"F3.b0",
 "boundary":{"panel":{"feature":"F3","slot":0},
             "curve":{"type":"sketch","sketch":"F1","segment":"c2[c1,c3]"}},
 "angle":1.5707963267948966,
 "length":{"mode":"tangent","value":12},"position":"bend_line",
 "offsets":{"start":0,"end":0}}
```

```json
{"type":"sheet_bend","body":"F3.b0",
 "stationary":{"panel":{"feature":"F3","slot":0},
               "curve":{"type":"sketch","sketch":"F1","segment":"c2[c1,c3]"}},
 "moving":{"panel":{"feature":"F3","slot":1},
           "curve":{"type":"sketch","sketch":"F2","segment":"c4[c3,c1]"}},
 "port_mode":"virtual_sharp","angle":1.5707963267948966,"radius":2}
```

```json
{"type":"sheet_fold","body":"F3.b0","panel":{"feature":"F3","slot":0},
 "line":{"sketch":"F5","curve":"c1"},"stationary_side":"left",
 "angle":-1.5707963267948966,"position":"bend_line"}
```

```json
{"type":"sheet_corner_round","body":"F3.b0",
 "corners":[{"panel":{"feature":"F3","slot":0},
             "incoming":{"type":"sketch","sketch":"F1","segment":"c4[c3,c1]"},
             "outgoing":{"type":"sketch","sketch":"F1","segment":"c1[c4,c2]"}}],
 "radius":2}
```

```json
{"type":"sheet_corner_chamfer","body":"F3.b0",
 "corners":[{"panel":{"feature":"F3","slot":0},
             "incoming":{"type":"sketch","sketch":"F1","segment":"c4[c3,c1]"},
             "outgoing":{"type":"sketch","sketch":"F1","segment":"c1[c4,c2]"}}],
 "distances":{"first":2,"second":3}}
```

```json
{"type":"sheet_unfold","body":"F3.b0","stationary":{"feature":"F3","slot":0},
 "bends":[{"feature":"F4","slot":0}]}
```

```json
{"type":"sheet_cut","body":"F3.b0","stationary":{"feature":"F3","slot":0},
 "open_bends":[{"feature":"F4","slot":0}],
 "profiles":[{"sketch":"F8","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}
```

```json
{"type":"sheet_refold","body":"F3.b0","unfold":"F7",
 "bends":[{"feature":"F4","slot":0}]}
```

All modelling examples use existing `add_feature`/`edit_feature` transactions.
No command success means merely that a fallback solid was retained; feature
status and sheet validity are separate, observable outcomes. Preview reports
include affected bodies, semantic selections, bend configuration, validity and
diagnostics so native and retained UI use the same result.

## Flat Pattern, UI and DXF

Store one optional `FlatPatternDef` per selected sheet metal body in the document's
derived-item collection, following the persisted analysis/settings pattern.
It is evaluated against that body's current timeline result, including edits
after item creation. It does not capture the body at a new timeline feature
position. It stores a fixed panel, an in-plane orientation reference and export
preferences; its display name is not a dependency identity. Proposed commands
are `set_flat_pattern` and `remove_flat_pattern` keyed by `BodyUid`, with
`sheet_state` and `flat_pattern` queries and `export_flat_pattern_dxf` export.
Register pure queries with the MCP allowlist and apply the existing authorized
file-write policy to export.

```json
{"cmd":"set_flat_pattern","body":"F3.b0",
 "stationary":{"feature":"F3","slot":0},
 "x_axis":{"type":"panel_x"},"reference_side":"front"}
```

```json
{"query":"flat_pattern","body":"F3.b0"}
```

A query returns `status`, the source sheet version, fixed frame, closed outer
contours and holes, bend centrelines, optional tangent lines and diagnostics.
It returns no usable export payload for invalid, stale or unavailable states.
Use a cache separate from modelling side effects. Its key includes sheet
version, marker-visible configuration, fixed panel/orientation, reference side,
allowance and tolerance/algorithm versions. Renaming a body changes labels,
not geometry; changing thickness, radius, K or a cut changes the result.
The key also includes per-body validity generation, and lookup/export first
checks current blockers. A failed later feature can leave `sheet_version`
unchanged while making a formerly cached flat pattern unavailable.

The Sheet Metal command group exposes every requested feature. Rule controls
come from the parameter system. The browser shows the body, its rules and its
Flat Pattern child, with an explicit folded/flat display choice. Highlighting a
bend or panel uses semantic selections. Selecting a different occurrence cannot
silently change definition-level editing to an instance-only operation.

Preview is computed from a temporary document checkpoint. Cancel leaves no new
rule, body, item or parameter behind. Long operations are cancellable. Failed
or stale previews disable acceptance/export and identify the failed input.
Every command has retained and native presentation through shared state, not
separate geometry logic. Large bend lists are bounded and scrollable.

DXF output uses explicit units and one selected 2D frame. Export each physical
cut contour once; do not emit duplicate front/back edges or tessellation seams.
Use `CUT_OUTER`, `CUT_INNER`, `BEND_UP`, `BEND_DOWN`, and optional
`BEND_TANGENT` layers. Cut contours are closed with preserved holes. Bend
centrelines are at `u = BA/2` and are clipped to remaining material; tangent
lines lie at `u = 0` and `BA`. Up/down is the signed rotation relative to the
exported reference side; changing that side reverses the classification.
The export includes all bends in their manufacturing configuration, even if
some are temporarily open in the modelling timeline. Round-trip tests through
`core/dxf` verify dimensions, entities, layers, direction and units.

## Lifecycle, persistence and failure policy

| Event | Required observable result |
|---|---|
| Parameter/rule edit | Recompute dependent shapes, sheet domains and flat result; invalidate all old versions together. |
| Suppression / rollback | Use the actual earlier state and its opened bends; no future bend, trim or flat geometry remains visible. |
| Failed sheet operation | Keep the earlier body for normal model error display, but block its current flat export with the failing feature identified. An earlier successful result is not a successful current result. |
| Cancellation | Restore the entire command checkpoint; publish neither partial geometry nor partially edited graph/parameters. |
| Undo / Redo | Restore definitions, allocations, rules and derived-item settings, then valid matching result versions. |
| Deleted target/rule | Apply normal explicit dependency handling; retained unresolved references report failure, never retarget another sheet or all bends. |
| Save / reopen | Recreate the same names, rules, configurations, contours and ownership; missing cache data is recomputable. |
| Copy / import | Remap every semantic reference; never bind an external source ID to an unrelated equal local ID. |

Track failures for the affected sheet metal bodies separately from the last valid
shape retained by recompute. A failure unrelated to a sheet does not block its
flat item. For a feature with automatic participants, determine affected sheet
inputs conservatively before geometry evaluation; failure cannot erase the
evidence that the operation intended to modify them. Suppression is an explicit
bypass and therefore differs from failure.

Store an authoritative affected-sheet footprint and dependency reads with
failed outputs. Automatic participant discovery records body-set and sheet-state
reads before any kernel call; a newly available participant must invalidate
both the cached failure and its blocker set. Preview diagnostic metadata is
not the source of this footprint. Downstream sheet operations read the blocked
state and fail rather than building on the last valid shape and clearing an
earlier error. A feature type that changes existing bodies names them in its
`changed_bodies`, which `sheet::footprint` reads; where its new bodies are of
their own, the sheet's state is not read (mitcad#6463). Bodies that its
evaluation leaves out of every body of the component or of its cut scope (the
bodies a Thicken thickens, the tools of a Combine's cut across components)
are named there as left out and are not blocked (mitcad#6843). Pocket Insert,
which reaches anywhere in the design, has its target blocked by
`sheet::block_pocket_target`. A blocker
disappears only when its responsible feature succeeds, is suppressed, lies
after rollback, or is removed. Query and export use the same validity rules.

Native feature definitions and flat settings are the source of truth in file
v2 and project snapshots. Old files default to no sheet rules/state/items and
keep existing solid behaviour. Unsupported future definitions fail clearly.
Evaluated sheet data in the disk result store uses a versioned schema and is
accepted only with its matching shape, naming history and kernel/algorithm
version. Restore them atomically or recompute all of them. Initial implementation
may disable disk caching for sheet features until this paired restore exists;
it must not restore only the shape and claim sheet validity. Account for domain
curves and correspondence in cache memory estimates.

## Import contract

Native definitions and stable naming must be settled before decoder/replay
changes. Coordinate the `.ipt` decoder, history grouping and reference matching
with the work in mitcad#60; parallel
native modelling work does not authorize overlapping importer edits.

The `.ipt` integration maps thickness/rule references, material side, signed
angle, radius, length/position enums, offsets, reliefs and source face/edge
references into the native features. Grouped history snapshots validate each
replayed result but cannot supply missing parameters by assumption. Sheet holes
must resolve against the actual material face/chart, including transformed
parts. The `.f3d` integration decodes flange inputs and uses the same native
contract, with explicit errors for undecoded fields.

Implementation (mitcad#211, first part): the decoders write sheet items
(`core/import/SCHEMA.md`, *Sheet metal*) and the import replays them
(`core/import/docs/f3d-sheet-metal.md`, *Sheet metal*; the `.ipt` records in
`core/ipt/README.md`, *Sheet metal*): `.ipt` new-body faces with the
style's rules, flanges on one edge and cuts through the sheet; `.f3d` base
flanges with the design's rule and edge flanges on one edge at the inside
or outside position. Not yet: joined faces, multi-edge and partial-width
flanges, flanges at the edge (adjacent or tangent positions), hems,
corners, bends, folds and cuts reaching a bend; each falls back with its
reason. Since mitcad#242: faces joined in a panel's plane, `.f3d` hems,
side-tangent flanges and widths, straight `.ipt` cuts (through bends as
overlays), and sheets kept through ordinary features by the sheet-domain
adapter (see its [notes](#implementation-notes-mitcad242)). Since
mitcad#4378: `.f3d` flanges at the Adjacent position (the flange's `edge`
position), per-edge
widths, wall-end offsets, flanges up to an object, and a hem's form
checked against its parameters.

`.ipt` edges by their names (mitcad#242): the edges flanges, corner rounds
and chamfers and bends select are read from the file's topological names
and found in the history state each item starts from (`core/ipt/README.md`,
*Topological names*); a flange on several edges is one flange per edge read,
with the file's width extents as offsets. No edge is chosen among
candidates; an edge not read makes its item fall back with the reason.

Report parameter replay, geometric match and retained fallback separately.
A stored B-rep may preserve an unsupported item's geometry, but it has no
invented sheet semantics and must not increment parametric acceptance counts.
Public tests use synthetic data. Private corpus reports refer to real designs
only by content ID. Both import paths remain required for parent completion
unless its scope is explicitly changed.

## Delivery and acceptance map

The dependency chain is deliberate. The cross-bend proof starts with the
geometry work and gates later phases; it is not deferred until UI completion.
Each phase publishes its own evidence while the parent tracks the full scope.

| Phase | Deliverable and minimum acceptance evidence |
|---|---|
| mitcad#205: contract | This state, geometry, naming, API and lifecycle contract; explicit unsupported cases; full issue-to-test map. Documentation only is not functional acceptance. |
| mitcad#206: rules and Face | Parametric rules and Face with holes/islands; atomic state; mock lifecycle/cache tests; actual thickness, area, ownership and named faces; old-file and copy compatibility. |
| mitcad#207: folded features | Flange, Bend, Fold, Corner Round and Corner Chamfer; all length/position/sign/offset modes; minimum-length checks; early nonlinear development/cut/refold proof above; persistent names after rule edits. |
| mitcad#208: configurations and Flat | Partial Unfold/Refold, whole-body derived Flat Pattern, graph/overlap checks, fixed-frame stability and valid round-trip correspondence. Actual OCCT L/U/Z cases; repeated instance display and no extra physical body. |
| mitcad#209: cuts and reliefs | Production thickness-normal Cut crossing one/two bends, holes and multiple contours; cuts between Unfold and Refold; rectangular and round bend reliefs, and rectangular, round and tear corner reliefs; invalid boundary/short-flange cases; rule edits after cuts. |
| mitcad#210: UI and DXF | Every command and browser rule edit; live preview/Cancel/Undo; native and retained UI coverage; fixed orientation; DXF contour, hole, bend direction/layer/unit round trips; invalid export refused. |
| mitcad#211: imports and final acceptance | Coordinated `.ipt` Face/Flange/Bend/Fold/Cut/corners and sheet-hole replay, `.f3d` flange replay, truthful fallback diagnostics, reference matching and scoped corpus evidence; every parent acceptance row satisfied. |

The focused regression matrix spans each new family's model tests and real
kernel tests. Mock tests validate dependencies, state, errors and transactions;
they cannot prove nonlinear geometry or valid solids. Geometry tests assert
analytic dimensions, radii, thickness, contour/face correspondence and trim
locations in addition to volume and bounding boxes. Required lifecycle cases
are repeated recompute; upstream thickness/radius/K/sketch edits; suppression;
rollback; cancellation; injected failure; Undo/Redo; save/reopen with and without
disk cache; copy/remapping; deleted references; and nested translated/rotated
occurrences. Stable identity tests must compare semantic IDs and geometry.
Model save/reopen tests must explicitly recompute after loading definitions
before inspecting derived sheet or flat results.

Run affected tests in the host's approved isolated build environment under the
normal scoped validation policy. The design document itself needs publication
checks, not a build. Record unimplemented or unvalidated acceptance rows openly;
do not close #125 based on successful early phases.

## Fold along a curved line (mitcad#6787)

A fold along arcs and straight lines with one angle is a developable shape
known in closed form, so nothing about it is approximated, and it needs
neither bends nor joins: the sheet stays one chart, the drawn blank, with one
embedding, `SheetEmbedding::Creased` (`core/model-base/src/sheet_creased.rs`).

- **The crease.** With `a` half the angle and `k` the drawn line's curvature,
  the folded line is plane, has the same length and the curvature
  `k / cos a`; the two sides leave it at the angle `a` to its plane's
  principal normal, one to each side. A side's rulings are square to the
  drawn line, so a place of the blank is its distance along the line and its
  distance from it. Along a straight part the side is a plane, along an arc a
  cone about the circle's axis.
- **The thickness.** The surfaces at height `h` from the middle meet off the
  drawn line by `h tan a`: inside the fold each ends that much short of it,
  outside it runs as much past it. The two amounts cancel, so the volume is
  the blank's area times the thickness exactly. The joint's reach
  `(t / 2) tan a` is the least width of a side.
- **The limits** follow from the same form: a side may be as wide as the
  rulings of its arcs run before they meet (at the circle's centre), and the
  whole turn, `k / cos a` along the line, stays under 360 degrees.
- **The solid** is written face by face (`creased_body.rs`) with the edges
  the faces share, and `Kernel::exact_body` assembles it without sewing,
  fitting or intersecting; the kernel's checker has the last word. An edge of
  the blank that is no straight crossing and no parallel of the line becomes
  a cubic curve through exact points and tangents, kept within 2e-8 mm, and
  its wall is ruled between the two.
- **Slanted crossings.** Where an outline crosses the crease at a slant, the
  walls of the two sides, each square to its own side, end on the joint in two
  different lines. The strips of the joint between them are faces of the
  solid (`sheet_crease`).
- **What reads the state** treats the crease as no bend: there is no bend
  record, `sheet_of` refuses other features on the folded sheet in words,
  Unfold keeps the embedding in `opened_panels`, and the flat outputs ask
  `creased::crease` for the line's pieces on the material.
- **Outside it**: splines, closed lines, an angle that changes along the
  line and several curved folds need other shapes than planes and cones, or
  relations between folds that this form does not have.

### Swept Flange (mitcad#6670)

`sheet_swept_flange` carries an open profile along connected edges of a flat
face and joins it to the sheet
([its API](../core/model-api/src/reference/sheet-metal.md#sheet_swept_flange)).

- **Path** (`swept::picked`, `rounded`, `runs`): the edges in the outline's
  order. A sharp corner becomes an arc whose radius leaves the section at
  least the transverse radius from the arc's axis: `R + greatest reach` about
  a center on the flange's side, `R - least reach` about one on the face's
  side. Beside an arc or a curve it is the circle of that radius tangent to
  both edges, found on their exact offsets (`mitcad_geom2d::fillet`,
  `rounding_between`, mitcad#6926); the edges are shortened and keep their
  shape. The face is rounded with it (`round_face`) and its edges keep their
  names. A curve that turns both ways is a run for each way and one edge of
  the blank.
- **Body**: the sheet built from its charts, joined with the kernel's sweep of
  the section along the path with the face's normal as binormal. The join is
  checked by volume. Along a path with a spline or an ellipse the two touch in
  free-form surfaces, so the bodies are glued by their edges
  (`Kernel::glued_join`) where that gives their union.
- **Panel**: one chart, `SheetEmbedding::Swept`, in the coordinates of the
  face's chart, so the two charts together are the blank. No port joins them:
  `swept::links` ties them where the sheet is moved or developed, and
  `fuse_coplanar` joins them in the Flat Pattern.
- **Map** (`swept_map.rs`): beside a straight run a point lies as far from the
  path as the profile is long to it at the longitudinal K-factor. Where the
  path turns by `T`, the blank up to the developed distance `s` has the area
  of the formed neutral surface, `L s - T m(s)`, `m(s)` the integral of that
  surface's distance outwards from the path, at the transverse K-factor
  through the thickness. The rulings run to one center, 2.5 flange widths from
  the path where the straight runs beside the turn are long enough, so the
  turn is laid flat over some of them as well. Beside an arc or another curve
  (`Laying::between`, mitcad#7118) the center is that of the largest circle, up
  to the same 2.5 widths, that touches both neighbors within the room they
  have, and the turn is laid flat over the parts of both up to where it
  touches them (`SweptSpread::taken`). An arc takes a part of another arc only
  where the flange is tighter round it; the other keeps at least a tenth of
  itself or of its half. Where one neighbor is straight, an arc of less than a
  quarter turn may be laid flat over that one alone, the center on the line
  square to the path at the arc's other end (`Laying::along_one`,
  `SweptSpread::sides`); of the two ways the one whose center lies farther
  from the path is taken. Other arcs run about their own center, other curves
  about their own normals. A path that
  ends in a turn has the same area rule at its end, so the blank's end edge
  there is longer or shorter than beside a straight edge. The same map places
  cuts.
- **Unfold and Refold** (`swept::unfold`, `refold`): the panel is laid in the
  face's plane; Refold gives back the sheet and the body from before the
  Unfold, and is refused when the sheet was changed in between, as the sheet
  construction forms no swept flange.

**Shallow turns** (mitcad#7118). At a turn by `T` the blank needs
`T (w^2 / 2 - m(w))` more area than the ring of the flange's width `w` beside
the path (less, about a center on the face's side), and that area grows with
`T`. With the center at 2.5 widths whatever the turn, the edge it is spread over
shrinks with `T` as well, so the free edge would bulge by the same 6 mm at 10
degrees as at 30 (a profile 10 out and 20 down, t 2). A turn of less than 30
degrees is therefore laid flat over as much of the runs beside it as one of 30
is (`SHALLOW`), where they are long enough. For that profile:

| Turn | Free edge outside the width, mm |
| --- | --- |
| 5 degrees | 0.60 |
| 10 degrees | 1.31 (6.01 before) |
| 20 degrees | 3.21 |
| 30 degrees | 6.24 |

What is left is the area the rule asks for, and goes to nothing with the turn.

**Where it is refused** (`SweptMap::fault`): where the blank's lines across
would meet within the flange's width. A steep corner beside an arc that itself
turns towards the flange has the least room: the path turns by both together,
and the circle has to fit between them.

**How far the blank is an estimate.** Along straight edges it is exact. At a
turn it keeps the area, as the blank of a drawn cup does; where that area
lies, how the sheet thins and thickens, and springback depend on the tools,
so a trial part decides there. The Flat Pattern says so with the free edge's
strain at each turn. For the reported stepped edge (steps of 30 degrees, a
profile 10 out and 20 down, t 2; longitudinal and transverse radius and
K-factor):

| R1, K1; R2, K2 | Blank mm² | Shrunk turn: area mm², free edge | Stretched turn: area mm², free edge |
| --- | --- | --- | --- |
| 4, 0.4; 6, 0.3 | 10851.965 | 1217.906, -17.5 % | 1020.336, +36.9 % |
| 3, 0.4; 6, 0.3 | 10911.926 | 1236.408, -17.8 % | 1051.714, +36.9 % |
| 4, 0.5; 6, 0.3 | 10895.770 | 1230.908, -17.8 % | 1043.712, +36.8 % |
| 4, 0.4; 8, 0.3 | 10850.806 | 1217.179, -17.5 % | 1019.609, +37.0 % |
| 4, 0.4; 6, 0.45 | 10858.499 | 1221.173, -17.2 % | 1023.603, +36.7 % |

The reference areas are integrals over the section and the path worked out
apart from the model. The blank's area at a turn agrees with the formed
one's by construction; the tests hold both to 1e-5 of it.

Tests: `swept_map_tests.rs`, `swept_tests.rs` (no kernel);
`cli.sheet_swept_flange_curved` (a cup's wall and a hole's
collar), `_stepped`, `_chain` (a line, an arc and a line from one picked
edge), `_corner` (sharp corners beside an arc and beside a
spline) and `_edits` (OCCT);
`tools/ui-sheet-swept-flange-test.sh`.

### Sheet rules from libraries (mitcad#6984)

A `sheet_rules` feature may come from a library's item
([its API](../core/model-api/src/reference/sheet-metal.md#the-sheet-rules-library)).
It is then still the whole rules: the values are copied and `origin` names
the place, the item and the version, for the update offer only. Nothing that
evaluates a sheet reads `origin` or a library, so a design opens and rebuilds
the same without the library, and one without library rules is stored as
before. An edit that changes a value takes the origin away
(`settle_origin`, `document/sheet_rules_library.rs`); an update replaces the
values and the version in one undo step and recomputes the sheets of those
rules as Edit Sheet Rules does. A standard box's rules have no origin and go
to no library.

### Contour Flange by Tangent Length (mitcad#7307)

GitHub mitcad/Mitcad#1996; [its API](../core/model-api/src/reference/sheet-metal.md#contour-flange-by-tangent-length).
A section's line may be its finished straight instead of the distance between
the virtual sharps at its ends.

- **A sheet of its own** (`sheet/folded/contour.rs`, `finished_chain`). The
  chain of virtual sharps is built again before anything else reads it: from
  the drawn first point, line by line in the drawn directions, a line
  measured by its Tangent Length longer by the setbacks at its ends on the
  chain (`(r+t) tan(a/2)` outside the bend, `r tan(a/2)` inside, `(r+t/2)
  tan(a/2)` for a centred wall). `chain_sheet` then takes the same setbacks
  off again, so the panel is the straight as drawn, and one place builds
  both readings; a chain with no such line is passed on untouched, and so is
  Bump Bending's. The setbacks depend on the directions alone, which the
  rebuilding keeps, so there is nothing to iterate. At an arc the chain's
  corner already lies the arc's setback beyond the drawn line: it adds none.
- **On an edge** (`contour_flange.rs`, `steps`). Such a line's wall is its
  length. The first bend stays where the section's start puts it (its virtual
  sharp there), or where `position` does: a flange's offsets
  (`BendMetrics::offset`), the walls the same.
- **The face must hold the bend** (`holds`): where the first bend's start
  lies as far inside the edge as the panel reaches behind it, nothing is left
  to bend from, and the refusal gives both distances.
- **Walls that meet** (`contour_lines.rs`, `meeting`): the kernel's refusal
  names walls by the feature and their slot; the lines those are, and their
  straights, are said after it.
- **The view** (`contour_lines.rs`, `spans`): each straight is placed on the
  panel the feature built.
- **Numbers.** The reported chain (0,0)-(40,0)-(40,30)-(70,30), t = 2, r = 3,
  K = 0.3, 50 wide: straights 40, 30, 30, virtual sharps (43,0) and (43,38),
  `10000 + 400 pi` folded, `5000 + 180 pi` developed. On the edge of a 35 x
  20 plate, t = 3, up 20 and 15 out: walls 20 and 15, `4020 + 270 pi` at
  Section Start and Outside, 180 less at Inside and Tangent to Side, 180 more
  At Edge; at Bend Line the plate is cut back half the allowance.

### Jog (mitcad#7240)

`sheet_jog` makes a step along a sketch line
([its API](../core/model-api/src/reference/sheet-metal.md#sheet_jog)). It is
the Fold's `fold_panel` run twice (`folded/jog.rs`): along the line, and
across the panel the first bend made, where the wall ends. So everything a
Fold does at its line (ends, reliefs, holes, oblique edges, the branch that
moves along) holds for both bends, and there is one code for it.

- **Slots.** `FoldSlot` numbers the feature's bends and panels and offsets its
  generated curves by 100 a bend, so the names do not depend on the sizes.
- **No wall.** At the least offset the second bend follows the first with no
  panel between (`FoldSlot::follows`): their strips are joined as a hem's are, and
  the wall's panel is gone.
- **Keep Length** (`lengthen`) cuts the wall's chart across the step after the
  first fold and moves what lies past the cut out by the difference; the
  crossing boundaries are closed by straight pieces (generated curves from 200
  on). It is a change of the boundary loops alone, exact and with no kernel
  operation. A side square to the line stays one curve, also when the cut lies
  at the panel's start (the first bend's end), so the faces of the wall and the
  bends keep their names at every angle and offset. A divided edge keeps its
  piece number on the moved part, and the lineage records follow the pieces.
- **Where the material is added.** Across the middle of the step, or right
  after the first bend where that ends further out (a K-factor above about
  0.6 at 90 degrees and a short wall): material cannot be added inside a bend's
  own strip without changing the bend.
- **Tests.** `folded/jog_tests.rs` (the sizes at 90 and 45 degrees against
  hand-worked values, the cut through a hole, an oblique edge and a shorter
  blank, the lineage), `cli.sheet_jog` (the built sheet's offset within
  0.000001 mm, its volumes, and two Folds by hand of the same volume).
