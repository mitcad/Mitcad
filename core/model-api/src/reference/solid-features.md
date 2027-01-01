# Solid features

The model API reference of extrude, revolve, primitives, booleans, split, bodies, move and copy, mirror and patterns. [README.md](README.md) lists every topic file.

Each feature type, command and query of this topic has one entry here: the feature types under [Feature definitions](#feature-definitions), the commands under [Commands](#commands) and the queries under [Queries](#queries). [Bodies](#bodies) and [Splits](#splits) hold what several of them share.

## Feature definitions

### extrude

An extrusion: profiles swept along a straight direction into a solid (or,
with `surface`, into walls without caps), joined to, cut from or
intersected with bodies, or made a new body.

```json
{"type": "extrude",
 "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "extent": {"type": "distance", "distance": 20},
 "flip": false,
 "operation": "join",
 "participants": ["F2.b0"]}
```

- `profiles`: regions of one sketch, a set (see [Profile
  selections](sketch-projections.md#profile-selections)); touching regions
  make one body (and taper as one region), up to an object too with the faces
  and edges of an extrusion of their outline alone, each face under the names
  of all its pieces. A region of a sketch of
  another component than the feature's carries `link`, the occurrence it
  was picked at (`{"source": "O1", "target": "O2"}`): the sketch is read in
  its component and its frame moved into the feature's coordinates by the
  placements at the feature's point of the timeline
  ([sketch-projections.md](sketch-projections.md), *Sketch profiles of
  another component*).
- `profile_curves`: sketch curves of one sketch or several as the profile
  instead of `profiles` (*Profiles of curves* in
  [sketch-projections.md](sketch-projections.md)): a solid extrusion takes
  the areas their closed loops bound in the plane of the first entry's
  sketch, a surface extrusion sweeps their loops and open chains. No
  `profiles`, `curves`, `profile_face`, `wrap` or thin walls along curves
  beside them.
- `profile_face`: a planar face of a body as the profile instead of
  sketch regions, `{"body": "F2.b0", "face": "F2:end(r{…})"}`
  ([A body face as the profile](#a-body-face-as-the-profile)).
- `profile_edges`: edges of one body as the profile instead of sketch
  regions, `{"body": "F2.b0", "edges": ["E{…|…}", …]}` ([Body edges as the
  profile of Extrude and Revolve](#body-edges-as-the-profile-of-an-extrusion-or-revolution)).
- `surface`, `curves`: a surface extrusion, walls without caps, of the
  profiles and of sketch curves; `curves_as_drawn` runs a surface
  extrusion's `curves` the way they were drawn (only with `surface` and
  `curves`). See [Surface extrusions, revolutions, sweeps
  and lofts](sweeps-surfaces.md#surface-extrusions-revolutions-sweeps-and-lofts).
- `start` (optional): where the extrusion starts ([Start and
  extents](#extrudes-start-and-extents)): `{"type": "profile_plane"}` (default),
  `{"type": "offset", "offset": s}` or `{"type": "object", "object":
  <object>, "offset": s}`.
- `extent`: how far it goes, with an optional `"taper"` per side
  ([Start and extents](#extrudes-start-and-extents), [Tapers](#extrudes-tapers)):
  `distance`, `to_object`, `through_all`, `to_next`, `symmetric` or
  `two_sides`.
- `flip`: reverses the direction (the sketch normal by default).
- `direction` (optional): a fixed direction `[x, y, z]` to extrude along
  instead of the sketch normal ([A direction of its
  own](#a-direction-of-its-own)).
- `operation`, `participants`: `new_body`, `join`, `cut`, `intersect`,
  `new_component`, or for a body or a component of each selected area
  `new_bodies` or `new_components` ([New Bodies and New
  Components](#new-bodies-and-new-components)), and the bodies a join, cut
  or intersection works on
  (all bodies of the feature's component when empty or left out); their
  results are described in [Extrude's operations](#extrudes-operations),
  which the other features that apply a tool to bodies follow.
- `keep_appearances` (default false, left out when false; the panel's
  Keep Appearances, shown for a join): where the join merges
  several bodies into one, the faces of the bodies merged into it keep
  their looks ([Faces keeping tool
  appearances](#faces-keeping-tool-appearances)).
- `cut_scope` (optional): the bodies a Cut takes across the components of
  an assembly ([Assembly scope for Extrude
  Cut](#assembly-scope-for-extrude-cut)).
- `object_links`: bodies of other components that the objects (the
  start's, the extents') are or are faces of, each with where it is seen,
  `{"F2.b0": {"source": "O1", "target": "O2"}}` (an `OccurrenceLink`, as a
  combine's `tool_links`, [Geometry of other
  components](sketch-projections.md#geometry-of-other-components)): the
  body is read in its component and moved into the extrusion's
  coordinates by the occurrences' placements at its point of the
  timeline. Without a link another component's body fails the extrusion;
  a link for a body that is no object's is refused.
- `thin` (optional): walls along the profile curves instead of the
  regions ([Thin walls](#thin-extrude-walls)).
- `taper_edges` (optional): only the walls of picked profile edges lean
  ([Extrude's Taper Edges](#extrudes-taper-edges)).
- `profile_offset` (optional): the profile offset in its plane before the
  solid is built ([Profile offsets of a solid Extrude and
  Revolve](#profile-offsets-of-a-solid-extrusion-or-revolution)).
- `wrap` (optional): `{"body": "F2.b0", "face": "F2:side(c1)"}`, a
  cylindrical or conical face the profiles are wrapped onto as an
  [emboss](sweeps-surfaces.md#emboss) wraps them (by arc length on a
  cylinder, by the development on a cone), and grown along the face's
  normals by the distance: out of the material, or into it with `flip` or
  a negative distance (an engraving, with `cut`). It takes profiles and an
  extent `distance` without a taper, from the profile plane, without
  `thin`, `cut_scope`, a start object or a `direction` (`a wrapped
  extrusion takes profiles, not thin walls or surfaces`); the sketch plane
  is parallel to the axis, or on a cone tangent to it. Faces as an
  emboss's.
- `sheet_walls` (optional, only with `cut`): `square` or `cutter`, the
  walls a cut leaves in a folded sheet's material ([An Extrude cut's walls
  in sheet metal](#an-extrude-cuts-walls-in-sheet-metal)).

#### Extrude's start and extents

`start`:

- `{"type": "profile_plane"}` (default): the profile where it lies.
- `{"type": "offset", "offset": s}`: the profile moved s along the sketch
  normal, whatever `flip` says.
- `{"type": "object", "object": <object>, "offset": s}`: the profile
  projected along the sketch normal onto a plane or planar face, or the
  plane through a point or a line parallel to the sketch, moved s along
  its normal; the distance is then measured from there, and a start plane
  not parallel to the sketch takes no taper. The object may also be a
  curved face, `{"type": "face", "body": "F2.b0", "face": "F2:side(c1)"}`
  (a cylinder, cone, sphere, torus or any other surface, continued past
  its edges unless `chained`): each profile curve is projected onto it
  along the extrusion's direction, where the projection first reaches it
  from the profile's side, moved s along the sketch normal, and each side
  runs its distance from that outline (or up to its object), every line
  along the direction through the profile the same length in the solid: a
  cut of 0.1 leaves its floor 0.1 below the face under every letter of a
  text. The profile's side is told by where the face's middle lies from
  the sketch plane, measured along the sketch normal: a face the
  projection crosses twice (a whole cylinder) starts the extrusion where it
  faces the sketch, whichever way the extrusion runs, also along a
  direction off the normal. Join, Cut and New Body as from a plane; no
  taper (`a tapered extrusion cannot start from a curved face`), and a
  side up to an object only away from the profile's side. A face that does
  not lie under the whole profile fails the feature (`the start face does
  not lie under the whole profile along the extrusion direction`, the face
  in its places). A start on a plane not parallel to the sketch or on a
  curved face keeps the extrusion's direction.

`extent`, each side with an optional `"taper"` (radians; positive widens
the profile away from the start: the outside grows and holes shrink;
[Extrude's tapers](#extrudes-tapers)):

- `{"type": "distance", "distance": d}`: one side; negative goes the other
  way.
- `{"type": "to_object", "object": <object>, "offset": o}`: one side up to
  an object; a positive offset makes the extrusion longer. It goes toward
  the object: an object that lies wholly behind the start along the
  direction (after `flip`), and ahead of it the other way, is reached the
  other way, as a cut sketched on a plate's face (its normal out of the
  material) up to the plate's far face. Where the object lies itself
  decides the way, whatever its offset: up to a plane 10 behind the start
  with offset 15 the extrusion runs 25 back
  ([in designs saved before MitCad 0.97](#to-object-in-older-designs)
  the offset has a say). An object reached neither
  way, in the start's own plane, fails the feature (`the target lies where the
  sweep starts, which leaves it no length`); so does a target plane
  parallel to the direction (`the sweep runs parallel to the target
  plane`).
  - With `"both_sides": true` (default false, left out when false;
    the panel's Direction **Symmetric** with Extent **To
    Object**) it goes as far on the other side of the start: every line of
    the extrusion is as long behind the start as it is from the start (the
    profile plane, an offset, or a start object's plane) to the object,
    the offset added on both sides. The object may lie on either side of
    the start, whatever `flip` says, and is any object one side takes, of
    another component by its `object_links`; the extrusion follows it when
    it moves. Up to a plane parallel to the start it is the solid of a
    `symmetric` distance; up to a slanting plane, a curved face or a body
    the far end is the mirror image, about the start along the extrusion's
    direction, of the end at the object. `taper`, `taper_edges` and a thin
    wall are the same both ways. The caps are named as two sides':
    `start(<region>)` at the object, `end(<region>)` opposite. A curved
    start face, and a curved face as the profile, are refused (`a
    symmetric extrusion up to an object cannot start from a curved face`).
- `{"type": "through_all", "both_sides": false}`: past every participant
  body (all bodies when there are none), one way or both.
- `{"type": "to_next"}`: one side up to the first face of the bodies ahead
  that each part of the profile meets, without a pick ([Extrude To
  Next](#extrude-to-next)); also a side of `two_sides`.
- `{"type": "symmetric", "distance": d, "full_length": false}`: d each
  way, or d in total. A negative d goes by its size (the same extrusion
  turned round); zero is refused.
- `{"type": "two_sides", "side1": <side>, "side2": <side>, "signed":
  true}`: side one along the direction, side two against it, each
  `{"type": "distance", "distance": d}`, `{"type": "to_object", "object":
  …, "offset": o}`, `{"type": "through_all"}` or `{"type": "to_next"}`
  with its own `"taper"`. A side of distance 0 leaves one side.
  Two sides `through_all` go past every participant body both ways; where
  none lies one way (a sketch on the foot of the body it cuts), that side
  is as long as the other. Beside another kind of side, a `through_all`
  side with no body ahead fails the feature (`there are no bodies in the
  extrude direction`).
  - With `"signed": true` (what the Extrude and Surface Extrude panels
    send) the distances are signed. Side one ends `d1` along the direction
    and side two `d2` against it, so a negative distance ends on the other
    side's side and the solid lies between the two ends only: 50 and -30
    make a solid from 30 to 50 along the direction that does not touch the
    start, -30 and 50 the same on side two's side. The ends must not meet
    or cross (`d1 + d2 > 0` for two distances, else `the two sides
    overlap: side 1 ends at 50 and side 2 at 50 along the extrusion
    direction …`). A negative distance beside a side up to an object or
    through all cuts that side off where it ends. The side that holds the
    solid keeps its taper, measured from the start as without the other
    side's end (the solid is the part of that side's tapered solid past
    the other end); the short side's taper shapes nothing. The cap where
    the short side ends is named as that side's far cap (`start` for side
    one, `end` for side two). Join, Cut and Intersect take the solid as it
    is. A face profile's extrusion (`profile_face`) and a surface
    extrusion of curves (`surface` with `curves`) take signed distances
    alike.
  - Without `signed` (the features the imports add, and designs that
    were saved without it) the sign of a side's distance does not turn the
    side: each goes its own way by its size (a negative second distance
    beside a side through all reaches that far the other way, as the
    stored designs measure it). `add_feature`, `edit_feature` and their
    previews refuse a negative side distance there, given as a number, a
    parameter or an expression (`side 2's distance is -5: without
    "signed": true each side of a two-sided extrusion goes its own way
    …`). An edit that keeps a side's negative distance as the feature has
    it passes. Features the imports add keep their negative distances,
    which evaluation takes by their size.

`<object>`:

- `{"type": "plane", "plane": p}`: a plane reference (origin plane,
  construction plane, a planar face as an unbounded plane, or a fixed
  plane).
- `{"type": "face", "body": b, "face": f, "chained": false}`: the face's
  surface continued past its edges; with `chained` the face, the faces
  next to it and those joined to them tangentially.
- `{"type": "body", "body": b, "through": false}`: to its first face
  reached, or through it.
- `{"type": "point", "point": q}`: a point reference (a sketch point
  `{"sketch": "F3", "point": "p1"}`, a vertex `{"body": "F2.b0",
  "vertex": "V{…}"}`, a construction point `"F5"`, the origin or a fixed
  point): the plane through the point parallel to the sketch plane, so
  that a profile is extruded up to a point of another sketch without a
  construction plane; `offset` moves it along its normal as a plane's.
- `{"type": "line", "line": l}`: a line reference (a sketch line
  `{"sketch": "F3", "curve": "c1"}`, a straight edge `{"body": "F2.b0",
  "edge": "E{…}"}`, a construction or origin axis, a fixed axis): a
  straight line that lies in a plane parallel to the sketch plane (at
  right angles to the sketch normal within 1e-6 rad) stands for that
  plane. A line that leans out of it fails the feature when it is
  evaluated (`curve c2 of F3 does not lie in a plane parallel to the
  profile's plane: it is 26.565 degrees off`), and a circular edge is
  refused (`edge … is not straight`).

A hole's point or line stands for the plane through it at right angles to
the hole's axis (a line must lie in such a plane: `… does not lie in a
plane at right angles to the hole's axis …`); a revolution takes neither
(`a revolution ends at a plane, a face or a body, not a point or a
line`). The point or line is kept by its name (the sketch and the
entity's id, the vertex's or edge's topological name, the construction
point's or axis' uid) and follows the model; one that is gone fails the
feature as a plane that is gone does (`Sketch2 has no point p1`, `vertex
V{…}: …`), and an edit that would take it away is refused. It is one of
the feature's own component: no `object_links` carry it.

Up to a body's first face or a curved face, a profile may start inside the
body or on its faces: each part of the profile then runs to the first face
beyond it (a part inside the body to where it leaves it); through a body
from such a profile, each part runs to the body's far side; a plane that
crosses the profile is an error.

#### Extrude To Next

A side `{"type": "to_next"}` (one side with an optional `"taper"`, or a
side of `two_sides`) ends at the first face it meets, without a pick; a
`to_object` side stops at a surface of the user's choice.

```json
{"type": "extrude",
 "profiles": [{"sketch": "F5", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "start": {"type": "offset", "offset": 40}, "flip": true,
 "extent": {"type": "to_next"}, "operation": "new_body"}
```

- **The bodies it ends at**: the participant bodies (all solid and surface
  bodies of the feature's component when none are listed, mesh bodies left
  out), for a scoped cut (`cut_scope`) the bodies its scope finds, as a
  side through all goes past them; at a pattern's copy (Adjust) the bodies as the
  pattern has made them. Of these only the bodies that reach ahead of the
  start along the side's direction count: a body that lies wholly behind
  the profile's plane (the body whose face the sketch lies on, when the
  extrusion goes out of it) is no target, and To Next never turns round to
  reach one (a `to_object` side does).
- **Where it ends**: each part of the profile at the first face of those
  bodies ahead of it: over bodies at different heights the extrusion
  steps, its far caps on the faces it meets and the steps' walls named as
  its far cap (`end`, `start` for side one of two). A part of the profile
  that starts inside a body runs to where it leaves it. Where the outside
  of the bodies wraps round one (a body that lies higher than its
  neighbour, or overhangs), the sweep is parted along the bodies' edges
  and the outlines of their cylindrical faces seen along the extrusion, so
  that each part ends at its own first face; the outlines of other curved
  faces (spheres, cones, splines) are not used for that, and such a body's
  outside wrapping round it can read as a part without an end.
- **Recomputed with the bodies**: the feature reads all bodies it may end
  at; an edit of one (a block made higher) recomputes the extrusion up to
  the new faces. It is saved as `{"type": "to_next"}`; nothing of the
  faces it found is stored.
- **Errors**: a part of the profile that meets no face ahead fails the
  feature with `To Next finds no face ahead of a part of the profile: each
  part of the profile must meet a face of the bodies in the extrusion
  direction; flip the direction, leave that part out of the profiles or
  choose another extent`; no bodies, `To Next needs a body to end at:
  there are no bodies`; bodies only behind the start, `To Next finds no
  body ahead of the profile in the extrusion direction; flip the direction
  or choose another extent`. A start object is refused (`an extrusion To
  Next starts at the profile plane or an offset from it, not at an
  object`); `symmetric` has no To Next, and `wrap` and a sketch on a
  curved face go a distance only.
- **A body face as the profile** (`profile_face`) takes To Next alike,
  along the face's outward normal or its `direction`.

The Extrude panel offers it as **To Next**, the last of **Extent** and
**Extent 2** (not with **Symmetric** or a **Start** of **Object**).

#### A part of the profile without an end

An extrusion or revolution up to an object fails where a part of the
profile meets none of the target's faces, and the message says which
part, in words, the part painted:

- `the target does not cut across the whole profile: a part of the
  profile meets the target's body only at faces that are not the target;
  choose the body as the object, or leave that part out of the profile`:
  the part shares volume with the target's body (it starts on it, or
  meets it first at other faces). Up to a face (**To Selected Face**: its
  surface continued) or a face and the faces next to it (`chained`, **To
  Adjacent Faces**) only those faces end it; up to the body each part ends
  at the body's first face.
- `the target does not cut across the whole profile: a part of the
  profile passes beside the target; leave that part out of the profile or
  choose another object`: the part meets neither the target nor its body.

The error's places are the starts of the parts without an end (a point
inside each such part's start face); its detail gives their number and the
points. To Next keeps its own message (`To Next finds no face ahead of a
part of the profile: …`).

Up to a face and the faces next to it (`chained`), the sweep is parted
along those faces' edges, as up to a body (To Next), where a part is left
without an end: a wall that continues a neighbour smoothly but is not next
to the picked face leaves a gap through which the space under the faces
joins the space past them, and the parting keeps that from reading the
whole profile, not only the part under the gap, as having no end. Each
column then ends at the first of those faces ahead of it, and the error
names only the columns left without an end; where the parting cannot be
made, the error names the whole sweep's parts.

#### Extrude's tapers

- A negative taper that leans the sides in until they meet before the end
  of a distance (the profile closes) ends the solid where they meet, as
  the stored designs do: a convex profile of lines closes into a pyramid
  or a ridge, a circle into a cone, and the far end has no cap (the volume
  is the pyramid's or the cone's, not the prism's). A profile with holes
  is its outline's taper less its holes' (each leaning the other way): a
  ring whose walls a taper leans into each other ends where they meet in a
  ridge, and a round or convex hole that a widening taper closes ends in
  its cone's apex or its pyramid's. A profile without holes with arcs
  among its lines that a taper closes is an error (`the taper closes the
  profile`).
- A taper whose walls meet or vanish partway is resolved: the section at
  each height is the profile offset by the height times the taper's
  tangent, its corners mitred, its topology changing on the way. A slot or
  a gap that a widening taper closes fills from where its walls meet, a
  hole it shrinks closes, separate profiles that grow into each other
  merge; a narrow part that a narrowing taper eats away (a neck, the
  strips of a C) ends where its walls meet, the rest going on. The leaned
  walls keep their `side(<curve>)` names. Only a narrowing taper that
  closes the whole profile before the end fails: `the taper closes the
  whole profile before the end of the extrusion; make the angle or the
  distance smaller`, the heights in the error's detail and the profile's
  edges as its places.
- A taper the geometry kernel cannot build fails in words: `the taper
  failed: leaning by … degrees changes the profile's shape … mm from the
  sketch plane, before the extrusion's end … mm from it, and the geometry
  kernel could not build that` where the profile offset in its plane meets
  or shrinks walls, else `the taper failed: the geometry kernel could not
  lean the profile's walls by … degrees over … mm`. The walls' names (`the
  walls F2:side(c1[…]) and F2:side(c19[…]), 2 mm apart in the profile,
  meet …`) and the kernel's own words go to the error's detail only, for
  agents; the profile's edges are its places. Every "… produced an invalid
  shape" error keeps the checker's findings in its detail only.
- Profiles of hundreds of edges taper the same way: the Extrude builds
  valid solids or fails with the taper's error.
- A taper works on every curve of a profile: splines, ellipses and offset
  curves as well as lines and arcs. Where a wall cannot be drafted (a
  draft leans planes, cylinders and cones only), the walls are ruled from
  the profile to its offset in the sketch plane by `d tan(taper)` at the
  far end (each curve's exact offset), each point of an edge to the point
  of its offset at the same curve parameter. At a sharp corner (a D of a
  spline and a line, a notch where a spline leaves a line) the offsets
  join as a draft's planes meet: where two offsets cross, both end there;
  where they part, each runs on along its end tangent to the mitre where
  the tangents meet, the walls fanning out from the corner to it. Each
  curve keeps one wall named `side(<curve>)`, the caps `start` and `end`,
  as without a taper; holes taper the other way, for every extent with a
  distance and for cuts. A taper that closes the profile before the end
  fails as above (`the taper closes the profile before the end of the
  extrusion` where the offset finds no single loop).

#### Extrude's Taper Edges

`taper_edges` leans only the walls of picked profile edges, each set of
them by the side's `taper` or by an angle of its own; every other wall
stays straight:

```json
"taper_edges": {
  "side1": [{"curves": ["c1"]}, {"curves": ["c3"], "taper": "-2 deg"}],
  "side2": [{"edges": ["E{F2:end(r{…})|F2:side(c1[c4,c2])}"], "taper": "5 deg"}]
}
```

- `side1`: side one's sets; a `symmetric` extent, and `through_all` or
  `to_object` with `both_sides`, lean side two's walls by the same sets (mirrored).
  `side2`: side two's own sets, only with `two_sides`. A side without its
  key leans all its walls by its `taper`; no `taper_edges` leans every
  wall by the sides' tapers.
- A set holds `curves` (names of curves of the profiles' sketch, `c3`:
  each wall swept from a piece of the curve) or `edges` (edges of the
  `profile_face`'s body, found again after upstream changes as other edge
  picks are, which must bound the face), and an optional `taper` (an
  expression, radians as the side's). Without one the set leans by the
  side's `taper` (0 when the side has none). The angle is signed as
  `taper`: positive moves the wall away from the material as it runs away
  from the start.
- Thin walls take Taper Edges too; for a thin wall the angle moves each of
  its two faces away from the wall's material, as a taper does for all
  walls (the outside grows, a hole shrinks):
  - around a planar body face (`profile_face` with `thin`): `edges` of the
    face's body that bound the face; each stands for the boundary curve
    `c<k>` the walls are swept from (the k-th edge of the face's
    boundary), and that curve's walls on both sides (`outer(c<k>[…])` and
    `inner(c<k>[…])`) lean;
  - along body edges (`thin.edges`): `edges` among the edges the walls
    follow, each standing for the curve `c<k>` of the k-th edge listed;
    its walls `outer(c<k>)` and `inner(c<k>)` lean. An edge the walls do
    not follow fails in words (`a selected taper edge is not one of the
    edges the thin walls follow`);
  - along sketch curves (`thin.curves`): `curves` among those curves; each
    curve's walls `outer(<curve>)` and `inner(<curve>)` lean. A curve the
    walls do not follow fails as a curve that bounds no profile.
- With a `profile_offset` the offset profile's segments keep the keys of
  the segments they come from, so a picked curve leans the walls of its
  offset pieces (a piece the offset adds is named after the one before
  it). A curve an inward offset removes fails as a curve that bounds no
  profile.
- Refused by the check: an extrusion that is a surface, a wrap, a profile
  of `curves`, `profile_curves` or `profile_edges`; `curves` with a
  `profile_face` or `edges` with sketch `profiles`; a side whose sets hold
  no edge; a curve in two sets; `side2` without `two_sides`. Its angle in
  Where Used is "edge taper" ("edge taper of side 2").
- On evaluation a picked curve that bounds none of the profiles, an edge
  that is gone (with the edges it may have meant) or does not bound the
  face, and one edge picked twice (also under two names) fail the feature
  in words; the stored picks stay as they are.
- Each listed wall leans by its own draft about its line on the start
  plane and meets the straight walls beside it where its plane crosses
  them; walls that all lean by one angle are the taper of all walls. A
  leaned wall of an ellipse or a spline, a draft that fails and leaned
  walls that cross the walls beside them are refused in words.

#### A direction of its own

`"direction": [x, y, z]` (any length but zero; left out by default)
extrudes the profiles along that fixed direction instead of the sketch
normal; `flip` and a negative one-sided distance reverse it, and it turns
with the profile in patterns and with Reorient Design. Distances are
measured along it (a prism of the profile slanted by the direction), a
start offset still along the sketch normal. A taper grows the profile in
its plane: every loop moves outwards from the material by `t tan(taper)`
at the distance `t` along the direction, each side face ruled from its
edge to that edge's offset moved along the direction (along the normal it
is the usual taper); a circle's side is the oblique cone through the grown
circles. A direction in the sketch plane fails the extrusion (`the
extrusion direction lies in the sketch plane`); it is refused with a start
object or a wrap, and a tapered side up to an object along it is
`unsupported`. A body face as the profile (`profile_face`) goes along it
too, tapered alike (`the extrusion direction lies in the plane of face …`
for one in the face's plane); a curved face goes only along a direction.
The application's Extrude panel sets it by its **Along** pick: a
straight line's direction or a plane's normal, turned to
the sketch normal's side and stored as this fixed unit vector in the
profiles' component, without a link to the pick.

#### A body face as the profile

`profile_face`, `{"body": "F2.b0", "face": "F2:end(r{…})"}`: a planar face
of a body as the profile instead of `profiles`: its bounded area, holes
kept, swept along its outward normal (against it with `flip` or a negative
distance).

- The face is a topological name found on its body at the feature's point
  of the timeline on every recompute (a face a sketch change renamed is
  found again, with the warning of [renamed
  faces](core.md#names-after-a-sketch-change)), so an
  upstream edit moves or resizes the extrusion with the face; the body is
  read in the feature's component, and the feature depends on it and on
  the features the name refers to.
- It takes every extent of profiles: `distance`, `symmetric`,
  `to_object`, `through_all` (each one way or `both_sides`), `to_next` and
  `two_sides` of any of their sides, each side with its `taper` as for
  profiles (the outside grows away from the face and its holes shrink
  with a positive taper; up to an object only along the face's normal).
  Up to an object: a plane, a face (its surface continued, or `chained`
  with the faces next to it), a body (its first face reached, or
  `through` it), a point or a line (the plane through it parallel to the
  face), of the face's own body or another one, moved by the side's
  `offset`; the face's prism past it, trimmed where it reaches it (the
  caps there named as the side's far cap). A one-sided extrusion of a
  planar face goes toward the object, as one of profiles does: up to an
  object wholly behind the face it runs into the material whatever `flip`
  says, 10 long up to a plane 10 behind the face and 25 long with offset
  15, and the automatic operation is then `cut` (a curved face keeps its
  direction, and so does a face [in designs saved before MitCad
  0.97](#to-object-in-older-designs)). A stepped block's lower top
  extruded `to_object` the higher top's face with `join` fills the step:
  one level body. Through all: past every participant body (all bodies
  when none are listed) from the face, as for profiles (`there are no
  bodies in the extrude direction` when none lies that way).
- From the face (`profile_plane`) or an `offset` along its outward normal,
  and a `direction` of its own (not in the face's plane; the distances
  along it, a taper growing the face in its plane by `d tan(taper)` at
  distance `d`). No `profiles`, `surface`, `curves`, `wrap`, `cut_scope` or
  start object (refused: `an extrusion of a body face starts at the face
  or offset from it`, `… takes no sketch profiles`, `… has no surface,
  curves or wrap`, `… works on the bodies of its own component, without
  cut_scope`). With `thin`, walls around the face's boundary loops ([Thin
  walls](#thin-extrude-walls)); with `profile_offset`, the face's area offset in
  its plane ([Profile offsets of a solid Extrude and
  Revolve](#profile-offsets-of-a-solid-extrusion-or-revolution)).
- In a design saved before MitCad kept the list, a face can be named by the
  first of its pieces (`…#0`, `…#0#0`) though it was one face. An extrusion of
  it takes the whole face where a join made that of such pieces, with the
  warning that an earlier change joined the pieces: only in a design made since
  2026-11-30 and last saved by MitCad 0.78 or later, whose joins made one face
  of the pieces (with a Combine, a pattern or a mirror in between, since
  2026-12-12 and by 0.89). In any other the piece can have been a face of its
  own, and the feature fails: pick the face again. `whole_profile_face`
  (`true` or left out) says so; it stays through edits that keep the face, and
  the file lists these extrusions (`whole_profile_faces`, `["F130"]`). Without
  it a piece that is gone fails the feature.
- Two sides built apart (a taper or a target) leave no face between them
  (`mid(<face>)` only where their shapes differ).
- A face that is gone, not planar without a `direction` (`face F3:side0
  is not planar: an extrusion takes a planar face …`; a curved face goes
  along a `direction` only, as its prism, without a taper or offset), a
  mesh body's, or a name for several faces fails the feature; no other
  profile is ever taken instead. Operations and participants as for
  profiles (the automatic operation too).
- Faces: `side(<edge>)` from each edge of the face, by the edge's name in
  the body (a surface body's free edge, which has none, by its index among
  the face's edges: `side(2)`), `start(<face>)` and `end(<face>)` keyed by
  the stored face reference, the caps as for profiles:
  `F5:side(E{F2:end(r{…})|F2:side(c1[c4,c2])})`, `F5:end(F2:end(r{…}))`.

#### Body edges as the profile of an extrusion or revolution

`extrude` and `revolve` take edges of one body as their profile, without a
sketch: `profile_edges`, `{"body": "F2.b0", "edges": ["E{…|…}", …]}` (the
form of Thin Extrude's `thin.edges`, each edge once, any order), instead
of `profiles`, `profile_face`, `profile_curves` or sketch `curves`.

```json
{"type": "extrude", "profile_edges": {"body": "F2.b0",
  "edges": ["E{F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})|F3:hole0.csink}"]},
 "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}
```

- The edges are found by their topological names on every recompute (a
  renamed one found again with the usual warning; one that is gone fails
  the feature with the edge's refusal and suggestions, nothing else taken
  instead), joined end to end, and placed in the plane Thin Extrude finds
  for its edges: that of the first planar face of the body holding them
  all (its outward normal), else the plane they span (its normal away from
  the middle of the body's box).
- **Closed loops in one plane** bound regions as a sketch's closed curves
  do: a loop inside another is its hole. A solid extrusion sweeps them
  along the plane's normal with every extent, start offset, `direction`
  and `flip` a sketch profile takes; a revolution turns them about its
  axis with every extent (angles, full, up to an object). With `surface`
  their loops are swept or turned as a surface instead.
- **Open chains, or chains in no one plane**, make a surface only: without
  `surface` the feature fails with `open or non-planar edges make a
  surface only: use Surface Extrude` (`… use Surface Revolve` for a
  revolution). A surface extrusion sweeps them along their plane's normal,
  or along its own `direction`; edges in no one plane only along a
  `direction` (`the selected edges do not lie in one plane: a surface of
  them is extruded along a direction; choose one` without one). A surface
  revolution turns them where they lie.
- The curves are named `c1`, `c2`, … in the order of the listed edges, so
  the result's faces are named as a sketch profile's: the walls
  `F5:side(c1[c4,c2])` (a closed edge's `F5:side(c1)`), the caps by the
  region's key, a surface's `F5:side(c1)`.
- Refused in words beside them: profiles, a face, curves or a wrap (`a
  profile of body edges goes alone: …`), thin walls (`… thin walls follow
  edges as thin.edges`), a start object, `cut_scope` (`a profile of body
  edges works on the bodies of its own component, without cut_scope`),
  Taper Edges, a profile offset, a surface that is not a new body or
  component, no edges (`select the edges of the profile`), and for a
  revolution `project_axis` (`a revolution of body edges does not project
  its axis`).
- A pattern's copy of an extrusion finds the edges as the original did and
  moves their plane as a sketch's; a revolution's copy is the moved tool.

#### Thin Extrude walls

`thin`: `{"location": "side1" | "center" | "side2" | "both", "thickness":
t, "thickness2": t2, "side2": {"location": …, "thickness": …,
"thickness2": …}, "curves": <curves>, "edges": <edges>}`: walls along the
profile curves instead of the regions. Side 1 lies away from the region's
material (outside the outer boundary, into a hole), side 2 towards it;
`both` puts `thickness` on side 1 and `thickness2` (only there, and needed
there) on side 2. `side2` is the wall of side two of a two-sided or
symmetric extent when it differs. A surface extrusion has no thin walls
(`a surface extrusion has no thin walls`), nor does an extrusion of a
sketch on a curved face (`an extrusion of a sketch on a curved face has no
thin walls`).

- `curves`: walls along these sketch curves instead, `{"sketch": "F1",
  "curves": ["c1", "c4"], "chain": false}` (a [path](core.md#paths)'s
  curves, any order; `chain` adds the curves joined to them end to end);
  the extrusion then has no `profiles` (refused with them). The curves
  make chains: runs joined end to end through points where exactly two of
  them meet, open or closed; walls that meet or cross (a T, a cross) make
  one solid. A closed chain walls like a region's boundary: side 1 outside
  the area it encloses, side 2 inside. An open chain runs so that it bends
  to its left (with its chord it encloses an area counter-clockwise about
  the sketch normal), a straight one the way its first listed curve was
  drawn; side 1 lies to its right, side 2 to its left (towards where it
  bends), and its ends are square to it; corners are mitred. A wall
  thicker than a curve's radius on its inside, or one that folds over
  itself, fails.
- A planar body face: `profile_face` with `thin`. The face's boundary
  edges, as found on its body on every recompute, are joined into loops:
  the outer loop bounds one profile region in the face's plane and the
  loops inside it are its holes, so the walls lie as a sketch region's do
  (side 1 away from the face's area: outside the outer loop, into each
  hole; side 2 towards it; `center` and `both` as for profiles). The walls
  rise along the face's outward normal (reversed by `flip` or a negative
  distance) with every extent, start offset and `direction` a face's solid
  extrusion takes; no start object, `cut_scope`, sketch `curves` or
  `edges` beside it (`a thin extrusion of a body face follows the face's
  boundary: no curves or edges beside it`).
- `edges`: walls along edges of one body, `{"body": "F2.b0", "edges":
  ["E{…|…}", …]}` (each once, any order), instead of profiles, a face,
  profile curves or sketch `curves` (refused beside them: `thin walls
  follow sketch curves or body edges, not both`, `thin walls along body
  edges take no profiles, face or profile curves beside them`, `… have no
  surface, sketch curves or wrap`, `… work on the bodies of their own
  component, without cut_scope`, `… start in the edges' plane or offset
  from it`). The edges are joined end to end into chains, open or closed,
  and walled as sketch curves' chains are: a closed chain like a region's
  boundary, an open one so that it bends to its left with side 1 on its
  right, its ends square to it. The plane the walls lie in is that of the
  first planar face of the body (in the body's face order) whose plane
  holds every edge, with that face's outward normal, so walls along a
  face's boundary edges rise from the face as its extrusion does; when no
  planar face holds them, the plane the edges span, its normal turned away
  from the middle of the body's box. A straight run of edges lies in the
  planes of two faces of a box; the first of them is taken, and Flip turns
  the walls.

Walls of a face or of body edges: the wall curves are named `c1`, `c2`, …
in the order of the face's boundary or of the listed edges, so the walls'
faces are named as a sketch's are (`F5:outer(c1)`, `F5:inner(c1)`,
`F5:side(c1[c4,c2])`, the caps by the region or chain key); the feature
has no sketch. A face or an edge an upstream edit renamed is found again
(with the usual warning), and the walls follow where it lies. One that is
gone fails the feature with the face's or edge's refusal (suggestions for
an edge), and nothing else is taken instead. Refused in words, the feature
failing:

- `Thin Extrude follows a planar face; the selected face is not planar`;
- `the selected face has no boundary edges to follow`, `the face's
  boundary edges do not close`;
- `the selected edges do not lie in one plane: Thin Extrude walls lie in
  one plane`;
- `the selected edges lie on one straight line and bound no planar face:
  select edges that turn, or the face itself`;
- `a selected edge stands for several edges; select one edge at a time`,
  `a selected edge has no length to follow`.

A pattern's copy (Adjust) finds the face or the edges on the body as the original
did and moves them with their plane as a sketch's profiles and curves are
moved, a `direction` of the extrusion's own turned with them (a copy of
walls leaning to +x, turned half round, leans to -x) and a mirror's
reflection kept. In the application, Extrude with Type Thin Extrude takes
the face in Profiles (a face picked with Type Extrude stays when Type
changes) or edges of one body, alone (`app/COMMANDS.md`).

#### Profile offsets of a solid extrusion or revolution

An `extrude` or a `revolve` of sketch profiles, and a solid `extrude` of a
planar `profile_face`, may take `profile_offset`: the profile offset in
its plane by a distance of the feature's own before the solid is built.

```json
{"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{...}"}],
 "extent": {"type": "distance", "distance": 10}, "operation": "new_body",
 "profile_offset": {"distance": "2 mm", "inward": true}}
```

```json
{"type": "extrude", "profile_face": {"body": "F2.b0", "face": "F2:end(r{...})"},
 "extent": {"type": "distance", "distance": -5}, "operation": "cut",
 "profile_offset": {"distance": "3 mm", "inward": true}}
```

- **`distance`** (value, mm, not negative; a parameter of the feature,
  editable like its other values): how far the boundaries move. Without
  `inward` they move out of the material: the outer loop grows, the holes
  shrink, a hole the offset closes is left out. With `inward` the outer
  loop moves in and the holes grow; holes an inward offset grows into the
  outline become part of it, holes that grow into each other one hole.
  Zero, or no `profile_offset`, builds exactly what the feature builds
  without one.
- **How the profile is offset.** In its plane, as a thin wall's outline
  along a profile is: corners stay sharp where the moved curves meet, a
  curve the offset closes up (a corner arc smaller than the distance) is
  left out. Lines, arcs and circles stay exact; another curve becomes a
  B-spline within 1e-6 mm of its offset. A profile that is one small
  circle (radius 1 mm or less) is offset as a circle, inward and outward,
  like a larger one; an inward offset of its radius or more leaves nothing
  of it and is refused as such.
- **Names.** Each offset segment of a sketch profile keeps the key of the
  sketch segment it comes from (a second piece of one gets the next free
  `occurrence`), and the region its key, so the solid's faces are named as
  without the offset and references to them stay. A face's extrusion
  names each side face after the body edge it comes from,
  `<feature>:side(<edge>)`, and the caps after the face, as without an
  offset.
- **The sketch and the body keep their geometry.** Other features that
  take the same regions see them at their own size; only this feature's
  solid is built of the offset regions. A face's body keeps its face,
  found on it at each recompute.
- **A face's extents.** Every extent a face's extrusion has (distances,
  two sides, symmetric, tapers, a start offset, up to an object, through
  all, To Next): the offset face is what is swept and trimmed, so a side up
  to a face or a body, and To Next, end where the offset footprint meets
  them, in the preview as in the committed feature.
- **Only for sketch profiles of a solid and a solid extrusion's planar
  face.** An extrusion with `thin`, `surface`, `wrap` or without profiles
  or a face (`profile_curves`, `profile_edges`), and a revolution with
  `surface`, `profile_face` or without sketch profiles, refuse it (`a
  profile offset applies to the sketch profiles of a solid extrusion or
  revolution and to the body face of a solid extrusion, not to thin walls,
  a surface, a wrapped extrusion or a revolved body face`); an extrusion
  of a sketch on a curved face fails (`a profile offset needs a sketch on a
  plane; this sketch lies on a curved face`).
- **Refused, in words:** a distance that is no number (`the profile offset
  must be a distance in mm`) or negative (`the profile offset must not be
  negative, got -1: choose Inward to shrink the profiles`, when the feature
  is added or edited); a face that is not planar (`… is not planar: a
  profile offset takes a planar face`); an inward offset that leaves
  nothing of a region or the face (`the inward profile offset is larger
  than the profile allows: nothing of it would be left`) or splits it into
  separate pieces (`the inward profile offset splits a profile into
  separate pieces: use a smaller offset, or select the pieces' areas in
  the sketch as profiles of their own`; for a face `the inward profile
  offset splits the face into separate pieces: use a smaller offset`);
  another offset the kernel cannot make (`the profile offset cannot be
  made at this distance: try a smaller one`).
- **A hole that reaches the outline.** Where an inward offset would grow a
  hole until it reaches the outline (the area would open up there, or fall
  apart), it is refused: `the inward profile offset makes a hole reach the
  profile's outline from 2.5 mm on, which would open up or split the
  profile: use a smaller offset`, and for a face `the inward profile
  offset makes a hole reach the face's outline from 2.5 mm on, which would
  open up or split the face: use a smaller offset`. A hole meets the
  outline at half the shortest gap between them, or sooner where a sharp
  corner of the offset outlines reaches across first. An offset of half
  the gap or more is refused before it is made; the message names half the
  gap (to a thousandth of a millimetre, no trailing zeros) when, a
  thousandth short of it, the outline and each hole offset on its own are
  still as far apart as the gap less twice that offset. When a corner
  reaches across sooner, the message has no size (`… reach the profile's
  outline, which would open up …`), as it has for a smaller offset that
  already meets it. An offset that leaves nothing of the outline itself
  gives the "nothing of it would be left" message, and one that splits an
  area without a hole reaching the outline the split message.
- **At a revolution's axis.** A revolution whose offset carries a profile
  across an axis in the sketch plane (a profile drawn up to the axis,
  offset outward) fails with `the profile offset carries a profile across
  the revolve axis: use a smaller offset, or an inward one`, and one whose
  offset reaches round an axis through the sketch plane with `the profile
  offset makes a profile reach round the revolve axis: use a smaller
  offset`; what the regions before the offset do at the axis stays the
  revolution's own check.
- **A failure inside the offset** is the feature's error, starting
  `profile offset: ` with what the geometry kernel said, in the preview,
  when the feature is added or edited, and when a design with it is opened
  and recomputed; MitCad goes on.
- **Preview** builds the same offset profile as the committed feature; a
  table pattern's row that rebuilds the tool offsets it again.

#### An Extrude cut's walls in sheet metal

An `extrude` with the operation `cut` takes `sheet_walls`, the walls it
leaves in a folded sheet's material:

```json
{"type": "extrude", "profiles": [...], "extent": {"type": "symmetric", "distance": 150},
 "operation": "cut", "participants": ["F3.b0"], "sheet_walls": "square"}
```

- `square` (what the Extrude panel writes for a new cut where the design
  has sheet metal): the walls are rebuilt square to the local sheet faces.
  What the cutter took on the front and on the back surface of each flat
  face and each bend is removed through the whole thickness (the two
  losses of a chart must meet: a through-cut; in a bend see [Sheet Walls
  of Hole and Revolve cuts](sheet-metal.md)), with the touched bends opened
  as Sheet Cut opens them, and the body becomes the rebuilt sheet wherever
  it differs from the cutter's result, without a warning. No material of
  the sheet stays inside the cutter: on a leaning wall one surface's edge
  lies on the cutter and the other short of it, as Sheet Cut to a plane
  cuts. The sheet stays valid and its Flat Pattern holds the cut. A cut
  whose loss on one surface meets none on the other (a pocket, a cut into
  one surface) is refused: `it does not cut through the material in <the
  face>, so its walls cannot be made square to the sheet`.
- `cutter`: the cut keeps the cutter's walls. Where they are not square to
  the material the sheet meaning is lost with `the cut keeps the cutter's
  walls, which are not square to the material, so the sheet cannot be
  flattened; …`, which the Flat Pattern's reason gives.
- Left out (a cut saved without the choice): square in the bends the cut
  crosses, the cutter's walls elsewhere, the sheet meaning lost where they
  are not square; the cut's warning then says so (*The warning of a cut
  saved before Sheet Walls* in [sheet-metal.md](sheet-metal.md)).

With `square` or `cutter`, a cut whose body is no longer sheet metal says
so in its own warning (`its walls cannot be made square to the sheet, so
the body is no longer sheet metal: …`, `the body is no longer sheet metal
and has no Flat Pattern: …`), which the panel's preview shows. Another
operation with `sheet_walls` is refused (`only a cut chooses the walls it
leaves in sheet metal`). Sheet Cut to a plane's refusals of a face removed
whole or a bend cut into end by saying to turn Flip.

#### Joins in a wall's plane beside another wall

An Extrude Join drawn on a flange wall's face up to a slanted wall's
outside surface (a Contour Flange's at 30 degrees beside it, the region
between the wall's end and that surface, extruded by the thickness into the
wall) keeps the body sheet metal: the joined material is the wall's, 2 mm
clear of the slanted wall's end where the walls meet at a corner, and a
Flange on the rest of the edge, Hem, Fold, Unfold and the Flat Pattern take
it. See also [Extend and Joins that stay
sheet](sheet-metal.md#sheet_extend).

- **Only material through the thickness is a flat face's.** Material a flat
  face's front surface gains is that face's only where the result's faces
  on its back surface cover it too; a region they do not cover at all is
  left to the other faces, a region covered in part stays for the rebuild
  to measure, and a sliver stays as it is. (Such a Join's side along the
  slanted wall lies in that wall's front plane and is not material added to
  the slanted wall.)
- **Its own sides and the faces it ends against.** Where a Join cannot stay
  sheet, the material it added is measured with its faces told apart: its
  own sides (the extrusion's, where they stand free) and the faces it
  shares with the body before it (points inside them lie on that body). Its
  own sides not square to the sheet give the taper's words (`the added
  material's sides are not square to the sheet`, the remark `… Extrude it
  straight, without a taper, …`). Its own sides square but a shared face
  not (the Join runs across a bend or into another wall at an angle) is a
  reason of its own, naming the feature whose material it runs into by the
  shared face's name: `the added material runs into SheetContourFlange1 at
  an angle; to join two walls at a corner, use Corner Seam`, the remark
  `This body stops being sheet metal: the added material runs into
  SheetContourFlange1 at an angle. To join two walls at a corner, use
  Corner Seam with Extend Corner, or add the material with Face or
  Extend.` (`the sheet's other material` where the face names no
  feature). A plane or cylinder the kernel stores as a spline or an
  extrusion counts as one; where the kernel cannot place the faces' points
  every face is the piece's own.
- Material a Join adds over a relief of the same wall, or into another
  wall's material with no bend between them: [What a Join gives up to stay
  sheet metal](sheet-metal.md#extrude-joins-on-a-sheet).

#### Extrude's faces

Faces: `side(<segment>)`; `outer(<segment>)` and `inner(<segment>)` for
thin walls (side 1 and side 2); `start(<region>)` and `end(<region>)`.
Walls along curves: `outer(<curve>)` and `inner(<curve>)` along each
curve, `tip0(<curve>)` and `tip1(<curve>)` at an open chain's start (on its
first curve) and end (its last), and the caps keyed by the chain's curves
(`start(r{c1,c4})`). With one side the start is the cap at the start and
the end the far cap; with two sides (and symmetric) the start is the far
cap of side one and the end the far cap of side two. The faces of an
object where the extrusion ends get the cap's name. A side face that a
two-sided taper bends at the start is two pieces (`#0`, `#1`);
`mid(<region>)` is what remains of the start between two sides of
different walls.

An edit that changes an extrusion between one side and two (Two Sides,
Symmetric, Through All both ways; a side of length zero is no side) swaps
`start(` and `end(` of its cap names in everything that refers to them, in
the edit's undo step: the later features (also inside the names of other
faces, edges and vertices), the annotations' picks, the stores beside the
timeline and the bodies' face appearances and print bed faces. So each
keeps its face: one side's far cap is two sides' far cap of side one, and
the cap at the start becomes the far cap of side two, which faces the same
way.

#### Extrude's operations

These results hold for every feature that applies a tool to bodies
(primitives, forms, patterns, mirrors and the others; "as for extrude"
means these rules).

- **New body** makes a body per solid (`<extrude>.b0`, `.b1`, …).
- **Join** fuses the tool with every participant it touches; joined bodies
  merge into the first of them, and a tool solid that touches nothing
  becomes a new body. A tool solid that merges with no body (one that
  touches a body only along an edge or at a point, which cannot make one
  solid with it, or a profile of several that lies away from the bodies)
  is a new body too, and the feature warns: "a part of the joined shape
  touches the bodies at most along an edge or at a point, so it became a
  body of its own", with the box of each such solid as the warning's
  place; the preview's `warnings` carry it while the command panel is
  open.
- **Cut and intersect** work on each participant they reach; a cut through
  all of a body removes it, and a cut that splits a body keeps the body
  for the first piece in geometric order and makes the others new bodies
  of the cut (after an upstream edit the pieces keep their ids: [Splits](#splits));
  a piece with less than a millionth of the volume of the largest piece (a
  needle left where the tool's wall lies almost on a wall of the body)
  stays in that piece's body as a lump. A participant (or lump) lying
  wholly inside the tool of an intersection is kept whole, with its names.
- **A surface body cut by a solid tool** loses the parts of
  its faces inside the tool and stays a surface: no caps, no thickness.
  The tool is the solid as the feature makes it, with its start, extent,
  taper and holes. The faces keep their names, and the cut's edges are open
  edges of the body. Every part outside the tool stays; parts that no
  longer hang together are pieces as a solid's are (above), told apart by
  area, and sheets that lay apart in the body before stay in it, as lumps
  do. A face on the tool's boundary stays. A tool that only touches the
  surface or misses it does not reach it; a surface wholly inside the tool
  is removed, as a solid is. Where the kernel cannot tell which part lies
  inside, the feature fails with the reason and the body stays as it was.
  A preview's `removed_material` gives the area taken as the `amount`.
- A join, cut or intersection that reaches no participant fails.
- **Bodies of several lumps** (disjoint solids, as a combine of bodies
  apart makes it) are worked lump by lump. A cut keeps the first piece of
  each lump and the lumps it does not reach (an intersection leaves
  nothing of those), and only the other pieces of a lump the cut splits
  are new bodies. A join fuses the lumps it reaches with the tool, the
  lumps it does not reach stay in the body, and a body left with several
  solids holds them together; a body merged into another brings all its
  lumps.

#### Extrude's automatic operation

The preview of an `add_feature` or `edit_feature` of an extrusion can
suggest an operation from where the tool lies: `"auto_operation": true`
(optional, false by default). A failed preview of `def` (a Join or Cut
that reaches no body) still carries the suggestion:

```json
{"cmd": "add_feature", "auto_operation": true,
 "def": {"type": "extrude", "profiles": [...], "extent": {"type": "distance", "distance": -5},
         "operation": "new_body"}}
```

An edit uses the same response field:

```json
{"cmd": "edit_feature", "uid": "F4", "auto_operation": true,
 "def": {"type": "extrude", "profiles": [...], "extent": {"type": "distance", "distance": -5},
         "operation": "join"}}
```

The model evaluates the extrusion as a new body first (its tool does not
depend on the operation, and a Cut that reaches nothing makes none), tries
the tool against the visible bodies of the feature's owning component, and
then evaluates `def` as it is; the report is `def`'s, with

```json
"auto_operation": {"operation": "cut", "objects": ["F2.b0"]}
```

- `cut` with the bodies the tool goes into, decided at its start: the
  material just beyond where a side of the extrusion begins lies inside
  the body (a profile on a body's face extruded into it), however far the
  tool goes on through and out of the far side. Each side of Two Sides,
  Symmetric and Through All both ways decides from its own start, `cut`
  when either starts inside; with Start Offset or a start object the start
  is where the tool begins, and a signed side that ends on the other
  side's side moves it to that end. A start outside the body (a profile on
  a plane outside it extruded into it) only touches or overlaps it:
  `join`;
- else `join` with the bodies it touches or overlaps (extruded away from
  the face); a tool that touches a body only along an edge or at a point
  is suggested `join` too, and that join then makes the tool a body of its
  own and warns ([Extrude's operations](#extrudes-operations));
- else `new_body` with no objects (nothing near, an empty design, hidden
  bodies, other components' bodies).

An addition considers bodies at the current marker. An edit considers the
bodies strictly before the edited feature's timeline position, regardless
of the current marker: its own result and later features' geometry and
bodies never count. Visibility is the document's current body visibility;
the active component does not change the edited feature's ownership.
Distances use their evaluated parameter values. The returned geometry and
retained preview are the ordinary `def` preview, including its stored
participants or assembly Cut scope, even when the suggestion differs.
Computing the suggestion changes no stored definition, marker, body result,
revision or undo/redo step; a cancelled computation clears the preview and
leaves the document unchanged, and so does a contact test that runs out of
memory: the preview is refused with `tool contacts: out of memory` instead
of suggesting an operation without that test's answer. The test is cheap enough to follow a
dragged distance. Only extrusion previews answer it; other feature types
return their normal preview without `auto_operation`.

The suggestion is optional report data: the application decides whether to
follow it, and the stored definition is always the one explicitly
committed. The application asks it only for a new extrusion: while it
follows the suggestion, and, after the user chose the operation, with the
preview of a direction flip, whose failure then tries the suggested
operation. Press Pull on a profile, whose panel has no Operation row, asks
it with every preview and takes the answer. An edited extrusion keeps its
stored operation, so the
application sends no `auto_operation` with an `edit_feature`; the model
still answers one that does (`app/COMMANDS.md`, *Extrude*).

### Assembly scope for Extrude Cut

An optional `cut_scope` makes one cut across component definitions (an
`extrude`, a `revolve` or a `hole` with the operation Cut):

```json
{"context": {"component": "C1", "occurrence": "O1"},
 "targets": {"type": "automatic",
             "excluded": [{"component": "C2", "occurrence": "O2"}],
             "excluded_bodies": [{"component": "C1", "occurrence": "O1", "body": "F2.b0"}]}}
```

`context` names the sketch's or feature's owning component and the exact
absolute occurrence path in which the tool is displayed. Root uses `C0`
and `""`. Target identities use the same absolute-path convention,
including nested paths such as `O3/O4`. Missing paths fail; there is no
first-occurrence fallback.

**Targets.** `automatic` considers the bodies available before the cut
across the assembly, then cuts eligible actual intersections except the
persistent component and body exclusions and the components that move
against the context through joints (below). New intersections join the
scope; changing an extent never removes an exclusion. Alternatively,
`{"type": "explicit", "included": [...]}` limits it to the listed
component/path pairs; `included: []` means no targets. Both modes accept
`excluded_bodies` for finer selection. A missing included target fails the
cut, instead of broadening its scope; so does an exclusion whose path
places another component, and an excluded body that is in another
component. An exclusion at a path with an occurrence that is not in the
design is ignored. A failing target's row in `cut_targets` says
its `reason` in plain words, without ids (the row names its component);
the feature's error names the occurrence, component or body for agents.
The creators of the context and of included
components must precede the feature. Automatic discovery reads only the
preceding timeline state, and of later features only the definitions of
joints, so later features cannot form a dependency cycle. Deleting a
component definition follows normal dependent-feature deletion, including
cuts that explicitly include it; Undo restores the cut and its scope.
Missing occurrence paths after other edits remain repairable failures.

**Exclusions are no references.** An occurrence in `excluded` or a body in
`excluded_bodies` names what the cut leaves alone, so it makes the cut a
dependent of no feature that builds that occurrence's bodies or that body:
the `dependents` query does not list the cut for them, `delete_feature`
deletes them without refusing, `delete_feature` with `"dependents": true`
does not take the cut along, and they may be suppressed or moved after the
cut. An exclusion of an occurrence that is not placed yet at the cut or
is not in the design (designs saved from Edit in Place by earlier versions
may name the assembly that was around them), or of a body that is not there at the cut, leaves nothing alone there and
does not fail it. When a delete (`delete_feature`, `delete_occurrence`,
`build_remove`) takes the excluded occurrence or body out of the design,
or the feature that made the body, the exclusion is dropped from the
scope: the cut keeps working, and the command's result has an `info`
notice about the cut (`target`: its uid) for each exclusion dropped. Undo
restores it. The real references keep their dependencies: an explicit
scope's `included` components, `participants`, `object_links`, the
profile's sketch and its projections, and planes on another component's
geometry. The cut scope is the only stored list of what something leaves
out: `combine` (its tools and `tool_links`), `split_body` (its tools and
`tool_links`), the moves (the bodies and occurrences they move), the
patterns (their objects) and Section Analysis (its plane's and axis'
occurrences) name only what they use, so what they name stays a
reference; the `interference` query's `bodies` are a query's input, not
stored in the design.

**Only Cut activates `cut_scope`**, and an active scope cannot be combined
with a nonempty `participants` list (`cut_scope requires no legacy
participant list`). Other solid operations may retain a dormant scope so
that changing back to Cut restores the chosen targets and exclusions. For
a non-Cut that has never chosen targets, the scope may contain
`"initialize_on_cut": true` (default false, omitted when false). The
editor then initializes automatic targets and samples current visibility
when Cut is chosen, removing this flag before submission. Cut rejects a
scope whose flag is still true. Automatic Join participants remain Join
bookkeeping; explicitly selected local participants keep local behaviour
without a scope. A dormant scope affects no geometry, references, target
discovery or feature replay; it is checked when Cut activates it again.
Surface, face-profile, body-edge and wrapped extrusions reject scopes, and
so does a surface revolution (`a surface revolution cuts nothing, so it
takes no cut_scope`). Without `cut_scope` the cut works on its own
component's bodies, an empty `participants` list meaning all of them.

**Tool length.** In an `automatic` scope Through All uses all discovered
bodies, including excluded or disabled ones, to define the tool length;
toggling a target does not shorten the tool. In an `explicit` scope it
uses the bodies of the included components, which it goes through
entirely (*Saved explicit cut scopes* in
[core.md](core.md)). A side To Next, and a Hole, use every discovered body
in both. Every Boolean uses the target's local frame.

**No target.** A scoped cut that reaches no body it may take fails with
`No eligible components intersect the cut`. When the same cut with `flip`
reversed would cut such a body (a checked, eligible component's body that
is neither excluded nor a mesh), the failure says so instead: `No eligible
components intersect the cut. Try Flip: the other direction cuts a
component` (a cut drawn out of the body's face is the usual case). A
symmetric extent and Through All to both sides, which Flip does not
change, never give the hint. The application turns the Flip of a new
extrusion whose Cut the user chose by hand by it (`app/COMMANDS.md`,
*Extrude*); without it nothing is turned.

**Pieces.** The first surviving piece keeps its body ID; additional pieces
receive IDs of the cut and all pieces retain the target component's
ownership (ids kept after upstream edits as in [Splits](#splits)). Results
publish atomically, so a target failure leaves all preceding bodies
unchanged.

**Linked and multiply placed components.** A linked component (or one
inside a linked component) and a component placed more than once (more
than one path from the root, hidden occurrences and repetitions through
shared parent assemblies included) are components whose definition the
cut may not change. An automatic scope leaves them out: their rows are not
`eligible`, with a reason (`Linked component, so it is left out; check it
to machine this occurrence in this assembly only. Its design stays as it
is.` or `Placed more than once, so it is left out; check it to machine
this occurrence only. The other occurrences stay as they are.`) and
`"assembly_cut": true`. An explicit scope that includes such an occurrence
machines that occurrence only, in this assembly, its definition and the
other occurrences unchanged (*Assembly cuts* in
[assemblies.md](assemblies.md): the kept frames, the pieces, the queries
that show them).

**The cut's own component.** The extrusion's own component
(`context.component`) is the exception: a cut made inside it changes its
definition, as any of its features does, so however many occurrences place
it, its bodies are one target, at the context occurrence, and every
occurrence shows the result. Its row is eligible and, with more than one
occurrence, carries a `note` (`Component being edited; the cut changes all
2 occurrences.`); its other occurrences get no rows. Explicitly including
it at another occurrence fails; exclusions stored for its other
occurrences are ignored. Other components below it that are placed more
than once are left out as above. A mirror or a pattern repeats a scoped cut
only in its own component ([Mirrors and patterns of a scoped
cut](#mirrors-and-patterns-of-a-scoped-cut)).

**Components that move through joints.** An automatic scope leaves alone a
component that moves against the context through joints, so that a link's
holes and recesses never cut the link it turns on and no body changes with
the mechanism's pose (a joint drag, `drive_joint`, an animation). Its row
is unchecked and not `eligible` in the automatic scope, with the reason
`Moves against this component through joints, so it is left out; check it
to cut it as well.` and `"joint_motion": true` (left out when false), which
tells it from the rows unavailable for other reasons: the Affected
components list lets the user check it, and an explicit scope that
includes it cuts it as any other target (the list's step from one scope to
the other: `app/COMMANDS.md`, "Extrude, Affected components"). An explicit
scope marks no row. What moves is read from the joints, as-built joints
and rigid groups of the whole design that are not suppressed, wherever
they are in the timeline (adding, suppressing or editing one evaluates the
cut again): the joint solver's units, an occurrence placed in a joint's
component with those its rigid joints and rigid groups join to it, move
when a joint with free motions connects them and no member is grounded or
joined rigidly to its component's own geometry. Below the occurrences the
context's path and a target's path share, the target moves against the
context when their first occurrences are different units of which one
moves, or an occurrence further down either path moves. The context's own
component is always cut. Assembly constraint sets do not count.
Occurrences no joint names do not move: an automatic cut reaches them, and
a designer moving one by hand changes what it cuts.

**Inserted designs.** An automatic scope finds its targets in the design
the cut was made in. `insert_component` with `"link": false` and a
library part inserted as a copy turn it into an explicit scope: the
context, then the other copied components (the inserted design's root
among them) that are placed once, not linked, made before the cut and not
excluded, at their paths in the new design; excluded bodies stay. The cut
then reaches nothing of the design it is inserted into, wherever the copy
is placed; the Affected components list shows the new design's components
it intersects unchecked, to be chosen. Paste New and other copies within
one design keep an automatic scope automatic, and an automatic scope a
design has stored stays automatic (its components that move through joints
left alone by the rule above).

The normal feature preview adds `cut_targets`:

```json
{"mode":"automatic", "selected_components":2, "selected_bodies":3,
 "can_commit":true,
 "rows":[{"component":"C1", "occurrence":"O1", "name":"Bracket",
          "path_name":"Root / Bracket:1", "intersects":true,
          "eligible":true, "checked":true, "partial":false, "reason":null,
          "bodies":[{"body":"F2.b0", "name":"Body1", "checked":true}]}]}
```

Rows contain intersecting bodies, plus stored component/body exclusions or
explicit inclusions even when they no longer intersect. `partial`
identifies a component with only some intersecting bodies checked. Boolean
intersection, not bounding-box overlap alone, determines membership. The
report is retained for no-target and unsupported-target evaluation errors;
the ordinary preview status/error and `can_commit` control acceptance. A
missing report means the tool or context could not be evaluated and the
previous list must not be used. `"flip_would_cut": true` (left out when
false) marks a cut that reaches no body but would cut one with `flip`
reversed (the Flip hint above); the rest of the report is the miss's own,
and the Cut targets panel's status line then suggests Flip.
`"failed": true` (left out when false) marks a row where the
cut's boolean failed on one of its bodies: its `intersects` is then not
known, and its `reason` is the geometry kernel's text without the row's
`path_name` before it, with its `[placed: …]` tail (the places the
Affected components list paints while the pointer is over the row; the
list shows the text before the tail). The feature's own `error` keeps the
row's name before the kernel's text.

#### Mirrors and patterns of a scoped cut

A mirror or a pattern of features (any pattern type) repeats a cut with a
`cut_scope` in the cut's own component: its copies cut the bodies of that
component that the scope does not exclude, and nothing else. Other
components do not refuse it as long as neither the cut nor a copy reaches
them; the cut's own result says what it reached (the `cut_targets` of its
evaluation, a row of another component with a body cut). The mirror or
pattern is added and fails where it is evaluated, in words with the cut's
and that component's names and the component's occurrence as the failure's
place (no ids), when:

- the cut also cuts another component (its result changed a body there,
  or its explicit scope includes one): `Could not mirror Extrude2: it also
  cuts Component1, and a mirrored or patterned cut changes only the bodies
  of its own component. Leave that component out in the cut's Affected
  components.` (`Could not repeat Extrude2 in the pattern: …` for a
  pattern);
- one of its copies would cut a body of another component that the scope
  takes (checked, eligible, not excluded, not a mesh), so that it is never
  left uncut there silently: `Could not mirror Extrude2: its mirrored copy
  would also cut Component1, and a mirrored or patterned cut changes only
  the bodies of its own component.` (`Could not repeat Extrude2 in the
  pattern: a copy of it would also cut Component1, …`). With `"compute":
  "optimized"` and a fillet or chamfer among the features, whose faces are
  copied instead of the features, each copy of the cut is checked the same
  way first; a pattern none of whose copies reaches another component
  keeps the face copy;
- its own component is not eligible (`Could not mirror Extrude2:` and the
  row's reason), or no body of it is left to cut (`Could not mirror
  Extrude2: it cuts no body of its own component, and a mirrored or
  patterned cut changes only the bodies of its own component.`).

Cuts without a stored scope (a cut from a body face, a cut saved without
one, a Hole) are repeated as any feature is.

#### Whole bodies of other components in an automatic cut scope

An `automatic` cut scope finds its targets again at every recompute, so a
component that comes to lie in the tool would be cut without anyone
choosing it: one that goes back to its stored placement when the joint
that placed it is deleted (`delete_feature` of the joint by itself, and its
redo; a joint deleted as a dependent leaves its component where it was),
or one dragged or placed there. Where the cut would leave nothing of a
body of another component (not the cut's own component, and not an
occurrence it machines), that body stays as it is:

- the cut's other targets are cut, and the cut has the warning `The cut
  would take away a whole body of another component, so that body is left
  as it is.` (the `timeline` query's `status` `warning`);
- a cut that then cuts no body fails with `The cut would only take away
  whole bodies of other components, so they are left as they are and
  nothing is cut.` instead of `No eligible components intersect the cut`;
- in `cut_targets`, the body's row `intersects`, the body is not
  `checked`, the row's `reason` is `Lies wholly inside the cut, so it is
  left as it is.` (when it had none) and it has `"kept_whole": true` (left
  out when false). The Affected components list lets the row or the body
  be checked, which turns the scope explicit with it, as for a row that
  moves through joints.

An `explicit` scope cuts what it includes: a body it leaves nothing of is
removed, and so is the cut's own component's body in either scope. The
rule holds at every recompute, so a design saved with such a body cut away
shows it again when it is opened.

### Implementation of extrude

<!-- mcp: internal -->

- Code: `core/model/src/features/extrude.rs` (`ExtrudeDef`, `Extent`,
  `Side`, `Start`; `Extent::ToNext`, `Side::ToNext`, `next_target`,
  `ExtrudeDef::to_next_error`; `ExtrudeDef::face_tool`,
  `ExtrudeDef::taper_sets`), `extrude/thin_source.rs` (`WallEdges`,
  `ExtrudeDef::face_wall_tool`, `ExtrudeDef::edge_wall_tool`,
  `edge_frame`, `edge_pieces`, `edges_plane`), `extrude/taper_edges.rs`
  (`body_picks`, `WallSource`, `sketch_walls`), `extrude/profile_edges.rs`
  (`ProfileEdges`, `EdgeProfile`, `ExtrudeDef::edge_profile_tool`,
  `ExtrudeDef::edge_profile_sheet`), `curve_loop.rs`
  (`boundary_regions`, `edge_regions`), `features/profile_offset.rs`
  (`signed_distance`, the revolve axis checks), `features/extrude_scope.rs`
  (`CutScope::apply`, `CutScope::machines`, `KEPT_WHOLE`,
  `KEPT_WHOLE_ONLY`, `KEPT_WHOLE_ROW`, `CutTargetRow::kept_whole`, the row
  reasons), `core/model-commands/src/document/auto_operation.rs`,
  `features/join_elsewhere.rs`, `sheet/rederive.rs` and
  `sheet/rederive_bends.rs` (`SheetWalls`), the panel
  `app/commands/ExtrudeCommands.cpp` (`extrudeCommand`) and
  `app/framework/CutTargetsPanel.cpp`.
- Geometry: `geometry/src/extrude.cpp` (`extrude_feature`; a `to_object`
  reached the other way is turned by `turns_to_target`),
  `geometry/src/sweep.cpp` (`trimmed` with `Target::Body` of the bodies as
  one compound for To Next and up to a body, `outline_walls`,
  `not_across_error`, `runs_into`, `taper_closure`,
  `detail::offset_outlines`, `detail::offset_sweep_face`),
  `geometry/src/face_extrude.cpp` (`Kernel::extrude_face`, with a
  `turns_to_target` of its own),
  `geometry/src/wall_taper.cpp` (`ExtrudeSide::walls`,
  `FaceExtrudeSpec::walls1` and `walls2`, `KernelError::TAPER_EDGES_*`),
  `geometry/src/profile_offset.cpp` (`offset_regions`,
  `detail::offset_area`, `reach_message`; OCCT's wire offset; the message
  templates `KernelError::PROFILE_OFFSET_HOLE_REACHES_PROFILE`, `…_FACE`,
  `profile_offset_hole_reaches_profile_from` and `…_face_from` in
  `core/model-base/src/kernel.rs`), `FaceExtrudeSpec::profile_offset`
  (signed mm, positive outward; the bridge's
  `FaceExtrusion::profile_offset`). A wrap is `Kernel::wrapped_emboss`.
- The line object's angle limit is `LINE_ANGLE` (1e-6 rad).
- The resolved taper is built as the prism with (widening) or without
  (narrowing) the wedge each wall sweeps and a pyramid at each corner whose
  offsets part. A widening taper's fuse that comes out with no solid or
  short of the far end is a failed boolean, not a closing: it is tried
  again with a small tolerance, else the taper fails in words. A taper the
  kernel cannot build is explained where the profile offset in its plane
  (OCCT's offset of the near cap) meets or shrinks walls: the profile is
  offset at 64 heights up to the far end (`taper_closure`), side by side
  in batches of as many heights as the computer has cores (at most 16),
  each worker on a copy of the profile's face; the first height whose
  offset changed shape, in the order of the heights, is taken. The far
  end's offset, made first to see that anything changes, is not made again
  as the last sample. "Invalid shape" errors keep the `BRepCheck_…`
  findings in their detail. Where OCCT's draft cannot lean a wall the
  walls are ruled to OCCT's offset curve. The OCCT port links OCCT so that
  each library calls its own copy of a header function that throws (a
  profile of hundreds of edges whose taper's fuse merged the result's
  faces ended the process on Linux otherwise;
  [third_party/vcpkg-ports/README.md](../../../../third_party/vcpkg-ports/README.md)).
- A direction of its own is built as the taper along the normal to the
  same height (the distance times the cosine c of the direction's angle to
  the normal, the taper's tangent over c) sheared along the direction,
  which keeps the planes parallel to the sketch, and gives the side faces
  back their planes (as the FreeCAD import's pads along a custom direction
  are).
- The profile offset runs as an operation of its own,
  `detail::run("profile offset", …)`, so a crash or an error of OCCT's
  inside it becomes the feature's error; a lone circle of radius 1 mm or
  less is offset as a circle (OCCT port patch 4364, whose wire offset
  crashed computing its map of bisectors;
  `third_party/vcpkg-ports/docs/opencascade-patch-tests.md`). The other
  entries that reach OCCT's wire offset run as operations too: Thin
  Extrude's walls (`wall_faces`, `chain_wall_faces` under `extrude`), a
  body face's profile offset (under `extrude face`) and a tapered sweep
  (under `sweep`). The outline and each hole of a hole-reach check are
  offset on their own (a hole as the area inside it), so the kernel never
  offsets loops that nearly touch.
- The automatic operation's test: bodies whose bounding boxes the tool's
  does not reach are apart without more (`Kernel::enclosing_box`); the
  others get `Kernel::tool_contacts`, the contact test Join uses
  (`geometry/include/mitcad/geometry/contact.hpp`). Where the tool touches
  a body, its start is the same extrusion, from the same start with the
  same profile, walls and taper, 0.000002 mm long (half the extrusion when
  that is shorter) on each side, evaluated in place of the feature:
  `Kernel::tool_contacts` of that start against the tool tells that it
  lies in the tool (a side up to an object is tried both ways). The test
  against the touched bodies classifies a point inside each of its solids
  (one per profile area).
- The imports: `full_length` is `isFullLength` in .f3d designs, and the
  two-sided caps are their `startFaces` and `endFaces`; a negative
  symmetric distance is what an .f3d design that gives
  `-CoverThickness / 2` builds.
- Tests: `geometry/tests/test_extrude_feature.cpp`
  (`test_to_an_object_behind_the_start`, `test_oblique`,
  `test_to_next_bodies`, `test_to_adjacent_faces_unreached`,
  `test_to_faces_and_bodies`), `cli.extrude_cut_reported`,
  `cli.extrude_to_next`, `cli.taper_many_edges_reported.<case>`
  (`tools/cli/taper-many-edges-reported-test.py`, the reporter's two
  outlines of about 300 segments each under `MITCAD_MITCAD_REPORTED`,
  skipped without them: both at 10 mm and 1 degree, two valid solids; one
  outline and both at 100 mm, each previewed and added, valid solids of the
  tapered profile's volume; also with
  the AppImage's mitcad-cli, `tools/appimage-test.sh`),
  `core.model.features-profile` (`extrude_to_next_tests.rs`),
  `core.model-tests.features-extrude` (`thin_source_tests.rs`,
  `taper_edges_tests.rs`, `taper_edges_thin_tests.rs`,
  `profile_offset_tests.rs`, `profile_offset_crash_4364_tests.rs`,
  `profile_edges_5020_tests.rs`), `geometry.taper_edges`,
  `geometry.profile_offset` (`test_profile_offset.cpp`, among them
  `test_inward_offset_that_grows_a_hole_into_the_outline_is_refused`:
  a 40 x 30 plate with a 10 mm hole 5 mm from one side, Inward 2 mm builds,
  2.5, 3, 4 and 8 mm refused naming 2.5 mm, 16 mm leaves nothing),
  `geometry.profile_offset_crash` (a crash forced with
  `MITCAD_TEST_OCCT_CRASH="profile offset"`),
  `geometry.port.4364`,
  `core.profile_offset_reported`, `cli.profile_edges_5020`, `cli.sheet_cut_square_walls`
  (`tools/cli/tests/sheet_cut_square_walls.json`), `core.model-tests.sheet`
  (`sheet_walls_tests.rs`), `core/model-tests/joints/src/joint_delete_keeps_body_4329_tests.rs`,
  `core.joint_delete_keeps_body_reported`,
  `core/model-tests/features-patterns/src/auto_operation_tests.rs`,
  `core/model-tests/features-patterns/src/previewed_tool_6402_tests.rs`, the
  UI tests `tools/ui-profile-offset-test.sh`,
  `tools/ui-extrude-thin-body-geometry-test.sh`,
  `tools/ui-extrude-taper-edges-test.sh`, `tools/ui-profile-edges-test.sh`,
  `tools/ui-auto-operation-test.sh` and
  `tools/ui-auto-operation-through-test.sh`.
- Joins in a sheet wall's plane: `core/model/src/sheet/rederive.rs`
  (`derive`, `derive_walls`, `through_thickness`, `said_why`),
  `core/model/src/sheet/rederive_words.rs` (`Misfit::RunsInto`, `Found`,
  `fit`, `own_faces`, `recognised`), `Kernel::recognised_face_geometries`.
  Tests: `rederive_words.rs` unit tests (`fit`'s taper, shared faces and
  the words), CLI `sheet_extrude_join_wall` (a flange wall joined up to a
  30-degree contour flange, a Flange beside it, the Flat Pattern, a tapered
  Join's words and a Join across the contour flange's bend that runs into
  it), `sheet_extrude_join`, `sheet_extend*`.

### revolve

A revolution: profiles turned about an axis into a solid (or, with
`surface`, into walls without caps), joined to, cut from or intersected
with bodies, or made a new body.

```json
{"type": "revolve",
 "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "axis": "y",
 "extent": {"type": "angle", "angle": 1.5708},
 "operation": "new_body"}
```

- `profiles`: regions of one sketch, as for [extrude](#extrude).
- `profile_curves`: sketch curves of one sketch or several as the profile,
  as an extrusion's: a solid revolution turns the areas their closed loops
  bound, a surface revolution their loops and open chains. No `profiles`,
  `curves` or `profile_face` beside them.
- `profile_edges`: edges of one body as the profile ([Body edges as the
  profile of Extrude and
  Revolve](#body-edges-as-the-profile-of-an-extrusion-or-revolution)); no
  `project_axis` with them.
- `profile_face` (optional): `{"body": "F2.b0", "face":
  "F2:side(c1[c4,c2])"}`, a planar face of a body as the profile instead
  of `profiles`, as an extrusion's `profile_face`: its bounded area, holes
  kept, turned about the axis. The face is found by its topological name
  on every recompute; the feature depends on its body and on the features
  the name refers to. Extents `angle`, `full`, `symmetric`, `two_sides`
  (as for profiles: a negative single angle turns the other way, a side of
  nothing leaves one side) and `to_object` (the positive way up to the
  object as for profiles, with the same plane, face and body
  rules, `object_links` and refusals; the face's turn is trimmed where it
  first reaches the object, or with a body's `through` where it leaves the
  body for the last time, and the object's body is a dependency, so the
  turn follows a move of that body); no `profiles`, `surface`, `curves`
  or `project_axis` (refused: `a revolution of a body face takes no
  sketch profiles or edges`, `a revolution of a body face has no surface
  or curves`, `a revolution of a body face does not project its axis`).
  The face may touch the axis. A face that straddles the axis line is
  parted there as a sketch profile is (below), for every
  extent of less than half a turn and up to an object. A face that is
  gone, not planar, a mesh body's, names several faces, straddles the
  axis for half a turn or more (`the face reaches 0.64 mm past the
  revolve axis; it can only turn less than half a turn`; up to an object:
  `…, and the turn up to the object is half a turn or more`) or has the
  axis through it fails the feature, and so does an axis square to the face,
  beside it or at its rim, about which it turns within its own plane and
  sweeps no volume (`the revolve axis is square to the face`), and an object
  the turn does not reach with the whole face (`the target does not cut across the whole profile`); no
  other profile is taken instead. Faces: `side(<edge>)` from each edge of
  the face off the axis (by the edge's name in the body, an edge without
  one by its index among the face's edges), `start(<face>)` and
  `end(<face>)` keyed by the stored face reference (up to an object, the
  end is where the turn meets it); a full turn has no caps.
- `surface`, `curves`: a surface revolution, walls without caps, a new
  body or component (`a surface revolution is a new body or a new
  component`), of the profiles and of sketch curves or a curve feature's
  curve (`{"feature": "F7"}`, about the axis as it is, without
  `project_axis`); see [Surface extrusions, revolutions, sweeps
  and lofts](sweeps-surfaces.md#surface-extrusions-revolutions-sweeps-and-lofts).
- `axis`: a line reference: a sketch line `{"sketch": uid, "curve":
  "c4"}` (from its start to its end; any line, also a construction or
  centre line), an origin axis, a construction axis `"F7"`, a straight
  edge `{"body": b, "edge": e}` or a fixed axis. `project_axis: true`
  projects it into the sketch plane.
- `extent` (positive by the right hand rule about the axis direction):
  - `{"type": "angle", "angle": a}`: one side; negative turns the other
    way; zero is refused (`the revolve angle must not be zero, got 0`);
  - `{"type": "full"}`;
  - `{"type": "symmetric", "angle": a}`: a to each side;
  - `{"type": "two_sides", "angle1": a1, "angle2": a2}`: a1 not negative;
    a negative a2 ends side two past the profile: the turn runs from -a2
    to a1, so a1 + a2 must be more than zero (not for a body face);
  - `{"type": "to_object", "object": <object>}`: the positive way to the
    first face of the object reached (a plane, a face or a body, not a
    point or a line, [extrude](#extrude)'s `<object>`); with a body's
    `"through": true`, through the body to its last face, where the turn
    leaves it for the last time: the pieces of the turn are taken in the
    order of their angles about the axis up to the last one inside the
    body. A part of the profile that meets none of the object's faces
    fails as an extrusion's does ([A part of the profile without an
    end](#a-part-of-the-profile-without-an-end)).
- `object_links`: the body of another component that the `to_object`
  object is or is a face of, with where it is seen, `{"F2.b0": {"source":
  "O1", "target": "O2"}}`, as an extrusion's `object_links`: the body is
  read in its component and moved into the revolution's coordinates by the
  occurrences' placements at its point of the timeline. Without a link
  another component's body fails the revolution; a link for a body that is
  not the object's is refused (`body … is linked but not an object's`).
- `operation`, `participants`: as for extrude ([Extrude's
  operations](#extrudes-operations)), `new_bodies` and `new_components`
  too ([New Bodies and New Components](#new-bodies-and-new-components)).
- `cut_scope` (optional): the bodies a Cut takes across the components of
  an assembly, as an extrusion's ([Assembly scope for Extrude
  Cut](#assembly-scope-for-extrude-cut)): made in an assembly, it may
  machine the occurrences of linked and multiply placed components it
  includes. Kept without effect for the other operations; not with a
  `participants` list, and a surface revolution takes none.
- `profile_offset` (optional): the sketch profiles offset in their plane
  before they are turned, as an extrusion's, only with sketch profiles of
  a solid revolution ([Profile offsets of a solid Extrude and
  Revolve](#profile-offsets-of-a-solid-extrusion-or-revolution), with the
  refusals at the axis).
- `sheet_walls` (optional, only with `cut`): `square` or `cutter`, the
  walls a cut leaves in a folded sheet's material, as an Extrude cut's
  ([An Extrude cut's walls in sheet
  metal](#an-extrude-cuts-walls-in-sheet-metal); across a bend *Sheet
  Walls of Hole and Revolve cuts* in [sheet-metal.md](sheet-metal.md));
  another operation with it is refused (`only a cut chooses the walls it
  leaves in sheet metal`).

The profile may touch the axis. Regions that touch are united into one
face before the turn, so two parts of one surface that their shared edge
would cut in two stay one face. A profile that straddles the axis line (an
imported one: an edge on the axis with a part beyond it) is parted at the
line and each part turns on its own side, for a turn of less than half a
turn, and up to an object: each part turns up to the
object (a plane through the axis is reached by the parts on both sides
after the same angle) and the parts are fused. A part that reaches the
object only after half a turn or more, and a turn of half a turn or more,
would make the parts overlap: refused, saying how far the profile reaches
past the axis (`a profile reaches 5 mm past the revolve axis; it can only
turn less than half a turn`, up to an object `…, and the turn up to the
object is half a turn or more`). An axis that passes through a
profile is refused, and so is an axis square to the sketch plane, about
which a profile turns within its own plane and sweeps no volume (`the
revolve axis is square to the plane of profile <region>`). Faces are named as an extrusion's (a face across two
regions carries both their segments' names); a full turn has no caps. An
edit that gives a revolution a second angle (Two Sides, Symmetric) or
takes it away swaps `start(` and `end(` of its cap names in what refers to
them, as an extrusion's edit between one side and two does ([Extrude's
faces](#extrudes-faces)). A pattern's copy of a revolution of body edges
is the moved tool.

#### Implementation of revolve

<!-- mcp: internal -->

Code: `core/model/src/features/revolve.rs` (`RevolveDef`,
`RevolveDef::edge_tool`, `RevolveDef::edge_sheet`), the face's turn
`Kernel::revolve_face` (`geometry/src/face_revolve.cpp`). `project_axis`
is `isProjectAxis` in .f3d designs, and a symmetric angle is measured as
.f3d designs measure it. Tests: `geometry/tests/test_revolve.cpp`
(`test_to_object`), and those of the shared options under [Implementation
of extrude](#implementation-of-extrude). A body face up to an object
turns as the sketch regions do, almost a full turn trimmed
with the target's tool (`detail::trimmed` about the axis), in
`FaceRevolveSpec::target`; tests `geometry/tests/test_face_revolve.cpp`
(`test_split_tube_up_to_the_turned_end`, `test_up_to_plane_face_and_body`),
`core/model/src/face_revolve_tests.rs` and
`cli.revolve_face_to_object_reported`.

### Patterns

A pattern repeats bodies, features, faces or components at its elements:
a grid (`rectangular_pattern`), turns about an axis (`circular_pattern`),
places along a path (`path_pattern`), the rows of a design table
(`table_pattern`), scaled copies in place (`scale_pattern`) or points
(`pattern_at_points`). What the patterns share is described here; each
type's own fields are in its subsection, and a [mirror](#mirror) shares
much of it.

```json
{"type": "rectangular_pattern",
 "objects": {"type": "features", "features": ["F4"]},
 "direction1": {"axis": "x", "quantity": 3, "distance": 20},
 "direction2": {"axis": "y", "quantity": 2, "distance": 20, "symmetric": false},
 "distance_type": "spacing", "compute": "adjust", "suppressed_elements": [4]}
{"type": "circular_pattern", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
 "axis": "z", "quantity": 4, "angle": 6.283185307179586, "symmetric": false,
 "axis2": {"axis": "x", "quantity": 3, "angle": 3.141592653589793, "symmetric": true}}
{"type": "path_pattern", "objects": {"type": "faces", "body": "F2.b0", "faces": ["F4:side(c1)"]},
 "path": {"sketch": "F9", "curve": "c1"}, "quantity": 4, "distance": 15,
 "distance_type": "spacing", "start": 0, "flip": false, "along_path": false, "symmetric": false}
```

The fields the rectangular, circular and path patterns share (the
others take those their subsections name):

- `objects`: what is repeated.
  - `{"type": "bodies", "bodies": [...]}`: each copy a new body
    `<pattern>.b<k>`, k = (element − 1) · (number of bodies) + (position
    of the body), so suppressing an element keeps the other ids.
  - `{"type": "features", "features": [...]}`: the features' tool bodies,
    combined with the bodies again by each feature's own operation. Only
    features that leave a tool ([Adding to the API](core.md#adding-to-the-api)),
    and fillets, chamfers, threads and drafts
    ([Fillets and chamfers among the features](#fillets-and-chamfers-among-the-features)).
    A feature that leaves no tool is refused: `<name> cannot be patterned
    or mirrored as a feature: a <type> has no tool body to repeat; to copy
    what it made, choose Bodies as the type and select its bodies` (for a
    feature that makes bodies), else `<name> (<uid>) cannot be patterned or
    mirrored: a <type> has no tool body`; a patch sewn onto the body it
    fills says that a copy of the feature cannot repeat it and to choose
    Bodies.
  - `{"type": "faces", "body": ..., "faces": [...]}`: faces of one body
    ([Patterns of faces](#patterns-of-faces)). A pattern of faces cannot be
    patterned again (`… cannot be patterned or mirrored: it repeats faces,
    not …`).
  - `{"type": "components", "occurrences": [...]}`: occurrences
    ([Patterns of components](#patterns-of-components)).
- A pattern of patterns: a pattern or mirror of features among the
  `features` stands for its originals at each of its elements (the
  original's too, not the suppressed ones): the copies go to every
  product of the inner and the outer elements, the inner one applied
  first. A feature the `features` reach at the same place more than once
  (a mirror of a feature and of a mirror or pattern whose original it is)
  is copied once there. A pattern or mirror of bodies among the
  `features` stands for its bodies as they were before it, at each of its
  elements: the copies of those bodies go to every product of the
  elements, as new bodies `<pattern>.b<k>` (k counting them in order) or,
  with `combine`, joined to the body (as the patterns before left it)
  where they touch, each copy of the body scaled and skipped on its own.
  Such patterns of bodies cannot be mixed with features (`patterns of
  bodies cannot be patterned together with features`).
- `inner_elements` (rectangular and path patterns; optional, default
  empty: every element): numbers of the elements of each pattern or
  mirror among the `features` (0 its originals, 1 its first copy, …),
  each listed once: only the copies those elements placed are repeated at
  the outer pattern's elements; plain features among the objects are
  repeated as usual. Refused: a number listed twice (`inner element <n>
  is listed more than once`); `inner_elements` without a pattern or
  mirror among the features (`inner elements need a pattern or mirror
  among the features it copies`). A number the inner pattern does not
  have fails the feature with a message that says how many elements the
  inner pattern has. The `.f3d` import uses it where a file patterns an
  earlier pattern and copies only one of its elements: after the read
  definition (a rectangular pattern: and the inner pattern's originals),
  it tries each element of the inner pattern, at most eight (a path
  pattern: the element nearest the objects' centre stored in the file
  first; a rectangular one: in their order), and the file's history picks
  the one the file made ([f3d-components.md](../../../import/docs/f3d-components.md)).
- Quantities include the original. `distance_type`: `spacing` between
  neighbours or `extent` from the first element to the last (a
  rectangular pattern also `to_object`). A negative distance or angle
  goes the other way. `symmetric`: the quantity's elements lie on both
  sides of the original, ⌊quantity / 2⌋ before it and the rest after, with
  the spacing as without (a full turn is not affected).
- Elements: element 0 is the original. Along a direction the positions
  are 0, 1, …, q − 1; when symmetric 0, 1, …, q − 1 − ⌊q / 2⌋, then −1,
  …, −⌊q / 2⌋ (q elements again). `suppressed_elements` leaves elements
  out by their numbers (not 0).
- `compute` (features and faces): `adjust` (default), `identical` or
  `optimized`.
  - `adjust` applies the elements one after another and rebuilds a
    feature's tool in place where the feature can: a primitive; an
    extrusion up to an object or through all bodies, its profile moved and
    its end found again; a face the feature itself took away (as a join up
    to a face of the body it joins does) is found in the body as it was
    before the feature; a side through all reaches past the bodies as the
    pattern has made them so far, the copies of the features before it
    included, so a hole through all of a flange the pattern copies goes
    through that copy of the flange, also where the bodies before the
    pattern end short of it. Elements that reach no body are skipped; a
    join's copy that touches a body without merging with it (along an edge,
    or a bearing's ball in its groove) is a body of its own, with the
    warning of [Extrude's operations](#extrudes-operations). A cut or join
    applies them in one boolean when that gives the same bodies (nothing
    split apart, no copy a body of its own).
  - `identical` and `optimized` move the feature's tool to every element
    and combine all at once. `optimized` with fillets or chamfers among
    the features copies the faces the features made instead
    ([Optimized copies of the faces](#optimized-copies-of-the-faces)).
  - With `optimized`, a rectangular, circular or path pattern moves each
    separate piece of a cut's or join's tool on its own (each slot of an
    extrusion of two slots) and leaves out a piece's copy that does not
    fit: one that leaves in the bodies a face of the tool that the
    original piece did not leave in the bodies its feature changed (the
    original slot goes through a plate and leaves no floor; its copy above
    a wall below the plate would leave a floor on the wall), or whose
    faces are bounded by a kind of body face that bounds none of the
    original piece's faces (a kind: the feature that made the face and its
    role, `F2:end`; the original slot is bounded by the plate's top and
    bottom, a copy over the plate's edge also by the plate's side). The
    faces of the pattern's copies and of the features it copies bound no
    copy here. Both are judged in the bodies the original feature changed,
    by the faces' names and the kernel's named edges, for each piece at
    each element (the other slot's copy there stays). A face the original
    left that a copy does not leave (a neighbouring copy overlaps it) does
    not count, nor does a join's copy that touches no body and becomes a
    body of its own. The step is applied again without the copies left
    out; a feature all of whose copies are left out leaves the bodies as
    they are. `identical`, `adjust`, mirrors and Pattern at Points keep
    every copy.
  - The pattern fails if no copy reaches a body (`no copy of <feature>
    reaches a body`).
  - Consecutive features whose copies all join, or all cut, the same one
    body, with the copies of different features more than 0.1 mm apart
    (their boxes), are applied in one boolean when that gives the bodies
    and face names the features give one after another (no body split
    apart or new, each feature's copies in the result, a face split into
    pieces near the copies of one feature only); otherwise one after
    another.
  - With every option the copies go in timeline order, whatever the order
    of `features`: each copy where the timeline made it, at the latest of
    its feature and the patterns that put it there, so that a mirror of a
    cut and the boss it cuts into, picked cut first, cuts the boss's
    image.
- `original_bodies` (features; default false): the copies of a feature
  without participants of its own act only on the bodies that feature
  changed (still there), so a pattern of a hole leaves another body its
  copies reach alone; by default they act on the feature's participants,
  every body without them. The copies of those bodies the same pattern
  made (copies of a patterned feature before it that made the body) count
  as bodies it changed: a body's extrusion and a cut through it patterned
  together cut each copy of the body. So do the copies of a body the
  feature merged into another: a second body and the extrusion that joined
  it to the first, patterned together, join each copy to the first as well.
  The `.f3d` import sets it for
  patterns and mirrors of features.
- Participants the feature itself consumed: the copies act on the bodies
  there are at the pattern. A join that touched several of its
  participants merged them into the first of them it touched (the others
  are removed), and its copies join that body instead of the removed ones
  (a post joined to two rings of one revolve, `participants: ["F2.b0",
  "F2.b1"]`, leaves `F2.b0`, and a circular pattern of the post joins its
  copies to `F2.b0`). When the join made several merged bodies, a removed
  participant went into the one (of the participants before it) whose box
  after the join holds its box before it, the smallest such. A
  participant the feature removed otherwise (a cut that left nothing of
  it) fails the pattern with `participant F4.b0 of Extrude3 was consumed
  by Extrude3 itself`; one that a later feature removed with `body … does
  not exist at this point of the timeline`.
- `combine` (bodies, and patterns of bodies among the features): each copy
  that touches its original is joined to it, one after another (a copy
  that touches the original joined with the copies before), as a
  mirror's `combine`; the body keeps its id, and a copy that touches
  nothing stays a body of its own. A pattern of that body then copies it
  with the copies joined to it. A circular or path pattern's `combine`
  also takes `features`: the bodies its copies of a feature that made a
  new body make (with the fillets and chamfers patterned with it) join, in
  one operation, the one body the patterned features made or changed,
  where they touch it; a copy that touches nothing stays a body of its
  own. A rectangular pattern refuses `combine` with features (`combine
  applies to bodies and patterns of bodies only`); faces refuse it
  (`combine applies to bodies and features only`).
- `combine_any` (with `combine`; bodies and patterns of bodies;
  rectangular, circular, path, scale and table patterns, patterns at
  points and mirrors): a copy
  joins every body of the pattern it touches, not only the body it is a
  copy of: the patterned bodies as the copies before left them (of a
  pattern of patterns of bodies, those of the inner patterns' bodies
  still there) and the copies before it that stayed bodies of their own.
  The copies are made of the bodies as they were before the pattern, the
  bodies in their order, each at every element. The bodies a copy reaches
  are found by their boxes and, where the boxes of several meet, by the
  kernel's contact test. A copy that touches one body is joined with it
  as `combine` joins it (a mirror image's near-copy join too); one that
  touches several joins them in one join, into the first of them, the
  patterned bodies first, and the bodies merged into it are removed. A
  copy that touches none is the body it is without `combine`
  (`<pattern>.b<k>`, k = (element − 1) · (number of bodies) + (body's
  position); of a pattern of patterns, k counting such bodies in order);
  solids of a copy that touch nothing while the rest of it joins are new
  bodies after those. The FreeCAD import sets it on the transformations
  of the whole shape of a Body of several solids. Refused without
  `combine` (`combine_any needs combine`).
- `scale` (optional, a positive factor): the copies grow or shrink
  element by element up to that factor: element e of n is scaled by
  1 + (scale − 1) · e / (n − 1) about the centre of mass of the first
  object (a feature's tool, the first body; not for faces) carried to the
  copy. In a pattern of patterns each copy of an inner pattern's copy is
  scaled about its own centre: the first original's centre carried
  through the inner elements too. Not with fillets, chamfers or sheet
  features among the features.
- `scale_groups` (with `scale`): the copies of the originals, numbered
  j = p + P · e (p the copy's number among the P copies the patterns
  among the features make, the innermost pattern's element turning
  fastest; e the element), fall into this many runs of equal length: run
  g = ⌊j · groups / N⌋ is scaled by 1 + (scale − 1) · g / (groups − 1).
  From 2 to n (up to N with `scale_copies`); the runs must divide the
  copies. Default: each element a run.
- `scale_copies` (with `scale`): N, the copies the runs are counted over
  (default P · n, the pattern's own copies; at least those): a pattern
  inside a pattern of patterns whose runs an outer pattern's scale
  continues, so that runs may split the copies of the patterns among the
  features. Each copy of an inner copy is scaled relative to that copy,
  to the factor of its run over the factor of the inner copy's run, so
  that it ends up at its own run's factor whatever the inner pattern
  scaled it by (with the default N and at most n groups the inner copies
  are the first run, factor 1, and nothing changes).
- `scales` (optional): more scales, `[{"scale": f, "groups": m, "copies":
  N}]` (groups and copies optional, as `scale_groups` and
  `scale_copies`); the factors of all scales multiply.
- `scale_center` (optional, a point reference): the copies are scaled
  about this point carried to each copy instead of the first object's
  centre of mass.
- `scale_about` (optional, features only; rectangular, circular and path
  patterns, mirrors and scale patterns): `"center_of_mass"` (the default,
  not written) or `"contact"`. With `"contact"` copies of features are
  scaled about where the first original's tool meets the face or sketch
  plane it starts on, carried to each copy, as a Size per Step without a
  `scale` scales them: a hole's copy is built again with its start on the
  face, its own depth and extent and only its diameters scaled, whatever
  `compute` is (a mirror's reflected copy is moved scaled), a sketch
  profile's extruded cut still opens the face it starts on and a boss
  still stands on it, and a copy of a cut that opens no face of the body
  is left out with a warning (all as for `size_step`). Features without
  such a point (an extrusion from an object, a revolve, a sweep, patterns
  among the features) keep their centre of mass. Definitions without
  `scale_about` scale about the centre of mass: the `.FCStd` import's
  Scaled transformations, which scale so, write none, and designs saved
  before keep their copies.
- Refused with the scales: `scale groups and scale copies need a scale`,
  `a scale center needs a scale`, `scaling about where the features start
  needs a scale`, `a scale center cannot be used with scaling about where
  the features start`, `scaling about where the features start applies to
  features only`.
- `skipped_copies` (features and bodies, not faces: `skipped copies apply
  to features and bodies only`): copies the pattern does not make, by
  their numbers j = p + P · e (as for `scale_groups`; never 0, the
  original: `copy 0 is the original and cannot be skipped`; each once:
  `copy <j> is listed more than once`). Unlike `suppressed_elements`, a
  pattern of the pattern still places the originals there: the inner
  pattern's copy left out at its own element and copied at the outer
  ones. Of bodies, the body of a skipped copy is not made and the others
  keep their ids.
- `unrounded_edges` (circular patterns of features):
  [Edges circular copies leave alone](#edges-circular-copies-leave-alone).
- `cell_names` (rectangular, circular and path patterns):
  [Copies of a grid named by their cells](#copies-of-a-grid-named-by-their-cells).
- `context`, `follow`, `released` and the `…occurrence` fields: patterns of
  components only ([Patterns of components](#patterns-of-components)).
- Names: copied faces are `<pattern>:inst<element>(<original face>)`,
  e.g. `F5:inst4(F4:side(c1))`; their edges follow. A pattern of a pattern
  names its copies of the inner copies around the inner names
  (`F6:inst1(F5:inst2(F4:side(c1)))`).
- The `preview` of a pattern lists `elements` (every element's transform,
  suppressed ones too) and `element_points`
  ([Preview](core.md#preview), [Where a pattern's elements are](#where-a-patterns-elements-are));
  a path pattern also `path_run`.
- New bodies a pattern of features makes (a copy of a New Body or New
  Component feature, or of a Join that touches no body and stays a body of
  its own) are made from the body the patterned feature made (the first
  of its own new bodies, else the first body it set): they show and weigh
  as that body, their material and appearance following it until they get
  their own, as the copies of a pattern of bodies do
  ([Bodies](#bodies)). The same holds for Table Pattern, Pattern at Points
  and Mirror of features.

#### rectangular_pattern

```json
{"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F4"]},
 "direction1": {"axis": "x", "quantity": 3, "distance": 20},
 "direction2": {"axis": "y", "quantity": 2, "distance": 20},
 "direction3": {"axis": "z", "quantity": 2, "distance": 10},
 "distance_type": "spacing"}
```

A grid of copies along one to three directions, with the fields of
[Patterns](#patterns):

- `direction1`, `direction2` (optional), `direction3` (optional): each
  `{"axis": …, "quantity": q, "distance": d, "symmetric": false}` (the
  slots `direction1.quantity`, `direction2.distance`, …). `axis` is any
  axis reference. The elements are the product of the quantities,
  numbered along direction 1 first: element = k1 + n1 · k2 (+ n1 · n2 · k3
  with a third direction), and `scale`, `scale_groups`, `scale_copies`,
  `scales`, `combine`, `skipped_copies` and `suppressed_elements` count
  them so. A direction left out is not saved.
- `distance` is signed (a spacing, or an extent by `distance_type`): a
  negative one puts the copies against its axis, and a symmetric
  direction then has the copies of the positive distance (an even
  quantity's extra element on the other side). Zero is refused when there
  are copies; a spacing or extent whose direction has no distance is
  refused (`direction 1 has no distance`).
- `layout`: `"grid"` (default, not saved) or `"two_sided"` (below).
- `distance_type` `"to_object"`: each direction's extent is measured
  between two objects (below).
- `inner_elements`, `cell_names`: as in [Patterns](#patterns).
- `combine` with features is refused (`combine applies to bodies and
  patterns of bodies only`).
- Each direction's `distance_step`, `size_step` and `param_steps`, and
  `boundary` and `overrides`: [Pattern increments, boundary and
  overrides](#pattern-increments-boundary-and-overrides).

**Two sides.** With `"layout": "two_sided"` the copies are two runs that
start at the original and share it, `direction1`'s elements and then
`direction2`'s, each with its own `quantity` (the original included) and
`distance` (a spacing, or an extent from the original to the run's last
copy), and no copy at a combination of the two:

```json
{"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F4"]},
 "direction1": {"axis": {"type": "origin", "axis": "y"}, "quantity": 3, "distance": 25},
 "direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": 3, "distance": -30},
 "distance_type": "spacing", "compute": "optimized", "layout": "two_sided"}
```

- The example's elements are at 0, 25 and 50 mm along Y and at 30 and
  60 mm against it. As a `grid`, two runs along one axis in opposite
  directions with different spacings also give copies at the sums of the
  steps (25 − 30 = −5 mm), which overlap the original's neighbours.
- Elements are numbered 0 the original, 1 … q1 − 1 along `direction1`,
  then q1 … q1 + q2 − 2 along `direction2`; `suppressed_elements`,
  `skipped_copies`, the scales and the preview's `elements` and
  `element_points` count them so. With `cell_names`, `direction1`'s
  copies keep their `inst<k>` names (k their step) and `direction2`'s are
  named by their cells, `copy0.<j>`, so they keep their names when
  `direction1`'s quantity changes. Each direction's `quantity` and
  `distance` are parameters of their own.
- Refused by `add_feature` and `edit_feature`: no `direction2` (`a
  two-sided pattern needs a second direction`), a `direction3` (`a
  two-sided pattern has no third direction`), a symmetric direction (`the
  directions of a two-sided pattern cannot be symmetric`).

**To an object.** With `"distance_type": "to_object"`, along each
direction the extent is measured on every recompute from an object of
the original to an object to pattern to, so the copies follow both when
the design changes:

```json
{"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F4"]},
 "direction1": {"axis": "x", "quantity": 5,
                "from": {"body": "F2.b0", "face": "F4:side(c2[c1,c3])"},
                "to": {"body": "F2.b0", "face": "F2:side(c2[c1,c3])"}, "offset": 0},
 "direction2": {"axis": "y", "quantity": 3, "symmetric": true,
                "from": {"sketch": "F3", "point": "p1"}, "to": "F7"},
 "distance_type": "to_object"}
```

- Each direction has `from` and `to` and no `distance`; `offset` (a
  length parameter, `direction1.offset`, …) is optional, 0 when left out.
  `from` and `to` are references: a planar face or a plane (an origin,
  construction or fixed plane) at right angles to the direction (within a
  cosine of 1 − 10⁻⁶), or a point (a vertex, an edge's middle or a
  circular edge's centre, a sketch point, a construction or origin point,
  a fixed point, the origin of a joint origin or a mount frame). A plane stands at its distance along the direction, a
  point at its projection on it. Each direction has its own objects.
  A pattern of components picks them on any occurrence with
  `from_occurrence` and `to_occurrence` ([Patterns of
  components](#patterns-of-components)).
- The distance D runs along the direction's axis from `from` to `to`
  (negative: against it). The last copy's `from` lands `offset` before
  `to` (past it with a negative offset): the step is
  sign(D) · (|D| − offset) / (quantity − 1). With `symmetric` the
  outermost copies on both sides lie at that distance, the step
  sign(D) · (|D| − offset) / ⌊quantity / 2⌋ (with an odd quantity both
  sides reach it; with an even one the side before the original, which
  has one copy more). A quantity of 1 makes no copy.
- The step is the only change: element numbering, `layout` (`two_sided`
  included), `suppressed_elements`, the scales and `cell_names` work as
  for a spacing.
- Refused by `add_feature` and `edit_feature`: a direction without
  `from` (`direction 1 has no face, edge or point to measure from`),
  without `to` (`direction 1 has no object to pattern to`) or with a
  `distance` (`direction 1 patterns to an object and has no distance of
  its own`); a spacing or extent whose direction has `from`, `to`,
  `offset` or their occurrences; an object that is not a face, a plane,
  an edge or a point (an axis, a body, sketch curves).
- The pattern fails, its message in words and the object's place
  painted, when an object is no longer in the design (`direction 1, the
  object to pattern to is no longer in the design`: its body or feature
  deleted or suppressed), when a face or plane is not at right angles to
  the direction or a face is not planar, when `from` already lies level
  with `to` (`the object to measure from already lies level with the
  object to pattern to`), and when the offset is as long as the distance
  or longer (`the offset is as long as the distance to the object to
  pattern to, or longer`).

**One element of an earlier pattern.** `inner_elements` picks the inner
pattern's elements to repeat ([Patterns](#patterns)):

```json
{"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F5"]},
 "direction1": {"axis": "y", "quantity": 2, "distance": 15},
 "distance_type": "spacing", "inner_elements": [1]}
```

#### circular_pattern

```json
{"type": "circular_pattern", "objects": {"type": "features", "features": ["F4"]},
 "axis": "z", "quantity": 6, "angle": 6.283185307179586, "symmetric": false,
 "axis2": {"axis": "x", "quantity": 3, "angle": 3.141592653589793, "symmetric": true}}
```

Copies turned about an axis, with the fields of [Patterns](#patterns):

- `axis`: any axis reference; `quantity`; `angle` (radians, the total
  angle). A full turn spaces the copies by angle / quantity, a partial
  angle by angle / (quantity − 1); `symmetric` puts them on both sides.
- `axis2` (optional): a second axis, `{"axis": …, "quantity": …, "angle":
  …, "symmetric": false}` (any axis `axis` takes; the slots
  `axis2.quantity` and `axis2.angle`). Every copy about `axis` is turned
  again about `axis2`: the elements are every product of the two turns,
  numbered about `axis` first (element = k1 + n1 · k2, the turn about the
  first axis applied first, as an inner pattern of a pattern of
  patterns), and `scale`, `scale_groups`, `scale_copies`, `scales`,
  `combine`, `skipped_copies` and `suppressed_elements` count them as a
  rectangular pattern's two directions. Left out when not given.
- `combine` also takes `features` ([Patterns](#patterns)): the copies of
  a feature that made a new body join the body of the features where
  they touch it. The `.sldprt` import asks for it on a circular pattern
  of the feature that made the part's first body, whose copies the file
  merges into that body.
- `axis_occurrence`, `axis2.occurrence`: an axis on another occurrence,
  for patterns of components ([Patterns of components](#patterns-of-components)).
- A copy that lands on its original or on an earlier copy is left out
  ([Copies that add nothing](#copies-that-add-nothing)).
- `angle_step`, `size_step` and `param_steps` (also in `axis2`), and
  `overrides`: [Pattern increments, boundary and
  overrides](#pattern-increments-boundary-and-overrides).

#### path_pattern

```json
{"type": "path_pattern", "objects": {"type": "features", "features": ["F4"]},
 "path": {"sketch": "F9", "curves": ["c1", "c2"]}, "quantity": 5, "distance": 15,
 "distance_type": "spacing", "start": 0, "flip": false, "along_path": true}
```

Copies placed along a path, with the fields of [Patterns](#patterns):

- `path`: one sketch curve (`{"sketch": "F9", "curve": "c1"}` or
  `{"type": "sketch_curve", "sketch": …, "curve": …}`), a chain of sketch
  lines and arcs (`{"sketch": "F9", "curves": ["c1", "c2"]}`) or a body's
  edges (`{"body": "F2.b0", "edges": ["E{…}", …]}`); Intersection Curves
  and 3D sketch curves are paths too.
  - A chain of sketch curves is joined end to end as a sweep's path
    ([Paths](core.md#paths): from the free end of the first listed curve);
    distances are arc lengths along the whole chain. Before the start and
    past the end the first and the last curve go on (straight, or around
    their circle); a closed chain (its last curve ends where the first
    starts, from the first listed curve's start) goes round again
    instead. Ellipses and splines in a chain are refused.
  - A body's edges, in any order, are joined end to end as a sweep's path
    of edges is (open, or closed when the last ends where the first
    starts) and measured along their exact curves, as an Intersection
    Curve is. `tangent_chain` (default true; saved only when false) also
    takes the edges joined to each listed one through smooth joints (the
    `tangent_chains` query's chains, what a fillet with a tangent chain
    rounds together): one bottom edge of a box with rounded vertical
    edges brings its whole bottom outline; the chain stops at sharp
    corners, past which further edges are listed one by one. The edges
    keep their topological names, so the pattern follows the body's
    edits; an edge that is gone is an error placed at the edge (`an edge
    no longer exists after …`).
- `quantity`, `distance` (an arc length), `distance_type` `spacing` or
  `extent`; `to_object` is refused (`a pattern on a path is spaced or
  spread over an extent, not patterned to an object`).
- `start` (0…1): where the original sits on the path, as a fraction of
  its length. `start_point` (optional, `[x, y, z]` mm) gives that place
  as a point instead: the path's point nearest to it (the `.f3d` import
  passes the patterned objects' centre, which the file keeps). A path of
  edges starts at the start of its first listed edge and runs that edge's
  way.
- `flip`: the copies go against the path (as a negative distance does).
- `along_path`: each copy also turns as the path's tangent turns between
  the original's place and its own. Along a chain of sketch curves it
  turns about the sketch's normal through the original's place (at a
  vertex between two curves the first curve's tangent counts). Along an
  Intersection Curve, a 3D sketch's curves or a body's edges a copy turns
  by the shortest rotation between the path's tangents at Start Point and
  at its place; where the two are opposite (within a micro-radian: copies
  coming back along the other straight run of a rounded outline) the
  rotation is the half turn about the axis the path turns about between
  them (the normal of an outline lying in a plane).
- Each copy is the original moved, and with `along_path` turned, as the
  path's point at Start Point moves along the path to the element's
  place. A run that ends before the path's first bend therefore moves its
  copies in a straight row, as far beside the path as the original is.
- `symmetric`, `combine` (also with `features`), `inner_elements`,
  `cell_names`: as in [Patterns](#patterns). With `cell_names` a copy
  before the original is named by its step, `<pattern>:copyn<steps>.0(…)`,
  while the copies after it keep `inst<step>`
  ([Copies of a grid named by their cells](#copies-of-a-grid-named-by-their-cells)).
- `path_occurrence`: a path on another occurrence, for patterns of
  components.
- `distance_step`, `size_step` and `param_steps` along the path:
  [Pattern increments, boundary and
  overrides](#pattern-increments-boundary-and-overrides).

```json
{"type": "path_pattern", "objects": {"type": "features", "features": ["F5"]},
 "path": {"type": "sketch_curve", "sketch": "F1", "curve": "c1"},
 "quantity": 2, "distance": 15, "distance_type": "spacing", "inner_elements": [1]}
```

**Its run in the preview.** The `preview` of a path pattern reports
`path_run`, where its copies run along the path, also when its copies
failed; it is kept with the result in the result store:

```json
{"path_run": {"start": [10, 0, 20], "direction": [-1, 0, 0], "start_length": 10,
  "length": 142.832, "closed": true, "points": [[10, 0, 20], [6, 0, 20], "…"],
  "end": [36.832, 0, 20], "bend": {"distance": 10.017, "point": [-0.017, 0, 20]}}}
```

- `start`: the path's point at Start Point (`start_point`'s nearest
  point, else `start` times the path's length); `start_length` the same
  as a length along the path from its start (mm).
- `direction`: the unit tangent there the way the copies go (against the
  path with `flip` or a negative distance).
- `points`: the path's point of each element, by number as `elements`
  (element 0 at `start`): element i's transform takes `start` there.
  `end`: the point of the element farthest the run's way (`start` with
  one element); `back`: a symmetric run's other end, left out when no
  element goes back.
- `length` and `closed`: the path's length (mm) and whether it closes on
  itself (the run then goes round it again).
- `bend`: `{"distance": mm, "point": [x, y, z]}`, where the path, going
  the run's way from `start`, has first turned by more than a tenth of a
  degree (within one round of a closed path, up to the end of an open
  one); left out when it goes on straight.

#### table_pattern

```json
{"type": "table_pattern", "objects": {"type": "features", "features": ["F4"]}, "table": "Pockets", "placement": {"x": "X", "y": "Y"}, "variables": {"W": "Pocket_W"}}
```

A copy per row of a design table, at the row's place and built with the
row's parameter values:

- `objects`: features (each copy built again with its row's values) or
  bodies (copied as they are, no `variables`), as a pattern's.
- `table`: the name of a table of the design.
- `placement`: the columns of each row's place and turn, and the frame
  and anchor they are measured in.
- `variables`: columns to parameters, `{"W": "Pocket_W"}`, each under
  the slot `variables.<column>`.
- `suppressed_elements`: rows left out, by their numbers (from 1).
- A feature whose suppression condition holds with a row's values is left
  out of that row's copy. The pattern is made again when a cell of a table
  that such a condition reads changes, in the undo step of the table's edit.
- `combine` and `combine_any` (bodies, and patterns of bodies among the
  features): as a rectangular pattern's
  ([Patterns](#patterns)): each row's copy that touches its original is
  joined to it, the body keeps its id, a copy that touches nothing stays
  a body of its own (`<pattern>.b<k>`). Features refuse `combine`
  (`combine applies to bodies and patterns of bodies only`);
  `combine_any` needs `combine`.

The `threads` query lists a tapped hole's thread on a row's copy with the
row's length, offset and custom size, and a cosmetic Thread feature on each
copy of it or of its body, but for a row that leaves the thread out. A hole
callout on a row's copy of a hole writes the row's sizes, and counts
the copies of the same sizes ([Hole callouts and the reference
look](drawing-annotations.md#hole-callouts-and-the-reference-look)).

Row k's copy is `inst<k>`, its mount frame `row<k>` (a joint origin on
`{"mount": "F9:mount(row2)"}` follows row 2). Fields, rows that
fail and limits: [docs/table-patterns.md](../../../../docs/table-patterns.md).
Its preview lists `element_points` as the other patterns' do. A copy
that lands on its original is kept.

The pattern is made again when a cell changes in its table, or in another
table that a parameter following the row's values looks its value up in
(`Head = XLOOKUP(Size; Screws.Size; Screws.dk)` with a column that sets
`Size`), in the undo step of the table's edit. So it is when the
expression or the limits of a parameter that follows the row's values
change, also where its value in the design stays.

#### scale_pattern

```json
{"type": "scale_pattern", "objects": {"type": "features", "features": ["F4"]},
 "quantity": 3, "scale": 1.5, "compute": "identical"}
{"type": "scale_pattern", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
 "quantity": 2, "scale": 0.5, "combine": false}
```

Copies scaled where they are: element e of `quantity` is the objects
scaled by 1 + (scale − 1) · e / (quantity − 1) about the centre of mass
of the first object (a feature's tool, the first body); element 0 is the
original. Otherwise a [pattern](#patterns) whose elements do not move:

- `objects`: bodies or features; not faces, fillets, chamfers or sheet
  features.
- `quantity`, `scale` (a factor; it must be positive).
- `compute`, `original_bodies`, `combine` and `combine_any` (bodies) and
  `suppressed_elements` as for patterns; copies of bodies are new bodies
  `<pattern>.b<k>`, faces `<pattern>:inst<e>(<face>)`.
- `scale_center`, `scale_about`, `scales` (one run per element by default) and
  `skipped_copies` as for patterns.

A pattern or mirror of a scale pattern places its scaled copies, so a
scale pattern and then a rectangular pattern of it give every scaled copy
at every place. The `scale` of the other patterns and of a mirror scales
the copies they make instead of adding scaled ones: each copy (of an
inner pattern's copies too) about its own centre by its element's (or its
run's) factor; `scales` multiply. A scale pattern keeps every copy.

#### pattern_at_points

```json
{"type":"pattern_at_points",
 "objects":{"type":"features","features":["F3","F4"]},
 "targets":[{"point":{"sketch":"F5","point":"p1"}},
            {"point":"F6","occurrence":"O1/O2"}],
 "context":"", "compute":"adjust"}
```

Repeats a group at points: each target adds one translated copy of the
whole group, keeping the sources' relative positions and orientation;
the originals remain.

- `objects`: bodies (`{"type": "bodies", "bodies": [...]}`), features
  (`{"type": "features", "features": [...]}`) or shared component
  occurrences (`{"type": "components", "occurrences": ["O1/O2", …]}`).
  Body and feature sources belong to the feature's component; component
  sources may be elsewhere in the assembly, provided the new occurrence
  makes no component cycle. Features replay their tools and operations,
  fillets and chamfers among them included, rather than copying the
  result.
- `targets`: one to 10000 `{"point": <GeomRef>, "occurrence": "O1"}`.
  `point` is a geometry reference: a sketch point, construction point,
  vertex, origin, fixed point, or an edge's centre or middle; keep
  references so the copies follow. `occurrence` names the point's frame
  by an absolute path from the root (an explicit empty path is the root;
  omitted: the feature's component).
- `anchor` (optional, `{"point": <GeomRef>, "occurrence": "O1"}`): the
  point of the sources put on each target. Without it the anchor is
  automatic (remove `anchor` to restore Automatic), by these policies:
  - components: the centre of the axis-aligned box of the selected
    occurrences' origins; one component its local origin at its current
    placement;
  - feature groups with holes: the centre of the box of the holes'
    placement or start points; other features in the group (fillets and
    chamfers too) do not move it, and a hole's depth never stands in for
    a tool's middle;
  - feature groups of threads only: the centre of the box of the middles
    of the faces they thread; the copies go on the faces at those faces'
    places moved to each target, as a pattern of a thread alone does;
  - other bodies and features: the centre of the union of the source
    bodies' and tools' boxes; a group of finishing features only uses the
    bodies those features changed.
- `context`: the absolute path of the displayed occurrence of the
  feature's component; omitted: its first occurrence. An invalid explicit
  path never falls back to the origin.
- `compute`: as for patterns.
- `combine` and `combine_any` (bodies, and patterns of bodies among the
  features): as a rectangular pattern's
  ([Patterns](#patterns)): each copy that touches its original is joined
  to it, one after another, so copies at points that each touch the next
  are one body. Features refuse `combine` (`combine applies to bodies
  and patterns of bodies only`), components too (`copies of components
  cannot be joined`); `combine_any` needs `combine`.
- `released`: copies of components released from it
  ([Patterns of components](#patterns-of-components)).

Edits of the points or the sources move the copies; a missing or
unavailable reference fails the feature without stale copies. Refused:
a target listed twice (`target point <n> is listed more than once`), a
target that is not finite (`a target point is not finite`), and two
references that resolve to the same position or a target at the source
anchor (`target <n> coincides with the source anchor or another target`;
closer than 1e-7 mm). Other overlap follows the patterns' rules: separate
bodies or component copies stay separate, feature tools use their own
booleans. A target where a feature's copy reaches no body fails the
feature with its number (`target <n>: no copy of <feature> reaches a
body`); a rounding whose copy at a target finds none of its edges fails
so too (`target <n>: no copy of the edges of <fillet> is on a body`),
unless the rounding rounds edges of faces the pattern copies with it,
where that target is left out with the warning `<fillet> is not repeated
where the copies lack its edges (element <n>)`. Pattern at Points keeps
every copy ([Copies that add nothing](#copies-that-add-nothing)).

Component copies: reordering targets keeps each copy's uid; removing a
target removes its occurrence. Suppression, rollback and failure make
the copies unavailable, also to later moves and joints. Undo and design
files keep their ownership and shared definitions.

The preview adds `anchor`, `{"point": [x, y, z], "world": [x, y, z],
"mode", "policy"}` (the point in the feature's coordinates, `world` in
the context occurrence's; `mode` `automatic` or `selected`; `policy`
`component_origins`, `hole_placements`, `thread_faces`, `source_bounds`
or `selected_point`), and the patterns' `elements` (identity first).
`instances` (`[{body, occurrence, transform, visible}]`) lists the added
occurrence and body pairs with their 4×4 world transforms by rows;
`removed_instances` (`[{body, occurrence}]`) the pairs an edit's preview
removes; unchanged shared body ids stay in `bodies`.

#### Copies that add nothing

A rectangular, circular or path pattern leaves out a copy that is the
same solid at the same place as its original, or as a copy made before
it at the same place of the pattern's originals (a body of revolution
turned about its own axis; two products of a two-axis pattern on one
place), instead of joining it, so that no boolean meets the faces both
have. This applies to the copies of the features with a tool at each
place (not fillets, chamfers, sheet features or scoped cuts), with every
`compute` option, and to the copies of bodies with `combine` (and
`combine_any`, and patterns of bodies among the features with them).

- Only a copy that turns or mirrors its object can land there: its
  centre of mass must land within 1e-5 mm of the other's, their tight
  boxes agree, and the points the kernel spreads over the faces of each
  lie within 1e-5 mm of the faces of the other, whatever their surfaces'
  parametrizations.
- A left-out copy has no faces (`<pattern>:inst<e>(…)` names nothing);
  copies that overlap only partly are joined. A ball that lands on
  itself while the rods on it do not (a lattice's middle turned about an
  axis through the ball) stays one spherical face, trimmed by the rods
  of every copy, with one edge at each rod.
- Mirrors, scale patterns, Table Pattern and Pattern at Points keep every
  copy. A pattern or mirror of faces whose every copy is the faces' own
  solid at their own place (a mirror across the plane a pocket is
  symmetric about) changes no body and is built with the warning `every
  copy of the faces lands where the faces are, so the body does not
  change`; a copy elsewhere that reaches no body fails it (`no copy of the
  faces reaches the body`).

#### Fillets and chamfers among the features

A `fillet` or `chamfer` may be among the `features` of a pattern or
mirror, usually with the features whose edges it rounds:

```json
{"type": "rectangular_pattern",
 "objects": {"type": "features", "features": ["F4", "F5", "F6"]},
 "direction1": {"axis": "x", "quantity": 3, "distance": 20}, "distance_type": "spacing"}
```

- It leaves no tool body, so it is not copied but applied again at each
  element, on the copies of its edges, with its own sizes (parameters)
  and options. The features go in timeline order: a fillet after the
  copies of the features before it, whatever the order of `features`.
- The copies' edges are found by their names: in an edge name, a face
  that a copied feature made becomes that face's copy at the element
  (`<pattern>:inst<element>(…)`, inner instances of a pattern of patterns
  inside), a face of another feature stays. A chamfer between a copied
  boss `F4` and the plate `F2` it stands on, `E{F2:end(r{…})|F4:side(c1)}`,
  is repeated on `E{F2:end(r{…})|F7:inst1(F4:side(c1))}`.
- An edge whose copy no body has by that name (none of its faces copied,
  as for a fillet patterned alone over holes an earlier pattern made, or
  its other face is another face at the copy's place) is found by its
  place: the edge whose middle (within 1e-4 mm), direction and length are
  those of the original edge, on the body before the fillet, moved by the
  element's transform. Faces (`faces` sets) are found by name only.
- A piece of a rim: where a face's seam or another edge cuts the rim
  between two faces in pieces, its edges are numbered `#0`, `#1`, … (a
  hole's bore through the wall of a revolved tube across the wall's seam:
  `E{F2:side(c1[c18,c7])|F9:side(c1)}#1`). Where the copy's name with its
  number finds no edge (a copy turned away from the seam has its rim
  whole, one edge without a number), the copy's edges between the same
  two faces are taken that run along the original piece moved by the
  element's transform: those the moved piece's middle lies on (a rim in
  fewer pieces) and those whose middles lie on the original piece (a rim
  in more pieces; for rigid motions and mirrors). "On" is within 0.01 mm,
  the two running the same way there (within about 0.8°). The original's
  whole rim and its copies are then rounded alike (a chain of smooth
  edges goes on as on the original). Only the edges between the copies of
  the original's two faces are asked, so the match stays on that rim.
  These pieces are found by the faces' names, so a mirror with
  `edges_by_name` takes them too. Every pattern of features repeats its
  roundings this way (Rectangular, Circular and Path Pattern, Mirror,
  Pattern at Points, Table Pattern). A translation moves a copy along a
  cylinder's straight seam, never off it, so a seam-cut rim's translated
  copies keep their pieces by name; whole copies come from turns.
- A chamfered edge that is a piece of a longer edge of the body the
  chamfer is worked out on (its ends and its points at a quarter, half
  and three quarters on that edge, within ten times the body's vertex
  tolerance) is taken as that edge, where the pieces found on it make up
  its whole length, belong to one set and meet only at vertices of a
  closed face's seam: a hole's rim chamfer on a copy that lands across a
  rib with the hole's seam on one of the rim's arcs builds. The face the
  chamfer makes there is named after the first piece.
- An edge found none of these ways (a copy that reaches no body, a copy
  with no rim there) is left out with the warning `<fillet> is not
  repeated where the copies lack its edges (elements …)` (`(element n)`
  for one; a vertex chamfer: `… lack the corners it cuts off …`). When the
  fillet rounds edges of faces the pattern copies (a hole and the chamfer
  on its rim patterned together), that warning holds also where every
  element lacks them: a copy the body's other faces cut differently has
  its rim in pieces, not the original's edge. A fillet patterned without
  the features whose edges it rounds, whose copies are found nowhere,
  fails the pattern with `no copy of the edges of <fillet> is on a body`
  (a vertex chamfer: `no copy of the corners <chamfer> cuts off is on a
  body`).
- The copies' new faces are the pattern's: `<pattern>:fillet(<the copy's
  edge>)`, `<pattern>:chamfer(…)`, `<pattern>:corner(…)` (e.g.
  `F7:chamfer(E{F7:inst1(F4:end(r{c1}))|F7:inst1(F4:side(c1))})`). A
  fillet among the objects that rounds a copied chamfer's edges is
  repeated on the copy of that chamfer's face the same way.
- A two-distance or distance-angle chamfer or an asymmetric fillet
  without a reference face measures its first distance on the first face
  of each edge's name; where the copy's name puts the other face first,
  the copy takes it with `flip` swapped, so the distances stay on the
  faces the original measured them on (also with a mirror). Sets by
  `faces`, and edges found by their place, keep the sorted order of the
  copies' names.
- The copies go on the body that has their edges (the fillet's own body
  first), all elements in one operation; when that fails, one element
  after another. When that fails too, the pattern starts again with the
  features of one element after another (each element's copies of all
  the objects, then the next element's): where copies overlap (pockets
  around a hub), the rounding of one copy otherwise ends at the edges of
  the next. A fillet whose copies fail even so fails the pattern
  (`Fillet1 at element 2: …`), as do one whose copies find no edge at all
  and one that failed itself. `scale` with fillets or chamfers is
  unsupported.
- A `thread` among the features is repeated alike on the copies of the
  faces it threads. Its faces' copies are found by name; where none was
  copied (a pattern of the thread alone) or no body has a copy by its name
  (a mirror of a hole, its pattern, its thread and the thread's own
  pattern), on the cylindrical faces at their places: the same radius, the
  moved axis and ends (within 1e-4 mm). A modelled copy is turned as the
  original moved there (its helix where the moved helix lies, not the
  original's `angle` about the copy's own axis), and a mirror's modelled
  image is left-handed. A
  cosmetic copy keeps the designation, also in a mirror. The `threads`
  query lists a cosmetic thread on the faces found by their places too
  ([A thread patterned
  alone](holes-machine-elements.md#a-thread-patterned-alone)).
- A `draft` among the features is repeated alike on the copies of the
  faces it drafts, found by name, with the copies of its `fixed_edges` (by
  name, else by place as a fillet's edges). Each copy turns about the
  draft's fixed plane moved as the original moved there and pulls along
  the moved pull direction (a face's from the face into the material,
  measured where the face is, on the body before the draft for a face of
  its own body), with the draft's angles and `flip`: a mirror's image of a
  boss drafted from its base narrows away from the base as the original
  does. The copies of one element are drafted in one operation, element
  after element; a draft whose faces no copy has fails the pattern (`no
  copy of the faces Draft1 drafts is on a body`). A draft adds no faces:
  the drafted copies keep their names.

#### Optimized copies of the faces

With `"compute": "optimized"` a pattern or mirror of features that has
fillets or chamfers among them does not work them out on each copy: it
copies the faces the features made, as the `.f3d` option of the same
name does. Without a fillet or chamfer the features' tools are the faces
they made, and `optimized` is `identical` but for the copies of pieces of
the tools that do not fit, which a pattern leaves out
([Patterns](#patterns), `compute`).

- What the features did to a body is what lies between the body before
  the first of them and the body after the last: the material they added
  (a boss with the roundings at its foot and on its top) and the material
  they removed (a pocket with its chamfer), each a closed solid bounded by
  the faces the features made. The solids are moved to every element, as
  a feature's tool is, the removed ones cut from the body and the added
  ones joined to it, each in one operation: no fillet or chamfer is
  evaluated at an element, so one that the kernel fails on at some copy
  (the roundings of a thousand pins on a large body) does not fail the
  pattern.
- The features are taken in runs of consecutive features of the timeline
  (no other body-changing feature between them), one pair of bodies per
  body a run changes. Features that make or remove bodies, or that do not
  stand at the same places (a pattern of patterns that copies only some of
  them), are repeated as the other options do.
- A copy of added material stands on the faces under its seam (the
  planar faces of the solid that lay on the body, such as the disc a
  boss's foot rounding ends on): the material over the part of a seam
  face that no planar face of the body lies under (coplanar, facing it)
  is cut off along the seam's normal, and a copy with nothing under its
  seam is left out. A seam on a curved face is not clipped.
- A face the features made can lie partly in the material they added and
  partly in the material they removed (a rounding at a wall's foot that
  runs over a face of the body before them): each solid holds a piece of
  it, named as the face. Once the copies are cut and joined, the pieces of
  one face at each copy are joined into one face again, named as the
  face, so each copy has the faces the features made.
- The copies' faces are named `<pattern>:inst<element>(<original face>)`
  (the chamfers' and fillets' faces too, not `<pattern>:fillet(…)`); the
  removed material keeps the names of the faces the features made (a
  pocket's walls and floor, its chamfer), as the copies of added material
  do. A failure of the kernel is the pattern's: the roundings are not
  tried copy by copy. `original_bodies` and the features' own
  participants do not apply: the copies act on the bodies the features
  changed.

#### Identical copies built once

A rectangular, circular or path pattern of features with fillets or
chamfers among them (`adjust` or `identical`; a chamfered pocket or boss:
a sketch, an extrude, a chamfer) is built once and copied where every
copy has the same geometry relative to its element, instead of repeating
the features at each element.

- What the features did is taken as with `optimized`: the material they
  removed and added between the body before the first of them and after
  the last, or the body they made (New Body). Each copy is that material
  moved to its element and named as the copy-by-copy build names it: a
  copied feature's faces `<pattern>:inst<element>(…)` (or by the copy's
  cell), a rounding's faces `<pattern>:chamfer(<the copy's edge>)`. Faces
  the features left in pieces (`#k`; a rounding at an emboss's foot on a
  revolved face) are numbered as that build numbers them: a piece number
  the feature's tool already has stays inside the copy's name,
  `<pattern>:inst<element>(<face>#k)`; the pieces the features'
  operations made are numbered after it, `<pattern>:inst<element>(<face>)#k`
  and `<pattern>:fillet(<the copy's edge>)#k`, in the order the kernel
  numbers the copy's pieces where the copy lies (the body as the feature
  that made them left it, moved to the element), which may differ from
  the original's.
- A rounding that meets the body's face tangentially (a rounding at an
  emboss's foot) keeps the pattern on the copy-by-copy build: the boolean
  that cuts the changed material out of the body finds the tangent
  contact only to the kernel's tolerance, so the copy's rounding is
  trimmed slightly differently from the original (a few hundredths of a
  square millimetre on a rounding of about 300), and the result check
  refuses the combined result.
- The removed copies are cut from the body and the added ones joined to
  it, each in one boolean whose tool holds every copy (a compound of
  copies whose boxes stay more than 0.1 mm apart, else their union); a
  boolean that fails is tried again with each half of the copies. A New
  Body's copies are new bodies with the ids the copy-by-copy build gives
  them.
- The result is kept only where it is that build's body: with `adjust`,
  every feature's tool rebuilt at every element is the original's moved
  there (the same faces and areas, the same box; a tool `adjust` moves
  rather than rebuilds, such as an extrusion by distances, is not
  compared); every copy's faces the features made are in the result with
  their copy's names and the original's areas; the body has as many more
  faces, and as much more volume and area, as the elements times what the
  features changed; no body is split, made or reached besides the one
  the features changed, and every copy lies near it. Otherwise (copies
  cut differently by their surroundings, patterns among the features, a
  scale, skipped copies, a feature between them that changes other
  bodies, a scoped cut, a thread, a kernel that does not measure volumes)
  the features are repeated at each element as described above, never
  with a warning.

#### Copies of a grid named by their cells

A rectangular pattern with `direction2` or `direction3`, a circular one
with `axis2`, or one with `symmetric` names a copy by its cell where it
has `cell_names`: the copy's steps along the directions (the axes),
negative before the original: `<pattern>:copy<i>.<j>(<original face>)`,
`copy<i>.<j>.<k>` when the third is not 0, a negative step `n<steps>`
(`copyn1.0`). Copy (2, 1)'s faces keep their names when the counts
change, so a pocket cut into it, or a fillet on its edge, stays there
when a 3 × 2 grid becomes 4 × 3. The copies of the first row on the
original's side (j = k = 0, i ≥ 0) keep `inst<i>`: their element number
is their step.

- `cell_names` (bool, default false): asked for by the pattern's
  definition; an `edit_feature` that leaves it out keeps it. Without it
  copies are named by element number. Bodies' ids (`<pattern>.b<k>`),
  `suppressed_elements` and `skipped_copies` stay by element number.
- The application's Rectangular Pattern, Circular Pattern and Pattern on
  Path ask for `cell_names` in every pattern of features or faces they
  add, so a pocket on one copy survives a change of the counts in the
  panel; a pattern of bodies does not ask (its copies are bodies numbered
  by element). Editing a pattern in its panel keeps what it had: one saved
  without `cell_names` (an import, an older design) keeps its element
  numbers' names.
- A `path_pattern` with `cell_names` names a copy before the original by
  its step along the path, `<pattern>:copyn<steps>.0(…)` (a `symmetric`
  pattern's: three copies are steps 0, 1, −1, four 0, 1, −1, −2, five 0,
  1, 2, −1, −2, so element 2 is another copy for each), while the copies
  after it keep `inst<step>`: along one path the step is the only index,
  and a copy's element number is its step wherever it lies after the
  original.
- A two-sided rectangular pattern: `direction1`'s copies keep `inst<k>`,
  `direction2`'s are `copy0.<j>` ([rectangular_pattern](#rectangular_pattern)).
- Patterns of components ignore `cell_names`.

#### Where a pattern's elements are

The `preview` of a Rectangular, Circular, Path or Table Pattern lists
`element_points` beside `elements`: a point `[x, y, z]` (mm, the
pattern's component's coordinates) for each element, by the same numbers
(element 0 the original's), suppressed elements too. The panel puts each
element's dot, which suppresses and restores its copy, there, and starts
its Direction arrows and Total Angle rings at element 0's point
([app/COMMANDS.md](../../../../app/COMMANDS.md)).

- A copy that was made: the middle of the box of the copies the pattern
  made at the element with Adjust, as they were built there: a tool
  rebuilt at its place (an extrusion up to an object or through all
  bodies, a Table Pattern row's copy with the row's values) ends where the
  copy ends, not where the original moved there would. A copy that
  reaches no body and is left out still has its point.
- Otherwise (a suppressed element, copies moved as the original is with
  Identical or Optimized, copies of bodies or faces): the middle of the
  originals' box moved by the element's transform. The originals' box is
  that of the bodies, of the pattern's features' tools at their places,
  of the faces, or for a feature without a tool (a fillet or chamfer
  alone) of the faces that carry its names only: a face it shares with the
  body it joined (a joined extrusion's side lying on the body's side, its
  end on the body's top) is not its place.
- `null` for an element the model has no place of (a pattern of
  components), and for one where the pattern makes no copy although it
  is not suppressed: outside its `boundary`, or left out by a stepped
  value; the panel shows no dot there.
- The points are kept with the result in the result store, so a warm
  open shows the dots where a build does.

#### Patterns of faces

A pattern or mirror of faces (`objects` of type `faces`) makes a solid of
the faces and closes each opening, where the faces meet the rest of the
body, with a cap; with the faces it bounds a boss (joined) or a pocket
(cut), and its copies are joined or cut so. The same holds for
Rectangular Pattern, Circular Pattern, Pattern on Path and Mirror of
faces.

- An opening in a plane is capped with that plane.
- An opening on one surface of the body (the walls and floor of a slot
  cut into a round bar, whose opening runs along the bar's cylinder) is
  capped with the body's own surface beside it: the part of the face it
  was cut into that the opening bounds, on that face's surface and with
  that face's own curves of the opening's edges, so the tool is the
  slot's empty space exactly and its copies about the bar's axis cut the
  same slot again.
- An opening over two faces of the body is capped on both: the parts of
  the two surfaces that the opening bounds, as the body held them before
  the faces were cut into it, meeting along the curve between the two
  faces. That curve is the body's own: the edge between the two faces
  where some of it is left beyond the opening (a cut along part of the
  edge), or else an isoparametric line of the one surface through the two
  points where the opening passes from one face to the other that lies on
  the other surface (within 0.001 mm; a swept face whose first section is
  its edge with a flat face). This closes openings whose two faces are
  tangent where the opening passes between them.
- Any other opening (over more than two faces, over two faces more than
  once, over two faces with no such curve, or on a face's seam) is closed
  by removing the faces from the body, its neighbouring faces extended
  over the gap. When the neighbours cannot close the gap (faces of the
  body's outside; neighbours that meet only tangentially where the faces
  end: the removal needs neighbours whose extensions cross), the pattern
  fails with `the selected faces cannot be closed into a solid: the
  body's faces around them do not meet over them. Pattern Type Faces
  copies the faces of a pocket or a boss; to copy another part of a
  body's shape, use Pattern Type Features, or Pattern Type Bodies with
  Operation Join where the command has it`. Faces whose removal changes
  no volume fail with `the faces bound no pocket and no boss of the
  body.` and the same advice. The body is not changed.
- A copy that lands where the faces are:
  [Copies that add nothing](#copies-that-add-nothing).

#### Patterns of surface features

A rectangular, circular or path pattern, a Pattern at Points or a mirror
of `features` that repeats a feature whose tool is a sheet (a surface
loft, `"surface": true` with `new_body`) makes each copy a surface body
of its own, with `compute` `adjust` and `identical` alike.

- `new_body` (and `new_component`) copies whose tool holds no solid but
  is a sheet make one body of the whole sheet, as the feature made its
  own.
- Identical copies of a sheet are not united (a union would join copies
  that cross into one body): each copy is applied on its own.
- A surface loft's copies are its stored sheet moved to each element (the
  loft rebuilds no tool at a place, so Adjust and Identical give the same
  copies); the preview lists the loft's body and one new body per copy
  (`F4.b0` …).
- Copies of a new body that make no body fail the pattern: `the copies of
  a feature that makes a new body hold no material to make bodies of`.

### Pattern increments, boundary and overrides

`rectangular_pattern`, `circular_pattern` and `path_pattern` take
increments per direction, `rectangular_pattern` and `circular_pattern`
copies placed by hand, and `rectangular_pattern` a boundary. Every key is
optional and left out when saved as its default, so a pattern without
them reads and saves as one made before.

```json
{"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F4"]},
 "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 22, "distance": "15 mm",
                "distance_step": "-2.5 mm", "size_step": "90",
                "param_steps": [{"parameter": "d33", "step": "-3"}]},
 "direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": 15, "distance": "15 mm",
                "param_steps": [{"parameter": "Height", "step": "5 mm"}]},
 "distance_type": "spacing",
 "boundary": {"type": "face", "face": {"body": "F2.b0", "face": "F2:start(…)"}},
 "overrides": [{"cell": [2, 1], "offsets": ["5 mm"], "angle": "90 deg"}]}
```

- **`distance_step`** (a direction's; `path_pattern`'s own; a circular
  pattern's and its `axis2`'s `angle_step`, an angle): the gap from copy
  k to copy k + 1 is the spacing plus k times the step, so copy k lies
  at k · spacing + step · k (k − 1) / 2 (spacing 50 mm, step −2.5 mm:
  gaps 50, 47.5, 45 mm). Either sign, any value or expression; bare
  numbers are read in the design's length (or angle) unit as every
  length slot's. The step follows the spacing's sign (a flipped
  direction's copies close up the same way); a symmetric direction's
  copies before the original step the same way back, by their distance in
  elements from it. It needs `distance_type` `spacing` (`direction 1 has
  a distance step, which needs Distance Type Spacing`; a path pattern's:
  `a distance step needs Distance Type Spacing`).
- **`size_step`** (percent, a plain number; slots `direction1.size_step`,
  `size_step`, `axis2.size_step`): copy k along the direction is
  (p / 100)^k of the original's size (90: 100, 90, 81, 72.9 %; 120: 100,
  120, 144, 172.8 %), scaled about its centre as `scale` scales (the
  first object's centre of mass carried to the copy). In a grid the
  factors of the directions multiply, and with `scale` and `scales` they
  multiply too; those keep their linear formula. 100 (or left out)
  changes nothing. 0 or less, where the direction has copies, makes no
  valid copy: the pattern makes none (its elements are the original
  alone) and warns `the size per step must be more than 0 %, so the
  pattern makes no copies`. Fillets and chamfers, faces and components
  are not scaled, as with `scale`. A `thread` feature patterned with the
  feature it is on is cut again at the size each copy takes ([Thread
  features on copies of another
  size](holes-machine-elements.md#thread-features-on-copies-of-another-size)).
  Copies of features with no `scale` or `scales` are
  scaled about where the first original's tool meets the face or sketch
  plane it starts on, carried to the copy, not about its centre of mass:
  a hole's start on its face (the middle of its starts), a sketch
  profile's extrusion's centre of mass put on its start plane (the
  sketch plane, or that moved by a start offset). A smaller copy of a cut
  so still opens its face, and a smaller boss still stands on it. A
  hole's copy is built again where the copy puts it: its start on the
  face, its own depth and extent (a hole through the plate stays
  through), its diameter (and a counterbore's, countersink's or
  counterdrill's) times the copy's factor, whatever `compute` is. So is
  a hole whose size a thread, a press fit or a nut pocket sets, or with a
  `cut_scope`: a tapped hole's thread takes the size of its series (UNC
  stays UNC, a coarse metric pitch the coarse pitch, a fine one the
  nearest fine pitch, of [ISO 261's clause
  5.4](holes-machine-elements.md#finer-metric-pitches-of-iso-261)
  only for a thread of it) at or below its major diameter times the factor,
  its bore that size's minor diameter (a custom thread's major diameter
  times the factor at its pitch); a press fit keeps its `interference`
  at the scaled nominal diameter; a nut pocket's `across_flats` is
  scaled, its `depth`, `offset` and `slot` its own; a hole with a
  `cut_scope` is sized by the bodies of its component the copies cut. A
  scaled copy that cannot be built at its size (a thread with no size of
  its series that small) is left out with `copy <n> is left out: …`
  (`its thread has no standard size as small as the scaled copy in the
  same series`); the rest builds. The `threads` query lists a scaled
  copy's cosmetic thread at the size it is built with, a thread along
  part of the wall as long as the hole's; where the finished hole was scaled
  whole (its body patterned, a `scale` about the centre of mass) its
  length and offset are scaled too. A stepped parameter that sets the
  thread's length, offset or custom size gives the copy's thread its value
  there. A tapering thread lies along the copy's own cone ([Taper threads on
  copies of another
  size](holes-machine-elements.md#taper-threads-on-copies-of-another-size)). A
  hole callout of a copy, a drawing's or the model's, writes the copy's
  own sizes ([Hole callouts and the reference
  look](drawing-annotations.md#hole-callouts-and-the-reference-look)). Other features (an extrusion from an
  object, a revolve, a sweep) scale about their centre of mass. A copy of
  a cut that lies wholly inside the body and opens none of its faces is
  left out, with the warning `a scaled copy of <feature> lies wholly
  inside the body and opens none of its faces: it is left out` (`<n>
  scaled copies of <feature> lie ...: they are left out`), instead of
  leaving a hidden void. With `scale` the copies keep the centre of mass,
  as the Scaled transformation of imported designs has it, unless
  `scale_about` is `"contact"`: then both are scaled as above.
- **`size_step_mode`** (`rectangular_pattern`, the whole pattern's;
  `"uniform"`, the default, left out when saved, or `"in_plane"`):
  `"in_plane"` scales by the Size per Step's factors only
  across the pattern, in the plane of `direction1` and `direction2` as
  they resolve (with `direction3` too: its layers take that plane's
  scale), about the same point as above (where a feature's tool meets
  its face, a body's centre of mass), each copy keeping its extent along
  the plane's normal. A fixed-depth cut from the plate's face so stays as
  deep and goes through the plate as the original does (a plate 3 mm
  thick, a 4 mm hole cut `distance` 3 and a pattern of it at 90 %: every
  copy opens both faces, 4 · 0.9^k mm across), and so do two-sided,
  Through All and To Object cuts; a boss keeps its height. The copies'
  places, spacing and centres are as without it, and so are the factors
  (in a grid the directions' multiply; 100 changes nothing, more than
  100 grows). A hole's copy is built again as above, its diameters times
  the plane's factor, its depth, extent and thread rules its own. `scale`
  and `scales` still scale in every direction, besides. A cut's wall at
  right angles to the plane stays a cylinder. It needs a second direction
  (`scaling across the pattern only needs a second direction, the plane
  of the two is scaled in`, when added) not parallel to the first
  (`scaling across the pattern only needs two directions that are not
  parallel`, when computed); the directions need not be at right angles
  nor the plane be one of the origin planes. A pattern or mirror of such
  a pattern scales its copies of the copies in the same plane (the
  pattern keeps the plane's normal with what it made, `CopySteps`).
- **`param_steps`**: `[{"parameter": <name>, "step": <value>}]`, copy k
  along the direction built with the parameter at its value plus k ·
  step, the steps of the directions added (copy (i, j) of a grid has
  both). `parameter` names a parameter of the design (a user parameter
  or a feature's dimension, d33); the slot and the step take its unit,
  so a bare number of the step is in that unit. Not one of the pattern's
  own values, a value a sketch measures or a text (each refused when the
  pattern computes). The copies are built as a
  [table_pattern](#table_pattern) row's copy: the sketches that use a
  changed parameter solved again and the features' tools built again in
  the copy's place, with Adjust whatever `compute` says; features that
  cannot rebuild are moved as they are with the warning `<feature> cannot
  be built again with stepped values: its copies keep its own sizes`. A
  copy whose stepped value reaches 0 or less (from a value above 0), or
  whose values build nothing, is left out with `copy <n> is left out: …`;
  the rest builds. The pattern is made again, in the edit's undo step,
  when a table, an expression or a limit changes that the parameters
  following a stepped one are worked out with, also where their values in
  the design stay. Features only (`only copies of features take parameter
  steps: …`).
- **`boundary`** (`rectangular_pattern`): `{"type": "face", "face":
  <planar face>}` or `{"type": "profile", "profile": {"sketch": …,
  "region": …}}`. A copy is made only where its place, the middle of the
  originals' box (where the panel's dots start, [Where a pattern's
  elements are](#where-a-patterns-elements-are)) carried to the element,
  lies inside the face's outline (its holes left out) or the profile,
  seen along its normal; copies are never trimmed. The original always
  stays. The face's edges are followed within 0.1 µm. A profile of
  another component's sketch has a `link` as an extrusion's has: it is
  seen where the link shows it, follows copies, moved occurrences and
  Replace Component, and is frozen as a sketch of its own by Save
  Component as Design. One the replacement does not have stays, marked, and
  the pattern fails until it is given another boundary or none
  ([Replace Component](linked-designs.md#replace-component)).
- **`overrides`** (`rectangular_pattern`, `circular_pattern`): copies
  placed by hand, each by its `cell`, its steps along the directions
  (about the axes), direction 1 first, trailing zeros left out (`[2, 1]`;
  a symmetric direction's copies before the original negative), which
  stay when the quantities change. The copy lies at its even place (k ·
  spacing, no Distance Step) plus its `offsets` (rectangular: lengths
  along the directions, `overrides[0].offsets[1]`) or `angles` (circular:
  about the axes), turned by `angle` about its place (the middle of the
  originals' box carried there) about the normal of the first two
  directions (one direction: the Z axis made square to it) or about the
  circular pattern's first axis. It takes no increment (no Distance Step,
  Size per Step or parameter step). Refused: the original placed by hand,
  a copy placed twice, more steps or offsets than directions, offsets in
  a circular pattern and angles in a rectangular one.
- Components take none of them (`a pattern of components has no
  increments, boundary or copies placed by hand`).
- A pattern (Rectangular, Circular, Path, Scale, Pattern at Points) or a
  mirror **of a pattern with these keys** repeats the
  copies that pattern made, as it made them: each at its place, with its
  Distance Step, its Size per Step (scaled about its own centre) and its
  stepped parameters' values; a copy the boundary or a stepped value left
  out stays out. Its copies of a copy that steps parameters are built
  with Adjust whatever its `compute` says, each with that copy's values;
  where the outer pattern steps parameters too, its own steps are added
  to them (a pattern along Y with a height step of a pattern along X
  with a width step: the copy at (1, 1) has both). A component pattern
  that follows such a pattern (`follow`) places no component where it
  made no copy. The pattern keeps what it made with its result (the
  copies it left out and each element's steps, `CopySteps`, kept in the
  result store too): a result stored before that is refused with
  `<pattern> must be computed again before it can be patterned or
  mirrored`.
- Element numbers, face names, `suppressed_elements`, `skipped_copies`
  and the preview's `elements` are as without the keys; a copy outside
  the boundary or left out by a step is an element that makes nothing,
  and its `element_points` entry is `null` (no dot, [Where a pattern's
  elements are](#where-a-patterns-elements-are)).

The panels' rows: app/COMMANDS.md "Pattern increments, boundary and
overrides". Module `core/model/src/features/pattern_steps.rs` (with
`pattern.rs`'s `stepped_elements` and the `Scaling` rule `Each`; a
pattern of such a pattern: `originals` with `stored_stepping`,
`Placed::values` and `values_on`). Tests:
`core/model-tests/features-patterns/src/pattern_steps_5440_tests.rs`,
`pattern_of_stepped_5454_tests.rs`, the module's unit tests, and with
the real kernel `cli.pattern_boundary_rounded_floor_5454` (a boundary on
a floor face with rounded corners, and a mirror of that pattern).
`size_step_mode`: `Scaling::plane` and `Transform::scale_in_plane`
(`in_plane_factor` for the holes built again), the exact image of a
cylinder in `geometry/src/transform.cpp`; tests
`in_plane_size_step_5710_tests.rs`, the geometry tests' `transform`
group (`test_scale_across_keeps_cylinders`) and with the real kernel
`cli.in_plane_size_step_reported` (the reported plate, every extent).

### Patterns of components

```json
{"type": "rectangular_pattern",
 "objects": {"type": "components", "occurrences": ["O2", "O5/O7"]},
 "direction1": {"axis": "F12", "occurrence": "O9", "quantity": 3, "distance": 40},
 "direction2": {"axis": "y", "quantity": 2, "distance": 15},
 "distance_type": "extent", "context": ""}
{"type": "circular_pattern", "objects": {"type": "components", "occurrences": ["O2"]},
 "axis": "z", "quantity": 6, "angle": 6.283185307179586}
{"type": "path_pattern", "objects": {"type": "components", "occurrences": ["O2"]},
 "path": {"type": "sketch_curve", "sketch": "F4", "curve": "c1"}, "path_occurrence": "O9",
 "quantity": 3, "distance": 60, "distance_type": "extent"}
{"type": "mirror", "objects": {"type": "components", "occurrences": ["O2"]},
 "plane": "yz", "plane_occurrence": "O9"}
{"type": "rectangular_pattern",
 "objects": {"type": "components", "occurrences": ["O3", "O4", "O5"]},
 "direction1": {"axis": "x", "quantity": 2, "distance": 20}, "distance_type": "spacing",
 "follow": {"feature": "F7", "occurrence": "O1"}}
{"type": "rectangular_pattern", "objects": {"type": "components", "occurrences": ["O2"]},
 "direction1": {"axis": "x", "quantity": 4,
                "from": {"body": "F1.b0", "face": "F1:side1"}, "from_occurrence": "O2",
                "to": "F6", "to_occurrence": "O9", "offset": 2},
 "distance_type": "to_object"}
```

`objects` of a Rectangular, Circular or Path Pattern or a Mirror may be
`components`, as Pattern at Points' (absolute occurrence paths, each
once, none containing the feature's component): each copy is an
occurrence of the source's component (a shared definition, no new
bodies), placed in the feature's component at `element ∘ source
placement`, the source placement carried into the feature's component
through `context` (the absolute path of the occurrence that places the
feature's component; omitted: its first placement).

- References on other occurrences: `direction<n>.occurrence`,
  `axis_occurrence`, `axis2.occurrence`, `path_occurrence` and
  `plane_occurrence` name the absolute path of the occurrence whose
  component the axis, path or plane is geometry of (`""`: the root;
  omitted: the feature's component). They are resolved there and carried
  through the occurrences' placements at this point of the timeline, so
  the copies follow when that occurrence moves or turns. A path on another
  occurrence is lines and arcs of a sketch (`sketch_curve`, `curves`); its
  elements are worked out in the sketch's component and carried into the
  feature's. A reference whose sketch or construction feature is not in
  the component its occurrence places is refused. Replace Component
  re-points the axes, path and plane of a Circular Pattern, a Pattern on
  Path and a Mirror picked on the replaced occurrence or on a component
  inside it, an origin plane or axis there too, or marks them
  ([Replace Component](linked-designs.md#replace-component)).
- Distance Type `to_object` (Rectangular Pattern): `from` and `to` as for
  the other objects (To an object under
  [rectangular_pattern](#rectangular_pattern)), each with the absolute
  path of the occurrence it is geometry of, `direction<n>.from_occurrence`
  and `direction<n>.to_occurrence` (`""` the design's root; omitted: the
  feature's component). `from` is usually a face of the occurrence the
  pattern repeats, `to` a plane, point or face anywhere in the assembly.
  Both are measured on every recompute where their occurrences stand at
  this point of the timeline, so the copies are spaced again when the
  object, either occurrence, the component's size or the quantity
  changes; Replace Component and Make Unique carry them to the new
  component. `symmetric` and the `two_sided` layout work as for bodies.
  An object or an occurrence that is gone fails the feature (`direction 1,
  the object to pattern to is no longer in the design`) without copies;
  one whose feature is not in the component its occurrence places is
  refused (`the object to measure from or to pattern to is not geometry of
  the component it is picked on`).
- Mirror: a copy is the same component, so its placement must stay
  rigid: the mirror image `R ∘ P` of the source's placement `P` is
  reflected again in one of the component's own planes through the
  centre `c` of its contents (the box of its bodies and of its
  occurrences' bodies at that point of the timeline, in its own
  coordinates; its origin when it has none): `R ∘ P ∘ S_c`,
  `S_c = T(c) ∘ S ∘ T(−c)`. The plane is the first of its planes through
  `c` that the contents are symmetric about, every face within the
  design's tolerance: first the plane at right angles to the local axis
  whose image is least aligned with the mirror normal (X before Y before
  Z on a tie), then its X, Y and Z planes; so a component symmetric about
  any of its own planes is its exact mirror image on any mirror plane (a
  5 mm extrusion of lettering on XY is reflected in its Z mid-plane). A
  component symmetric about none gets a mirrored component of its own
  from a mirror with `mirror_images` ([Mirrored asymmetric
  components](#mirrored-asymmetric-components)); from one
  without it, it is reflected in the plane at right angles to that least
  aligned axis and comes out turned, not mirrored.
  The copy fills the box the mirror image fills and follows when the
  contents change. A component at (20, 0, 0) with a 10 mm box from its
  origin, mirrored in YZ: the box at x −30..−20, y 0..10, the component
  turned half a turn about Z, its origin at (−20, 10, 0). `about_centre`
  (bool) selects this rule: a mirror of components added or edited
  without it gets `true`; one saved without it, or with an explicit
  `false`, reflects in the component's origin plane at right angles to
  the least aligned axis (`c` the origin) until it is edited.
- `follow` (the three patterns): the copies go to the instances of an
  earlier Rectangular, Circular or Path Pattern or Pattern at Points
  (`feature`), in the component `occurrence` places (`""`: the root;
  omitted: the feature's own): at each active element `T` of it (suppressed elements
  left out, the feature's own `suppressed_elements` too, by the followed
  pattern's numbers) the copy is `W ∘ T ∘ W⁻¹ ∘ P`, `W` that
  occurrence's placement in the feature's component. A fastener set
  grouped at the original hole is so placed at every other hole and
  follows the hole pattern's spacing, quantity, suppressed elements and
  the plate's placement; none lands on the original. The feature's own
  directions, axis or path are kept but unused. A mirror cannot be
  followed, nor a pattern whose copies are scaled (`… scales or mirrors
  its copies`). The followed pattern is not a reference: deleting it is
  allowed, and the feature then fails with `the pattern the components
  follow is no longer in the design` and keeps no copies; it must come
  before the feature in the timeline. Replace Component re-points it to
  the replacement's pattern, or marks it
  ([Replace Component](linked-designs.md#replace-component)).
- Identity: the copies are definition-state occurrences owned by the
  feature, keyed by `pattern: {"feature", "source", "step": [i, j, k]}`
  in the design file (Pattern at Points' keep `target`): the copy's steps
  along the directions (turns about the axes, steps along the path; a
  mirror's `[1, 0, 0]`; following, the followed pattern's steps, a
  Pattern at Points' n-th target `[n, 0, 0]`). They are allocated from the
  definition and the parameters' values after every command (so a
  quantity's parameter, a configuration or an edit of the followed
  pattern reallocates them), reusing an existing key's occurrence: a copy
  keeps its id when another direction, a larger quantity or a suppressed
  element changes the others. A definition whose copies cannot be
  numbered keeps none. The recompute places them; one it does not place
  is not in the design. A missing source or reference fails the feature
  in words (`a component the pattern repeats is no longer in the design`)
  without stale copies.
- `released`: copies released from the pattern, ordinary occurrences
  that the pattern does not make, keyed as the copy was (by source and step, so
  a changed grid keeps the same copy out; Pattern at Points' by source and
  target); an edit that leaves it out keeps it
  ([Release a copy from its pattern](assemblies.md#release-a-copy-from-its-pattern)).
- Refused: `scale`, `scales`, `scale_center` (`copies of components
  cannot be scaled`), `combine`, `combine_any` (`copies of components
  cannot be joined`), `skipped_copies` (`copies of components cannot be
  skipped; suppress their instances`) and `inner_elements`; `compute`
  and `cell_names` are ignored. The occurrence fields, `context` and
  `follow` on bodies, features or faces: `references on other components
  and followed patterns are for patterns of components`.
- Their preview's `element_points` are `null`.

### Mirrors and patterns of sheet metal bodies

A `mirror` or a pattern of bodies (`objects: {type: bodies}`) whose body
is a valid sheet metal body keeps the copies sheets
([docs/sheet-metal.md](../../../../docs/sheet-metal.md)):

- As a new body (`<pattern>.b<k>`): the copy takes the source's sheet
  state carried by the element's transform, its charts, bends, ports and
  straight-cut overlays moved with the material (a mirror turns each
  planar chart's material side with its plane). Its domains keep their
  identities (a sheet's domains are named per body), so later sheet
  features on the copy name the same panels as on the original, with the
  copy's body: `{"type":"sheet_fold","body":"F6.b0","panel":{"feature":"F3","slot":0},...}`.
  The copy's faces keep the copy's names (`F6:inst1(F3:sheet_back(0))`);
  `sheet_reference` reads the domain inside them. Fold, Flange, Cut,
  Unfold and the Flat Pattern work on it.
- Joined (`combine`): the copy and the sheet become one sheet. The copy's
  domains and curves are renamed as the pattern's, `{feature: <pattern>,
  slot: s}`, each slot derived from the copy and the identity it
  replaces: `s` is the 64-bit FNV-1a hash of `<body>/<element>/<identity>`
  (`F3.b0/1/F5.p0` for the copy of `{feature: F5, slot: 0}` of `F3.b0` at
  element 1; a pattern of patterns puts the inner patterns'
  `<feature>:<element>` steps before the element, `F3.b0/F6:1/1`; a
  curve's identity as `F2/c1[c4,c2]` or `F5/g13`), its two 32-bit halves
  xor-ed, taken modulo `2^32 - 100000` and added to 100000; a slot taken
  already gives the next free one. An upstream edit that adds or removes
  domains therefore leaves the other copied domains' names, and a later
  feature that names one (a Fold on the copied flange,
  `{"feature":"F8","slot":1108818023}`) still finds it.
  - Every copy panel in the plane of a panel of the sheet that it touches
    along a seam is united with it into one panel (that panel's identity,
    the seam gone). Every copy bend on the cylinder of a bend of the sheet
    (the same axis, radii, angle and allowance, over the same arc: a bend
    across the mirror plane and its image) that it touches is united with
    it into one bend: the copy's strip mapped into the bend's chart (`u`
    kept or run back, `v` along the common axis, reversed by a mirror
    across it), its seams in the bend's axial coordinate, side by side
    with the bend's along each tangent line, the bend's record covering
    both axial intervals. Other bends stay bends.
  - The sheet is built again from the merged charts and must be the two
    halves joined (volume, area, centre of mass); the Flat Pattern
    unfolds the whole part. A copy that overlaps the sheet (`the halves
    overlap`), does not touch it (`does not touch it`) or meets it where
    no coplanar panels or coaxial bends share a seam (a wall across the
    mirror plane at a slant: `no coplanar panels or coaxial bends share a
    seam`) is refused with that reason instead of an invalid sheet.
- A sheet holding a fillet or chamfer overlay: the copy keeps the overlay,
  its change read from the body it was made on (the overlay's `source` in
  `sheet_state`, `"source": "F3.b0"`) and moved with the copy; a joined
  copy's overlay joins the sheet's.
- Patterns of patterns of bodies (a mirror or pattern of a pattern of
  bodies): each copy takes the sheet its body had before the inner
  pattern, carried by the inner and outer elements' transforms. With
  `combine` a copy that touches the body joins its sheet as above; one
  that does not is a sheet of its own. A Move between keeps the sheet (it
  is carried by the move); a body ordinary modelling changed there, so
  that it has no valid sheet, is copied as an ordinary solid.
- `combine_any`: a copy of a sheet that touches one sheet of the pattern
  (the original or a copy that stayed a body of its own) is joined to it
  as one sheet, as with `combine`; one that touches none is a new sheet
  body.
- A Combine Join of sheets: [combine](#combine).
- A join that no sheet carries first goes to the sheet-domain adapter, as
  ordinary modelling does: where it re-derives the joined body (flat
  material joined in a panel's plane, such as two flat sheets one
  `combine_any` copy joins at once), the body is a valid sheet and nothing
  is said. What it cannot re-derive stays an ordinary solid, its
  `sheet_state` invalid with the reason, and the feature warns in words:
  - a scaled copy (a Scale Pattern, a pattern's or mirror's `scale`):
    `the scaled copies of sheet F3.b0 are not sheet metal bodies: scaling
    changes the sheet's thickness`; joined to the sheet, `F3.b0 is no
    longer a sheet metal body: it is joined to a scaled copy of it
    (scaling changes the sheet's thickness)`;
  - a `combine_any` copy that touches several bodies at once: `F6.b0,
    F8.b0 are no longer sheet metal bodies: a copy of F6.b0 joins several
    bodies at once (a copy of a sheet is joined to one sheet at a time)`;
    one only partly touching one (`only part of a copy of … touches it`);
    a copy that is not a sheet joined to a sheet (`… which is not a sheet
    metal body`).
- A developed `sheet_cut` from a sketch parallel to its face
  ([Sheet Cut from a sketch parallel to its face](sheet-metal.md#sheet-cut-a-developed-cut-across-bends))
  that crosses bends, with `stationary` alone or with
  `second_stationary`, patterned by a `rectangular_pattern` or mirrored,
  is repeated on the sheet as every developed cut is: the material the cut
  removed, moved by each copy's transform, is cut from the current sheet,
  and the sheet's domains are re-derived across the bends the copy
  touches (a two-face copy develops both flanges and their bends into one
  plane). Each copy removes what the original removed, in the walls and
  in the bends; a mirror about a channel's mid-plane carries a one-flange
  cut onto the other flange; the sheet stays valid and the Flat Pattern
  holds every copy's cutout at the original's developed size, also after
  a reopen.

### Implementation of the patterns

<!-- mcp: internal -->

- Modules: `core/model/src/features/pattern_steps.rs` (increments, boundary and copies placed by
  hand: `read_steps`, `stepped_position`, `Stepping`, `stepped_rows`,
  `outside`, the `Scaling` rule `Each` in `pattern.rs`),
  `core/model/src/features/pattern.rs` (the rectangular,
  circular and path patterns and what they share: `Copying::place`,
  `Scaling`, `RectangularLayout`, `RectangularPatternDef::elements`,
  `SpacingType::ToObject`, `PatternDirection::from`, `to_object_step`,
  `position_along`, `RectangularPatternDef::placed_references_mut` (the
  picks on occurrences, resolved by `component_pattern.rs`'s `axis_at`,
  `plane_at` and `point_at`), `PathRun`, `PathBend`, `path_run`, `first_bend`,
  `path_turn`, `turn_axis` set in `PathPatternDef::elements`,
  `report_element_points`, `originals_box`, `own_faces_box`,
  `record_copy_box` from `adjust_copies_among`, `record_copies_source`
  recorded in `EvalContext::pieces.made_from`, `leaves_out_coincident`,
  `same_solid`), `mirror.rs`, `scale_pattern.rs`, `table_pattern.rs`,
  `point_pattern.rs` (Pattern at Points; `axis_in`, `plane_in`),
  `component_pattern.rs` (patterns of components: `mirrored_placement`,
  `check_components`, `PatternInstance::step`), `dressup_copies.rs`
  (`repeat_dressup`, `pieces_along_rim`, `CopyNames::edges`),
  `copy_once.rs` (identical copies built once), `bodies.rs`
  (`apply_tool_strays`, `is_sheet`); `DocState::sync_component_pattern`
  at the end of `Document::apply_inner` allocates the copies of
  components, placed with `PlacementChange::Set` (never cached or
  stored). `CurveChain::closed` (`intersection_curve.rs`);
  `EvalContext::element_points`, `Output::element_points`,
  `PreviewReport::element_points`, `EvalContext::path_run`,
  `Output::path_run`, `PreviewReport::path_run`,
  `core/model/src/store.rs` (kept with the result). Combine of copies of
  the `.sldprt` import: `combine_copies`
  (`core/import-replay/src/ops.rs`), `copies_first_body`
  (`core/sldprt/src/history/design.rs`). Examples:
  `tools/cli/tests/f4_*.json`.
- Kernel calls: copies that add nothing compare `Kernel::bounding_box`,
  `Kernel::face_points` and `Kernel::boundary_distances`; `combine_any`
  uses `Kernel::tool_contacts`; Optimized uses `Kernel::feature_changes`,
  `Kernel::supported_copies` and `Kernel::join_copied_pieces`; the
  build-once numbers pieces with `Kernel::piece_order`; surface copies
  use `Kernel::body_kind` (the real kernel's `geometry::solids` finds no
  solid in an open surface and `geometry::body_kind` calls it a sheet, as
  the mock kernel's `sheets_hold_no_solids` assumes).
- The tool of faces: `Kernel::face_tool`; `caps_on_two`,
  `divide_by_edge`, `divide_by_iso`, `tool_by_removal` (OCCT's
  defeaturing) and `kFacesAdvice` in `geometry/src/pattern.cpp`. With
  `MITCAD_TRACE_FACE_TOOL` set (not empty) the tool says on standard
  error how it closes an opening: the opening's edges with the body's
  face beside each, where the curve between two faces came from, and what
  the removal of the faces gives, with the faces and edges its errors
  name (`trace_removal`).
- A chamfered edge taken as the longer edge it is a piece of:
  `whole_of_piece`, `pieces_meet_at_seams` and the edge search in
  `ended_on_end_planes_within` (`geometry/src/dressup.cpp`), the route
  that ends a dressup on the walls' planes: it takes the band between the
  walls off near the chain's ends, dresses that cleared body and puts the
  band back (within 1e-6 of what was taken off); taking the band off cuts
  the hole's face open, and the merge of faces joins its two pieces along
  the seam into one face that is not closed and the arc's two edges into
  one. `MITCAD_TRACE_END_PLANES` says where a region past an end touches
  a chamfered edge, where the band past a wall is not found, and when a
  face at a wall end is neither a plane nor a cylinder;
  `mitcad-rounding-specs --around R` (`tools/rounding-specs/main.cpp`)
  lists the faces (their planes' or axes' places and boxes) and the edges
  within R of the selected edges.
- Sheet copies: `core/model/src/sheet/body_copy.rs`, `docs/sheet-metal.md`
  "Implementation notes"; developed cuts repeated by
  `core/model/src/sheet/replay.rs` (`repeat`), re-derived by
  `sheet/rederive.rs` (`rederive_change`: `sheet/rederive_bends.rs`'s
  `across_bends` first, then the planar charts; `rederive_from` serves
  Straight cuts first).
- Switches for comparisons: `MITCAD_NO_PATTERN_RUNS=1` turns off the one
  boolean of consecutive features; `MITCAD_NO_PATTERN_COPY_ONCE=1` the
  build-once. With `MITCAD_BOOLEAN_TRACE` set, the feature's log says why
  a build-once was not kept, `boolean-trace: pattern F6 copies built one
  by one (…): …` on standard error, or `… copies built once and combined
  (…)`; the brackets give the seconds the build-once and each of its
  stages took: `checks` (the features, and with `adjust` the tools
  rebuilt at their elements, compared with the moved original),
  `changes`, `copies` (moved and named), `cut`, `join` and `rest` (the
  check of the result).
- The application: `app/commands/PatternPlaces.cpp` (`elementPointsOf`),
  `app/commands/PatternCommands.cpp` (`suppressedInput`),
  `app/commands/TablePatternCommands.cpp` (`rowDots`); the panels'
  Direction 3, Axis 2, Layout, To Object and Flip
  ([app/COMMANDS.md](../../../../app/COMMANDS.md)): Flip of a direction
  negates the distance it builds (`-(expression)` for an expression); an
  edited pattern shows its stored signed distance with Flip off; the
  arrows follow the sign; a Symmetric direction hides its Flip. The
  Material and Appearance tools read `material_from`,
  `default_material`, `appearance_from` and `default_appearance_from`
  of the `bodies` query for copies made from a source ([Bodies](#bodies)).
- Tests (mock kernel unless named): `core.model.features-solid`
  (`a_third_direction_makes_a_grid_of_bodies`,
  `a_third_direction_makes_a_grid_of_features` in
  `f4_tests.rs`, and there `scale_patterns_scale_copies_where_they_are`,
  `scale_groups_scale_runs_of_elements_alike`,
  `scaled_patterns_of_patterns_scale_each_copy_about_its_own_centre`,
  `patterns_of_bodies_join_their_copies_with_combine`,
  `scale_runs_over_the_copies_of_patterns_of_patterns`,
  `several_scales_multiply_and_a_scale_centre_is_carried`,
  `skipped_copies_are_not_made_but_patterns_of_the_pattern_place_them`);
  `core.model.features-patterns`
  (`a_second_axis_turns_every_copy_about_it_again`,
  `copies_that_land_on_the_original_or_on_each_other_are_left_out`,
  `element_points_3050_tests.rs`, `path_run_3419_tests.rs`,
  `two_sided_pattern_3209_tests.rs`, `pattern_to_object_3316_tests.rs`,
  `surface_loft_pattern_4049_tests.rs`, `faces_on_themselves_4476_tests`,
  `path_pattern_inner_element_tests.rs`);
  `core/model-tests/parts/src/component_pattern_3111_tests.rs` and
  `component_to_object_6559_tests.rs`;
  `core.model.appearance` (`made_from_3158_tests.rs`); `app.unit`
  (`material_default_entry.cpp`); `core.import`
  (`a_path_pattern_of_a_pattern_copies_the_element_the_file_copies`,
  `a_rectangular_pattern_of_one_inner_element_tries_it_first_from_its_own_start`);
  `dressup_copies`'s `a_rims_piece_is_found_on_the_copys_other_pieces` and
  `rim_pieces_found_by_their_place_follow_their_faces`; `geometry.transform`
  (`test_tools_of_faces`, `test_faces_of_the_outside_refused`,
  `test_tools_of_faces_over_tangent_faces`);
  `geometry.chamfer_hole_rim_across_rib`;
  `core.surface_loft_pattern.circular` and `.rectangular`
  (`core/tests/test_surface_loft_pattern.cpp`, real kernel); the CLI
  tests `cli.f4_pattern_two_axes`, `cli.f4_pattern_lattice`,
  `cli.f4_pattern_edge_path`, `cli.f4_pattern_scaled`,
  `cli.pattern_to_object_face`, `cli.pattern_components_to_object`,
  `cli.pattern_rim_pieces`,
  `cli.rectangular_pattern_two_sides_reported`,
  `cli.pattern_on_path_run_reported`, `f3d.corpus_designs`' row `fc4f1709`,
  `cli.sheet_cut_parallel_patterns`, the sheet copies'
  `sheet_copy_stable_slots`, `sheet_copy_overlay`, `sheet_copy_scaled`,
  `sheet_copy_patterns`, `sheet_copy_join_any`, `sheet_mirror_bend_join`,
  `sheet_mirror_body`, `sheet_mirror_body_join`; the UI tests
  `component-to-object` (`tools/ui-scripts/component-to-object.mitcad-ui`)
  and `tools/ui-component-patterns-test.sh`. The reported-design tests are
  skipped without their designs under `MITCAD_MITCAD_REPORTED`.

### mirror

A mirror makes the mirror image of bodies, features, faces or components
about a plane: a pattern of one copy, element 1, whose faces are named
`<mirror>:inst1(<face>)`.

```json
{"type": "mirror", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
 "plane": "yz", "combine": false, "compute": "adjust"}
```

- `objects`: what is mirrored, as a pattern's
  ([Patterns](#patterns)): `{"type": "bodies", "bodies": […]}`,
  `{"type": "features", "features": […]}`, `{"type": "faces", "body": …,
  "faces": […]}` or `{"type": "components", "occurrences": […]}`.
  Mirrored bodies are new bodies.
- `plane`: the mirror plane: an origin plane (`"xy"`, `"xz"`, `"yz"`), a
  construction plane, a planar face, or a fixed plane `{"origin": [x, y,
  z], "normal": [x, y, z]}`.
- `plane_occurrence` (a mirror of components): the absolute path of the
  occurrence whose component the plane is geometry of; left out, the
  mirror's own component.
- `combine` (default false; bodies only): joins each image to its
  original when they touch ([Images joined to a nearly symmetric
  body](#images-joined-to-a-nearly-symmetric-body)).
- `combine_any` (with `combine`): each image joins every body of the
  mirror it touches, the mirrored bodies and the images before it, not
  only its original, as a pattern's `combine_any`.
- `compute` (features): `adjust`, `identical` or `optimized`, as a
  pattern's ([Mirrored features rebuilt at their
  image](#mirrored-features-rebuilt-at-their-image)).
- `original_bodies` (features): the copies act only on the bodies each
  feature changed where the feature has no participants of its own; by
  default on the feature's participants, every body without them. Fillets
  and chamfers among the features are repeated on the images as in a
  pattern ([Fillets and chamfers among the
  features](#fillets-and-chamfers-among-the-features)).
- `edges_by_name` (features; default false, written only when set): the
  images of fillets and chamfers round only the edges they have by name
  ([Fillets and chamfers of a mirror's
  images](#fillets-and-chamfers-of-a-mirrors-images)).
- `about_centre` (components): turn each copy about the centre of its
  component's contents ([Mirror of components about the centre of their
  contents](#mirror-of-components-about-the-centre-of-their-contents)).
- `mirror_images` and `mirrored` (components): a component symmetric
  about none of its own planes gets a mirrored component of its own, which
  `mirrored` lists ([Mirrored asymmetric
  components](#mirrored-asymmetric-components)).
- `scale` and `scale_groups`: as a pattern's with two elements: the image
  scaled by the factor about its own centre (`scale_groups` 2 at most: the
  original's and the image's run, or one run over the copies of patterns
  among the features). `scale_copies`, `scales`, `scale_center`, `scale_about` and
  `skipped_copies` as a pattern's.
- `context` and `released` (components): as a pattern's; a released copy
  of a mirror has the step `[1, 0, 0]`.

What mirrors share with patterns is written once, in [Patterns](#patterns):

- `faces` among the objects and their caps: [Patterns of
  faces](#patterns-of-faces); a mirror of faces onto themselves warns
  ([Copies that add nothing](#copies-that-add-nothing));
- fillets, chamfers, threads and drafts among the features (a modelled
  thread's image is left-handed):
  [Fillets and chamfers among the features](#fillets-and-chamfers-among-the-features);
- `compute` `optimized`: [Optimized copies of the
  faces](#optimized-copies-of-the-faces);
- surface features: [Patterns of surface
  features](#patterns-of-surface-features);
- components, `plane_occurrence` and `about_centre`: [Patterns of
  components](#patterns-of-components);
- sheet metal bodies and Sheet Cuts across bends: [Mirrors and patterns of
  sheet metal bodies](#mirrors-and-patterns-of-sheet-metal-bodies);
- new bodies a mirror makes take their source's material
  ([Bodies](#bodies)).

#### Mirrored features rebuilt at their image

Mirrored features take a pattern's `compute`. With `adjust` an extrusion
whose end depends on bodies (to the next face, up to an object, through
all bodies; a sketch profile or a body face) is built again at the
image, as a pattern's copies are: its profile, start offset and direction
reflected, its end found again there, so that the image of a boss
extruded to the next face ends on the face below it on its side, however
far the body's other side lies. So is a rib or a web whose tool depends
on bodies (To Next, or Extend Ends): its curves and sketch plane
reflected, its sides taken about the reflected plane so that the image
grows and lies where the original's mirror image does (a rib's flip,
direction and the far side of Normal to Curves are the images of the
original's, its side 1 and side 2 change places in the reflected plane; a
web, grown along the sketch normal, is flipped there), and its next faces
found again at the image. Any other tool (an extrusion by distances, a
primitive, a rib or web by a depth without Extend Ends, a hole, a
revolution) is reflected as the finished body; `identical` and
`optimized` reflect every one. An up to an object extent keeps its
object, as in a pattern: the image of a boss up to a face on the
original's side runs to that face too (`identical` reflects it instead).

A mirror of features added or edited without `compute` gets `adjust`,
stored with it. A mirror read from a design file without `compute` works
as `adjust` but reflects every finished tool, until it is edited.

A pattern with `adjust` whose features include a mirror with `adjust`
stored builds the mirrored tool again at each of its copies as well, so
that each copy of the image ends on that copy's bodies; where the mirror
reflects its finished tool (no `compute` stored, or `identical`,
`optimized`), the pattern moves that reflected tool, and a pattern with
`identical` or `optimized` moves every tool.

The `.f3d` import maps the file's compute option, as for patterns; the
FreeCAD import gives its mirrors of features `identical`, as its patterns
(FreeCAD reflects the features' shapes), and maps a Scaled transformation
after a mirror to `scale`.

#### Images joined to a nearly symmetric body

The mirror image of a nearly symmetric body lies on the body almost
everywhere, nearly but not exactly, and a boolean of the whole shapes
intersects every such pair of faces (minutes for free-form faces, often
with a wrong result). `combine` therefore joins an image that differs
from its body in at most half of the faces of each only where they
differ by more than 0.1 mm: material of the image within 0.1 mm of the
body's faces is left out, and an image that differs nowhere by more
gives the body unchanged. Any other image is joined whole.
`MITCAD_NO_NEAR_COPIES=1` joins every image whole (for comparisons).

#### Fillets and chamfers of a mirror's images

```json
{"type": "mirror", "objects": {"type": "features", "features": ["F61", "F62", "F64"]},
 "plane": {"origin": [0, 250, 0], "normal": [0, -1, 0]}, "edges_by_name": true}
```

With `edges_by_name` the images of the fillets and chamfers among the
mirrored features round only the edges the images have by their names:
each edge's name with the mirrored features' faces renamed as their
images (`<mirror>:inst1(…)`), the faces of other features kept. An edge
between a mirrored boss and a face of another feature that the image
does not stand on (at the mirrored place the boss stands on another
face, the opposite side wall) is left out at the image, without a
warning. By default such an edge is looked for at its mirrored place (the
edge whose middle, direction and length are the original's mirrored) and
rounded there. A fillet none of whose edges the images have by name is
repeated nowhere, which is no failure. Drafts and threads among the
features are repeated either way.

The `.ipt` import tries its mirrors of features that hold a fillet or a
chamfer with `edges_by_name` first, then without it (the history tells
which): a part's mirror of two bosses rounded where they meet one side
wall has, in the file, no rounding where their images meet the opposite
wall.

#### Mirror of components about the centre of their contents

```json
{"type": "mirror", "objects": {"type": "components", "occurrences": ["O1/O3"]},
 "plane": "yz", "about_centre": true}
```

Each copy of a mirror of components is an occurrence placed by
`R ∘ P ∘ S_c`: `R` the mirror, `P` the source's placement in the
mirror's component, `S_c` the reflection in one of the component's own
planes through `c`, the centre of the bounding box of its bodies and its
occurrences' bodies at that point of the timeline (in its own
coordinates; its origin when it has none). Two reflections make the
placement rigid, and the copy's `step` is `[1, 0, 0]`. The copy fills
the box the mirror image fills, whatever the plane (XY, XZ, YZ, a plane
of another occurrence with `plane_occurrence`): a component made by
Extrude with New component, which keeps its parent's origin, is mirrored
where its contents' image is. The mirror reads the component's bodies
through the evaluation, so the copy follows when they change.

Which of its planes `S_c` reflects in decides how the copy is turned:
the copy is the exact mirror image of contents symmetric about that
plane. The mirror tests the component's planes through `c` with the
Symmetry Check's rules (`Kernel::symmetric_plane`, on all the
bodies of the contents together, as placed in the component) and takes
the first that every face is symmetric about within the design's
tolerance (its join tolerance where it has one, else 0.01 mm):

1. the plane at right angles to the local axis least aligned with the
   mirror normal (X, then Y, then Z on a tie): a copy that already was
   the exact mirror image keeps its placement;
2. then the X, Y and Z planes, in that order.

A plane about which the kernel cannot class every face (the Symmetry
Check's computation failure) is not taken, and the next plane is tested.
The curved sides of an extruded sketch (lettering,
splines: linear extrusions of free-form curves) are classed exactly, by
the control nets of the extrusions over their faces.

A component symmetric about any of its own planes thus comes out as its
exact mirror image on any mirror plane: lettering extruded 5 mm from XY
is symmetric about its Z mid-plane only, and mirrored in XY it moves
down, in YZ it turns half a turn about Y, in XZ about X, as a Mirror of
its bodies would read. A component symmetric about none of its planes,
one without bodies, or one the kernel cannot test about any of them (the
test fails the feature only where it runs out of memory, which says
nothing of the contents) is reflected in the plane of step 1 and
comes out turned, not mirrored, unless the mirror has `mirror_images`:
then a component the kernel tested about at least one of its planes and
found symmetric about none gets a mirrored component of its own, its
exact mirror image ([Mirrored asymmetric
components](#mirrored-asymmetric-components)). The test
has a limit of work ([Symmetry test of mirrored
components](#symmetry-test-of-mirrored-components)) and runs once per
source and contents, only for
`about_centre` mirrors and not for a source that has a mirrored
component; a mirror saved with `about_centre: true` before this rule
takes it on opening.

`about_centre` (`true`, `false` or left out) chooses that rule: a mirror
of components added or edited by a command without it gets `true`; a
mirror read from a design file without it, and one with `false`, turns
its copies about the component's own origin plane at right angles to
the mirror plane, which mirrors only the component's origin (joints on
the copies keep their places on opening). A mirror of bodies, features
or faces keeps no `about_centre`.

Rectangular, Circular and Path Pattern and Pattern at Points of
components, the `.f3d` import's component mirrors (which mirror bodies)
and a Build mount's mirrored copy of a bracket centred on its origin do
not use this rule.

#### Implementation of mirror

<!-- mcp: internal -->

- `MirrorDef` (`core/model/src/features/mirror.rs`): `settle_compute` and
  `settle_about_centre` (called from `Document::resolve`),
  `rebuilds_reflected_tools`, `turns_about_centre`, `edges_by_name`.
- The near-copy join is `Kernel::join_near_copy`.
- Fillets and chamfers of the images: `repeat_dressup`
  (`core/model/src/features/dressup_copies.rs`).
- Components: `mirrored_placement`, `across_axis`, `reflection_axis`,
  `contents_of` and `MirrorPlane`
  (`core/model/src/features/component_pattern.rs`; the contents gathered
  as an envelope gathers them, `envelope.rs#gather` and `placed_bounds`;
  the symmetry test on them placed together, `placed_together`).
- Tests: `core.model.features-patterns` (`mirror_rebuild_tests.rs`: what
  the kernel is asked to build, the stored option, a design without it, a
  pattern of a mirror; `mirror_edges_by_name_tests.rs`);
  `cli.mirror_to_next` (a boss to the next face mirrored over a lower part
  of the block: Adjust ends on it, Identical reaches nothing),
  `cli.mirror_rib_to_next` (a rib and a web To Next, each with its
  thickness on one side, mirrored over the lower part: built down to it
  on the side of the original's image), `cli.mirror_pattern_to_next` (a
  pattern of the boss's mirror whose copy stands over the lower part: its
  image ends there with Adjust, reaches nothing from a mirror with
  Identical); the import's
  `an_ipt_mirror_of_a_fillet_tries_its_edges_by_name_first`;
  `core/model-tests/parts/src/component_pattern_3111_tests.rs`
  (`mirror_of_a_component_off_its_origin_fills_the_mirror_images_box`: a
  body at x 10..15, y 14..19 mirrored in YZ, XY and XZ, moved and turned
  sources and a wall's plane, each in its mirror image's box;
  `a_mirror_of_components_saved_before_keeps_its_copy_until_edited`;
  `a_component_symmetric_about_one_own_plane_mirrors_to_its_exact_image`:
  an L of two boxes symmetric about its Z mid-plane only, mirrored in XY,
  YZ and XZ, at the origin and turned, each box in its own mirror
  image), the
  kernel's `geometry.symmetry_check`
  (`test_extruded_free_form_profiles`: extruded B-spline and Bezier
  profiles, alone and together, symmetric about their mid-plane), the
  unit tests `component_pattern_tests.rs` (an L-shaped plate's vertices:
  reflected in its plane of symmetry the copy is the mirror image vertex
  for vertex on XY, YZ, XZ and a sloping plane, from three placements;
  reflected at right angles to the mirror plane it is turned), the
  released copy of `assembly_policy_3657_tests.rs`,
  `cli.component_mirror_reported` (a design file's mirror of components
  without `about_centre`: as stored, its copy about the origin plane;
  edited, in the box of the mirror image of the letters, x negated, y
  14..19, z 0..5; saved and opened again, the same) and
  `cli.component_mirror_symmetric_reported` (a design with Mirror of
  Bodies and Mirror of Components of lettering in XY, YZ and XZ: each
  copy's bodies, by their centres of mass, inertia and boxes, are the
  mirror images of the source's, as Mirror of Bodies' bodies are of
  theirs).

### move

A move moves bodies, and with `copy` moves copies of them, by a rigid
motion; it also moves the 3D curves of earlier features.

```json
{"type": "move", "bodies": ["F2.b0"], "copy": false,
 "transform": {"type": "translate_xyz", "x": 10, "y": 5, "z": 0}}
```

- `bodies`: the bodies to move, of the feature's component. May be empty
  (or left out) when `curves` has curves; without curves at least one
  body is needed.
- `transform`: the motion ([Motions of a move](#motions-of-a-move)).
- `copy` (default false): the moved copies are new bodies
  `<move>.b<j>` with faces `<move>:inst1(<face>)`, the originals stay; a
  copy that does not move is a copy and paste. Without `copy` a moved
  body keeps its id and face names, and its own grain direction and
  direction down onto the print bed turn with it ([Directions of a moved
  body](#directions-of-a-moved-body)).
- `curves`: uids of earlier features of its component that make a 3D
  curve, moved by the same transform ([Moved feature
  curves](#moved-feature-curves)).
- `context` (optional): the absolute path of the occurrence of the
  feature's component the move is seen at (`"O7"`). Points and axes picked
  in other components are taken into the feature's component through it
  when none of their paths passes through an occurrence of that component
  ([Points and axes picked in other
  components](#points-and-axes-picked-in-other-components)); numbers and
  the component's own geometry do not depend on it. Omitted, or when the
  path no longer ends in an occurrence of that component: its first
  occurrence. Move/Copy and Move Face write it when the first body or face
  was picked at another occurrence than the component's first. It does not
  keep the occurrence from being deleted.

A rotation and a translation (a `move`, an `align`) place the body as a
location on its own shape: its faces keep their geometry and the display
meshes they have, so the view meshes nothing again, and the body before
the move is not changed. A mirror or a scale makes a transformed copy.
`move_occurrence` moves occurrences by the same motions
([move_occurrence](#move_occurrence)), and `move_face` moves faces by
them.

#### Motions of a move

`transform` is one of:

- `{"type": "free", "matrix": [[r00, r01, r02, tx], [r10, …], [r20,
  …]]}`: a rotation and a translation, in the feature's component's
  coordinates (the `.f3d` import's moves give one). Move/Copy's panel
  keeps it unchanged while its values are as loaded and writes
  `free_values` once one changes.
- `free_values`: a free move kept as its distances and angles ([Free
  move by values and its pivot](#free-move-by-values-and-its-pivot)).
- `translate_xyz` (`x`, `y`, `z`): along the component's axes.
- `translate_along` (`axis`, `distance`, optional `axis_occurrence`):
  along an axis (an edge's own direction).
- `rotate` (`axis`, `angle`, optional `axis_occurrence`): about an axis,
  right-handed.
- `point_to_point` (`from`, `to`, optional `from_occurrence`,
  `to_occurrence`, `along`, `origin`): takes `from` onto `to` ([Point to
  Point along one axis](#point-to-point-along-one-axis)); with `"origin":
  "middle"` from the middle of what moves, without `from` ([A move's points
  and its middle](#a-moves-points-and-its-middle)).
- `point_to_position` (`point`, `x`, `y`, `z`, optional
  `point_occurrence`): takes `point` to the position.
- `frame_to_frame` (`from`, `to`): takes a start frame onto a target
  frame ([Coordinate System to Coordinate
  System](#coordinate-system-to-coordinate-system)).

Distances, angles and coordinates are value slots: a number, a
parameter's name or an expression. The `*_occurrence` fields say in which
occurrence a point or an axis was picked ([Points and axes picked in
other components](#points-and-axes-picked-in-other-components)); they
are written only when set.

#### Point to Point along one axis

`point_to_point` takes `along`: `all` (the default, left out of the
definition: the whole motion), `x`, `y` or `z`, the axes of the move's
component (the component that holds the moved bodies; for a
`move_occurrence` the parent of the moved occurrences). With an axis the
move keeps only that component of `to - from`, the others exactly 0: a
cylinder taken from a vertex or its round bottom edge (the circle's
centre) to a block's top corner with `"along": "z"` is lowered or raised
onto the top's level without moving sideways, and several bodies moved
to one face's level stay where they are in X and Y. A copy follows the
same rule; `move_face` takes it alike. Any other word is refused when
the definition is read. A preview's `motion` reports the points as
resolved (the app keeps the axis itself).

```json
{"type": "move", "bodies": ["F2.b0"],
 "transform": {"type": "point_to_point", "along": "z",
   "from": {"body": "F2.b0", "edge": "E{F2:bottom|F2:side0}"},
   "to": {"body": "F1.b0", "vertex": "V{F1:side1|F1:side2|F1:top}"}}}
```

#### Points and axes picked in other components

A point or an axis of a motion may be geometry of another component,
picked where an occurrence shows it: `from_occurrence`, `to_occurrence`,
`point_occurrence` or `axis_occurrence` beside the reference is that
occurrence's absolute path from the root (`"O1/O4"`; `""` the root), as
`pattern_at_points` gives its points' occurrences. `move`,
`move_occurrence` and `move_face` take them alike:

```json
{"type": "move_occurrence", "occurrences": ["O2"],
 "transform": {"type": "point_to_point",
   "from": {"body": "F2.b0", "vertex": "V{…}"}, "from_occurrence": "O2",
   "to": {"body": "F2.b0", "vertex": "V{…}"}, "to_occurrence": "O1"}}
```

- The reference is resolved in the component the path ends in (a vertex
  of its body, a sketch point or construction point of it), placed where
  the occurrence puts it at the feature's point of the timeline, and
  taken into the coordinates of the feature's component through the
  occurrence of that component that the first of the move's paths
  (`from_occurrence`, `to_occurrence`, `point_occurrence`,
  `axis_occurrence`, in that order) passes through; else through the
  occurrence a `move_occurrence` records in `parent_occurrence`
  ([move_occurrence](#move_occurrence)), a `move` or a `move_face` in
  `context`; else through its first occurrence. A part moved in a parent
  component used twice, with its point picked through the second
  occurrence of the parent (`"from_occurrence": "O7/O3"`, O7 that
  occurrence), lands on the picked target where that occurrence shows it;
  the parent's other occurrences show the same new placement in the
  parent.
- A root-level point or axis (`""`) of a move that works in a deeper
  component (a part picked inside a sub-assembly moves in its parent) is
  written with the root path, so that it is read in the design's
  coordinates; without a path it would be read as geometry of the move's
  own component.
- So two copies of one component are told apart, and the move follows
  when either occurrence moves later. A point on an occurrence the
  feature itself moves is where it was before this motion.
- Sketches and construction geometry must be in the component the path
  ends in (`Sketch1 is in B, not in Root`); a path that leads nowhere
  fails the feature.
- Without an occurrence a reference is in the feature's component's
  coordinates, and a body of another component fails the feature (`body
  F2.b0 (from Extrude1) belongs to Part; …`).
- Moving an occurrence a path runs through to another parent is refused.

#### Coordinate System to Coordinate System

`frame_to_frame` is the rigid motion that takes the start frame `from`
onto the target frame `to`: its origin onto the target's origin and its
X, Y and Z along the target's (a point at (x, y, z) in the start frame
goes to (x, y, z) in the target frame). `move`, `move_occurrence` and
`move_face` take it. Each frame is either

- `coordinate_system`: a frame picked whole: the datum of a Coordinate
  System, a joint origin or a construction plane (`"F5"`), an origin
  plane (`"xy"`, its X and Y and normal) or a derived part's mount frame;
  or
- `origin` with optional `z_axis` and `x_axis`, read as a
  [coordinate_system](construction-measure.md#coordinate_system) feature
  reads them: `origin` a point (a vertex, a construction, origin or sketch
  point, a circular edge's center, a sketch circle's center), `z_axis`
  and `x_axis` an edge, an axis, a plane's or flat face's normal, a round
  face's axis, a sketch circle's axis, a curve feature's straight curve
  (`{"feature": "F4"}`) or a point, the direction from `origin` to it
  (a straight edge pointing away from the origin), X turned
  square to Z, either left out for the component's own (a frame of Move
  takes no `y_axis`);

and takes

- `flip_z`, `flip_x` (false by default, left out of the definition): turn
  that axis round after it is found, Y following, so that the frame stays
  right-handed;
- `offset` and `angle` (values or expressions, mm and radians; left out:
  0), as a `coordinate_system` feature's: after the flips, `offset` moves
  the frame's origin along its Z and `angle` turns its X and Y about Z,
  right-handed, on a frame picked whole and on one defined from a point
  and axes alike. Their slots are `transform.from_offset`,
  `transform.from_angle`, `transform.to_offset` and `transform.to_angle`
  (an angle of more than one turn is warned about, as a Rotate's);
- occurrence paths beside its references, as Point to Point's points
  have them: `coordinate_system_occurrence`, `origin_occurrence`,
  `z_axis_occurrence`, `x_axis_occurrence` (absolute, `""` the root),
  left out for geometry of the feature's own component. A reference with
  a path is read in the component the path ends in, where that occurrence
  places it, and taken into the feature's component's coordinates
  through its occurrence on the move's picked paths, as a point of Point
  to Point is; a straight edge still points away from the frame's
  origin. Construction geometry, sketches and coordinate systems a
  reference names must be in the component its path ends in, else the
  move is refused (`CoordinateSystem1 is in Base, not in …`).

The frames follow the geometry they are made of: a body moved onto a
frame on another body's face follows that body's size, and its
occurrence when it is picked through one.

```json
{"type": "move", "bodies": ["F4.b0"],
 "transform": {"type": "frame_to_frame",
   "from": {"origin": {"body": "F4.b0", "vertex": "V{…}"}},
   "to": {"origin": {"body": "F2.b0", "vertex": "V{…}"},
          "z_axis": {"body": "F2.b0", "face": "F2:end(…)"},
          "x_axis": {"body": "F2.b0", "edge": "E{…}"}, "flip_x": true}}}
```

```json
{"type": "move", "bodies": ["F4.b0"],
 "transform": {"type": "frame_to_frame",
   "from": {"origin": {"body": "F4.b0", "vertex": "V{…}"}, "offset": 5},
   "to": {"origin": {"body": "F2.b0", "vertex": "V{…}"}, "origin_occurrence": "O1",
          "z_axis": {"body": "F2.b0", "face": "F2:end(…)"}, "z_axis_occurrence": "O1",
          "angle": "90 deg"}}}
```

Refused when the definition is checked, in words: a frame given both
ways (`the start frame is either a coordinate system or a point with
axes, not both`) or not at all (`the start frame is not given: …`), a
`coordinate_system` with `z_axis` or `x_axis` (`… takes its axes from its
coordinate system: leave its own axes out`), a `coordinate_system` that
is not a frame (an axis, a point, a face: `the target frame: it has no
axes of its own: pick a coordinate system, a joint origin or a
construction plane`; the face [Replace
Component](linked-designs.md#replace-component) marks a frame without a
counterpart with is taken, and the move fails on it until it is given
another), and the checks of a Coordinate System's
references. The feature fails when evaluated with the frame named, for
example `the target frame: the X axis is along the Z axis: pick an X
axis across it`. A preview reports no `motion` for it (nothing to drag).

The occurrence paths are kept as the move's other picked paths are: Copy
and Paste of a component, Make Component and the replacement of a
component follow them, and so does a design they reference
(`referenced_occurrences`). Save as Component fixes a frame reference
outside the saved component where the frame is at the timeline marker:
a `coordinate_system` becomes a fixed plane with its X (`{"origin",
"normal", "x_axis"}`, accepted as a frame for this), its flips folded in,
its offset and angle kept; a frame of a point and axes keeps its
references inside the saved component and fixes only the ones outside
([Save as Component](linked-designs.md#saving-a-component-as-a-design)).

#### Free move by values and its pivot

`free_values` is a free move kept as its distances and angles, so that a
parameter or an expression in them stays and a change of the parameter
moves again (Move/Copy's and Move Face's Free Move give it). `move`,
`move_occurrence` and `move_face` take it.

```json
{"type": "move", "bodies": ["F2.b0"],
 "transform": {"type": "free_values", "x": "dist", "y": 0, "z": "dist / 10",
               "x_angle": 0, "y_angle": 0, "z_angle": "90 deg",
               "pivot": [30, 20, 10]}}
{"type": "move_occurrence", "occurrences": ["O1"],
 "transform": {"type": "free_values", "x": 5, "y": 0, "z": 0,
               "x_angle": 0, "y_angle": 0, "z_angle": "90 deg",
               "pivot": [100, 0, 0], "pivot_kind": "component_origin"}}
{"type": "move", "bodies": ["F2.b0"],
 "transform": {"type": "free_values", "x": 0, "y": 0, "z": 0,
               "x_angle": 0, "y_angle": 0, "z_angle": "90 deg",
               "pivot_kind": "point", "pivot_point": "F3"}}
```

- `x`, `y`, `z` (mm) and `x_angle`, `y_angle`, `z_angle` (radians, or a
  text with a unit) are value slots (`transform.x`, `transform.x_angle`,
  …), each a number, a parameter's name or an expression, registered and
  resolved as `translate_xyz`'s values are.
- The motion is `p -> A R Aᵀ (p - pivot) + pivot + A (x, y, z)` with
  `R = Rz Ry Rx`: turned about X, then Y, then Z (right-handed, about the
  pivot), then moved, as the panel's handles show it.
- `pivot` (optional, the origin when left out) is in the coordinates of
  the feature's component, as a `free` matrix is.
- `pivot_kind`: what the panel's **Pivot** chose, so that Move/Copy's and
  Pose Component's panel opens with it again: `middle` (the default, left
  out when written), `component_origin` or `point`. With `middle` the
  panel writes the middle of what moves, where the feature finds it, as
  `pivot`; with `component_origin` the origin of the first moved
  occurrence where it is placed in the feature's component (for bodies
  the origin of the feature's component).
- With `point`, `pivot_point` is the pivot: a point reference as Point to
  Point's `from` (a vertex, a construction or sketch point, the origin, a
  circular edge for its center), with `pivot_point_occurrence` when it was
  picked in another component's occurrence. The model resolves it where
  the feature finds it, so the move follows the point when it moves;
  `pivot` is not used. Save as Component freezes a point of another
  component as the fixed point there, as it does Point to Point's points.
- `axes` (optional, the rows of a rotation, the identity when left out)
  is written only when the coordinates under the feature are turned:
  Reorient Design and a move of the occurrence into another component
  (`reparent_occurrence`) turn the pivot and the axes and keep the values
  and their parameters, so the motion stays the one they gave.
- Refused in words: `a free move's axes must be a rotation`, `a free
  move about a point needs its pivot point` (`point` without
  `pivot_point`) and `a free move has a pivot point only when it turns
  about a point` (`pivot_point` with another kind).
- A `move_occurrence` of several occurrences by `free_values` is a Move
  by values and cannot be split by `reparent_occurrence`, as
  `translate_xyz` cannot.
- Move Face's Free Move has no Pivot: its panel edits only a free move
  about the middle.

#### Moved feature curves

A `move` takes `curves` beside `bodies`: the uids of earlier features of
its component that make a 3D curve (a Helix Curve, an Intersection
Curve, an Isoparametric Curve, a Blend Curve, a Reference Edges, a
cosmetic weld). The curves are moved by the same transform (any motion)
and are the move's own curve, as a curve feature's: later features take
it as `{"feature": "<move>"}` (a Pipe's path, a projection), its pieces
named `<move>:curve1`, … in the listed curves' order, and the move makes
a curve (a light bulb, the `feature_curves` query). Without `copy`, the
`feature_curves` query does not list a curve the move moved (while the
move is before the marker and evaluates), so the view draws it only
where the move put it; with `copy` both are listed. A feature that names
the original curve takes it where it was. Refused: a feature that makes
no curve (`one of the curves to move is a feature that makes no curve:
…`), a curve listed twice; a curve of another component fails the
feature, as a path of one does.

```json
{"type": "move", "bodies": [], "curves": ["F3"], "copy": true,
 "transform": {"type": "frame_to_frame", "from": {"origin": "origin"},
               "to": {"coordinate_system": "F5", "flip_z": true}}}
```

#### What a move's preview reports

A preview of a `move` or `move_occurrence` whose motion is a `rotate`,
`point_to_point` or `point_to_position` adds `motion`: what the motion
was worked out from, in the feature's component's coordinates:
`{"type": "rotate", "origin": [x, y, z], "direction": [x, y, z]}` (the
axis it turns right-handed about, a unit direction), `{"type":
"point_to_point", "from": [...], "to": [...]}` or `{"type":
"point_to_position", "point": [...]}`; a `free_values` motion about a
picked point reports `{"type": "free_pivot", "pivot": [x, y, z]}` for the
panel's handles. The app's drag of the angle or the position moves the
shown bodies by it without asking the model again, about the same axis
as the result. A `move_face` reports it alike, from the same resolution
of its `transform`, and so does a preview that failed after its motion
was worked out (a motion that moves nothing, faces that cannot follow
it), so that the app's Rotate ring keeps turning about the model's axis.
A `frame_to_frame` motion reports none.

#### Implementation of move

<!-- mcp: internal -->

- `MoveDef`, `MoveSpec` (`FreeValues`, `FrameToFrame`, …), `FreePivot`,
  `MotionBasis::FreePivot`, `MoveFrame`, `frame_to_frame`,
  `free_values_transform`, `free_values_carried`, `placed_plane`,
  `placed_direction` (`core/model/src/features/moves.rs`); `plane_in`,
  `direction_in` (`point_pattern.rs`); the frame of a point and axes
  shared with Coordinate System (`coordinate_system::frame_from`,
  `check_frame`, `frame_of`, `offset_and_turned`, `direction`);
  `FeatureDef::makes_curve`, `Extras::curve`;
  `Document::feature_curves` (`document/datums.rs`); `Document::frame_now`
  and the frozen pivot point (`document/save_component.rs`); the move's
  places in `document/replace_component/picks.rs`; `turn_move`
  (`reorient.rs`); `document/reparent.rs` (`motion`).
- A placed body is `Kernel::move_shape`.
- App: `app/commands/MoveCommands.cpp` (`transformOf`, `loadTransform`,
  `setFreeValues`, `splitFreeMoveRolledBack`), the Move Face summary
  (`MoveFaceText.cpp`, `turn 30 deg about X, translate (50, 0, -2) mm`).
- Tests: `core/model-tests/features-construction` (`move_along_tests`;
  `frame_move_tests.rs`: a body onto a frame on another body following its
  height, a copy, frames as coordinate systems and planes with flips,
  save and reopen, refusals, a Helix Curve moved and copied, a frame on a
  body of another component following its height and its occurrence, a
  coordinate system of another component through its occurrence and
  refused without it, start and target frames with offsets and an angle;
  `free_values_4583_tests.rs`: a 50 mm parameter set to 100 mm, typed
  expressions, angles in the panel's order, a curve and a copy, an
  occurrence in a nested component, Move Face, undo and redo, saved and
  reopened; `free_pivot_4926_tests.rs`: a picked point turns the block
  about it and the move follows the point, the preview's report, saved
  and reopened, a component turned about its origin and moved in one
  move, the refusals), the unit test of `frame_to_frame` in `moves.rs`,
  `a_free_move_by_values_keeps_its_values_when_the_design_turns`
  (`files-designs`), `a_free_move_by_values_goes_whole_with_its_parameters`
  (`assembly`), `core/model-tests/assembly/src/component_tests.rs`
  (`a_move_of_an_occurrence_takes_points_where_their_occurrences_place_them`,
  `a_move_in_a_parent_used_twice_takes_points_through_the_picked_copy`,
  `a_move_with_root_level_points_goes_through_the_parent_it_was_picked_in`,
  `a_move_takes_a_sketch_point_of_another_component_by_its_occurrence`,
  `a_move_without_occurrences_takes_its_points_in_its_component_as_before`),
  `f4_tests::move_face_previews_report_the_axis_they_turn_about`,
  `tools/ui-move-free-parameter-test.sh`, the UI test
  `ui-move-free-pivot` and `tools/ui-scripts/move-frame.mitcad-ui`
  (Target Angle and Target Offset in the panel).

### align

An align moves bodies rigidly so that a point, an axis or a plane of
theirs lands on another; it keeps the geometry, so the alignment follows
edits.

```json
{"type": "align", "bodies": ["F2.b0"],
 "from": {"type": "plane", "plane": {"body": "F2.b0", "face": "F2:start(…)"}},
 "to": {"type": "plane", "plane": "xy"}, "flip": false, "angle": 0}
```

- `bodies`: the bodies to move.
- `from`, `to`: each `{"type": "point", "point": …}`, `{"type": "axis",
  "axis": …}` or `{"type": "plane", "plane": …}`:
  - a point goes onto a point, onto the nearest point of a line, or onto
    a plane along the plane's normal only, so that it does not move
    sideways;
  - an axis goes onto an axis: the direction turns onto the target
    direction and the axis's point onto the target line (circle centres
    meet);
  - a plane goes onto a plane with the normals opposite (faces against
    each other) and the origins together (a face's origin is its middle,
    its axes the face's usual ones).
- `flip` (default false): turns the moved geometry over (directions and
  normals the same way).
- `angle` (radians, optional): turns the bodies about the target axis or
  normal.

An align moves the whole way; to move along one axis only, use a `move`
by `point_to_point` with `along` ([Point to Point along one
axis](#point-to-point-along-one-axis)). Like a move without copy, an
align places the bodies as a location on their own shapes and turns their
own directions with them ([Directions of a moved
body](#directions-of-a-moved-body)).

### scale

A scale makes scaled copies of bodies in their place, about a point.

```json
{"type": "scale", "bodies": ["F2.b0"], "point": "origin",
 "scale": {"type": "uniform", "factor": 2}}
```

- `bodies`: the bodies to scale.
- `point`: the point scaled about (`"origin"`, a vertex, a construction
  point, …).
- `scale`: `{"type": "uniform", "factor"}` or `{"type": "non_uniform",
  "x", "y", "z"}` along the model axes; factors greater than zero.

The names stay. A non-uniform scale keeps planes, B-splines and the
cylinders and cones it scales alike in every direction across their axis,
also those of a modelled thread (a hole along Z scaled by 1.25, 1.25 and 2).
A body with a face it puts out of round gets all its faces as B-splines.

### move_occurrence

A `move_occurrence` moves occurrences of components in their parent:
Move/Copy of components, and Pose Component's result.

```json
{"type": "move_occurrence", "occurrences": ["O2"],
 "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 30}}
```

- `occurrences`: the occurrences to move, children of the feature's
  component.
- `transform`: any motion of a [move](#motions-of-a-move), all of them
  rigid; points and axes may be picked on other components with their
  occurrences ([Points and axes picked in other
  components](#points-and-axes-picked-in-other-components)), a point on a
  moved occurrence where it was before the move.
- `parent_occurrence` (optional): the absolute path of the occurrence of
  the feature's component (the moved occurrences' parent) the points
  were picked through. Root-level points and axes (both points of Point
  to Point picked at the root level) are taken into the feature's
  component through it when none of the motion's paths passes through an
  occurrence of that component. Move/Copy writes it when that component
  is used more than once; a path that does not end in an occurrence of
  the feature's component (moved or deleted since it was written) is not
  used, and the first occurrence is.

```json
{"type": "move_occurrence", "occurrences": ["O3"], "parent_occurrence": "O7",
 "transform": {"type": "point_to_point",
   "from": {"body": "F1.b0", "vertex": "V{…}"}, "from_occurrence": "",
   "to": {"body": "F2.b0", "vertex": "V{…}"}, "to_occurrence": ""}}
```

It is named `Move<n>`, like moves of bodies. A preview of it adds
`placements` and `motion` ([What a move's preview
reports](#what-a-moves-preview-reports)). How a move of occurrences
works with joints, grounded and rigid occurrences, poses and positions
is in [Components and occurrences](assemblies.md#components-and-occurrences)
and [Joints](assemblies.md#joints).

### combine

Joins, cuts or intersects a target body with tool bodies (`Combine<n>`).

```json
{"type": "combine", "target": "F2.b0", "tools": ["F4.b0"], "operation": "join",
 "keep_tools": false, "new_component": false}
```

- `target`: the body joined, cut or intersected, a body of the combine's
  component. Left out only by a cut with `cut_scope`, which takes its
  targets there.
- `tools`: the tool bodies, each a plain body id or `{"body", "occurrence",
  "context"}` for a body of another component where an occurrence shows it
  ([Tools in other components](#tools-in-other-components)).
- `operation`: `join`, `cut` or `intersect`.
- `keep_tools` (default false): the tools stay; otherwise the combine
  removes them.
- `new_component` (default false): the target goes into a new component.
- `tool_links`: the links of tools written as plain ids that lie in other
  components, by tool (files of earlier versions and imports write this
  form).
- `one_body` (a join only; default false): the union stays the target's
  one body, its pieces that do not touch separate solids in it.
- `clearance` (a cut only; mm, a value): the tools cut as copies grown by
  it on every side ([A Combine cut's clearance](#a-combine-cuts-clearance)).
- `cut_scope` (a cut only): in place of `target`, the occurrences and
  bodies it cuts across the components of an assembly ([A Combine Cut
  across the components of an assembly](#a-combine-cut-across-the-components-of-an-assembly)).
- `sheet_walls` (a cut only): `square` or `cutter`, the walls a cut leaves
  in sheet metal, as an Extrude cut's ([extrude](#extrude)); left out, the
  tools' own walls.
- `keep_appearances` (default false; the panel's Keep Appearances): the
  faces the tools leave in the result show the tools' appearances, whether
  the tools stay or go ([Faces keeping tool
  appearances](#faces-keeping-tool-appearances)); left out, the
  result shows the target's appearance alone, as before.

What each operation gives:

- **`join`** gives the target the union, one body per disconnected piece
  of it: bodies that overlap or touch at a face (within the document's
  join tolerance, [Join tolerance of imported
  designs](#join-tolerance-of-imported-designs)) fuse into one solid;
  solids that touch only along an edge or at a point stay pieces of their
  own, as a feature's join leaves them. A join of bodies that all stay
  apart gives each a body, one that fuses some and not others one body per
  connected group. The piece holding the target keeps the target's id and
  name: of the pieces whose box holds the target's, the one with the most
  faces named as the target's (the first such piece when none is left, a
  target inside a tool), also when an edit moves that piece away from
  where it was remembered. The other pieces are bodies of the combine
  (`<combine>.b0`, …), named and kept after upstream edits as a cut's
  pieces are ([Body ids of a split's pieces](#body-ids-of-a-splits-pieces)).
  A tool that stays apart is a piece body of the result, not the kept tool
  itself: with `keep_tools` the tool stays beside its piece. The pieces are
  the union's solids where the kernel counts several and they hold all its
  faces; a union with surface faces beside its solids, and a kernel that
  cannot count solids, keep one body. With `one_body` (every importer's
  join sets it: the `.f3d` and `.ipt` replay, FCStd, IFC and SolidCraft,
  whose files store a join of bodies that do not touch as one body) the
  union stays the target's one body. The Combine panel writes no
  `one_body`: editing such a combine there makes its join give a body per
  piece.
- **`cut`** removes the tools' union. The first piece in geometric order
  keeps the target's id and the others become bodies of the combine; a
  piece with less than a millionth of the volume of the largest stays in
  that piece's body as a lump, as with an extrusion's cut; after an
  upstream edit the pieces keep their ids ([Body ids of a split's
  pieces](#body-ids-of-a-splits-pieces)). A cut whose tools cover the
  whole target leaves no piece and takes the target out of the design (only
  where the tools enclose it: [How joins and cuts are
  checked](#how-joins-and-cuts-are-checked)).
- **`intersect`** keeps the common volume as the target; it fails when
  there is none (`the target and the tool bodies do not intersect`, also
  for bodies that only touch). A surface body has no volume to share: where
  the target is one, or every tool is, the error's message names it (`Body1
  is a surface body, which has no volume; Intersect needs solid bodies that
  overlap: pick a solid body instead, or make this one solid with Thicken
  first`; several are listed), with its box as the place, whether or not
  the bodies meet; `error` has the ids instead (`the intersection of target
  F6.b0 and tools F2.b0 has no solid: Intersect needs solid bodies that
  overlap, and surface bodies have no volume (F2.b0)`). A surface body
  beside a solid tool is not named: the solid may meet the target. A target
  lying wholly inside the tools is the intersection as it is, with its face
  names.

- Faces keep their names through the boolean; tools are removed unless
  `keep_tools` (a consumed tool leaves its own component, once however
  many occurrences it was a tool in).
- A join, cut or intersection of bodies with material whose result (or
  the union of its tools) holds no solid fails (`the join of 257 bodies
  gave an empty result`, `the union of the 3 tool bodies gave an empty
  result`), keeping the target and the tools. Every failing combine keeps
  them: a feature that fails stores nothing.
- A `join` whose target and tools (of its own component) are all valid
  sheet metal bodies merges them into one sheet where they meet as a sheet
  and its mirror image or copy, and stays one body ([Mirrors and patterns
  of sheet metal bodies](#patterns)).
- A combine that leaves the solid geometry as it was says so with a remark
  ([A Combine that leaves the solid geometry
  unchanged](#a-combine-that-leaves-the-solid-geometry-unchanged)).
- Refused: no target (`no target body selected`), no tools (`no tool
  bodies selected`), a body both target and tool (`body F2.b0 is both the
  target and a tool`), a tool listed twice in the same place (`body F2.b0
  in O1 is listed more than once`), a `tool_links` entry for a body that is
  not a plain-id tool (`body F2.b0 is linked but not a tool`), a
  `clearance` on another operation than a cut, `sheet_walls` on another
  operation than a cut (`only a cut chooses the walls it leaves in sheet
  metal`), and a mesh body as target or tool (`body F5.b0 (from Base1) is a
  mesh body (triangles without surfaces), which Combine cannot use; it
  works on solid and surface bodies`, [Mesh bodies in surface
  operations](import-export.md#mesh-bodies-in-surface-operations)).

#### Tools in other components

The target is a body of the combine's component; a tool may be a body of
another component where an occurrence shows it, a tool entry
`{"body": …, "occurrence": …}` instead of an id:

```json
{"type": "combine", "target": "F7.b0", "operation": "cut", "keep_tools": true,
 "tools": [{"body": "F2.b0", "occurrence": "O1", "context": "O2"},
           {"body": "F2.b0", "occurrence": "O3", "context": "O2"}]}
```

`occurrence` is the occurrence path to the tool's component, `context`
the one to the combine's (default: its first path); the model keeps them
as an `OccurrenceLink` ([Geometry of other
components](sketch-projections.md#geometry-of-other-components)), `source`
and `target`. The tool is read there and moved into the combine's
coordinates by the occurrences' placements at the combine's point of the
timeline, so the combine follows when either occurrence moves. A body is a
tool once per occurrence: two occurrences of one component (two screws of
one component) are two tools, each cutting (joining, intersecting) where it
is and each following its own occurrence; the occurrences not listed do
nothing. The same body in the same occurrence twice is refused. The target
stays a body of the combine's component: a cut changes that component's
definition, so every occurrence of it shows the cut. The pieces of a join
with such tools are bodies of the combine's component.

A plain id is a body of the combine's own component, or a body of another
component whose link `tool_links` holds (files of earlier versions and
imports write this form; it is saved and read as written):

```json
{"type": "combine", "target": "F7.b0", "tools": ["F2.b0"], "operation": "cut",
 "keep_tools": true, "tool_links": {"F2.b0": {"source": "O1", "target": "O2"}}}
```

A tool of another component without an occurrence or a link fails the
combine (`body F2.b0 (from Extrude1) belongs to A; …`). Paste New, moves
into components and occurrences moved into others carry both forms' links.

#### A Combine that leaves the solid geometry unchanged

A `combine` that succeeds but leaves the solid geometry as it was says so
with a remark (information, see [Notices](core.md#notices)): in a
preview's `remarks` and its `info` notices, and in the result of the
`add_feature` or `edit_feature` that adds or edits it (`remarks`, and an
`info` notice with the combine's uid as its `target`). It is no warning:
the feature's `status` stays `ok`, its `level` null, and neither
`recompute` nor the timeline repeats it. The result and `keep_tools` are
as for any combine.

| Operation | When | Remark |
|---|---|---|
| `join` | every body holds solids and the union holds as many as they do together (no two fused; bodies within the document's join tolerance fuse), and, where the kernel measures, its volume is theirs together within the tolerance below | "The bodies do not touch, so the join changes no geometry: they stay separate bodies." (each a body of its own); with `one_body`: "The bodies do not touch, so the join changes no geometry: the separate solids are now in one body." |
| `cut` | the kernel's cut left the target untouched (no piece changed its volume: tools beside the target, or touching its face only) | "The tools remove no material, so the target body is unchanged." With `keep_tools` false: "The tools remove no material, so the target body is unchanged; the tool bodies are removed as Keep Tools is off." |
| `intersect` | the common volume has the target's box and solid count and its volume within the tolerance (a target lying wholly inside the tools) | "The target body lies wholly inside the tools, so it is unchanged." With `keep_tools` false: "…; the tool bodies are removed as Keep Tools is off." |

- An overlapping join and a cut or an intersection that changes the
  target say nothing. A join that fuses some of its bodies and leaves
  tool bodies apart says which ([Tool bodies a join leaves
  apart](#tool-bodies-a-join-leaves-apart)). An intersection the tools miss fails (`the target and the tool
  bodies do not intersect`).
- An equal volume alone is no proof of an unchanged join (a tool inside
  the target unites to the target's volume, but to one solid): the
  solids' count decides, and a kernel that cannot count solids says
  nothing.
- The tolerance: a volume difference under 1e-6 mm (or the document's
  join tolerance where larger) times the surface area counts as none.
- A cut's and an intersection's remark has the target's box as its place
  (`{"kind": "box"}`), painted while the pointer is over the message.
- The application shows the remarks of an `add_feature` or `edit_feature`
  result in the message area as information when the command applies
  (from a command panel when it closes, in place of "Done."), and logs
  `Feature remark: …`. This holds for every feature's remarks (a Fillet's
  short tangent chain, a Cell Grid's summary).

#### A Combine cut's clearance

A combine whose operation is `cut` may take a `clearance` (mm, a value):

```json
{"type": "combine", "target": "F1.b0", "tools": ["F2.b0"], "operation": "cut",
 "keep_tools": true, "clearance": 0.15}
```

The cut then uses temporary copies of the tools grown by the clearance on
every side (each face moved along its normal out of the material, the
faces beside it extended along their own surfaces, so the edges stay
sharp; each solid of a tool on its own), each where the tool is read (in
its occurrence, moved into the combine's coordinates first): a 10 mm pin
with a 0.15 mm clearance cuts a 10.3 mm cavity whose end lies 0.15 mm past
the pin's. The tools themselves do not change: with `keep_tools` they stay
as they are, without it they are removed. The cavity's faces keep the
names of the tool faces they come from. Left out or 0, the tools cut as
they are. Refused in words: a `clearance` on a `join` or an `intersect`
(`a clearance applies only when the operation is Cut`), a negative one
(`the clearance must not be negative`, also when a parameter change brings
it in), and a tool without a solid (`a clearance needs solid tool bodies:
a surface body cannot be grown`); a tool the kernel cannot grow fails the
combine (`a tool body cannot be grown by the clearance: …` with the
kernel's reason), the target and the tools as they were. Preview,
`add_feature`, `edit_feature` and recompute work alike. The Combine
panel's **Clearance** writes it (app/COMMANDS.md, *Combine*).

#### A Combine Cut across the components of an assembly

A `combine` with the operation `cut` may take `cut_scope` in place of
`target`: the occurrences it cuts, chosen as an Extrude cut's are (the
`extrude`'s `cut_scope`, [Assembly scope for Extrude
Cut](#extrude), and [Assembly cuts](assemblies.md#assembly-cuts)), with its tools (one or
more solid bodies, united) as the one cutter:

```json
{"type": "combine", "tools": ["F7.b0"], "operation": "cut",
 "sheet_walls": "square",
 "cut_scope": {"context": {"component": "C0", "occurrence": ""},
   "targets": {"type": "explicit", "included": [
     {"component": "C1", "occurrence": "O1"},
     {"component": "C2", "occurrence": "O2"},
     {"component": "C0", "occurrence": ""}]}}}
```

- **Where each target is cut.** Each occurrence is cut in its own
  coordinates, the tools moved there: a component placed once in its
  definition; a linked component or one placed more than once machined at
  that occurrence only, its design and other occurrences as they are
  (`frames` kept, as an Extrude's); the Combine's own component (the
  context) in its definition. The tool bodies are no targets of their own
  cut; Keep Tools, the tools of other components (`{"body", "occurrence",
  "context"}`) and `clearance` are as a one-body combine's. The preview's
  `cut_targets` are the Affected components, as an Extrude cut's. A weld's
  solid bead (a body of the weld's component) is cut as any body; a
  cosmetic bead has none.
- **Refused, in words:** a scope on a join or an intersection (`only a cut
  takes its targets across the components of an assembly`), a scope
  beside a `target` (`a cut across the components of an assembly takes its
  targets from its scope, not a target body`), a scope with
  `new_component` (`a cut across the components of an assembly cuts them
  where they are, so it makes no new component`), and neither `target` nor
  scope (`no target body selected`); the scope's own refusals are an
  Extrude's.
- **`sheet_walls`** (any combine cut, with or without a scope; refused on
  another operation): `square` or `cutter`, as an Extrude cut's. The
  sheet-domain adapter re-derives each sheet the cut reaches in its own
  component's coordinates (a sheet of another component than the
  Combine's, read there; a piece machined at an occurrence from the body
  it cut there, its sheet valid when re-derived), so `square` makes each
  sheet's walls square to its own faces and keeps its Flat Pattern. A
  combine cut without `sheet_walls` that leaves a sheet body with no valid
  sheet warns as an Extrude cut does ([The warning of a cut saved before
  Sheet Walls](sheet-metal.md#sheet-walls-of-cuts-by-other-features)).
- **What the tools' own walls cut, said before it is made.** With
  `square`, a row of `cut_targets` whose bodies the cut cannot make square
  has `walls`: "Not sheet metal: the tool's own walls are cut." (a body
  without a sheet: a solid, a bead, an imported body without sheet
  regions), "No longer sheet metal, so its walls cannot be made square to
  the sheet: the tool's own walls are cut." (a sheet an earlier change
  invalidated, a fused weldment; the feature then warns "a target the cut
  reaches is no longer sheet metal: an earlier change, such as fusing its
  parts into one body, took away the sheet regions and thickness its walls
  are made square to, so the tool's own walls are cut there"), "Its walls
  cannot be made square to the sheet: the tool's own walls are cut." (a
  sheet whose rebuild the adapter refuses, its reason in the warning).

##### A Combine Cut of Target Bodies picked one by one

An explicit `cut_scope` may name the bodies it cuts: `bodies`, beside
`included`, each `{"component", "occurrence", "body"}` where it was
picked. Of the included occurrences only these bodies are cut, so one
cutter (one or more tools, united; a closed Form, a loft, a sweep, an
imported solid) cuts several bodies at once: folded sheets at any angle
and ordinary solids, in one component or in several occurrences:

```json
{"type": "combine", "tools": ["F9.b0"], "operation": "cut",
 "sheet_walls": "square",
 "cut_scope": {"context": {"component": "C0", "occurrence": ""},
   "targets": {"type": "explicit",
     "included": [{"component": "C1", "occurrence": "O1"},
                  {"component": "C3", "occurrence": "O3"},
                  {"component": "C0", "occurrence": ""}],
     "bodies": [{"component": "C1", "occurrence": "O1", "body": "F3.b0"},
                {"component": "C3", "occurrence": "O3", "body": "F8.b0"},
                {"component": "C0", "occurrence": "", "body": "F5.b0"}]}}}
```

- **Where each body is cut** is as for the scope's components: a body of a
  component placed once in its definition, one of a linked component or of
  a component placed more than once at the picked occurrence only
  (machined; its other occurrences and its design stay as they are), a
  body of the Combine's own component in its definition at the context
  occurrence (its bodies are named there). A body the tools reach that is
  not named, the tool bodies and every other occurrence keep their
  geometry. On a machined occurrence a named definition body stands for
  the pieces an earlier assembly cut shows in its place.
- **Walls.** `sheet_walls` as for any Combine cut: with `square` each
  sheet's walls are square to its own faces and it keeps its Flat Pattern;
  a body that is no sheet metal gets the ordinary Boolean cut in either
  mode.
- **A body the tools miss** is left as it is and said, as a one-body
  Combine's unchanged target is (a remark, not a failure): "The tools
  remove no material from one of the target bodies, so it is unchanged."
  (some of them / all of them, in the same words).
- **A failing target fails the whole cut** before anything changes: the
  preview's `cut_targets` row of its occurrence is not eligible and gives
  the reason, and no other target is cut. A named body that is gone fails
  it: "A target body is no longer there: an earlier change removed it or
  moved it to another component. Pick the target bodies again."; a mesh
  body with its refusal. The cut's error names the failing target's
  occurrence first, as its row does: "Root / Bracket:1: A target body is
  no longer there: …", so that a panel without the rows (Combine's Target
  Bodies) still says which target it is.
- **Refused, in words:** a body named twice (`a target body is listed more
  than once`), one whose occurrence is not in `included` (`a target body
  lies in a component the cut does not include`), one also in
  `excluded_bodies` (`a target body is also left out of the cut`), and a
  tool among them (`a body cannot be both a target body and a tool body`).
- **Kept** through saving and opening, copies (the bodies mapped as the
  excluded ones are), Save Component as Design (with their occurrences)
  and moves of occurrences and features. An Extrude, a Revolve or a Hole
  may take `bodies` too; their panels do not write it.

#### A Join names the bodies its union lost

A Combine Join whose union fails because it lost a body ([A union holds
every body it joins](#a-union-holds-every-body-it-joins)) names those
bodies as the browser does, what they could not be joined to (the target,
or where the target was lost, the tool or "the tool bodies"), and what to
do:

```text
Body57 could not be joined to Hemi_BOTTOM: the joined body would leave it out, as can happen where their faces touch or lie exactly on each other; move it by a small amount
```

With several tools it adds `or join it in a separate Combine`; several
lost bodies read `Body2 and Body3 could not be joined to …: the joined body
would leave them out, …; move them by a small amount or join them in a
separate Combine`. A body without a name yet reads "a tool body" or "the
target body". The panel and the timeline show that message; the pointer
over it paints the points inside the lost bodies (the kernel's error gives
a point inside each lost input as its places). The error's detail (agents,
the log) names the bodies by their ids and keeps the kernel's text: `the
union of target F2.b0 and tools F3.b0, F4.b0 lost F4.b0: …`. A failure
that lists no body (a union that came out empty, or only held less volume
than its largest body) is the kernel's message. The target keeps its shape
and the tools stay. The names are read from the design's body names when
the feature is evaluated; a rename does not evaluate it again, so the
message shows the new name after the next recompute of the Join.

#### Unions of many bodies

A union of several bodies (a Combine's join, a pattern's or a mirror's
`combine`):

- **Groups.** The bodies are grouped by their boxes: bodies whose boxes
  meet, directly or through others, are one group; each group of several
  is united on its own, the groups beside each other, and the groups'
  results go into the body without a boolean.
- **Near misses.** Before a union of 8 or more bodies whose boxes meet,
  the bodies are looked at pair by pair for near misses: a vertex of one
  lying near a face of the other but not on it (farther than their
  tolerances together, at most 1e-3 mm). Those pairs, and the bodies
  linked to them that way, are united first, with the fuzzy value below
  where their exact union is wrong, and the union of all is then made
  once.
- **A wrong union** is one that lost material (no solid where its bodies
  have some, or less volume than the largest of them), whose pieces the
  geometry kernel left unused (edges of a face it could not rebuild, faces
  it could not make a solid of) or where parts of one body came to meet,
  whatever the join tolerance. The bodies whose boxes reach those places
  are united first, each such place with the smallest fuzzy value from
  1e-4 mm up to 1e-3 mm (or the join tolerance) that gives a sound union,
  and the union of all is made again with those in their places. Where
  nothing gives a sound union, a union that lost material fails (`the
  union of the shapes gave an empty result`, `the union lost material of
  the shapes it joins`) and one that only left pieces unused stands as it
  is. A feature's join of targets the tool touches that gives no solid is
  retried the same way and fails when it stays empty (`the join gave an
  empty result`).
- **A Combine's cut or intersection** whose result the kernel left pieces
  of unused is made again the same way, with the smallest fuzzy value from
  1e-4 mm up to 1e-3 mm (or the join tolerance) that leaves nothing unused;
  where none does, the exact result stands.

##### A union holds every body it joins

Every union a union of bodies would return (the exact one and each fuzzy
one) is checked to hold each of its bodies, whether the geometry kernel
warned or not: a point inside each solid of each body (halfway along the
inward normal of one of its faces to where the line leaves it; the two
deepest of a few such points) must lie in or on the union. A body of which
both points lie outside is missing, and the union is wrong. The check of
the volume against the largest body applies too.

- A wrong union whose bodies include some that lie wholly inside another
  body is first made again without them, exactly: they add nothing to the
  union. A body counts as inside another when its box lies in the other's
  (1e-3 mm around) and the kernel's solid classifier puts its inside
  points, its vertices, points along its edges and points across its faces
  all in or on the other (within 1e-6 mm), not by a boolean's volume. That
  union is taken only where it holds every body, those left out too.
- Otherwise the bodies it holds and the bodies it misses are united each
  on their own (each union checked and mended the same way) and the two
  together, exactly; a union of two that still misses one tries the fuzzy
  values from 1e-4 mm up to 1e-3 mm (or the join tolerance).
- Where the union made without the bodies lying inside others fails too,
  its reason is the reason the union fails (`the union produced an
  invalid shape`, `the union lost material of the shapes it joins`): that
  union is the union of all. The mends after it are still tried and taken
  where one gives a sound union, but their own failure is not reported.
  Combine then fails with a message naming the bodies the union lost ([A
  Join names the bodies its union lost](#a-join-names-the-bodies-its-union-lost)),
  keeping the target and the tools.

Three more checks find what the two points miss:

- **A body left out beside a wall**. The two deepest points of a pipe that
  runs along a thin wall lie on the pipe's axis, which can lie on the wall's
  own face: the wall alone holds them. So points a little below each body's
  faces, all round it, are asked too: a body with at least two such points
  that lie in none of the other bodies, none of them in the union, is
  missing.
- **A part of a body lost**. A union that loses one of twelve
  ribs joined to a rail, or all of a rib but its stub in the rail, still holds
  the points above. So points below the faces that the union changed are asked
  too, at least four of each such face: a union holds every point inside each
  of its bodies, and a body with two such points farther than 0.001 mm from
  the union (or the fuzzy value, or twice the body's own tolerance, where that
  is more) counts as one the union misses. The union with its faces merged is
  asked the same, and where only that one lost a part the union as made is
  taken.
- **Bodies left apart though they overlap**. Two solids of the union that
  hold material in common (a ball inside both, [How joins and cuts are
  checked](#how-joins-and-cuts-are-checked)) and are of different bodies make
  it wrong. Where no fuzzy value mends it, Combine fails and names the
  bodies: `Body2 could not be joined to Body1: no joined body could be made
  of them, …`.

A union also has no face inside itself. Where the exact one has an edge of
other than two faces, or a face twice, the points right beside those faces
(1e-5 to 1e-3 mm from them) are asked: a face with material of the joined
bodies on both sides bounds nothing. Such faces are taken away, and all others
stay as they are; where what is left is closed and valid, that is the union.
Where it is not, the union is wrong: it is made again with the fuzzy values
from 1e-4 mm up to 1e-3 mm (or the join tolerance), each checked the same way,
and where none gives a sound union, the exact one stands as made. Bodies that
touch along an edge have such an edge too, but no material on both sides of a
face, and their union is right. So is that of bodies whose faces are tangent
along a line: the kernel may keep the band where they are nearer than its
tolerance as a face they share, but a slit opens on both sides beside it, and
the band is no face inside the union. No fuzzy value is tried for it, which
would close the slits and join the bodies.

##### A join that does not reach as far as its bodies

A join of a tool with the bodies it touches (a Combine's join, a mirror's
or a pattern's `combine`, a feature's Join operation) must reach at least
as far as each body it merges in every direction: a body's farthest point
lies on the union's boundary or inside another body that reaches farther.
A merged piece whose box falls short of the tool's or a merged body's by
more than 0.01 mm (or four times the join tolerance), first by the boxes
the kernel keeps and then by tight boxes, has left part of a body out, and
the join fails with `the join leaves out part of a body it joins: the
geometry kernel's union does not reach as far as the body (where their
faces meet tangentially, the kernel may not find where they cross)`. The
feature fails with that message in the panel and the timeline; nothing is
retried with a tolerance.

##### Faces on one surface merged

The unions of Combine Join, of a pattern's or a mirror's copies joined to
each other, and of a cut's or intersection's tools merge faces as a
boolean operation does: faces on one plane, cylinder, cone, sphere or
torus within 1e-6 mm and 1e-9 rad (two planes where each face lies
within 1e-6 mm of the other's plane over the face, whatever the small
angle between them; the sides of two different sketch curves also within
1e-9 rad, so the sides of two lines a sketch draws at a hair's angle stay
two faces), facing the same way and meeting along
an edge, become one face holding all their names, so a pick of any of
them still finds it, and no line is left across a flat face where two
bodies were joined. Only the groups that hold a face the union made or
changed are joined; a group whose joined face would not be valid stays
apart (the result's shape carries an information saying so, which Combine
and Mirror do not show). Real creases, steps and gaps stay; a step closed
by a vertex of a large tolerance (as an Offset Face can leave) keeps the
faces apart.

#### Joins that lose volume

A union never holds less than the bodies it joins, so a join of a
feature's tool whose result holds less volume than a target it merged (by
more than a millionth of the target's box, measured on the faces the two
do not share) is wrong, with or without a join tolerance: it is tried
again with the smallest fuzzy value from 1e-5 mm (up to the join
tolerance where the design has one) whose result merges every target and
loses none. Where none does, the exact result stands. A join that holds
its targets is the exact one.

#### Join tolerance of imported designs

A design the `.f3d` import makes (`import_f3d`) has a join tolerance: the
import's geometric tolerance (`geometric_tolerance`, default 0.01 mm). The
bodies it keeps match the file's within that tolerance, so a tool the file
joins to a body can miss the replay's body by a few micrometres, touch it
only along an edge, or meet it on a face so nearly coincident that the
exact join's result is invalid. A design the `.rvt` import makes
(`import_rvt`) has one too, the default geometric tolerance (0.01 mm): its
rebuilt elements meet in the faces the file keeps of them, which can lie
on each other only within a micrometre. The design file keeps it as
`"join_tolerance"` (mm; left out without one), so a saved import
recomputes the same; a design made in MitCad has none and its joins are
exact.

A copy keeps it: the tolerance goes with the component. When
a design is inserted as a copy (`insert_component` with `"link": false`,
from a file or a library, whole or its chosen `parts`) into a design with
another tolerance or none, the component it becomes and each component in
it have the inserted design's as their own, also a component that has
features of its own and no join. The features of such a component use it,
those added to it later too; the features of the design's other components
use the design's, so they stay exact in a design made in MitCad. An exact
design copied into one with a tolerance stays exact in the same way. In
the design file it is the component's `"join_tolerance"` (mm; 0 for exact
joins in a design that has a tolerance; left out where the component
follows the design). What is made of such a component keeps it: a
component pasted new, made unique, made by one of its features or by
moving its features into a new component; saved as a design of its own,
the component's tolerance is that design's. A feature moved into a
component that is already there takes that component's, and the move is
refused when the feature would fail there. A part converted to features
in a component that has other features keeps the tolerance of those.

With a join tolerance, the joins of the features that apply a tool
(extrusions, revolutions, sweeps, lofts, base features, primitives and
patterns) are widened only where the exact join fails:

- a tool that touches no target joins the targets within the tolerance;
- a tool solid the exact join leaves on its own beside a target within
  the tolerance is merged with it;
- a join whose result is invalid is tried again;
- a join that builds no solid of the targets, or leaves faces unused or
  loose beside its solids (a tool against a stored body's rounded wall),
  is tried again, and a fuzzy value is taken only where it builds solids
  of the targets with every face;
- a join that leaves more edges shorter than 1e-5 mm than its operands
  had (two vertices a micrometre apart kept apart, as where a sketch's
  tangent point is found a micrometre along a wall) is tried again until
  it leaves no more;
- a join where a face of the tool touches a face of a target along a line
  (a plane and a cylinder whose axis runs parallel to it, or two cylinders
  with parallel axes), the two more than their tolerances but no more than
  the join tolerance apart or overlapping there, is tried again with a
  fuzzy value from that gap on and taken where it has fewer faces: the
  exact join keeps the band between two section lines as faces of their
  own (a sweep's end cap on a plane tangent to a rod whose top lay 5.9 µm
  above the plane kept a strip of the cap 0.0195 mm wide);
- a join that leaves more planar faces narrower than 1e-5 mm (twice their
  area over their boundary's length) than its operands had is tried again
  until it leaves no more, and a fuzzy value is taken only where it loses
  no face or volume and still holds every target with the tool: the
  exact join keeps what lies outside the target of a tool's cap whose
  edge runs a few nanometres outside the target's face it lies on (a
  shell extruded from a sketch on a band's end face, its outer arc
  projected 0.69 nm wider than the band's circle, kept a half ring of its
  start face that wide along the band's rim, which the view could not
  mesh);
- a join that keeps two planar faces on each other inside the body, one
  along the tool, their outward normals opposite and their planes no more
  than 1e-5 mm apart across the face (their angle times its size counts,
  so a plane tilted by a sketch's noise is one of them; a point inside a
  narrow ring face is looked for just inside its edges), is tried again
  with a fuzzy value up to 1e-4 mm and taken where it has as many solids
  and no such faces (an extrusion started on a wall kept its start face
  and the whole wall 3.9e-7 mm apart inside the joined body); faces that
  only come near each other, such as a groove a design keeps beside a
  chord, are left as they are.

Each takes the smallest fuzzy value that works (1e-5 mm, then 3 and 10
times each power of ten up to the tolerance). A join that works exactly is
the exact one, and tools farther away stay apart.

The cuts of those features are widened alike where the exact cut fails: a
cut of a body that gives an error, an invalid result, a result whose
solids could not be built with all their faces, or one with pieces of the
tool left inside it (where the section edges of neighbouring faces of a
body kept within the tolerance end micrometres apart and the tool lies on
a face of the body) is tried again with the smallest fuzzy value, as
above, that gives a valid result of all its faces. A Combine's join in
such a design is widened alike: a union whose result is invalid is tried
again with the smallest fuzzy value that gives a valid one. A cut or union
that works exactly is the exact one.

#### How joins and cuts are checked

These checks apply to every feature's join, cut and intersection (a
Combine's, an extrusion's, a pattern's, a mirror's), in every design:

- **A tiny real cut is a cut.** A Cut changes its target when the faces it
  added or modified leave the target's boundary, however little material
  it removes: a point of a face of the result that is not the target's
  lies off the target's faces, or a point of a face the target lost lies
  off the result's faces, by more than 0.000001 mm (and the fuzzy value
  the operation ran with and the faces' tolerances). A volume that changed
  by more than a billionth of the body decides at once. A box cutting a
  cap 0.00025 mm high off a sphere 1000 mm across cuts it, as does a pin
  0.002 mm deep in a body of 50 mm. A tool that only touches the target (a
  face on a face) or misses it inside its box leaves it alone (an
  extrusion's cut is then refused, `the box does not cut into any
  participant body`).
- **Overlapping bodies the kernel leaves whole.** A Cut that removes
  nothing from its target, or an Intersect that keeps nothing of it, is
  checked when both bodies are solids: when a ball fits inside both, its
  volume more than the billionth of the target's box that a cut must
  remove to change the target (found from a point of one body's faces
  inside the other, measured to both bodies' faces; the points are tried
  where the other body's box is: on a planar face the part of its
  parameters whose points can lie in that box, on a cylinder the part
  along its axis), the bodies hold material in common and the result is
  wrong; a tool dipping micrometres into a face is not such a case. The
  operation is made again with the smallest fuzzy value from 0.0001 mm to
  0.001 mm that changes the target without leaving pieces unused or losing
  a section; where none does, it fails with `the cut removes nothing
  though the bodies overlap: the geometry kernel did not find where their
  faces cross; move, turn or resize the cutting shape a little and try
  again` (an intersection: `the intersection is empty though the bodies
  overlap: the geometry kernel did not find where their faces cross; move,
  turn or resize one of the bodies a little and try again`). A Combine
  fails before it changes a body: the target and its tools stay, whatever
  Keep Tools says. Bodies that only touch or lie apart are left alone, and
  a cut within an import's join tolerance keeps its own retries.
- **A join holds its tool, and leaves no overlap**. The pieces
  of a join are looked at as a union: two of them that hold material in
  common (the ball inside both, as above) were left apart by a kernel that
  did not find where their faces cross, and a solid of the tool of which no
  piece holds a point (points a little below its faces all round, at least
  two that lie in none of the targets) was left out. So was a part of such a
  solid where two of the points below its faces lie in no piece and no target,
  and farther from them than the largest fuzzy value tried (all of a pipe but
  its stub in the wall). In each case the join is
  made again, first exactly with every long B-spline face (more than eight
  times as long as wide: a spring's side over all its turns) in short parts near
  the other body, where the kernel had looked for the crossing at too few points
  of it; the merge after the join makes them one face again. Else it is made
  with the smallest fuzzy value from 0.0001 mm to 0.001 mm (or the
  join tolerance) whose pieces have neither fault, lose no volume, reach or
  section and leave nothing unused. Where none does, the feature fails and
  changes no body: `the join leaves the bodies apart though they overlap:
  the geometry kernel did not find where their faces cross; move, turn or
  resize the joined shape a little and try again`, or `the join leaves out a
  part of the joined shape: the geometry kernel did not find where its faces
  meet the body's; move, turn or resize the joined shape a little and try
  again`. So the warning of [a part that became a body of its
  own](#extrudes-operations) is only given for one that touches the bodies
  at most along an edge or at a point, or lies away from them. A Combine's
  join is checked the same way ([A union holds every body it
  joins](#a-union-holds-every-body-it-joins)).
- **A cut that leaves nothing of a body** is taken as the body cut away
  completely only where the tool encloses the body: its volume no larger
  than the tool's and a point inside each of its solids inside the tool.
  Otherwise it fails with `the cut leaves nothing of a body that the tool
  does not enclose: the geometry kernel lost the body's faces where the
  tool meets them`, and the body stays as it was.
- **A cut parts a body only along its tool.** When a cut leaves several
  bodies of one and one of them does not touch the tool, the result is
  wrong: it fails with `the cut takes the body apart where the cutting
  shape does not reach: the geometry kernel lost faces that hold the body
  together; move, turn or resize the cutting shape a little and try again`,
  and the body stays as it was. Parts of a body that met only along an edge
  or at a point before the cut may come apart.
- **A join far from the origin.** A join of bodies more than 10 m from the
  origin that would be refused is made once more with the same bodies moved to
  the origin, where the kernel's coordinates are finer, and moved back. It is
  checked in the same way; where it fails there too, the first refusal is
  reported.
- **A body inside another goes into it.** A join of two bodies of which one
  lies wholly inside the other is the outer body alone, also where the inner
  one comes as near to the outer one's side as you like, or touches it from
  inside. Where the kernel keeps both, or its union does not reach as far as
  they do, whether one lies in the other is asked of the bodies themselves: a
  point classifier must put points inside the inner one, its vertices and
  points along its edges and across its faces all in or on the outer one
  (within 1e-6 mm), and no vertex of the outer one and no point asked along its
  edges and across its faces may lie inside the inner one (deeper than 1e-6 mm
  and the tolerance of that vertex, edge or face). A bore, a pocket or a
  hollow of the outer body that runs into the inner one is filled there by
  the join, so the outer body as it was is not the result: the kernel's join
  is taken where it passes the checks above, else the join fails and says so.
  A piece of a join of several bodies that lies inside
  another piece goes into that one the same way. Of a tool of several bodies
  those that lie wholly inside a target may be left out of the join: the target
  holds them, and the others are joined to it. Nothing is varied for this,
  and bodies that do not lie in one another are joined as before.
- **A thin wall or ring that a cut leaves stays**, down to the distance
  within which two shapes touch (0.000001 mm and the tolerances of the
  wall's two faces, together 0.0000012 mm for bodies made in MitCad): a
  floor 0.00002 mm thick under a hole, or the ring a bore of radius 9.999
  leaves of a ball of radius 10. Two faces nearer than that are a wall of no
  thickness, such as the skin a tool leaves whose face lies 0.000001 mm from
  the body's; a cut that keeps such a wall, also one that is so thin at one
  edge and opens to no more than 0.0000024 mm, is made again with a fuzzy
  value, which removes it.
- **A body of negative volume is never a result:** a cut, join or
  intersection that would give one fails with `the result would be a body
  turned inside out (only the walls of its hollow): the geometry kernel
  lost the body's outer faces where the tool meets them`.
- **Seams of faces of revolution.** A face that goes once round an axis
  (the side of a full `revolve`, a cylinder, cone, sphere or torus between
  two boundary loops that each go round the axis) has a seam edge where
  its surface closes on itself. An exact join, cut or intersection whose
  result is invalid, or that fails outright, is made again on the bodies
  whose faces of that kind have a seam the tool comes within 0.01 mm of,
  each such face rebuilt with its seam moved: to the middle of the widest
  range of angles about the axis that neither the tool body nor the face's
  own holes reach (three degrees kept clear of both). The edges of the
  face's two loops where the new seam meets them are split there, in the
  neighbouring faces too; the face keeps its names, the body its volume
  and faces; the result is kept where it is valid. Where no seam can be
  moved (a hole of the face across every free angle, a tool reaching round
  the axis, a loop that does not go round it once), or the operation fails
  there too, the first refusal stands in its own words (`the boolean
  operation produced an invalid shape: the tool body runs along a curved
  face of the body right on its seam, …`). A Circular Pattern of an emboss
  about a revolved body's axis whose copy lands on the seam joins so.
- **A join that leaves no solid**, also after its fuzzy retries, is made
  once more by gluing the shapes (the faces' edges and vertices
  intersected, no section curves of face pairs) and kept only where that
  is the union of bodies that merely touch: one valid body holding the
  tool and every target, no target holding material in common with the
  tool (no ball inside both, as above), of their volumes added up within
  1e-6; otherwise `the join gave an empty result` stands.
- **A seam that steps.** A cut that removes nothing from a body with a
  cylindrical or conical face whose seam steps (a face merged from two
  whose seams lay apart, joined along an arc of the circle between them)
  is tried again on the body with that face rebuilt with one straight
  seam, the boundary edge the seam crosses split in the neighbouring face
  too; the faces keep their names.
- **Inflated vertex tolerances of roundings.** A rounding's or chamfer's
  result whose vertex tolerances the kernel inflated far beyond what the
  vertices' edges need (above 1 mm and ten times it) has them cut down to
  that; where the result is not valid without them, the rounding fails
  instead of handing the later booleans a body they build nothing from.

#### Joins that touch only another component's body

A feature changes only the bodies of its own component: a Join (an
extrusion's, a revolution's, any feature whose `operation` is `join`) with
`participants` empty works on all of its component's own bodies, and a
body of another component listed there fails (`body F9.b0 (from Extrude1)
belongs to Bracket; a feature works on the bodies of its own component
…`). Joining into a component placed inside the feature's is not
supported: the body belongs to that component's definition, which every
occurrence of it shows.

When the tool touches none of its participants (or the component has no
bodies of its own) but touches a body of a component placed inside the
feature's, through any occurrence on any depth, the error names it:

```text
the extrusion does not touch any participant body of Brace; it touches body F9.b0
(from Extrude1) in Bracket:1, a body of another component, and a feature of Brace
joins only Brace's own bodies: choose New Body, or activate Bracket and add the
feature there
```

(`there is no body of Brace to join; …` for a component without bodies;
at most three bodies are named, then `N more`). The bodies are each
occurrence's under the feature's component, moved into its coordinates by
the placements on the occurrence's path at the feature's point of the
timeline; the test is the one Extrude's automatic operation makes, and
only a failed Join reads them. Without such a body the error stays `the
extrusion does not touch any participant body`. The application's panel
shows the message (app/COMMANDS.md, *Extrude in a turned occurrence*).

The `sketch` query's `frame` is in the sketch's component's coordinates
(as the bodies of the component are); a client that draws a direction from
it in the design moves it by the `world` placement of the occurrence it
shows the sketch at (the `components` query).

#### Joins of sheet metal bodies

A `join` whose target and tools (bodies of its own component) are all
valid sheets with one set of rules merges each tool into the target's
sheet in order, as a joined copy of a pattern is merged
([Mirrors and patterns of sheet metal bodies](#mirrors-and-patterns-of-sheet-metal-bodies)):
its domains and curves renamed as the combine's, with the tool's body as
the copy's key (`F11.b0/<identity>`); a mirror made as a new body and
joined afterwards is one sheet, as with the mirror's own `combine`. Where
they are not one sheet (a tool that overlaps the target, does not touch it,
or meets it elsewhere), the combine keeps the joined solid: the sheet
rebuild re-derives it where it can (flat material in a panel's plane), else
the sheet is invalid with the reason (`the joined bodies are not one sheet:
F18.b0 cannot be joined to it: the halves overlap: …`). A target or tool
that is not a valid sheet leaves the join to that rebuild.

#### Implementation of combine

<!-- mcp: internal -->

- Code: `core/model/src/features/combine.rs` (`CombineDef`, `scoped_cut`,
  `joined_pieces`, `target_first`, `one_body`, `tool_shapes`,
  `united_tools`, the remarks' constants and `UNCHANGED_TOLERANCE`),
  `core/model/src/features/pieces.rs` (`piece_ids_first_own`),
  `core/model/src/features/extrude_scope.rs` (`TargetScope::Explicit`,
  `Discovery::leave_out`, `places_mut`),
  `core/model/src/features/join_elsewhere.rs`, `MainWindow::noteRemarks`.
  Tools of other components: `OccurrenceLink`; the clearance:
  `Kernel::offset_solid`. Lost bodies: the kernel's union lists the inputs
  it lost, counted from 0 in the order it was given them, in its error's
  detail after `inputs it lost: ` (`KernelError::UNION_LOST_INPUTS`, read
  by `KernelError::union_lost_inputs`); a union made of others on the way
  (the near misses, the elementary shapes first, a split) names the shapes
  it was made of; the message stays the kernel's. A union that could not be
  made at all lists the inputs it could not join to each other the same
  way after `inputs it could not join: `
  (`KernelError::UNION_UNJOINED_INPUTS`, `union_unjoined_inputs`; of two
  unions made on the way, those of their shapes that meet), and
  `CombineDef::not_joined` names those bodies (at most four, then their
  number) with what to try.
- `one_body` writers: the `.f3d` and `.ipt` replay (`import-replay`
  `ops.rs`, also the joins found with the history and a resized shaft's
  join), FCStd (a union, a PartDesign Boolean, a primitive joined to its
  Body), IFC (a boolean union) and SolidCraft.
- A pasted cutter: the pasted body is a base feature's body where it was
  copied (`paste_bodies`), each Move places it as a location on its own
  B-rep (`move_shape`), Combine reads it where the Move left it
  (`tool_shapes`), and the shared boolean cuts it as it cuts a box made in
  the same place.
- The union of Combine Join and of copies joined to each other is
  `combine_any` (`Kernel::unite`); its face merge is the booleans'
  `join_same_surfaces` ([docs/architecture.md](../../../../docs/architecture.md)).
- Unions: `Kernel::unite`, `geometry::unite`, `geometry/src/pattern.cpp`
  (`united`, `MaterialCheck::missing`), `geometry/src/union_groups.cpp`
  (`points_inside`, `missing_inputs`, `lies_inside`, `contained_inputs`),
  `join_same_surfaces` (the face merge; OCCT's exact face merge alone
  leaves apart planes whose normals differ by more than about 1e-12 rad or
  that lie more than 1e-7 mm apart). Join tolerance: `Kernel::join_within`,
  `Kernel::cut_within`, `Kernel::unite_within`, `Document::join_tolerance`,
  `Document::set_join_tolerance` (one undo step, part of the import's
  own), `DocState::join_tolerance_in` (a component's own or the design's).
  A copy's: `core/model-tests/assembly/src/copy_tolerance_7119_tests.rs`
  and `cli.copy_join_tolerance`. Checks: `geometry/src/boolean.cpp` (`target_changed`,
  `off_boundary`, `overlaps`, `narrowed_to`, `common_ball`,
  `merged_boolean` with `glued_join`, `lies_within`,
  `encloses_negative_volume`, `run_operation`, `detail::shapes_overlap`),
  `geometry/src/moved_seams.cpp` (`seams_moved_from`),
  `geometry/src/sphere_poles.cpp` (`coincident_spheres_on_one_axis`:
  balls that lie on each other; `spheres_turned_off_passing_faces`: a ball
  whose poles a side of the other body passes by a hair). Joins elsewhere:
  `Kernel::enclosing_box`, `Kernel::tool_contacts`.
- OCCT port patches behind these booleans
  ([notes](../../../../third_party/vcpkg-ports/docs/booleans-and-face-merge.md)):
  2170 (a face whose boundary meets itself a cylinder's period apart at
  one vertex: the boolean tells the two sides of that vertex apart),
  2384 (a section's end put on the boundary where two sides share their
  tangent plane), 2934 (an intersection line's end at a pole keeps the
  line's own angle, `IntTools_WLineTool::DecompositionOfWLine`), 2979
  (crossings near the vertex where a closed spline edge closes:
  [its notes](../../../../third_party/vcpkg-ports/docs/booleans-and-face-merge.md#2979-crossings-near-the-vertex-where-a-closed-edge-closes)).
- Tests: `core/model-tests/links/src/link_tests.rs`
  (`a_combine_cuts_with_a_body_in_two_occurrences_each_where_it_is`,
  `a_combine_of_an_earlier_version_with_tool_links_loads_and_recomputes_as_before`,
  `a_join_that_touches_only_a_child_occurrences_body_names_it`);
  `core/model-tests/features-solid/src/combine_unchanged_tests.rs`,
  `combine_clearance_tests`, `combine_lost_body_4219_tests` (also the bodies a
  join could not be made of),
  `combine_cut_outcomes_4589_tests.rs`, `f4_tests.rs`
  (`combine_with_an_empty_result_fails_and_keeps_its_bodies`);
  `core/import/src/tests/body_tests.rs` (the replay's join sets
  `one_body`); `core.model-tests.assembly` (`combine_assembly_cut_tests.rs`,
  `combine_target_bodies_tests.rs`); `core.combine_clearance.pin`, `.zero`,
  `.two_tools`; `geometry.union_lost_body`,
  `geometry.union_exact_fails`, `geometry.join_many_bodies`,
  `geometry.join_holds_inputs`, `geometry.port.2170`, `geometry.port.2384`,
  `geometry.port.2934`, `geometry.port.2979`, `geometry.mirror_loft_join`,
  `geometry.union_same_surface`, `geometry.moved_seams`,
  `geometry.coincident_spheres`,
  `geometry.combine_turned_cutter`, `geometry.tiny_cut`,
  `geometry.suite.boolean`, `geometry.perpendicular_revolve_combine`,
  `geometry` (`test_boolean.cpp`: `test_join_of_a_pad_flush_with_tangent_walls`
  on two bodies from `MITCAD_GEOMETRY_CASES`; `test_tangent_cap_join.cpp`,
  `test_fillet_results.cpp`), `core.model` (`document::import_notes`),
  `core/import` (`tests.rs`), `core/import-rvt` (`tests/corpus/rvt_rails.rs`);
  CLI `tools/cli/tests/f4_combine.json`, `cli.combine_sheet_assembly_cut`,
  `cli.combine_pasted_cutter`, `cli.combine_join_flat_seams_reported`,
  `cli.perpendicular_revolve_combine_reported`,
  `cli.shell_reported`, `cli.closing_point_pad_join_items`;
- A glued join's check that the tool shapes hold no material in common
  with the body (`overlaps`, `geometry/src/boolean.cpp`) takes up to 256
  points of each shape's faces, always the same ones in the same order,
  and classifies them against the other side by side, a chunk at a time,
  by up to 8 workers each with a classifier of its own and the caller's
  contact distance, read in their order, so that the probes, the result
  and any error are those of the points taken one after another (test:
  `cli.circular_pattern_emboss_seam_reported`).
- The face merge after a boolean operation (OCCT's, which also joins
  B-spline faces) can fail on the operation's result: on a surface that
  closes on itself without being periodic it makes a periodic B-spline and
  trims the surface it started from to that period, past its bounds ("V
  parameters out of range"). The result then keeps the faces as the
  operation left them, as where the merge breaks the result, and faces on
  one plane, cylinder, cone, sphere or torus are joined afterwards as after
  every boolean operation (`geometry/src/boolean.cpp`, `run_operation`).

### keep_pieces

Keeps some of the pieces a body already holds apart, without a splitting
tool (`KeepPieces<n>`): an imported STEP component whose unnamed reference
sheet came in with its solid as one body, a body of several solids. The
Split Body panel writes it for its Type **Separate Pieces** (app/COMMANDS.md,
"Split Body's Separate Pieces") and edits it.

```json
{"type": "keep_pieces", "body": "F1.b0", "faces": ["F1:import(2)", "F1:import(9)"]}
```

- `body`: the body.
- `faces`: faces of the body; each keeps the whole piece it is on.

- **Pieces** are each solid (also each solid of a compound solid), and
  each group of shells and faces outside solids that are joined through
  shared edges (a sheet), in a geometric order. Edges, wires and vertices
  outside faces are no piece and are not kept.
- **Result.** The body keeps its id, name, appearance and face
  appearances; its shape from this feature on is the kept pieces where
  they are (one piece as it is, several in one compound, all of them the
  body unchanged), their faces with their names, so later references to
  them resolve and those to the pieces taken away do not. The import
  before it keeps all its geometry. One command, one undo step.
- **Picks found again.** Each face is found again at every evaluation
  (renamed faces by the usual rules). A pick whose face is gone, or lies on
  no piece, warns `a piece to keep is no longer found (pick 2: a face no
  longer exists after Combine1): the other pieces are kept; pick that piece
  again` (`pick 2: its face lies on no solid or sheet of the body`) and the
  others are kept; when no pick is found the feature fails: `none of the
  pieces to keep is found any more (pick 1: …): pick the pieces to keep
  again`. A body of one piece is kept as it is with the warning `the body
  is a single piece: there is nothing to take away`.
- **Refused:** no `faces` (`no pieces to keep selected`), a face listed
  twice, a body that does not exist, a body with no solid or sheet (`the
  body has no solid or sheet to keep`); a mesh body as every surface
  operation refuses it.
- **Preview.** A preview lists every piece as `piece_choices`, as a
  split's ("Keeping only some pieces"), each also with `face` (the piece's
  first named face, which the panel's dot adds to `faces`) and `picks`
  (the indices of the entries of `faces` on it; left out when none):
  `[{"body": "F1.b0", "point": [x, y, z], "keep": {"point": [x, y, z]},
  "kept": true, "face": "F1:import(0)", "picks": [0]}]`. `point` lies
  inside a solid piece, at the centre of a sheet.

#### Implementation of keep_pieces

<!-- mcp: internal -->

Code: `core/model/src/features/keep_pieces.rs`; the pieces are the
kernel's `connected_pieces` (`Kernel`,
`geometry/include/mitcad/geometry/connected_pieces.hpp`). Tests:
`core.model-tests.features-surface` (`keep_pieces_tests.rs`, mock kernel:
three boxes joined as one body, one or several kept, later features, Undo,
save and reopen, a gone pick, the preview), `core.keep_pieces.mixed`,
`core.keep_pieces.grouped` (`core/tests/test_keep_pieces.cpp`: a STEP
component of a cube and an unnamed sheet imported as one body, the cube,
the sheet or both kept; a body of two solids, either kept).

### remove_body

Takes bodies out of the design (`RemoveBody<n>`): a split's unwanted
piece, or a tool body not wanted any more, without hiding it.

```json
{"type": "remove_body", "bodies": ["F4.b1"]}
```

- `bodies`: the bodies to remove, each listed once.

The features before it keep their results, and a later feature that
refers to a removed body fails. A listed piece of a split that the split
does not make any more after an upstream edit is passed by with a warning
(`body F4.b1 is a piece Extrude2 no longer makes (its pieces changed):
nothing to remove`; [Body ids of a split's
pieces](#body-ids-of-a-splits-pieces)). Mesh bodies are removed as any
body. Save Component as Design and Create Components from Bodies write a
`remove_body` where they take a component's bodies out of the design
([Saving a component as a design](linked-designs.md#saving-a-component-as-a-design)).

A `remove_body` of every piece below a volume (`{"smaller_than": …}`) is
not offered: a definition's values are lengths, angles or unitless
numbers, and a size filter over a component's bodies would take small
bodies that are no fragments as well; with the ids kept, the named pieces
stay right.

### box, cylinder, cone, sphere, torus

Solid primitives: a box, a cylinder, a cone or frustum, a sphere and a
torus, placed on a plane or by `at`, made as a new body or joined to, cut
from or intersected with bodies. A cylinder with a bore is a `tube`
([The tube primitive](#the-tube-primitive-tube)).

```json
{"type": "box", "plane": "xy", "corner": [0, 0],
 "length": 30, "width": 20, "height": 10, "symmetric": false, "operation": "new_body", "participants": []}
{"type": "cylinder", "plane": …, "center": [u, v], "diameter": 20, "height": 30, "symmetric": false, "operation": …}
{"type": "cone", "plane": …, "center": [u, v], "radius": 10, "top_radius": 4, "height": 30, "symmetric": false, "operation": …}
{"type": "sphere", "plane": …, "center": [u, v], "diameter": 30, "operation": …}
{"type": "torus", "plane": …, "center": [u, v], "diameter": 40, "section_diameter": 10,
 "position": "on_center" | "inside" | "outside", "operation": …}
{"type": "cylinder", "plane": {"body": "F2.b0", "face": "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"},
 "center": [0, 0], "diameter": 10, "height": 8, "operation": "new_body",
 "links": {"F2.b0": {"source": "O1"}}}
```

- `plane`: the plane the primitive stands on (an origin or construction
  plane, a planar face, a fixed plane). Positions are plane coordinates
  (the frame a sketch on that plane has); the height or the axis runs
  along the plane's normal, a negative height against it.
- `corner` (box), `center` (the others): each coordinate a number or, like
  the sizes, a value (an expression or a parameter, such as
  `"corner": ["-L/2", "-W/2"]`), which becomes a dimension of the feature
  (slots `corner.x`, `corner.y`, `center.x`, `center.y`) and moves the
  primitive when the parameters it uses change. A plain number stays a
  number without a parameter; the `feature` query gives a value's
  parameter name.
- `at`: instead of `plane` and `center` (a box's `corner`), the primitive
  placed on an axis, at a point or on a face
  ([The `at` placement](holes-machine-elements.md#the-at-placement)).
- `length`, `width`, `height`: the box's sizes along the plane's x and y
  axes and its normal.
- `diameter`, `height`: the cylinder's.
- `radius`, `top_radius`, `height`: the cone's; `radius` is the base's, on
  the plane, `top_radius` the radius at the height (left out or 0: a full
  cone ending in an apex).
- `diameter`: the sphere's.
- `diameter`, `section_diameter`, `position`: the torus's ring diameter,
  the diameter of its round section, and where the ring lies against the
  diameter: `on_center` (default, the section's centre line on it),
  `inside` or `outside`.
- `symmetric` (box, cylinder, cone): the height both ways from the plane.
  A cone's base then lies half the height below the plane (above it for a
  negative height).
- `operation`, `participants`: as for [extrude](#extrude).
- `links`: a body of another component whose planar face the primitive
  stands on, `{"<body>": {"source": "<occurrence>", "target":
  "<occurrence>"}}` (one occurrence link per body, as a construction
  plane's `links`, [Geometry of other
  components](sketch-projections.md#geometry-of-other-components)): the
  body is read in its component and moved into the primitive's
  coordinates by the occurrences' placements at the primitive's point of
  the timeline, so the primitive stands where the design places the face
  and follows when the occurrence moves. Without a link another
  component's body is out of reach and the primitive fails. Copies, moves
  to another component, Save as Component, Replace Component and moved
  occurrences carry the links as they carry a construction plane's; the
  `.f3d` import gives a primitive these links when the face it stands on
  is a face of an inserted design's component.

Faces: `<feature>:bottom`, `top` and `side0`..`side3` for a box (`side0`
at the corner's y, `side1` at x + length, then counter-clockwise), and
`side0` for a curved face. A cone's faces keep their names when its
values change, so a fillet on its base edge
`E{<feature>:bottom|<feature>:side0}` follows a new radius: `bottom` the
base disc (none when `radius` is 0), `top` the top disc (a frustum only),
`side0` the conical face.

A cone with a negative `height` is turned over with its base still on the
plane, not moved. Refused in words: a negative radius, both radii 0, a
zero height, and equal radii (*that is a cylinder, use Cylinder*); a
parameter changed into one of these fails the feature with the same words.

#### Implementation of the primitives

<!-- mcp: internal -->

The kernel builds each primitive with `Kernel::primitive`
(`PrimitiveShape::Cone` and the others; OCCT's `BRepPrimAPI_MakeCone` and
its siblings); `core/model/src/features/primitive.rs`. Tests:
`test_primitives_name_their_faces` of the geometry suite
(`geometry/tests/test_transform.cpp`), `core.model.features-construction`
(`cone_tests`, `primitive_links_4306_tests`) and `core.model`
(`features::primitive`), both with the mock kernel, `cli.primitive_cone`
(OCCT: the volumes `pi r^2 h / 3` and `pi h (R^2 + R r + r^2) / 3`, a fillet
on the base edge through a radius change, a cone cut from a box) and the
`.solidcraft` import's `format-50-cone` test design.

### bounding_solid

A new body (`BoundingSolid<n>`): the box around bodies, grown by a margin
on every side.

```json
{"type": "bounding_solid", "bodies": ["F2.b0", "F4.b0"], "margin": 5}
{"type": "bounding_solid", "margin": 0}
```

- `bodies`: the bodies it holds, each listed once, all of the feature's
  component; empty or left out: every body of the feature's component at
  its point of the timeline (an earlier bounding solid too).
- `margin`: grows the box on every side; a negative margin shrinks it,
  and one that leaves no box fails the feature. It must be finite.

The box is aligned with the component's axes and holds the bodies' exact
geometry (the tight box of their faces, not of a display mesh). Its faces
are named as a box's: `<feature>:bottom` at the lowest z, `top` at the
highest, `side0` at the lowest y, `side1` at the highest x, `side2` at the
highest y and `side3` at the lowest x. The bodies are only read: the box is
built again from them on every recompute and follows their edits and the
margin's. No bodies at all fails the feature. Patterns and mirrors cannot
repeat it as a feature (it has no tool); its body is patterned, mirrored or
moved like any other.

#### Implementation of bounding_solid

<!-- mcp: internal -->

`core/model/src/features/bounding_solid.rs`: `Kernel::bounding_box` for the
box, `Kernel::primitive` (the box primitive) to build it. Tests:
`core.model` (`features::bounding_solid`, mock kernel), `cli.bounding_solid`
(OCCT) and the `.solidcraft` import's `bounding-solid` test design.

### envelope

A new body that stands for bodies: a light outer skin wrapped round them
(`shape` `wrap`, the default) or the smallest box that holds them
(`shape` `box`). With `add_feature` and `edit_feature`, preview, Undo and
persistence as any feature.

```json
{"type": "envelope", "occurrence": "O1", "detail": 20}
{"type": "envelope", "bodies": ["F2.b0", "F4.b0"]}
{"type": "envelope"}
{"type": "envelope", "shape": "box", "offset": 5}
{"type": "envelope", "shape": "box", "bodies": ["F2.b0"], "orientation": "F7",
 "offset": 5, "offset_z_min": 0, "round": 10}
{"type": "envelope", "shape": "box", "offset": 5, "geometry": [
  {"body": "F1.b0", "face": "F2:fillet(E{F1:side0|F1:side1})"},
  {"body": "F1.b0", "vertex": "V{F1:side0|F1:side3|F1:top}"},
  {"sketch": "F3", "curves": ["c1"]}, {"sketch": "F3", "point": "p2"}, "F4"]}
```

- `shape`: `wrap` (default, left out when written) or `box`
  ([Envelope's box shape](#envelopes-box-shape)).
- `occurrence`: an occurrence path from the feature's component (`"O1/O4"`;
  left out: the feature's own component): the component whose bodies it
  holds, with the bodies of the occurrences placed in it (and in those),
  each where its occurrences put it, at the feature's point of the
  timeline; a linked component's too. Hidden bodies and occurrences count:
  the source is what the timeline holds.
- `bodies`: only these bodies of that component (each listed once).
- `geometry` (`box` only): faces, edges, vertices, sketch curves and points
  of that component, alone or with `bodies`
  ([Envelope's box shape](#envelopes-box-shape)).
- `detail` (`wrap` only; mm, more than 0; left out: 1 % of the diagonal of
  the source's box, at least 5 mm): gaps, holes and features narrower than
  it are closed over; openings wider than it stay open; enclosed cavities
  fill.
- `orientation`, `offset`, `offset_x_min`, `offset_x_max`, `offset_y_min`,
  `offset_y_max`, `offset_z_min`, `offset_z_max`, `round`: `box` only
  ([Envelope's box shape](#envelopes-box-shape)).

The wrapped body is `<feature>.b0`, a solid of each piece further apart
than the detail size, its faces `<feature>:import(<n>)`, square to the
component's axes and outside the source by at most about half the detail
size. Its faces come from a grid of cells half the detail size: the cells
the source's surface passes through, closed over gaps narrower than a cell
and filled inside, taken in runs of flat faces.

- **The new body** is named after the feature (`Envelope1`) unless that
  name is taken, takes the appearance of the first source body that has
  one when the feature is added (the listed bodies in order, else the
  component's own bodies before its occurrences'; a copy's appearance is
  found through its source), and is marked `"envelope": true` in the
  `bodies` query. The feature's information (`infos`) tells the detail
  size, the faces and the grid (`detail size 20 mm: 10 faces wrapped on
  27 × 27 × 27 cells of 10 mm`).
- **Follows its source**: built again on every recompute from the bodies
  and placements it reads; the bodies are only read.
- **Refused:** a body listed twice, a detail size of 0 or less.
  **Fails:** no bodies to wrap (`there are no bodies to wrap`), an
  occurrence path that does not exist, a detail size so small for the
  source that the grid would have more than 16 777 216 cells (the message
  names the smallest size that fits) or the surface more than 500 000
  triangles.
- **Copies, moves and reparenting:** the `occurrence` path follows as other
  occurrence links do. Paste New of a component maps it to the copy's
  occurrences; Move to… of an occurrence rewrites it relative to the
  feature's component and is refused when the occurrence would leave that
  component (`Envelope1: Machine:1 would no longer be in the component it
  reads it in`); Move Features into a Component points an envelope of
  listed bodies or geometry that went at the new occurrence.
- Scripts (`mitcad-cli run`) can expect `"max_triangles"` of a body: the
  most triangles its mesh at 0.1 mm may have.

The application's command is Envelope in the SOLID tab's CREATE menu
(`solid.envelope`, [app/COMMANDS.md](../../../../app/COMMANDS.md), "Envelope").

#### Envelope's box shape

With `shape` `box` the envelope is the smallest box holding its source
(the same `occurrence` and `bodies`) instead of the wrapped skin.

- **The box** holds the source's bodies, each where its occurrences put
  it: the tight box of their trimmed faces, not a tessellation's or a loose
  one. Square to the feature's component's axes, or with **`orientation`**
  (a plane: an origin plane, a construction plane or coordinate system, a
  planar face or a fixed plane) to that plane's frame: its x and y axes and
  its normal. A body whose placement into that frame turns it is boxed as
  a turned copy, so a turned body still gets its tight box.
- **`geometry`**: what the box holds beside the listed `bodies`, or alone
  (then no body is held whole). A list of a body's faces, edges and
  vertices (`{"body", "face"}`, `{"body", "edge"}`, `{"body", "vertex"}`),
  a sketch's curves (`{"sketch", "curves"}`, a 3D sketch's and construction
  curves too) and points (`{"sketch", "point"}`), construction points (a
  feature's uid), `"origin"` and fixed points (`{"point": [x, y, z]}`), all
  of the component `occurrence` leads to and in its coordinates. A face
  counts by its trimmed part and an edge or a curve by its exact extent, in
  the box's frame; every piece of a face or an edge that a later feature
  split counts. The picks are followed on every recompute.
- **A flat source** has no size across an axis of the frame: a planar face
  square to it, a straight edge along another axis, a single point. That
  side needs an offset; one point with `offset` 5 gives a 10 mm cube.
- **`offset`** (mm, default 0; negative: inside the source) on every side;
  `offset_x_min`, `offset_x_max`, `offset_y_min`, `offset_y_max`,
  `offset_z_min`, `offset_z_max` (mm, in the box's frame) each override it
  on its side. Together the negative offsets must leave something across
  each axis: less than the source's size there.
- **`round`** (mm, default 0: off): each size rounded up to a multiple of
  it, grown evenly on both sides (a size already a multiple, within
  rounding of its value, stays).
- All of them are values like other features' lengths: expressions, a
  parameter each, edited with `set_parameter`.
- **Result:** one solid body `<feature>.b0`, named after the feature as a
  wrapped envelope is, with its source's appearance; a box whose faces are
  named by side: `<feature>:bottom` at the frame's lowest z, `top` at its
  highest, `side0` at the lowest y, `side1` at the highest x, `side2` at
  the highest y, `side3` at the lowest x. The feature's information
  (`infos`) tells its sizes along the frame's x, y and z (`box 116.603 ×
  94.641 × 70 mm`). Built again on every recompute, so it follows the
  source's edits.
- **Refused:** `detail` with `box` (`a detail size is for the Wrap shape;
  a box holds the source whole and has none`); `orientation`, an offset or
  `round` with `wrap`; `geometry` with `wrap` (`faces, edges and points are
  for the Box shape; a wrapped envelope takes a component or bodies`); a
  pick listed twice, of another component than the source's, or that is
  none of the kinds above (a plane, an axis, a body); an orientation that
  is not a plane; a negative or infinite rounding, an infinite offset.
  **Fails:** no bodies to hold; a flat source without an offset there (`the
  source is flat across Z: give that side an offset`); a pick that is gone
  (`… picked as the source is gone: pick it again`); negative offsets that
  leave no box (`the negative offsets leave no box: …`).
- The box is square to the component's axes or to the orientation's frame
  only; it is not turned to fit the source more tightly, its position is
  not rounded, and there is no cylinder shape.

#### Linked components shown by their envelopes

| Command | Fields | Result |
|---|---|---|
| `set_link_envelope` | `occurrence` (an occurrence of a linked component: uid, name or path), `envelope` (default true; false: the design's bodies again), `detail` (mm, with `envelope` only; left out: the size the component, or another component linking the same file, is shown at, else 1 % of the design's diagonal, at least 5 mm), `all` (default false: this occurrence only; true: every occurrence of its component), `base` (the folder of a relative link path; left out: the design file's) | `component` (the occurrence's component after the change), `envelope` (whether it is shown by its envelope), `detail` (null when shown in full), `changed` (false when it was already shown so: no undo step), `bodies` (that component's bodies) |

- The linked design's file is read again (class file IO, as
  `insert_component`) and its visible bodies, as the link takes them, are
  wrapped as the envelope feature wraps them; a component switched to its
  envelope holds in its base feature that one body (`Envelope`) instead of
  the design's bodies, with the file's mount frames. The layout neither
  draws nor keeps the full geometry of a component switched so, in memory
  or in its file. `envelope: false` reads the file again and takes its
  bodies back.
- **Each occurrence chooses.** With `all`, or when the occurrence is its
  component's only one, the component itself is switched (every
  occurrence of it). Otherwise only this occurrence changes: it goes into
  another component that links the same file and is shown so (the same
  detail size, or in full), and a new one is made for it when there is
  none: `Machine Envelope`, its base feature right after the linked
  component's, placed nowhere else. The occurrence keeps its uid, its
  placement, its joints and its number where that number is free there
  (`Machine Envelope:2`). A component whose last occurrence went into
  another one goes too when nothing outside it uses it (its bodies named by
  joints or other components' features); otherwise it is switched itself.
  An occurrence shown in full while its component, shown by its envelope,
  has other occurrences and no component of the file shows the design in
  full: its component is shown in full (taking back its name when it was a
  `… Envelope` one) and the other occurrences go into a component shown at
  its detail size. So every component holds either the design's bodies or
  one envelope.
- One undo step: `Show Machine:1 as Envelope`, `Show Machine:1 in Full`.
- The link records the detail size (`link.envelope` in the design file)
  and the joints' frames (`link.frames`, below); `update_links` makes the
  envelope again from a changed file. The `components` query gives a
  switched component's `envelope` (its detail size).
- **The design file:** a MitCad build that does not know `link.envelope`
  and `link.frames` refuses a design that has them, as it refuses any
  unknown field inside the known ones. Show the linked components in full
  before saving a design for such a build.
- **Joints** to faces, edges and vertices of the design's bodies keep
  working while it is shown by its envelope. An occurrence in a component
  of its own resolves them in the component whose bodies they name, while
  that one shows the design in full (the same file, the same coordinates).
  A component switched itself keeps, in its link, the frame every joint and
  as-built joint origin on its bodies had in full when it was switched
  (`frames`: `[{"geometry": <the origin's geometry>, "frame":
  <transform>}]`) and those origins use them; shown in full again, they
  are dropped. A joint added while the envelope is shown, on the
  envelope's own faces, resolves on them. An origin on a design whose
  envelope keeps no frame for it, seen through a component of its own,
  fails with `… is on Machine, which is shown by its envelope: show it in
  full to join to its faces`. Assembly constraint rows resolve in the full
  component the same way; other references to the design's faces fail
  until it is shown in full again.
- Refused: an occurrence of a component that is not linked, a library
  part, a design linked with options, a detail size with `envelope:
  false`, a detail size of 0 or less, a file that cannot be read.
- The application: **Show as Envelope…** (this occurrence), **Show All as
  Envelope…** (every occurrence of its component, offered when it has more
  than one) and **Show in Full** (this occurrence) on the linked
  component's row in the browser.

#### Implementation of envelope

<!-- mcp: internal -->

`core/model/src/features/envelope.rs` (`EnvelopeShape`, `sized_box`,
`EnvelopeDef::evaluate_box`), `features/envelope/picked.rs` (a box's
`geometry`) and `features/envelope/wrap.rs`; the links'
envelopes in `core/model/src/document/envelope.rs`, their joints in
`joints::envelope_side`, Paste New's mapping in
`joints::remap_occurrences`; the application's `app/commands/EnvelopeCommands.cpp`
and `app/browser/BrowserController.cpp`.

The wrap: the bodies are tessellated by the kernel within a quarter of the
detail size (`Kernel::triangle_mesh`) and wrapped in plain Rust on a grid
of cells half the detail size: the cells the triangles pass through are
marked (a face on a cell boundary marks the cells inside it), grown by one
cell, the outside flood-filled from the grid's border, the rest made solid
and shrunk back by one cell (a morphological closing), then made
well-composed (cells that touch only at an edge or a corner joined), and
the cells' surface is taken in runs of flat faces. Convert Mesh's faceted
solid (`faceted_solid`) merges it into planar faces, and the kernel builds
them as a solid (`Kernel::boundary_body`); no kernel method of its own. The
box: `Kernel::bounding_box` of the bodies, a turned body boxed as a copy
made by `Kernel::transform_shape`; of the picked geometry
`Kernel::face_bounding_boxes` and, for edges and sketch curves turned into
the frame, `Kernel::edge_bounding_boxes`; then the box primitive.

Tests: `core.model` (`features::envelope::wrap_tests`: synthetic meshes, a
box on the grid wrapped exactly, a slit closed and a tunnel kept, a cavity
filled, bodies apart, edge and corner contacts, refusals;
`features::envelope::tests`: the feature on the mock kernel;
`core/model/src/features/envelope/box_tests.rs`: the component's axes and a
picked frame, uniform and per-side offsets, rounding, an edit followed,
save and reopen, the refusals; picked geometry held, saved, reopened and
edited, a lost face in words), `core.model.assembly`
(`link_envelope_tests.rs`: switching, the file changed, back in full, undo,
refusals; each occurrence by its envelope or in full, Show All, a joint to
a face of the linked design keeping its placement in a component of its own
and with the component switched; `envelope_source_tests.rs`: Paste New and
Move to… keeping an envelope's source, a move that would lose it refused,
a box's picks of an occurrence's geometry),
`cli.envelope` (`tools/cli/tests/envelope.json`, OCCT: a U frame with a
100 mm tunnel and 5 mm holes at a detail size of 20 mm keeps the tunnel and
closes the holes with at most 200 triangles, a hollow box loses its cavity,
an occurrence's envelope where it is placed), `cli.envelope_box`
(`tools/cli/tests/envelope-box.json`: an L bracket turned 30° boxed through
the OCCT kernel; a fillet's face alone, then with an edge and a vertex, in a
turned frame, one vertex with and without an offset),
`tools/ui-envelope-picks-test.sh` (a face boxed in the panel, refused by
Wrap, edited) and `app.ui-windows-envelope-command`
(`tools/ui-windows-envelope-command-test.ps1`: the Envelope panel on a
component at 20 mm in the Docked layout, edited and undone, and in the
Floating layout; the Box shape round a picked face; Show as Envelope… on one
of two occurrences of a linked machine, the other in full).

### fill_cavity

Fills a closed pocket or slit of a body with material up to a plane, the
cap: where walls continue past the level (Replace Face then says `the
target splits the body`), or where a sketch and an extrusion would be
fiddly and could poke out of a thin wall. The body keeps its id.

```json
{"type": "fill_cavity", "body": "F1.b0", "cap": "F6"}
{"type": "fill_cavity", "body": "F1.b0", "cap": {"body": "F1.b0", "face": "F1:top"},
 "seed": "F4:side(c6[c5,c4])", "offset": "-2 mm", "flip": true}
```

- `body`: the body to fill.
- `cap`: an origin or construction plane, a planar face (of this body or
  another) or a fixed plane ([References to
  geometry](core.md#references-to-geometry)). The pocket is filled on the
  side against the cap's normal: below a planar face of the body (on its
  material's side), below an XY plane.
- `flip`: fills on the cap's other side.
- `offset` (value slot `offset`): moves the cap along its normal.
- `seed` (optional): a face of the body inside the cavity. Only the empty
  spaces it bounds are filled; without it, every empty space the cap
  closes.

How it fills, two booleans and no flood:

1. A box below the cap: the body's extent in the cap's frame, grown on the
   sides and below by 1 % of the body's size, at least 1 mm, its top on
   the cap. With a seed, first only the seed's neighbourhood (the seed
   face's extent grown by its own size, at least 1 mm), so that heavy faces
   elsewhere, threads, are not cut.
2. The box less the body: the empty spaces below the cap, one solid each.
   Their faces tell what they touch: the box's top (the cap), its sides
   `<feature>:fill_side(k)` and bottom `<feature>:fill_bottom`, and the
   body's faces by their names.
3. With a seed the spaces that touch the seed face; without one every
   space that touches the cap and no side or bottom of the box (a space
   that does reaches out of the body: it is not a cavity). A seed's space
   that leaves the seed's neighbourhood is computed again in the whole
   box, which decides.
4. The chosen spaces are joined to the body.

The filled top is `<feature>:fill(<cap face>)` when the cap is a face,
`<feature>:fill` otherwise (pieces `#k`); the pocket's walls are inside the
body after the join and keep no faces (a wall in the plane of an outer face
beside it stays only as another name of that face, as a join merges
coplanar faces and keeps their names; so does a filled top in the plane of
the body's top). The preview's tool is the filled spaces. A change of the
body or the cap recomputes it; one undo step as any feature.

Failures, in words, the body left as it was:

| Message | When | Places |
|---|---|---|
| `the cavity opens out of the body below the cap` | the seed's space reaches a side or the bottom of the whole box | the seed face, and the boxes of the faces where its space left the seed's neighbourhood (the opening) |
| `the seed face does not bound an empty space below the cap` | no space touches the seed face | the seed face |
| `the seed face lies above the cap` | the seed face lies wholly on the cap's other side | the seed face |
| `found no closed cavity below the cap to fill` | without a seed, every space opens out or misses the cap | none |
| `the body lies wholly above the cap: there is nothing below it to fill` | the cap lies under the whole body | none |

The names, the cap's point and normal are in the error's detail for agents
(the MCP results, the log). A mesh body is refused as in the other surface
operations.

The application's command is Fill Cavity in SOLID > MODIFY, beside Replace
Face ([app/COMMANDS-3.md](../../../../app/COMMANDS-3.md#fill-cavity)).

#### Implementation of fill_cavity

<!-- mcp: internal -->

`core/model/src/features/fill_cavity.rs` (`MARGIN`, 1 mm), `Kernel::cavity_pieces`,
`geometry/src/fill_cavity.cpp`. Tests:
`core/model-tests/features-surface/src/fill_cavity_tests.rs` (mock kernel:
the box that reaches the kernel, pockets chosen with and without a seed,
the failures, a moved and an offset cap), `geometry.fill_cavity`
(`geometry/tests/test_fill_cavity.cpp`, OCCT: a blind V slit beside a
wall, its 50 mm3 and names), `cli.fill_cavity`
(`tools/cli/tests/fill_cavity.json`, OCCT: a V slit and a pocket filled up
to a construction plane with analytic volumes, seeds, the cap moved and
offset, a tunnel open below the cap refused), and the UI tests
`tools/ui-fill-cavity-test.sh`.

### base

Bodies without history: the bodies of imported files, of the `.f3d`
import's stored bodies and of the imports' fallbacks, pasted bodies and a
linked design's bodies. Usually made with `import_file`, `paste_bodies` or
the [shape API](import-export.md#base-features-from-shapes), not written by
hand.

```json
{"type": "base", "source": "bracket.step",
 "bodies": [{"name": "Bracket", "color": [0.8, 0.8, 0.8],
             "brep": {"format": "occt", "compression": "zlib", "size": 6146, "data": "eJy1V..."}},
            {"name": "Scan", "mesh": true, "brep": {…}}],
 "operation": "new_body", "participants": []}
```

- `source`: where the bodies came from (a file name or a label).
- `bodies`: B-rep data (OCCT's binary format, zlib-compressed, base64;
  `compression` may be `"none"`) with an optional `name` and `color`
  (sRGB, 0..1); `mesh` marks a mesh body (triangles only, from STL or
  OBJ). In a project the data is a reference into the project's store
  (`sha256` instead of `data`, see [Design files](documents.md#design-files)).
  A linked design's body records the `material` and `appearance` (ids in
  this design) its source design gives it ([Materials of inserted
  components](linked-designs.md#materials-of-inserted-components));
  they do not change the body. `cage` (optional, per body): the control
  cage an imported Form body was made from, kept as data ([Control cages
  of imported Form
  bodies](sweeps-surfaces.md#control-cages-kept-with-imported-bodies)).
- `operation`: `new_body` (default; body i is `<feature>.b<i>`, named
  after its `name`, made unique with ` (2)`, …), or `join`, `cut`,
  `intersect` with `participants` (all bodies when empty), with the same
  results as an extrusion's. Mesh bodies can only be new bodies; placed by
  a moved or turned occurrence they are measured and reported where the
  design shows them, like other bodies.
- `replaces`: `["F2.b0", …]` (new bodies only): body i takes the id and
  display name of the i-th listed body, so later features that use that
  body continue on the new one; listed bodies beyond the new ones are
  removed. The imports' fallbacks use it.

Faces are `<feature>:import(<j>)`, j counting the faces of all bodies in
order (body 0's first) in the kernel's face order, so the names stay as
long as the data does. Edges and vertices follow:
`E{F4:import(0)|F4:import(3)}`.

#### Implementation of base

<!-- mcp: internal -->

`core/model/src/features/base.rs`.

### weld

A weld between two parts in the 3D model: a fillet, a groove, spots or a
stake weld, its bead a solid body or cosmetic curves.

```json
{"type": "weld", "kind": "fillet", "body": "F2.b0", "other": "F1.b0", "size": 5, "process": "135"}
{"type": "weld", "kind": "fillet", "body": "F2.b0", "other": "F1.b0", "size": 6, "leg2": 4, "penetration": 1}
{"type": "weld", "kind": "fillet", "body": "F2.b0", "other": "F1.b0", "size": 4,
 "edges": ["E{F2:side0|F2:side1}"], "side": "both", "length": 30, "pitch": 50}
{"type": "weld", "kind": "groove", "body": "F2.b0", "other": "F1.b0", "size": 6,
 "edges": ["E{F2:side1|F2:top}"], "angle": "60 deg", "root_gap": 2}
{"type": "weld", "kind": "groove", "body": "F2.b0", "other": "F1.b0", "size": 8,
 "edges": ["E{F2:side1|F2:top}"], "bevel1": "30 deg", "bevel2": "15 deg", "root_gap1": 1, "root_gap2": 2}
{"type": "weld", "kind": "fillet", "body": "F2.b0", "other": "F1.b0", "size": 6, "leg2": 4, "penetration": 2,
 "bevel_height": 4, "gap_height": 1, "gap_depth": 4, "contour": "convex", "contour_height": 1}
{"type": "weld", "kind": "groove", "body": "F2.b0", "other": "F1.b0", "size": 6,
 "edges": ["E{F2:side1|F2:top}"], "bevel1": "30 deg", "bevel2": "15 deg", "root_gap1": 1, "root_gap2": 2,
 "gap_depth": 8, "fill_gap": false, "contour": "convex", "contour_height": 1, "cap_overlap": 1}
{"type": "weld", "kind": "spot", "body": "F2.b0", "other": "F1.b0", "size": 5, "pitch": 25}
{"type": "weld", "kind": "stake", "body": "F2.b0", "other": "F1.b0", "size": 3, "bead": "cosmetic"}
{"type": "weld", "kind": "fillet", "body": "F5.b0", "other": "F3.b0", "size": 4,
 "links": {"F5.b0": {"source": "O3"}, "F3.b0": {"source": "O1"}}}
```

- `kind`: `fillet`, `groove`, `spot` or `stake` (the table below).
- `body`, `other`: the first part and the second; they must differ, but for
  a groove along a part's own seam ([Groove welds along seams and
  gaps](#groove-welds-along-seams-and-gaps)).
- `edges`: the joint edges to weld, names on the first part; left out:
  found on the parts as they are at the weld's point of the timeline (per
  kind, below), so that the weld follows the parts when they change or
  move. An edge may be named by a whole face that lies in pieces (a round
  end crossed by the other part's closing line); the weld and the
  [`welds`](#welds) query have it by the part's own name for it, between the
  piece and the other face.
- `size` (mm, more than 0, at most 1000): the leg, depth, nugget diameter
  or width, by kind.
- `leg2` (mm, `fillet` only, more than 0, at most 1000): the leg along the
  second part (z2); `size` is then the leg up the first part (z1). Left
  out: as long as `size`.
- `penetration` (mm, `fillet` only, 0 to 1000, default 0): how far the
  bead reaches under the first part from the joint edge (s), along the
  second part's face; its side goes straight from there to the end of the
  leg up the first part. A solid bead takes what lies in the first part
  out of it, so that part must then be one of the weld's own component; a
  cosmetic bead changes no part.
- `side`: `arrow` (default) welds the edges listed; `other` the joint
  edges across the first part from them (on the same contact face, running
  the same way, facing the other way: a tee's other side, a plate's far
  surface); `both` both, a groove then a double groove each `size` deep.
  Without `edges` a fillet welds every joint edge and `side` only says how
  its weld symbol reads; another kind starts from the longest edge. Spot
  and stake welds have no other side.
- `length`, `pitch` (mm): an intermittent weld (`fillet`, `groove`,
  `stake`): welds `length` long, their middles `pitch` apart (more than
  `length`), centred along each joint edge; a joint edge shorter than one
  weld is welded whole. A spot weld takes `pitch` only (default four
  diameters).
- `angle` (radians, `"60 deg"`; groove only): the included angle, half of
  it in each part, default 60°, 0 to 170°.
- `bevel1`, `bevel2` (radians, `"30 deg"`; groove only, both or neither,
  not with `angle`): the bevel angles in the first and the second part,
  each from square to the part's surface, 0 to 85°; 0 leaves that part's
  side square.
- `root_gap` (mm, groove and fillet, default 0): how wide a groove's root is,
  half of it on each side of the joint (the contact face); across a seam the
  gap itself is the least. A fillet's is the widest gap between the parts
  that it is laid across (below), not with `penetration`.
- `root_gap1`, `root_gap2` (mm, groove only, not with `root_gap`, default 0
  each): the root gap on each side by itself, from the joint to the groove's
  root in the first part (g1, on `bevel1`'s side) and in the second (g2). The
  root is as wide as both, and the groove opens `root_gap1 + size ·
  tan(bevel1)` into the first part at the surface, `root_gap2 + size ·
  tan(bevel2)` into the second. A `root_gap` of 2 is the same groove as 1 and
  1.
- `bevel_height` (mm, `fillet` only, 0 to `size`; left out: `size`), `gap_height`
  (mm, `fillet` only, 0 to `bevel_height`, default 0), `gap_depth` (mm,
  `fillet` and `groove`, up to 1000; left out: `penetration`, a groove's
  `size`), `fill_gap` (default `true`), `contour` (`flush`, `convex`,
  `concave`), `contour_height` (mm, 0 to 1000) and `cap_overlap` (mm, `groove`
  only, 0 to 1000, default 0): [Gap, bevel height and contour of a
  weld](#gap-bevel-height-and-contour-of-a-weld).
- `bead`: `solid` (default) makes the bead a new body of the feature (the
  pieces of a weld united); `cosmetic` makes no body and changes no part:
  the weld's runs (a spot's circle) are the feature's curves, drawn in the
  view and listed by the `feature_curves` query as an Intersection Curve's
  are; drawing views draw the bead's outline ([Welds along curves, cosmetic
  beads on drawing
  views](drawing-views.md#welds-on-drawing-views)).
- `process`: the welding process, an ISO 4063 number (`"135"`) or a word,
  1 to 200 characters; a weld symbol's tail.
- `links`: a part of another component (a BUILD frame's member) is read
  where it is seen, one occurrence link per such body (`{"source": <its
  occurrence path>, "target": <where the weld's component is seen>}`, as
  `derive`'s; [Geometry of other
  components](sketch-projections.md#geometry-of-other-components)). The
  bead is a body of the weld's own component.
- `other_link`: where the second part is seen, in place of its link in
  `links`. Two copies of one component are one body, which has one link
  there: `body` and `other` are then the same, `links` has the first copy
  and `other_link` the second, and each kind welds them as two parts:

  ```json
  {"type": "weld", "kind": "groove", "body": "F3.b0", "other": "F3.b0", "size": 3, "angle": 0,
   "links": {"F3.b0": {"source": "O2"}}, "other_link": {"source": "O1"}}
  ```

The first part (`body`) meets the second (`other`) along **joint edges**:
edges of the first part that lie on the second (within 0.01 mm, the
import's geometric tolerance), where the first part's contact face lies
against the second part's material. At a joint edge the first part's
contact face (its outward normal into the second part) meets its side
face (a fillet with a `root_gap` also takes edges that lie off the second
part by an even gap no wider than that); `d1` runs from the edge along the second part's face, away from the
first part, and `d2` up the side face, away from the second part.

| `kind` | `size` | What it makes |
| --- | --- | --- |
| `fillet` | the leg | a triangular bead in the corner between the parts, its legs `size` along `d2` and `leg2` along `d1`, reaching `penetration` under the first part; without `edges`, every joint edge where a fillet fits (all round a profile's end; an edge facing into a hollow the part closes round, such as a tube's bore, is left out); a continuous fillet is wrapped round the joint's convex corners (its section revolved about the corner) |
| `groove` | the depth | a butt joint's preparation: a V of the included `angle` or of the two bevel angles (all 0 for a square groove, which without a root gap is as wide as the gap between the parts) opened by `root_gap`, half on each side of the contact face, or by `root_gap1` and `root_gap2`, `size` deep from the side face's surface; a solid groove weld cuts the preparation out of both parts (both must then be parts of the weld's own component; a square groove that only fills the gap between them cuts nothing and joins parts of other components too, by `links`) and its bead fills it; without `edges`, along the joint's longest edge; parts that do not meet face to face are welded across the gap between them ([below](#groove-welds-along-seams-and-gaps)) |
| `spot` | the nugget's diameter | resistance spots on a lap joint, nuggets `size` across and half as high centred on the faying surface, one diameter in from the joint edge, `pitch` apart, centred along it and at least one diameter from its ends; without `edges`, along the joint's longest edge |
| `stake` | the width | a weld through the second part into the first (a web welded through a flange from its far side): `size` wide, centred on the first part's thickness at the joint, through the second part and `size` into the first; without `edges`, along the joint's longest edge |

A straight weld is its section extruded along its joint edge, a round one
(a round tube's end) the section revolved about the circle's axis, one
along any other curve (a spline, an ellipse) the section swept along the
edge. The parts keep their ids and are not modified, but by a solid groove
weld's preparation and a solid fillet weld's `penetration`. A fillet wrapped
round a corner of the joint is wrapped there with its part outside the first
part. The weld's result keeps its joint edges, its welds
along them and their totals in its inputs (`feature_inputs` lists the
welds' runs as polylines in `edges`), which the [`welds`](#welds) query,
the lists and drawings read; welds are not kept in the result store (their
runs are made again on opening).

**Fillet welds across a gap.** A flange slipped on a pipe has
play round it, so its rim lies off the pipe. With a `root_gap` a fillet is
laid there too, across the gap as it is: `leg2` runs along the second part
from the point straight across the gap from the joint edge, `size` up the
side face from the edge, and the bead fills the corner with the gap's mouth.
The gap is the same all along the edge within 0.01 mm, and the edge is
straight or round. Where the parts touch, the `root_gap` changes nothing.

**The bead's name:** the body of a solid bead is named `WeldBody<n>`, `n`
the number a new body would get (`Body1`, `Body2`, `WeldBody3`, `Body4`); a
renamed one keeps its name, and so do the beads of designs saved before
(`Body<n>`).

**Preview:** the preview's report of a fillet has `weld_corner`, the angle
in degrees between the parts' faces the bead lies in, at the middle of its
first joint edge.

**Face names:** weld piece `k` (from 0) has the curves `10 k + 1` on
(`side(c1)` …), in a fillet with a bevel height below its leg or a gap
`20 k + 1`; a corner's wrap after the pieces likewise. Where a bead
follows curved faces, the face of a leg that lies on a part's face `n` is
`leg(n)` (`F4:leg(F1:side0)`; [Fillet welds round curved
faces](#fillet-welds-round-curved-faces)).

**Refused, in words:** the same part twice ("the weld needs two different
parts"), a field the kind does not use ("only a groove weld has an angle",
"only a fillet weld has a second leg", "a fillet weld across a gap has no
penetration", "a spot weld has no length; its pitch
spaces the spots"), one bevel angle without the other or beside `angle`,
`root_gap` beside `root_gap1` or `root_gap2`, a root gap below 0 or above
1000 mm in all, `length` without
`pitch` or the other way round, a pitch not more than the length, a size
not greater than zero or above 1000 mm, a groove angle above 170°, a bevel angle above 85°, another side of a spot or stake weld, a process
text that is empty or too long; at an edge listed: one whose curve the weld
cannot follow ("the weld cannot follow the joint edge's curve"), one not on
the other part ("the edge does not lie on the other part"), one off it by a
gap that is not even ("the gap between the parts is not even along the
edge"), parts that do
not meet face to face there, a fillet with no face of the other part under
its toe ("the other part's face does not reach under the weld's toe; a
fillet weld needs a corner between the parts"; a curved face bears a toe
that lies on it, [Fillet welds round curved
faces](#fillet-welds-round-curved-faces)), faces lying nearly flat to each
other ("the parts' faces at the edge lie nearly flat to each other; a fillet
weld needs a corner between the parts"; a curved edge that is flat only in
places is welded beside them, [Fillet welds leaving a flat
out](#fillet-welds-leaving-a-flat-out)), a fillet section that cannot be
laid in the corner, a square groove without a root gap where the parts meet
("a square groove (an angle of 0) needs a root gap"), a side face shorter than
the leg, a penetration that reaches out of the first part or over a hole
in it ("the weld's penetration reaches out of the part"), a groove deeper
than the parts ("the groove is deeper than the parts"), a spot off the parts' overlap, a joint without an edge on its
other side; without edges, parts whose edges meet nowhere a weld fits ("no
edge of the part lies on the other part where this weld fits"); a solid
groove weld of a part of another component, or a solid fillet weld with a
penetration into one; more than 10 000 welds or
spots.

The application's command is Weld in the Build tab's Connect group
([app/COMMANDS-2.md](../../../../app/COMMANDS-2.md#notes-on-particular-commands));
the Welds list in the Output group lists the welds.

#### Gap, bevel height and contour of a weld

A weld without these keys is a triangle or a V with a flat face.

- **A fillet's bevel.** The bevel in the first part goes from the
  `penetration`'s end (s) up to `bevel_height` (c) on the side face; from
  there to the top of `size` the bead lies on the side face. At 0 nothing is
  cut out of the first part.
- **A fillet's gap**, `gap_height` (g) high along the second part's face,
  goes from the bevel to `gap_depth` (t) under the first part, at least the
  `penetration`. With t as deep as the penetration there is no gap. A
  solid bead cuts bevel and gap out of the first part. The gap needs a
  `penetration`; neither bevel height nor gap goes with a fillet's `root_gap`.
- **A groove's gap** goes on from the root, as wide as that is, down to
  `gap_depth` (t) below the surface, at least `size`, and is cut out of both
  parts. Along a seam, and between parts that stand apart, the gap there is the
  one that is filled. It needs a root gap or a gap between the parts, and does
  not go with `side` `both`.
- **`fill_gap`**: the bead fills the gap; `false` leaves it empty, cut out of
  the parts all the same.
- **`contour`**: the bead's face is an arc through both its toes,
  `contour_height` (h) out of the straight line between them (`convex`) or into
  the bead (`concave`, `fillet` only). `convex` and `concave` need
  `contour_height`, the others have none. A groove's cap has its toes on the
  parts' surface `cap_overlap` (c) beyond the groove's edges and stands h over
  the surface at the joint; beside round faces, such as a rolled tube's, it
  ends on them. The arc is in the bead however it is made: extruded, revolved,
  swept, lofted, wrapped round a corner or drawn as a cosmetic bead's outline.
  Left out, the face is flat and the [weld's symbol](drawing-annotations.md#propose_drawing_welds)
  has no contour; `flush` is as flat and is written into the symbol.

The section and the volume of the [`welds`](#welds) query have the filled gap
and the contour in them. A cosmetic bead changes no part here either.

Refused in words: a field for another kind ("only a fillet weld has a bevel
height or a gap height", "only a fillet or groove weld has a contour", "a
groove weld's contour is flush or convex", "only a convex groove weld has a cap
overlap"), fields that do not go together ("a fillet weld's gap under the part
needs a penetration", "a fillet weld across a root gap has no bevel height and
no gap under the part", "a groove weld on both sides has no gap depth and no
gap to leave empty", "a convex or concave weld needs its contour height"), a
value out of its range (named with the range), a gap that is higher than its
bevel in a slanted corner or reaches out of the part, "the weld's gap depth is
deeper than the parts", "a gap depth deeper than the groove needs a root gap or
a gap between the parts", an arc of more than half a circle or one that would
run into a part, and a cap whose toes find no surface ("the weld's cap does not
end on the parts' surface; make its overlap or the groove smaller").

#### Weld symbols from the model's welds

The symbols proposed from the model's Weld features (`propose_drawing_welds`
with `"from_model": true`):
[`propose_drawing_welds`](drawing-annotations.md#propose_drawing_welds).
welds that are not built or not in the design; all in one undo step.

#### Implementation of weld

<!-- mcp: internal -->

`core/model/src/features/weld.rs` (the joint edges, sections, pieces,
corner wraps and `WeldRuns`; `MAX_SIZE`, `MAX_PIECES`, `MAX_ANGLE`,
`ON_PART`), `weld/contour.rs` beside it (the arc, a fillet's bevel and gap, a
groove's gap and cap), `core/model-api/src/welds.rs` (the `welds` query and the lists'
`welds`), `core/model-api/src/drawing_welds.rs` (`from_model`),
`app/commands/WeldCommands.cpp`, `app/build/BuildLists.cpp` (the Welds
tab). Tests: `core.model` (`weld.rs`'s unit tests: sections, pieces, loops,
a corner's wrap, the fields per kind), `core/model-tests/parts`
(`weld_tests.rs`: each kind on two plates and a frame of square bars with
the mock kernel, the `welds` query and the lists, a cosmetic bead,
refusals, an edit followed), `core/model-tests/drawing-views`
(`model_weld_symbol_tests.rs`: a symbol from the model's weld), `cli.weld`
(volumes with OCCT, also of beads and parts with a gap and a contour), the UI
tests `app.ui-weld` and `app.ui-weld-figure`
(the panel's figure, two legs, penetration and bevels, the beads' names), and
`app.ui-windows-weld` and `app.ui-macos-weld`.

## Commands

### reorient_design

Reorient Design turns the whole design by 90, 180 or 270 degrees about
the origin's X, Y or Z axis, for a design started on the wrong origin
plane. One undo step, `Reorient Design`:

```json
{"cmd": "reorient_design", "axis": "x", "degrees": 90}
{"cmd": "reorient_design", "plane": "xz"}
→ {"turn": "90 degrees about X", "matrix": [[1, 0, 0], [0, 0, -1], [0, 1, 0]],
   "features": ["Sketch1", "Plane1", "Sketch3"], "moves": ["Move1"],
   "occurrences": [], "views": 1, "analyses": 0, "lights": 0}
```

- `axis` (`x`, `y`, `z`) with `degrees` (90, 180, 270; -90 is 270),
  counter-clockwise looking against the axis; or `plane` (`xz`, `yz`):
  the turn that takes that origin plane's frame onto XY's (XZ: 90 about
  X, YZ: 270 about Y). `xy` and other turns of nothing are refused.
- The result: `turn` (in words), `matrix` (the rotation's rows), the
  `features` whose definitions it rewrote, the `moves` it added,
  `occurrences` whose placements it turned, and the counts of turned
  named `views` (with the Render workspace's shots), section `analyses`
  and `lights`.

#### What Reorient Design rewrites

The turn is a rewrite of the definitions, not a move. Every component
that is not linked from another file turns in its own coordinates, so
that its origin planes are where the turned design wants them:

- References to the origin's planes and axes become their turned
  counterparts: the origin datum the turn takes them onto, frame and
  sense included (XZ turned 90 about X is XY), else the fixed plane or
  axis there (XY turned 90 about X faces -Y: `{"origin": [0, 0, 0],
  "normal": [0, -1, 0], "x_axis": [1, 0, 0]}`; the Z axis runs along
  -Y). Fixed planes, axes, points and paths turn, and so do the positions
  and directions definitions keep (a hole's points, a split's direction,
  picks of surface features, a Move's and a Move Face's matrix,
  construction geometry given by coordinates, joint frame overrides, an
  Isoparametric Curve's At Point point).
- A Move's or a Move Component's x, y and z go with their axes; a value
  of an axis the turn reverses is negated (its own dimension parameter;
  one that other values or features use refuses the command). A free
  move by values keeps its values and gets turned `axes` and pivot
  ([Free move by values and its
  pivot](#free-move-by-values-and-its-pivot)).
- An Emboss's Along Axis and Around count along its face's axis made to
  point towards +Z of the component (else +Y, else +X): where the turn
  takes that direction to the other sense (a rod along +Z turned to lie
  along -Y counts along +Y), both are negated as a Move's values are.
- A sketch on an origin plane goes onto the origin plane the turn takes
  its plane onto, with its own frame (`frame`) set so that its geometry
  turns with the design, not mirrored. A sketch on a face or a
  construction plane keeps its plane; where the plane's frame follows the
  model axes (a face's x axis is the model's X projected) its own frame is
  set from the turned design's evaluation so that it stays turned with the
  design. A sketch that only solves in its turned frame (a projected line
  that a constraint keeps vertical lies horizontal while its plane's frame
  is not yet corrected) gives no frame to correct by; its frame is then
  read from the turned design up to it with its constraints and
  dimensions left out.
- A 3D sketch turns as a planar sketch does: on an origin plane it goes
  onto the plane the turn takes that one onto, with the own `frame` that
  turns its points (they keep their places in the sketch, `at`, and turn
  in the design, `position`); on another plane its own frame is corrected
  from the turned design. Its mirrors' and patterns' references
  (`{"reference": …}`) are rewritten as the body features' are (an origin
  plane or axis becomes the one the turn takes it onto, `"x"` turned 90
  degrees about Z is `"y"`, or the fixed plane or axis there with its
  sense; the sketch's own frame axes, `{"frame": …}`, turn with it), so
  each copy stays with its original.
- An imported body (a base feature) gets a Move right after it that turns
  its bodies about the origin, named by their own ids (a body kept after
  Find Repeated Parts took copies out keeps its number, `F1.b2` in the
  second place). A base feature that joins, cuts or intersects is
  refused; one without bodies, which only removes the bodies it replaces,
  gets no Move. A body the kernel's checker finds invalid (an imported
  shell that is not connected) turns as it is.
- The pieces of split faces (`F2:side(c1[c4,c2])#1`) and the edges
  numbered between the same two faces (`E{…}#1`) are numbered by the
  kernel in a geometric order, which the turn changes: references to them
  (also inside other names, `F5:fillet(E{…#1…})`) are renamed after the
  turned design's numbers, each piece to the one where the turn takes it
  (its box; an edge's middle), feature by feature.
- A body's own grain direction and direction down onto the print bed turn
  with the body, so that they run along the same edges of it ([Directions
  of a moved body](#directions-of-a-moved-body)).
- Occurrences' placements turn in both coordinates they join
  (`R · T · R⁻¹`; an occurrence of a linked component `R · T`), so a
  component placed at the identity stays there; joints, constraints and
  links between components follow from them.
- Named views, section analyses' planes and the lights placed in the
  design (not those that follow the camera) turn; what split features
  remember of their pieces turns with them. Image references' planes
  turn as section analyses' do, and comments' free points (`at`, in
  their components' coordinates) and last known places turn with the
  design; comments on faces, edges and bodies follow their targets by
  name. Other topics' entries say how the turn treats their own objects.
- Faces, edges and bodies keep their names; nothing else is renamed.

#### Reorient Design's check and refusals

The command computes the turned design and refuses it, naming them,
when a feature that built would fail (a Move it adds too), or a body
(its bounding box and centre of mass) or an occurrence would not be
where the turn takes it; the document is then as it was. Rules of the
model axes that a definition cannot carry (a cylinder's axis pointing
along its largest component, a joint frame's default x axis) can make a
design refuse a turn so. The refusal says where:

- a feature with its component and error: `Reorient Design cannot turn
  the design: Fillet3 (in Part) would fail: …`, an added Move after the
  base feature it turns: `Move1 (after Base1, in leg) would fail: …`;
- a body with its component, the first feature after which it is not its
  old self turned (a Move added after a base feature counts with it) and
  how far: `Reorient Design cannot turn the design exactly: Body17 of leg
  (made by Base1) departs from the turn after Extrude2: its centre is
  412.000 mm and its box up to 500.000 mm from where the turn takes it`.

The application previews it on a command checkpoint (`begin_command`,
`restore_command` for each choice, `discard_command` on OK) and logs the
bodies' boxes afterwards
([Reorient Design in the app](../../../../app/COMMANDS-2.md#reorient-design)).

#### Implementation of reorient_design

<!-- mcp: internal -->

- `core/model/src/reorient.rs` (the turn and the rewrite of definitions;
  `Turn::reference`, `turn_pattern_refs`, `turn_move`),
  `core/model/src/document/reorient.rs` (the command and its checks;
  `frame_fixes`, which takes planar and 3D sketches).
- Tests: `core/model-tests/files-designs/src/reorient_tests.rs` (mock
  kernel), `cli.reorient_design` (`tools/cli/tests/reorient_design.json`,
  OCCT), `cli.reorient_pieces` (a split face's pieces renumbered by turns,
  also of a turned design), `sketch3d_pattern_5038_tests`
  (`model-tests/api`: a 3D sketch with a rectangular pattern and a mirror
  turned, every point's place in the sketch kept, the references
  rewritten, one undo step) and `iam.corpus_reorient.<part>`
  ([tools/cli/reorient-corpus.cmake](../../../../tools/cli/reorient-corpus.cmake):
  the test files' assemblies c71542a1 and 1dc60c2a under
  `MITCAD_IPT_CORPUS`, skipped without them; in nine parts, each a
  design's import and three turns or two).

### clone_body

Makes a clone of a body at the timeline marker as a component of its own:
Move/Copy's copy that does not move, followed by Component from Bodies on
the copy, in one undo step.

| Command | Fields | Result |
|---|---|---|
| `clone_body` | `body` (it must exist at the timeline marker, in a component that can be changed) | `feature` (the copy step, a `move` with `copy` and the identity), `body` (the clone, `<feature>.b0`), `body_name`, `component_feature` (the `component_from_bodies` step), `component`, `name`, `occurrence`; undo step `Clone Body1` |

```json
{"cmd": "clone_body", "body": "F2.b0"}
```

- Both steps go in at the marker, in the body's own component, whichever
  component is active; the new component is made inside it, placed where
  the body is (the identity), with one occurrence, and named after the
  clone (`Body2`; a taken name gets ` (1)`, as Create Components from
  Bodies names it). A new component of a component that takes none goes
  beside it as a new-component feature's does (the design policy).
- The copy reads the source as the timeline leaves it at the copy step: a
  change of a step before it changes both bodies; a step after it on one
  of them (a feature on the source in its component, or on the clone in
  the new one) changes that body only. With the marker rolled back, the
  source's later steps stay the source's.
- A copy that does not build (the body is not there at that step, its
  shape failed) is refused, `the body could not be copied at this step of
  the timeline`, and nothing stays. A body the marker does not reach: `the
  body does not exist at the timeline marker`.
- The design file stores the two steps as they are (`move` and
  `component_from_bodies`); nothing else is saved.
- [`body_timeline`](#body_timeline) lists the steps that make and change
  the source and the clone.

#### Implementation of clone_body

<!-- mcp: internal -->

`core/model-commands/src/document/body_clone.rs` (`Document::clone_body`,
`Document::body_timeline`), `core/model-api/src/body_clone.rs`. Tests:
`core/model-tests/assembly/src/clone_body_3834_tests.rs`.

### paste_bodies

Pastes bodies that [`copy_bodies`](#copy_bodies) gave, from this design or
another, as independent bodies: one base feature at the timeline marker in
the active component.

| Command | Fields | Result |
|---|---|---|
| `paste_bodies` | `bodies` (as `copy_bodies` gave them), `source` (a label) | `feature` (the new base feature), `feature_name`, `bodies` (one per copied body, in their order), `names`, `component` (the active one); undo step `Paste Screw` or `Paste 2 Bodies` |

```json
{"cmd": "paste_bodies", "source": "Hardware", "bodies": [{"name": "Screw", "brep": {"format": "occt", "compression": "zlib", "size": 4211, "data": "eJ…"}}]}
```

- **What it makes.** One [base](#base) feature with a body of each copied
  body (no link, no history; its `source` is the copied design's name, a
  label only). The copied design's coordinates are the active component's,
  so the bodies keep their placement relative to one another. Each body
  takes its name (`Screw (2)` when a body of the design has that name
  already, so no body there changes its name); its material and
  appearances, and the filament materials of its painted faces, come into
  the design as a linked design's do ([Materials of inserted
  components](linked-designs.md#materials-of-inserted-components)):
  a built-in or library one, and one the design already has equal to it,
  are used as they are; another one comes in with a free id and name. Its
  own [grain direction](build.md#a-bodys-grain-direction) and its [print
  orientation](printing.md#a-bodys-print-orientation) come with it: a
  direction runs along the same edge of the pasted body as in the copied
  design, a print bed face is the same face of it. A body given without
  `grain`, `print_bed_face` and `print_down` has none of its own. One
  undo step. The bodies are ordinary bodies: Move, Combine and the other
  features take them. A wing with `reference` is only a reference here too
  (out of the mass and the parts list) while a body of its structure, with the
  same `wing`, is among `bodies`; without one it counts as any body.
- **Refused** in words, nothing changed: nothing to paste (`nothing was
  copied to paste: copy bodies or components first`), an active component
  that cannot change (a linked one, the assembly around a design edited in
  place: their own refusals), a body without its shape data (one kept in a
  project's store only: `a copied body has no shape data: copy the bodies
  again`) and data that is no body (`a copied body could not be read: copy
  the bodies again`).
- In the application: Copy on body and component rows of the Browser and
  on bodies and components selected in the view, Paste on the active
  component's row or over empty space in the view, in any design window
  ([app/COMMANDS.md](../../../../app/COMMANDS.md), "Copy and Paste of
  bodies between designs"). A copy of chosen parts with their history is
  `insert_component` with `link: false` and `parts` ([A copy of chosen
  parts of a design](#a-copy-of-chosen-parts-of-a-design)); components with
  their history go with
  [`paste_components`](#components-copied-into-another-design).

#### Implementation of the body copy and paste

<!-- mcp: internal -->

`core/model/src/document/body_paste.rs` (`Document::copy_bodies`,
`Document::paste_bodies`, `CopiedBodies`),
`core/model-api/src/body_paste.rs`. Tests:
`core/model-tests/assembly/src/body_paste_4094_tests.rs` (a screw and a
nut's occurrence copied and pasted into another design at their relative
placement with their material and appearance and the filament material of a
painted face, one undo step, Combine › Cut
with them, the design copied from unchanged; an occurrence pasted as its
visible bodies; a board's grain direction and print orientation out of a
turned component; the refusals),
`core/model-tests/features-construction/src/wing_7391_tests.rs` (a wing with
and without its structure), the Linux UI test ui-body-paste.

## Queries

### copy_bodies

Copies bodies and occurrences of the design as data that
[`paste_bodies`](#paste_bodies) pastes into this design or another.

| Query | Fields | Result |
| --- | --- | --- |
| `copy_bodies` | `bodies` (each `{"body": "F2.b0", "occurrence": "O1/O4"}`: a body where it is shown; `occurrence` empty or left out for a body of the root), `occurrences` (occurrence paths, uids or names: their visible bodies) | `source` (the design's name), `count`, `names` (the bodies' names), `bodies` (each `name`, `brep` (its shape placed in the design's coordinates, the B-rep data as a base feature writes it), `mesh`, `material` and `material_appearance` (the material the design gives it and its default appearance there, as definitions), `appearance` (its own appearance or its component's, as a definition), `face_appearances` (the faces that show another appearance than the body, by their place among the body's faces), `face_materials` (the [filament materials](app-and-agents.md#filament-materials-of-single-faces) that some of those faces have of their own, by the same places, each `material` and `material_appearance` as the body's; left out when there are none), `grain` (its own grain direction, `[x, y, z]`, a unit vector in the design's coordinates as `brep`; left out without one), `print_bed_face` (its print bed face by its place among the body's faces) or `print_down` (its print orientation when it is a direction, as `grain`), `reference` (true for a wing copied with a body of the [Wing Structure](#wing-structure-ribs-and-spars) that stands in its place) and `wing` (the same number for that wing and its structure's bodies)) |

```json
{"query": "copy_bodies", "bodies": [{"body": "F1.b0"}], "occurrences": ["O1"]}
```

- **What it takes.** Each chosen body where it is shown (a hidden one
  too), and the visible bodies of each chosen occurrence (with those of the
  occurrences inside it), each once, as they are placed at the timeline
  marker (the evaluated placements), in the order chosen. The design does
  not change.
- **Directions.** A body's own grain direction and a print orientation that
  is a direction are turned as its placement turns the shape, and not moved.
  A print bed face stays a face (a linked design's body gets a direction
  instead), so it follows the pasted body when a later Move/Copy turns it.
  A piece of a Split for the print bed takes along the direction it has from
  the split body. Left out: a print orientation the body cannot lie by (its
  face is gone or not planar, a surface body), and a Build panel's Grain,
  which is the panel's and not the body's own.
- **Kept anywhere.** The answer holds the shapes' data and the definitions
  of their materials and appearances, so it can be kept (the application
  puts it on the system clipboard) and pasted into this design or another,
  also after the design copied from changed or closed; nothing refers back
  to it.
- **Refused** in words: nothing chosen (`choose the bodies or components to
  copy`), a body or an occurrence the design does not have at the marker,
  and a choice that shows no body (`what is chosen shows no bodies to copy:
  show the bodies to copy first`).

### body_timeline

The steps of the timeline that make and may change a body, with what they
use.

| Query | Fields | Result |
|---|---|---|
| `body_timeline` | `body` | `body`, `name`, `features` (feature uids in timeline order), `component` (the component the body is in after the last of them) |

```json
{"query": "body_timeline", "body": "F4.b0"}
```

It lists, over the whole timeline (also after the marker): the step that
made the body; every later step that may change it, classified by
definition as a recompute's final bodies classify them (the bodies a step
names, any body of its component, any body at all), following the body
into the component a `component_from_bodies` on it makes; and, step by step
backwards, what each of those uses (its referenced features: a sketch,
construction geometry, the creator of a body it reads with that body's own
steps before it), in any component. After [`clone_body`](#clone_body) the
source's list holds the copy step (it names the source); the clone's holds
the source's steps through the copy, the copy and the component step. A
body that no step made is refused. The application's timeline filter on a
body (Show in Timeline Only on a body's row) shows these steps and the
joints that place the body's component.

#### Implementation of body_timeline

<!-- mcp: internal -->

`Document::body_timeline` in `core/model-commands/src/document/body_clone.rs`; the
classification is `core/model/src/recompute/final_bodies.rs`'s. Tests:
`core/model-tests/assembly/src/clone_body_3834_tests.rs`.

### welds

Lists the design's [weld](#weld) features in timeline order with their
totals (the welds that are built).

```json
{"query": "welds"}
```

```json
{"count": 1, "length": 200.0, "volume": 2500.0, "mass": 0.019625,
 "welds": [{"uid": "F3", "name": "Weld1", "kind": "fillet", "side": "arrow", "bead": "solid",
            "process": "135", "size": 5.0, "leg2": 5.0, "penetration": 0.0, "corner": 90.0,
            "body": "F2.b0", "other": "F1.b0",
            "parts": ["Body2", "Body1"], "status": "ok", "joints": 2,
            "edges": ["E{F2:side0|F2:side1}", "E{F2:side1|F2:side2}"], "welds": 2, "spots": 0,
            "all_around": false, "length": 200.0, "section": 12.5, "volume": 2500.0,
            "material": "Steel", "mass": 0.019625}]}
```

A row's `status` is `ok`, `error` (with the `error` a person reads),
`suppressed` or `rolled_back`; a weld not built has no joints, length,
volume or mass. `length` is the welds' total length along their joint
edges (mm, spots 0), `section` the bead's section (mm², a spot's nugget's
round section), `volume` the filler metal's (mm³: a solid bead's as the
kernel measures it, a cosmetic one's its section along its length and round
its corners; spot and stake welds lay none), `mass` the filler's (kg) of
the density of the first part's material (steel when it has none),
`all_around` whether the joint edges close a loop, with no gap along them. A
fillet that leaves places of its joint out
([below](#fillet-welds-leaving-a-flat-out)) has them as `gaps`,
each its `length` along the edge (mm) and its middle `at`; they are in no
length, volume or mass. A fillet's row has its
second leg `leg2` and its `penetration` (also where the definition leaves
them out), its `root_gap` where it has one, its `bevel_height` and
`gap_height` where the definition has them and, when built, the `corner` it lies in (degrees between the
parts' faces); a groove's its bevel angles `bevel1` and `bevel2`, their sum
`angle` (degrees), its root gaps `root_gap1` and `root_gap2` on the two
sides of the joint and their sum `root_gap` (mm) and its `cap_overlap` where
the definition has it. Either has `gap_depth`, `contour` and `contour_height`
where the definition has them, and `fill_gap` when it is `false`. An intermittent weld has
its `weld_length`
and `pitch`, a spot weld's its `pitch`.

`parts_list` and `build_cut_list` take `"welds": true`: their answers then
carry the same rows as `welds` beside their own (the Bill of Materials' and
the cut list's exports list the welds after their tables).

## Bodies

What holds for bodies whatever feature makes them: where their material
and look come from, which feature last set them, and what copies of
designs bring along.

### Material and appearance of new bodies

A body's material and appearance are stored by its id; a new body that a
feature makes from another body has none of its own. The feature's result
records the body each such new body was made from: the copies of a
Rectangular, Circular or Path Pattern and of a Mirror of bodies (also
copies joined with Combine Any that stay apart, and the copies a pattern of
patterns makes of the bodies they copied), Move/Copy's copies with `copy`,
and the pieces with new ids that a split, a cut or a combine gives a body
(Split Body's further pieces, Combine's extra pieces, the pieces a cut
leaves).

Until it gets one of its own, such a body takes the material and the
appearance of the body it was made from, each on its own and live: a copy
of a copy follows the chain back, a later change of the source changes the
copies, and nothing is written into the copies' attributes, so undo,
saving and reopening keep only what the user set. Everything that reads a
body's material or look follows it: `body_material` (its `source` is
`body`, with `made_from`: the body whose material it is), the shaded and
rendered views, the picture, the 3MF, glTF, USDZ and URDF colours, the
print settings, the masses, Center of Mass and the lists. The `bodies`
query gives such a body's `material` and `appearance` as it takes them,
with `made_from` (the body it was made from) while it takes either from
there, and also: `material_from` (the body whose material `material` is,
when the body has none of its own and takes its source's);
`default_material` and `default_material_from` (the material the body
takes once its own is cleared, `set_body_material` with no material, and
the body it comes from, when a body it was made from names one; left out
otherwise: it then takes its component's default); `appearance_from` and
`default_appearance_from` (the same of its appearance; left out: its
material's look). The Material tool reads them: a body with
`material_from` has no material of its own (the picker starts on
**Default**), and when every picked body has the same `default_material`,
the picker's **Default** entry names that material (**Default (Wood -
Oak)**), its line the body it comes from, in the place of the root's
default; the Appearance tool likewise with `appearance_from` and
`default_appearance_from`.

A copy's own material or appearance (`set_body_material`,
`set_body_appearance`) stays its own through edits of the pattern and
reopening; a copy the pattern makes anew (a larger count) takes the
source's. `set_body_material` with no material and the material's
appearance (`replace`, or left out on an appearance not set by hand) on
such a body clears its appearance too, so that it takes its source's
material and look again. An [envelope](#envelope) takes its source's
appearance once, when it is added, and finds a copy's appearance through
its source.

### Looks and names of linked bodies

A design inserted linked (`insert_component` with `link`, also with its
components, in its options, or as chosen parts) gives each of its shown
bodies what it shows there ([materials of inserted
components](linked-designs.md#materials-of-inserted-components)).
A body that the design made from another one and that has no material or
appearance of its own there ([new
bodies](#material-and-appearance-of-new-bodies): a
Move/Copy copy, a pattern's or a mirror's copy, a split's piece) is given
the material and the appearance of the body it was made from, read from
the evaluated design (the chain followed back); its own, a component's
default material and a face's appearance keep their order and rules. The
library parts and the derived parts of a design linked with options read
their bodies' looks the same way. A later change of the design's source
body reaches the copies through `update_link` and `update_links`, and an
appearance or material set on a linked copy in this design stays, as for
any linked body.

Each linked body is named after its body in the design (written into
`body_names` when the link is made, also by Replace with a Link): the
`bodies` query and the Browser show `Shutter Outline`, not a generated
`Body<n>`. A generated name of the
design is not given. Names stay unique within a component as `rename_body`
asks: a name another body of the component has gets the next numbered one
(`Louver (2)`); two components, two links of one design among them, may
have bodies of one name. When the link is read again, a body whose name is
still the one the design gave it (or a numbered one of it), a generated one
or none takes the design's current name; a name given with `rename_body` in
this design stays. A file link whose bodies show a generated name, or none,
where the design names them is read again once by `update_link` and
`update_links` although its file is unchanged, with the line `<component>
takes the body names of <file>`; it then takes its copies' looks too.
Library parts (named after their designation) and linked boards (named
after their layers) keep their naming.

### The last feature of each body

`{"query": "bodies", "last_features": true}` adds each body's
`last_feature`: the last feature before the marker whose result set the
body (made it or changed its shape: the box that made it, a fillet, a
move, a join that kept it), `"F4"`. A body that no feature before the
marker set (none such at the marker) has no field. Without `last_features`
the field is left out. The application asks for it with the browser's
snapshot: while a body, or a face, edge or vertex of it, is selected in the
view, the timeline marks the feature that made it, and a face whose name
gives its creating feature (`F3` of `F3:side(c1)`) marks that one instead
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Selection"). The model
reads the results' change heads only, so results read from the result store
stay packed.

### Bodies that differ from their component

The Make tab marks the Browser rows of the bodies whose material or print
settings differ from their component's. The query
`{"query": "make_differences"}` lists them:

```json
[{"body": "F2.b0", "name": "Body1", "material": "ABS",
  "print": ["Walls", "Process profile", "gcode_comments (PrusaSlicer)"]}]
```

- `material`: the name of the body's own material when it is not the one
  its components give it in one of its placements (the nearest component's
  default up the occurrence path, else the root's, else the built-in
  default, as `body_material` takes it); null when it has none of its own
  or the same.
- `print`: what the body itself sets of its print settings, in its
  property sets' order: a printer or process value by its plain name
  (`Walls`), a profile choice as `Printer profile` or `Process profile`, a
  slicer's own key with the slicer's name. `Print Filament` is the
  material's and is not listed.

A body with neither is left out; a design without such bodies gives `[]`.

### Body colours in STEP, IGES and OBJ files

`export` to a STEP, IGES or OBJ file writes every body in a colour, so
that a program reading the file shows the bodies as MitCad's view does
instead of in its own default. A body's colour is:

1. its entry in the command's `colors`, when given;
2. else its look as the view shows it: the display colour of its
   appearance (its own, else that of the body it was made from, as a
   pattern's copy takes its source's);
3. else the colour its import gave it (a STEP or IGES base body's);
4. else the look of a body without an appearance, the default appearance's
   light grey (`[0.8, 0.8, 0.8]`).

File › Export gives these formats no `colors`, so each body is written in
its look. Faces with appearances of their own are written in their colours
over the body's in STEP and IGES files ([Faces coloured on their
own](import-export.md#colours-of-step-and-iges-files)),
and a STEP file of the component tree gives each component's body its
colour the same way. MitCad's own STEP and IGES import reads the colour
back as the body's appearance (`Imported color <r> <g> <b>`), so a body
exported in the default grey comes back with an appearance of that grey.
3MF, USDZ, URDF and glTF colours follow their own rules, and BRep files
hold no colours.

### A copy of chosen parts of a design

`insert_component` with `link: false` and `parts` copies the design with
its history as a whole copy does, then keeps only the chosen parts, in the
insert's undo step. Every occurrence of the copy that is neither chosen,
nor inside a chosen one, nor holds one is deleted as Delete on its row does
(its joints go with it, what they placed stays where it is); the root's
bodies not chosen are taken out by a [`remove_body`](#remove_body) feature
at the end of the copy's timeline. The chosen parts keep the features that
make them. The [Notebook](app-and-agents.md#notebook) of a component left
out goes with it, its pages' to-dos and Named Places too; a page of a chosen
part that is pinned to one left out comes without the pin. A copy has a component's contents once for all its placements,
so a component placed more than once whose placements are ticked
differently is refused before anything changes: `a component placed more
than once in the design is ticked differently in its places; a copy has
what is in it once for all of them: tick it alike in each place`. A chosen
root body the design does not have at the end of its timeline is refused
and the insert taken back. `config` and `parameters` are refused for a
copy. In the application: Insert Component's Whole design / Choose parts…

```json
{"cmd": "insert_component", "path": "hardware.mitcad", "link": false,
 "parts": {"bodies": ["F1.b0"], "occurrences": ["O2"]}}
```

### A copy brings its library sources

A copy of another design's components (`insert_component` with `"link":
false`, and the importers' copies of other documents) brings the library
sources its derived parts are made from: a source the design already has
with the same library record, design and `build` is used, else the source
is added under the next free id (`S2`, …) and the copied parts refer to
that. So the copied derived parts (a frame's profiles) find their source,
and the saved design opens again. Undo takes an added source out with the
copy.

### Linked designs without bodies

`insert_component` linked whole (no `parts`, `parameters` or `config`) of a
design whose features before its marker make no bodies (only sketches, 3D
sketches, Curve Through Points curves and construction planes, axes and
points; a linked design of that kind inside it too) and that has at least
one of them takes it as a skeleton:

- The linked component is read only like any linked design, its link's
  feature a base feature without bodies (`linked_tree: true`). After it,
  each sketch and construction feature of the design (the root's and those
  of every shown occurrence of its components, in timeline order) is a
  feature of the linked component with the design's name and light bulb: a
  sketch on `xy` with its own `frame` where the design solved it, its
  curves and points with the design's ids and `fixed`, without
  constraints, dimensions, projections, patterns, offsets, blocks or
  equations (texts stay); a construction plane, axis or point as a `fixed`
  one. A 3D sketch (`spatial_sketch`) the design solved comes on `xy` with
  its own `frame` where the design solved it, its points and curves with
  the design's ids and solved values (normals, radii, spline end tangents),
  without constraints, dimensions, reference curves, patterns or planar
  records (texts stay); one the design could not solve is not brought. A
  Curve Through Points (`curve_through_points`) comes as a curve through
  fixed points (`{"point": […]}`) in the same order, with its `form` and
  each point's corner radius (a parameter owned by the linked feature), a
  spline's `start` and `end` against a fixed plane (`{"origin", "normal"}`)
  touching the support where the end met it, so its end directions are
  the design's; the places are read from the design's evaluation. Points
  made by Points from Coordinates come as fixed construction points, and
  the linked lines and curves end on them. Coordinates are the design's
  root's, or its one component's when the design is inserted as that
  component. The design's mount frames come as for any link. No new
  feature type or field is stored for them.
- The link records them in `references`: `{"top": bool, "items":
  [{"occurrences": ["O2"], "source": "F1", "feature": "F9", "gone":
  bool}]}` (`occurrences` the design's path to the feature's component,
  empty for the root's or the one component's own). Other features pick
  them through the rules for geometry of other components (`sketch.create`
  and `sketch.project` with `occurrence`, intersections, policies).
- `update_links`, `update_link` and Edit in Place read the file again as
  for other links: each recorded feature takes its new definition, name
  and light bulb in place (same uid); a feature the design gained is added
  after the linked component's last feature; one it lost is removed unless
  a feature outside the linked component refers to it, when it keeps its
  definition and `gone`; a sketch or 3D sketch so referred to keeps the
  curves and points the design lost (a curve only with its points), `gone`
  too. Each
  such feature gives the line `<component>: <feature> is not in <path> as
  this design uses it; it keeps its last geometry until the features that
  use it are given other geometry` at every read, also of an unchanged
  file. A file that cannot be read keeps everything (`… it keeps the
  sketches and construction geometry saved with the project`). Bodies the
  design gains come into the base feature.
- A design with bodies (also one that shows sketches or construction
  geometry), chosen parts, options and a copy (`link: false`, its history)
  are linked as other designs are; a design with nothing to link is
  refused (`has no bodies to show`). `link_check` finds a skeleton link
  back as any link. A copy keeps the 3D sketch's attachments, naming the
  copy's own features (and mapping an attachment's link as other links).
- Built on in this design: a 3D sketch's points attached to linked
  construction points or linked 3D sketch points (`{"datum": …}` or
  `{"sketch": …, "point": …}` with `link`), a Pipe or Sweep along that 3D
  sketch's curves, `sketch.project` of a linked curve with `occurrence`, and
  a joint's origin on a linked point follow the skeleton. Its user
  parameters come too ([A linked skeleton's
  parameters](linked-designs.md#a-linked-skeletons-parameters)).
  A Pipe, a Sweep
  or a Loft also runs along a linked curve or 3D sketch itself through its
  `datum_links` ([Paths on another
  component](linked-designs.md#paths-on-another-component)).

### Implementation of body sources and links

<!-- mcp: internal -->

- New bodies' sources: `FeatureOutput::made_from` (kept in the result
  store), `EvalContext::piece_ids`, `Document::made_from(body)`; the
  lookups `body_material`, `body_look`, `appearance_set_by_hand`,
  `Document::body_appearance`. Tests: `core.model.appearance`
  (`made_from_3103_tests.rs`: a pattern's copies of a body with a material
  and of one with an appearance, two sources with different materials, a
  copy's own material through an edit of the pattern, a save and a reopen
  and a larger count, the source's later change, Move/Copy's copies and
  Split Body's pieces).
- Linked looks and names: `core/model/src/document/linked_names.rs`
  (`give_linked_names`, `link_names_wanted`), `linked_looks.rs`
  (`source_look`), `made_from.rs` (`made_from_map`), the callers in
  `components.rs`, `link_tree.rs`, `link_tree_options.rs`, `link_parts.rs`
  (`give_chosen_looks`) and `link_updates.rs`; `BaseBody::name`. Tests:
  `core/model-tests/links/src/linked_names_looks_3623_tests.rs` (a flat
  link inserted twice, a source appearance change and rename with an
  appearance and a name given in the assembly, save and reopen; a saved
  link with generated names; a design linked with its components; chosen
  parts with a numbered name).
- The last feature: `Document::body_last_features`
  (`core/model/src/document.rs`), the `bodies` query
  (`core/model-api/src/lib.rs`). Test:
  `core/model-tests/api/src/body_last_features_tests.rs`.
- `make_differences`: `core/model-api/src/body_notes.rs`. Test:
  `the_bodies_whose_material_or_print_settings_differ_are_listed`
  (`core/model-tests/analysis/src/body_note_tests.rs`).
- Export colours: `core/model/src/exchange.rs`
  (`Document::export_look_color`, used by `export_bodies`). Test:
  `mitcad-model-tests-files-exchange` (`body_look_colors_3677_tests`).
- A copy of chosen parts: `core/model/src/document/copy_parts.rs` (`plan`,
  `Document::keep_copied_parts`) and its use in `insert_file_reusing`
  (`components.rs`). Tests: `core/model-tests/assembly/src/body_paste_4094_tests.rs`
  (a copy of a root body and an occurrence with their history, the rest
  deleted or removed, one undo step; an occurrence chosen inside another; a
  component placed twice ticked differently refused).
- Library sources of a copy: `DocState::bring_library_source` in
  `core/model/src/document/copy.rs`. Tests:
  `core/model-tests/links/src/copied_sources_tests.rs` (mock kernel: a
  frame with a library board copied into a new design and saved and opened
  again; into a design that has the board's source, and with another source
  under the same id).
- Skeleton links: `document/link_references.rs` (`bodyless_read`,
  `reference_read`, `reference_reread`, `plan_reference_update`,
  `apply_reference_update`), `insert_file_reusing`, `read_linked_design`,
  `apply_link_updates`; `assembly::LinkReferences`; `ExternalLink::feature`;
  the references of features outside the link: `References::features`.
  Tests: `core/model-tests/links/src/skeleton_links_3537_tests.rs` (a
  skeleton driving a component, moved and turned, and an assembly from a
  component placed away from the origin, through Update Link, undo, save
  and reopen; two skeletons in their one components through Update All
  Links; a removed plane and a lost curve kept while used, said again on
  open, an unused axis removed, a missing file; `link_check`; body links,
  copies and an empty design linked as other designs are). 3D sketches and
  curves: `linked_spatial`, `CurveRead`, `ReadResolver`, `curve_read`,
  `keep_lost_spatial` in `link_references.rs`, the copy's attachments in
  `document/copy.rs`; tests
  `core/model-tests/links/src/skeleton_curves_5436_tests.rs` (a skeleton
  of parametric points, a 3D sketch and three curves driving a part, moved
  and turned, through Update Link, opening and save and reopen, with a
  Pipe along a 3D sketch line attached to the linked points and a
  Projection Link of a linked curve; a joint on a linked point in an
  assembly; a skeleton of only a 3D sketch; a copy; a skeleton with a body
  showing a 3D sketch; lost 3D sketch geometry and a lost curve kept while
  used).

### Copies that share the components below them

<!-- mcp: internal -->

`Document::make_unique_sharing(occurrence, copy_also)` is Make Unique that
copies only the level that must differ: the occurrence's component with its
features and the occurrences placed in it, each of which places the
component it placed as it is, unless that component must differ. It must
differ when it, or a component placed in it, is in `copy_also` (the
caller's: the `.f3d` import names those it places, hides or finds bodies in
one placement at a time), is linked, made or given bodies by a feature, has
a feature after the timeline marker, or has a feature that read, in its
last evaluation, anything outside it (an assembly read, a Position, a
flexible occurrence's placements, a cut scope, a body, output or occurrence
of a component it does not place); such a component is copied with the
level, and the components below it are looked at the same way. The shared
components' features are not evaluated again.
`Document::fill_component_sharing(from, into, name, copy_also)` fills the
empty, placed component `into` with such a copy of `from`, a component of
the same design, and names it `name` (made unique). Both return what they
copied (the shared occurrences and features are not in it) and are one undo
step; `make_unique` copies everything below. References of the copied
features into a shared component keep its occurrences, bodies and names;
outer features whose paths lead through the occurrence follow the copy as
after `make_unique`.

The `.f3d` import fills a second arrangement of another document from the
first one's copy with it, and separates occurrences inside copies with it
(`core/import/docs/f3d-components.md`), so a copy neither copies the whole
document below it nor evaluates every copied feature again.

`Document::sharing_blocker(component, copy_also)` says why
`make_unique_sharing` and `fill_component_sharing` with `copy_also` copy
`component` rather than share it: the first of the rules above that it or a
component placed in it breaks, as a `SharingBlocker` naming that component
and, where a feature is the cause, the feature: `Named` (in `copy_also`),
`Missing`, `Linked`, `MadeByFeature`, `GivenBodies`, `ReadsAround` (the
feature reads the assembly around it, has no result or comes after the
marker) and `Reads` (the feature reads a component it does not place); None
when it can be shared. It changes nothing; the `.f3d` import's trace puts
it into words to say why a document's features are evaluated more than
once (`core/import/docs/f3d-components.md`).

Code: `core/model/src/document/shared_copies.rs`,
`DocState::copy_component_sharing` in `core/model/src/document/copy.rs`.
Model tests: `shared_copies_4905_tests.rs`, `shared_copies_4979_tests.rs`.

### Points and distances on display meshes

<!-- mcp: internal -->

`Kernel::points_inside` and `Kernel::boundary_distances` give the same
answers whether or not a body carries display meshes (the window meshes the
bodies it shows into their own faces; `mitcad-cli` makes none). Both calls
skip a solid or a face early when a point lies outside its box, and they
take that box from the surfaces and the edges' curves, never from a display
mesh: a mesh's box ends at its nodes, and OCCT widens it only by the
deviation it measured over the triangles, which is zero on a plane, so a
flat face's mesh box can end up to the display deviation inside a circular
rim. Split body, split for bed, pattern, weld, router edge, delete face,
sheet lofted cut, point cloud deviation and board design use these calls;
the segment crossings take their boxes the same way. No other box in the
analysis bridge (`core/cpp/bridge/analysis.cpp`) is built from a display
mesh: the edges' boxes and the face boxes come from the curves and
surfaces, and the section box from the trimmed faces, using a triangulation
only for a mesh body, whose faces have no surface.

Tests: `core.analysis_display_meshes.cylinder` and `.frustum`: a 100 mm
cylinder and a cone frustum 100 mm across its top, each meshed as the
window meshes at its Low refinement, asked for points inside and boundary
distances 1 µm (on the frustum, 3 µm) inside and outside the top rim, on
the side where the top face's mesh box ends short of the rim; both give the
answers of their unmeshed copies.

## Sketch commands

### A source edge merged or split

A model change can make one edge of several that lay on one curve (a disc's
rim that the corners of a prism touching it split into arcs, the corners
moved off it) or split one edge into several (a new face across it). A
linked projection of such an edge follows the edges on the same carrier of
its curve's kind, a circle or arc about one centre (its radius may change,
as for a resize) or a line on one line:

- its source is gone: the edges between the faces it lay between (each
  face as the shape names it at that point: its pieces, the whole face it
  was a piece of, or the face a sketch change renamed it as) whose curves
  are of its kind; its source's name finds the pieces instead (all of them
  of its kind, nothing of them like its curve): those pieces;
- they must all lie on one carrier, and its used points (those a
  constraint, a dimension or a curve outside the projection needs) must
  have one place: the piece that holds all of its used ends, of those the
  one that holds most of its ends;
- a line or an arc within that piece keeps its span where it was when an
  end of it is used, and becomes the piece otherwise; one that is not
  within it becomes the piece; an arc whose ends nothing uses keeps its
  span where several pieces would do (its centre has one place); a circle
  follows the circle through the pieces;
- an arc of what has become one whole circle becomes that circle when its
  ends are used by nothing (no constraint, dimension, curve, pattern or
  text) and nothing on the arc needs an arc (an arc length, a pattern, an
  offset or a text on it; Coincident, Tangent, Equal, Concentric,
  Symmetric, radius, diameter and the distances to a circle hold a circle
  as they hold it); its id and centre stay, and the sketch as it evaluated
  (what the `sketch` query shows and edits start from) has the circle
  without the arc's ends, so the next edit keeps it as a circle; with an
  end used, or something on it that needs an arc, it keeps its span on the
  circle. In a 3D sketch's kept projections (below) an arc always keeps its
  span: a 3D sketch's curves take only their points' places and radii from
  what they follow;
- it then follows without a warning, with an information notice, "the
  projection of an edge follows an edge on the same curve, which took its
  place when edges were merged or split" (its places the old and the new
  edge; the agents' text and `projections[].successor` name them); it
  follows again at every evaluation, so it follows the edge as that moves
  or is resized.

With none, or with several that leave its used points no one place, it
keeps its last geometry and warns that it is `lost`, and the sketch query
lists the edges that could have taken its place (`candidates`).
`sketch.project_again` with one of them as `successor` makes that edge the
projection's source and projects it again from it, as Project Again
projects one; without it Project Again refuses such a projection and asks
for one. The sketch query describes each candidate for a list a person
reads (`candidate_curves`, one per name in `candidates`): `{"type",
"length", "radius"}`, its curve of the projection's kind as projected onto
the sketch's plane (`line`, `arc` or `circle`; `radius` for an arc or a
circle; lengths in mm). The application's Project Again offers them so
([app/COMMANDS.md](../../../../app/COMMANDS.md)): a row per candidate that
says in words which edge it is, the edge painted while the pointer is over
its row, the chosen one the `successor`.

3D sketches follow the same way:

- a converted sketch's kept linked projections follow as a planar sketch's
  do, with the same information notice and `candidates`;
- a linked reference record (an attachment or a reference curve) whose edge
  is gone takes the edge between the faces it lay between (as above) when
  exactly one is there whose curve is a line, a circle or an arc, with the
  information notice "a reference of the 3D sketch follows an edge between
  the same faces, which took the place of its edge when edges were merged
  or split" (its places the old and the new edge; the agents' text names
  them); an attachment at an end or the middle takes none that is a whole
  circle, which has no ends. A 3D sketch keeps no last geometry of a
  record, so with several (or none) nothing says which: the record fails
  ("the edge does not exist at this point of the timeline"), the agents'
  text listing the edges that could have taken its place.

#### Implementation of a source edge's successor

<!-- mcp: internal -->

`core/sketch/src/successor.rs`, `core/model/src/features/projection_successors.rs`.
Tests: `core/model-tests/sketch-refs/src/projection_successor_tests.rs`
(with the mock kernel: an arc of a rim that became one circle, followed,
the hole on its centre with it, also when the disc moves, and the arc the
whole circle, kept so by an edit; the same arc with a used end, and with an
arc length on it, keeping its span; a circle split into arcs; a line split
in two, the piece that holds its used end; two edges on two lines, which
warn and are listed, and Project Again with one of them as its successor;
a 3D sketch's point at the middle of a gone edge, which follows the one
edge between the same faces and fails with two; a converted sketch's kept
projection that follows).

## Splits

How the features that leave a body in pieces name the pieces, and what a
split's or trim's extended tool is. `split_body`, `split_face` and
`trim_surface` themselves are described in their own entries
([face features](face-features.md#face-features-in-common), [surface modelling](sweeps-surfaces.md#surface-modelling));
[keep_pieces](#keep_pieces) keeps pieces a body already holds apart, and
[remove_body](#remove_body) takes a piece out of the design.

### Body ids of a split's pieces

A feature that leaves a body in several pieces (a Cut or Intersect of
`extrude`, `revolve` and the other profile features, of `box` and the
other primitives and of the copies of patterns and mirrors; a `combine`
cut; `split_body`; a cut's `cut_scope`) gives the body's id to one piece
and new ids of the feature (`F4.b0`, `F4.b1`, …) to the others. The first
time, the pieces come in geometric order (along a planar splitting tool's
normal for `split_body`) and the first keeps the body. The feature then
remembers each piece's volume and centre of mass, and later evaluations
give the ids by matching the new pieces with the remembered ones, so an
upstream edit that changes the order or the number of the pieces does not
hand a later feature's body (a `remove_body`'s, a fillet's, a combine's)
to another piece:

- A piece matches a remembered one when its volume is within a factor of
  two of it and its centre moved less than a quarter of the size of the
  pieces (the diagonal of their bounding box). The closest pairs are taken
  first (volume change and shift, each 1 at the limit, added); ties go to
  the remembered piece listed first, then to the piece first in geometric
  order.
- The body that was split keeps its id for the piece that matches it.
  Without one it takes the piece left that comes closest to it, and every
  later feature that names the body warns (timeline status `warning`):
  `body F2.b0 is now another piece of what Extrude2 split it into (volume
  40000 → 8000 mm³, centre moved 0 mm)`. The warning lasts while that
  result stands (until the split is evaluated again). When every piece
  matches another remembered piece, the body is gone.
- A remembered piece that no piece matches is not made: its id goes to no
  other piece, and new pieces get new ids. `remove_body` passes such a
  body by with a warning (`body F4.b1 is a piece Extrude2 no longer makes
  (its pieces changed): nothing to remove`); any other feature that names
  it fails with the same words. A piece like it that comes back gets the
  id again.
- A body left whole that never was in pieces is not remembered: when a
  later edit splits it, its pieces come in geometric order as the first
  time. Pieces the geometry kernel cannot measure also come in geometric
  order.
- The pieces of a surface body (`split_body`'s) are compared by their areas
  in place of volumes, never with a solid's; the warning then says `(area
  400 → 80 mm², center moved 0 mm)`.
- Sheet-metal cuts (`sheet_cut`) keep the geometric order.
- A `split_body` by a single plane also matches the pieces by their sides
  of the plane ([Split Body's pieces by
  side](#split-bodys-pieces-by-side)).

What a feature remembers is saved with it in the design file, so a design
opens with the ids it was saved with:

```json
{"uid": "F4", "name": "Extrude2", "type": "extrude", …,
 "split_pieces": [{"body": "F2.b0", "size": 70.71,
   "pieces": [{"body": "F2.b0", "volume": 40000, "centre": [25, 20, 10]},
              {"body": "F4.b0", "volume": 20, "centre": [54.5, 0.5, 10], "gone": true}]}]}
```

`body` is the body split (`pass` numbers the splits of one body when the
feature splits it more than once, as a pattern's copies do), `size` the
diagonal of the pieces' bounding box (mm), each piece's `volume` (mm³; 0 of
a sheet, which has its `area` in mm² beside it) and
`centre` (mm, in its component's coordinates), and `gone` for a piece the
last evaluation did not make. A file without `split_pieces` opens in
geometric order and takes it on its first recompute. The document takes
what each evaluation remembers without an undo step; it is an input of the
feature's evaluation like a parameter, and a result fits both what it was
evaluated with and what it leaves, so the recompute cache and the result
store reuse results.

### Split Body's pieces by side

A `split_body` whose tool is a single plane (no `more_tools`) gives its
pieces their ids as [Body ids of a split's
pieces](#body-ids-of-a-splits-pieces) says, and also by the side of the
plane each piece lies on (front along the plane's normal, judged by the
piece's centre of mass), so that a piece keeps its id however much its
size changes: a 40 x 50 x 30 mm box split by the xy plane keeps its lower
piece as the box's body and its upper piece as `F3.b0` when its length
becomes 20 mm (each piece 2.5 times smaller, beyond the factor of two of
the matching by measures) and 50 mm again, and a `shell` of the upper
piece at the cut face (`F3:split`) keeps building.

- The sides count when there is at most one piece on each side and the
  pieces the last evaluation made (the remembered pieces not `gone`) are
  one on each of the same sides, their remembered centres judged against
  the plane as it is. Each piece then takes the id of the remembered piece
  made on its side, also when its volume and centre would match nothing or
  another remembered piece.
- One exception: a piece that matches by measures a remembered piece
  `gone` on its side whose id is older than that of the piece made there
  (the body split, then the split's own ids by number) takes that older id
  back, and the newer id is gone. A parameter set back near the value at
  which the piece last had its first id gives it that id again, and the
  sides keep it from then on; opening such a design changes nothing (the
  piece matches its newer id exactly).
- Otherwise the matching by measures alone holds: more pieces on one side,
  a side without a remembered piece or a remembered piece without a piece
  (a piece truly removed, for example a `keep` side changed: its id is
  gone and a feature that names it fails, `body F3.b0 is a piece
  SplitBody1 no longer makes (its pieces changed)`), two remembered
  centres on one side (the plane moved past one of them) or a remembered
  centre on the plane. Splits by a face, a body, sketch curves or several
  tools, and the pieces of cuts, intersections, combines, patterns,
  mirrors and assembly cuts, keep that matching too.
- Nothing more is saved: the sides come from the remembered centres of
  `split_pieces` each time.

### The extended tool of a split or trim

With `extend` (the default), `split_body`, `split_face` and `trim_surface`
cut with their tool extended: a plane as a face across the bodies, a face
grown along its surface, and open sketch curves lengthened.

A preview of such a feature with a plane, face or sketch-curve tool shows
the tool as the feature extends it: the preview reports `"tool": true` and
`preview_tool_shape()` returns it (with `tool_instances`), so that a
display can show where the cut runs. It is the faces the operation itself
cuts with (the same construction), clipped to the box of the bodies split
(of every body of a `split_body` together) grown on every side by 5 % of
its diagonal, at least 1 mm; for sketch curves the swept curves (open ones
lengthened) clipped to that box. A `split_body` with further tools
(`more_tools`) shows every tool that is not a body, in one compound. Without
`extend`, with a body as the tool, or where the kernel cannot make it (a
tool that does not reach the box), there is none; the split itself is not
affected. The application logs its box (`Preview extended tool:`).

Only a preview makes it: it is made again for every preview of the
feature, also when the split's result comes from the cache, and is kept in
the preview's result, never in the feature's output, the cache or the
result store. Recomputes, commits (which reuse the preview's result) and
imports do not make it.

#### Extend Splitting Tool lengthens open sketch curves

Open sketch curves as the tool (curves that bound no region, swept both
ways along `direction`) are first lengthened chain by chain (a chain:
curves joined end to end), so a short sketch line beside a body splits it
where the line carried on would cut it:

- a **free end** of a chain (one no other chain's end meets) that lies
  inside the bodies' outline seen along the sweep direction (the line
  through it along the direction meets a body) is carried on;
- when both free ends lie outside that outline, both are carried on if the
  chain's sweep misses the bodies; a chain whose sweep meets them already
  crosses and cuts as drawn (the open chain of two lines that cuts a corner
  off a plate stays a corner cut);
- a line goes on along its direction, an arc of a circle or an ellipse
  along its curve (at most to the whole curve: a lone arc that never leaves
  the outline becomes its full circle, an arc in a longer chain stops a
  degree short of it), a spline by a straight piece along its end tangent;
  each end goes on until it has left the bodies' box (grown by 5 % of its
  diagonal, at least 1 mm) seen along the direction;
- closed chains, helices, ends where chains meet, and a chain the geometry
  kernel cannot measure stay as drawn.

The lengthened curves keep their names: the cut faces are
`<split>:split(<split>:side(<curve>))`, a spline's straight piece's `#k`
beside its own. With `extend` false the curves cut as drawn; planes, faces
and bodies are not lengthened. A line that, carried on, still passes beside
the body fails the split (`the splitting tool does not divide the body`).

Curves that bound regions cut as the regions' edges and are not lengthened,
with one exception, in `split_body`: where such an edge ends inside a body
(another curve crosses the chosen one there, for example the projected
outline of a face a little smaller than the body), the chosen curve goes on
past that end (drawn on, or lengthened with `extend`), and the edges leave
one of the bodies whole, the chosen curves themselves are swept as open
curves are, with the names of open curves' faces. A split the edges make
stays as it is.

### Split for the print bed

`split_for_bed` cuts a body larger than the printer's bed into pieces with
connectors (`connector`: `pins`, `dovetail` or `none`): see
[split-for-bed.md](../../../../docs/split-for-bed.md). The body is laid on
the bed by its print orientation first ([A body's print
orientation](printing.md#a-bodys-print-orientation)); its pieces and pins
take it as a direction, so the plates and the 3D print export lay them the
same way. A body without one splits as it lies in the design (−Z down).

### Implementation of the splits

<!-- mcp: internal -->

- Piece ids: `core/model/src/features/pieces.rs` (the matching, the sides,
  `piece_ids_first_own`, `gone_piece`, `warn_changed_piece`). Tests:
  `core.model` (`piece_ids_tests.rs`, including
  `a_cut_matches_its_pieces_by_their_measures_only`; `features::pieces`:
  the sides, a reporter's pieces, a saved design's repair, several pieces
  on a side, a side removed, a plane moved past a centre),
  `core/model-tests/features-surface/src/split_body_sides_3846_tests.rs` (a
  box resized 50 → 20 → 50 mm with its upper piece shelled, saved, reopened
  and resized again, undone; a kept side changed removes the upper piece
  and brings it back), `cli.split_body_sides_reported`
  (`tools/cli/split-body-sides-reported-test.py`, a reported design with
  the real kernel: as saved, repaired at 20 mm, 50 mm, reopened and resized
  again).
- Extended tool: `Kernel::extended_tool` (the OCCT kernel's
  `geometry::extended_tool`), made by `Evaluate::preview_tool` for the
  feature `Cache::preview` names while `Document::preview_state` computes,
  kept in `Recomputed::preview_tool`. Open curves: `extended_chains`
  (`core/model-leaves/src/features/tool_curves.rs`, the geometry of the ends),
  `extended_open_chains` and `curves_sheet`
  (`core/model/src/features/face_refs.rs`), `TrimSurfaceDef::curve_chains`
  (`trim_surface.rs`); the bodies' box and distances are the kernel's
  (`bounding_box`, `free_curves`, `extrude_sheet`, `measure_between`).
  Tests: `core.model` (`f2_tests.rs`, `surface_modelling_tests.rs`,
  `a_split_previews_its_extended_tool_past_the_bodies`,
  `a_trim_previews_its_extended_tool_past_the_body`, the unit tests of
  `tool_curves.rs`: lines, arcs, a spline, chains that cross, meeting
  chains, closed chains, a kernel that cannot tell), `geometry`
  (`test_split.cpp`), `cli.split_extended_curves_reported` (a line beside a
  cylinder with Extend on and off, a line ending halfway into a plate, an
  arc beside a plate, Split Face by a line beside the face),
  `cli.split_open_curves_reported`; a region's edge that ends inside the
  body: `resolve_split_tool` (`face_refs.rs`), `edges_stop_inside`
  (`tool_curves.rs`), `cli.split_curves_past_their_regions`.

### Mirrored asymmetric components

```json
{"type": "mirror", "objects": {"type": "components", "occurrences": ["O1"]},
 "plane": "yz", "about_centre": true, "mirror_images": true,
 "mirrored": [{"source": "O1", "component": "C2", "axis": 0}]}
```

A copy of a Mirror of components is an occurrence of the same component,
so it is the exact mirror image only of a component symmetric about one
of its own planes ([Mirror of components about the centre of their
contents](#mirror-of-components-about-the-centre-of-their-contents)). A
mirror with `mirror_images: true` gives a component symmetric about none
of them (the kernel tested its contents about at least one own plane and
found every one asymmetric: a plate with its edges rounded on one side
only) a **mirrored component** of its own, in the same command and undo
step as the command whose recompute found it (adding or editing the
mirror, or an edit of the source that made it asymmetric):

- a new component `<source> Mirrored` (made unique, `(1)`), holding a
  `derive` of the source's bodies made before the mirror, copied in the
  source's own coordinates (`from_component`: the source; [derive](sketch-projections.md#derive)),
  a `mirror` of the copies about its origin plane across `axis` (`yz`,
  `xz` or `xy`) and a `remove_body` of the copies, right after the mirror
  in the timeline; default names;
- `axis` (0 X, 1 Y, 2 Z) is the source's own axis most nearly along the
  mirror plane's normal as it is placed (X before Y before Z on a tie), so
  a source placed square to the plane gets a mirrored component placed
  without a turn;
- a source with occurrences of its own is mirrored as an assembly: each
  component placed in it gets a mirrored component (once, however often it
  is placed; one without bodies too), placed in the new component by
  `S₀ ∘ p ∘ S₁` (`p` its placement in the source at the marker, `S₀` and
  `S₁` the reflections across the two components' axes): where its image
  is. The placements follow the source's: the recompute after each edit
  (a move or turn of a component inside the source, a joint that moves
  one) places each of these occurrences where its source's image is now,
  in the same undo step;
- the mirror lists it in `mirrored` (`source`, the occurrence path;
  `component`; `axis`; `inner`, the occurrences placed in the mirrored
  components of an assembly, each with `source`, the occurrence it is the
  image of, `image`, `across`, the axis of its parent's mirrored
  component, and `axis`, that of its own; `deleted`, see below), and the
  copy, the same occurrence with step
  `[1, 0, 0]` (joints on it keep it, its number 1), becomes an occurrence of
  it, placed `R ∘ P ∘ S₀` (`S₀` the reflection across `axis` through the
  origin): the exact mirror image, on any mirror plane, also one of
  another occurrence (`plane_occurrence`). The mirrored component's bodies
  follow the source's (a fillet's radius, a size), and the copy follows
  the source's placement and the plane;
- the mirror's `infos` say it: `Bracket is symmetric about none of its own
  planes, so its mirror image is the component Bracket Mirrored, which
  mirrors its bodies`; the panel's preview (`preview_add`, `preview_edit`)
  makes the mirrored component in the previewed state and shows it.

A mirrored component goes with its mirror: deleting the mirror (its undo
step deletes the component, the components only it holds and their
features), an edit that no longer mirrors its source or `mirror_images:
false` drops the entry, and the copy is an occurrence of the source again.
A released copy (`release_pattern_copy`) keeps its component as an
ordinary one. An edit of the mirror that leaves `mirrored` out (the panel)
keeps the entries of the sources it still mirrors.

A mirrored component deleted by hand stays deleted: `delete_occurrence`
of the copy (Delete on `Bracket Mirrored:1` in the browser) deletes the
component, the components only it holds, their features and what depends
on them, in one undo step `Delete Bracket Mirrored:1`; so does any other
edit that leaves it out of the design while the mirror still mirrors its
source (a released copy deleted). The entry stays with `deleted: true`
(and no `inner`), the copy is the same occurrence, of the source again
(joints on it keep it), numbered on from the source's occurrences and
turned as a mirror without `mirror_images` turns it, and the mirror makes
no new mirrored component for that source, after a recompute, an edit of
the mirror or save and reopen. The mirror's `infos` say it: `Bracket is
symmetric about none of its own planes and its mirrored component was
deleted, so its copy is turned, not mirrored`. Undo of the deletion brings
the component back; an edit that takes the source out of the mirror drops
the entry, so that adding the source again makes a new one.

Refused: `mirrored` on a mirror of bodies, features or faces (`only a
mirror of components makes mirrored components`), an `axis` or `across`
other than 0, 1 or 2.

`mirror_images` (`true`, `false` or left out) is a version flag, as
`about_centre`: a mirror of components added or edited by a command
without it gets `true`; one read from a design file without it (a design
written before) keeps its turned copies until it is edited, and an
explicit `false` stays. A mirror of other objects keeps none. A kernel
that cannot test the contents about any plane makes no mirrored
component (the copy comes out turned, as before). Rectangular, Circular
and Path Pattern and Pattern at Points of components, the `.f3d` import's
component mirrors and Build's mount mirrors do not use this rule.

#### Implementation of mirrored components

<!-- mcp: internal -->

- `MirrorDef::mirror_images`, `mirrored`, `makes_mirror_images`,
  `settle_about_centre` (`core/model/src/features/mirror.rs`; the edit
  keeps `mirrored` in `Document::resolve`).
- `MirroredComponent`, `Unmirrored`, `mirrored_of`, `along_axis`,
  `reflection_axis` (which says whether the contents are symmetric),
  `place_copies` (`core/model/src/features/component_pattern.rs`); the
  evaluation's `Extras::unmirrored`.
- `DocState::take_mirrored_components` after the recompute in
  `Document::apply_inner` and `Document::preview_state`,
  `DocState::settle_mirrored_components` before it, the copies' component
  in `DocState::sync_component_pattern`
  (`core/model/src/document/mirrored_components.rs`,
  `document/point_patterns.rs`); `DeriveDef::component`
  (`core/model/src/features/derive.rs`).
- Following and deleting by hand: `MirroredOccurrence`,
  `MirroredComponent::inner` and `deleted`, `declined_mirrored`
  (`component_pattern.rs`); `DocState::follow_mirrored_placements` beside
  `take_mirrored_components`, `DocState::mirrored_copy` and
  `delete_mirrored_component` (`mirrored_components.rs`), called by
  `Document::delete_occurrence` (`document/components.rs`); the inner
  ids are renamed with the occurrences in `joints::remap_occurrences`.
  Tests: `a_mirrored_assembly_follows_moves_inside_its_source`,
  `a_mirrored_component_deleted_by_hand_stays_deleted`
  (`component_pattern_3111_tests.rs`).
- Tests: `core/model-tests/parts/src/component_pattern_3111_tests.rs`
  (`an_asymmetric_component_mirrors_into_a_mirrored_component_of_its_own`:
  an L with a one-sided fillet in XY, YZ and XZ, at the origin and turned,
  reopened; a symmetric L still an occurrence of the same component;
  `a_mirrored_component_follows_its_source_and_goes_with_its_mirror`: the
  fillet and a size changed, another plane, undo and redo, delete, another
  source; `an_asymmetric_assembly_mirrors_into_mirrored_components`),
  `cli.component_mirror_asymmetric_reported`
  (`tools/cli/component-mirror-asymmetric-reported-test.py`, the reported
  design with the real kernel: as saved, edited against a Mirror of Bodies
  by centre of mass, inertia and box, the fillet's radius changed,
  reopened).

## A move's points and its middle

The points of a move's motion (`point_to_point`'s `from` and `to`,
`point_to_position`'s `point`, `free_values`' `pivot_point`) take, besides
points, vertices, sketch points and circular edges (their centers):

- a straight edge: its middle;
- a planar face: its middle on its plane, the center of its area (all
  pieces of a split face), the same point as a joint origin's Face center
  ([Joint origins](assemblies.md#joint-origins)). A flat face whose surface
  is stored as a spline (within 1e-6 mm of a plane) is a planar face here
  too. A face that is not planar is refused when the move is evaluated
  ("the face is not planar: pick a planar face, an edge or a point").

Each may be picked in another component with its `*_occurrence` path, as
any point of a motion ([Points and axes picked in other
components](#points-and-axes-picked-in-other-components)). Other features
that take points keep their own rules: a face is a point only here.

`point_to_point` takes `origin`: `point` (the default, left
out of the definition: from `from`) or `middle`: the motion starts from
the middle of what moves, and `from` (with `from_occurrence`) is left out
(a definition with both is refused: "a move from the middle of what moves
has no origin point"). The middle is that of the box around

- a `move`'s bodies, where they are before the motion (curves alone have
  no middle: "what moves has no extent, so it has no middle: pick an origin
  point");
- a `move_occurrence`'s occurrences with what is placed in them, and
  every occurrence of the same component that a rigid group in effect
  before the move joins to one of them ([Rigid
  groups](assemblies.md#rigid-groups)): one panel of a column of four
  panels in a rigid group, moved from the middle onto a base's top face,
  takes the column's middle there, and the other three panels with it. A
  rigid group inserted before the move later, or a change of its members,
  evaluates the move again from the new middle.

`move_face` has no middle ("faces move from a point, not from the middle
of what moves: pick an origin point"). `along` keeps only one axis of the
motion as for picked points: with `"along": "x"` the column centers over
the face in X alone. A preview's `motion` reports the middle as `from`.

```json
{"type": "move_occurrence", "occurrences": ["O3"],
 "transform": {"type": "point_to_point", "origin": "middle",
   "to": {"body": "F1.b0", "face": "F1:top"}, "to_occurrence": "O1"}}
```

Move/Copy's panel (app/COMMANDS.md, "Move/Copy: points on edges and
faces, and the middle of what moves") gives these points and the Origin
choice. Code: `MoveOrigin`, `Moving`, `middle_of`, `moved_together` and
`placed_point` (`core/model/src/features/moves.rs`),
`resolve_move_point` (`geom_ref.rs`), `move_point_in`
(`point_pattern.rs`). Tests: `move_across_components_tests.rs`
(`core/model-tests/assembly`, the mock kernel: the pedestal's rigid group
from its middle onto a face's middle, also along X and saved and opened;
the middle without the group; a body from an edge's middle and from its
middle; Point to Position from a face's middle),
`move_middle_group_5642_tests.rs` (a rigid group inserted before a Middle
move, then one member taken out), `features::moves`
(`point_to_point_reads_older_designs_with_origin_point`).

## Tool bodies a join leaves apart

A `combine` join gives one body per disconnected piece of its union.
Where tool bodies end up in pieces of their own, the combine says which:
a remark as [above](#combine) (the
preview's `remarks` and `info` notices, the result of `add_feature` and
`edit_feature`; no warning, nothing on a recompute), one per kind, each
with the boxes of the pieces it is about as its places
(`{"kind": "box"}`), painted while the pointer is over the message. A
tool belongs to the piece holding most of its named faces; a piece that
holds no tool (a solid of a target that was several before) is not said.
Each piece of tools is asked whether it touches the target's piece
(`Kernel::touch_within`: Join's own contact test, which measures only
faces near each other; not how far apart they are, which is costly for a
target of thousands of faces):

| Kind | When | Remark (one tool; several: "3 tool bodies …, so they stay separate bodies …") |
|---|---|---|
| touching | within 1e-4 mm of the target's piece (or the document's join tolerance where larger) | "A tool body touches the target body only along an edge, a line or at a point, so it stays a separate body: bodies join only where they overlap or share a face. Make it overlap the target body a little to join it." |
| apart | farther | "A tool body does not touch the target body, so it stays a separate body. Move it onto the target body to join it, or leave it out of the tools." |
| not measured | a kernel that does not measure, or pieces past the 32nd | "A tool body stays a separate body: it does not overlap the target body or share a face with it." |

- A join that fused nothing and leaves no tool touching says "The bodies
  do not touch …" as before; one that fused nothing but leaves tools
  touching says the touching remark (and the apart one for the others).
- Bodies that are not tools are neither counted nor painted: a body left
  out of the selection is told from a tool that stayed apart.
- Nothing changes in the result: no gap is bridged and no tolerance
  grown; the union fuses what it fuses (bodies within the join tolerance
  that share a face), and each piece is a body as before. A join kept one
  body (`one_body`, an import's) and a sheet metal join say nothing of
  it.
- A piece that holds one tool alone is that tool as it was, and the
  target's piece is the union of the target with the tools that fused
  only: a tool touching the target along a line where their faces are
  tangent leaves neither body open there (where the union of them all
  split the narrow band they share between the two). A piece of several
  tools stays as the union made it; where the target's union made again
  comes out in a different number of pieces, the first union's pieces
  stand. Where no piece of tools touches the target's, the first union
  split nothing between them: the target's piece is that union's, and the
  union is made once.

Example: ribs 0.8 thick standing in planes
through a funnel's axis, with an edge on its outer wall, touch it along a
line (their faces are tangent to the wall there), and a tab extruded into
the rim overlaps it. A join of the funnel with three ribs and the tab
fuses the tab and leaves the ribs apart, each whole: "3 tool bodies touch
the target body only along an edge, a line or at a point, …", the three
ribs painted. A rib moved 0.3 mm into the wall fuses.

Code: `tools_left_apart`, `remark_left_apart`, `left_apart_message` and
`apart_kept_whole` (`core/model/src/features/combine.rs`). Tests:
`combine_left_apart_5701_tests.rs` (`core/model-tests/features-solid`, the
mock kernel: a tool apart in the preview and on apply, with its box; touching
tools, four and five of them, a body not picked left out; touching and distant
tools told apart; fully disjoint and fully joined; recompute, reopening and
Undo; one union and no distance where no tool touches),
`geometry.tool_contacts` (`touch_within`), `cli.combine_partial_join_reported`
(the reported funnel, the real
kernel: contacts, solid counts, volumes and closure before and after;
the four- and five-tool selections, the ribs alone, the tab alone, an
overlapping and a disjoint control; first it prints what the opened
design's features say and its bodies, the boolean trace and operands of a
feature the geometry kernel refused and, when a saved piece is missing,
after which feature an edge a sketch projects is lost; the spout's join
onto the funnel built by the exact join, not glued).

## Fillet welds round curved faces

A [fillet weld](#weld) whose parts' faces are curved, such as a branch
pipe welded round its seam on a main pipe, follows the faces themselves:

- **A toe on a curved face.** A toe a leg along a tangent lies off a round
  face by the face's bend (a 3 mm leg on a pipe 70 mm round: up to
  0.064 mm), more than the 0.01 mm a point may lie off a face, though the
  face bears it. Where the toe is not on the part's faces, the weld lays
  the leg on the face itself: the other part's face that runs on from the
  joint edge along `d1` (the face nearest a point 0.1 mm along, within
  0.01 mm of it), the first part's side face for the leg along `d2`. The
  leg goes from the edge in four steps in the plane square to the edge,
  each step's end taken onto the face (its nearest point, kept in that
  plane) and the next step going on along the face there. The face bears
  the toe when every step's end lies straight over or under the face (off
  to the side of its nearest point by at most 0.01 mm, which a face that
  ends before it is not) and not farther from it than half a step. The
  0.01 mm contact tolerance itself is unchanged; a straight or flat
  joint's toes are checked on the faces as before. The refusals tell the
  toe without a face ("the other part's face does not reach under the
  weld's toe; …") from faces lying nearly flat to each other ("the parts'
  faces at the edge lie nearly flat to each other; …") and from a section
  that cannot be laid in the corner ("the fillet weld's section cannot be
  laid in the corner at the edge").
- **Sections that follow the faces.** Along a joint edge neither straight
  nor circular, the weld lays its sections on the faces at places at most
  3 mm apart along the edge (8 to 400 of them, the ends included): at each,
  `d1` and `d2` from the faces' own normals there, square to the edge, and
  each leg laid on its face as above, so that the section stands in the
  corner the faces make there however its angle changes (a branch at 30°
  meets the main pipe at 30° on one side and 150° on the other). Every
  place is checked: a toe without a face, a side face too short or a bead
  inside a part there refuses the weld (or, with no edges picked, leaves the
  edge out, as a tube's bore is left out). Where the section carried along
  the edge (as before: the one laid at the edge's middle, keeping its angle
  to the edge) stays within 0.0001 mm of the laid ones everywhere (an
  upright face on a flat plate), the weld is built as before; otherwise a
  solid bead is a smooth solid loft through the laid sections (each the
  corner, the first leg's four points, the second leg's back; with a
  `penetration` the end of the second leg, then the four points laid under
  the first part along its contact face), an
  intermittent weld's pieces each lofted through sections laid along it.
  Two edges of one loop (a seam split in two) meet in the same section
  laid at their shared end, so the beads meet without a gap and are united
  into one body.
- **Legs on the parts' own faces** (a weld that leaves no gap; one with a
  gap, below, has its legs bent instead). Straight steps along a round face lie
  beside it: the four steps of a 3 mm leg dip up to 0.001 mm into a pipe
  140 mm across, and between two sections the loft swings 0.0002 mm to
  either side of it, while a face's own tolerance is 0.0000001 mm. So the
  sections of a solid bead reach a little into the parts (a twentieth of
  the shorter leg, at most 0.05 mm, and more where a face bows towards the
  bead between two steps; the slanted face runs on along its own line
  beyond both toes), and the parts are then cut from the loft. The bead's
  legs are then the parts' own faces, its slanted face is as laid, and its
  volume is exact. Joined with a part, it is one solid of both volumes; cut
  by a part, or a part by it, both stay as they were. With a `penetration`
  the other part alone is cut from the bead, and the bead from the first
  part; with a bevel height below the leg, or a gap, tools laid on the faces
  the same way cut bevel and gap out of the first part before that part is cut
  from the bead. A convex or concave face goes on round its circle beyond both
  toes. A place where the slanted face would leave a toe along the part's
  face instead of out of it refuses the weld ("the fillet weld's section
  cannot be laid in the corner at the edge").
- **Cosmetic and the totals.** A cosmetic bead draws the two toes through
  the laid sections and closes its ends with the section there, but where
  the weld goes on along another such edge of the loop. Its volume is each
  two neighbouring sections' mean area along the way between their
  centroids, and the row's `section` the sections' mean area along the
  edge; a solid bead's volume is the kernel's, as before. `length` is the
  edges' lengths, as before.
- **Automatic selection.** With no edges picked, a fillet welds every
  joint edge whose toes the faces bear all along: round a pipe branch the
  outer seam's edges, not the bore's (its toe lies over the opening). A
  seam edge of a round face (a face meeting itself) is not looked at.

Code: `Part::face_toward`, `Part::walk`, `Part::bears`, `laid_sections`,
`wedge`, `fitted`, `along_of`, `drift`, `laid_bead`, `laid_volume` and
`laid_outline`
(`core/model/src/features/weld.rs`), `WedgeCorner` and `LaidLegs`
(`weld/reach.rs`). Tests: `weld.rs`'s unit tests (a
section's drift from the faces, how far its bead reaches into the parts, a
laid fillet's volume, outline and
section), `cli.weld_pipe_branch` (the real kernel: a round branch on a
round pipe, found all round, previewed, one valid bead with its legs on
both pipes' faces, its length and volume, recomputed, cosmetic, refused where
the main pipe ends 1 mm beyond the seam, joined with both pipes),
`cli.weld_pipe_branch_and_branch` and `cli.weld_pipe_branch_and_main` (that
bead and one of the pipes, joined and each cut by the other),
`cli.weld_pipe_branch_slanted` (a branch at 30 degrees: its long thin bead
only touches both pipes, and is joined with them),
`cli.weld_branch_reported_kinds`
(twice a day: found, picked edge
by edge, solid and cosmetic), and `cli.weld` (the
straight, round and spline welds as before).

## The tube primitive: tube

A tube: a cylinder less a coaxial cylinder of its inner
diameter, placed, sized and operated as the cylinder of [box, cylinder,
cone, sphere, torus](#box-cylinder-cone-sphere-torus) is.

```json
{"type": "tube", "plane": {"type": "origin", "plane": "xy"}, "center": [0, 0],
 "diameter": 20, "inner_diameter": 16, "height": 30, "symmetric": false, "operation": "new_body"}
{"type": "tube", "at": {"axis": "z", "offset": 100}, "diameter": 20, "inner_diameter": 16,
 "height": 30, "operation": "new_body"}
{"type": "tube", "plane": {"body": "F3.b0", "face": "F3:top"}, "center": [220, 20],
 "diameter": 20, "inner_diameter": 10, "height": -10, "operation": "cut", "participants": ["F3.b0"]}
```

- `plane`, `center`, `at`, `links`, `operation`, `participants`: as for
  the cylinder.
- `diameter`: the outer diameter, greater than zero.
- `inner_diameter`: the bore's diameter, above 0 and below `diameter`.
- `height`: along the plane's normal, a negative height against it; not
  zero.
- `symmetric`: the height both ways from the plane.

The three sizes are values (a number, an expression or a parameter) and
become the feature's dimensions (slots `diameter`, `inner_diameter`,
`height`); the `feature` query gives their parameters' names. Faces:
`<feature>:bottom` (the end disc on the plane), `top`, `side0` (the
outside) and `side1` (the bore); they keep their names when the values
change, so a fillet on the bore's edge `E{<feature>:top|<feature>:side1}`
follows a new inner diameter. Refused in words: an `inner_diameter` of 0
or less or not below `diameter` (*Inner Diameter must be above 0 and below
Outer Diameter.*), a `diameter` of 0 or less and a zero `height`; a
parameter changed into one of these fails the feature with the same words.

### Implementation of the tube

<!-- mcp: internal -->

`Kernel::primitive` with `PrimitiveShape::Tube` (outer and inner radius,
height); the geometry (`geometry/src/primitive.cpp`) cuts a coaxial
cylinder of the inner radius, reaching a height past both ends, from
OCCT's cylinder of the outer radius, and names the cylinder of the smaller
radius `side1`. `core/model/src/features/primitive.rs` (`TubeDef`). Tests:
`test_primitives_name_their_faces` of the geometry suite (the volume
`pi (R^2 - r^2) h`, the faces, the refusal), `core.model`
(`features::primitive`, the diameters' refusal) and
`core.model.features-construction` (`tube_5761_tests`, the mock kernel:
faces, parameters, edits, placements, cut and join, refusals),
`cli.primitive_tube` (OCCT: the volumes, a parameter of the inner diameter,
the refusal, negative and symmetric heights, cut, join and intersect with
a box, `at` on an axis and on a plane, a fillet on the bore's edge through
a new inner diameter) and the UI test `primitive-tube`.

## Faces keeping tool appearances

A `combine` with `keep_appearances` (the panel's Keep Appearances)
leaves the faces its tools make of the result in the tools'
looks: a black sphere cut into a white cube leaves a black recess in a
white body, whether the sphere stays (Keep Tools) or goes. Join,
Intersect, a cut's pieces, Target Bodies and Components (each cut body),
tools of other components where their occurrences place them and tools
grown by a Clearance all keep them.

- **Which faces.** Faces keep their names through the boolean, so a face
  of the result whose names are those of a tool's face came from that
  tool. A face whose names the target (or, across components, a body the
  cut may change) carries too keeps the target's look: the target's own
  faces, and a face merged from a target face and a tool face. The
  feature records each such face with the tools and tool faces it came
  from in its result (`FeatureOutput::kept_faces`; the result store keeps
  it, so a warm open shows it).
- **Which look.** A face with an appearance of its own on the result
  (`set_face_appearance`) shows it, and so does a face that follows a
  feature's appearance ([Appearances that follow a feature's
  faces](app-and-agents.md#appearances-that-follow-a-features-faces)):
  neither is listed as kept. Otherwise it shows the look of the
  tool face it came from: that face's own appearance on the tool, else
  the look that face keeps in turn from an earlier such combine (a chain
  is followed back), else the tool's appearance (its own, the body it was
  made from, its component's, or its material's). A face of several tools
  (merged from their faces) shows their look only where they all have the
  same one; otherwise it keeps the target's: no tool wins by its place in
  the list. A face whose look is the result's own is not listed.
- **Live, nothing written.** The looks are read from the record at the
  marker, as the copies of a pattern take their source's look: the
  result's attributes stay as they were, a later change of a tool's
  appearance changes the faces too, and an edit that turns the option
  off, a suppression, an undo or a reopen leaves no face appearance
  behind. Material, mass and geometry are those of the combine without
  the option.
- **Where it shows.** The `bodies` query lists the faces in
  `face_appearances` with `"kept": true` and `from` ([Appearances of
  faces](app-and-agents.md#appearances-of-faces)); the shaded view, the
  rendered view, the picture of a design, STEP and IGES face colours,
  3MF and OBJ face colours and USDZ take them as they take faces' own
  appearances (`Document::face_appearance_indices`). A preview's `bodies`
  row of a changed body with such faces has `face_appearances` too, on
  the previewed shape, so that the panel's preview shows what OK gives.
  Discard History, Save Component, Paste New and Paste of copied bodies
  write them as the faces' own appearances, as they write a copy's taken
  look, and a design that links this one gives them to its linked faces.

**The tools that keep looks.** These features take the same
`keep_appearances` (the panel's Keep Appearances check box below their
other options, off at the start; left out when off, so a feature made or
edited with it off is as before) and record their faces as a Combine
does; the rules above (which look, live, where it shows) are the same:

- **`combine`**: the faces the tools leave (above).
- **`split_body`** with a face or body tool (also of another component):
  its cut faces are named after the tool's faces
  (`<split>:split(<tool face>)`), and each keeps the look of the tool face
  it is named after, on every piece. A plane or sketch curves bring no
  look.
- **`boundary_fill`**: the faces of a cell are pieces of the tools' faces;
  each keeps its tool's look, in a new body and in a body the cells join,
  cut or intersect (that body's own faces keep its look). A plane's face
  (`<feature>:plane<i>`) is the result's.
- **`stitch`**: the faces of the bodies sewn into the first keep their
  looks; the first body's keep its own.
- **`replace_face`** with a face or body target: the new face
  (`<feature>:replace(<face>)`, the feature's own name, so the feature
  records its source itself) keeps the look of the target face (its own
  appearance, else its body's), of a target body's only face, or of a
  target body of several faces (that body's look). A plane brings none.
- **`pocket_insert`**: the faces of the seated part's bodies that the
  pocket keeps by name show the part's looks; the insertion slot's faces
  (`<feature>:slot_wall`, `slot_start`, `slot_exit`, swept from the part's
  bodies together) show their look where those bodies all have the same.
  The target's faces keep the target's.
- **`extrude`** with `operation` `join`: where the join merges several
  existing bodies into one, the faces of the bodies merged into it keep
  their looks; the extrusion's own faces are the joined body's. A cut, an
  intersection, a new body or a join into one body brings no other body's
  faces, so the option does nothing there (the panel shows it for a join
  only).
- **The joins of the other operation features**: **`revolve`**,
  **`sweep`**, **`loft`**, **`pipe`**, **`coil`**, **`helix`**, **`gear`**,
  **`pulley`** and **`thicken`** with `operation` `join`, **`emboss`** with
  `mode` `raise` (left out), and **`rib`** and **`web`** (always a join)
  take `keep_appearances` the same way: where the join merges several
  existing bodies into one, the faces of the bodies merged into it keep
  their looks; the feature's own faces are the joined body's. The other
  operations, and a join into one body, bring no other body's faces (the
  panels show the check box below the operation's rows, for a join only;
  a rib's and a web's always, below Objects). A Hole only cuts, so it has
  no such option.

Combine Meshes cannot keep looks: a mesh's faces
have no names, and its result is triangulated again. The copies a Mirror
or a pattern (Rectangular, Circular, Path, at Points, Table, Scale)
joins to their original are copies of that body: they bring no other
body's look.

Code: `kept_faces` (`core/model/src/features/kept_faces.rs`),
`CombineDef::evaluate` and `scoped_cut` (`combine.rs`),
`Document::kept_face_looks` and `preview_face_looks`
(`core/model/src/document/kept_looks.rs`). Tests:
`combine_keep_appearances_5759_tests.rs` (`core/model-tests/appearance`,
the mock kernel: a cut with the tool consumed and kept hidden, off as
before, a tool face's own look, two differently finished cutters in both
orders, Join and Intersect, a split's pieces, faces of two tools that
disagree and agree, a face merged with the target, an edit of the
result's face, off, undo, redo and suppression, a save and reopen, the
preview, STEP face colours, a chain of combines, Target Bodies and a
tool placed by an occurrence). The other tools:
`kept_merged`, `named_after` and `made_from` (`kept_faces.rs`), used by
`StitchDef`, `ExtrudeDef` (`evaluate`), `SplitBodyDef`,
`ReplaceFaceDef`, `BoundaryFillDef` and `PocketInsertDef`; tests
`keep_appearances_tools_5763_tests.rs` (`core/model-tests/appearance`:
Split Body by a body and a face, a painted tool face, a plane, the
preview; Boundary Fill's new body and join; Stitch; Replace Face by a
face, a painted face, a body and a plane; an Extrude's join of two bodies
and of one; each off as before) and
`pocket_insert_keep_appearances_5763_tests.rs`
(`core/model-tests/assembly`). The joins of the other operation features:
`FeatureInfo::keeps_merged_appearances` (true for each
of them with the option on and a join), read by the recompute's
`evaluate` (`core/model/src/recompute.rs`), which records
`kept_merged` for them in `FeatureOutput::kept_faces` (a feature that
recorded its own, as an Extrude, keeps its record); tests
`keep_appearances_joins_5765_tests.rs` (`core/model-tests/appearance`:
for each feature a join of two bodies with the option on, its preview, a
join into one body, the option off, and an edit that turns it on).

tool placed by an occurrence).

## Copies placed by their parameter steps

A pattern of features whose parameter steps place the copies themselves:
a slot 12 mm from the plate's
left edge (`d4`), its lower centre held on a wide arc of its sketch, with
`d4` stepped +10 mm, lies at 12, 22, … 72 mm once, its lower end on the
arc each time. The keys are those of [Pattern increments, boundary and
overrides](#pattern-increments-boundary-and-overrides).

- **A `distance` of 0** (`rectangular_pattern`, `distance_type`
  `spacing`) is taken on a direction whose `param_steps` step some
  parameter by a value other than 0 and whose `distance_step` is left out
  or 0, with `objects` of type `features`: every element's motion is then
  the identity along that direction, and each copy lies where its stepped
  values build it. A `distance` other than 0 still adds k · `distance`
  (with Spacing 3 mm the slot's copies are 13 mm apart, each moved 3k mm
  off the arc). **An `angle` of 0** (`circular_pattern`, `axis2.angle`
  too) is taken the same way, with the axis's `angle_step` left out or 0.
  Elsewhere 0 stays refused as before (`d12 must not be zero` when
  computed, `the pattern distance must not be zero`, `the pattern angle
  must not be zero` when added or edited): no parameter step, a step of 0,
  a Distance or Angle Step, `distance_type` `extent`, bodies, faces or
  components. `placed_by_steps` in `core/model/src/features/pattern.rs`.
- **Regions picked together** keep together through each solve: an
  Extrude's (and every profile feature's of `found_regions`) references
  to regions of one sketch whose regions bordered each other when they
  were picked (their keys share a segment) find, when one of them is not
  its region's own key any more, also every region inside the outline the
  regions made together (`SketchOutput::found_together`; the outline's key
  `regions::joined_outline`: the shared segments left out, the pieces of
  one curve that met there joined). The slot above, both of its pieces
  picked (the arc cuts it in two), keeps its lower end past the arc's
  crest, where the arc leaves it through the other side and neither
  piece's key traces an outline: the piece below the arc had been found as
  the piece above it, and the copies' ends were cut off along the arc.
  The same for a direct edit of `d4`, a Table Pattern's row and a Pattern
  on Path's copy. A reference picked alone (a part of an area on purpose)
  finds what it found before; two references whose pieces of one curve
  could join either way round (a circle cut in two) keep their own
  findings. The warning `region … found as … after a change in Sketch3`
  stays, as for any renamed region.
- **A Pipe** along a sketch's curves (`path` of `sketch` and `curves`, a
  `sketch_curve` or `sketch_curves`) is built again along the copy's
  solved curves where a pattern's copy steps its values or a Table
  Pattern's row sets them (`PipeDef::placed_tool`): parallel arches whose
  feet the sketch holds on a base circle (the arch's radius an expression
  of the circle's and of the stepped row offset) change span copy by copy,
  the section the same; the warning `Pipe1 cannot be built again with
  stepped values` is gone for them. A path of edges, of a 3D sketch, of a
  curve feature or of another component's sketch, and a mirror's
  reflection, move the finished pipe as before.
- **Dots**: a suppressed copy's `element_points` entry lies in the middle
  of the box of its tools built with its stepped values at its place
  (measured, not used; `suppressed_copy_boxes`), so that with a spacing of
  0 its dot is not on the original's. A tool that cannot be built leaves
  the dot moved as the original.

Tests: `core/model-tests/features-patterns/src/stepped_placement_5891_tests.rs`
(the mock kernel: the slot row with Spacing 0 and 3 mm, each copy against
the slot solved alone at its value, the arc moved, a construction arc, a
partial profile, the refusals, Circular Pattern at 0, the dots, save,
open, undo and redo, the Pipe's arches on a base circle of two radii) and
`core/sketch/src/regions_together_5891_tests.rs` (the slot's two pieces
before and past the crest).

## Symmetry test of mirrored components

A mirror of components with `about_centre` asks whether each source's
contents are symmetric about one of their own planes ([Mirror of components
about the centre of their
contents](#mirror-of-components-about-the-centre-of-their-contents)). It
needs a yes or no per plane, not the class of every face that the
`symmetry_check` query gives:

- a plane is given up at the first point whose mirror image lies farther
  than the tolerance from the bodies: the vertices are looked at about all
  three planes first, then for each plane left the middles of the faces,
  and only then the faces' whole images. The planes keep their order, and
  a plane taken is one every face is symmetric about by the Symmetry
  Check's rules;
- the test has a limit: a count of the distances and booleans it asks,
  the same on every machine, and 10 s of processor time for an operation
  that does not end. The planes left to test share it;
- a source it cannot settle within the limit counts as symmetric about
  none of its planes. With `mirror_images` it gets a mirrored component,
  its exact mirror image either way, whose entry in `mirrored` has
  `undecided: true`, and the mirror's `infos` say `Bearing is too detailed
  for a quick symmetry check, so its mirror image is the component Bearing
  Mirrored, which mirrors its bodies`. Without `mirror_images`, or where
  that component was deleted by hand, the copy is turned and they say
  `Bearing is too detailed for a quick symmetry check, so its copy is
  turned, not mirrored`;
- the answer is kept while the document is open, by the bodies, their
  places, the tolerance and the order of the planes: OK after a preview,
  a recompute or another edit does not test the same contents again.
  Recompute All does.

### Implementation of the symmetry test

<!-- mcp: internal -->

- `Kernel::symmetric_plane` (`core/model-base/src/kernel.rs`),
  `geometry::symmetric_plane` with `SymmetryLimit`
  (`geometry/src/symmetry_check.cpp`), `reflection_axis` and
  `SymmetryAnswers` (`component_pattern.rs`), kept in `Cache::symmetry`
  (`core/model/src/recompute.rs`).
- Tests: `geometry.symmetry_check` (`test_yes_or_no_agrees_with_the_classes`,
  `test_yes_or_no_of_a_bearing`: seven bodies in one compound, a cap on
  the work of the answer no, the limit, a cancel request);
  `component_pattern_3111_tests.rs`
  (`a_source_too_detailed_to_test_gets_a_mirrored_component_and_says_so`,
  `a_symmetry_test_out_of_memory_fails_the_mirror_instead_of_guessing_its_plane`);
  `core.open_failed_allocation` (the command refused under the memory guard).

## Edges circular copies leave alone

A `circular_pattern` of features may name, for single copies, edges the
patterned fillets and chamfers do not round there (`unrounded_edges`).
F4 is a fin, F5 its fillet; the first copy keeps one edge:

```json
{"type": "circular_pattern",
 "objects": {"type": "features", "features": ["F4", "F5"]},
 "axis": {"type": "origin", "axis": "z"},
 "quantity": 5, "angle": 6.283185307179586,
 "unrounded_edges": [
   {"element": 1, "edges": ["E{F2:side(c7)|F4:start(r{c1})}"]}]}
```

- `element` is the copy's element number, `edges` the edges as the fillet
  or chamfer names them, on the original. That copy rounds the fillet's
  other edges; with none left it rounds nothing. Neither gives a warning.
- An edge no patterned fillet or chamfer names changes nothing.
- A pattern of the pattern leaves the edge at each copy of that element.
- The copies are built one by one, never as one body copied.
- An edit (`edit_feature`) that leaves the list out keeps it; the Circular
  Pattern panel, which has no input for it, edits so. An empty list takes
  it away.
- Refused: `edges left unrounded apply to a pattern of features only`,
  `edges left unrounded need the Adjust or Identical compute option` (the
  `optimized` option copies the original's faces), `element 0 is the
  original: its fillet names its edges`, `element <e> is listed more than
  once`, and an empty `edges`.

The `.f3d` import writes the list where the file kept an edge at a copy: a
fillet's edge the original's body lacks
([Fillet edges only where the body has them](dress-ups.md#fillet-edges-only-where-the-body-has-them))
that the file's body after the pattern still has at the copy's place,
where the edge's two faces meet. It is read from that body once; nothing
is tried.

Code: `CircularPatternDef::unrounded_edges`, `check_unrounded`
(`core/model/src/features/pattern.rs`), `unrounded_at` and
`without_edges` (`core/model/src/features/dressup_copies.rs`),
`leave_kept_edges` (`core/import-replay/src/lost_edges.rs`). Tests:
`optional_edges_3375_tests` (`core/model-tests/features-patterns`),
`lost_edges::tests`.

## Groove welds along seams and gaps

A `groove` [weld](#weld) needs no contact: it also joins two
faces that look at each other across a gap, the *lips* of a seam. They are
of two parts set apart by their root gap, or of one part named as both
`body` and `other`, such as a tube rolled of sheet:

```json
{"type": "weld", "kind": "groove", "body": "F1.b0", "other": "F1.b0", "size": 4}
```

- **The joint.** An edge of the first part between a lip and a side face. A
  ray from just inside the lip, along its normal and 0.1 mm below the side
  face (half the depth where that is less), must leave the lip and next
  enter the other part (or the part itself) through a face that looks back
  within 45 degrees; so at the edge's middle and at four more places along
  it. Where the lips open outwards, as a rolled sheet's do, and that ray
  passes over the other lip's edge, a ray deeper down finds the other lip and
  the first then runs midway between the two lips' normals. `edges` names
  such edges on either lip of one part, or on the first of two parts; the
  same seam named on both its lips is one weld.
- **Without `edges`** the weld runs along the longest seam there is. Of its
  edges as long, on each side of each lip, it takes one whose side face has
  nothing of the parts in front of it: a tube's outside, not its bore. Two
  parts that meet face to face along any edge are welded there, as before; a
  gap is looked for only where they do not.
- **How wide.** A gap is a seam up to 10 mm, three times `size` or the root
  gap (`root_gap`, or `root_gap1` and `root_gap2` together), whichever is
  most. A wider one at a named edge is refused:
  "the gap at the edge is too wide for this groove; to weld across it, make
  the root gap as wide as the gap".
- **The section** stands midway between the lips. Its root is as wide as the
  lips are apart `size` below the side face (at most, along the seam), or as
  the root gap where that is wider: half on each side, or with `root_gap1`
  and `root_gap2` each from a joint that parts the lips' distance as the two
  are to each other, so that a gap of 3 between plates is filled by 1 and 2
  without cutting a square edge. Its mouth is on each side the root's part
  there and what that side's bevel angle opens, at least the lips' distance
  there. Lips that are not parallel, such as a
  rolled sheet's that stand radially, are so filled all the way. Where the
  side faces rise beside the seam (the bore, plates out of line) the mouth is
  raised to where the flanks come out of them, so that no metal is left over
  the bead. The bead is filled to `size` and no deeper: `size` the wall's
  thickness fills the seam right through. With a
  [`gap_depth`](#gap-bevel-height-and-contour-of-a-weld) it goes on down the
  gap to there, at least as wide as the lips are apart at that depth.
- **The preparation** is cut out of both lips. A square groove (`angle` 0)
  needs no root gap across a gap, of one part or of two: it is then as wide
  as the gap is, also after the parts have moved, fills it and cuts nothing.
  A root gap given is a fixed width, and cuts where the parts come nearer
  than that. Such a groove may be solid between parts of
  other components, read through `links`; one that would cut into them is
  refused ("a solid groove weld cuts its preparation into both parts, so
  both must be parts of the weld's own component").
- **`side`** `other` or `both`: the seam's edge on the lip's other side face.
  `length`, `pitch`, `process` and `bead` are as for any groove.
- **Refused in words**: "no seam of the part fits this groove" (with why
  the longest does not take it, such as "the groove is deeper than the
  parts"), "no face of the part faces the edge across a seam". `fillet`,
  `spot` and `stake` still need two different parts that meet.
- The [`welds`](#welds) row of a part's own seam has the part once in
  `parts`; its `root_gap` is the definition's, 0 for one that takes the gap
  as it is.

Code: `core/model/src/features/weld/seam.rs`. Tests: `weld_tests.rs` (a
rolled tube open and closed, picks, sides, root gap, refusals, plates apart),
`cli.weld_seam` (the real kernel: parallel and radial lips, volumes,
validity, the drawing symbol) and
`cli.weld_seam_reported` (a reported tube with radial lips).

## Wing: a solid panel from two airfoils

A solid wing: one straight panel from a root and a tip airfoil, or
[several panels](#a-wing-of-several-sections), with a
[wingtip](#wingtips) and [both halves](#both-halves-and-separate-bodies)
when asked. No sketch, no plane and no loft is made for it. The profiles are
[the airfoils' own definition](sketch-geometry.md#an-airfoils-profile-values),
each a generated one or [a file's](sketch-geometry.md#an-airfoil-from-a-file).

```json
{"type": "wing", "at": {"face": "xz", "flip": true}, "span": "Span = 800 mm",
 "root_chord": "RootChord = 300 mm", "tip_chord": "RootChord * 0.6",
 "sweep_angle": "12 deg", "dihedral_angle": "5 deg",
 "incidence_angle": "2 deg", "twist_angle": "-3 deg", "twist_axis_ratio": "25 %",
 "root_profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
                  "camber_position_ratio": "40 %", "thickness_ratio": "Thick = 12 %"},
 "operation": "new_body"}
{"type": "wing", "plane": "xy", "span": -400, "root_chord": 200, "tip_chord": 100,
 "root_profile": {"type": "naca_four_digit", "camber_ratio": 0.02,
                  "camber_position_ratio": 0.4, "thickness_ratio": 0.15},
 "tip_profile": {"type": "naca_four_digit", "camber_ratio": 0,
                 "camber_position_ratio": 0, "thickness_ratio": 0.09},
 "trailing_edge": {"type": "custom", "thickness": 1}, "operation": "new_body"}
```

| Field | Unit | Meaning |
|---|---|---|
| `plane`, `center`, `at`, `links` | | where the **root's quarter chord** lies, as a [cylinder's](#box-cylinder-cone-sphere-torus) base center; `center` is `[0, 0]` when left out |
| `span` | length | from the root to the tip along the plane's normal; negative: against it. Not zero. Required, unless the wing has `sections` |
| `root_chord` | length | the root's chord, above 0 |
| `tip_chord` | length | the tip's chord, above 0; left out: the root's |
| `sweep_angle` | angle | of the quarter chord line; positive moves the tip towards the trailing edge. Less than 90° either way |
| `dihedral_angle` | angle | of the quarter chord line; positive raises the tip. Less than 90° either way |
| `incidence_angle` | angle | of the root's chord against the plane's x axis; positive raises the leading edge. Less than 90° either way |
| `twist_angle` | angle | the tip's incidence less the root's; negative (the leading edge down) is washout. With the incidence less than 90° either way |
| `twist_axis_ratio` | share of the chord | the point the incidence and the twist turn each chord about, 0 the leading edge, 1 the trailing edge; left out: 0.25, the quarter chord |
| `root_profile` | | the root's airfoil |
| `tip_profile` | | the tip's airfoil; left out: the root's, which it follows |
| `trailing_edge` | | of the whole wing, but for a section with its own: `standard` (left out), `sharp`, or `custom` with `thickness`, the same along the span |
| `root_name` | | what the root's station is called; left out: Root |
| `sections` | | [the panels](#a-wing-of-several-sections) of a wing with several, in place of `span`, `tip_chord`, `sweep_angle`, `dihedral_angle`, `twist_angle` and `tip_profile` |
| `wingtip` | | [how it ends](#wingtips); left out: flat |
| `symmetry` | | `half` (left out), `mirrored` (the other side of the plane) or `both` |
| `bodies` | | `joined` (left out), `halves` or `panels` ([separate bodies](#both-halves-and-separate-bodies)) |
| `operation`, `participants` | | as a cylinder's |

A profile is any of [the families](sketch-geometry.md#an-airfoils-profile-values)
(`naca_five_digit`, `naca_six_series` and so on), the root's and the tip's
each its own: `airfoil_profile` turns a designation such as `63A210` into the
inputs to send here, and changes the family of a stored profile.

The angles left out are 0. Every number is a value (a number, an
expression or a parameter) and becomes a dimension of the feature; slots
are the fields' names, the profiles' `root_profile.thickness_ratio`,
`tip_profile.camber_ratio` and so on, and `trailing_edge.thickness`. A
`_ratio` also takes a [percentage](parameters.md#ratios-in-percent). The
`feature` query gives the definition back with the parameters' names.

### The wing's axes and signs

Seen in the plane, along its normal (drawn in the user guide,
[Wing](../../../../docs/user-guide/create-features.md#wing)):

- **x** runs along the root's chord, from the leading to the trailing edge;
- **y** is up, from the lower to the upper surface;
- the **span** is along the normal. A negative span gives the other hand:
  the same panel mirrored in the root's plane, with sweep, dihedral,
  incidence and twist as before.

The XZ plane's y axis is −Z and its normal +Y
([References to geometry](core.md#references-to-geometry)), which puts the upper surface down. `"at":
{"face": "xz", "flip": true}` turns it round: x aft, the upper surface
towards +Z, a positive span towards −Y and a negative one towards +Y.

At the share `s` of the span, 0 at the root and 1 at the tip, with `b` the
span, `Λ` the sweep and `Γ` the dihedral:

| Of the section | Value |
|---|---|
| its plane | parallel to the root's, `s · b` along the normal |
| its quarter chord, before the incidence | `x = s · abs(b) · tan Λ`, `y = s · abs(b) · tan Γ` |
| its chord | from the root's to the tip's, evenly (along an ellipse: [Chord distribution](#chord-distribution-of-a-panel)) |
| its incidence | the root's + `s` · twist, about the twist axis |
| its shape | between the root's and the tip's section, each at its own size |

- **The span is the projected one**: it does not change with the sweep or
  the dihedral, and the sections stay parallel to the root's plane, so two
  panels meet at one root. The length along a panel's quarter chord is
  `b · √(1 + tan² Λ + tan² Γ)`.
- **Sweep is the quarter chord's**, not the leading edge's.
- With another twist axis than the quarter chord the incidence moves the
  quarter chord off its line: the line above is the chords' at incidence 0.

The example's tip: chord 180 mm, quarter chord at x = 800 · tan 12° =
170.05 mm and y = 800 · tan 5° = 69.99 mm, incidence 2° − 3° = −1°.

### A wing of several sections

`sections` lists the panels from the root outwards. Each section is a panel
and the station at the panel's outer end; its inner end is the section
before it, or the root. Neighbors share their station, so no gap is left
between panels of different dihedral, and a plane or a hole that refers to
one panel's face stays there while the others change.

```json
{"type": "wing", "at": {"face": "xz", "flip": true}, "root_chord": "RootChord = 300 mm",
 "incidence_angle": "2 deg",
 "root_profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
                  "camber_position_ratio": "40 %", "thickness_ratio": "12 %"},
 "sections": [
   {"id": "p1", "name": "Inner", "span": "400 mm", "chord": "RootChord"},
   {"id": "p2", "name": "Middle", "span": "350 mm", "sweep_angle": "6 deg",
    "sweep_reference_ratio": "0 %", "dihedral_angle": "4 deg", "chord": "220 mm",
    "twist_angle": "-1 deg"},
   {"id": "p3", "name": "Outer", "station_name": "Tip", "span": "250 mm",
    "sweep_angle": "15 deg", "dihedral_angle": "8 deg", "chord": "120 mm",
    "incidence_angle": "-1 deg",
    "profile": {"type": "naca_four_digit", "camber_ratio": 0,
                "camber_position_ratio": 0, "thickness_ratio": "9 %"}}],
 "wingtip": {"type": "rounded"}, "symmetry": "both", "operation": "new_body"}
```

| Field of a section | Unit | Meaning |
|---|---|---|
| `id` | | `p1` to `p499`, each once. It names the section's parameters, faces and bodies and stays with it wherever it is in the list |
| `name`, `station_name` | | the panel's and the station's names; left out: Panel 2 and Station 2 after the id |
| `span` | length | the panel's own, along the plane's normal. All spans have the same sign |
| `sweep_angle` | angle | of the line through the chords' points at `sweep_reference_ratio`; left out: 0. Less than 90° either way |
| `sweep_reference_ratio` | share of the chord | 0 the leading edge, 1 the trailing edge; left out: 0.25 |
| `dihedral_angle` | angle | of the quarter chord line of this panel; left out: 0. Less than 90° either way |
| `chord` | length | the station's; left out: that of the station before |
| `incidence_angle` | angle | the station's own incidence, against the plane's x axis |
| `twist_angle` | angle | or its incidence less that of the station before. A section has one of the two; with neither it has the incidence of the station before |
| `twist_axis_ratio` | share of the chord | as the wing's, for this station; left out: the wing's |
| `profile` | | `previous` (left out: that of the station before), `root`, or an airfoil of its own |
| `trailing_edge` | | as the wing's, for this station; left out: the wing's |
| `chord_distribution` | | how the panel's chord goes from its inner end to its outer end: `{"type": "linear"}` (left out) or `{"type": "elliptical"}`, [below](#chord-distribution-of-a-panel) |
| `transition` | | how the panel goes over into the next one outwards: `break` (left out, an edge), `tangent` or `smooth`, [below](#transitions) |

The slots of `p1` are those of a single panel (`span`, `tip_chord`,
`sweep_angle`, `dihedral_angle`, `twist_angle`, `tip_profile.thickness_ratio`),
so its parameters stay when the wing gets more sections. Every other value's
slot is `sections[p2].chord`, `sections[p2].profile.thickness_ratio`,
`sections[p1].incidence_angle`, `sections[p2].chord_distribution.start_ratio`
and so on.

Along each panel the chord (unless its distribution is elliptical), the
incidence and the twist axis change evenly and the shape goes from one section
to the next, as the table of [the axes and signs](#the-wings-axes-and-signs)
says of a single panel.

**Editing the sections.** `edit_wing_sections` changes the list in one undo
step and keeps the formulas, parameters and names of what it does not touch.
Send a whole new list with `edit_feature` only to set values.

```json
{"cmd": "edit_wing_sections", "uid": "F1", "op": "split", "section": "p2", "at_ratio": "40 %"}
{"cmd": "edit_wing_sections", "uid": "F1", "op": "rename", "section": "p2", "name": "Aileron", "station_name": "Aileron End"}
{"cmd": "edit_wing_sections", "uid": "F1", "op": "copy_profile", "section": "p1", "from": "root"}
```

| `op` | Other fields | What it does |
|---|---|---|
| `add` | | a section outside the last one, with its span, chord and angles; its profile follows the last one's, its chord distribution is linear |
| `insert` | `section` | a section before it: its panel is parted in the middle, the shape stays |
| `split` | `section`, `at_ratio` (left out: 50 %) | the panel in two at that share of its span from its inner end; the shape stays. `section` stays the outer part, the new section is the inner one |
| `remove` | `section` | takes it away; the sections outside it move in. The next one takes over the airfoil and the chord it followed |
| `duplicate` | `section` | a copy after it, with values of its own |
| `rename` | `section` (also `root`), `name`, `station_name` | the names; an empty one brings the automatic name back |
| `move` | `section`, `to` | its place in the order, 0 next to the root; every section keeps its airfoil and its chord |
| `copy_profile` | `section`, `from` (a section or `root`) | an airfoil of its own with the values of that station's |
| `reset_profile` | `section`, `profile` (`previous` or `root`) | follows that station's airfoil again |

A new section has the number after the highest one in the wing. A split
station between two different airfoils gets the section that is there as a
stored airfoil, as no designation names it. A span that is a formula stays
one: `HalfSpan * 0.6` split at 25 % is `(HalfSpan * 0.6) * 0.25` and
`(HalfSpan * 0.6) * 0.75`. What else in the wing uses the divided span or
twist by its parameter keeps its value and its link: `Span / 4` becomes
`(Span / 0.75) / 4`. The parts of a panel with an elliptical chord distribution
get the `start_ratio` and the `end_ratio` of their parts of it, formulas where
the panel had formulas. A split is refused while something outside the wing uses
that parameter. A wing with a single panel gets `sections` with its
first edit, its panel being `p1`.

The answer has `section`, the one to go on with (the new one of `add`,
`insert`, `split` and `duplicate`, the neighbor of a removed one, else the one
edited), and `parameters`, `user_parameters`, `notes` and `warnings` as
`edit_feature` has them. An edit that the wing cannot have (the last section
removed, a split at 0 %, a field the edit does not take) is refused in words,
and the design stays as it was.

| Query | Fields | Answer |
|---|---|---|
| `wing_sections` | `def` (a definition not made yet, with its expressions) or `uid`, and the fields of `edit_wing_sections` | `def`, the definition after the edit, and `section`. What did not change is as it was given. With both, `uid` is the wing that `def` edits. Nothing changes in the design |
| `wing_info` | `uid` or `def`, or both as above | the numbers and lines below; for values that make no wing only `error`, a sentence, with `error_detail` and `places` where there are some |

```json
{"query": "wing_sections", "op": "split", "section": "p1", "at_ratio": "50 %",
 "def": {"type": "wing", "plane": "xy", "span": "Span = 800 mm", "root_chord": "300 mm",
         "root_profile": {"type": "naca_four_digit", "camber_ratio": 0,
                          "camber_position_ratio": 0, "thickness_ratio": "12 %"},
         "operation": "new_body"}}
{"query": "wing_info", "uid": "F1"}
```

`wing_info` answers in mm, mm² and radians:

- `half_span` (the panels' spans together), `half_span_with_tip`,
  `wingspan` (from one end to the other with the wingtips; of a single half
  the same as `half_span_with_tip`) and `planform_area` (each panel's mean
  chord, along its chord distribution, times its span, of every half there is,
  without the wingtips);
- `stations`, the root's first: `id` (`root` or the section's), `name`, `at`
  (its distance from the root's plane), `point` (its quarter chord before
  the incidence), `chord`, `incidence_angle`, `twist_angle` (against the
  station before; null at the root), `profile` (the airfoil's designation or
  its file's name; null when it has none) and `outline`;
- `panels`: `id`, `name`, `start` and `end` (distances from the root's plane),
  `chord_distribution` (`linear` or `elliptical`), `outline` (a closed line
  round the panel: its inner section, trailing edge, outer section and leading
  edge) and `station` (the closed outline of its outer section);
- `mirrored_panels` with both halves: the same of the mirrored one;
- `tip_alignment` with an aligned wingtip: `chord_ratio` (the point of the
  chord), `line` (that point's line through the last panel and on to the tip's
  end, without the tip's own `offset`, `height` and `sweep_angle`) and
  `end_point` (where the tip has that point with them); of a wing with both
  halves the first one's;
- `developed_half_span` and `developed_wingspan`: the same along the wing as
  seen from the front, its dihedral and a winglet's length with it;
- `transition` of each of the `panels`: `break`, `tangent` or `smooth`;
- `winglet`, and `mirrored_winglet` with both halves: `developed_length`,
  `junction_length` (the bend's), `projected_span` and `projected_height` (the
  tip's quarter chord from the last station, negative below it) and
  `stations`: where it starts, where its bend ends and its tip, each with
  `along`, `point`, `x_axis`, `y_axis`, `normal`, `chord`, `incidence_angle`
  and `outline`.

A guided wingtip whose curves are not found, or make no tip, has an `error`.

The points are in the component's coordinates, the wing's plane taken at the
timeline's marker. When the plane cannot be found, `error` says so beside the
numbers and the points are null.

A formula uses the span, the area, the aspect ratio and the mean aerodynamic
chord through a [Measured Parameter](construction-measure.md#a-wings-values)
with `wing`: read-only, and for features after it only.

#### Transitions

```json
{"id": "p1", "span": "400 mm", "chord": "260 mm", "transition": "tangent"}
```

With `tangent` the next panel starts in this one's direction, which itself
stays as it is; with `smooth` both bend, to one direction and one curvature.
The stations keep their places, chords, incidences and profiles. On the last
section it does nothing. A panel beside a transition has a linear chord
distribution, and `insert` and `split` of a panel that bends are refused: set
its transitions to `break` first.

### Chord distribution of a panel

With `{"type": "elliptical"}` the chord follows an ellipse between the same two
end chords: it leaves the wider end evenly and narrows ever faster towards the
narrower one. With `cA` and `cB` the chords of the inner and the outer end and
`s` the share of the panel's span, a panel that narrows outwards has the chord
`√((1 − s²) cA² + s² cB²)`; one that widens is the same seen from its outer end.

```json
{"id": "p2", "span": "500 mm", "chord": "80 mm", "chord_distribution": {"type": "elliptical"}}
{"id": "p3", "span": "250 mm", "chord": "40 mm",
 "chord_distribution": {"type": "elliptical", "start_ratio": "50 %", "end_ratio": "100 %"}}
```

`start_ratio` and `end_ratio` say which part of the ellipse the panel has: 0 %
is its wide end and 100 % its narrow end. Both are given or neither, from 0 %
to 100 % and different; left out, the panel has all of it. A split writes them,
so that its two parts are the panel.

The end chords, the stations' places and the line at `sweep_reference_ratio`
stay where they are; the leading and the trailing edge bend by their distance
from that line. No end is closed to a point: that is a [wingtip's](#wingtips).
The solid, the ribs and the spars all follow the bent edges.

### Wingtips

`wingtip` goes on from the last station's whole outline. Its `extension` runs
along the span and comes on top of the panels' spans. Every value may be left
out.

```json
{"type": "wing", "plane": "xy", "span": 400, "root_chord": 200, "tip_chord": 120,
 "root_profile": {"type": "naca_four_digit", "camber_ratio": 0.02,
                  "camber_position_ratio": 0.4, "thickness_ratio": 0.12},
 "wingtip": {"type": "raked", "extension": "40 mm", "sweep_angle": "40 deg",
             "chord_ratio": "45 %", "separate_body": true},
 "operation": "new_body"}
```

| `type` | Shape | Values |
|---|---|---|
| `flat` | the plane end of the last panel | |
| `beveled` | the last panel goes on to a plane end at an angle | `extension` (of its farthest point; left out: 10 % of the last chord), `rotation_angle` (positive: the upper edge is the longer; left out: 30°) |
| `rounded` | from the upper to the lower surface in a half ellipse | `extension` (where the section is thickest; left out: half that thickness) |
| `elliptical` | the section shrinks along an ellipse to a point | `extension` (left out: 25 % of the chord), `termination_ratio` (the point's place on the chord; left out: 50 %) or `alignment`, `offset` (moves it aft), `height` (moves it up) |
| `raked` | a swept panel to a smaller end | `extension` (left out: 25 % of the chord), `sweep_angle` (left out: 45°, with an `alignment` 0), `alignment`, `chord_ratio` (the end's chord over the station's; left out: 50 %), `height`, `rotation_angle` (the end's incidence less the station's), `leading_edge_radius`, `trailing_edge_radius` (the end's corners seen from above) |
| `pointed` | straight lines to a point | `extension` (left out: 50 % of the chord), `termination_ratio` or `alignment`, `offset`, `height`, as `elliptical` |
| `guided` | between two curves | `leading_guide`, `trailing_guide` (required: paths as a sweep's), `profile` |
| `winglet` | bent up or down | `height` (along it, with the bend; left out: the last chord), `cant_angle` (0 outwards, 90° up, negative down; left out: 90°), `sweep_angle` (left out: 30°), `toe_angle` (left out: 0), `chord` (left out: half the last one), `profile`, `twist_angle` (left out: 0), `junction_radius` (left out: 15 % of the last chord) |

`separate_body` (not of `flat`) makes the tip a body of its own. The slots are
`wingtip.extension`, `wingtip.sweep_angle` and so on.

**`alignment`** keeps the tip's end on the line that a point of the chord has
in the last panel, gone on past its last station as seen from above. The end is
the point of an `elliptical` or a `pointed` tip, and the point at the same share
of a `raked` one's end chord; `flat`, `beveled` and `rounded` tips have no such
point and refuse it.

| `alignment` | The point of the chord |
|---|---|
| left out | the tip is placed as above |
| `{"type": "leading_edge"}` | 0 % |
| `{"type": "quarter_chord"}` | 25 % |
| `{"type": "mid_chord"}` | 50 % |
| `{"type": "trailing_edge"}` | 100 % |
| `{"type": "custom", "chord_ratio": "30 %"}` | its `chord_ratio`, 0 % to 100 % |

```json
{"type": "elliptical", "extension": "40 mm", "alignment": {"type": "quarter_chord"}}
{"type": "raked", "alignment": {"type": "custom", "chord_ratio": "TipLine = 30 %"}, "sweep_angle": "10 deg"}
```

It takes the place of `termination_ratio`: both together are refused. `offset`
and `height` move the end from the line. A raked tip's `sweep_angle` is then
measured from the line, positive aft, and is 0 when left out. The last station
stays as it is, and the tip follows every change of the panel. The custom
ratio's slot is `wingtip.alignment.chord_ratio`.

```json
{"type": "guided", "leading_guide": {"sketch": "F1", "curves": ["c1"]},
 "trailing_guide": {"sketch": "F2", "curves": ["c1"]}}
{"type": "winglet", "height": "90 mm", "cant_angle": "Cant = 80 deg", "chord": "60 mm",
 "junction_radius": "20 mm", "separate_body": true}
```

`profile`, the airfoil at the end of a `guided` tip or a `winglet`, is
`previous` (left out), `root`, an airfoil or a closed sketch profile
`{"sketch": "F3", "region": "r{c1}"}` in a plane parallel to the root. The
guides start at the last station's leading edge and at the end of its chord,
and end equally far out or in one point. Curves that make no wingtip fail the
feature with the reason; numbers that make none are refused. Neither type takes
an `alignment`.

### Both halves and separate bodies

`symmetry` `both` makes the half that the spans give and its mirror image in
the root's plane. Joined they are one solid without a wall at the root;
`mirrored` makes only the other half.

`bodies` `halves` (only with `both`) gives each half a body, `panels` each
panel. These and a wingtip's `separate_body` need the operation `new_body` or
`new_component`, as several bodies are not joined to or cut from others.

| Body | |
|---|---|
| `<feature>.b0` | the joined wing, or the first half |
| `b500000` | the mirrored half |
| `b2`, `b500002` | the panel `p2` and its mirrored one |
| `b499000`, `b999000` | the separate wingtip and its mirrored one |

They are named after the feature and what they are (Wing1 Panel 2, Wing1
Wingtip (mirrored)) until renamed. When there are several, they are in a body
folder with the wing's name, which follows a rename of the wing; a body you
moved to another folder stays there.

### The wing's faces and accuracy

- **Faces**: `<feature>:upper`, `lower`, `trailing_edge` (none when it is
  sharp), `root` and `tip`, whatever the values are. What refers to them,
  a plane on the tip or a hole through the upper surface, follows every
  change of size, angle and profile. The leading edge is
  `E{<feature>:lower|<feature>:upper}`.
- **Faces of the other panels** have the section's id: `upper(p2)`,
  `lower(p2)`, `trailing_edge(p2)`; those of `p1` have none. The mirrored half
  of a wing with both adds `m`: `upper(m)`, `upper(p2,m)`, `tip(m)`. `tip` is
  the wing's flat end, whichever section it is at. A joined wing with both
  halves has no `root`.
- **Faces of a wingtip**: `wingtip_upper`, `wingtip_lower`,
  `wingtip_trailing_edge` and `tip` where it ends in a flat end; a rounded
  one's surface is `wingtip_side`. A separate panel's flat ends are
  `start(p2)` and `end(p2)`, a separate wingtip's inner one is `wingtip_base`.
- **Accuracy**: the surfaces are within 0.000 002 of the longer chord
  (0.0006 mm for 300 mm) of the profiles' fitted curves, which are within
  0.000 002 of the chord of the exact airfoil. Without twist and with a
  linear chord the surfaces are ruled, straight along the span; else as many
  sections are made between the ends as that takes.
- **Checked**: the solid has exactly those faces and the panel's volume,
  or the feature fails.

Refused in words, and a parameter changed into one of these fails the
feature with the same words: a span of 0 or under 0.02 mm, a chord of 0 or
less, an angle beyond its limit, a twist axis off the chord, spans to both
sides, a section with both an incidence and a twist, one of the ratios of an
elliptical chord distribution without the other, an `alignment` beside a
`termination_ratio` or on a wingtip without a point, `span` beside
`sections`, separate bodies with a join or a cut, a profile or a
trailing edge outside its ranges, a trailing edge that is not sharp and
thinner than 0.000 002 of the wing's size (the diagonal of its box: 0.0018 mm
for the panel above) or than 0.0002 mm (of a standard edge that is a 6A-series
profile's, 0.0042 of its thickness: 0.076 mm on a 180 mm chord of 10 %), a panel twisted too far for its span
(more than 64 sections), profiles so different that the surfaces cross
between them, one station sharp while another is not (choose `sharp` or
`custom`; a 6-series profile ends in a point by its definition), and a
beveled wingtip whose end would cut into the last panel, as it does with the
default values on a section thicker than about 17 % (use a longer extension
or a smaller angle).

### Implementation of the wing

<!-- mcp: internal -->

`core/model/src/features/wing.rs` (`WingDef`): placed and operated through
the primitives' `Common` (`primitive.rs`), its tool the kernel's loft
(`Kernel::loft`) through the panel's sections, matched at the leading edge
and the trailing edge's corners, the faces renamed.
`core/model/src/features/wing/panel.rs` (`Panel`): the checks, the sections
and their number. That is the path of one panel with a flat end on one side;
every other wing is sewn from the patches of `core/wing/` (`mitcad_wing`) by
`wing/shell.rs`. The edits of the sections are `wing/sections.rs`, the command
and the queries `core/model-api/src/wings.rs`; the design is
[wings.md](../../../../docs/wings.md).

**The number of sections** (`Panel::enough_shares`). Every section is on
the same knots, so a loft's surface is known from the control points: along
the span each follows the loft's piecewise cubic Hermite interpolation over
the distances of the outlines' centroids. `Panel::deviation` computes that
interpolation as the kernel does and compares it with the true section's
control points at eight places in every span; as the curves' weights are
positive and sum to 1, no point of the surface is farther off than the
control points are. The loft starts with the two ends, then three
sections, and while the greatest distance is over the tolerance the spans
become `n · ∛(distance / tolerance)`: a little more than the fourth-order
error needs, so one or two rounds are enough. The example takes 6 sections,
a panel as long as its chord with 30° of twist 17.

**The volume** is `abs(b) / 6 · (A(0) + 4 A(½) + A(1))` with `A` a
section's area: once the rotation, which keeps an area, is taken out, the
control points run evenly along the span, so the area is a quadratic of it
and Simpson's rule is exact.

Tests: `core.model` (`features::wing::panel`: points computed by
`tools/wing-reference.py`, a program that shares no code with the
evaluator; the number of sections, the refusals),
`core.model.features-construction` (`wing_6185_tests`, the mock kernel:
parameters, edits, undo, redo, save, preview, refusals, operations;
`wing_7196_sections_tests`, the edits of the sections, and
`wing_7196_tips_tests`, wingtips, halves and bodies),
`cli.wing` (OCCT: sections at the root, the middle and the tip, a hole in
the tip and a plane on the root through changes), `cli.wing_operations`
(the constant panel against an extrusion, negative span, join, cut,
intersect), `cli.wing_sections` (several panels, a split, both halves,
separate bodies), `cli.wing_tips` (every wingtip),
`geometry.wing_custom_tips` (guided ones, winglets and transitions),
`cli.airfoil_families` (ends of different families),
and the UI tests `wing` and `wing-docked`.

## Fillet welds leaving a flat out

Along a curved joint edge the corner between the parts may open until their
faces lie nearly flat to each other: a branch pipe set so far to the side
that it touches the main pipe's side leaves no corner where they touch. A
[fillet weld](#weld) stops before such a place and goes on where it fits
again:

- **Where it stops.** Along an edge neither straight nor circular the weld
  reads the corner at the edge's points (about 1 mm apart), and between two
  of them where it could be flat there alone. A place is left out where the
  faces are more than about 168.5° apart, or where the straight face from
  toe to toe would cut into round faces that bend away from the corner (long
  legs beside a flat place). A stretch's end lies within 0.001 mm of where
  the fillet begins to fit; a stretch shorter than 1 mm between two gaps is
  left out with them. The gap is never bridged: the bead ends there with its
  section, and each stretch is a weld of its own (an intermittent weld is
  centred along each).
- **On the faces.** A solid bead of a weld with a gap has its legs bent with
  the faces: cubics through the points laid on them, in place of straight
  steps, which cut up to a few micrometres under a round face between the
  points; the parts are not cut from it, and its faces and their names are
  those of the section's curves. A weld without a gap is instead lofted a
  little into the parts, which are cut from it (**Legs on the parts' own
  faces** above).
- **What is said.** The weld is built with a warning ("the weld is not
  complete: it leaves out the places where the parts' faces lie too flat to
  each other for a fillet weld of this size"), in its preview too. The
  notice's `places` are a box about each gap, or the edge where a whole edge
  is left out. The [`welds`](#welds) row has its `gaps`, and the weld is not
  all around, nor is its symbol on a drawing, whose arrow points at the
  welded part of the edge.
- **Picked and found alike.** A curved edge that is flat all along is left
  out with the same warning when another edge is welded: one picked, or,
  with no edges picked, one that goes on where a welded edge ends.
- **Still refused.** A joint where no fillet fits anywhere ("the parts'
  faces at the edge lie nearly flat to each other; …"), a straight or round
  edge that is flat, and a place outside the gaps that a face does not bear:
  a toe without a face, a side face too short.

Code: `core/model/src/features/weld/stretches.rs` (`laid_of`, `cornered`,
`fitting`, `clears`, `bent_profile`, `goes_on`), `WeldRuns::gaps` and
`WeldRuns::welded_middle` (`core/model/src/features/weld.rs`), and
`weld/own_names.rs` (picked edges by the part's own names). Tests:
`stretches.rs`'s unit tests (a flat place at either end, inside an edge and
between two of the places read; a bead's ends at a gap; long legs on
round faces; bent legs on round faces),
`cli.weld_offset_branch` (the real kernel: a flat place inside an edge; a
joint flat all along) and `cli.weld_offset_branches_reported` (a reported
design: two branches that touch the main pipe's side, picked and found,
saved and opened again, solid and cosmetic, their symbols).

## Wing Structure: ribs and spars

`wing_structure` makes the ribs and the spars of an earlier `wing` of the same
component, to its shape. It reads the wing's definition, not its body: a wing
that is hidden, or cut by a later feature, gives the same ribs, and every
change of the wing changes them. Ribs are flat profiles with their openings in
them, or follow the wing across their thickness.

```json
{"type": "wing_structure", "source": "F1",
 "skin": {"upper_allowance": "1.5 mm", "lower_allowance": "1.5 mm"},
 "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": "100 mm"},
           "thickness": "RibThickness = 2 mm", "material": "wood_balsa"}],
 "overrides": [{"rib": "r1:root", "thickness": "3 mm", "material": "plywood_birch"}],
 "spars": [{"id": "s1", "name": "Main Spar",
            "section": {"type": "tube", "diameter": "12 mm", "wall": "1 mm"},
            "start": {"panel": "p1", "at_ratio": "0 %", "chord_ratio": "30 %"},
            "end": {"panel": "p1", "at_ratio": "100 %", "chord_ratio": "30 %"},
            "clearance": "0.15 mm", "material": "carbon_fiber"}]}
```

| Field | Meaning |
|---|---|
| `source` | the wing. A wing without `sections` has the one panel `p1` |
| `panels` | the ids of the wing's sections it reaches over; left out: all |
| `sides` | of a wing with both halves: `both` (left out), `first` or `mirrored` |
| `source_use` | `reference` (left out): the wing is only the shape, and its bodies are left out of mass, parts lists and every output that names no bodies. `physical`: they count as any body |
| `skin` | `upper_allowance`, `lower_allowance`: room for a skin, square to the wing's surfaces; left out: none |
| `ribs` | [rib groups](#rib-groups) |
| `overrides` | [single ribs' own values](#overrides-of-single-ribs) |
| `spars` | [spars](#spars-and-their-openings) |
| `minimum_material` | what an opening leaves to the rib's edge or to another opening at least before that is a warning; left out: 2 mm |
| `output` | `bodies` (left out), `components` (a component for each body) or `joined` (what touches is one solid) |
| `edges`, `skins`, `lightening`, `joints`, `controls` | [edge stock, skins, lightening openings, joints and control surfaces](#wing-edges-skins-joints); left out: none |

A structure has at least one rib group, spar, edge member, skin, joint or
control surface. A group also has `grain`, how the fibers of its sheet run
(`chord`, left out, `span` or `diagonal`). Every length, angle and share
is a value (a number, an expression or a parameter); a `_ratio` also takes a
percentage. The slots are named by the ids, never by the place in a list:
`ribs[r1].thickness`, `ribs[r1].distribution.spacing`,
`overrides[r1:root].thickness`, `overrides[r1:p1.3/6/root-p1].thickness` (with
the rib's `of` and `between`), `spars[s1].section.diameter`,
`spars[s1].start.chord_ratio`, `skin.upper_allowance`.

### Rib groups

| Field | Meaning |
|---|---|
| `id` | `r1` to `r999`, each once |
| `name` | the ribs are named after it: Rib 1, Rib 2 and so on, from the root; left out: Rib |
| `panels` | the sections' ids; left out: all of the structure's |
| `distribution` | how a stretch (a panel, or with `boundary_ribs` false all neighboring panels together) is divided, below |
| `root_rib`, `tip_rib`, `boundary_ribs` | whether the ends and the panels' shared stations have a rib; left out: true |
| `doubled` | the ends with two ribs: `root`, `tip` or a section's id for the station outside it; `double_gap` is left between them |
| `start_offset`, `end_offset` | how far from its ends the ribs start and end |
| `exclude` | ribs left out, by their keys without the group: `"p1.3"`; stored with their [places](#overrides-of-single-ribs), `{"rib": "p1.3", "of": 6, …}` |
| `extra` | more ribs: `id` (`x1` to `x389`), `panel` and `distance` from its inner end, or `ratio` of its span |
| `thickness` | of the ribs. A rib is centered on its place; those of the root and the tip lie inside the wing. With both halves the root's is one, centered on the root's plane, unless doubled |
| `material` | a material's id |
| `orientation` | `{"type": "root"}` (left out: parallel to the root), `span` (square to the quarter chord line), `spar` with `spar` (square to that spar, which is straight, or straight in every panel) or `angle` with `angle` (turned from the root's plane; positive: the trailing edge outwards) |
| `chord_start_ratio`, `chord_end_ratio` | half ribs: from where to where on the chord |
| `leading_edge_setback`, `trailing_edge_setback` | how much shorter the ribs are at those edges |
| `clearance`, `upper_allowance`, `lower_allowance` | room all round, and the group's own room for a skin in place of the structure's |
| `mode` | `flat` (left out): the outline in the rib's middle plane, extruded; two plane faces. `conforming`: the wing's inside itself between the rib's faces |

| `distribution.type` | Ribs in a stretch |
|---|---|
| `count` with `count` | that many, evenly, the stretch's two ends among them |
| `spacing` with `spacing` | from the start at that distance, and one at the end |
| `max_spacing` with `spacing` | evenly, no farther apart than that |
| `positions` with `positions` | only there: each an `id` (`x1`) and a `distance` from the start of the group's first panel, or a `ratio` of all its panels' spans |

Ribs at one place are one rib: of a group the one at a panel's end before one
inside, and that before an extra one; of two groups the earlier one's, unless
they have different parts of the chord. A rib nearer to an end of the
structure's panels than half its thickness moves in as far.

A rib's **key** says where it comes from: `r1:root`, `r1:tip`, `r1:p1` (at
the station outside the panel `p1`), `r1:p1.3` (the third inside the stretch
that starts with `p1`), `r1:x1` (an extra one), with `+` behind the outer one
of a doubled pair and `:m` on the mirrored half.

### Overrides of single ribs

An override has the `rib`'s key and any of a group's `thickness`, `material`,
`orientation`, `chord_start_ratio`, `chord_end_ratio`, setbacks, `clearance`,
allowances and `mode`, and `cutouts`: `spar`, and its `type` or `clearance` in
this rib. A key without `:m` is for both halves.

The key alone means the rib as the structure is now. The feature is stored with
where that rib is in its stretch: `of` (the stretch's intervals), `between`
(its two ends, `root` or a section's id) and `share` (the rib's share of the
way between them). With another number of ribs later the override goes to the
rib at the same share between the same ends, 3 of 6 to 4 of 8. When there is
none, or the stretch has other ends (a panel was split, `boundary_ribs`
changed), it is not given to a neighbor: the feature warns
(`unresolved_override`), and the query lists the ribs to choose from. A rib in
`exclude` is stored and found in the same way.

Send the three back as they are when you edit something else. To give an
override to another rib, change `rib` and leave the three out. Only some of
them is an error, but `of` alone is taken while it is the number there is now.
Two overrides for one rib are refused, told by the ribs they mean now, not by
their keys.

```json
{"cmd": "edit_feature", "uid": "F2", "def": {"type": "wing_structure", "source": "F1",
 "ribs": [{"id": "r1", "distribution": {"type": "count", "count": 7}, "thickness": 2}],
 "overrides": [{"rib": "r1:p1.3", "thickness": 4,
                "cutouts": [{"spar": "s1", "type": "slot_above"}]}],
 "spars": [{"id": "s1", "section": {"type": "rod", "diameter": 6},
            "start": {"panel": "p1", "at_ratio": 0, "chord_ratio": 0.3},
            "end": {"panel": "p1", "at_ratio": 1, "chord_ratio": 0.3}}]}}
```

### Spars and their openings

| Field | Meaning |
|---|---|
| `id`, `name` | `s1` to `s499`, each once; the name is its body's, left out: Spar |
| `section` | `rod` (`diameter`), `tube` (`diameter`, `wall`), `rectangle` (`width` along the chord, `height`), `square_tube` (`width`, `wall`), `rectangular_tube` (`width`, `height`, `wall`), `upper_cap` and `lower_cap` (`width`, `thickness`, against the inside of the wing's surface) or `web` (`thickness`, `lower_margin`, `upper_margin`) |
| `start`, `end` | `panel`, with `at_ratio` or `at_distance` from its inner end, and `chord_ratio` or `chord_distance` from the leading edge |
| `vertical` | `reference` (`middle`, left out: halfway between the surfaces; `chord`, `camber`, `upper` or `lower`) and `offset`, upwards |
| `rotation_angle` | the section's, about the axis |
| `path` | `{"type": "straight"}` (left out), `per_panel` (a straight body in every panel), `follow` (one bent at the sections; `follow_sweep`, `follow_dihedral` and `follow_twist` false let go of one) or `custom` with `curves`, a [sweep's path](sweeps-surfaces.md) |
| `clearance` | the opening's, on every side; the spar keeps its size. Left out: 0 |
| `cutout` | `{"type": "hole"}` (left out), `slot_above`, `slot_below`, `recess_upper`, `recess_lower` or `none` |
| `material` | a material's id |

A straight spar stays straight: when it leaves the wing, that is a warning. A
flat rib's opening clears the spar through the whole thickness, also of one
that goes through askew. Caps and webs lie against the wing's inside: they take
no `offset`, no `rotation_angle` and no `custom` path. On a
panel whose chord goes along an ellipse only `follow` keeps them against it all
the way: the straight ones lie against it at their ends.

### Bodies, components and materials

- **Bodies** have numbers made of what they are, so that names, materials and
  later features stay with their rib when others come and go. `ribs[].body`
  and `spars[].members[].body` of `wing_structure_info` give them:
  `F2.b1000000` is the root rib of `r1`, `F2.b1001003` its rib `p1.3`,
  `F2.b1000` the spar `s1`. A joined structure is `F2.b0`.
- **Names** follow the definition until you rename a body: Rib 4, Main Spar,
  Main Spar Panel 2, Rib 4 (mirrored). They are in the body folders Wing
  Structure1 Ribs and Wing Structure1 Spars.
- **Materials**: the body's own (`set_body_material`), else the override's,
  else the group's or the spar's, else what any body has. A design that links
  this one gives its ribs and spars the same. The built-in ones
  have typical densities ([Built-in materials](app-and-agents.md#built-in-materials)).
- **`components`**: each body is a component's, kept in step with the
  structure in the same undo step. An edit that would remove a component with
  features, components or drawings of its own is refused.
- **The reference wing** is left out of `properties` without `bodies`, of
  parts lists, exports and prints that name no bodies; such an answer has
  `left_out`, each with `body`, `name`, `reason`, `"reference": true` and
  `reference_of`, the structure's name when it is in this design. An export of
  the visible bodies, or of an occurrence, lists a wing that is among those
  alone. `save_as_single_body` and a pack's component files list it too, and a
  URDF package in `skipped`. In `bodies` and `instances` it has `reference`
  and `reference_of`. Packs, title blocks, purge volumes, the build volume,
  analyses and CAM setups that name no bodies, contact sets and a cable's
  obstacles leave it out as well. A component picked as a whole stands for
  its other bodies, and for the wing when it places nothing else. Named, it
  is measured and written; a body item puts it
  on a print plate, where it is printed and analysed. A design that links
  this one takes it as a reference too. A copy of it (pasted, Move/Copy with
  Copy, a Mirror or a pattern of bodies) is a reference when the same command
  copies a body of its structure too, and a body as any other alone.

#### A structure in studies and formulas

An aircraft study takes its wing's shape from a Wing or a Wing Structure by
`surfaces[].wing` ([an aircraft linked to its
wing](simulation.md#linked-wings)): the
outer shape also of open ribs, the structure's ailerons and flaps, and the mass
of its parts, each once. `wing_structure_comparison` tells whether two
structures have the same outer shape and how their ribs, spars, volume, mass,
center of gravity and inertia differ.

The number of ribs, the length of the spars, the volume, the mass and the
center of gravity are values of a [Measured
Parameter](construction-measure.md#a-wings-values) for later features'
formulas. The wing and the structure themselves cannot use them.

### What does not fit

What does not fit is a warning of the feature with its places, and the bodies
are there to be looked at:

| Kind | |
|---|---|
| `envelope` | a spar leaves the wing's inside |
| `surface_exit` | an opening breaks through the rib's outline although it is a `hole`, or on a closed side of a slot or a recess |
| `little_material` | less than `minimum_material` is left beside an opening, where a slot or a recess is not open |
| `overlapping_openings` | two openings run into each other |
| `spar_interference` | two spars run through each other; one in the bore of the other does not |
| `disconnected` | an opening parts a rib |
| `past_end` | a leaning rib goes past the wing's end |
| `panel_transition` | a `per_panel` spar passes a panel that the structure leaves out, or two of its pieces are turned against each other where two panels meet |
| `unresolved_override` | the rib of an override or one that was left out, or the spar of an override's opening, is gone, or two overrides are for one rib |

Values that make no part are refused in words, and the design stays as it was:
a wall that does not fit its tube, a rib with nothing left between the skins, a
spar's end outside its panel, a rib thicker than its panel and those beside it
in the structure are long together. A parameter or an edit of the wing that
makes a structure impossible stands, and the structure fails until one of them
is changed. These are checks of geometric fit. They do not say that a wing is
strong enough; say so when you hand a design over.

| Query | Fields | Answer |
|---|---|---|
| `wing_structure_info` | `uid`, a Wing Structure, or `def`, a definition not made yet; with both, `uid` is the feature that `def` edits | `counts`, `sides`, `ribs`, `spars`, `findings`, `unresolved` and `note`, below; for values that make no structure only `error`, a sentence, with `error_detail` and `places` where there are some, and `spars` (ids), `ribs` (the ids of rib groups) and `rib` (a rib's key) where it is about one of those. Nothing changes in the design |

```json
{"query": "wing_structure_info", "uid": "F2"}
```

- `ribs`: `key`, `name`, `body` (its number), `uid` (its body, of a computed
  feature), `group`, `mirrored`, `panel` (not at the root and the tip), `of`,
  `between` and `share` (its place in its stretch), `at` (from the root's
  plane), `thickness`, `material`, `mode`, `plane` (`origin`, `x_axis`,
  `y_axis`, `normal`), `edge_excess` (how far a flat rib stands out of the
  wing's inside at most, on a tapered wing), `outline` (a closed line) and
  `openings` (`spar`, `type`, `outline`);
- `spars`: `id`, `name`, `material`, `section` (the nominal sizes), `cutout`,
  `clearance`, `opening` (the sizes with the clearance on both sides) and
  `members`, its bodies: `key`, `name`, `body`, `uid`, `mirrored`, `panel` and
  `axis` (a line);
- `findings`: `kind`, `message`, `rib` (its key), `spars` (ids), `places` and
  `amount`, mm, where there is one;
- `unresolved`: `rib` as the override names it, `of`, and `choices`, the keys
  of the ribs it can be given to; with `"excluded": true` it is a rib of a
  group's `exclude`.

Lengths are in mm, points in the component's coordinates.

### Implementation of the wing structure

<!-- mcp: internal -->

`core/model/src/features/wing_structure.rs` (`WingStructureDef`) with
`wing_structure/`: `parts.rs` the definition's parts, `ids.rs` what names what,
`source.rs` the wing, `settings.rs` the values, `fit.rs` the whole structure
without a kernel on the evaluated wing (`core/wing/`, `mitcad_wing`),
`solids.rs` its solids, `record.rs` what the document keeps of them. A flat rib
is its outline with the holes in it, extruded: only slots, recesses and the
openings of a conforming rib are cut. What the document makes of the bodies is
`core/model/src/document/wing_structures.rs`, the query
`core/model-api/src/wing_structures.rs`; the design, the bodies' numbers and
the faces' names are in [wings.md](../../../../docs/wings.md).

Tests: `core.model.features-construction` (`wing_structure_7196_tests`, the
mock kernel) and `mitcad_wing`'s own of the layout, the outlines, the spars,
the openings and the checks.

## To Object in older designs

Before MitCad 0.97 a one-sided `extrude` of profiles, sketch curves or body
edges, or of thin walls, went toward the object moved by its `offset`; now it
goes toward the object where it lies itself. The two differ where the
extrusion is set to go away from the object (after `flip`) and the offset is
longer than the way back: from a sketch at z = -52.4 facing down, up to a face
at z = -15 with offset 46, it used to end at z = -61, 8.6 below the sketch,
and a new one ends at z = 31, with `flip` or without.

A one-sided `extrude` of a planar body face (`profile_face`) never turned
round then: up to a plane 10 behind the face with `offset` 15 it ended 5 in
front of the face, and a new one ends 25 behind it. With an `offset` not
longer than the way to the object it fails, as it did (`the target lies
behind the start of the sweep`), until `flip` sends it into the material.

`direction_by_offset` (optional, `true` or left out): the extrusion goes the
older way. A design saved before 0.97 gets it on every such extrusion with an
`offset` when it is opened, so that its geometry stays as it was. It stays
through edits that leave it out, saves, copies and scripts; `false` in an
`edit_feature` takes it off. With it `flip` turns an extrusion whose offset is
longer than the way back: the one above then ends at z = 31.

The design file lists these extrusions (`directions_by_offset`, `["F147"]`; an
empty list when none is one). A design without the list that was saved last by
0.97, or by a program that writes no statistics (`mitcad-cli`), can hold
extrusions of either time. One in it goes the way a new one does, unless a
sketch on its end face was placed where only the older way ends: less than the
offset ahead of the start. (Of a body face's extrusion the sketch does not
tell it.)

```json
{"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c2}"}],
 "extent": {"type": "to_object", "offset": 46,
            "object": {"type": "face", "body": "F2.b0", "face": "F2:end(r{c1})"}},
 "operation": "join", "direction_by_offset": true}
```

### Implementation of the older direction

<!-- mcp: internal -->

`ExtrudeDef::direction_by_offset` (`core/model/src/features/extrude.rs`, with
`directing_offset` and `settle_direction`), set by
`core/model/src/file/extrude_directions.rs`; the file lists those extrusions
as `directions_by_offset` at its top level. `ExtrudeFeatureSpec` takes it to
`turns_to_target` (`geometry/src/extrude.cpp`), and with
`FaceExtrudeSpec::direction_by_offset` `geometry/src/face_extrude.cpp` does
not ask its own. Tests: `extrude_directions_7491_tests`
(`core.model.features-extrude`), `geometry.suite.extrude_feature`,
`geometry.suite.face_extrude`, `cli.extrude_direction_reported` and
`cli.extrude_face_direction_saved`.

## Directions of a moved body

A body has two directions of its own, numbers in its component's
coordinates: its [grain direction](build.md#a-bodys-grain-direction) and a
[print orientation](printing.md#a-bodys-print-orientation) given as a
direction down. They follow the body: along the same edges of it, and the
same side down, wherever a feature turns it.

| What turns the body | The directions |
|---|---|
| [`move`](#move) without `copy` | turn with it |
| [`align`](#align) | turn with it |
| [`body_transfer`](assemblies.md#body-transfers-body_transfer) | are converted with it into the other component's coordinates |
| [`reorient_design`](#what-reorient-design-rewrites) | turn with it, also those of an imported body |
| [`scale`](#scale), and what changes a body without moving it | stay |
| a `move` with `copy`, a pattern, a mirror | stay on the body; the copies have none of their own |
| a move of its component (`move_occurrence`, a joint) | stay, as the body does in its component |
| `move_to_component` into an existing component placed otherwise | are converted with the body into that component's coordinates |
| `discard_history` with `flatten`, `save_component_as_design` with `replace`, of a part placed turned | the new body's are turned as its shape is |

- **Through the timeline.** What counts is what moves the body before the
  marker, one feature after another. A move that is edited turns them
  another way; one that is suppressed, deleted or after the marker does not
  turn them. A feature between two moves (a print-shaped hole, a split for
  the print bed) sees them as they are on the body there.
- **Set after a move.** A direction that is set is as given on the body as
  it lies at the marker: the moves before it do not turn it again. It is
  on that edge of the body from then on, also when an earlier move changes.
- **Frozen bodies.** Discard History, a component copied or saved as its
  bodies and a derived component made from its features give the new
  bodies the directions as they were on the old ones, turned with the
  shape where the new body is in other coordinates. A copy that Save
  Component as Design freezes has them as they were on the body it copies,
  before the component's own later moves, which turn the copy too. A linked
  design gives its linked bodies its directions down as its own moves
  turned them.
- **What a new body has no name or split for.** A piece or connector part
  of a [split for the print
  bed](printing.md#split-for-the-print-bed-split_for_bed) has the direction
  it took from the body that was split as its own once it is such a new
  body: the split is gone. A [print bed face](printing.md#print-bed-faces)
  is kept by its new name; a linked body of a component replaced by a link
  has it as a direction instead, the face's outward normal, and so has a
  body on which no face has the name (the face is in pieces since).
- **Designs saved before.** A design saved by a MitCad without this shows
  the directions it showed, whatever moved their bodies. The first edit
  keeps them as directions that follow the body from there; a print-shaped
  hole made before a move then points away from the side that is down on
  the body as it lay there. (A piece of a split for the print bed whose body
  lies on a print bed face takes its own moves at once.)

The design file keeps `grain` and `print_down` as the body lay before the
features that move it, and lists the bodies that such a feature moves at its
top level: `"directions_before_moves": {"F2.b0": ["grain", "print_down"]}`. A
direction of such a body that is not listed was saved by a MitCad without
this. A MitCad without this opens the design with a warning and shows the
directions as they are kept, not turned.

### Implementation of a body's directions

<!-- mcp: internal -->

`core/model/src/document/body_directions.rs`: `body_turn` adds up the rigid
motions (`Output::moved`) of the features that kept the body's id;
`PrintDown::shown` turns a kept direction by it for
`Document::body_own_grain`, `Document::print_orientation` and
`EvalContext::print_orientation`; `Document::direction_to_keep` turns one
that is set back; `Document::settle_body_directions` does so with those of
an older design (`PrintDown::is_as_it_lies`) for the state to edit.
`DocState::turn_kept_directions` is Reorient Design's.
`BodyAttributes::turn_directions` turns the directions that a new body takes
(Discard History with Flatten, Save Component as Design),
`Document::directions_frozen_after` those of a frozen copy, and
`DocState::rebase_directions` those of the bodies that Move Features builds
in other coordinates. `Document::body_attributes_made_own` gives a piece
the direction of the body that was split, `Document::print_bed_face_down` a
print bed face's. Tests:
`turned_directions_7678_tests` (`core.model.assembly`),
`kept_bed_faces_7680_tests` (`core.model.assembly`),
`body_directions_7673_tests` (`core.model.assembly`),
`the_roof_points_away_from_the_side_down_of_a_turned_body`
(`core.model.features-holes`),
`the_pieces_of_a_cut_at_a_plane_take_the_body_s_direction`
(`core.model.print`),
`a_linked_design_brings_its_print_orientations_as_directions`
(`core.model.links`) and
`ninety_degrees_about_x_turns_the_bodies_and_rewrites_the_origin_references`
(`core.model.files-designs`).

## New Bodies and New Components

An [extrude](#extrude) and a [revolve](#revolve) take two more operations,
which make one of each selected area where `new_body` and `new_component`
make one of what touches:

- `new_bodies`: a body of its own for each area. Areas that touch stay
  apart, each with its own walls on the border they share.
- `new_components`: a component of its own for each area, its body in it.
  Each is placed as `new_component` places its one and gets a free name
  (`Component1`, `Component2`, …).

```json
{"type": "extrude",
 "profiles": [{"sketch": "F1", "region": "r{c1}"}, {"sketch": "F1", "region": "r{c2}"}],
 "extent": {"type": "distance", "distance": 4}, "operation": "new_components"}
```

One feature makes all of them: one item of the timeline, one undo step.
With one area they make what `new_body` and `new_component` make.

**What an area is.** A profile with its holes; a whole sketch text (one
component holds its letters, and each separate solid of it, the dot of an i
too, is a body); of `profile_curves` and `profile_edges` each area that the
closed loops bound; of thin walls (`thin`) the walls of each profile, or of
each run of picked curves or edges that join end to end. A body face as the
profile is one area, and a surface has none: both refuse the two (`a body
face is one area: choose New Body or New Component`). Every other feature
that has an `operation` refuses them too (`only Extrude and Revolve have
the operation New Bodies (new_bodies), one for each selected area: use New
Body (new_body)`).

**Each area by itself.** Start, extents, tapers, Taper Edges, profile
offset, wrap and thin walls act on each area as if it were the only one:
with a taper two touching areas narrow each alone, and a `to_object` extent
ends each where it meets the object. The bodies are not joined to each other
or cut from each other, also where two of them overlap (an outward taper or
offset, a revolve whose areas turn into each other). An area that cannot be
made, or of which nothing is left, fails the feature (`one of the selected
areas cannot be made: …`) with that area as its place. An area that is gone
from the sketch warns as a missing profile does, and the others are made;
one that a sketch change made a part of another selected area warns too (`a
selected area is part of another selected area now and makes no body of its
own`).

**Which body is whose.** Each area has a number: `area` in its entry of
`profiles`, or, for picked curves and edges, a number for each pick in the
definition's `areas`. The document gives them; a definition in a command
leaves them out. A profile that an edit keeps keeps its number, wherever it
is in the list and also when a sketch change gave its region another name.
Its body keeps its uid and its component stays, with their names, materials,
looks, joints and later features. A profile that is added makes a new body
or component; one that is removed takes its own away. The numbers of removed
areas are not used again (`next_area`). A profile that a line cuts in two
stays one area: one body where the pieces touch, else a body for each piece,
all in the one component.

The edit that removes a profile is refused while its component holds more
than the feature made: `Component2 has features or occurrences of its own;
delete them first, or keep its profile` (drawings likewise). Deleting one of
the components takes its area out of the feature; deleting the feature takes
all of them.

**Changing the operation.** The later features follow the bodies between all
seven operations ([Features that follow an operation
change](core.md#features-that-follow-an-operation-change)). A later feature
that needs bodies which are now in two components stays where it was and says
so. New Body edited to New Bodies keeps the uid of each body for the first
of its areas.

**Copies.** A pattern or a mirror of the feature makes a body for each area
of each copy, in the pattern's component.

**Answers.** `add_feature`, `edit_feature` and `preview` list the areas in
`areas`, one row each: `area` (its number), `profiles` (`sketch`,
`region`), `curves` (`sketch`, `curve`) or `edges` (`body`, `edge`),
`bodies` (uids; none for an area the sketch has no more), and with
`new_components` `component` and `occurrence`. The `timeline` query lists
the components in `made_components`.

```json
{"uid": "F2", "areas": [
  {"area": 0, "profiles": [{"sketch": "F1", "region": "r{c1}"}], "bodies": ["F2.b0"], "component": "C1", "occurrence": "O1"},
  {"area": 1, "profiles": [{"sketch": "F1", "region": "r{c2}"}], "bodies": ["F2.b1"], "component": "C2", "occurrence": "O2"}]}
```

Code: `core/model/src/features/areas.rs` (what the two features share),
`features/extrude/area_tools.rs`, `features/revolve.rs`,
`document/made_areas.rs` (numbers and components),
`document/operation_follow.rs`, `core/model-api/src/made_areas.rs`. Tests:
`core.model.features-extrude` (`area_operations_7513_tests`),
`core.area_operations.extrude`, `core.area_operations.revolve` (the real
kernel) and `ui-area-operations`.

## Wing edges, skins, joints

A [`wing_structure`](#wing-structure-ribs-and-spars) also makes
what is built round its ribs and spars. Each list is optional; a structure
without them is what it was. Every value is a parameter as a rib group's are,
its slot named by the ids: `edges[e1].section.width`, `skins[k1].thickness`,
`lightening[l1].kept[x1].start_ratio`, `joints[j1].pins[x1].diameter`,
`controls[c1].hinges.width`. Everything is worked out on the wing, so all of it
follows the wing, and the ribs and spars make room for it by themselves.

```json
{"type": "wing_structure", "source": "F1",
 "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": 100}, "thickness": 2}],
 "spars": [{"id": "s1", "section": {"type": "tube", "diameter": 12, "wall": 1},
            "start": {"panel": "p1", "at_ratio": 0, "chord_ratio": "30 %"},
            "end": {"panel": "p2", "at_ratio": 1, "chord_ratio": "30 %"},
            "path": {"type": "per_panel"}}],
 "edges": [{"id": "e1", "side": "trailing", "section": {"type": "triangular", "width": 25},
            "start": {"panel": "p1", "at_ratio": 0}, "end": {"panel": "p2", "at_ratio": 1},
            "clearance": 0.1, "material": "wood_balsa"}],
 "skins": [{"id": "k1", "name": "D-Box", "end": {"spar": "s1"}, "thickness": 1.5,
            "material": "wood_balsa"}],
 "lightening": [{"id": "l1", "shape": {"type": "round"}, "edge_width": 5, "web_width": 6}],
 "joints": [{"id": "j1", "at": "p1", "section": {"type": "rod", "diameter": 8},
             "chord_ratio": "45 %", "inner_depth": 80, "outer_depth": 80, "clearance": 0.1}],
 "controls": [{"id": "c1", "kind": "aileron", "start": {"panel": "p2", "at_ratio": "20 %"},
               "end": {"panel": "p2", "at_ratio": "90 %"}, "hinge_ratio": "75 %", "gap": 1}]}
```

A place along the span (`start` and `end` of edge stock and of a control
surface) is a `panel` with `at_ratio` or `at_distance` from its inner end.

#### Edge stock

| Field of `edges[]` | Meaning |
|---|---|
| `id`, `name` | `e1` to `e499`, each once; left out: Leading Edge or Trailing Edge |
| `side` | `leading` or `trailing` |
| `section` | `fitted` (`width`, `end_width`: the wing's own front or rear part), `triangular` (the same at the trailing edge), `rectangle` (`width` along the chord, `height`), `round` (`diameter`) or `sketch` (`profile`: a closed profile with its origin at the edge, x into the wing and y up) |
| `start`, `end` | over which part of the span |
| `clearance` | between the stock and the ribs; left out: 0 |
| `machining_allowance` | left on every side of the blank it is cut from; the finished part and the ribs do not change. Left out: 0 |
| `material`, `grain` | a material's id; `span` (left out), `chord` or `diagonal` |

A member is one body in every panel it reaches. A bar, a rod or a sketched
section is cut off at the wing's surface, so that nothing stands out of the
wing. The ribs end where the stock begins, over their whole thickness. A
`leading_edge_setback` or `trailing_edge_setback` of the rib is not added to
that: the larger of the two counts.

#### Skins

| Field of `skins[]` | Meaning |
|---|---|
| `id`, `name` | `k1` to `k499`; left out: Skin or Shell |
| `form` | `sheet` (left out): in every panel one body round the nose, or an upper and a lower one where it starts behind the leading edge. `shell`: one closed hollow body over neighboring panels, for printing or laying up |
| `sides` | `both` (left out), `upper` or `lower` |
| `panels` | the sections' ids; left out: all of the structure's |
| `start`, `end` | where on the chord it starts and ends: `ratio`, `distance` from the leading edge, or `spar`, the middle of that spar. Left out: the leading and the trailing edge. `end` at the main spar makes a D-box that follows the spar |
| `thickness`, `lower_thickness` | square to the wing's surface; the lower side's left out: `thickness` |
| `root_wall`, `tip_wall` | a shell's end walls; left out: `thickness` |
| `material`, `grain` | as edge stock's |

The outside of a skin is the wing's surface. What lies under it moves in by its
thickness: `skin`, a group's allowances and this thickness are not added, the
largest counts. A `flat` rib stands into a skin over the whole chord by its
`edge_excess` on a leaning or tapered panel; a `conforming` one touches it all
over. `skin` alone is still room for a covering that is not made. Where the
sheets of both surfaces reach the trailing edge they meet in the middle of it,
and neither goes into the other. A
shell goes all round, so it takes neither `sides` nor `start` and `end`. Where
a sheet is thicker than the wing toward a sharp trailing edge it ends there;
where nothing is left inside, or a tight curve leaves no offset, the definition
is refused in words and the design stays as it was.

#### Lightening openings

| Field of `lightening[]` | Meaning |
|---|---|
| `id`, `name` | `l1` to `l499` |
| `ribs`, `exclude` | the rib groups' ids (left out: all); ribs without them, by their keys (`r1:root`) |
| `shape` | `round`, `ellipse`, `rounded_rectangle` (`corner_radius`), `outline` (`corner_radius`: along the rib's outline between two upright sides) or `sketch` (`profile`, put into the middle of each bay) |
| `chord_start_ratio`, `chord_end_ratio` | the part of the chord they are in |
| `kept` | parts of the chord that stay whole: `id` (`x1`), `start_ratio`, `end_ratio` |
| `edge_width` | the least distance to the rib's outline |
| `web_width` | the least distance to any other opening |
| `maximum_width`, `maximum_height` | of one opening; a longer bay gets several |
| `minimum_size` | one that would be smaller is left out; left out: 3 mm |

The bays are what lies between the openings for spars, joiners and hinges.
An opening that does not fit is left out and told (`opening_skipped`); no width
is ever made smaller than asked. An override of a rib has `lightening`, each
with the definition's id (`lightening`) and `edge_width`, `web_width`,
`maximum_width` or `maximum_height` of its own.

#### Joints

| Field of `joints[]` | Meaning |
|---|---|
| `id`, `name` | `j1` to `j499`; left out: Joiner |
| `at` | `root`, or the section at whose outer end the wing comes apart |
| `form` | `straight` (left out) or `angled`: bent at the joint, along each panel |
| `section` | `rod`, `tube`, `rectangle`, `square_tube` or `rectangular_tube`, as a spar's |
| `chord_ratio` or `chord_distance`, `vertical` | where it is in the wing's section, as a spar's |
| `inner_depth`, `outer_depth` | how far it goes into the side nearer the root and the other one, along itself |
| `minimum_depth` | what it goes in at least; left out: one and a half times its height |
| `clearance` | round it in its sockets |
| `sleeve_wall` | the wall of a tube round it in each side; left out: none |
| `pins` | more pins beside it: `id` (`x1` to `x8`), `chord_ratio` or `chord_distance`, `diameter`, `depth` into each side, `clearance` |
| `material`, `sleeve_material`, `pin_material` | materials' ids |

At a joint the station has two ribs, one on each side, and the spars, the edge
stock and the skins end there, so that the two sides are bodies of their own;
with both halves a joint at the root gives each half its own root rib. The
joiner's sockets are openings of the ribs with `joint` in place of `spar`. A
joiner does not cut a spar: one in its way is told. `comes_off` of
`wing_structure_info` is the direction in which the outer side leaves.

#### Control surfaces

| Field of `controls[]` | Meaning |
|---|---|
| `id`, `name` | `c1` to `c499`; left out: Aileron or Flap |
| `kind` | `aileron` (the two sides go against each other) or `flap` (together) |
| `start`, `end` | its span |
| `hinge_ratio`, `hinge_end_ratio` | where on the chord the hinge line is at the start and at the end; left out: as at the start |
| `height` | of the hinge line: `middle` (left out), `upper` or `lower` |
| `gap`, `end_clearance` | from the wing to the hinge line; at each end, left out: 0. In a panel with dihedral the hinge line leans, so the surface moves along the span as it turns and needs room at its ends: about 1.3 mm at 8 degrees on a chord of 230 mm. Too little is told (`control_travel`) |
| `bevel_angle` | of its nose, to both surfaces; left out: 30 degrees |
| `neutral_angle`, `up_angle`, `down_angle` | where it rests, positive with the trailing edge down, and how far it goes from there each way, both positive; left out: 0 and 20 degrees |
| `hinges` | flat hinges of two leaves and a pin: `count`, `width` along the hinge line, `leaf` into each side, `thickness`, `pin_diameter`, `clearance` of their recesses. Left out: none |
| `material`, `hinge_material` | materials' ids |

The surface is a body of its own with the wing's shape behind the hinge line;
ribs, skins and edge stock end in front of it. It keeps to one straight hinge
line: one that would go over a bend of the wing is refused. Its two sides, the
leaves and the pins stay separate bodies also in a `joined` structure, so that
a joint of the assembly can turn them. `motion` of `wing_structure_info` has
the angles and `ratio`, 1 or -1: how the side moves for one input.

#### More findings

| Kind | |
|---|---|
| `edge_conflict` | edge stock runs into a spar or another member, does not meet its neighbor at a panel break, or does not go on into a wingtip |
| `skin_fit` | two skins lie in one place, or a rib does not touch the skin over it |
| `opening_skipped` | a lightening opening that has no room |
| `joiner_fit` | a joiner or a pin stands out of the wing, does not go in deep enough, or something is in its way |
| `control_travel` | a control surface runs into the wing, a spar or another one between its two ends of travel |

`wing_structure_info` then also has `edges`, `skins`, `joints` and `controls`,
each entry with its `members`: `key`, `name`, `body`, `uid`, `mirrored`,
`material`, `stock`, and `outline`, `axis` or `hinge_line`. A rib has `stock`,
and `lightening` (`id`, `width`, `height`, `outline`) when it has such
openings; a finding has `parts`, the ids of the edge stock, skins, openings,
joints and control surfaces it is about, when there are some. `stock` is what a
part is made from: `form` (`sheet`, `bar`, `rod`, `tube`, `rectangular_tube`,
`block`, `shell`, `hardware`), its sizes, `length`, `end_angles` (radians, from
square), `grain` and `flat`. A refusal names what it is about in `parts`.

## Wing parts

| Query | Fields | Answer |
|---|---|---|
| `wing_production` | `uid`, a computed Wing Structure | `structure` (its name), `parts`, `groups`, `stock`, `totals` and `left_out`, below. Nothing changes in the design |

```json
{"query": "wing_production", "uid": "F2"}
```

It lists the bodies the structure has now, so an edit leaves no part of before:

- `parts`: `mark`, `name`, `body`, `kind` (`rib`, `spar`, `joined`, `edge`,
  `skin`, `joint`, `control`, `hinge`), `side` (`left`, `right`, seen from the
  seat, or `both`), `panel`, `quantity` (how often the design places it),
  `material` and `material_name` (null without one), `form`, `size` (`12 x 1
  mm`), `thickness`, `length`, `end_angles` (radians), `grain`, `volume`,
  `mass` (kg; null without a material), `output` (`dxf`: cut from its outline,
  or `3d`) and `reason`, why it has no outline;
- `groups`: the flat parts by `material`, `thickness` and `grain`, with
  `material_name`, `marks` and `quantity`;
- `stock`: bars, rods, tubes and blocks by `material`, `form` and `size`, with
  `marks`, `lengths` and `total_length`;
- `totals`: `parts`, `volume`, `mass` and `without_material`, the marks of the
  parts whose mass is not counted;
- `left_out`: the wing that is only the shape, and bodies that a later feature
  used up.

The **mark** is made of the rib's or the part's key and its side, `R1-P1.3-L`,
so it stays with its part when others come and go, and two ribs of one size
have two.

```json
{"cmd": "export_wing_production", "uid": "F2", "directory": "wing"}
```

`export_wing_production` writes into a folder that is there: a DXF in
millimeters of each flat part, with its openings and its mark as a text on the
layer `LABEL`; a STEP file of each other part; and `<structure> Parts.csv`, the
list with every part's file. `marks` takes only some of them. A file that is
there is written over only with `"replace": true`. The answer has `files`
(`name`, `kind`, `mark`, `body`), `stale` (files that the folder's earlier list
names and the wing no longer has; they are not deleted) and `warnings`.

```json
{"cmd": "nest_wing_production", "uid": "F2", "width": 1000, "height": 300}
```

`nest_wing_production` nests the flat parts on sheets of `width` along the
grain and `height`, a [nest](manufacturing.md) for each group, with
`spacing` and `edge` as `nest_parts` has them. Called again after an edit it
nests the same nests again and deletes those of groups that are gone. The
answer: `nests`, each as `nest_parts` gives it with `name` and `marks`, and
`removed`. One undo step.

#### Implementation of the wing's parts

<!-- mcp: internal -->

`core/wing/`: `level.rs` (bodies between sections), `edges.rs`, `skins.rs`,
`lightening.rs`, `joints.rs`, `controls.rs`. `core/model/src/features/
wing_structure/`: `built.rs` the definition, `built_settings.rs` its values,
`assembly.rs` the parts with their names, numbers and stock, `solids/parts.rs`
their solids. `core/model-api/src/wing_production.rs`: the list, the files and
the nests. Design: [wings.md](../../../../docs/wings.md). Tests:
`geometry.wing_edge_stock`, `geometry.wing_skins`, `geometry.wing_lightening`,
`geometry.wing_joiners`, `cli.wing_control_surfaces`,
`cli.wing_production_pack`, `cli.wing_production_reopened` and
`mcp.wing_production`.

## Propeller: a hub and equal blades

A propeller of solid blades from one definition: a hub, an optional shaft
bore, and equally spaced blades through sections at stations along the
radius. No sketch, no plane and no loft is made for it. The airfoils are
[the shared definition](sketch-geometry.md#an-airfoils-profile-values), each
a generated one or [a file's](sketch-geometry.md#an-airfoil-from-a-file).

```json
{"type": "propeller", "plane": "xy", "diameter": "Diameter = 300 mm", "count": 3,
 "rotation": "clockwise", "hub_diameter": "40 mm", "hub_length": "32 mm",
 "bore_diameter": "8 mm",
 "profile": {"type": "naca_four_digit", "camber_ratio": "4 %",
             "camber_position_ratio": "40 %", "thickness_ratio": "12 %"},
 "stations": [
   {"id": "s1", "radius": "22 mm", "section": {"type": "circle", "diameter": "Shank = 14 mm"}},
   {"id": "s2", "radius": "30 mm", "section": {"type": "circle", "diameter": "Shank"}},
   {"id": "s3", "radius_ratio": "28 %", "section": {"type": "ellipse", "chord": "20 mm", "thickness": "11 mm"}},
   {"id": "s4", "name": "Middle", "radius_ratio": "50 %",
    "section": {"type": "airfoil", "chord": "MiddleChord = 34 mm"}},
   {"id": "s5", "radius_ratio": "90 %", "section": {"type": "airfoil", "chord": "18 mm"}}],
 "pitch": "Pitch = 150 mm", "twist_axis_ratio": "25 %",
 "tip": {"type": "elliptical", "length": "12 mm", "chord_reference_ratio": "50 %"},
 "operation": "new_body"}
{"type": "propeller", "plane": "xy", "start_angle": "90 deg", "rotation": "counterclockwise",
 "diameter": 250, "count": 2, "hub_diameter": 34, "hub_length": 24,
 "profile": {"type": "naca_four_digit", "camber_ratio": 0.04,
             "camber_position_ratio": 0.4, "thickness_ratio": 0.12},
 "stations": [
   {"radius": 20, "section": {"type": "circle", "diameter": 12}},
   {"radius": 34, "section": {"type": "ellipse", "chord": 16, "thickness": 9}, "blade_angle": "34 deg"},
   {"radius": 60, "blade_angle": "22 deg",
    "section": {"type": "airfoil", "chord": 26,
                "profile": {"type": "naca_four_digit", "camber_ratio": 0.02,
                            "camber_position_ratio": 0.4, "thickness_ratio": 0.18}}},
   {"radius": 110, "section": {"type": "airfoil", "chord": 16}, "blade_angle": "11 deg"}],
 "tip": {"type": "rounded", "length": 4}, "transition": {"length": 8, "growth_ratio": "120 %"},
 "output": "separate", "operation": "new_body"}
```

| Field | Unit | Meaning |
|---|---|---|
| `plane`, `center`, `at`, `links` | | where the **middle of the hub** lies, as a [cylinder's](#box-cylinder-cone-sphere-torus) base center. The plane is the plane of rotation, its normal the shaft's axis, which points the way the propeller **pulls** |
| `start_angle` | angle | the first blade from the plane's x axis, about the normal; left out: 0 |
| `rotation` | | `clockwise` (left out) or `counterclockwise`, [seen from behind](#the-propellers-axes-and-signs) |
| `used_as` | | `propeller` (left out) or `wind_turbine`, [turned by the wind](#a-wind-turbine-from-propeller) |
| `diameter` | length | the circle the blades sweep, **their tips included** |
| `count` | whole number | the blades, 1 to 60 |
| `hub_diameter`, `hub_length` | length | the hub, a cylinder, half its length on either side of the plane |
| `bore_diameter` | length | a round bore along the shaft, less than 0.98 of the hub's; left out: none |
| `profile` | | the airfoil of every airfoil station without one of its own |
| `stations` | | two to 40, from the hub outward; below |
| `pitch` | length | a constant geometric pitch, above 0; left out: the stations' `blade_angle` |
| `twist_axis_ratio` | share of the chord | the point of every airfoil on the blade's axis, about which the blade is twisted, 0 the leading edge, 1 the trailing edge; left out: 0.25 |
| `trailing_edge` | | of every airfoil: `standard` (left out), `sharp`, or `custom` with `thickness`, the same at every station |
| `tip` | | how the blade ends; left out: `flat` |
| `least_thickness` | length | the blade is nowhere thinner, its trailing edge and its tip included, but in its round nose (for a printed blade); left out: as thin as its sections |
| `transition` | | the blade growing towards the hub: `length` from the hub's surface, `growth_ratio` 1 to 3 the size there |
| `blend_radius` | length | rounds the edges between the hub and the blades of one joined solid; with half the root's height along the shaft it must be less than half the hub's length |
| `output` | | `joined` (left out), `separate` or `single_blade` |
| `operation`, `participants` | | as a cylinder's; `separate` only makes new bodies |

A **station**:

| Field | Unit | Meaning |
|---|---|---|
| `id` | | `s1`, `s2`, …: what the station's parameters are named after (`stations[s4].chord`). It stays through every edit; a station sent without one gets the next free number |
| `name` | | what messages and the panel call it |
| `radius` or `radius_ratio` | length, or share of the outer radius | from the shaft's axis: one of the two. A share moves with the diameter, a radius stays |
| `section` | | `circle` with `diameter`; `ellipse` with `chord` and `thickness`; `airfoil` with `chord` and optionally a `profile` of its own; `plate` with `chord`, `thickness` and optionally `camber_ratio` (left out: flat) at `camber_position_ratio` of the chord (left out: 0.5) |
| `blade_angle` | angle | without a `pitch`, of every station that is not a circle; less than 90° either way |
| `sweep` | length | how far the section lies behind the blade's straight axis in the plane of rotation, against the way the blade moves; negative: ahead. Left out: 0 |
| `lean` | length | how far it lies along the shaft, the way the propeller pulls; negative: the other way. Left out: 0 |

Circles come first, at the root, and the last station is an airfoil or a
plate. The
station with the longest chord may be anywhere, with narrower ones outside
it. Every number is a value (a number, an expression or a parameter) and
becomes a dimension of the feature, the count and the ratios too, which also
take a [percentage](parameters.md#ratios-in-percent).

### The propeller's axes and signs

Drawn in the user guide,
[Propeller](../../../../docs/user-guide/create-features.md#propeller).

- **The way it pulls** is the plane's normal, for both rotations.
- **The rotation** is what one sees from behind, looking the way it pulls.
  Clockwise is by the right-hand rule about the normal: on the XY plane the
  blade along +X moves towards +Y. `counterclockwise` mirrors the blade, so
  that the propeller still pulls along the normal; it does not turn the
  same blade over.
- **The blade angle** lies between the section's chord and the plane of
  rotation. Positive has the leading edge ahead, on the side it pulls to.
- **Sections** are flat and square to the blade's axis, which goes from the
  shaft's axis through the middle of each round section and through each
  airfoil at `twist_axis_ratio`.

### A wind turbine from Propeller

`"used_as": "wind_turbine"` makes the rotor that the wind turns from the same
values. The wind comes from where the plane's normal points to and blows
against it, for both rotations; `rotation` is seen from behind, looking into
the wind. A positive blade angle, and a `pitch`, turn the leading edge into the
wind, as on every wind turbine: about 0 to 5° at the tip and 20 to 30° near the
hub. Only the airfoils' and plates' camber is turned over, so that the blades
bulge away from the wind; a profile is given as for a propeller, with its
camber positive. The faces keep their names, `blade<n>_upper` on the normal's
side, so what stands on them stays when the choice changes. A [wind turbine
study](simulation.md#simulation-wind-turbine-performance) calculates it.

### The blade along the radius

| Of the section at the radius `r` | Value |
|---|---|
| its chord | the cubic through the stations' chords that rises and falls only where they do (Fritsch and Butland's slopes), so the longest one is a station's |
| its blade angle with a `pitch` P | `atan(P / (2 π r))` |
| its blade angle without one | the same kind of cubic through the stations' angles |
| its angle in a round shank | constant up to the last circle, then turning steadily more until the first station that is not round, where it follows the line above |
| its `sweep` and its `lean` | the same kind of cubic through the stations' values, 0 at a station without; inside the first and outside the last station straight on |
| its shape | from one station's section to the next one's by `3 t² − 2 t³` over the way `t` between them, on a chord of 1, leading edge to leading edge and trailing edge to trailing edge |

A circle and an ellipse have their upper and lower surfaces meet in the
leading edge, as an airfoil does, and end in a small arc, 1 % of the way
round, where the airfoils' trailing edge is not sharp. So the blade's
surfaces need no matching from the root to the tip, and a shank between two
equal circles stays a round cylinder. The round shank, out to the last of the
circles and ellipses the stations begin with, has faces of its own, which run
smoothly into the airfoils' ones.

**A plate** is as thick all along and between two stations of the same
thickness, whatever their chords are; its nose is round and its trailing edge
cut off square, so it takes no `sharp` trailing edge beside it. It is at most
40 % of its chord thick, and its `camber_ratio` goes up to 0.5.

**A least thickness** adds a plate of that thickness to every airfoil, along
its mean line: half the thickness is `(a⁴ + b⁴)^¼` of the airfoil's `a` and
the plate's `b`, so an airfoil twice as thick gets 1.5 % thicker, and one that
is thinner becomes the plate. It is refused with a sharp trailing edge, with a
tip that ends in a point, with a thinner round station and where the chord is
less than 2.5 times as long.

**The tip** is part of the blade within the diameter, not a station:

| `tip` | Shape |
|---|---|
| `flat` | square to the blade's axis |
| `cylindrical` | on the cylinder of the diameter about the shaft's axis: the gap to a round duct is the same along the whole tip |
| `rounded`, `length` | square with rounded corners, less than half the chord there |
| `elliptical`, `length` | half an ellipse, to a point |
| `raked`, `length`, `rake_angle`, `end_chord_ratio` | turning back towards the trailing edge, by the angle at its end (at most 75°), with 5 to 100 % of the chord left |
| `pointed`, `length` | two arcs that meet in a point |

`chord_reference_ratio` is the point of the chord that keeps its place while
the chord shortens: 0.5 (left out), or 0.25 for the quarter chord. The tip
starts where the diameter less its `length` says, so a longer one starts
farther in and **the swept diameter stays the one asked for**: the farthest
point of the blade, a corner of a flat tip among them, is on that circle.
The last station must lie inside the tip.

### The propeller's bodies and faces

- **Bodies**: the hub, or the one joined solid, is the feature's body 0
  (`F1.b0`), and the blade `n` its body `n` (`F1.b2`), in all three outputs.
  Another blade count keeps the hub and the blades that are still there.
  Until they are renamed they are `Propeller`, `Hub`, `Blade 1`, ….
- **Faces**: `<feature>:hub`, `hub_front` (the side it pulls to), `hub_back`,
  `bore`, and of the blade `n` `blade<n>_upper`, `blade<n>_lower`,
  `blade<n>_trailing_edge` (none when it is sharp), `blade<n>_tip` (none when
  it ends in a point; round when it is `cylindrical`) and, of a separate blade, `blade<n>_root`. Those of its
  round shank are `blade<n>_shank_upper`, `blade<n>_shank_lower` and
  `blade<n>_shank_trailing_edge`; there are none when the stations begin with
  an airfoil.
- **Accuracy**: the surfaces are within 0.000 005 of the longest chord of
  the sections above; the airfoils' curves as in a [wing](#the-wings-faces-and-accuracy).
- **Checked**: each blade is one closed solid of exactly those faces with
  the volume of its sections, and the joined propeller one solid, or the
  feature fails.

Refused in words, and a parameter changed into one of these fails the
feature with the same words while the definition stays: a hub or a bore of
the wrong size, a hub too short for the blade's root, a station at the axis,
outside the diameter or in the tip, stations out of order or closer than
0.001 of the outer radius, a chord or thickness of 0 or less, a profile
outside its ranges, a pitch beside blade angles, blades that run into each
other, a tip or a transition that leaves no blade, and a blend the hub has
no room for. What a propeller gives in thrust, noise and strength is not
checked here: [a propeller study](simulation.md#simulation-propeller-performance)
estimates the first.

### The blade in numbers

The `propeller_blade` query gives a propeller's sizes, directions, stations
and the section at any radius between the hub and the start of the tip:

```json
{"query": "propeller_blade", "uid": "F1", "radii": [60, 100]}
```

With `"preview": true` instead of `uid` it is of the previewed definition,
whose preview report has the same as `propeller`.

| Field | Meaning |
|---|---|
| `blades`, `rotation`, `diameter`, `hub_diameter`, `hub_length`, `bore_diameter`, `spacing_deg` | as defined (mm), the angle between two blades |
| `used_as`, `wind_direction` | only of a wind turbine: that it is one, and where the wind blows to |
| `center`, `axis`, `blade_direction`, `motion` | the middle of the hub, the way it pulls (of a wind turbine: where the wind comes from), along the first blade, and the way that blade moves |
| `root`, `tip`, `tip_start_radius` | where the first blade's axis leaves the hub and ends, and where its tip starts |
| `widest`, `sections` | a section: `radius`, `radius_ratio`, `chord`, `thickness`, `blade_angle_deg`, and `sweep` and `lean` where they are not 0; the longest chord's, and those at `radii` |
| `stations` | the same of each station with its `id`, `name`, `center`, `leading_edge`, `trailing_edge` and `outline`, points in the component's coordinates |
| `uid`, `name`, `status`, `error` | the feature |

### Station commands

Each is one undo step, and the other stations keep their ids, names and
parameters. `edit_feature` with the whole definition does the same, matched
by the stations' ids.

```json
{"cmd": "add_propeller_station", "uid": "F1", "station": {"radius_ratio": "70 %", "name": "Outer"}}
{"cmd": "add_propeller_station", "uid": "F1", "station": {"radius": "90 mm"}, "like": "s4"}
{"cmd": "edit_propeller_station", "uid": "F1", "station": "s4", "changes": {"section": {"chord": "36 mm"}}}
{"cmd": "remove_propeller_stations", "uid": "F1", "stations": ["s7"]}
```

| Command | Fields | Result |
|---|---|---|
| `add_propeller_station` | `station` as in the definition; what it leaves out of `section` (with its `sweep` and `lean`) and `blade_angle` is what the blade has at its radius, or what the station `like` has, as values of its own | `station` (its id), `index`, `parameters` |
| `edit_propeller_station` | `station` (an id), `changes`: `name`, `radius` or `radius_ratio` (one takes the other's place), `section` (its fields that change, or a whole one of another type), `blade_angle`, `sweep`, `lean`; null takes a field away | `parameters` |
| `remove_propeller_stations` | `stations`, ids | `parameters` |

### A propeller in a propeller study

The bodies go into a [propeller
study](simulation.md#simulation-propeller-performance) as any
modeled propeller's do. The study reads the blades off the solids again, by
cuts with cylinders about the axis, and does not take this definition: its
`simulation_blade` agrees with `propeller_blade` in the blade count, the
rotation and the way it pulls, in the diameter within 0.2 mm on 300 mm, and
with the cylinder's own cut of the blade in chord within 3 % and in twist
within 1°. Against the flat sections here a broad blade reads up to 5 % and
2° apart, as a cylinder cuts it aslant. The round root is left out of the
study's blade. The study's `axis`, `reverse` and `blade_start` stay what the
user sets.

### Implementation of the propeller

<!-- mcp: internal -->

`core/model/src/features/propeller.rs` (`PropellerDef`): placed and operated
through the primitives' `Common` (`primitive.rs`).
`propeller/definition.rs`: stations, sections, tip and transition, with the
slots named after the stations' ids. `propeller/laws.rs`: the cubic through
the stations and the twist. `propeller/outline.rs`: the sections as cubic
B-spline curves on the same knots (the airfoils' own, circles and ellipses
fitted to them). `propeller/blade.rs` (`Blade`): the checks, the section at
every place, the end of the blade from the diameter, the clearance of the
blades, and the net of control points. `propeller/bodies.rs`: the blade a
solid of its patches (`Kernel::patch_body`, its flat ends planes), turned
about the axis for the others, joined with the hub (`Kernel::boolean`),
rounded (`Kernel::fillet`) and bored; `holds_blades` fails the feature when
the solid lacks a face of a blade. The seam of the hub's round face lies
midway between two blades (`hub_frame`), so that no root's edge is cut by it.
`propeller/report.rs` with
`core/model/src/document/propellers.rs` and
`core/model-api/src/propellers.rs`: the query and the station commands.

**The net.** Every section is on the same knots, so only each control
point's way along the blade is left to follow: a cubic Hermite interpolation
over nodes with the way's own derivatives. Nodes are halved until the
interpolation is within `NET_TOLERANCE` of the longest chord at three places
in every span; the example takes about 30.

**The shank's own faces** (`Blade::shank`, `split_net`: the same surface in
two pieces at the last round station). Along the shank the blade's faces run
into each other smoothly, at the airfoils they meet at the trailing edge's
corners. The kernel takes an edge for smooth only when it is so all along
(`ChFi3d_Builder::FaceTangency`), and with edges that did both, from the hub
to the tip, it stopped the rounding of the foot at each of them and built
corners where the foot has none, some of which came out crossing themselves.
With the shank's faces the foot is one closed contour. The fillet, which
joins the pieces of one surface before it rounds (`surface_pieces_joined` in
`geometry/src/dressup.cpp`, for threads), leaves these apart: it joins no two
pieces beside which an edge is smooth along one and sharp along the next
(`sharp_beside_one_piece`).

**The diameter** is met by moving the end of the blade's axis until the
blade's farthest point from the shaft's axis lies on the circle
(`Blade::reach_out`): the definition's own equation solved, no size changed.

Tests: `core.model` (`features::propeller`: the sections, the end, the net
and the volume against `tools/propeller-reference.py`, a program that shares
no code with the evaluator), `core.model.features-construction`
(`propeller_7254_tests`, the mock kernel: parameters, stations, bodies,
undo, save, preview, refusals), `geometry.form` (patches with planar and
pointed ends), and with OCCT `cli.propeller_generator`,
`geometry.propeller_blade`, `geometry.propeller_bodies`,
`geometry.propeller_blend`, `geometry.propeller_tips`,
`geometry.propeller_join`, `cli.propeller_recompute`,
`cli.propeller_validation`, `cli.propeller_study_geometry`,
`mcp.propeller_generator` (which runs this section's examples), and the UI
tests `propeller-generator`.

## Components copied into another design

Paste New of components from another design: the query
`copy_components` takes them with their history, the command
`paste_components` makes independent copies of them. The visible bodies
alone: [`copy_bodies`](#copy_bodies) and [`paste_bodies`](#paste_bodies).

### copy_components

| Query | Fields | Result |
| --- | --- | --- |
| `copy_components` | `occurrences` (occurrence paths, uids or names; one inside another chosen one comes with that one only) | `design` (the chosen components as a design file's text), `folder` (the folder of the design copied from; left out for one never saved), `names` (the chosen occurrences' names), `notes` (what the copy does not have, a line each; left out when there is nothing to say) |

```json
{"query": "copy_components", "occurrences": ["O1"]}
```

- **What it takes.** The components as they are at the timeline marker,
  edits that are not saved included: with everything placed in them, their
  features before the marker, the parameters these use, names, properties,
  materials, appearances and what is drawn or written on them. A component
  placed more than once stays one component. The design does not change, and
  nothing in the answer refers back to it.
- **Placements.** Each chosen occurrence is where it is in the design now.
  A joint outside the chosen components does not come along; what it placed
  stays where it is, as after Delete. A joint inside them comes along; one
  between two chosen ones is in the assembly around them and does not, which
  `notes` says.
- **The feature that made a chosen component** (New Component of an Extrude
  in the root) comes along with the sketches and construction geometry it
  uses, into the active component.
- **What needs something outside.** A component with a feature on geometry
  outside the chosen components, or that a feature outside changes, comes as
  its bodies (one [base](#base) feature); so does one whose maker uses
  bodies. Another feature that needs something outside, such as a sketch or
  a joint, is left out. `notes` names both.
- **Refused** in words: nothing chosen, an occurrence the design does not
  have, and a component of the assembly shown around a design that is edited
  in place.

### paste_components

| Command | Fields | Result |
| --- | --- | --- |
| `paste_components` | `copied` (the answer of `copy_components`, unchanged) | `components` (each `component`, `occurrence`, `name`), `component` (the active one), `link_messages` (the copy's `notes`, and what else was left out); undo step `Paste New Slide` or `Paste New 2 Components` |

```json
{"cmd": "paste_components", "copied": {"design": "…", "names": ["Slide:1"]}}
```

- **What it makes.** The components in the active component at the timeline
  marker, placed in its coordinates as they were in the copied design's, and
  neither grounded nor hidden. They are no links. Names, parameters,
  materials and appearances come in as with `insert_component` and
  `link: false`: a name in use gets the next free one. One undo step.
- **Refused** in words, nothing changed: an active component that cannot
  change, a policy that does not allow the components there, and a copy that
  cannot be read. A cancel changes nothing either.

### Implementation of the component copy and paste

<!-- mcp: internal -->

`core/model/src/document/component_paste.rs`
(`Document::copy_components`, `Document::paste_components`),
`core/model-api/src/body_paste.rs`. The copy is a clone of the design's
state with the chosen occurrences placed in the root and the rest removed;
the paste copies it into a component of its own with
`DocState::copy_component_mapped`, as an insert does, takes the components
out of that one (`reparent::follow_moved_down`) and deletes it. Tests:
`core/model-tests/assembly/src/component_paste_8101_tests.rs`, the Linux UI
test ui-body-paste.

## Fan: axial, ducted and blower

A fan from one definition: a rotor and the housing it turns in, as separate
solids. An `axial` fan has a square frame with a motor mount on struts, a
`ducted` one a duct with an inlet lip, a stator round the motor and a nozzle,
a `blower` a radial wheel in a spiral housing with a lid. The blades of the
first two are [a propeller's](#propeller-a-hub-and-equal-blades): the same
stations, sections, laws and faces.

The shortest way to a definition is to ask for one, by [`fan_start`](#a-definition-to-begin-with),
and to add it with a plane.

```json
{"type": "fan", "kind": "axial", "plane": "xy", "diameter": "Rotor = 113 mm", "count": 7,
 "hub": {"type": "cup", "inner_diameter": "41 mm", "depth": "18 mm", "wall": "2 mm", "open": "back"},
 "bore": {"diameter": "4 mm"},
 "stations": [
   {"radius_ratio": "42 %", "blade_angle": "42 deg",
    "section": {"type": "plate", "chord": "19 mm", "thickness": "1.5 mm", "camber_ratio": "7 %"}},
   {"radius_ratio": "100 %", "blade_angle": "22 deg",
    "section": {"type": "plate", "chord": "28 mm", "thickness": "1.5 mm", "camber_ratio": "7 %"}}],
 "twist_axis_ratio": "50 %", "least_thickness": "1.5 mm", "tip_gap": "1 mm",
 "frame": {"size": "120 mm", "depth": "25 mm", "inset": "1 mm", "hole_spacing": "105 mm",
           "hole_diameter": "4.3 mm", "corner_radius": "4.8 mm", "inlet_radius": "1.4 mm"},
 "mount": {"diameter": "45 mm", "thickness": "2.5 mm", "struts": 4, "strut_width": "3.6 mm",
           "strut_angle": "15 deg", "side": "back"},
 "operation": "new_body"}
{"type": "fan", "kind": "ducted", "plane": "xy", "diameter": "70 mm", "count": 6,
 "hub": {"type": "spinner", "diameter": "32 mm", "length": "21 mm", "nose_length": "24 mm"},
 "bore": {"diameter": "4 mm", "across_flat": "3.5 mm"},
 "profile": {"type": "naca_four_digit", "camber_ratio": "4 %",
             "camber_position_ratio": "40 %", "thickness_ratio": "9 %"},
 "stations": [
   {"radius_ratio": "50 %", "blade_angle": "50 deg", "section": {"type": "airfoil", "chord": "17 mm"}},
   {"radius_ratio": "100 %", "blade_angle": "29 deg", "section": {"type": "airfoil", "chord": "15 mm"}}],
 "twist_axis_ratio": "40 %", "least_thickness": "0.7 mm", "tip_gap": "0.4 mm",
 "duct": {"wall": "1.5 mm", "front": "17 mm", "length": "80 mm", "lip_radius": "5 mm"},
 "nozzle": {"length": "17 mm", "area_ratio": "90 %"},
 "stator": {"count": 5, "chord": "20 mm", "thickness": "1.4 mm", "camber_ratio": "8 %",
            "hub_angle": "22 deg", "tip_angle": "14 deg", "gap": "4 mm",
            "housing_diameter": "32 mm", "housing_length": "35 mm", "tail_length": "28 mm",
            "motor_diameter": "28 mm", "motor_length": "29 mm"},
 "operation": "new_body"}
{"type": "fan", "kind": "blower", "plane": "xy", "diameter": "80 mm", "count": 9,
 "hub": {"type": "plain", "diameter": "22 mm", "length": "19 mm"}, "bore": {"diameter": "3 mm"},
 "wheel": {"inlet_diameter": "40 mm", "inlet_width": "20 mm", "outlet_width": "14 mm",
           "inlet_angle": "30 deg", "outlet_angle": "45 deg", "blade_thickness": "1.2 mm",
           "back_plate": "1.6 mm", "shroud": "1.2 mm"},
 "scroll": {"tongue_gap": "5 mm", "growth": "34 mm", "outlet_width": "28 mm",
            "outlet_height": "32 mm", "outlet_length": "48 mm", "wall": "2 mm",
            "floor_gap": "1.6 mm", "inlet_diameter": "40 mm", "motor_hole_diameter": "12 mm"},
 "ears": {"count": 4, "hole_diameter": "4 mm"},
 "operation": "new_body"}
```

| Field | Unit | Meaning |
|---|---|---|
| `kind` | | `axial`, `ducted` or `blower`; a part of another kind is refused |
| `plane`, `center`, `at`, `links` | | where the **middle of the hub** lies, of a blower the wheel's back, as a [cylinder's](#box-cylinder-cone-sphere-torus) base center. The plane's normal is the shaft and points to **where the air comes from**, the front |
| `start_angle` | angle | the first blade from the plane's x axis. The housing keeps to the plane's axes |
| `rotation` | | `clockwise` (left out) or `counterclockwise`, seen from behind as [a propeller's](#the-propellers-axes-and-signs) |
| `diameter` | length | the rotor's outermost circle, a tip ring included; of a blower the wheel's |
| `count` | whole number | the blades, 1 to 60 |
| `hub` | | `plain` with `diameter`, `length`; `cup` round a motor, with `inner_diameter`, `depth`, `wall`, `open` (`front` or `back`); `spinner` with `diameter`, `length`, `nose_length` and `nose` (`elliptical`, left out; `parabolic`; `conical`) |
| `bore` | length | the shaft's hole: `diameter`, and for a D-shaped shaft `across_flat`, from the flat to the round side |
| `screws` | | holes in the hub: `count` (1 to 24), `circle_diameter`, `diameter` |
| `spacing_angle` | angle | unevenly spaced blades: how far the one that is moved most stands from its even place; four blades or more. Left out: evenly spaced |
| `profile`, `stations`, `pitch`, `twist_axis_ratio`, `trailing_edge`, `least_thickness`, `blend_radius` | | the blades of an axial or a ducted fan, as a propeller's. `radius_ratio` is a share of half the `diameter`. `profile` only where an airfoil station has none of its own |
| `tip` | | as a propeller's; left out: `cylindrical`, along the opening |
| `ring` | length | a ring that joins the tips: `width` along the shaft, `thickness` inward from the `diameter` |
| `tip_gap` | length | between the rotor and the opening of its housing. The opening follows `diameter` and this |
| `frame`, `mount` | | [an axial fan's housing](#a-fans-housing) |
| `duct`, `nozzle`, `stator`, `wires` | | a ducted fan's |
| `wheel`, `scroll`, `ears` | | a blower's |
| `leave_out` | | bodies that are not made: `rotor`, `housing`, `lid` |
| `operation` | | `new_body` or `new_component` |

Every number is a value and becomes a dimension of the feature, counts and
ratios too.

### A fan's housing

Without `frame`, `duct` or `scroll` the rotor is alone.

| Part | Field | Meaning |
|---|---|---|
| `frame` | `size`, `depth` | the square's side and its length along the shaft |
| | `inset` | from the frame's front back to the hub's cylinder |
| | `hole_spacing`, `hole_diameter` | the four screw holes, both or neither |
| | `corner_radius`, `inlet_radius` | rounds the corners and the edge the air comes in over; left out: sharp |
| `mount` | `diameter`, `thickness` | the disk the motor sits on, at the front or the back of the frame (`side`) |
| | `struts`, `strut_width`, `strut_angle` | 1 to 24 struts; they lean from the radius the way the rotor turns, by 75° at most |
| | `bore_diameter` | a hole in the disk; left out: none |
| `duct` | `wall`, `front`, `length` | `front` is from the hub's middle to the duct's front, `length` its whole length |
| | `lip_radius` | the round of the inlet's edge; larger than `wall` it turns outward; left out: sharp |
| `nozzle` | `length`, `area_ratio` | the duct's end narrowing or widening to an outlet whose free area is this share of the area the blades sweep |
| `stator` | `count`, `chord`, `thickness`, `camber_ratio` | the blades that stand behind the rotor, plates; left out `camber_ratio`: flat |
| | `hub_angle`, `tip_angle` | theirs to the shaft at the motor housing and at the duct, the front edges turned against the rotation; above -18° and below 90° |
| | `gap` | from the hub's cylinder back to the motor housing |
| | `housing_diameter`, `housing_length`, `tail_length` | the motor housing and the cone behind it; left out `tail_length`: a flat end |
| | `motor_diameter`, `motor_length` | the motor's room, open to the rotor, both or neither |
| `wires` | `width`, `length` | an opening through the duct and the motor housing, midway between the first two stator blades |
| `wheel` | `inlet_diameter` | where the blades begin |
| | `inlet_width`, `outlet_width` | the blades' width along the shaft there and at the `diameter` |
| | `inlet_angle`, `outlet_angle` | between a blade and the circle about the shaft, 5 to 175°: under 90° curved **backward**, 90° straight, over it **forward**; evenly changing with the radius between |
| | `blade_thickness`, `back_plate`, `shroud` | thicknesses; left out `shroud`: open at the front |
| | `splitter_ratio` | a shorter blade between every two, beginning at this share of the way out; left out: none |
| `scroll` | `tongue_gap`, `growth` | from the wheel to where the spiral begins, and how much farther out it is after one turn, more than `wall` |
| | `outlet_width`, `outlet_height`, `outlet_length` | inside: along the shaft (the whole housing's), across it at the outlet's end, and from the tongue to that end |
| | `outlet_angle` | the way the outlet blows, from the plane's x axis; left out: 0 |
| | `wall`, `floor_gap` | of the spiral, the back and the lid; and from the wheel to the back |
| | `inlet_diameter`, `both_inlets` | the hole in the lid, and with `true` one in the back too |
| | `motor_hole_diameter` | a hole in the back, not with `both_inlets` |
| `ears` | `count`, `hole_diameter` | 1 to 12 ears round the spiral and its lid, each with a hole |

The square frames' usual hole spacings, which `fan_start` gives: 32 mm for a
40 mm frame, 50 for 60, 71.5 for 80, 82.5 for 92, 105 for 120 and 124.5 for
140.

### A fan's bodies and faces

- **Bodies**: the rotor is always the feature's body 0 (`F1.b0`), the housing
  (the frame with its struts, the duct with its stator, the spiral with its
  back) its body 1 and a blower's lid its body 2, also where one of them is
  left out. Until they are renamed they are `Rotor`, `Housing` and `Lid`.
- **Faces of a rotor**: `hub`, `hub_front`, `hub_back`, `spinner`,
  `cup_inside`, `cup_floor`, `bore`, `bore_flat`, `screw_hole<n>`, the blades'
  as a propeller's (`blade<n>_upper`, …; under a ring they have no `_tip`), and
  `ring_outside`, `ring_inside`, `ring_front`, `ring_back`.
- **Of a wheel**: `wheel_back`, `wheel_rim`, `back_plate`, `shroud`,
  `shroud_inside`, `shroud_rim`, `shroud_inlet`, and of each blade
  `blade<n>_ahead` (the side it pushes with), `_behind`, `_inner`, `_outer`,
  `_front`, the same of each `splitter<n>`.
- **Of a frame**: `frame_front`, `frame_back`, `frame_side1` to `4`,
  `frame_corner1` to `4`, `frame_hole1` to `4`, `duct`, `inlet`, `mount`,
  `mount_front`, `mount_back`, `mount_bore`, `strut<n>_side1`, `_side2`,
  `_front`, `_back`.
- **Of a duct**: `duct`, `lip`, `lip_outside`, `lip_edge`, `duct_front`,
  `duct_outside`, `nozzle`, `nozzle_outside`, `duct_back`, `vane<n>_upper`,
  `_lower`, `_trailing_edge`, `motor_housing`, `motor_housing_front`,
  `motor_housing_back`, `tail`, `motor_room`, `motor_floor`, `wires_side1`,
  `wires_side2`, `wires_front`, `wires_back`.
- **Of a spiral**: `scroll`, `tongue`, `outlet_top`, `outlet_bottom`,
  `housing_floor`, `housing_front`, `housing_back`, `housing_outside`,
  `housing_outlet_end`, `inlet_back`, `motor_hole`, `ear<n>_round`,
  `ear<n>_hole`; of its lid `lid_inside`, `lid_outside`, `lid_inlet`,
  `lid_ear<n>_hole`.

Refused in words, and a parameter changed into one of these fails the
feature with the same words while the definition stays: a bore or screw holes
the hub has no room for, blades that run into each other, a rotor that does
not fit its frame or touches the mount, the stator or a spiral's lid, a motor
that does not fit its housing, a gap or a wall of 0 or less, a duct that does
not reach over the blades, a nozzle that runs into the motor housing, a
spiral that closes on itself, an outlet that ends inside it, and a fan all of
whose bodies are left out.

### A fan in numbers

```json
{"query": "fan", "uid": "F1"}
```

With `"preview": true` instead of `uid` it is of the previewed definition,
whose preview report has the same as `fan`. The blades' sections come from
[`propeller_blade`](#the-blade-in-numbers), and the [station
commands](#station-commands) work on an axial and a ducted fan too.

| Field | Meaning |
|---|---|
| `kind`, `rotation`, `parts`, `diameter`, `blades`, `hub_diameter`, `hub_length`, `tip_ring`, `stator_blades` | as defined (mm), and the bodies it makes |
| `blade_angles_deg`, `evenly_spaced` | where each blade stands from the first one. Uneven ones are balanced: the blades' center of mass lies on the shaft |
| `opening_diameter`, `tip_gap` | the opening the rotor turns in |
| `swept_area`, `outlet_area` | mm²: between the hub and the diameter, and the free area at the end of a duct or a spiral's outlet |
| `wheel`, `scroll` | a blower's sizes; `scroll.start_radius` and `end_radius` are the spiral's inside at the tongue and after its turn, `outlet` the middle of the outlet's end |
| `center`, `axis`, `blade_direction`, `motion`, `back`, `front` | the middle of the hub, the way to where the air comes from, along the first blade, the way it moves, and the rotor's ends on the shaft, a spinner's as its whole tip even where the bore cuts it off |
| `flow` | the way the air leaves; not there of a wheel without a housing |
| `notes` | what is worth knowing and no error: rotor and stator blade counts with a common factor, which makes the tone louder |
| `uid`, `name`, `status`, `error` | the feature |

### A definition to begin with

```json
{"query": "fan_start", "kind": "axial", "size": "120 mm"}
{"query": "fan_start", "kind": "blower", "size": 60, "blades": "forward",
 "with": ["shroud"], "without": ["ears"], "keep": {"count": 30, "scroll.wall": "2 mm"}}
```

| Field | Meaning |
|---|---|
| `kind` | `axial`, `ducted` or `blower` |
| `size` | the side of an axial fan's frame (without `housing` its rotor's diameter), or the diameter of a ducted fan's rotor or of a wheel, 25 to 2000 mm; left out: 120, 70 and 80 mm |
| `hub` | `plain`, `cup` or `spinner`; left out: a cup, a spinner and a plain hub by the kind |
| `blades` | a wheel's: `backward` (left out), `straight` or `forward` |
| `with`, `without` | parts put in and left out: `bore`, `flat`, `screws`, `uneven_spacing`, `least_thickness`, `blend`, `ring`, `housing`; of an axial fan `holes`, `corners`, `inlet`, `mount`, `mount_bore`; of a ducted one `lip`, `nozzle`, `stator`, `tail`, `motor`, `wires`; of a blower `shroud`, `splitters`, `motor_hole`, `ears` |
| `keep` | values that stay, by their slots (`count`, `frame.depth`, `stations[s1].chord`), numbers in mm, radians and fractions or expressions |

The answer: `definition`, ready for `add_feature` with a `plane`, `full`, the
same with every part the kind may have, `values`, the values of that by their
slots, `options`, the parts in the definition, `size`, `hub`, and `dropped`: the
kept values that no fan of this size has together with the others, by their
slots, each with what is wrong with it. They have the size's values instead.
Nothing in the design changes.

### Implementation of the fan

<!-- mcp: internal -->

`core/model/src/features/fan.rs` (`FanDef`, `Plan`: every value held against
the others before the kernel makes anything). `fan/definition.rs`: the parts.
`fan/rotor.rs`: every hub, and the propeller's blades (`propeller/blade.rs`,
`bodies.rs`) on it. `fan/spacing.rs`: the uneven, balanced blades.
`fan/housing.rs`: the frame and the duct; the stator's blades are a
propeller's too, turned the other way (`Blade::vanes`). `fan/blower.rs`: the
wheel, the spiral and the lid. `fan/solids.rs`: prisms, revolutions and
Booleans with named faces. `fan/start.rs`, `fan/report.rs` with
`core/model/src/document/fans.rs` and `core/model-api/src/fans.rs`: the
queries. `tools/cli/fan-test.py` makes the examples with the real kernel and
holds their bodies against volumes worked out apart.
