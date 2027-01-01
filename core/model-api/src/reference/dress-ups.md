# Fillets and chamfers

The model API reference of fillet, chamfer and the roundings of edges. [README.md](README.md) lists every topic file.

Each feature type has one entry under [Feature definitions](#feature-definitions): [fillet](#fillet), [chamfer](#chamfer) and [sheet_corner_round](#sheet_corner_round). What a rounding and a bevel share (how they end, meet and fail) is under [What roundings and bevels share](#what-roundings-and-bevels-share), which both entries refer to. A fillet or chamfer among a pattern's or mirror's features: [Fillets and chamfers among the features](solid-features.md#fillets-and-chamfers-among-the-features).

## Feature definitions

### fillet

```json
{"type": "fillet", "body": "F2.b0", "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"], "radius": 2}
```

The short form is one set of edges with a constant radius. The general
form lists edge sets:

```json
{"type": "fillet", "body": "F2.b0", "sets": [
  {"edges": ["E{…}"], "size": {"type": "constant", "radius": 5}, "tangent_chain": false},
  {"faces": ["F2:end(r{…})"], "size": {"type": "chord_length", "length": 3}},
  {"edges": ["E{…}"], "size": {"type": "variable", "start": 2, "end": 4, "start_vertex": "V{…}",
   "mid": [{"position": 0.25, "radius": 3}]}, "continuity": "tangent"},
  {"edges": ["E{…}"], "size": {"type": "constant", "radius": 2}, "continuity": "curvature",
   "tangency_weight": 1.5},
  {"edges": ["E{…}"], "size": {"type": "asymmetric", "distance1": 2, "distance2": 4, "flip": false},
   "reference_face": "F2:side(c1[c4,c2])"}],
 "rolling_ball_corners": true}
```

What both dressups share (where a rounding ends, how chains continue, the
ways round a failure and the refusals in words) is under [What roundings
and bevels share](#what-roundings-and-bevels-share); the fillet's own
behaviour is below and in the subsections of this entry.

- A set rounds its `edges` and every edge of its `faces`, or of those
  only the ones its `topology` chooses ([Picked faces: topology and
  taper](#picked-faces-topology-and-taper)); an edge may be
  in one set only. Any number of fillets per body. Edges in
  `optional_edges` are rounded only where the body has them
  ([below](#fillet-edges-only-where-the-body-has-them)).
- `all_edges` (default false): the set rounds every edge of the body as
  it is when the fillet is computed (the FreeCAD import's "use all
  edges"), so that the edges an edit upstream adds are rounded too and
  those it takes away are no error. Such a set lists no `edges` or
  `faces`, has no `start_vertex` and is the fillet's only set:
  `{"type": "fillet", "body": "F2.b0", "sets": [{"all_edges": true,
  "size": {"type": "constant", "radius": 1}}]}`. Patterns that copy
  fillets onto their copies leave such a set out.
- `size`: `constant` (`radius`), `chord_length` (`length`, the width
  across the rounding; the faces must meet at a constant angle along the
  chain), `variable`, `asymmetric`, `spline` or `full_round`.
- `full_round`: `{"edges": ["E{…}", "E{…}"], "size": {"type":
  "full_round"}}`, no values and no slots. The set's edges are the two
  edges (or tangent chains) of one face, the middle face: the face every
  picked edge borders; each chain's other face is a side face. On every
  rebuild the geometry kernel works out the radius of the circle that
  touches both side faces and the middle face in the section across the
  edges (inside the material at convex edges, outside it at concave ones;
  with a side face at an angle it is not half the face's width) and
  rounds both chains with it as a constant set: the two roundings meet on
  the middle face, which is gone; its names go onto the rounding's faces,
  so that what referred to it finds the rounding. An edit upstream (a
  chamfer's size, a cut's angle) changes the radius with it. The radius
  is found at stations along every edge of both chains that borders the
  middle face (each face's tangent plane taken again where the circle
  touches it, at once for planes), and must be the same at all of them
  within 0.000001 mm; the circle must touch the middle face inside it at
  the middle of each edge. Refused in words, the edges and faces its
  places: a face in `faces` or `all_edges` (`a full round takes the two
  edges of the face it rounds away, not the face: pick the face's two
  edges`), one edge alone, curvature continuity, edges that share no face
  (`the edges of a full round share no face: …`) or lie between the same
  two faces, edges that meet at a corner of the face or lie on more than
  two sides of it, edges not both convex or both concave, no such circle
  touching the middle face between its edges (`no circle that touches
  both side faces touches the face between its edges: the face cannot be
  rounded away`), and a radius that would change along the edges (`the
  radius of a full round would change along the edges (from … mm to …
  mm): the face between them narrows, or the faces beside it taper or
  twist`). A full round whose radius varies is not built. Tests:
  `geometry.fillet_full_round` (a block's top between a vertical side and
  a bevel, the bevel's size changed, the refusals),
  `features::f2_tests::fillet_full_round_reads_writes_and_rebuilds` (the
  mock kernel), `cli.fillet_exact_reported` (a reported design's rounding
  as a Full Round) and the UI tests `ui-fillet-full-round`.
- `variable`: `start` at `start_vertex` (an end of the chain, or the
  kernel's start when left out; with `faces`, a corner of the face:
  [Picked faces: topology and taper](#picked-faces-topology-and-taper))
  to `end` at the chain's other end,
  through the `mid` radii at their positions along the chain (0 to 1 from
  the start, increasing). `law` chooses how the radius runs between them
  ([The natural law of a variable radius](#the-natural-law-of-a-variable-radius)):
  `level` (the default) is the geometry kernel's smooth interpolation of
  all the radii, level at both ends, along the whole tangent chain;
  `natural` the natural cubic spline of the radii by arc length. Around a
  closed chain `start` and `end` meet at the start (the `start_vertex`,
  any vertex of the chain, or the kernel's start) and must be equal with
  `mid` radii or a `start_vertex` (`around a closed chain the start and
  end radii meet at the same point and must be equal`); the positions run
  from the start in the kernel's direction round the chain, and the
  radius is a periodic smooth interpolation through the start radius and
  the mid radii, C1 all round
  (`geometry/tests/test_fillet_closed_variable.cpp`). Without either,
  unequal radii keep the kernel's law from its start round to it. `start`
  or `end` may be 0: [A variable radius that tapers to zero at its
  ends](#a-variable-radius-that-tapers-to-zero-at-its-ends).
- `spline`: `{"type": "spline", "knots": [0, 0, 0, 0, 1, 1, 1, 1],
  "radii": [2, 6, 3, 4], "start_vertex": "V{…}"}`, the radius a clamped
  B-spline of the position along the chain (0 at `start_vertex`, an end
  of the chain or the kernel's start when left out, 1 at the other end;
  by arc length): `radii` its control radii (2 to 100, each greater than
  zero) and `knots` its full knot vector, as many as the radii and the
  degree and one more (degree 1 to 3), from 0 to 1, each end repeated
  degree + 1 times and an inner knot at most degree times. The radius
  keeps within its control radii, passes through the first and the last,
  and runs exactly as the spline does (the law goes to OCCT's fillet as
  it is, port patch 0920; `geometry/tests/test_dressup.cpp`,
  `test_fillet_spline_radius`). Slots `radii[k]`. Not around a closed
  chain and not with curvature continuity (unsupported); the kernel's
  chain, as for `variable`.
- `asymmetric`: `distance1` from the edge along the set's
  `reference_face` (or along the first face of each edge's name), and
  `distance2` along the other face; `flip` swaps the faces. The
  cross-section is a conic, the affine image of the circular arc, tangent
  to both faces (MitCad's own convention).
- `tangent_chain` (default true): the edges that continue an edge
  smoothly are rounded too ([Tangent chains of the
  dressups](#tangent-chains-of-the-dressups)); without it only the
  selected edges are rounded ([The selected edges alone](#the-selected-edges-alone)).
- `continuity`: `tangent` (G1, default) or `curvature` (G2). A G2 set
  touches the faces where the G1 rounding of its radius would (the
  asymmetric one at its distances) and its quintic cross-section follows
  the faces' curvature there; `tangency_weight` (0.1 to 2, default 1)
  pulls it closer to the edge's corner (larger) or to the chord (smaller).
  MitCad's own shape; variable radius G2 sets are unsupported. A tangent
  set of constant radius or chord length takes a `tangency_weight` too
  ([Tangency weight of a tangent set](#tangency-weight-of-a-tangent-set)).
- `section` (G2 only): `quintic` (default, the shape above, left out when
  written) or `two_span`, the cross-section of the G2 roundings stored in
  `.f3d` designs ([The two-span G2 cross-section](#the-two-span-g2-cross-section)).
  Without curvature continuity a `section` is refused (`a fillet's
  cross-section shape is taken only with curvature continuity`).
- Asymmetric and G2 sets are built from a chamfer at their contact
  distances whose bevels are replaced by blend surfaces (along circles
  between faces of revolution about their axis the cross-section turned
  about it, elsewhere Gordon surfaces through cross-sections and the
  chamfer's contact lines; the faces a chain ends on take the end
  cross-sections). Their chains must end on planar faces, close on
  themselves or meet other rounded edges at a G2 corner (below); a
  non-planar end face is unsupported. Rolling ball sets of the same
  fillet are built first.
- G2 corners (MitCad's own shape): where a G2 chain meets other rounded
  edges at a vertex, every edge there rounded (by G2 sets or by constant
  radius or chord length G1 sets), the roundings stop at planes across
  their edges a setback from the vertex: the corner is cut back to those
  planes first (filled at an inside corner), each rounding ends in its
  plane, and the notch left is closed by a patch of one B-spline face per
  face at the vertex, all named `corner(<vertex>)`, between seams from
  the middles of the roundings' end sections (each end section two edges)
  to a middle point. Each patch face takes on the position, the tangent
  plane and the curvature across its boundary of the faces and roundings
  around it and of the patch's other faces (exactly, up to the fit of the
  surfaces, 1e-6 mm): curvature continuous all round; where a G1 rounding
  meets the corner, tangent continuous to its arc, and the feature's
  details say so (`where a tangent continuous rounding meets a curvature
  continuous corner, the corner is tangent continuous (G1) to it,
  curvature continuous (G2) elsewhere`). A G2 corner is never a ball:
  Rolling Ball corners set the roundings back 1.5 times the farthest
  their contact lines meet on a face (the radius where the faces meet
  square), shortened to 0.9 of the shortest edge there, and shared
  between the corners at both ends of an edge; Setback corners by 1.5
  times the largest radius, as for G1. Unsupported in words
  (`unsupported: curvature continuous fillets that meet … at a corner
  where …`, the vertex painted): a face there not planar, an edge not
  straight, convex and concave edges together, a face whose corner is a
  half turn or wider, a setback the roundings reach past (Setback) or an
  edge shorter than it, other faces of the body within the corner's
  setback, fewer than three edges, a variable radius G1 set at the
  corner. Asymmetric chains that meet other rounded edges at a vertex
  where every edge is rounded are unsupported (`unsupported: asymmetric
  fillets that meet other rounded edges at a corner`). A corner's own
  distance can be set per corner ([Setback distances per
  corner](#setback-distances-per-corner)).
- G2 mitres: where a G2 chain meets other rounded edges at a vertex where
  an edge is not rounded (a box's two top edges at a corner whose upright
  edge stays sharp), no patch can close the corner: it would have to be
  tangent to both faces of the sharp edge where that edge ends, and they
  meet at an angle. The chains that meet there are rounded apart (groups
  no two of whose chains meet so), each running on to the face beyond and
  ending in its plane, and the results intersected (inside edges: their
  added material joined), so that the roundings meet in a crease that
  carries on the sharp edge, as the kernel's own G1 roundings meet there;
  each stays curvature continuous to its faces. Convex and concave edges
  in one mitre, and chains that meet both at a G2 corner and in a mitre,
  are unsupported in words. Tests: `geometry.fillet_g2_corners` (a box's
  corner of three 4 mm G2 edges and all twelve edges within 0.01 degree
  and 1 % of curvature along the patch's boundary, G2 meeting G1, a thin
  box, the two-edge mitre, the refusals).
- `rolling_ball_corners` (default true): false asks for setback corners
  where three or more rounded edges meet: the roundings stop 1.5 times
  the largest radius there from the vertex and an N-sided patch tangent
  to them and to the faces (OCCT's plate surface) closes the corner,
  named `corner(<vertex>)` (MitCad's own convention). An edge shorter
  than the setback is unsupported. G2 corners are the patch above with
  either value. `setbacks` sets the distance per corner ([Setback
  distances per corner](#setback-distances-per-corner)). With rolling ball
  corners, where an edge between two flat faces goes on over a concave
  crease as an edge between two others (turning by at most 30 degrees) and
  both are rounded with one constant radius, the two cylinders run on to
  each other and meet where they cross, with no corner face between them
  (`geometry.fillet_crease_mitre`).
- Slots: `radius`, `chord_length`, `start_radius`, `end_radius`,
  `mid[k].radius`, `distance1`, `distance2`, `tangency_weight` (unitless),
  `radii[k]` for the first set, `sets[i].radius`, … for the others;
  `setbacks[i].distance`.
- New faces: `<fillet>:fillet(<edge>)` along every rounded edge (also the
  ones a tangent chain adds) and `<fillet>:corner(<vertex>)` where rounded
  edges meet.
- An edge whose faces come tangent inside it, the edge turning from
  convex to concave there (the rim between a loft's side and a cylinder
  pulled from its end, where the side flares out beyond the cylinder in
  one direction and draws in within it in another): a rolling ball cannot
  run across such a point, and the kernel takes a contour as convex or
  concave all along, so its walk stops there ("stops part of the way
  where it rolls on an edge of a neighboring face"). Constant roundings
  (not G2) split such edges where the faces' normals pass through
  parallel (`geometry/src/vanishing_split.cpp`; more than 1e-3 mm from
  the edge's ends, between stretches where the faces meet at more than
  1e-3 rad), round that body, and the rounding of each piece vanishes in
  a point at its ends, as at a vertex where a convex edge runs on into a
  concave one. With `tangent_chain`, the chain runs on over edges that
  meet end to end and are both convex or both concave at the vertex they
  share, and every piece of those edges is rounded. The pieces' faces are
  `<fillet>:fillet(<edge>)#k`, k the piece's place along the edge (from
  0, along its curve), so the edge's name finds all of them; errors name
  the input's edges. The split is made on the body whose faces that are
  pieces of one surface are joined (a loft's side with Tangent Edges
  Keep), as the fillet rounds it: that join also joins edges between the
  same two faces that meet at vertices of no other edge, so it comes
  before the split, which it would otherwise undo. The joined faces are
  split again after the rounding, as any fillet along them does. Such
  pieces that go round a whole period of a periodic surface (Keep: the
  loft side's faces, each on a copy of one periodic surface, and the
  cylinder's) are joined into one face whose seam is the edge where they
  come round: the kernel's roundings across the lines between the pieces
  fail there, while Merge's one side face rounds.
  `geometry.fillet_loft_rim`.
- Edges in groups that round apart: the kernel's contours (the edges'
  tangent chains) joined where they share a vertex, or a face on which
  they come within twice the rounding's reach of each other (its size or
  the farthest its contact lies from its edge); the copies of a pattern's
  rounding standing far apart on one floor face are groups of their own.
  Exactly twice the reach apart, to a millionth of it, the roundings touch
  and the edges are one group (a web's 3 mm top strip rounded with 1.5
  along both edges, `geometry.fillet_web_pocket_cusps`). On a face that
  bends or leans away from the edges the roundings reach farther than that
  rule for flat faces says: two contours up to a quarter farther apart are
  one group where their balls, followed along the edges, touch the face at
  one line (a helical thread's crest, `geometry.fillet_full_round_helix`).
  Where there are several such groups and they do not build at their
  exact size together, each group is built on its own, one after another,
  with all the ways round a failure (the narrow faces continued, the
  0.1 % smaller retry, the cut-outs cleared); only where a group fails
  are all the edges built together with those ways. (Those ways on all
  the groups at once took 90 s on a pattern's seven copies where the
  copies one by one took 5 s.) The 0.1 % smaller retry does not take
  groups that build at their exact size with the one that does not.
- Groups of edges whose roundings cannot meet: where neither the build of
  all the edges at once nor the path past narrow faces builds the fillet
  at its exact size, the selected edges are parted into groups: edges
  that share a vertex, or that run side by side (a point inside one with
  its foot inside the other) within twice the rounding's contact of each
  other, so that their roundings meet on the face between them or take it
  away together, are one group. These groups are finer than those of the
  item above, which join edges on a shared face within that reach
  anywhere: edges that come that near only end to end (the vertical edges
  of a step's upper and lower face on the end face they share) are apart.
  Two to six groups are built one after the other at the exact size (each
  as the fillet builds its edges alone, the path past narrow faces
  included), each on the result of the ones before, in the order the sets
  list their edges: as a feature for each group builds them. The result
  stands only where it is the body the build of all at once would be: the
  volume the body loses in all equals the sum of what each group alone
  takes from the body (within 1e-6 of the body's volume); else the same
  is tried once more with edges exactly twice the contact apart in groups
  of their own: their roundings only touch, along one line of the face
  between them (the end of a slot 4 wide rounded with 2 from both its
  corners becomes one round face, `geometry.fillet_slot_end_full_width`),
  this time without the path past narrow faces for a group that had one
  beside it before the fillet, as all the edges at once ran it past that
  face; else the 0.1 % smaller retry follows. The vertical edges of a step's
  upper and lower face rounded with 5 as one feature, each pair taking its 10 wide face
  away and the upper pair the end faces' upper parts too, the ledge
  between narrowing to a point at each end of the upper rounding: the
  pairs one after the other, no warning, as the same edges in two
  features (`geometry.fillet_stacked_step`). A reported stepped block (10
  wide, each half 5 deep, its four upright edges rounded with 5 as one
  feature, made from the reporter's design and kept beside its archives)
  and the reporter's two-feature design are both checked by
  `cli.fillet_exact_reported` against the same exact body (volume
  250 + 125 pi, area 250 + 75 pi, its centre of mass, each planar face's
  area, plane and box within 0.000001, the two cylinders of radius 5, no
  warning or information).
- Overlapping roundings of opposite kinds: where the roundings of a
  convex and a concave edge overlap on the face between them (a step
  narrower than the two are wide) and OCCT's fillet fails on that, the
  convex roundings are built first and the concave ones on that result
  (found by their edges' names): the concave ball rolls on the convex
  rounding, an S-shaped section without the step's face, as the `.ipt`
  files keep such steps rounded.
- A convex edge short beside its constant radius, between faces that slant
  to it at its ends, is rounded also where the ball touches one of its faces
  only before the edge's start and the other only past it (the sides of a
  slot 1 wide meeting a bore's bevel close under a flat top in edges of
  0.65, rounded with 3): the rounding is a strip askew between the two
  contacts, ending on the faces at the edge's ends (OCCT port patch 6218,
  `geometry.port.6218`). So too where both faces are planes, or a plane and a
  cylinder (a square bar's edge between two parallel ends that slant).
- A rolling ball rounding of constant radius whose chain ends at a small
  notch in the rim it rounds (edges not rounded, each within the
  rounding's contact on the face the notch breaks and within the ball's
  diameter of the chain's end) carries on across the notch onto the next
  edge of the rim, when that edge lies on the same line or circle between
  faces of the same two surfaces, whether or not the set selects it or
  follows tangent chains (OCCT port patch 0260): the rounding is one
  surface over both edges, cut by the notch's faces, as in the `.f3d`
  files' roundings. A wider notch ends the rounding, and so does a rib
  that stands out past the rim, its end flush with the face beside it
  (OCCT port patch 6282): the edge beyond the rib stays sharp unless it is
  selected.
- A rounding whose contact passes over a hole in its face (a hole or a
  counterbore whose rim comes closer to the edge than the rounding is
  wide) runs on over the hole at its section, and the hole's wall cuts
  it: the edge's rounding is the same on both sides of the hole and the
  hole's rim beside the edge is cut back (OCCT's fillet as patched in the
  port, 0055). So too where the hole's wall has its seam under the
  rounding (port patch 2365): the rounding is not walked from the other
  face over to the wall there, so mirror-image edges past such holes give
  mirror-image roundings (`cli.fillet_counterbore_seam_reported`).
- Edges that bend more tightly than the rounding is wide: a ball of
  radius r touches each face r tan(a / 2) from the edge (a the angle
  between the faces' normals); where the edge bends towards a face with a
  smaller radius than that (the crests of a wave-shaped wall, seen from
  the top face), the contact line on the face folds over itself in a
  swallowtail and the walk across it runs that contact backwards (a
  twisted piece). The kernel (OCCT port patch 2228) steps across such
  cusps, and for a constant radius along an open chain walks each such
  stretch as a piece of its own between untwisted pieces, split a tenth
  of the stretch's length before and after it, and fills the twisted
  piece between its neighbours, cut where their contact lines cross (the
  swallowtail cut away at its crossing): the rounding's faces are the
  walked pieces and a filling across each crest, all named
  `<feature>:fillet(<edge>)`, with seams where they meet. A stretch within
  its margin of the chain's ends has no neighbour there and is not split
  off (the fillet fails). A reported wave-shaped band 24 wide and 10
  high, its walls bending with 2.77 mm at the crests, builds at 2.5, 3, 5
  and 8.5 mm (`geometry.port.2228`, `geometry.fillet_wave_crests`,
  `cli.wavy_fillet_reported`). Where such a fillet fails anyway, it is
  refused as too tight ([Across a jog where a chain
  breaks](#across-a-jog-where-a-chain-breaks), "Too tight").
- Whole circular rims rounded with a radius that closes a cap to a point
  or takes every face away: a cylinder's end rim rounded with the
  cylinder's own radius is a hemisphere tangent to the rest of the
  cylinder, the end face gone; the other end's rim (or its face) rounded
  with it too, a ball; an annulus whose four rims are rounded with half
  its wall in one set, where the wall is as high as it is thick, a torus
  with no planar or cylindrical face left. OCCT port patch 2582 builds
  them at their size, one valid solid without a note: the cap's rounding
  is the sphere of the rim's whole circle, a face between such a sphere
  and an earlier rounding goes, a rounding whose two contacts are both
  lines of other roundings keeps its orientation, and the roundings alone
  bound the solid where no face of it is left (`geometry.port.2582`,
  `cli.fillet_whole_rims`). A whole rim
  between a cylinder and a sphere about its axis (a boss under a
  spherical cap, a dish cut into a boss's top, a bore's spherical bottom)
  rounded with the cylinder's radius, so that the ball's centre is on the
  axis and it touches the sphere at its point on the axis only, is the
  ball's sphere tangent to the cylinder, the sphere's face gone (the same
  patch). The same with a cone in place of the cylinder is not covered:
  it is built 0.1 % smaller with the sliver warning (`cli.p9_warnings`).
- The end of a groove: an edge that is an arc of a tube's circle between
  a flat end cap across the tube and its floor (a cylinder whose axis runs
  through the circle's centre, or a torus with the circle's centre on its
  spine: a circle swept along a line or an arc), the body's material
  outside the tube, the end cap all inside the circle and cut across by
  planar faces beyond it, the circle's centre outside the body (a shallow
  groove; not a pocket floor's concave corner arc, whose floor reaches
  outside the circle, nor a blind hole's bottom, a whole disc: those stay
  the kernel's). A rounding of radius r wider than the end cap is high (a
  shallow groove) takes the end cap away by the rule of [Narrow faces
  taken away](#narrow-faces-taken-away), built on the body with the end
  cap continued to the whole disc and the floor to the whole tube, so
  that the rounding closes round the circle (OCCT's fillet there, below
  the circle's radius Rc: a torus piece for a straight groove); what it
  adds is cut by the planar faces beyond the end cap and joined to the
  body (where OCCT's rounding of the edge itself fails: its corners at
  the edge's ends meet the same edge twice). At r = Rc (within 1e-6 mm)
  the ball does not move along the edge, which no rolling ball builds:
  the end is the sphere of radius Rc centred on the tube's axis (spine)
  Rc from the end cap's plane, the tube's piece up to its centre less the
  sphere, cut by the faces beyond; the sets' other edges are rounded on
  that body. Its faces are named `<feature>:fillet(<edge>)`. Above Rc it
  is refused before the kernel is asked, no 0.1 % smaller retry: `fillet
  failed; the fillet is wider than the groove it ends: no ball of that
  radius fits in the groove`, the edge as its place, the radii and the
  floor's name in the `detail`. `geometry.dressup_groove_end`.
- Where the rounded corners at both ends of a selected straight edge meet
  in its middle (three selected edges of one constant radius square to
  each other at each end, the edge 2r long within 2e-4 r: a cube of 10
  rounded by 5 on all its edges, every face taken away), OCCT's fillet
  does not return and a cancel does not reach it; such a fillet is never
  given to the kernel. It is built exactly as the body's core swept by
  the ball where the body is a prism of planar faces (two parallel ends
  at least 2r apart, every other face a plane along the prism from end to
  end), every selected edge has one constant radius r, every outer edge
  between two faces that have a selected edge is selected, and the faces
  with no selected edge are sides on the body's outside: the core is the
  section with every rounded side moved inward by r (its corners mitred,
  as the kernel's roundings meet at an inner corner of a face), between
  the ends moved inward by r, and the result every point within r of it,
  cut by the sides left alone. A cube of 10 rounded by 5 is the ball of 5
  (one face holding the names of all its roundings and corners), a block
  of 10 x 10 x 20 the capsule, a reported stepped block rounded by 5 on
  its sides' and steps' edges a quarter ball at each end of a bent half
  cylinder, (625 pi - 500) / 3. Where an inner edge between two rounded
  sides is selected too, the ball rolls between those sides' roundings:
  the core's inner corner is closed by a disc of 2r touching both core
  edges beside it or their far ends, and the inner edge's rounding is the
  ball swept along that arc (the stepped block so: (625 pi - 500) / 3 +
  21.2368). Two more cases build so (a plate of 4 with a wall along one
  side, rounded by 2 on its bottom rim, its top rim away from the wall
  and its free side's corner edges, as a reported `.f3d` cover's first
  rounding): a rounded side whose edges on the ends are not rounded (the
  wall's outer face, rounded at its foot) has the roundings of its
  corners run straight to the end faces, cut by them, meeting the
  roundings along the ends in a mitre, as two roundings of one radius
  meet at a vertex whose third edge is sharp; a side left alone that the
  section reaches past (the wall's inner face, concave in the section) is
  not cut by its plane: the result ends on it as the body does, the
  roundings along the ends running into it
  (`geometry.fillet_cored_l_prism`). Elsewhere (no such disc, curved
  faces, several radii) it is refused in words, with no 0.1 % smaller
  retry: `the roundings of the corners at both ends of an edge meet,
  leaving none of the edge to round between them, and an inner corner's
  edge is rounded with them, which cannot be built there: a radius of
  4.999 mm or less leaves some of the edge to round` (or `..., which is
  built exactly only on a block of flat faces whose outer edges between
  the faces it rounds are all rounded by one radius: ...`), the edge and
  the inner edges as its places; the radius said is the edge's length
  less corners_meet's margin, halved, in thousandths of a mm. This comes
  before the 0.1 % smaller retry.
- Rings and second tries: the kernel's own rounding is tried again on the
  body with merged edge pieces and with tighter tolerances, and whole
  circles that run over a neighbouring face are built as rings ([The
  kernel's second tries](#the-kernels-second-tries), [Rings](#rings)).
- A suspect result is a warning, never a refusal ([Checks of the
  result](#checks-of-the-result)).

#### Tangency weight of a tangent set

A fillet set without curvature continuity (`continuity` left out or
`tangent`) whose size is `constant` or `chord_length` takes a
`tangency_weight` (0.1 to 2, unitless, a parameter slot as for G2 sets)
too:

```json
{"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0", "sets": [
  {"edges": ["E{…}"], "size": {"type": "constant", "radius": 2},
   "tangency_weight": 2}]}}
```

At 1 (or left out) the set is the rolling ball's circular rounding.
Otherwise its cross-section, in every plane across the edge, is the conic
from the rolling ball's contact point on one face to that on the other,
tangent to both faces: the rational quadratic whose poles are the two
contact points and the corner where the faces' tangents meet, its middle
weight the weight times sin(phi / 2), phi the angle at that corner
(sin(phi / 2) alone is the circular arc). Above 1 it bulges towards the
corner (on a right angle edge of radius r, weight 2 crosses the bisector
0.293 r from the edge's corner, the circle 0.414 r), below 1 towards the
chord. The contact lines are the circular rounding's. It is the
cross-section of the weighted tangent roundings stored in `.f3d` designs,
which the import gives this way (a design's three blends of weight 2:
each section the degree-raised conic to 1e-5).

Such a set is built as asymmetric and G2 sets are: a chamfer at the
contact distance whose bevels are replaced by surfaces through the
cross-sections (`geometry/src/blend.cpp`, `section_curve`); where that
fails, from the rolling ball ([The passes of a weighted
fillet](#the-passes-of-a-weighted-fillet)). Refused in words: with a
variable or spline radius (`unsupported: a tangency weight other than 1
on a fillet of variable radius`), where its chain meets other rounded
edges at a corner where every edge is rounded (`unsupported: fillets with
a tangency weight other than 1 that meet other rounded edges at a
corner`), a weight outside 0.1 to 2, and without Tangent Chain where a
selected edge runs smoothly into one not selected. An asymmetric set and
a full round take no weight (an asymmetric set's conic is that of weight
1 whatever it says).

Code: `geometry/src/dressup.cpp` (`weighted`, `shaped`,
`round_and_blend`), `geometry/src/blend.cpp` (`section_curve`),
`core/model/src/features/fillet.rs` (`FilletSetDef::tangency_weight`),
`core/import-replay/src/features.rs` (`weighted_tangent`, the fillet's
sets), `app/commands/FilletCommands.cpp` (`weightedTangentSize`). Tests:
`geometry.fillet_weighted_tangent` (a block's edge rounded 3 at weights
1, 2 and 0.5: the volume the conic leaves and where it crosses the
bisector), `core.model` `fillet_sets_and_unsupported_options` (the
weight reaches the kernel), `core.import`
`fillet_and_chamfer_options_come_in_as_their_definitions` (weight 2
comes in as `tangency_weight`, weight 1 as the plain rounding).

#### The passes of a weighted fillet

A fillet whose sets are all weighted tangent ones (`tangency_weight`
other than 1, constant radius or chord length) runs in three passes
(`weighted_fillet`, `geometry/src/dressup.cpp`):

1. The edges at their exact size alone (`t_exact_size_pass`): the conics
   on the bevels of a chamfer at the contact distance, else the kernel's
   rolling ball re-cut with them ([Weighted tangent roundings that meet
   one another](#weighted-tangent-roundings-that-meet-one-another)), or
   the valleys of tube nodes re-cut ([Weighted tangent roundings of the
   valleys where tubes meet](#weighted-tangent-roundings-of-the-valleys-where-tubes-meet)).
   None of the ways round a failure (rings, the 0.1 % smaller retry, the
   ways past narrow faces, over the cut-outs, the rounding carried past
   end faces) runs here.
2. The rolling ball fillet of the same edges (weight 1) with every way
   the circular rounding has, among them the ball rolled off a narrow face
   onto a face further on ([The ball rolling past a narrow
   strip](#the-ball-rolling-past-a-narrow-strip)),
   then re-cut with the conics (`reweight_blends`,
   `geometry/src/blend.cpp`). The conic's contact lines are the rolling
   ball's, so where the rolling ball builds, the weighted rounding is the
   same rounding with the file's cross-section. Edges a tangent chain
   brings in take the conic all sets share. The rolling ball built for
   the re-cut keeps its walked faces (`t_walked_kept`,
   `geometry/src/dressup.cpp`), so that the re-cut can read each blend's
   walk from the B-spline surface the kernel walked; every other fillet's
   result has its walked faces put on their analytic surfaces (a ball
   rolled off a narrow strip round a ring onto the hole's wall comes back
   as a torus, which the re-cut refuses as no walked blend).
3. The weighted fillet with every way of its own; its error stands where
   nothing builds. A refusal in words of the first pass stands at once
   after the second.

The second pass lets the rolling ball's ways that take circular roundings
alone (`rolled_over`, `rolled_on_far_edges`) serve weighted roundings: an
imported design's suppressed weighted rounding, wider than the narrow
face beside its edge, builds through its rolling ball in about 2 s
instead of failing after about 12 s of the weighted fillet's own tries.

The re-cut (`reweight_blends`) also takes:

- a contact line on a face other than the rounded edge's own two: where
  no face of the edge's own runs along one side of the walked blend, the
  face that does (an edge of the blend within 0.001 mm of that side
  along its whole length) is the contact face there;
- a closed blend round a closed edge: its seam takes the conic, and the
  new surface runs from the seam round to it (a period of the walked
  surface, or its whole walk where the seam is at its end);
- the check that the ball touches each contact face tangentially (the
  normals within 0.6 degrees at the middle of the contact line): where
  the kernel's ball rests on a narrow face's far edge instead, no conic
  is tangent to both faces, and the re-cut fails, so that the other
  passes run.

A blend one of whose sides is cut by a face along its length (the narrow
face continued and the face beyond grown to meet it) is not re-cut.
Tests: `geometry.fillet_weighted_rolled_past` (the ring of
`geometry.fillet_rolled_past_strip` rounded 2 at weights 1.5 and 0.5: the
volume of the conic resting on the hole's wall to 1e-5),
`geometry.fillet_weighted_meeting`, `geometry.fillet_weighted_tangent`,
and the `.f3d` design row whose suppressed weighted rounding this is
(`tools/cli/f3d-designs/`).

#### Weighted tangent roundings that meet one another

A weighted tangent set is built on the bevel path: a chamfer at the
contact distance whose bevels are replaced by surfaces through the
conics. Bevels that run into one another cannot be built so: three
roundings of a frame's corner that meet past a tip they consume (port
patch 4821) end in two cut edges meeting at one point, which neither the
chamfer nor `blend_bevels` takes.

Where every blended set of the fillet is weighted and tangent and no
corner is patched, and the bevel path fails, the rolling ball fillet of
the same edges is built (port patch 4821 cuts its blends by one another)
and re-cut with the conics (`reweight_blends`), as the conic's contact
lines are the rolling ball's:

- each blend face is a walked blend (a B-spline whose u runs across from
  one contact line to the other, v along the walk). Its new surface is
  the Gordon surface through conics across the whole walk, each from the
  walk's contact point on one face to that on the other in the plane of
  the walk's section, and the walk's contact lines. An edge of the blend
  whose ends lie one on each contact line (found by projecting its
  vertices onto them) ends the blend: on a planar face it becomes the
  conic in that face's plane, which the face takes as its edge; where two
  blends of one chain join, the conic across the walk there;
- every other edge of a blend cuts it: an edge with another blend, or
  with a face that runs across the walk (a planar end the contact lines
  never reach, such as the tip of a rod the roundings consume, or a face
  that is not planar);
- a cut's end off the contact lines (where three blends meet, or two
  blends and a face, or a blend and two faces) moves to the point common
  to the three faces' surfaces, the blends' new ones (Newton's steps over
  their tangent planes from the old point). Edges of the other faces
  through it keep their curves and run to it. A cut's end on a contact
  line (where the contact lines cross, or reach a face) stays: the new
  surfaces pass through it;
- a cut becomes the intersection of the two faces' surfaces from its
  (moved) ends: points in planes across its chord, found from the old
  edge, through which a curve is laid (32 points, 96 where the curve
  strays more than 0.01 µm from the surfaces, its tolerance what it
  strays);
- every edge the re-cut makes has its tolerance set from its curves on
  all its faces, and each rebuilt edge's curve on the planes it bounds is
  stored before that is measured (the kernel stores no curve of an edge
  on a plane and projects the edge's curve whenever asked, so an end's
  conic, laid through the walk's points within a micrometre of the end's
  plane, could otherwise stray past its tolerance there).

Refused in words: a blend that is not a walked blend, a rounding split
into several faces that meet other than across the walk, a blend with
more than two ends, a cut ending at a corner of other than three faces.

A rolling ball blend the kernel built as several faces along its walk is
re-cut piece by piece. This happens where three blends meet past a tip
they consume: the piece towards the corner lies on a walked surface of
its own that goes on from the blend's. The pieces are:

- faces named `<feature>:fillet(<edge>)#k`, as the naming numbers the
  pieces of a split face;
- a face without a name on a walked surface whose shared edge with a
  blend's face runs from one side of both walks to the other.

The edge between two pieces is a joint, like that of two blends of one
chain: it takes the conic across the walk.

Which error the fillet gives when the re-cut fails too: the re-cut's,
when the rolling ball fillet was built (the bevel path's error said only
that the distances may be too large); the bevel path's when the rolling
ball fillet could not be built either, or when the bevel path's error is
itself a refusal in words. Where the surfaces do not meet (`fillet blends
do not meet where they are cut by one another`), the error's detail names
the corner or cut (its faces: a blend by the edge it rounds) and how far
the steps moved from the rolling ball's point. For each surface it gives
how far the point the steps ended at (the error's place) is from it, and
whether its nearest point lies at the end of the surface's parameters (a
surface that ends short of where they meet).

Past an open end of the walk (where the blend is cut, not ended by a
conic) the conic surface goes on as the rolling ball rolls on. The conic
lies nearer the edge than the ball's arc, so a face that crosses the
blend at a shallow angle cuts it further along than it cut the rolling
ball's blend, past the walk's end. The ball rolls on by four times its
radius. Each place is exact: the centre at the ball's distance from both
faces, in the plane across the centre's path. It stops early where a
face's surface ends, the contacts close up or the path turns back. The
conic sections there join the walk's, and the rails go on through the
rolled-on contacts, tangent to the walk's rails where they join, alike
before the walk's start and after its end
(`geometry.fillet_weighted_past_walk`). The walk's own sections and rails
stay as they were. Where the longer surface cannot be made, the walk's
alone is.

Where both contacts leave their faces at an open end, the kernel ends the
walk with a straight piece, 0.03 of its guide's length, which on a curved
edge leaves the ball's contacts (by some hundredths of a millimetre on a
rim of radius 20). There the conic surface leaves the walk where the
contacts end, at the knot the piece begins at, and the ball rolls on from
there: past the piece's length and then by four times its radius. The
walk is used to the piece's tip, as at other open ends, where

- the edge is straight there, so that the tip is a contact too;
- the blend's outline runs along the piece, so that the faces beside it
  end on it;
- the ball does not roll as far as the tip, as where a face's surface
  ends.

The re-cut body is checked as the rolling ball fillet's own result is. A
fault that lies only in faces the re-cut left as they were in the rolled
body is that body's own (a stored body's face whose outline crosses
itself or whose wires are not oriented), and the re-cut takes the body
with it. A fault in a face the re-cut made or rebuilt, in an edge beside
one, or in the shell or solid as a whole still refuses the re-cut. A
re-cut body the checker finds valid is marked as checked, as a
rounding's result found valid is: a boolean on it then checks only the
faces it changes, not the whole body. A body taken with inherited faults
is not marked. A vertex of the re-cut whose tolerance is wider than its
faces is cut down to what its edges need, as on a rounding's valid
result, also on a body taken with inherited faults: on a copy, taken
where no face at a tightened vertex gains a fault.

The surface goes through the conics as they are wherever it can. With
rational sections the construction's surface has three times the
curves' degrees, within its limit of 25 only for rails of degree 8 or
less. The kernel's walked blends come at degree 12 along the walk. Such
rails are given as polynomial curves within 1e-7 mm, at the degree from
3 to 8 whose surface has the fewest poles along the walk, and the conics
go in exactly: degree 6 and 7 poles across. Only where that fails do all
the curves go in as polynomial curves of degree 5. That way the conics
too take many knots, and a frame corner's blends came out at degree
15 x 15 with 237 x 800 poles.

With `MITCAD_DRESSUP_TRACE` the re-cut prints, after the
`dressup-trace: conic re-cut:` prefix:

- for each blend: the faces it runs along, its walk, where its conic
  surface ends, how many sections it goes on past each end, and its
  surface's poles and degrees; where its walk ends in a straight piece off
  the ball's contacts, how long that is and whether it was left out;
- for each blend surface: its sections and rails (how many, their
  degrees, how many are rational, their most knots and poles, the first
  one's knots), why the curves as they are were refused, the degree its
  rails were lowered to with the surface's size, and the polynomial forms
  where those were taken;
- for each cut: its faces (index, surface kind, name, neighbours),
  whether its ends were moved, and how far its ends and the rolling
  ball's middle lie from both surfaces;
- where the re-cut body comes out invalid, for a face the checker refuses:
  each wire it refuses there, with the check that failed, the rolled
  body's face on the same surface, and the two edges where the wire
  crosses itself. For each edge of that wire, the trace prints its part
  and what the re-cut changed on it compared with the rolled body: its
  curve or range, its curve on the face, its tolerance and its vertices'
  tolerances. It also prints the gap on the face to the next edge,
  against their vertex's tolerance. A face the checker calls
  unorientable was refused for one of its wires. Each refused face is
  also looked up by its names in the rounding's input: whether the
  checker refuses it there too (the stored body's fault) or not (the
  rolling ball's), and the widest tolerance of its vertices and its
  number of edges there and in the result. A last line says
  whether the faults were all the rolled body's own (taken) or not
  (refused);
- the vertices wider than their faces: each one's tolerance before and
  after, and whether they were tightened or kept (with the fault a face
  would gain).

Code: `geometry/src/blend.cpp` (`reweight_blends`, `roll_on`, `meet_curve`,
`common_point`), `geometry/src/dressup.cpp` (`round_and_blend`,
`bevelled_and_blended`). Test: `geometry.fillet_weighted_meeting` (port
patch 4821's frame corner, its three edges between two tubes rounded 2 at
weight 2: valid, one solid, three blend faces for the tip's face, the
volume added, each blend surface through the conics as they are: degree
6 or less and at most 7 poles across, at most degree 24 along, at most
20000 poles).

#### Weighted tangent roundings of the valleys where tubes meet

Where tubes of one radius meet at a node whose facet is narrower than the
rounding, the kernel's rolling ball fails at the facet's vertices; the
circular rounding of such valleys is built as the valleys' roundings run
on through the nodes and joined to the body (`node_fillet`,
`node_dressup.hpp`), tried at the exact size after the kernel
(`or_mitred`). A weighted tangent set of the same edges (constant radius)
cannot take the facets with its chamfer at the contact distance ("the
distances may be too large for the edges"), and the kernel's rolling ball
of the weighted edges fails there too.

There the re-cut builds the valleys' roundings through the nodes as the
circular rounding does (at the exact size, rolling ball corners), each
valley's rounding re-cut with its conic before it is joined: OCCT's
rolling ball of the valley edge of the two tubes alone (solid rods cut
where the rounding ends) goes through `reweight_blends` (the rods'
cylinders named after their tubes, the rounding after the rods' edge, the
planes that cut the rods as its ends), so each cross-section is the conic
through the ball's contact points with the set's weight, ending in those
planes; the rods are then taken away and the fills joined. The contact
lines are the rolling ball's, so the valleys' roundings meet at the nodes
as the circular ones do. The edges of one valley (a valley the booleans
split) must share one weight. Where a valley's conic cannot be built the
node roundings are not made and the earlier error stands. This runs in
the weighted fillet's first pass (the exact size alone; [The passes of a
weighted fillet](#the-passes-of-a-weighted-fillet)): the re-cut is the
chamfer's way there, so that an imported design's suppressed weighted
rounding of three tube valleys meeting at a node narrower than its radius
comes in at once with its weight. The construction takes the whole of
each weighted chain as the kernel's chamfer runs it
(`round_and_blend`'s `chain_owner`), not the selected edges alone: a
valley's chain the booleans split between its two tubes would otherwise
stop there ("a valley ends where 0 other faces meet"), as weighted sets
do not take MitCad's own tangent chains (`follows_own_chain`).

The weighted case of `geometry.fillet_tube_node` builds. Its surfaces
show that the frame's rounding is the rolling ball's re-cut on the whole
body (the weighted fillet's second pass), not this construction; the test
runs with the trace, which names the step that refuses it. On the
reported design the construction first refused the rounding ("a valley's
fill is 4 solids, not one", after minutes of tries); it now builds
there, in under 5 s.

A third tube narrower than the rounding's run past the node (three radii
past its facet) cuts through a valley's fill, and the piece beyond it lies
past where the valley's edge ends, between the two rods' continuations.
The fill is the one piece along the valley's edge (through its middle);
the pieces the third tubes cut off are not part of it. A fill already in
pieces before the third tubes cut it is still refused. The
construction's steps through the nodes are in the trace (among them "a
valley's fill cut by the third tubes into N solids"); the design's
rounding is checked by its row of `f3d.corpus_designs`.

Its first run (bundle-dev-1136) showed a different split: on the body
with the suppressed items, the cut of a weighted valley's rounding by its
two rods (the material the rounding adds) came out with no solid at all.
The rounding's faces touch the rods tangentially along its contact lines;
on the body without those items the same valley's cut went on, so the
kernel's cut of the tangent faces is what the bodies' micrometre
differences tip. A weighted valley's rounding is therefore always cut by
its rods with the kernel's fuzzy value of 1e-5 mm, and the fills join the
body with that value too: what the exact cut makes depends on the
last digits of its operands, 85.51 mm3 at one valley of
`geometry.fillet_tube_node` and 87.26 mm3 at its mirror image, each with a
wrong second solid, where the fuzzy one makes 83.33 mm3 at both. Where
that cut, or the rolling ball's exact one, does not make one solid, it is
made with the next of the kernel's fuzzy values of 1e-5, 1e-4 and 1e-3 mm, all far
within the import's geometric tolerance. The trace writes each of
these cuts, the rounding's validity, the cut's warnings and the rolling
ball's own cut before the conic, and the construction's time at each step
and the step an exception (the item's time) left it at: in that run the
retry built its three fills and then ran out of the item's time.

In the next run (bundle-dev-1139) the plain cut's warnings were the
kernel's self-intersections it acquired and faces and edges it left
unused; the rolling ball's own cut made one solid of 59.55 mm3, and the
cut with the fuzzy value of 1e-5 mm one of 36.36 mm3. The rounding then
came in parametric, suppressed in the file with its weight, in its first
try: 39.6 s in the debug build, of which the three fills took 14.6 s,
joining them 13.4 s and joining them to the body 10.9 s. The design
is checked in `f3d.corpus_designs`.

Tracing: with `MITCAD_DRESSUP_TRACE`, the construction through the nodes
writes a `dressup-trace: tube node:` line for weighted roundings tried
there and for the step that refuses them (a valley's conic re-cut and its
error, the fills, their join, faces of the fills left over, the result's
validity); it also writes each valley's radius, weight and ends, and the
solids (volume and box) of the rods' rounding, of its conic re-cut and of
a fill that comes out in pieces. A re-cut that comes out invalid writes a `dressup-trace:
conic re-cut:` line for each face and edge the checker refuses: the
face's kind, the edge's part (an end's conic, a cut, one kept as the
rolling ball's) and how far its curve on the face strays against its
tolerance. With `MITCAD_DRESSUP_DUMP`, a weighted fillet's rolling ball
result is also written before its re-cut (`fillet-rolled-*.brep`).

Code: `geometry/src/node_dressup.cpp` (`conic_rounding`,
`rounding_less_rods`, `fill_of`, `node_fillet`),
`geometry/src/dressup.cpp` (`round_and_blend`, `node_roundings`). Test: `geometry.fillet_tube_node`
(`test_weighted_valleys_rounded_through_the_nodes`: a frame of tubes at
weight 2: valid, one solid, one face for each valley off the ball's pipe,
less volume added than the rolling ball's;
`test_a_valleys_conic_over_its_walks_knots`: the re-cut of one valley's two
rods, its surface 3 poles across and tangent to both tubes, and the
material it adds to them, one solid of one volume however the valley is
turned).

#### The two-span G2 cross-section

- A fillet set with `"continuity": "curvature"` takes `"section"`:
  `quintic` (default, MitCad's own shape, left out when written) or
  `two_span`, the cross-section of the G2 roundings stored in `.f3d`
  designs: a B-spline of degree 4 with the knots 0, 0.5 and 1 (two quartic
  spans, C3 where they meet) whose inner poles at each end lie on the
  face's tangent at `f` = weight × turn / 8 and at 1/4 + 5/3 `f` (at most
  0.95) of the way from the contact point to the corner the tangents meet
  in, turn the angle the faces' tangents turn through (a quarter turn at
  a right angle edge), the second moved off the tangent so that the curve
  takes on the face's curvature. At weight 1 on a right angle edge
  between planes it removes 0.1682 r² of the cross-section where the
  quintic removes 0.1365 r² and a circle 0.2146 r² (the stored roundings'
  poles to 1e-15 at weights 1 and 2; other angles and curved faces follow
  the same rule, not measured against stored roundings). A `section`
  without curvature continuity is refused in words. The Fillet panel has
  no input for it and keeps the one a set was loaded with.
- Kernel: `FilletSet::two_span` (`core/model-base/src/kernel.rs`), through
  the bridge to `geometry::FilletSet::two_span` and the bevel's
  `BlendSection` (`two_span_section` in `geometry/src/blend.cpp`). A G2
  corner patch where such a rounding meets others takes its end section by
  its two spans, each half of the patch's boundary there exactly one of
  them (`two_spans` and `SectionCurve` in `geometry/src/g2_corner.cpp`); one
  polynomial of degree 13 would miss the section by up to 3e-4 mm, over
  the patch's 1e-7 mm check.
- The `.f3d` import gives every G2 set but an asymmetric one `two_span`
  (an asymmetric set's stored surface is another blend), holds such sets to
  the plain tolerance (not the looser conventions one), and counts a
  constant G2 set's inputs as read when its tangency weight is decoded.
- Tests: `geometry.fillet_g2_two_span` (a 60 x 40 x 20 block's top front
  edge 3 mm at weights 1 and 2: the stored bodies' volumes within 1e-7 and
  the rule's area; the quintic differs), `geometry.fillet_g2_corners`
  (`test_two_span_corner`: a box's corner of three two-span roundings with
  both corner types, as smooth as the quintic's), `core.model`
  `fillet_sets_and_unsupported_options`, `core.import`
  `fillet_and_chamfer_options_come_in_as_their_definitions`, and the
  reference models `fil_g2` and `fil_g2_weight2` in `f3d.models_loft`.

#### The natural law of a variable radius

A `variable` fillet size takes a `law`: `level` (the default, left out
when written) or `natural`.

```json
{"type": "variable", "start": 5, "end": 10, "start_vertex": "V{…}",
 "mid": [{"position": 0.25, "radius": 6}], "law": "natural"}
```

- `level`: the smooth law through the start, mid and end radii that the
  geometry kernel interpolates, level at both ends of the chain.
- `natural`: the natural cubic spline of the radii by arc length along
  the chain: C2, with no bend at the first and the last radius, straight
  from the start to the end radius where there are no mid radii. The
  geometry kernel gets it as one law of the whole chain.
- Around a closed chain the law is the periodic one whichever is chosen.

The `.f3d` import gives every variable set `"law": "natural"`: the
variable roundings stored in the files run through their radii that way
(a test design, a block's edge rounded 5 mm, 6 mm a quarter along and
10 mm: the stored rounding's edges lie within 2 µm of the natural spline,
where the level law's rounding is up to 0.195 mm off, its volume
47239.9 mm³ against the stored 47287.7; its sibling without the mid
radius, 5 mm to 10 mm, is straight in the file, where the level law of
two radii along one edge removes 757.7 mm³ against the stored 749.4).
Sets with mid radii are matched against the history within the plain
0.1 %, not as MitCad's own convention. Where a set is one edge without a
tangent chain, the import also gives its `start_vertex`: the vertex at
the start point of the file's edge, where the file's start radius is;
the set's inputs then count as read. The Fillet panel has no input for
the law; editing a fillet keeps the law it was loaded with.

Code: `VariableLaw` (`core/model/src/features/fillet.rs`),
`FilletSize::Variable::natural` (`core/model-base/src/kernel.rs`),
`natural_radius_law` and `add_variable` (`geometry/src/dressup.cpp`),
`Importer::fillet`, `Importer::variable_start_vertex` and
`read_variable_fillet_inputs` (`core/import-replay/src/features.rs`). Tests:
`core.import` (`fillet_and_chamfer_options_come_in_as_their_definitions`),
`geometry.fillet_natural_variable`, `f3d.models_loft` (the test design).

### Picked faces: topology and taper

```json
{"type": "fillet", "body": "F2.b0", "sets": [
  {"faces": ["F2:end(r{…})"], "topology": "rounded",
   "size": {"type": "variable", "start": 4, "end": 1, "start_vertex": "V{…}"}}]}
```

`topology` chooses among the edges of a set's `faces`:
`both` (default, left out when written), `rounded` the outside (convex)
edges, `fillet` the inside (concave) ones, by the angle at each edge's
middle. The faces are kept and their edges found again on every build. The
set's own `edges` are rounded whichever is chosen, and an edge between
tangent faces is neither kind. Refused: a `topology` other than `both`
without `faces` (`a topology chooses among the edges of picked faces, and
the set has no face`), no edge of the kind (`the picked faces have no
inside edges to round: choose another Topology`), and an edge whose kind
cannot be told, its place painted.

A `variable` size of `faces` with a `start_vertex` whose edges make several
chains tapers along the faces (one chain alone keeps the rules of a
variable chain):

- The longest chain from the start vertex gives the direction, from the
  start vertex to its other end.
- A chain at 45 degrees or more to that direction (between its ends) keeps
  one radius: its corners share a position, the mean of theirs along the
  direction. The start vertex's position is 0, the farthest one 1.
- Every corner has the radius of the set's law (`start`, `mid`, `end`,
  `law`) at its position, and every chain runs between the radii of its two
  ends, level at them unless the law is `natural`. Where two roundings meet
  they have the same radius.
- A chain that turns back along the direction (the two long sides of a wing's
  end, which run into each other round its blunt trailing edge) has the radius
  of its turn there and follows the law on each leg, out and back; the turn of
  the longest chain is the far end. A radius of 0 there is refused.

Refused in words, the vertex or the edge painted: a start vertex that is no
corner of the edges or not at an end of the face, two sides at it equally
long within 0.1 %, a chain closed in itself (a round hole's rim), and a side
that would have a radius of 0 all along. Without a `start_vertex` each chain
starts where the kernel starts it.

A face that narrows to a point, all its edges rounded wider than it is (the
end of a thin wing with a sharp trailing edge, 2.2 mm high at the front, with
0.95 or with a taper), has no corner the kernel can make where the roundings of its sides
run together. Where the kernel's fillet of the whole boundary of one face
fails, each smooth chain of it is rounded by itself against the original
faces, at the radii asked for and never 0.1 % smaller, and the results are
intersected, as at the corners of a parallel strip ([Roundings wider than a
narrow face](#roundings-wider-than-a-narrow-face)): two roundings end where
they cut each other, and the face vanishes where they meet over it. Alone, a
side's ball that finds no room on the face rolls on its far edge, so the
ridge between two sides lies a little below the face there; a strip between
parallel faces keeps its own rule, the middle line. Only for constant and
variable rolling ball radii along convex edges that bound one face, with an
edge left sharp at each corner; taken where the result is as many valid
closed solids as the body was and has a rounding of every edge. Else the
kernel's error stands. `MITCAD_DRESSUP_TRACE` says which side stopped it (`a
face's sides rounded apart: …`). Not for the fillets of the `.f3d` import.

A side of a taper that turns back along the face (the two long sides round a
blunt trailing edge) is built only where the kernel builds it in one. On a
thin wedge with a bend of 0.02 mm at the trailing edge, one long side alone is
built from 0.95 and from 1.3 to 0.01 mm, and the whole face from 0.95 to
0.01 mm (port patches 8519 and 8548). Where the kernel fails, its error stands
and the body stays as it was.

A face whose two long sides run into each other round a bend tighter than the
ball, as at a blunt trailing edge (0.95 mm round a bend of 0.02 mm), has no
rolling ball along the bend. Its long sides' roundings meet in a ridge, from
where the face is narrower than both reach over it, and run out at the bend.
Tried where the kernel and the sides apart both fail, at the radius asked for
(`rounded_into_ridge` in `geometry/src/ridge_rounding.cpp`):

- With convex edges only, what the ball leaves of the body lies inside of every
  side's own rounded block. A block is the material between a side's wall and
  the picked face, both run on tangentially past their ends; its one edge is
  rounded by the kernel. Beside the bend the wall counts up to where it bends
  tighter than twice the radius.
- The blocks' common part takes the body's place down to a plane 2.5 radii under
  the face's lowest point. In the bend the body's own material is kept, inside of
  both long sides' rounded blocks: there, and only there, a rounding
  meets its side at an angle.
- Every step is checked (one valid solid, its volume, no sliver, no face that is
  neither a rounding nor on a face of the body). Where one fails the error
  below stands; `MITCAD_DRESSUP_TRACE` names the step (`a face's sides meeting
  in a ridge: …`).

It takes one constant rolling ball radius for the whole outline of one face,
exactly one such bend between two edges of the outline, only convex corners, and
no other face of the body within 2.5 radii under the face. Not for the fillets
of the `.f3d` import. It takes several seconds.

Names: each face of a chain's rounding is named after the edges it runs along,
also along the chain's last edge, which the kernel's history of a walked
rounding leaves out (`named_along_chain`). So it is for the sides rounded apart
and for every side of a taper along picked faces, whether the kernel built them
in one or not. Only a taper whose sides all start at the start vertex keeps the
kernel's names: it was built before tapers were shared out along a face, and
saved designs hold them.

Not built: a radius larger than the tightest bend of the face's outline
anywhere else, such as round a notch, on a bend that is an edge of its own, with
bends at both ends, or with a Variable radius that is not small enough at the
bend. The rounding would cross itself there; the error
names the largest radius that fits (`the rounding is larger than the edge's
tightest bend: at most … mm fits`), on a flat face and on one extruded along a
line. A taper that is small enough there has room, also at a blunt trailing
edge.

Code: `geometry/src/face_sets.cpp`, before anything is built, and
`face_rounded_apart` and `sides_meeting_in_ridge` in `geometry/src/dressup.cpp`.
Tests: `geometry.fillet_face_sets`, `geometry.fillet_wing_end`,
`geometry.fillet_wing_ridge`,
`features::f2_tests::fillet_topology_reaches_the_kernel_and_is_kept`,
`cli.fillet_tapered_face_reported`, `cli.fillet_face_constant_reported`.

#### A variable radius that tapers to zero at its ends

A `variable` fillet set may have `start` or `end` 0 (for example 0 at the
start, 1 mm half way, 0 at the end of an oval's curved edge). The
rounding then narrows to a point on the original edge there and vanishes.

- Checks (`check_values` and the evaluation in
  `core/model/src/features/fillet.rs`, `check_fillet_set` in
  `geometry/src/dressup.cpp`): `start` and `end` must not be negative
  (`a variable fillet's start radius must not be negative, got -1`); with
  both 0 the set needs a `mid` radius (`a variable fillet with a start and
  end radius of zero needs a mid radius above zero`); `mid` radii stay
  greater than zero. Other sizes keep their limits.
- Around a closed chain `start` and `end` meet at one point and must be
  equal, so a zero there is one shared zero (`around a closed chain the
  start and end radii meet at the same point and must be equal`, also
  without `mid` radii or a `start_vertex` when one of them is 0).
- The law with a zero end is the smooth law level at both ends, given to
  the kernel at sixteenths of each edge besides the radii, so that its
  own interpolation keeps to it; round a closed chain the law runs from
  the start round to it level on both sides of the zero (a periodic law
  through a zero would drop below it on one side). A law that would still
  drop below zero between the radii given is refused (`the variable
  radius would drop below zero between the radii given: move the mid
  radii away from the zero end or make them more alike`).
- Where the zero is at a vertex at which the chain runs on smoothly, the
  kernel's contour stops there (port patch 3798,
  `StopChainsAtVanishingEnds`): with Tangent Chain off at the selected
  edges' ends where the radius is zero (both ends of a set zero at both;
  with one zero, the `start_vertex` names which), and round a closed chain
  of several edges at its start, the contour then open from that vertex
  round to it instead of closed (its walk cannot pass the point of zero
  radius to come round to its start).
- A set with `"tangent_chain": false`, only `start` or only `end` 0 and
  no `start_vertex`: the 0 is at the geometry kernel's start (a zero
  `start`) or end (a zero `end`) of the selected edges' chain. Where the
  kernel's contour of those edges runs on past their ends (the next edge
  continues them smoothly), `add_variable` in `geometry/src/dressup.cpp`
  makes the contour of the selected edges alone (stopped at both their
  ends, `StopChainsAtVanishingEnds`, port patch 3798) to see which end
  that is (`zero_end_of_chain`), removes it, and adds the set again
  stopped at that end, as a `start_vertex` there would. A chain whose
  contour ends at its own ends anyway (corners at both ends) is added as
  it is.
- Where the selected edges run on smoothly into an edge no set selects
  and the variable rounding cannot end there (its radius there is not
  0), the refusal says what to do: `unsupported: where a selected edge
  continues smoothly into an edge not selected, a variable fillet can end
  only with a radius of 0: give that end a radius of 0 (Radius at the
  Start Vertex, End Radius at the other end) or turn Tangent Chain on`;
  with both ends 0 that the kernel cannot end there: `unsupported: the
  variable fillet could not narrow to a point where a selected edge
  continues smoothly into an edge not selected: turn Tangent Chain on`.
  Other sizes keep their refusal.
- Should the contour run the other way once stopped (not seen), the set
  is refused: `the variable rounding's edges run the other way once it
  stops where its radius is 0: pick a Start Vertex to say which end the
  Radius is at`.
- Where the kernel cannot build such a rounding, the error says so in
  words at the contour's edges: `the variable rounding along an edge
  could not narrow to a point where its radius is zero: give that end a
  radius above zero`.
- Tests: `core/model/src/features/f2_tests.rs`
  (`variable_fillet_tapers_to_zero_at_its_ends`: 0 → 1 → 0 reaches the
  kernel, is saved and read back, an edit of the end radius recomputes,
  and the refusals), `geometry/tests/test_fillet_variable_zero_end.cpp`
  (`geometry.fillet_variable_zero_end`: a block's edge, a cylinder's rim,
  an oval boss's half circle alone and its whole rim, the refusals;
  `test_one_zero_end_without_start_vertex`: a boss with a half circle at
  one end and a square end, its straight top edge 0 → 1 and 1 → 0 with
  Tangent Chain off: the one whose 0 lies where the edge runs on smoothly
  builds, vanishing there; the other ends against the half circle or is
  refused in words; an oval's half circle alone 0 → 1 is refused in
  words) and the port test `geometry/tests/port/p3798-…`
  (`geometry.port.3798`).
- A reported case rebuilt from its screenshot:
  `tools/cli/tests/fillet_variable_zero_lens.json` (ctest
  `cli.fillet_variable_zero_lens`): a 24 x 24 x 5 plate with a pointed
  oval on its top (two arcs from (-10, -10) to (10, 10), each 33.9296 mm,
  made with Sketch2, SplitFace1 and Extrude2, 2 high), Fillet1 0 → 1
  (Position 0.5) → 0 mm on one arc's top edge, previewed with Tangent
  Chain on and off and added, an End Radius edit and back. The saved
  design is kept in
  the test files under `mitcad-reported/cloud-1383/`.
- The reporter's own design, in the same folder (never committed): a
  plate 10 thick on a four-sided outline with a pointed oval pocket 3.8
  deep (two cubic splines meeting at 60-degree tips; SplitFace1 splits
  the face along them and Extrude2 cuts the split face) and a surface body
  over it. On each of the pocket's two rim edges the same fillet, with Tangent Chain off and on,
  is
  one valid solid that narrows to the tips (the other rim edge keeps its
  length) and takes between half and twice (1 - π/4) L / 3 of volume, the
  same with the chain on (the tips are sharp). Each spline of the design's Sketch2
  starts at a corner of a closed outline in the same sketch, tangent to
  its line; the sketch's profile regions keep the spline whole there (a
  curve touching another tangentially at a shared end, in the sketch
  projections' reference), so each rim edge is the spline whole (a piece of
  0.0177 mm at each end, which the chain would take in, fails the
  rounding).

### Two roundings reaching across a face

Where the fillet fails and a planar face lies between two selected
straight edges parallel to each other whose roundings' contacts on it
(r tan(a / 2) from each edge, a the angle between the edge's faces'
normals, r the set's largest radius; asymmetric sets left out) add up to
more than the face's width there, the error names the face where they
overlap most for its width, ahead of the geometry kernel's words, which
follow in brackets after the error's first clause: `fillet failed; the
roundings of the edges E{…} and E{…} reach 1.73 and 0.577 mm into face F…
between them, which is only 1.51 mm wide there: the face would vanish
under them (and 3 more faces like it) (the geometry kernel …)`, likewise
after `the fillet would leave the body open: `. Its notice shows the
edges and the face as places. A roof slab's eave 1.506 wide between an
acute edge at its tip and the underside's obtuse one, all edges rounded
with 1 (`geometry.fillet_roof_slab`). Likewise a planar, conical or
cylindrical face between two selected straight edges that close in on
each other without meeting, its width the straight distance across at the
narrowest of nine points along them: the side of a rib 4 degrees wide
about a bend's axis, rounded with 0.5 on both edges, is 0.91 mm wide at
its foot on a bend of 15 mm (`cli.fcstd_bend_reported`).

### Two roundings across a parallel strip

Two convex roundings of such a strip meet on its middle line at every
radius above half its width, also where 0016's ride has width; the older
section below is the fillet's `narrow_face_ride` `contact_line` (the
`.f3d` import's, and fillets saved without the field): see
[Roundings wider than a narrow
face](#roundings-wider-than-a-narrow-face).
With `contact_line`: two edges of a fillet whose roundings together reach
across the face between them, no ball touching the faces beyond both
(they are parallel), ride as port patch 0016 builds them where that ride
has width: the earlier rounding (the edge listed first) whole, the later
one rolling on its contact line on the face (the bodies the `.f3d` import
reads are built so). Where it has none (the earlier one's contact
reaching the other edge or within a fiftieth of the later one's radius of
it: a radius as large as the face is wide or larger) and the face is a
strip of four edges between the two parallel faces whose two edges make
one angle with it (both rims of a plate's side face, of a slot's floor;
both convex or both concave, one edge each; neither edge joining them at
the face's ends rounded in the same fillet), the two meet on the face's
middle line: each ball touches its own face beyond its edge and passes
through the line halfway between the two edges, and the face vanishes
(port patch 5276). That section is symmetric and the same in either
order. A plate 20 x 20 x 2, both rims of a side face: 791.416 mm3 with 1
(a full round), 788.918 with 1.2, 786.906 with 1.5 and 784.105 with 1.9
(0016's ride), 779.853 with 2, 775.912 with 2.5, 772.507 with 3 (the
middle line; each rounding 2.236 from the side at 3). One rim alone with
3 runs over the side face ([Edge overflow](#edge-overflow), 769.365).
Where the ride on the middle line fails, the fillet fails: no edge is
dropped for it. Other narrow faces (an eave whose edges meet it at 60 and
120 degrees), and a strip whose joining edges are rounded too (a plate's
end face with its upright edges, all edges of a plate: the corners of
port patches 1640 to 1642), keep the rides of 0016 and 1650.

The result is checked last: a selected edge that is a rim of a strip
between parallel faces (a plane face between it and another selected
straight edge along it, the faces beyond the two planes facing opposite
ways, at any angles to the strip: a plate's side, an eave between a roof
slab's top and underside), where the two roundings reach across a face
too narrow for both ([Two roundings reaching across a
face](#two-roundings-reaching-across-a-face)), and
that is still an edge of the result, whole, between the two faces it lay
between (edges of the result of its name through five points along all
of it), makes the fillet fail, never a body with the edge left sharp:
`fillet failed; the roundings of two edges reach 1.5 and 1.5 mm into the
face between them, which is only 2 mm wide there: the face would vanish
under them; the largest radius that fits both is 1 mm; a selected edge
would be left sharp`, its detail naming the edges, the face and `edge
E{…} would be left sharp`, those as its places. So is an edge another
rounding rolls on ([An edge another rounding rolls on](#an-edge-another-rounding-rolls-on)).
Nothing else is refused: a rounding that runs out on its own (a thread's
crest cut by its run-out) leaves the rest of its edge as the geometry
gives it. Not checked either: an edge whose two sides are one face (a
seam, or two pieces of one face, `E{X|X}`), an edge whose faces meet
smoothly at its middle (within 0.01 rad), and an edge the rounding
leaves in part. The narrow face's message ends with the largest radius
that fits both edges wherever it is given (both radii scaled alike until
the contacts meet; `they fit with radii up to … and … mm` where the two
radii differ).

Code: `ChFi3d_Builder::RideOnOverlap` (its `OnMiddle`) and the two drops
in `ChFi3d_Builder::Compute`, of a ride of no width and of a rounding
another rolls on all along
(`third_party/vcpkg-ports/opencascade/5276-chfi3d-roundings-of-a-narrow-face-meet-on-its-middle-line.patch`);
`narrow_face_words`, `selected_edges_left_sharp`, `rim_of_parallel_strip`
and `refuse_edges_left_sharp` (`geometry/src/dressup.cpp`, called by the
outermost `fillet`). Tests: `geometry.port.5276`, `geometry.port.0016`
(its rides unchanged), `geometry.fillet_plate_rims` (the reported
design's four plates, the eight rims, a result with a rim left sharp, a
seam never refused).

### An edge another rounding rolls on

Where the roundings of two selected edges reach across a face too narrow
for both ([Two roundings reaching across a
face](#two-roundings-reaching-across-a-face)) and one
rounding rolls on the other edge, the geometry kernel drops that edge's
own rounding (port patch 1650; 1658 where it rides within a fiftieth of
its radius of the edge): the face between the two is gone and the edge
is left where it was, a crease between faces of other names (where the
rounding rides within a fiftieth of the radius of the edge, a sliver of
the face stays and the edge is found whole by its name, as above). The
fillet's check of its result counts such an edge as left sharp, wherever
it lies: of the edges the check looks at (two faces of two names, not
meeting smoothly at its middle), one where at the points a quarter, a
half and three quarters along it an edge of the result of another name
passes within 1e-4 mm (plus the edges' tolerances) in its direction
(within 0.05 rad, either way), its two faces at more than 0.01 rad
there. An edge of the result between faces of the selected edge's own
names is not such a crease: a piece of the edge that a rounding ending
part way along it leaves (a thread's crest rounded down to its run-out)
is not refused. The fillet fails with the words above: `fillet failed;
the roundings of two edges reach 1.73 and 0.576 mm into the face between
them, which is only 1.51 mm wide there: the face would vanish under
them; the largest radius that fits both is 0.652 mm; a selected edge
would be left sharp`, its detail naming `edge E{…} would be left sharp`.

The case: a roof slab's eave, a level face 1.506 wide between parallel
faces, its tip's edge at 60 degrees and its obtuse edge at 120 degrees,
both long edges rounded with 0.9 or 1. The two roundings cannot meet on
the eave's middle line as on a strip whose edges make one angle with it
([Two roundings across a parallel
strip](#two-roundings-across-a-parallel-strip)): a
rounding's ball can pass through a point of the eave only within its own
contact on the eave, 0.577 r from the obtuse edge, and the middle line is
0.753 from it, so the obtuse edge's ball would bulge out through the eave
below r = 1.30. The slab rounded on all its edges is refused from 0.862
on (built up to 0.8, the obtuse edges riding on the tips' contact
lines); the tip's edge alone still rolls over the eave ([Edge
overflow](#edge-overflow)).

`detail::LeftSharpUncheckedScope` (`geometry/src/dressup_words.hpp`)
makes the outermost fillet return its result unchecked, only for the
tests of what the geometry kernel builds where the fillet refuses it.

Code: `crease_through`, `selected_edges_left_sharp` and
`refuse_edges_left_sharp` (`geometry/src/dressup.cpp`). Tests:
`geometry.fillet_roof_slab` (the eave's two long edges refused with 0.9
and 1 and built with 0.5; the slab on all its edges refused from 0.862
on, what the kernel builds there checked as before),
`geometry.fillet_eave` (the kernel alone: the obtuse edge stays an edge
of the result).

### The ball rolling past a narrow strip

A fillet of a closed convex edge (a ring's rim) wider than the narrow
face beside it, where that face's far edge goes on tangentially into the
faces beyond it, rounds as a ball rolling along the edge does: it rolls
off the narrow face, over the faces beyond it, and comes to rest on the
first face it can touch together with the edge's other face. The case: a
ring's top between a hole and a groove, the hole's rim rounded with 1
first, which leaves a strip of the top 0.28 mm wide beside the groove;
the edge between the groove and the strip rounded with 1. The ball cannot
touch the earlier rounding (as large as the ball, it curves away as fast
as the ball does), so it comes to rest on the hole's wall: the rounding
touches the groove and the hole's wall, the strip and the earlier
rounding go whole, and the ring's top comes down to the ball's top (53
mm³ taken away). The strip's plane continued past its far edge with the
earlier rounding grown out to meet it would give a valid body of another
shape (2 mm³ taken away), which an imported design's stored body does not
match.

The geometry kernel's rounding of the edge fails there, and the groove
and the hole's wall never meet, so no edge between them can be rounded.
It is built as follows (`geometry/src/rolled_past.hpp`), before the other
ways past a narrow face (the rings, the strip continued): the faces from
the narrow face on, one after another through edges that go on
tangentially, up to the first face the ball touches inside it together
with the edge's other face, its centre inside the body; the ball's centre
solved in 32 sections across the edge; OCCT's rolling ball walked
between the two faces along the path of those centres; the two faces
split at its contacts, the faces between the contacts on the edge's side
taken away, and the rounding's face sewn in their place. The result is
taken where it is one valid closed solid with less volume whose rounding
lies inside the input.

The face further on stops the ball only where it does so before the ball
reaches the narrow face's far edge: the ball that would roll on that edge
(touching the edge's other face and passing through the far edge, as the
kernel's rounding rolls it where a narrow face ends on an earlier
rounding) cuts into that face. Where that ball fits (a top wide enough
beside the hole), the kernel's rounding on the edge stands. Where it does
not, the kernel's rounding is replaced even when the kernel builds one: on
a ring whose hole's rim is rounded with 1 and whose outer top rim is then
rounded with 2 beside the 0.5 mm strip left, the kernel rolls the ball on
the strip's far edge through the hole's wall and returns a valid body
(1.2 mm³ taken away); the ball resting on the wall takes 68 mm³. The
rounding's face is named after the edge (`<feature>:fillet(<edge>)`), the
faces left keep their names, and the faces taken away pass on none. Only
one closed edge with one constant radius is built so (no ends to meet
walls at); elsewhere the other ways follow.

Code: `geometry/src/rolled_past.cpp` (`rolled_past_tangent_faces`),
`geometry/src/dressup.cpp` (`rolled_over`, `past_narrow_faces`). Tests:
`geometry.fillet_rolled_past_strip` (a ring's outer top rim rounded with
2 and 1.8 beside a strip 0.5 wide left by the hole's rim rounded with 1:
one valid solid, the rounding's face on the ball, the earlier rounding
gone, the volume exact), `f3d.corpus_designs` (`bd357d92`: every item
parametric, the final body the stored volume within 1e-6).

### A rounding past a wall at a corner rounding

A `fillet` of a cap's edge along a wall that is only a sliver under two
roundings coming down onto the cap tangentially at the edge's ends leaves
the wall where it is lower than the radius; those roundings cut it, and it
ends in a point on the cap at each end. Where one of them reaches the cap
exactly on the tangent line of the cap's own corner rounding (it meets the
corner rounding there, not the cap), that end is cut the same way: the
corner rounding's edge with the cap ends at the fillet's point and the
cutting rounding grows down to it (OCCT port patch 3936; walked onto the
corner instead, the fillet comes out invalid). Tests: `geometry.port.3936`
and `cli.f3d_wall_closing_rounding` (the reported design's import fully
parametric with its rounding of 2 on both caps).

### A rounding rolled over a rounded foot

A fillet of constant radius whose band on a face beside a convex edge
reaches material standing on that face goes the way over the material
(the face rounded as if the material were not there, the material joined
again whole) and is refused in words where that cannot be built ([Material
standing in the band](#material-standing-in-the-band)). Ahead of that, where
every piece of such material in the band has a rounded foot (its loop
tangent to the face, the foot's rounding rising out of the face's
surface) that touches the edge (within `kFootTouching`, 0.001 mm;
`ProtrusionInBand::rounded_feet_at_edge_only`,
`geometry/src/protrusion_in_band.hpp`), the ball rolls on from the face
onto the foot's rounding as onto a face that goes on from it: that is the
kernel's own rolling ball. It is tried first, once, at the exact size on a
copy of the input (none of the retries of a failed rounding, each of
which would cost a whole try where it fails, and none of the ways past
narrow faces, which cut the material away), and taken where it gives one
closed body; else the way over the material and the refusal follow.
Material with a sharp foot (an edge concave to the face), or a rounded
foot farther from the edge, which the rounding would cut, anywhere in a
band goes the way over the material alone, and chamfers are refused.

The case it was found on: a plate whose bottom outline is rounded with
0.5 after a boss below it, 10 in radius, has its foot rounded with 2 (an
`.f3d` design, content id `3a5fe9db`, Fillet10, item 21). The foot's
rounding touches the plate's bottom 12 from the boss's axis, exactly where
the outline's edge runs, splitting that edge there: material 0 from the
edge.

Tests: `cli.fillet_over_rounded_foot_at_edge` (a block's front top edge
rounded with 0.5 where a boss's foot rounding of 2 touches it at one
point: one closed body, the block with boss and foot less the rounding's
section along the edge) and the design's row in `f3d.corpus_designs`
(its row file in `tools/cli/f3d-designs/`), with the refusals' tests
`cli.chamfer_protrusion_in_band_refused` and
`cli.chamfer_protrusion_rounded_foot_refused`.

### A rounding over ribs into the body

A fillet of constant radius whose band on a face beside a convex edge
reaches material standing on that face is built as the face rounded as if
the material were not there, the material joined again whole, its sides
grown to meet the rounding (the way over protrusions, `over_cutouts`).
That way takes the material on the face's outer side, near the edge, as
one region, and only where the region lies on the side of every one of
its walls (each wall's surface bounding it), so that it can be taken away
and put back as one piece. Ribs on the side of a post under a cap,
standing out of the post into the band of a rounding of the cap's rim,
are one region with the post below the cap: the post's side bounds it
inwards and each rib's side outwards, and that union lies on the side of
no set of them.

Where a region on the face's outer side is not taken whole, it is split
along those of its walls that lie farther from the selected edges than
the rounding touches the face (the post's side, which the rounding does
not reach), and each part past them (each rib standing out of the post's
surface) is taken as a protrusion of its own: bounded by its own walls
and by the far walls' surfaces, its tool the region within its reach on
the side of its walls and past the far walls (out of the material behind
them, which stays as it is). The body is rounded with those parts taken
away, and they are joined again with the body's material there, so that
each rib's side runs on up to the rounding; the far walls' surfaces lie
inside the body's material after the join and leave no face. Where the
parts do not build so, or material still stands in the band after them,
the fillet is refused (`the rounding runs into material standing on the
face beside its edge…`; `geometry/src/cutouts.cpp`, `regions_at`).

For every region the way over material takes:

- A region's corners are first tested against each wall's side (the solid
  `side_of` makes of the wall's surface within the region's reach). A
  corner on the wall's own surface (within the body's tolerance) counts
  as on it whatever that test of the solid says (corners 2e-8 from their
  walls' cones can otherwise be put outside them).
- A cone wall's side is built on the face's own surface (its origin,
  reference radius, axis, seam and angle, over the reach on the face's
  nappe), not from the apex. The faces' merge, where the rib's side grown
  up to the rounding is merged with the rest of the rib's face, moves the
  curves of one face onto the other's surface by the distance between the
  surfaces' origins along the axis, which on a cone is not the distance
  along the cone (with the ribs' sides tapered by 1 degree and the apex
  870 away, curves 0.13 off the merged faces); on the face's own surface
  there is nothing to move.

The case it was found on: a post's cap (an `.f3d` design, content id
`6e96826d`, Fillet2, item 10): a post of radius 14.75 with six ribs
reaching 15.25 from its axis, a cap of radius 17 on it whose side tapers
by 20 degrees, its bottom rim rounded with 1.5, which reaches 2.142 along
the cap's underside: past the ribs (1.75 from the rim), short of the
post's side (2.25 from it). The bodies stored in the file have this: the
rounding a plain one all round, the ribs' sides grown up to it, the
underside left in six pieces between the ribs (17 faces before the item,
23 after it). The item is built so and verified against the file's state
after it (within 1e-6), every item of the design parametric.

Tests: `cli.fillet_over_ribs_past_post` (a post with three ribs and a cap,
the cap's bottom rim rounded with 2 past the ribs and short of the post:
one closed body, the volume of a plain rounding round the rim) and the
design's row in `f3d.corpus_designs` (its row file in
`tools/cli/f3d-designs/`).

### A rounding leaving its wall early

A fillet along a wall whose ball's contact leaves the wall across the
wall's bottom edge short of the chain's end ends on the bottom's plane.
The rounding runs on past that edge on the wall's plane continued, and the
bottom cuts it over both of its last pieces from the point where the
contact left the wall. The bottom face grows up to the cut. The geometry
kernel does this in port patch 4265 (`ChFi3d_EndFaceBeyondGivenUpSide` in
`ChFi3d_Builder_C1.cxx`). No command or field of its own. A check that
would refuse every fillet or chamfer whose new edges lie off their faces
by more than a tenth of the radius is not made: it refuses results of
other roundings that are right.

Test: `geometry.fillet_keyhole_junction_end`
(`geometry/tests/test_fillet_keyhole_junction_end.cpp`). It builds a
keyhole-shaped body with MitCad's own extrusion, bevels and roundings and
rounds the junction of its stem walls with its bevelled head with 1.
Expected: one valid solid, nothing below its bottom, the bottom end's
tolerances within 1e-3 and the added volume within 0.01 of the stored
design's 0.592.

### A rounding carried on along its face

A `fillet` whose edge is a line between two planes, and which the geometry
kernel builds ending on an end face narrower than the rounding's section,
while one of the edge's faces goes on past that end, is carried on past
the end along the edge's line as far as it takes material. The case is a
tooth's tip cut by a slanted facet, the facet's edge with the stem's
sloping top rounded: the edge ends on the tooth's two sides, and the top
goes on over the stem past them. The kernel ends the rounding on the
tooth's sides; the design's stored body has it run on along the edge's
line. It takes a thin sliver off the stem's top edge, which that line
crosses at a slant, and dies out where its contact leaves the stem.

`geometry/src/dressup.cpp#carried_on_past_ends` builds it with the
kernel's own rounding. Past each such end it fills the space between the
two planes, continued along the edge's line. That space reaches as far as
the rounding's corner (between the two planes within its contact of the
line) holds material past the end face's plane, in pieces that follow on
from the plane, and a little further. The edge, carried on through that
space, is rounded on the filled body, and the space is cut out again. The
result must take more than the kernel's rounding, be the same outside the
spaces, add nothing, and be one valid closed solid. Its faces are named as
the kernel's rounding names them.

An end counts only where all of these hold:

- the end face is a plane facing away from the edge;
- the kernel's rounding stays on the edge's side of it;
- the edge's own line does not go on past it;
- a face the rounding runs along does go on past it;
- no straight edge past it runs in the rounding's corner parallel to the
  edge.

Where such a parallel edge runs there, the rounding carried on would
round that edge along its length. That is a reported block set back by
less than the radius, where the design ends the rounding on the end plane
(`ended_where_run_past`). The rounding is tried after
`ended_where_run_past` and only on a rounding the kernel built at its
size. `MITCAD_TRACE_END_PLANES` also traces its steps.

A flat face beyond a slight valley, where one of the two edges of a hole's
mouth is rounded alone, is no end face: `ended_where_run_past` leaves that
end as the kernel built it, upright in the valley (`end_planes`, its exact
form).

Test: `geometry.fillet_carried_past_end`. A stem with a top that slopes,
then runs flat, carries a tooth whose tip is cut by a facet and a second
tooth with a whole tip. The facet's edge with the top is rounded with 1,
and the volume must be exact within 1e-6 against the same rounding made
apart, on a long wedge between the two planes. The stem's top edge must
be cut between the tooth and the flat top, while the stem's corner past
the rounding's ends and the second tooth stay whole.

### A rounding past convex edges at its end

A fillet along a wall (a plane) whose ball's contact leaves the wall
across a convex edge short of the chain's end ends as the bodies stored in
`.f3d` files have it. Here the wall's next edge runs on into the end
vertex tangent to the rounding's other face. The ball rolls on over the
wall's plane, past the end vertex, until its other contact reaches the
face at the end. The face beyond the first edge cuts the rounding, then
the face at the end does. The two faces grow along the line of their
common edge, prolonged, up to the cut. (A ball rolled on the wall's edges
would vanish at the end vertex, where the kernel's build fails, and the
way past narrow faces would leave a stub of material under the other side
of the part the rounding ends on.) The case: a bar with rounded long
edges running slantwise out through a wall, the wall's concave edges with
the bar's side rounded with 3. The geometry kernel does this in port
patch 4314 (`ChFi3d_ConvexEdgesIntoEndFace` in `ChFi3d_Builder_2.cxx`,
`PerformCutPastConvexEdgesAtEnd` in `ChFi3d_Builder_C1.cxx`). No command
or field of its own.

Test: `geometry/tests/test_fillet_bar_through_wall_end.cpp`. It builds a
block whose underside rises from the bar's bottom, joins a bar with
rounded long edges running slantwise out through the block's front wall,
and rounds the wall's edges with the bar's side with 3. Expected: one
valid solid, nothing below the bottom, no stub, the bottom end's corners
at the stored designs' points within 1e-3, tight, and the added volume
within 1 % of the geometry kernel's own 143.54.

### A rounding ending at a rolled-on rounding

A fillet whose chain ends at the end of an earlier rounding that rolled on
past its own end ([A rounding past convex edges at its
end](#a-rounding-past-convex-edges-at-its-end)) builds.
Such an earlier rounding leaves its stripe and the piece rolled on past
its end as two faces, and the edge between the two faces it was cut by is
split short of the end vertex. A later fillet whose ball runs on past that
vertex then ends with both contacts on edges away from the vertex, one of
them on a face that does not hold it. The geometry kernel finds the faces
at the end along the blend's own cut (searched round the vertex along
that face, they are not found: "the max number of faces reached"): from
the face beyond the first contact's edge, each face is left across the
edge the blend crosses, up to the face holding the other contact's edge.
The corner's edges between those faces are cut as at any end. The case: a
block's sloped underside rounded with 5 along a wall and the end of the
earlier rounding, in an imported design. The geometry kernel does this in
port patch 4353 (`WalkFacesAlongTheCut` in `PerformIntersectionAtEnd`,
`ChFi3d_Builder_C1.cxx`). At that end the block's underside meets the
bottom at 2 degrees, a fading crease the tangent chain does not take on
([Tangent chains of the dressups](#tangent-chains-of-the-dressups)). No
command or field of its own.

Test: `geometry/tests/test_fillet_chain_past_rolled_on_end.cpp`
(`geometry.fillet_chain_past_rolled_on_end`). It builds the body of
`geometry.fillet_bar_through_wall_end`, rounds the wall's edges with the
bar's side with 3, then the rising underside's edges with the wall and with
that rounding's end with 5. Expected: one valid solid, the corner at the
wall removed, the block behind the rounding kept, and the volume removed
within 1 % of the geometry kernel's own 147.03; the underside's edge with
that rounding's end has the edge along the wall in its tangent chain, not
the underside's crease with the bottom, which stays sharp behind the
rounding.

### A rounding's end taking a narrow face away

A rounding whose end takes a face narrower than the ball away whole is
ended on the faces beyond that face, grown up to it. The case: the
concave corner between a recess's end wall and its sloped side, rounded
where a pocket below the recess, whose rounded corners are tangent to both,
leaves the recess floor only as a small triangle at the corner. The
rounding takes the triangle away, and the pocket's corner and side wall
grow up to meet it; the body keeps its number of faces. OCCT port patch
2713 builds it as the design stores it, an imported design's eight such
corners at once well under a second (MitCad's own way round a narrow face
takes about 10 s a corner there and continues the floor's plane instead,
a different shape). A face at the end with more than one face beyond it
is not covered: it goes the other ways past narrow faces.

Tests: `geometry.port.2713` (a synthetic block with the corner),
`geometry.fillet_corners_in_time_case` (the imported design's corners, on
its case of `MITCAD_GEOMETRY_CASES`).

### A slot's floor rounded past a low wall

The floor edge of a slot whose wall stands lower than the rounding reaches
over a short stretch only (a pocket across the slot's start leaves the
wall as high as the pocket's floor there, and the wall runs on higher
along the rest of the slot) is rounded tangent to the wall along the whole
slot, and cut by the pocket's floor and wall, grown out to meet it, over
the low stretch only. The rounding takes the chamfer's path past narrow
faces there (the wall continued past its top edge, the space past it
filled and cut out again). Where the narrow face itself rises past the
face beyond's surface elsewhere, that space is parted by the faces at the
low stretch's ends (the pocket's wall, the slot's end), continued along
their surfaces, and its pieces in front of the face where it stands
higher are left out; otherwise the space cut above the pocket floor's
plane would run on from the stretch into the slot in front of the higher
wall and cut the rounding off flat at the pocket floor's level along the
whole wall. A narrow face that ends at its far edge all along is cut by
the whole space.

Code: `geometry/src/cutouts.cpp` (`overhang_beside_rim`, used by
`add_overhang`). Tests: `geometry.fillet_slot_wall_low_stretch` (a
synthetic block with a pocket across a slot's start: the right edge at 5,
6 and 7, the left at 7, both at 7 as one fillet and as two; one valid
closed solid holding the input, no face on the pocket floor's plane along
the slot, sections across the slot and through the walls worked out from
the shapes; the same cases on a round body whose pocket has a curved far
wall and whose slot runs out through the round side, the shape class of
the reported design, sections worked out from the circles, at z 20.5
too, and a rounding of 16 in the 15 wide slot built at its size: wider
than the floor, it takes the floor away like any rounding wider than the
face beside its edge, the other wall cut back to meet it, the section
across the slot exact). On the reported design the
face beyond the floor is the left edge's rounding of 5, which leaves 10
of the floor beside the right edge; a rounding of 16 would take the whole
floor away and, over the low stretch, the right wall as well, and the
fillet does not grow that rounding out to meet it: the preview and OK
both fail in words (`the fillet is wider than the face beside its edge
and would take that face away, but cannot meet the face beyond it`), the
feature in error and the body as before the edit.

### Selected edges shorter than 0.001

A fillet whose own selection, on the body as given, holds an edge
shorter than 0.001 mm is built again with tighter tolerances of OCCT's
fillet when it fails at the defaults, as along a knife edge ([The
kernel's second tries](#the-kernels-second-tries)). The tighter try runs
only after the first one failed, and when it fails too the first try's
error is the one reported.

- What counts: an edge of the selection as given, not one only a tangent
  chain takes on, and never one whose two vertices overlap within their
  tolerances (to OCCT that edge is one point, with no length along which
  a rounding is walked). Nor a closed edge, starting and ending at one
  vertex, no longer than twice that vertex's tolerance: all of it lies
  within the tolerance, so it is one point too (`one_point_edge`). A
  replayed handle held such an edge 0.00000575 long at a
  vertex of tolerance 0.00177 beside its groove outlines' rounding; taken
  for a short edge, it brought in the try at the tighter tolerances,
  which took 119 s in the OCCT lab where the build at the defaults failed
  in 2 s.
- A short edge beside the selection counts too: an edge not selected,
  shorter than 0.001 and not one point, that meets an edge of the
  selection as given at one of its vertices. At the defaults OCCT walks
  the rounding's end at that vertex within more than the short edge's
  length, as along a short selected edge: roundings beside a thread's
  short pieces failed at the defaults and were built only past the narrow
  faces or over the cut-outs after searches of 15 s and more.
- Both are decided once, by the outermost fillet, before any way of it
  builds, so a short piece on a body a way of the fillet builds on
  (edges split where their roundings vanish, pieces of one surface
  joined, narrow faces continued, lines where the body touches itself
  left out) does not bring the tighter try in.
- The case: every edge of a block's top loop rounded 0.5 where a notch 3
  across lies 0.00001 from a corner, so that the loop's piece of the
  front edge between the corner and the notch is 0.00001 long. At the
  defaults (spine and approximation tolerance 0.0001) that piece's
  rounding comes out as a face whose wire is not closed, and the fillet
  refuses the invalid shape; so it does with a piece of 0.0001 too, while
  one of 0.001 builds. The same construction scaled 100 and 1000 times,
  which leaves the piece the room the tighter tolerances leave it, builds
  at the defaults, taking 15.0035 mm3 (scaled back). The closed shell
  before the rounding plays no part: the block without it fails the same
  way.
- An imported design's round bar, where its end meets its side, leaves a
  piece 0.000001 long whose ends lie 0.0000004 apart, within vertex
  tolerances of 0.0000005 and more, which a suppressed fillet's tangent
  chain takes on. That fillet gets no tighter try and stays out; built,
  it would keep a later suppressed fillet from coming in.

Code: `geometry/src/dressup.cpp` (`kShortEdge`, `dress`,
`short_selected_edge`, `short_edge_beside`, `detail::one_point_edge`
in `geometry/src/one_point_edge.hpp`, tested by
`geometry.one_point_edge`, `t_short_selected`,
`t_short_beside`, set by `fillet`, read by `dress`). Tests:
`tools/cli/tests/fillet_loop_round_notch_beside_corner.json`
(`cli.fillet_loop_round_notch_beside_corner`: the block, the notch and
the loop's rounding) and the `.f3d` import's design checks
(`f3d.corpus_designs`: the suppressed fillet left out, the later one in).

### A cancel stops a fillet wherever it is

A `preview` or a command whose fillet is cancelled stops wherever the
fillet's step stands.

- The fillet's kernel call runs given-up-able (`Kernel::fillet` in
  `core/ffi-kernel/src/kernel/mod.rs` through `abandon::abandonable`): on a
  cancel the evaluation stops waiting for it within 10 ms, wherever in it
  the step stands (the kernel's walk, the 0.1 % smaller retry
  `with_shrink_retry`, the narrow faces continued, the rings), and the
  preview ends as cancelled.
- The call given up stops its own work too: the fillet asks the cancel
  source all the way through its ways round a failure (each kernel build
  through `detail::build`), and once it says yes the fillet returns
  within seconds instead of trying the next way.
- Where the rounding cannot be built, the preview ends with the refusal
  in words that the fillet gives, its places painted.
- Tests: `geometry/tests/test_fillet_wedge_cancel.cpp` (ctest
  `geometry.fillet_wedge_cancel`): a reported wedge (60 degrees, radius
  120, corners 10, 20 thick) rounded at its top with 10, then its bottom
  with 10 (the reported step), with 10.5 (wider than half the thickness:
  the kernel fails and every way round a failure runs) and with 9.99 (a
  strip of the side left between the roundings); each run first with a
  source that never says yes (no stretch between two cancel checks longer
  than 5 s), then cancelled at checks spread over that run, each returning
  within 5 s of the cancel (times `MITCAD_TEST_TIME_SCALE`). The Linux UI
  tests `ui-fillet-preview-kernel-hang` (Esc and the panel's Cancel during
  a Fillet preview whose kernel call does not return,
  `MITCAD_TEST_KERNEL_HANG`; [app/COMMANDS.md](../../../../app/COMMANDS.md)).

### A fillet build that does not end

A fillet or chamfer whose kernel call does not return is given up, and a
rounding whose stripes all end on one face builds in seconds.

- **Time limit**: the call is given up at the kernel's time limit
  (`core/model-base/src/abandon.rs`, 300 s,
  `MITCAD_KERNEL_TIME_LIMIT`): the feature fails with "the geometry kernel
  did not finish within 300 s; the operation was given up", its body as
  before it, and the recompute goes on. The kernel's build stops at a
  cancel in its walks, between its stripes and in its corners and
  reconstruction (port patches 5210, 5237 and 5376), not inside its search
  for three blends that meet, which asks no user break.
- **Stripes that all end on one face** (every edge of a spur gear's side
  faces: 69 stripes on each face, the tips, the chains from tip to tip and
  the bore): the kernel's search for three stripes whose blends meet
  (port patch 4821) looks only at stripes whose end contacts lie near one
  another, each contact's box taken once, lines and circles with their
  exact boxes (port patch 5380). One side face is rounded in about 10 s
  and both in about 25 s, with the same result; before, the search
  checked every pair of contacts on the face and took over 250 s for one
  face.
- **Checks of the result**: the check that a fillet closes cleanly
  measures the width of a face beside the edges once, and only where two
  roundings reach across a narrow face or the fillet is refused; the check
  for edges left sharp takes the faces' normals from the edge's own curves
  on them. Before, the gear's side face of 205 edges was measured again
  at every edge, and the checks took as long as the rounding.
- **What is looked for before the rounding**: which of the edges the
  kernel rounds apart is told by the distance between two contours on one
  face, measured only where their boxes lie within the roundings' reach of
  each other and a quarter more; a face's outer outline is looked for once, not at every edge,
  when material standing in the rounding's band is looked for (a chamfer's
  too). Before, the distance between the two ends of every flank of the
  gear was measured.
- **Tries traced as they begin**: with `MITCAD_DRESSUP_TRIES=starts` each
  try writes a `dressup-tries-start:` line at once, and a kernel rounding a
  `dressup-tries-step:` line at its steps (corners that meet, foot
  corners, the contours set up, the kernel's build started and how it
  ended or was stopped by a cancel), so a try that never ends shows where
  it runs ([development.md](../../../../docs/development.md);
  `tools/cli/hang_watch.py` sets it and lists the tries still running).
- **Volume check of the walked faces' conversion** (`modified` in
  `geometry/src/canonical.cpp`): the change of volume is integrated over
  the faces that changed; the whole body's volume, for the share of it a
  change may have, only where the change passes what the fitted surfaces
  explain, so a conversion of hundreds of walked faces does not integrate
  the whole body at every round.
- Tests: `cli.fillet_gear_side_faces`, watched for a stall by
  `tools/cli/hang_watch.py` (after 120 s times `MITCAD_TEST_TIME_SCALE`
  it fails with a stack sample, the dressup's trace and the tries still
  running), `geometry.fillet_independent_groups` (no distance measured
  between contours out of reach) and `geometry.port.5380` (OCCT alone: one
  side face of the gear rounded as MitCad rounds, 69 contours, within 60 s,
  valid, its faces and volume).

### chamfer

```json
{"type": "chamfer", "body": "F2.b0", "edges": ["E{…|…}"],
 "size": {"type": "equal_distance", "distance": 2}, "flip": false}
```

`size` is `{"type": "equal_distance", "distance": d}`, `{"type":
"two_distances", "distance1": d1, "distance2": d2}` or `{"type":
"distance_angle", "distance": d, "angle": a}` (0 < a < π/2). The first
distance and the angle (from that face) are measured on the first face of
the name (`E{<first>|<second>}`) of the first edge the set lists in a
tangent chain, or on its second face with `flip`; the chain's other edges
measure on the same side (the geometry kernel carries it along the chain),
whatever order their own names list their faces in.
The general form has edge sets with a reference face:

```json
{"type": "chamfer", "body": "F2.b0", "sets": [
  {"edges": ["E{…}"], "faces": ["F2:end(…)"],
   "size": {"type": "two_distances", "distance1": 5, "distance2": 3},
   "reference_face": "F2:side(c4[c3,c1])", "flip": false, "tangent_chain": true}],
 "corner": "chamfer"}
```

What both dressups share (where a bevel ends, how chains continue, the
ways round a failure and the refusals in words) is under [What roundings
and bevels share](#what-roundings-and-bevels-share); the chamfer's own
behaviour is below and in the subsections of this entry.

- `reference_face`: the face the first distance and the angle are
  measured on; every edge of the set must border it, and `flip` takes the
  edge's other face. A reference naming one piece of a split face
  (`F2:end#1`) counts for an edge bordering another piece of it
  (`F2:end#0`), when only one of the edge's faces is such a piece.
- `tangent_chain` (default true): as for fillets ([Tangent chains of the
  dressups](#tangent-chains-of-the-dressups), [The selected edges
  alone](#the-selected-edges-alone)).
- `all_edges` (default false): every edge of the body as it is when the
  chamfer is computed, as for fillets (no `edges` or `faces`, the only
  set).
- Slots: `size.distance`, `size.distance1`, … for the first set,
  `sets[i].size.distance`, … for the others; `setbacks[i].distance`.
- `corner` shapes the vertices where three or more bevelled edges meet:
  `chamfer` (default) is OCCT's corner face; `miter` runs the bevels on
  until they meet, with no face of its own (a corner of convex and
  concave edges is unsupported); `blend` cuts the bevels across twice
  their largest distance from the vertex and closes the corner with a
  patch named `corner(<vertex>)` that meets the bevels and the faces at an
  angle. Where the ends of those cuts lie in one plane (three planar
  bevels of a block's corner) the patch is that plane, which also cuts
  the faces between the bevels straight from one bevel's cut to the next
  (the corner the `.f3d` files store); elsewhere it runs through the
  faces' edges. `setbacks` sets a blend corner's distance per corner
  ([Setback distances per corner](#setback-distances-per-corner)).
  Where no three bevelled edges meet, `miter` and `blend` make the plain
  chamfer with the warning `the miter corner type shapes nothing here`
  (whether .f3d corner types change two-edge vertices is unknown).
- New faces: `<chamfer>:chamfer(<edge>)`, `<chamfer>:corner(<vertex>)`.
- The vertex form (`vertices` instead of edges or sets) cuts corners off
  instead: [The vertex form](#the-vertex-form).
- Bevels of whole circles that run over a neighbouring face are built as
  rings, as for fillets ([Rings](#rings)).
- A failed bevel is built again on the body with merged edge pieces, and
  an input's own faults away from it are taken over, as for fillets ([The
  kernel's second tries](#the-kernels-second-tries)).
- A bevel wider than a face next to its edge goes on past that edge at
  its full size ([Edge overflow](#edge-overflow)); it is never built
  smaller than asked.
- Chain ends against a plane, past the flat faces at an edge's ends: as
  for fillets ([Narrow faces taken away](#narrow-faces-taken-away),
  [Past the flat faces at an edge's ends](#past-the-flat-faces-at-an-edges-ends)).
- A bevel of concave edges adds material: past the narrow face's far
  edge, where the face beyond falls away (a convex far edge), it is cut by
  that face's surface continued (a disc's rim cylinder grows up to the
  bevel of an octagon's foot standing on it), never left hanging out past
  it, so nothing lies outside the body's original extent. Where the
  bevel's contact touches a far edge exactly (the bevel as wide as the
  narrow face at a point, which ends the face in a point there, or covers
  it with the face gone: an octagon's foot chamfered as wide as the ring
  of the disc at its flats), it is built the same way where the result is
  one valid closed solid and the dressup check ([Checks of the
  result](#checks-of-the-result)) finds nothing of the bevel hanging out
  or turned over; pieces of one surface that cannot be joined into a
  valid face there stay apart. Otherwise it fails in plain words, `the
  chamfer reaches exactly to the far edge of the narrow face beside its
  edge: its contact touches that edge in a point, and the chamfer cannot
  be built there as a sound solid at this size`.
- A bevel the geometry kernel cannot build fails with what was asked in
  its error, the kernel's own message kept at its end: the selected edges
  and the faces their chains end against, `chamfer: the geometry kernel
  could not build the bevel of edge E{…}, its chain ending against face
  F3:chamfer(…) (kernel error: …)`. Where the chamfer's maker tells where
  its computation stopped (OCCT port patch 3385, as the fillet's patches
  0320 and 0330 do), the refusal says it in the fillet's words for a
  bevel: `chamfer failed; the geometry kernel finds no start for the
  bevel along an edge: …`, `the bevel along an edge stops part of the
  way: …`, bevels of two edges that overlap, cross or intersect each
  other, `the geometry kernel cannot end the bevel at a vertex where more
  than three sharp edges meet: …` and the other corners with why; the
  person reads it with the contour's edges and the vertex painted, the
  error's `detail` names them. Without a record of where it stopped, the
  refusal is `chamfer failed; the distance may be too large for the edges
  (edge E{…}, …)`. Those are the agents' texts: the error's `detail`,
  which the timeline's and MCP's `error` carry; a person reads the
  message without the names, the edges and faces painted from its
  `places` ("Errors: message, places and detail"). Code:
  `geometry/src/dressup.cpp` (`chamfer_failure`, `placed_failure`,
  `corner_failure`),
  `third_party/vcpkg-ports/opencascade/3385-brepfilletapi-chamfer-says-where-it-fails.patch`.
  Test: `geometry.overhanging_boss_words` (a plate with a boss
  overhanging the top's rim by 0.000001 mm at the outline's closing point,
  chamfered: built, or refused in these words, never the bare texts that
  guess).

#### The vertex form

A `chamfer` with `vertices` cuts corners off a body: each corner by the
triangle through the points at its distances along its three edges from
the vertex, the rest of those edges left straight and sharp. It is a form
of its own, next to the edge form:

```json
{"type": "chamfer", "body": "F2.b0", "vertices": [
  {"vertex": "V{…}", "distance": 2},
  {"vertex": "V{…}", "distances": [{"edge": "E{…}", "distance": 2},
                                   {"edge": "E{…}", "distance": 4},
                                   {"edge": "E{…}", "distance": 6}]}]}
```

- The form: `body` and `vertices`, a list of at least one corner, each
  vertex once. A corner has `vertex` and exactly one of `distance` (Equal
  Distance: the same distance along each of its three edges) and
  `distances` (Three Distances: each of the vertex's three edges by name
  with its `distance`, each edge once). The form has no `edges`, `sets`,
  `size`, `flip`, `reference_face`, `faces`, `all_edges`, `corner` or
  `setbacks`; a definition with any of them, with neither or both of
  `distance` and `distances`, with another key, or with an empty
  `vertices` is refused. A chamfer keeps its form: an `edit_feature` that
  would make an edge chamfer a vertex chamfer, or the other way round, is
  refused (`a chamfer keeps its type: …`). A refused command changes
  nothing.
- Slots: `vertices[i].distance` and `vertices[i].distances[k].distance`
  take numbers, parameter names and expressions as other slots do. A
  value that is not a finite length greater than zero is refused at
  `add_feature` and `edit_feature` (and fails the feature when a
  parameter later makes it so); a vertex listed twice, a Three Distances
  corner with other than three distances or with an edge twice, and a
  name of a feature that does not come before the chamfer are refused.
- Each corner is checked on the body as the chamfer gets it (all of them
  on the same body, before any is cut; one that fails fails the feature
  and the body stays as it was): the body is one valid closed solid whose
  every edge lies between two faces; at the vertex exactly three distinct
  straight edges of some length and three distinct planar faces meet,
  each edge between two of the faces and convex. Refused, each with its
  own message: a vertex the body does not have, another number of edges
  or faces, a curved edge or face, faces that meet smoothly, an inside
  corner (every edge concave) and a mixed one (some concave; the concave
  edges are among the places), an open or non-manifold body, a distance
  that is not inside its edge (it must leave at least 1e-6 mm, or twice
  the corner's tolerances where they are wider, to the edge's other end),
  an edge in `distances` that does not meet the vertex.
- The cut is the tetrahedron V P1 P2 P3 (P1, P2 and P3 on the edges at
  their distances), a bounded tool cut out of the body, never a plane
  through it. It must not reach any face or edge of the body other than
  the corner's three faces and edges (`the vertex chamfer reaches past the
  faces at the corner`, the face or edge among the places), another
  corner's tetrahedron (`two vertex chamfers meet`), and two corners at
  the ends of one edge must leave room on it (`the vertex chamfers at the
  two ends of an edge take up its whole length`, the edge and both
  vertices among the places). After the cut the result must be one valid
  closed solid, each corner's triangle one whole face of its area, and
  the volume the body's less the tetrahedra's (1e-7 relative).
- Errors say what is wrong in words; the vertex, and the edge, face or
  second vertex where one is involved, are the error's places, and its
  detail names them for agents.
- Names: the new face of a corner is `<chamfer>:vertex(<vertex>)`, the
  vertex as the body names it, whatever the order of `vertices`. The
  body's faces keep their names (the three at each corner trimmed), so
  each shortened edge keeps its name; the triangle's edges are named by
  its faces as any edge is (`E{F2:end(…)|F3:vertex(V{…})}`).
- The kernel's family: `Kernel::vertex_chamfer`
  (`core/model-base/src/kernel.rs`), the bridge
  `core/ffi-kernel/src/kernel/vertex_chamfer.rs`, the geometry
  `geometry/include/mitcad/geometry/vertex_chamfer.hpp`. A pattern's or
  mirror's copies take a vertex chamfer among its features at the copies'
  corners ([Vertex chamfers among a pattern's
  features](#vertex-chamfers-among-a-patterns-features)).
- Tests: `geometry.vertex_chamfer`
  (`geometry/tests/test_vertex_chamfer.cpp`: a 40 × 30 × 20 box's corner
  at Equal Distance 5 and Three Distances 2, 4, 6 with the triangle's
  corners, area and the volume, two corners in either order, both ends of
  the 20 mm edge at 10 and 9, a hole beside the corner at 5 and 10, and
  the refusals of a pyramid's apex, an L block's inside top corner, a
  pocket's bottom corner, a quarter cylinder's corner, 0, −1 and 20 mm on
  the 20 mm edge, a vertex of another body, an edge not at the vertex, an
  edge or a vertex twice), `cli.vertex_chamfer`
  (`tools/cli/tests/vertex_chamfer.json`: the same box through commands,
  a parameter and expressions, edits, Undo and Redo, refused edits and
  corners), `core/model-tests/features-solid/src/vertex_chamfer_3943_tests.rs`
  (the mock kernel: what reaches the kernel, names in either order, save
  and reload, parameter edits, Undo and Redo, invalid creations and edits
  that change nothing) and the form's own tests in
  `core/model/src/features/chamfer.rs`.

#### Vertex chamfers among a pattern's features

A `chamfer` of the vertex form among the `features` of a pattern or
mirror is repeated at each element as the edge form is
([Fillets and chamfers among the features](solid-features.md#fillets-and-chamfers-among-the-features)):
not copied, but applied again on the copies of its corners, with its own
distances (parameters), all elements of one body in one operation.

- **By name.** A corner's vertex is named by its faces' copies at the
  element (`V{F6:inst1(F2:end(…))|F6:inst1(F2:side(…))|…}`), as an
  edge's name is, where a body the pattern changed or made has that
  vertex: a box patterned with its corner, a boss with its corner. A Three
  Distances corner's edges are renamed alike, each keeping its distance.
- **By place.** Where no face of the corner is copied (a vertex chamfer
  patterned or mirrored without the features its corners are of), the copy's
  corner is the body's vertex at the original vertex's point (on the body
  before the chamfer) moved by the element's transform, within 1e-4 mm
  (`Kernel::vertex_point`, `Kernel::vertex_positions`). A Three Distances
  corner's edges there are, of the body's edges between two of that
  vertex's faces, the one whose direction (`Kernel::edge_middles`'
  tangent) is nearest the original edge's direction moved there, where no
  other runs as near; an edge the original chamfer itself shortened (a
  mirror image's corner on the same edge) keeps its direction, not its
  middle, so it is found too. A mirror with `edges_by_name` takes corners
  by name only, as it takes edges.
- **Not found.** A corner found neither way (a copy off the body, an edge
  at it running as two others do) is left out with the warning
  `<chamfer> is not repeated where the copies lack the corners it cuts
  off (element k)` (`elements k, …` for several); a vertex chamfer no copy
  finds a corner for fails the pattern with `no copy of the corners
  <chamfer> cuts off is on a body`. A corner is never dropped without one
  of these.
- **Names.** The copies' new faces are the pattern's:
  `<pattern>:vertex(<the copy's vertex>)`, e.g.
  `F4:vertex(V{F2:end(…)|F2:side(c3[…])|F2:side(c4[…])})` for a mirror's
  image found by place.

Code: `core/model/src/features/dressup_copies.rs` (`named_corners`,
`PlacedCorner`, `vertex_at_place`, `corner_edges_at`, the vertex form in
`CopyNames::definition`, `present` and `merged`, the corners' search in
`repeat_dressup`), `core/model/src/features/pattern.rs` (`unreached`).

Tests: `core.model`'s `dressup_copies` unit tests
`a_vertex_chamfers_corners_follow_the_copies` and
`a_corners_edges_are_found_by_their_direction_at_the_copy`;
`core.model.features-solid`'s `vertex_chamfer_pattern_4022_tests`
(a boss and its corner patterned and mirrored, Equal Distance and Three
Distances, by name; the corner patterned alone, refused in words without
the corners' places and found at them, a copy off the block left out with
the warning); `cli.vertex_chamfer_pattern`
(`tools/cli/tests/vertex_chamfer_pattern.json`, the 40 × 30 × 20 box of
`cli.vertex_chamfer`: its corner mirrored alone about x = 20 and patterned
alone along y, one copy off the box with the warning, the box patterned
with its corner into a new body, Equal Distance 5, the parameter changed,
Three Distances 6, 2 and 4 with the mirror's face's area and box, Undo).

#### The other corner types in a refusal's words

When a chamfer wider than a narrow face fails and its try past the narrow
face at a corner failed too, its error says why the corner fails and which
other corner types build the chamfer (`…; past the narrow face the corner
fails: …; the corner type chamfer or miter builds it`; [Edge
overflow](#edge-overflow)). To know that, the whole chamfer is built again
with each of the other two corner types, with all its ways round a failure
(about 9 s each on an imported body whose at-corner try left the body
open).

A corner type shapes only a vertex where bevelled edges of two contours
or more meet, three edges or more in all. Where none of the chamfer's
bevels (on the body or on any body of its ways round) meets such a
vertex, every corner type builds the chamfer step for step alike and
fails the same way, so the other corner types are not built and the
error ends after one round: it says why the corner fails, without `the
corner type … builds it`, which no corner type earned there. Nor are
they built for an error that is never shown: one that gives way to the
build of the selected edges without their tangent chains, or to the bevel
that folded out of the body. Where a bevel meets such a vertex, the other
corner types are built and the words name those that build it. A corner
type refused at once ([A refused rounding ends the operation at
once](#a-refused-rounding-ends-the-operation-at-once)) counts as one that
does not build it.

With `MITCAD_DRESSUP_TRACE` set, a chamfer that leaves them out prints
`for the words, the other corner types: not built, …` with the reason;
one that builds them prints each with its seconds.

A test reads those lines without setting the variable:
`detail::DressupTraceLines` (`geometry/src/dressup_words.hpp`) collects,
while it lives, the `dressup-trace:` lines (without that prefix) of the
fillets' and chamfers' steps the calling thread runs: chamfer_trace,
fillet_trace, the tries round a failure, the tube node lines of
`node_dressup.cpp` and the conic re-cut lines of `blend.cpp`. Standard
error gets them only with `MITCAD_DRESSUP_TRACE` set.

Code: `t_corner_shaped`, `t_error_gives_way` and the corner-type words in
`chamfer_unexplained`, `DressupTraceLines` and `trace_line`
(`geometry/src/dressup.cpp`). Test: `geometry.chamfer_narrow_face`
(`corner types`: the blend corner type's error builds the chamfer and
miter corner types and names them; `detail::corner_type_tries` counts
those builds. `corner types left out`: chamfers whose bevels meet no
vertex where bevelled edges of two contours meet, three edges or more (an
acute plate's two top edges at its tip, a tooth's tip facet's edges, a
wall's inner top and end edges, a socket's rim). Each whose trace says
the other corner types were not built builds none and names none that
builds it; at least one fails past the narrow faces with each edge at a
corner apart failing, its error saying why the corner fails after one
round, and fails with the same words with the miter and blend corner
types).

#### A bevel running into a boss or pin standing in its band

A chamfer of a convex edge whose band on a face beside the edge reaches
material standing on that face (a boss or a pin rising from the face
inside its outline, nearer the edge than the bevel reaches along that
face: its distance on that face) is refused before the geometry kernel.
The bevel takes away the material under its band, the foot of what
stands there with it, so no bevel of that size ends on the face there.
The error says so in words, with how far the material stands from the
edge and how far the bevel reaches along the face (the edge and the
material's face are its places); agents read: `chamfer failed; the bevel
of edge E{…} reaches 160.000 mm along face F1:top, where face F2:side0
rises from it 65.000 mm from the edge; the bevel would cut that material
away`. A smaller distance on that face, or the chamfer before the boss is
added, builds. What counts as such material, for chamfers and fillets:
[Material standing in the band](#material-standing-in-the-band).

The case (two scripts of the stress corpus): a 2400 x 1600 x 1000 block
with two pins of diameter 190 on its top, centred on the bevel's contact
line 1e-6 or 1e-4 apart, the top's outer edges chamfered 160 across the
top and 80 down the sides. The way past narrow faces
(`over_narrow_faces`) would take the top for a narrow face whose far
edges are the pins' feet, build the bevel with the pins taken away and
put them back cut by the bevel's plane continued (two slivers 47.5 high),
on which a later rounding fails.

Tests: `cli.chamfer_protrusion_in_band_refused` (both blocks refused at
once with the block and both pins kept whole, the rounding after the
chamfer failing at once; a block with a pin standing clear of the band
chamfered with its exact volume).

#### A bevel across a whole strip above a rim

A chamfer whose band takes a narrow face beside its edges whole, all
along the chain of its selected edges on that face, is not refused as
running into material standing on that face where the material is a rim
beyond that strip: the face's inner loop lies no farther than the bevel
reaches along the face (0.001 mm more) from every point of every selected
edge of the face joined end to end with the edge (the edge's chain on the
face, whatever the angle where its edges meet). The bevel meets the rim as
a narrow face's far edge, as it does where the rim stands exactly as far
from the edge as the bevel reaches. Material standing beside a part of
the chain (a boss, a pin) is refused. The bevel is built the same
whichever way its edges are given (listed, or by tangent chain), and the
`.f3d` import reads them from the file.

Where such a chamfer is built past the narrow face (the geometry kernel
failing at the exact size), a wall standing on the face's outer side past
its far edge is taken away, the bevel built without it and the wall put
back ([Edge overflow](#edge-overflow)). Where the bevel's surface,
continued, comes out of the wall again, the wall loses its part on the
bevel's open side: the bevel runs on through it. A part the bevel's
surface meets only along the far edge is not cut away: there the bevel
reaches exactly to the far edge (its contact runs over no more than
0.001 mm of the wall's foot past it) and does not run into the wall,
which stands as it is.

The case: a band round a plate's edge, its vertical corners rounded 1,
above a rim 0.5 in from the band's sides with sharp corners, so the
band's bottom face is a strip 0.5 wide; its bottom edges (the straight
ones and the corner arcs) bevelled 0.5 across the whole strip. At the
corners the rim's corner stands 0.293 from the band's arc, nearer than
the bevel reaches. With the rim exactly 0.5 high, every side of the rim
is kept and the body is the band less the bevel plus the whole rim,
whichever way the edges are given (the bevel's plane continued down
through the rim would otherwise cut a prism 0.5 x 0.5 / 2 from one of
its sides).

Code: `ledge_chain` of `protrusion_in_band` in
`geometry/src/protrusion_in_band.cpp` (the chamfer's
`refuse_protrusion_in_band` in `geometry/src/dressup.cpp`; a rounding's
check is the same), `put_walls_back` and `foot_width` in
`geometry/src/cutouts.cpp`. Tests: `cli.chamfer_rim_as_high_as_bevel`
(the band over a rim 0.5 high, its bottom edges bevelled 0.5 three ways:
the eight edges without and with the tangent chain and the four straight
ones with it, each body with its exact
volume).

#### A chamfer without a tangent chain ending beside a rounded rim

A chamfer set with `tangent_chain: false` first asks the geometry kernel
for exactly the selected edges, as a fillet set does ([The selected edges
alone](#the-selected-edges-alone); OCCT port patch 3780): the contours
stop at the ends of the selected edges also where the next edge
continues them smoothly and bends round the body (a notch's side on a top
whose rim is rounded, running on down the edge between the notch's wall
and the rounding). The result is taken when it is one closed solid with a
bevel on every selected edge and on no other; its bevel faces past such
an end also hold the `face_end(<edge>)` name. Otherwise the chamfer is
built over the kernel's whole chain.

At the vertex where such a notch side meets the rim's tangent edge, the
side's bevel and the rim's meet: the side's contact on the notch wall
runs on to the edge between the wall and the rounding, the rim's bevel is
cut by the side's plane and the side's by the rounding (the result equals
the rim's bevel alone less the region above each side's bevel plane;
`geometry/tests/test_chamfer_selected_end_beside_rounded_rim.cpp`, ctest
`geometry.chamfer_selected_end_beside_rounded_rim`, and
`geometry.port.3780`). Where a notch side on the top is about as short as
the bevel is wide, or shorter, the bevels swallow each other there and the
chamfer fails at that corner (not solved; see the patch's section in
`third_party/vcpkg-ports/docs/opencascade-patch-tests.md`).

#### A bevel past a notch's short side to the bevel of the notch's back

A chamfer of a top's rounded rim and of a notch's back, the notch cut
across the rim so that its sides on the top are far shorter than the
bevel is wide (0.32 against 3.2; the sides not selected), builds (OCCT
port patch 3781). The rim's bevel ends at each side's outer vertex, cut
by the notch's wall, and reaches the top past the whole side; the back's
bevel ends at the side's inner vertex, cut by the same wall. The side
goes, the top's edge on the wall's plane runs from the back's bevel to
the rim's, and the wall grows over the step between the two bevels. The
rim's bevel alone in such a notch, without the back's, would need a new
face on the wall's plane facing the other way, which the kernel does not
make: that chamfer is refused (`geometry.port.3781`). The same body at a
fifteenth of the size (a 0.29
notch, a bevel of 0.24 and 0.12) builds with the guide of [A small
chamfer along edges that are not smooth
enough](#a-small-chamfer-along-edges-that-are-not-smooth-enough).

#### A short edge between converging edges consumed by the bevels

A chamfer around a loop of straight edges on a flat face, where a short
edge lies between two edges that converge (a pointed outline whose tip is
cut off by a short edge), builds once the chamfer is wider than that edge
allows: the bevels of the two converging edges meet each other on the
face before the short edge's own bevel reaches it. The two bevels then cut
each other from the face down to the point where all three bevels meet,
and the short edge's bevel is left as a triangle below the face (a tip 1
long between edges at 60 degrees, chamfered more than 0.866 across the
face). The result is the exact construction (the body cut by the planes
of the bevels; OCCT port patch 3939, `geometry.port.3939`).

- A lopsided tip, the chamfer so wide that the bevel of one of the
  converging edges reaches the face only past the other converging edge
  (outside the face where its own edge starts): the bevels meet as above
  (the faces beyond the other edge, cut back by their own bevels there,
  do not cut that bevel); a lopsided tip 1.25 long, chamfered 1.3 to 3
  across the face and half that down (OCCT port patch 3965,
  `geometry.port.3965`).
- Wider still, the bevel of the tip and the bevel of one converging edge
  both leave the face across the other converging edge before they meet
  (their lines on the face cross only outside it): the corner takes both
  lines on to where they cross, and the tip's bevel is consumed as above;
  the lopsided tip chamfered 4 or 6 across the face and half that down
  (OCCT port patch 3983, `geometry.port.3983`).
- Refused: the curved case, where a rounded rim's bevel runs over the
  rounding and the short edge's bevel lies wholly on the rounding and the
  wall beside it, with no line on the face the other bevels meet on (a
  notch's short sides in a rounded cylinder's top, the loop chamfered 12
  across).

#### A chain ending where the face beside its edge narrows to nothing

A small chamfer (0.2 to 0.5 mm, Equal Distance, `tangent_chain: false`)
of two edges along a sloped face: the sloped face (a ramp running up into
a top face) ends beside a wall whose straight part runs tangentially into
a rounding of radius 2. The ramp's side edges there are a line on the
straight wall and an ellipse on the rounding, tangent to each other. The
ellipse reaches the top tangentially, at the point where the rounding
meets the wall beyond it. At that vertex the ramp's face narrows to
nothing, and the edge between the top and the wall beyond continues the
ellipse smoothly. The geometry kernel stops its chain there (the ramp's
face is not tangent to the top across that vertex) and cannot end the
bevel (`Corner_EndAtIntersection`): the bevel there has run over the
ramp's narrowing face onto the top, and no face at that vertex crosses
it.

- `detail::partial_chains` takes a chamfer's chain of selected edges only
  that the kernel ends at a vertex where a face beside its end edge
  narrows to nothing and an edge no set selects continues the end edge
  smoothly. A face narrows to nothing where its two edges at the vertex
  meet tangentially, a cusp. The edge continues smoothly where it meets
  the end edge end to end in the same direction within the tangent
  chain's angle (`EdgeContinuations`) and does not run along the
  vanishing face. Such a chain is `vanishing`, the continuing edge its
  unselected one.
- Its bevel is built by the selected edges alone (`dressed_alone`, with no
  check for a tighter corner): the body is cut in the plane normal to the
  chain at that vertex, the part that holds the selected edges is
  bevelled by the kernel, and the rest is joined to it again. The bevel
  ends flat in that plane, and that face is named
  `<feature>:runout_end(<vertex>)`, as the flat end's
  (`detail::ended_flat`). No face end is tried: past that vertex the faces
  carry the bevel's cross-section on, so it would bevel the next edge. The
  result is taken when it is one valid closed solid that keeps each
  selected edge's bevel and holds no other face of the planes. Where it is
  not built, the chamfer is the kernel's own, and its failure says why.
  The whole tangent chain is not used: it would take in the top's edges
  past the vanishing face too. Fillets do not take this way: their chains
  are never `vanishing`.
- The refusal of a bevel wider than the face beside its edge
  (`overflow_failure`) does not count a selected edge that continues the
  edge smoothly at a vertex as a corner of bevels there: it is the same
  chain. A selected edge meeting it at a cusp counts.
- With Tangent Chain on, the chain runs on over the top's edges. At 0.5
  the kernel cannot build the corner where the three bevels meet at the
  top, and the refusal says why in words.
- **One of the two edges.** A chamfer with `tangent_chain: false` of one
  of the ramp's two side edges: the line runs tangentially into the
  ellipse at a vertex V, and the rounding is an inner corner of the
  walls (past V the wall turns away from the ramp, into the open). The
  kernel's own ends (port patch 3780) stop a chain only where the next
  edge bends round the material, so the line's contour runs on into the
  ellipse and the ellipse's back into the line; the whole chain's endings
  leave tool faces or lose the bevel. `detail::partial_chains` also
  extends a chamfer's chain that runs on (`runs_on`) where its first or
  last edge, selected or not, ends at a vertex where a face beside it
  vanishes and an unselected edge continues it smoothly: that edge is
  added unselected (`added_first`, `added_last`) and the chain is
  `vanishing`. The ways of `over_partial_chains` take the chains as the
  kernel runs them (`detail::without_vanishing_ends`). After the kernel's
  own ends and before the dressup over the whole chain, where every chain
  is so extended or one of selected edges only, the selected edges alone
  are bevelled on the part of the body between the planes normal to the
  chain at their ends where they meet an unselected edge
  (`dressed_alone`): the line's at V, the ellipse's at V and at the top.
  The whole chain comes after it: MitCad's tangent chain runs on past the
  vanishing face over the top's edges, which the kernel's chain does not
  hold, so its result could keep bevels on them. The bevel ends flat in
  each plane (`ended_flat`), those faces named
  `<feature>:runout_end(<vertex>)`. A face end is not tried there: the
  face beyond turns away from the material, so carrying the bevel on would
  groove the body. The result is taken when it is one valid closed solid
  that keeps the selected edge's bevel and holds no other face of the
  planes; else the whole chain follows.
- `dressed_alone` joins the pieces of the body back in any order: a piece
  that touches nothing joined yet waits for the pieces between (two
  planes cut a wedge across the body, which may leave pieces of it apart
  from the dressed part).

Code: `geometry/src/runout_dressup.cpp` (`add_vanishing_chains`,
`extend_where_vanishing`, `without_vanishing_ends`, `vanishing_face`,
`vanishing_continuation`, `dressed_alone`, `ended_flat`),
`geometry/src/dressup.cpp` (`over_partial_chains`),
`geometry/src/cutouts.cpp` (`overflow_failure`).

Tests: `geometry.chamfer_ramp_vanishing_end`
(`geometry/tests/test_chamfer_ramp_vanishing_end.cpp`: the reported
corner rebuilt in its own frame, the two edges chamfered 0.2 and 0.5 with
Tangent Chain off, each giving one valid solid with bevels on those two
edges only and one flat end, the edge along the top beyond kept whole, and
the volume taken equal to the kernel's bevel of the part cut at that
vertex; `test_each_edge_alone`: the line alone and the ellipse alone at
0.2 and 0.5, one valid solid bevelled on that edge only with one and two
flat ends, the volume taken equal to the kernel's bevel of that edge on
the part between the planes); the OCCT lab's case
`4087-ramp-face-vanishing-at-the-chamfer-end` (the kernel's end fails on
the whole body and builds on the part cut at that vertex).

#### A small chamfer along edges that are not smooth enough

A chamfer whose edges run along a rounding's contact on a face (the
tangent edge of a rounded rim of a fitted-spline outline) follows a smooth
guide that the geometry kernel puts through those edges. The guide of a
chamfer keeps within a thousandth of the chamfer's smallest distance of
its edges (0.001 mm for chamfers of 1 mm and more, and for fillets):
smoothing up to 0.001 mm off the edges whatever the size makes a small
bevel's surface uneven and its ends inaccurate (a 0.24 × 0.12 chamfer of
a rim rounded 0.12, past a 0.29 notch whose back is chamfered too, builds
one solid with it). Where the guide meets the next blend, its end is bent
to that blend's direction over the chamfer's smallest distance from the
end: squeezed into a few hundredths of a millimetre, sharper than the
chamfer is wide, the bend would make the chamfer's contact run backwards
there (a plate 1 mm thick whose outline's rim is a tangent chain of arcs
and spline pieces, chamfered 0.263 mm at 45 degrees along that chain on
both faces, builds). OCCT port patch 4140; tests `geometry.port.4140` and
the plate's chamfer in a design of the
import's corpus (`f3d.corpus_designs`).

#### A bevel wider than a rounded corner on its chain

`add_feature` and `edit_feature` of a chamfer (edge sets) whose chain
runs round a rounded corner smaller than the bevel reaches are refused.
On a flat face beside a chained edge between faces meeting convexly, the
bevel's line round a convex arc of radius r (its centre on the face's
side) lies on an arc of radius r − d, d the bevel's reach along that face;
past d = r it crosses itself, and the kernel's bevel would fold over there
into spikes and thin faces. The chain is the selection with its tangent
chain where `tangent_chain` is on, the selected edges alone where it is
off (their run-on is carried on straight or runs out, never round the arc
at the bevel's width). The reach on a face is `distance` for
`equal_distance`; for `two_distances` `distance1` on the face it is
measured on (the reference face, carried along the chain as the kernel
takes it) and `distance2` on the other; for `distance_angle` `distance`
and `distance · tan(angle)`. The error, before anything is built:

`chamfer failed; the chamfer is wider than the rounded corner its edges
run round and would cross itself there; at most 2 mm fits` (with
`as Distance` or `as Distance 2`, or `as Distance at this angle`, for the
other types), the value the largest of that set's value that fits, rounded
down to a thousandth of a millimetre and given in the design's length
unit (`at most 0.07874 in fits`); a distance equal to the radius fits. The
places: the edge and the rounded corner's face (the edge's other face);
the detail names them, the flat face, the reach and the radius.

Not refused so: chamfers whose distances fit every arc on their chain,
vertex chamfers, the sheet-metal corner chamfers, chamfers of concave
edges (mitred at such a corner), non-planar faces
beside the chain, and fillets: a fillet's rolling ball walks round a
corner rounded more tightly than its radius (port patch 0250).

Code: `detail::crossing_bend` and `detail::inward_bend_radius` in
`geometry/src/dressup_crossing.cpp`; `refuse_crossing_bevel` and
`measured_along` in `geometry/src/dressup.cpp` (called first by the
outermost `chamfer()`); `fits_in_unit` in
`core/model/src/features/chamfer.rs`.
Tests: `geometry.chamfer_wider_than_rounded_corner`,
`cli.chamfer_crossing_reported` (the reported design, under
`MITCAD_MITCAD_REPORTED`) and
`the_distance_that_fits_is_named_in_the_designs_unit` in
`core/model/src/features/chamfer.rs`.

### sheet_corner_round

```json
{"type": "sheet_corner_round", "body": "F3.b0",
 "corners": [{"panel": {"feature": "F3", "slot": 0},
   "incoming": {"type": "sketch", "sketch": "F2", "segment": "c1[c4,c2]"},
   "outgoing": {"type": "sketch", "sketch": "F2", "segment": "c2[c1,c3]"}}],
 "radius": 2}
```

Rounds corners of a sheet's developed outline through its thickness (the
Corner Round command): the corners are those of `sheet_corner_chamfer`,
with `radius` (a slot) instead of `distances`. Incoming and outgoing
follow the directed material contour and meet at one vertex; optional
`incoming_piece`/`outgoing_piece` disambiguate source pieces; saved
`corner_slots` keep removed selections as tombstones. The corners'
common rules (a corner beside a bend, corners that take a whole boundary,
convex and concave corners, the refusals) are the sheet-metal
reference's, in the section that holds `sheet_corner_chamfer` ([Folded
sheet features](sheet-metal.md#sheet_flange)). The thickness edge
each corner lies on: the `sheet_corner_edges` query.

- A round's corner lies between two straight boundaries, or between a
  straight side and an arc of a circle (a round notch meeting a panel's
  straight end): the round's circle is tangent to the straight side
  within it and to the arc's circle within the arc, in the smaller angle
  the two leave the corner at (outside the arc's circle where the
  material lies outside it, inside where it lies inside). Refused where no
  single such circle fits (`sheet corner exceeds its adjacent material
  boundaries`). A chamfer needs two straight sides.
- A corner may take a whole adjacent boundary, to its far vertex; a longer
  one is refused, unless the contour continues on an arc beyond it: then
  a round takes that side whole and is tangent to the arc.
- An ordinary Fillet of constant radii on a sheet's thickness edges at
  panel corners rounds them as this feature does ([Sheet corners away from
  bends](#sheet-corners-away-from-bends)).

### What roundings and bevels share

The rules below hold for both [fillet](#fillet) and [chamfer](#chamfer):
"dressup" means either, a rounding a fillet's, a bevel a chamfer's. Where
a rule names one of them alone, the other does not take it.

#### Tangent chains of the dressups

With `tangent_chain` (default true) the edges that continue an edge
smoothly are rounded or bevelled too: every edge that meets an edge of the
set end to end in the same direction (within 0.01 rad) and lies between
two faces at an angle, convex where the edge is convex and concave where
it is concave (a dressup vanishes where a concave edge runs on into a
convex one), and so on from those (MitCad's own chain: constant and chord
length sets and chamfers; variable, asymmetric, weighted and G2 sets keep
the kernel's chain), besides the edges the kernel follows itself where
the faces at a vertex go on tangentially. The `tangent_chains` query
gives the same chains ([Tangent chains](core.md#tangent-chains)).

- The kernel stops where a third sharp edge meets the vertex (a ring that
  two chamfers split into two arcs); MitCad's chain does not. Where the
  kernel cannot build MitCad's chain, the set takes the kernel's chain
  alone, with a remark, not a warning, only where the result leaves edges
  of MitCad's chain sharp (`The fillet's tangent chain stops where other
  sharp edges meet: 2 edges that continue it are left sharp.`, the edges
  its places; the chamfer's `The chamfer's …` the same): the panel points
  it out as information while it is open, and nothing marks the feature
  once it is accepted.
- MitCad's chain does not turn through a fading crease between two edges
  where the faces of one meet at the vertex at less than a quarter of the
  angle the other's faces meet at, either way round, so a chain grown from
  the flat crease does not take the edge on either
  (`EdgeContinuations::across_fading_crease`,
  `geometry/src/face_select.cpp`; a block's underside meeting the bottom
  at 2 degrees at the end of a rounding stays sharp). This holds for the
  `tangent_chains` query too.
- The kernel chain of a fillet or a chamfer also stops where its edges
  turn (by 0.01 rad or more) although the faces go on tangentially across
  a shallow crease there (a wall drafted by a few degrees above a vertical
  one), unless the next edge is dressed too (OCCT port patches 0180 and
  0531): a rounding ends at that vertex, cut by the face beyond the
  crease, where the crease is concave (at a convex crease that end is not
  built and the fillet fails). A rounding of a concave edge (a wall's
  foot) does not stop there where part of the face beyond lies inside the
  material beside the edge's face (a convex crease, or a concave one whose
  face curves back: a fin's wall meeting its tip's arc at 1.76 degrees):
  that face crosses no rounding there, so the chain runs on into the next
  edge and the rounding rolls over the crease onto the face beyond (port
  patch 2768); a chamfer's analytic blend (a cone along an arc) runs on
  past the vertex, cut by the face beyond the crease, up to where its other
  contact reaches that face. Elsewhere the kernel follows its own chains,
  and edges the kernel chains beyond MitCad's chain stay dressed.
- An edge between tangent faces (no dressup rounds it) is in no chain.

#### The selected edges alone

Without `tangent_chain`, only the selected edges are rounded or bevelled,
also where the kernel's chain runs on into an edge no set selects (a
straight edge into a rounded corner).

A fillet and a chamfer first ask the kernel for exactly the selected edges
(OCCT port patches 2972 and 3780): its chain stops at their ends, and the
dressup ends there against the face beyond the vertex, cut by it as below;
this is taken when it gives one closed solid that dresses every selected
edge and no other, also for variable and spline sets (asymmetric and G2
sets, built from a chamfer, do not stop so) and for roundings about as
small as the geometry's tolerances (0.000025 beside a bevel of 0.00002,
1 m from the origin; `geometry/tests/test_fillet_selected_end_in_chain.cpp`).
The chamfer's case: [A chamfer without a tangent chain ending beside a
rounded rim](#a-chamfer-without-a-tangent-chain-ending-beside-a-rounded-rim).
Otherwise the dressup is built over the kernel's whole chain and kept over
the selected edges. Where a selected edge meets the next edge, the dressup
then ends in the first of these ways that builds, and a way whose booleans
lose a selected edge's dressup (one as small as the tolerances merged
away) is not taken (a fillet between two round faces that an earlier
rounding rises before runs on up it first: [A rounding past a round face into
a plane](#a-rounding-past-a-round-face-into-a-plane)):

- against the face beyond the vertex: the rounding's or bevel's
  cross-section at the vertex, as built there, is carried straight on
  past it and takes away the material inside it until it leaves the body
  through the faces beyond (the corner's rounding), where it ends in a
  sharp edge; the edges beyond stay as they are. This is the end where
  those faces turn away from the dressup (a rounded corner of a block,
  convex edges); where they turn towards it (a slot's rounded end) the
  cross-section carried on would cut a groove into the body, and the next
  way is taken. Its face is `<feature>:face_end(<edge>)` (the selected edge
  it continues); where it lies on the dressup's own surface (a rounding's
  cylinder, a bevel's plane, along a straight edge between planes) it is
  one face with the dressup's, which holds both names.
- running out over the next edge: in each section its profile (the
  bevel's line, the rounding's arc) lies closer to the edge by a depth
  that grows linearly with the length along it, from the full section at
  the vertex to nothing just before the edge's far vertex (2 % of its
  length); the edges beyond stay sharp. Not where the next edge is
  shorter than the dressup is wide. Its face is `<feature>:runout(<edge>)`
  (the edge it runs over).
- flat at the vertex, in the plane normal to the edge there. Its face is
  `<feature>:runout_end(<vertex>)`.

The other faces keep the dressup's names. Round an arc of the chain whose
radius is about the dressup's own size or less (a 2 mm rounding into a
corner rounded with 2 mm), the material is kept in a sector about the
arc's axis instead of a tube round it, which would fold over itself
there; the run-out is not built over such an arc.

Where the chain runs on round corners tighter than the dressup reaches (a
bevel 16 wide along a straight edge whose chain runs on round corners
rounded with 3), neither the dressup over the whole chain (where the
kernel builds it, it folds over through their axes and cuts too deep, or
no ending builds on it) nor a fillet's kernel's own ends (cut by the one
face beyond the vertex while the rounding leaves the body through the
faces past it too) can follow them, so first the selected edges are
dressed alone: on the part of the body between the planes normal to the
chain where they meet the unselected edges (the kernel's chain ends
there), at their full size, that part joined to the rest of the body
again, and the dressup is then carried on past those vertices against the
faces beyond as above; a bevel's plane, a rounding's cylinder runs on
until it leaves the body, also through the straight faces past the
rounded corners. At an isolated circular edge the dressup's end profile
rotates about the edge's axis, continuing the bevel or rounding around
the arc. Convex chains only, and only where every selected edge lies on
such a chain, a corner past them bends more tightly than the dressup
reaches (its largest contact distance) and none of them does: this is
checked by geometry first, so that a dressup whose chain has no such
corner (the `.f3d` import's candidate definitions among them) pays
nothing for it; a fillet's part is rounded by the kernel's one plain try.
Where that is not built, the whole chain follows
(`geometry.chamfer_past_rounded_corners`). Constant and chord length
fillets and every chamfer do this. A variable fillet whose radius is above
zero at both ends, and that the kernel's own end does not build, is rounded
alone on that part of the body too, with its own law from end to end, also
without a tighter corner, and ends flat in the plane at the vertex with the
radius it has there (the face `<feature>:runout_end(<vertex>)`):
over the whole chain its law would be another one. Convex chains only, one
chain for each set. Where that is not built, and for other variable,
asymmetric, spline and curvature continuous (G2) fillets that the kernel's
own end does not build, the fillet is refused there, in words ("… need Tangent Chain on where a selected
edge continues smoothly into an edge not selected"; a variable one: "… a
variable fillet can end only with a radius of 0: give that end a radius
of 0 …", [A variable radius that tapers to zero at its
ends](#a-variable-radius-that-tapers-to-zero-at-its-ends)), as is a set
where no way builds ("… could neither end against the face beyond it,
run out over that edge nor end flat at it"). A chamfer's chain that ends
where a face beside it narrows to nothing has a way of its own ([A chain
ending where the face beside its edge narrows to
nothing](#a-chain-ending-where-the-face-beside-its-edge-narrows-to-nothing)).

#### The kernel's second tries

When OCCT's own rounding fails at the size asked, it is built again,
before any of the other ways, on the body with the pieces of its edges
merged (a whole circle in two arcs, a line in pieces between the same two
faces; the new faces carry the names of every piece), then with tighter
tolerances of OCCT's fillet (knife edges, where the faces' normals are
opposite; an edge of the fillet's own selection shorter than 0.001, or
such an edge, not selected, that meets a selected edge at one of its
vertices: [Selected edges shorter than
0.001](#selected-edges-shorter-than-0001)), then with
the faces of one surface that meet along an edge at the selected edges'
vertices joined as well (a rounding's end cut by one face, not by the two
halves of a pillar's full-rounded end). A result OCCT's checker rejects
only where the input body already was invalid, on faces the dressup
neither changed nor touches, is taken as it is (stored bodies of imported
designs are at times invalid in places); other invalid results are
healed, never those of a second try. A failed bevel is built again the
same way.

#### Rings

OCCT's roundings and bevels stop where they would run over the edge of a
neighbouring face (the rim of a hole closer to a side than its radius).
When OCCT fails and every selected edge is a whole circle between two
faces of revolution about its axis with straight sections (planes square
to the axis, cylinders, cones), the cross-section turned about the axis is
cut from the body (convex edges) or joined to it (concave), running over
what it meets; constant radius and chord length sets, and chamfers of
every size (`geometry/src/ring_dressup.cpp`). How it was built is no
warning: the ring's result is checked, and a rounding that meets a face it
runs onto (not one of its edge's two) at more than 30°, leaving an edge
there (`The fillet runs onto a face beside it and leaves an edge there, 53
degrees between the faces.`), or a ring that cuts such a face down to a
sliver (under a hundredth of the size across) warns, its places the made
face, that face and the edge or the sliver ([Notices](core.md#notices)). A
rim's rounding that runs 0.65 mm onto the rounded face beside the flat
face it rounds, smooth there, has no warning.

#### Edge overflow

A dressup wider than a face next to its edge (its contact on that face
running past the face's far edge) goes on past that edge at its full size.

- Roundings (OCCT's fillet as patched in the port): a rounding wider than
  a face next to its edge along the whole edge runs onto the face beyond
  that face's far edge, or, where it cannot touch that face, rolls on the
  far edge; the narrow face vanishes (also all round a closed edge). It
  runs over several narrow faces in a row (a strip and a sliver beyond
  it) and over narrow faces on both sides of the edge, as long as the
  ball touching the faces it reaches clears those it passes; otherwise it
  rolls on the last edge before a face it cannot touch. Two roundings of
  the edges of a face narrower than both (their contacts on it cross) are
  one rounding over that face, from the face beyond one edge to the face
  beyond the other. Where a rounding is wider only along part of the
  edge, OCCT's rounding rolls on the far edge where its contact reaches
  it, and near an end of the edge it is cut by the face beyond. Where
  OCCT's fillet fails, the rounding takes the bevel's path below ([Narrow
  faces taken away](#narrow-faces-taken-away)).
- Bevels: the bevel is cut by the faces beyond: the face beyond cuts it
  where the bevel meets it (a face falling away from the narrow face, or
  a slope it runs into); where it cannot meet that face (a wall rising
  past the narrow face's far edge, on any of the narrow face types
  below), the bevel is cut at the far edge, the wall's faces continued
  down to it along their own surfaces (a plane or cylinder as itself, a
  B-spline flank to its bounds and extrapolated past them), and where the
  bevel comes out of a thin wall again near the far edge it cuts through
  the wall ([A bevel across a whole strip above a
  rim](#a-bevel-across-a-whole-strip-above-a-rim)). The narrow face
  vanishes where the bevel is wider than it and stays, narrower, where it
  is not: along part of an edge or all of it, on one or both sides, round
  a closed edge, over several narrow faces in a row, any surface beyond (a
  thread's B-spline flanks); the narrow face itself a plane, cylinder,
  cone, sphere or torus. All sizes, `flip` and `reference_face` as
  elsewhere, and the corner types: the bevel is built on the body with
  the narrow faces continued past their far edges (the space beyond
  filled, a wall there taken away), and that space is cut out again and
  the walls are put back (geometry/src/cutouts.hpp). The bevel's faces are
  `<chamfer>:chamfer(<edge>)`, the pieces of the narrow face left keep its
  name, a wall's face continued down the wall's. A bevel is never built
  smaller than asked (no 0.1 % smaller retry where a face beside the edges
  is narrower than the bevel).
- A narrow face that is a B-spline surface (an imported body's, a sweep's,
  a body converted to B-splines) is continued as the plane, cylinder,
  cone, sphere or torus it is within 1e-4; round a closed chain each
  narrow face then looks for the material past it only within its own
  part of the chain (between the planes that part it from the next faces
  at the chain's corners), and that material is put back whole, the faces
  beyond grown out to meet the dressup. A narrow face of free form cannot
  be continued: the error then adds `: the face beside its edge is a
  free-form surface, which cannot be continued past its far edge`. It
  says so only where the face it names is free-form; where that face is
  a plane or another analytic surface (another face beside the edges, a
  rounding, being the free-form one), a face that narrows to nothing
  where the chain goes on past it gets `: the face beside its edge
  narrows to nothing where the chain goes on past it; rounding that
  face's far edges in the same fillet too can build it` (`beveling` and
  `chamfer` for a chamfer), and another such face no cause.
- A narrow face that narrows to nothing at a vertex from which the chain
  goes straight on along another face's edge that lies on the narrow
  face's surface (a pocket's wall ending
  where a slanted floor crosses the top, the boss's wall below the same
  edge line going on past the crossing) is continued past its far edge
  only on its own side of the plane square to its edge at that vertex,
  so that the space past it does not run on along the next edge. The
  roundings of the two edges, one adding material along the concave edge
  and one taking it away along the convex edge, both end on that plane;
  the faces beyond (the top both narrow faces end at) then cut them back
  where the narrow faces are put back. What is left of that plane is the
  dressup's own face, `F<n>:corner(<vertex>)`, not a piece of a face beside
  it, so that a later fillet of the top's rim ends on it.
- The rims of the same two walls with a curved top, rounded in one fillet,
  meet at the crossing at an angle: the pocket's rounding takes material
  away above the floor, the boss's adds material below it. Both end on the
  floor's plane, which grows out to both and meets the top between them.
  A later fillet of the floor's own edges ends at the tip the floor narrows
  to between the two, also where that tip is shorter than its rounding is
  wide: the pocket's rounding, continued past the tip, cuts it.
  The floor's convex and concave edges can be rounded in either order, each
  in its own fillet. Where the concave ones come first, the convex ones'
  rounding ends where it meets the pocket's rounding of the same radius.
  They can also be rounded in one fillet: whichever is listed first, the
  convex ones are rounded first and the concave ones' rounding ends on
  theirs.
- Where an overflowing bevel meets other bevels at a vertex, the corner
  is built as without the overflow on the body continued past each edge's
  narrow faces on its own; where the corner type cannot build it there,
  the error adds the corner's failure and the other corner types that
  build it, `…; past the narrow face the corner fails: …; the corner type
  chamfer or miter builds it` ([The other corner types in a refusal's
  words](#the-other-corner-types-in-a-refusals-words)).

#### Narrow faces taken away

A dressup that takes a narrow face away where OCCT's own build fails at
the exact size or leaves the body open: where a face beside the edges is
narrower than the dressup reaches along it (a rounding's contact,
r tan(a / 2) from the edge; a bevel's distance on that face), it is built
by one path past narrow faces for both: at its full size on the picked
edges, measured from them, on the body with the narrow faces continued
along their own surfaces past their far edges; the faces beyond grow out
(or are cut back) along their own surfaces to meet the dressup's
boundary, and the narrow face is gone, for convex and concave edges,
planar and curved narrow faces. A strip narrower than 0.1 % of the
rounding left of the narrow face is taken away with it.

- A face exactly as wide as the rounding reaches (or up to 0.1 % wider),
  where OCCT's fillet fails at that size, takes this path too: a rounding
  as large as the side face below its edge is high ends on the face's far
  edge and takes the face away at its size, with no information, rather
  than 0.1 % smaller with a sliver of the face left
  (`geometry.suite.dressup_takes_face`'s stepped block,
  `cli.fillet_exact_reported`). Where two chains along one narrow face end
  on one plane from opposite sides (the front's and the step's upright
  edges of a stepped block), the material past the face's far edge is
  looked for near each chain on its own ends' side of that plane. Where a
  chain ends on the far edge of the face it takes away (the face at its
  end being the face beyond: a rounding of every edge round a side face
  but its bottom and back edges, the front's upright edge ending on the
  bottom's edge), the space past that far edge is filled too, on the
  face's side of the ending edge's other face, so that the rounding runs
  on past the end there and is cut by the face beyond.
- Beside a concave edge the faces beyond end where they ended before, also
  where they run into the edge's other face tangentially (a boss's foot
  under an arm whose side walls end at the boss): nothing of the rounding or
  the bevel stays past that end, between the wall's surface continued and
  the boss. Where that space cannot be cleared, the dressup is refused
  (`geometry.fillet_foot_past_arm_end`).
- A narrow face beside a concave edge whose far edges all go on
  tangentially into convex faces beyond (a step's riser running into a
  round face) is not continued along its own surface: the ball takes it
  away and rolls on over the faces beyond, touching them and the edge's
  other face (the narrow face's surface continued would hold the ball and
  leave the rounding hanging beside the round face as a sheet). It is
  built on the body with the narrow face replaced by the faces beyond
  continued along their own surfaces up to the other face, the rounding of
  that new edge at the full size named after the picked edge; it is taken
  where the whole input lies within it (the narrow face consumed all
  along). Where that build fails, the path above follows. The same holds
  where the faces beyond bend away from the material (a handle's hole
  whose straight side meets its round end of radius 9 through a straight
  stretch 0.104 mm wide, the corner beside the stretch rounded with 3 mm):
  continued past the far edges they run out of the material, so the space
  between the narrow face, the faces beyond continued and the other face's
  surface (between the walls at the strip's ends) is filled instead of
  material taken away, and the rounding of the new edge covers it
  (`geometry.fillet_narrow_face_hole_wall`; the reported design, 38.452
  mm3 added, `cli.fillet_exact_reported`). Where that build fails, the
  ways above follow.
- Likewise a narrow face beside a convex edge whose far edges across it
  (those wholly within the rounding's reach) go on concavely into one face
  rising beyond it (a ledge 1 mm wide before a spike's foot): the ball
  takes the ledge away and touches the edge's other face and the face
  beyond. It is built on the body with the ledge taken away there and the
  face beyond continued down along its own surface to the other face, the
  rounding of that new edge at the full size named after the picked edge;
  it is taken where it lies within the input (with the ledge's plane
  holding the ball, the face beyond grown down to meet the rounding would
  bury it: a sharp edge or a step; `geometry.fillet_ledge_rising_face`).
  Where that build fails, the path above follows. A reported design's
  rounding of 1.5 round a pocket's rim, its chain carried past a
  triangular face's narrow end and down a sharp upright corner whose
  bottom edge is picked too, builds one closed solid with a corner patch
  there (`cli.fillet_rim_corner_reported`).
- The material such a rounding adds under the edge's other face ends
  where that face does, at the walls on its other edges (the end faces, a
  cut face, an earlier rounding of a corner) continued down past it:
  where an earlier fillet rounded a corner of that face so far that the
  rounding's contact runs off the face onto the earlier rounding, the lip
  the kernel leaves standing out past the earlier rounding (the rounding
  ended on the end face's plane alone, a step at its foot) is cut away,
  the earlier rounding's face continued down to meet the new rounding, so
  that both fillet orders give one body. Where a wall the lip touches does
  not stand at right angles to the face, the fillet fails in words instead
  of leaving the lip. In the other order the earlier fillet is the later
  one: its rounding of the corner ends on the face, which does not reach
  across it there (the concave rounding runs into the face tangentially),
  so it is ended on the face's plane with the material past the plane
  taken off and put back (the chain ending against a plane, below). Where
  the chain's edge stands at right angles to the plane and the end face
  goes on tangentially into a face beyond near the end, the material is
  put back less the region the rounding took away continued past the
  plane: the rounding's walls run on down through the concave rounding's
  material, the same body as the first order. A shelf standing across the
  end face past it is put back whole.
- Chain ends against a plane: where the kernel cannot end a dressup at a
  chain's end because the one face there beside the edge's own two is a
  plane that does not reach across the dressup (a band standing out from
  a bore's wall, flush with the collar's end face, the bore's rim bevelled
  or rounded from one end wall of the band to the other; at any size),
  the dressup ends on that plane, the end wall grown out along it to meet
  it, as on a plane that does reach across: the material past the plane
  near the end (within a box of 1.5, 2.2 or 3 times the dressup's reach)
  is taken off, the dressup built on that body (the narrow-face path
  included) and the material put back, the faces of one surface joined,
  the dressup's faces named after the input's edges. The same holds on the
  body with the narrow faces continued. A bevel of convex edges that the
  kernel builds larger than its body (folded out) gives way to these tries
  first, and stands with its warning ([Checks of the
  result](#checks-of-the-result)) only where none builds.
  `geometry.suite.dressup_takes_face` (a tube with a shelf in its bore).
  The same end serves a sheet's rim at a
  bend line ([A sheet rim ending at a bend
  line](#a-sheet-rim-ending-at-a-bend-line)) and an edge ending on a lower
  rim ([A curved edge ending on a lower
  rim](#a-curved-edge-ending-on-a-lower-rim)).
- A chain that ends against a dome's spherical face, the face's material
  inside the sphere and the edge leaving it, is ended on the sphere the
  same way, the ball near the end taken off and put back: on three
  overlapping domed rods joined, the valley between two (its straight
  edge and the arc between their domes) rounded with 3, Tangent Chain off,
  runs into the third dome where the three meet, its section crossing the
  other valleys before that point; it ends on the third dome, which stays
  whole: the body the same rounding on two of the rods gives with the
  third joined after (`geometry.fillet_valley_into_dome`; the kernel's
  rounding there runs on past
  the point, an open shell).
- The same holds where no face beside the edges is narrower than the
  rounding: an overhang's bottom front edge rounded from the end face of
  the block below it, where an earlier rounding of the ledge's edge on the
  same line ends, the end face reaching up the overhang's front face only
  to that rounding's top edge and not at all behind it. The rounding ends
  flat on the end face's plane at its exact size, that face grown up
  behind the front face to meet it, the earlier rounding's faces and names
  unchanged (`geometry.fillet_overhang_end_plane`). This is tried after
  the exact size fails and before the 0.1 % smaller retry.
- Any way of building a dressup that leaves a closed body open (the
  kernel's own, the narrow faces continued, the rings, groups apart, a
  sliver taken away after the smaller retry) counts as a failed try, so
  that the next way runs; `the fillet would leave the body open` is
  reported only where none builds.
- Where it cannot be built so (the faces beyond do not meet it, or grown
  out they would cover all of the dressup: it reaches past them too), the
  error says so in words after the kernel's own, never that the result is
  not a closed solid: `…; the fillet is wider than the face beside its
  edge and would take that face away, but cannot meet the face beyond it`
  (`the chamfer is wider …`), the edge, the narrow face and the faces
  beyond as its places, their names in the `detail` (`the fillet of edge
  E{…} is wider than face F…, which it would take away, and cannot meet
  face F… beyond it`). Where the edge's corner meets other picked edges,
  the words go on with the corner in the command's words: `at its corner
  with the roundings of 2 more edges` (`the rounding of 1 more edge`) in
  Fillet, `the bevels of …` in Chamfer (`overflow_failure` in
  `geometry/src/cutouts.cpp`). A result OCCT's fillet leaves open is a
  failure of its try in every case (the other tries follow);
  `geometry.dressup_consumes_face`. Where the kernel's own error already
  says what failed in words of its own (`no ball of the radius touches
  both faces`), the person reads the words above after its opening clause
  (`fillet failed; the fillet is wider …`) and the kernel's message moves
  to the `detail`; chamfers likewise. Where the kernel's error is that a
  dressup inside (a whole chain's, a part's) would leave the body open,
  the person reads the words above alone, and `the fillet would leave the
  body open: the geometry kernel's result is not a closed solid` moves to
  the `detail`. Where the kernel's own refusal is that a convex and a
  concave dressup meet in a sharp corner of the face between them, that
  stays the refusal after the ways past narrow faces fail ([Convex and
  concave dressups at a corner](#convex-and-concave-dressups-at-a-corner)).
- Where every way above fails for a constant rolling-ball rounding of
  straight edges between two planes whose chain ends at a vertex against
  a plane face that the rounding's section meets only past where a face
  beside the edge has ended (a cap's edge along a side rounded with 6
  after a bevel 16 by 8 across the cap's other end; the rounding's contact
  on the side meets the bevel 13 mm past the edge's end, the side ends
  after 5, where a corner rounded with 3 begins), it is built as its
  section swept straight on until it leaves the body: the body cut in the
  plane normal to the edge a tenth of the radius before the section first
  meets the end face, the part before it rounded by the kernel's one plain
  try (ending flat there), joined to the rest again, and the section,
  exactly as the kernel built it, carried straight on past the plane, the
  material inside it that joins the section taken away
  (`geometry.chamfer_past_rounded_corners`). Its face past the plane is
  `<feature>:face_end(<edge>)`, one face with the rounding's on its
  cylinder. This is checked by geometry first (one or two selected edges,
  each with such an end, the end face slanting across the section: one
  contact meets it at the edge's end or before) and tried only by the
  outermost fillet, once, after the other ways failed (not again in each
  inner try), so that other roundings (the `.f3d` import's candidate
  definitions among them) fail quickly.

#### Narrow faces across the face, and chains that overlap

A face beside the edges counts as narrow (for the path past narrow faces
and its failure in words) only where the dressup reaches its far edge
across the face, the middle of the way from the edge to the far edge
inside the face, not through the body or across a hole of the face (a
plate's edge with a 2 mm wall's other side lies 2 from the wall's foot,
across the wall: the plate is no narrow face for a rounding of 3 at the
foot); in the failure's words a far edge that meets the edge where the
face ends in a point there counts as in the path, not one with the
chain's next face. A fin's top edges rounded with 0.5 along its outer and
inner sides, two chains running round the top, are built together by the
kernel (OCCT port patch 1710, which judges them by the right edges;
`cli.f3d_edit_reported`). Two chains of a rounding that OCCT's fillet
finds overlapping on a face between them, sharing no vertex, are built
one after the other, the later one's ball rolling on the first one's
faces where they meet. The fin's foot rounded with 3, higher than the
arms' flat outer sides, is the kernel's own: it runs the rounding on over
those sides' planes and the fin's top cuts it and grows out to meet it
(OCCT port patch 1700).

#### Past the flat faces at an edge's ends

A body rounded all round keeps a flat face at the end of an edge where its
roundings leave one (a reported design: the flat face at each end of the
back's bottom edge, 5 from it along the bottom and the back and 2.89
along the diagonal), ending in a rounding tangent to it. A dressup of
such an edge wider than that face runs out of it, where the kernel ends
it on the face at its edge's end.

- Roundings: where the rounding's end crosses the end face's tangent edge
  twice (a rounding of 6 there: the end face kept as a lens between that
  edge and the rounding's end), port patch 2229 takes the other crossing
  the second time, so the lens stays. At exactly 10, the width of the
  bottom and the back, the rounding touches each at one point, where the
  face's half-circle edge reaches farthest from the edge, and takes both
  away whole; port patch 2229 takes such a touch on both faces as the
  rounding's place there and cuts its ends by the faces beyond from that
  point: built at its size, one rounding face, no warning or information,
  no face under 0.01 mm2. A touch at a vertex of the face (the face's edge
  in two pieces there) is not taken so: it fails, or is built smaller.
- Bevels of a straight convex edge between two planes that ends at both
  vertices on such a face, whose section (the bevel's triangle, projected
  along the edge onto the end face's plane) runs out of that face with no
  material past its plane: where the bevel's cap on the end face leaves it
  across the edge of the rounding beyond and comes back (between about
  4.09 and 5 there), the kernel cuts the cap by that rounding between the
  two crossings (port patch 2229): one bevel face, the end face kept in its
  two corner pieces. At 5 the cap runs from one end of that edge to the
  other, wholly outside the end face: it is cut by the rounding alone and
  the end face goes (the same patch). Wider, the bevel's contacts leave
  the bottom and the back onto the half balls before the edge's ends and
  its end is cut by the balls and the rounding between them, each ball's
  cut trimmed on its circle from the lower end to the higher (the same
  patch). At exactly 10 the bevel touches the bottom and the back at one
  point each and takes both away whole, built at its size with one bevel
  face.
- Where every selected edge is straight and convex between two planes,
  ends at both vertices on one planar face (one selected edge there) whose
  other edges are all tangent to the faces beyond, the dressup's section
  (the corner it takes away, projected along the edge onto the end face's
  plane) runs out of that face at an end with no material past the plane,
  and the dressup's contact lies past both faces beside such an edge (it
  touches neither), it is refused in words before the kernel, never built
  smaller: `fillet failed; the rounding is wider than the body at its edge
  and touches neither face beside it: the largest radius that fits is
  10.000 mm` (`chamfer failed; the bevel is wider than the body at its
  edge and touches neither face beside it: the largest distance that fits
  is 10.000 mm`), the edge as its place, the `detail` naming it; the size
  said is the largest whose contact still touches both faces, in
  thousandths of a mm, down. `geometry.suite.dressup_takes_face`,
  `cli.fillet_exact_reported`.

#### Pieces left of a face the dressup takes away

A face of the result that is a new piece of one of the input's faces (its
name the input face's with a piece's `#k`), between two or more faces the
dressup made, smaller than the dressup's reach squared and wholly within
that reach of the chain's edges (a triangle of the old end face left at
each corner of a chain over rounded corners, between the neighbouring
bevels) is removed: where the faces round it are planes, cylinders,
cones, spheres or tori, they are extended to meet; elsewhere (beside a
rounding's faces), or where that fails, the dressup's faces beside the
piece are cut back a little past it and the piece with their near parts
is replaced by one smooth patch, tangent to the dressup's faces round it
and, for a fillet, to the faces it rounds (a face
`<feature>:corner(<vertex>)`, named after the input's vertex where the
dressed edges beside it meet, the nearest such; the other faces keep
their names). Where neither gives one valid solid of nearly the same
volume the result keeps the pieces with a warning, `the chamfer leaves 8
small pieces of a face it takes away, which could not be removed: check
the result`, the pieces as its places; `geometry.dressup_blend_remnants`.

#### Checks of the result

A suspect result is a warning, never a refusal: where the geometry kernel
builds a corner that folds back on itself or ends in a spike and its
checker accepts it, the faces the dressup made (`<fillet>:…`) are looked
at, at a bounded number of points each (geometry/src/dressup_check.hpp).

- Where every selected edge is convex (concave), a made face that reaches
  out of (into) the input body farther than 3 % of the largest size and
  its tolerances (those counted up to 5 % of the size; a corner patch
  beside three or more dressup faces, up to 25 %) gives the feature the
  warning `The corner of the fillet reaches 0.035 mm out of the body,
  where a fillet of convex edges only takes material away: it folds back
  on itself or ends in a spike there (and on 1 more face). Check the
  result.` (`The fillet` for a rounding's face), its places the face and
  the deepest point ([Notices](core.md#notices)); mixed selections are not
  looked at. The same holds for chamfers (`The corner of the chamfer`,
  `The chamfer`). (A three-fillet corner whose patch differs from the
  faces beside it by 0.057 mm on a radius of 3, 1.9 %, which no one can
  see, does not warn; the smallest folded corner found was 4.7 %.)
- Of concave edges also: a made face of an edge hanging out past the
  body's original extent (a point of it over neither of the edge's faces
  nor a face that continues one of them smoothly, the rounding of its far
  edge where a tangent chain runs on: no input face on a short ray to its
  foot on such a face's surface), `The chamfer hangs 1.8 mm past the edge
  of the face beside it, where a chamfer of concave edges only fills the
  corner between its faces.`, its places the made face, the face beside it
  and the farthest point, and a face of the result on the surface of the
  input's face it is named after but facing the other way, `A face beside
  the chamfer is turned over on its surface (it faces into the body),
  where the chamfer hangs out past it.`; several findings are joined in
  one warning.
- Not counted: a point past a convex edge of such a face where the
  rounding meets the rounding of another of the edges in a mitre (three
  foot edges of a block on a plate rounded, two meeting the block's
  vertical corners, each end's rounding runs on past the corner to the
  mitre that continues the corner's edge down to the plate, filling the
  corner outside it): a point whose foot on the face lies no farther from
  such an edge (from a vertex of the rounded edge, its other face holding
  another rounded edge from that vertex) than from the face
  (`geometry.fillet_foot_mitre`). Nor a point past the face's edge at an
  end of the rounded edge where the chain runs on into the next edge
  there: a point over both faces of that next edge (an edge of the rounded
  edge's other face from that end, not convex, whose other face meets the
  face along an edge from the same end) fills that edge's corner. A fin's
  wall root on a concave hub, rounded with 1.5875, runs on past the 1.76°
  crease between the wall and the fin's tip along the tip's root (port
  patch 2768) with no warning (`cli.fillet_exact_reported`). Nor a point whose foot lies past the
  face's edge at an end of the rounded edge while the point lies under the
  face at that end as the kernel grew it (the face across that edge, or
  one continuing it smoothly at the vertex): a dressup's end follows the
  skin the kernel grows sideways over it ([Ends on smoothly joined swept
  faces](#ends-on-smoothly-joined-swept-faces)). A trimmed surface is
  projected onto as a whole, because the grown end can lie past the trim
  (a skin swept along an arc is a trimmed torus). A dressup hanging past
  any other edge of the face, or over the grown face, is reported.
- A fillet or chamfer of whole circles built as rings gets no warning for
  that ([Rings](#rings)).
- A dressup whose result is not a valid solid fails, its error naming
  where the fault lies: `fillet produced an invalid shape (wire:
  BRepCheck_SelfIntersectingWire); the fault lies in the corner of the
  fillet at V{…}` (the first made face the checker rejects, with how many
  more; nothing added where none is; the corner without the word
  "vertex", which the `.f3d` import reads as a failure more edges may
  mend). Its error notice says it without the name (`… the fault lies in
  the corner of the fillet at a vertex`), the vertex its place
  ([Notices](core.md#notices)). What the checker found is said in words:
  `fillet produced an invalid shape: the outline of a face of the result
  does not close up`; the checker's own names stay in the error's detail,
  and the face is painted (`invalid_result_cause` in
  `geometry/src/invalid_result.cpp`, used by the dressup's check in
  `geometry/src/dressup.cpp`; `geometry.invalid_boolean_words`).
- A result's edge far off its faces is refused ([A rounding with an edge
  far off its faces refused](#a-rounding-with-an-edge-far-off-its-faces-refused));
  a vertex tolerance as wide as a face is cut down ([Vertex tolerances of
  a tiny dressup](#vertex-tolerances-of-a-tiny-dressup)).

#### Material standing in the band

A chamfer of a convex edge whose band on a face beside the edge reaches
material standing on that face is refused before the geometry kernel ([A
bevel running into a boss or pin standing in its
band](#a-bevel-running-into-a-boss-or-pin-standing-in-its-band)). What
counts as such material (`geometry/src/protrusion_in_band.hpp`): an inner
loop of a face beside a selected convex edge (not its outer loop, not
holding the edge), nearer the edge than the dressup reaches along that
face, its nearest point on the selected edge within the edge or at a
vertex where the chain goes on, where

- the loop has an edge concave to the face (a sharp foot), or an edge
  tangent to the face where the face beyond it rises out of the face's
  surface beside the edge (a rounded foot: a pin whose foot was rounded);
  a hole's rim, sharp or rounded, falls away and does not count;
- the face beside the edge may be of any surface: a boss standing out of
  a cylinder's side within the bevel of its rim counts as on a flat face;
- the distance from the edge is measured straight in space (on a curved
  face a little shorter than along it); a closed edge (a circle's rim)
  counts its whole length.

Material rising from the face's outer loop (a wall past a narrow face)
goes the way of [Edge overflow](#edge-overflow); a rim beyond a strip the
bevel takes whole all along its chain does not count ([A bevel across a
whole strip above a rim](#a-bevel-across-a-whole-strip-above-a-rim)).

A fillet of constant radius whose band reaches such material (its contact
on the face, `r tan(a / 2)` from the edge, `a` the angle between the
faces' normals) is not taken for a fillet wider than a narrow face (the
material's foot as the narrow face's far edge, which would let the ways
past narrow faces cut the material by the rounding continued). Before
every other way, the face is rounded as if the material were not there,
and the material is joined again whole, its faces grown down to meet the
rounding (the way over protrusions), where the body cleared so keeps
every selected edge and has no such material left in a band ([A rounding
over ribs into the body](#a-rounding-over-ribs-into-the-body);
a rounded foot touching the edge: [A rounding rolled over a rounded
foot](#a-rounding-rolled-over-a-rounded-foot)). Where
that cannot be built, the fillet is refused in words: `the rounding runs
into material standing on the face beside its edge and would cut it away:
that material stands … mm from the edge, nearer than the … mm the
rounding reaches along that face`; agents read `fillet failed; the
rounding of edge E{…} reaches 20.000 mm along face F1:top, where face
F2:side0 rises from it 7.000 mm from the edge; the rounding would cut
that material away`, the edge and the material's face as places. Fillets
of variable, chord, asymmetric or curvature size take the other ways, and
so does material whose foot lies within the contact all along the edge
(sampled a little in from its ends): a wall beyond a narrow ledge, such
as a spike's foot round a block's top, onto which the ball rolls past the
ledge ([Narrow faces taken away](#narrow-faces-taken-away),
`geometry.fillet_ledge_rising_face`).

Tests: `cli.chamfer_protrusion_on_curved_face_refused` (a block on a
cylinder's side within the bevel of its rim refused at once with the
body kept whole; a block clear of the band chamfered with its exact
volume), `cli.chamfer_protrusion_rounded_foot_refused` (a pin with a
rounded foot within a block's top bevel refused at once, the body kept
whole) and `cli.chamfer_protrusion_in_band_refused`.

#### Setback distances per corner

A `fillet` and a `chamfer` take `setbacks`: the corners where the
feature should stop its roundings or bevels at a distance of the
user's own, instead of the distance the geometry works out. Each entry
has exactly two fields, a vertex of the body and a distance in
millimetres:

```json
{"type": "fillet", "body": "F2.b0",
 "sets": [{"faces": ["F2:end(r1)", "F2:side(c1)"], "size": {"type": "constant", "radius": 3}}],
 "rolling_ball_corners": false,
 "setbacks": [{"vertex": "V{F2:end(r1)|F2:side(c1)|F2:side(c2)}", "distance": 8}]}
```

- **Which corners.** A fillet lists corners that it sets back: with setback
  corners (`rolling_ball_corners: false`), or with a curvature continuous
  (`"continuity": "curvature"`) set. A chamfer lists them with
  `"corner": "blend"`. Each corner is a vertex where three or more of the
  feature's edges meet. A corner that is not listed keeps its worked-out
  distance: for a setback corner, 1.5 times the largest radius there; for
  a G2 corner, its own distance, with the cap and the sharing of an edge's
  length between its two ends; for a blend corner, twice the bevel. A
  listed corner never shortens an unlisted one. An empty or missing list
  builds exactly what the feature builds without the field, and is not
  written to the file.
- **The distance** is a slot, `setbacks[i].distance` (a length), after the
  feature's other slots. It takes a literal, a parameter or an expression
  like `sb + 3.5 mm`; parameter changes recompute the feature. At a
  setback or blend corner, the roundings or bevels end on the plane at that
  distance from the vertex, square to the corner's axis, so they are cut
  8 mm from the vertex along each edge of a box's corner. At a G2 corner,
  the distance moves the roundings' end planes, and the patch stays
  curvature continuous.
- **Refused commands.** These leave the document unchanged:
  - a distance that is zero, negative or not finite (literal, or a
    parameter's value);
  - a vertex listed twice;
  - another field in an entry;
  - a fillet with Rolling Ball corners and no G2 set, or a chamfer whose
    corner is not `blend` ("the fillet sets no corner back: listed setbacks
    need the Setback corner type or a curvature continuous (G2) set", "the
    chamfer sets no corner back: listed setbacks need the Blend corner
    type").
- **Refused by the geometry.** These checks need the geometry. A creation
  or an edit that lists the setback is refused with the document unchanged
  ([Setbacks refused by the geometry with nothing
  changed](#setbacks-refused-by-the-geometry-with-nothing-changed)); a
  parameter change that makes a listed setback fail fails the feature.
  The message says what is wrong in words. The detail names the vertex
  and, where relevant, the edge, and the places highlight them. All checks
  run before any rounding is changed:
  - a vertex that is not on the body, or where the feature sets no corner
    back;
  - a setback shorter than the roundings or bevels reach ("the setback at
    a corner is too small: the roundings meet each other farther from the
    vertex", for a G2 corner "…where the roundings reach past the
    setback");
  - an edge or a rounding at the corner shorter than the setback;
  - the setbacks at an edge's two ends that leave none of it between them;
  - a patch, a solid or a continuity check that fails.
- **The panel's distances.** The preview of an `add_feature` or
  `edit_feature` of such a fillet or chamfer reports
  `"setback_corners": [{"body": "F2.b0", "vertex": "V{…}", "distance":
  4.5}, …]`: every corner the feature sets back on its body, with its
  worked-out distance. The list is the same whatever is listed, and it is
  also kept when the feature then fails, so a corner whose automatic
  setback cannot be built still shows a starting distance. Without such
  corners the key is left out. The preview of an `add_feature` with
  `more` (a fillet or chamfer on each body of the picks; several features
  in one preview, in the core reference) lists the corners of every feature of the batch, the first's first, so
  that the panel starts a row on any body at its corner's worked-out
  distance.
- **Copies.** Pattern and mirror copies of a fillet or chamfer map the
  listed vertices to the copy's, as they map its edges.

Code: `SetbackDef`, `setbacks_on` and `FilletDef::sets_corners_back`
(`core/model/src/features/fillet.rs`), `ChamferDef::apply`
(`core/model/src/features/chamfer.rs`), the `Kernel` methods
`fillet_with_setbacks`, `chamfer_with_setbacks`, `fillet_setback_corners` and
`chamfer_setback_corners` (`core/model-base/src/kernel.rs`), and in the
geometry `fillet_setback_corners`, `check_asked_setbacks`, `fillet_setbacks`
and `blend_setbacks` (`geometry/src/dressup.cpp`), `setback_corners`
(`geometry/src/corner.cpp`) and `ask_setbacks` (`geometry/src/g2_corner.cpp`).
Tests: `geometry.fillet_setback_distances` (a 40 × 30 × 20 box's corner at 8
mm with the other corners at 4.5 mm, the same body at 4.5 mm, the refusals,
mixed radii 2, 3 and 4 mm at 7 mm, G2 corners at 8 mm, a blend chamfer's
corner plane moved from x + y + z = 84 to 82),
`core/model-tests/features-solid/src/setback_distances_3952_tests.rs` (mock
kernel: the preview's corners, the kernel's distances) and the unit tests in
`fillet.rs` and `chamfer.rs`.

#### Setbacks refused by the geometry with nothing changed

- **Refused, nothing changed.** An `add_feature` (also at a timeline
  position, or with a uid of the caller's) or an `edit_feature` of a
  `fillet` or `chamfer` whose `setbacks` list is not empty is refused when
  the feature then fails at a listed corner: the design, the timeline, the
  parameters and the undo history stay as they were. These are the
  geometry's refusals of a listed setback: too small for the roundings' or
  bevels' reach ("the setback at a corner is too small: the roundings meet
  each other farther from the vertex"), longer than an edge or a rounding
  at the corner ("…an edge is shorter than the setback", "…a rounding is
  shorter than the setback"), two setbacks that leave none of an edge
  between them ("the setbacks at the two ends of an edge leave none of it
  between them"), a vertex that is not on the body or where the feature
  sets no corner back, and a corner patch, a cut across the roundings or
  the closed solid that cannot be built. The refusal is the failure's
  text: its words for a person, its detail with the vertex and edge names
  for agents, and its places (the vertex, and the edge where one is
  involved), which the panel paints.
- **What decides it.** A failure is a setback's when one of its places is
  a listed vertex (the faces of the name in any order). The geometry places
  each refusal above at the listed vertex; the two steps common to all the
  corners (the cut across the roundings, the closed solid) are placed at
  every listed vertex when any is listed (`corners_error` in
  `geometry/src/corner.cpp`). A failure elsewhere (an unlisted corner whose
  worked-out setback does not fit, an edge the fillet cannot round, a body
  that is gone) fails the feature, also with a list; so does a fillet or
  chamfer without a list, and a parameter change that makes a listed
  setback fail.

Code: `refuse_failed_setbacks`, `setback_corners_of` and `SetbackCorner`
(`core/model/src/document/setback_refusal.rs`), used by
`Document::add_feature_to`, `Document::add_feature_at`,
`Document::edit_feature_keeping` (through `apply_checked`) and
`Document::preview_add_batch`; `setbacks_on`
(`core/model/src/features/fillet.rs`) places a listed vertex it cannot find at
that vertex. Tests:
`core/model-tests/features-solid/src/setback_refusal_4000_tests.rs` (mock
kernel: too small, too long, no corner there and an edge's two ends for a
fillet, each on creation and on edit with the document unchanged and the
vertex placed; the batch preview of two bodies with the second body's corners
at their worked-out distance), `cli.fillet_setback_refusals` (the 40 × 30 × 20
box: V at 2, at 25, at 12 with (40, 30, 0) at 10, (0, 0, 0) with only V's
edges rounded and a vertex of another body refused on creation, 25 and the
other body's vertex on edit; a second box's corner listed at its 4.5 mm leaves
its body as it was).

#### A rounding with an edge far off its faces refused

A fillet or chamfer whose result has an edge with a tolerance larger than
the whole input body (its box's diagonal) and than ten times the input's
largest tolerance fails in words instead of being built: "at this size
the geometry kernel builds the rounding malformed: where the pieces of a
corner meet, their edge lies far off their faces. Try a smaller radius"
(for a chamfer, the bevel and a smaller distance), the faces beside the
edge painted; the detail gives the tolerance, the body's size and the
faces' names. No smaller retry and no rings stand in for it, and the
refusal ends the operation at once ([A refused rounding ends the
operation at once](#a-refused-rounding-ends-the-operation-at-once)). The
case: the roundings of the short arcs at a 10 mm capital A's inner apex,
the A 1 mm tall and its top rounded at 0.25 mm, where the kernel builds
an edge with a tolerance of 3.8e9 mm that OCCT's checker accepts and on
which the view's meshing of the Fillet preview does not end. At 0.2 mm
the same corner is built right.

Code: `refuse_runaway_edges`, called from `name_result`
(`geometry/src/dressup.cpp`). Test: `cli.fillet_letter_reported`
(`tools/cli/fillet-letter-reported-test.cmake`, on the reported design
when it is there: 0.2 mm built and meshed whole, the reported 0.25 mm
refused in words or built by the kernel's own rounding at that size (OCCT
port patch 4141) with none of the ways round a failure standing in, valid
and meshed whole; the default 2 mm refused in words, no face given up).

#### A refused rounding ends the operation at once

The refusal of a fillet or chamfer whose result has an edge far off its
faces ends the whole operation where it is found. The ways the dressup
goes round a failure catch the error of an attempt and try the next one:
the 0.1 % smaller retry, the rings, the body split at the corners or the
vanishing points of its edges (and the input as it is after such a split
fails), the edges in groups or passes, the faces beyond continued. None
of them runs after this refusal, so it comes as soon as the malformed
result is built and no stand-in result appears; its words name the faces
of the input, also when the refused attempt ran on a split body. A
chamfer that tries the other corner types for its words counts a corner
type refused so as one that does not build it.

Code: `Refused` and `refusals_in_words` (`geometry/src/dressup.cpp`;
the refusal is thrown as a kind of `Cancelled`, which every one of those
ways passes on, and the outermost `fillet` or `chamfer` of the thread
gives it to its caller as the error in words). Tests:
`cli.fillet_letter_reported` (on the reported design when it is there:
the reported 0.25 mm refused in words, or built by the kernel's own
rounding (port patch 4141) with no other way standing in (its tries
traced), the default 2 mm refused in words, the 0.25 mm also as the
Fillet panel previews it, with the build's outcome; a neighbouring letter and a plain
letter rounded at 0.2 mm, each previewed, built and meshed whole).

### Convex and concave dressups at a corner

A Fillet or Chamfer of a convex edge and a concave edge that meet at a
vertex where the face between them comes to a sharp corner (under 90
degrees), or meet tangentially in a cusp, is refused as that corner: the
foot of material standing on a face reaching the face's edge at a small
angle, as a boss standing at a plate's rim and overhanging it by a hair.
Within such a corner the face is narrower than the dressups reach along
it, and the convex edge's dressup takes away the material the concave
edge's adds: no dressups of those sizes join there, though each can
build alone. This is a correct refusal, not a corner to build: neither
order of the two (the material added and then cut by the convex dressup,
or cut and then filled) is what was asked.

- Where the geometry kernel fails at such a vertex (`fillet failed; the
  geometry kernel cannot join the roundings at a vertex where 2 roundings
  and 4 sharp edges meet …: two faces met round the vertex share no
  edge`), the refusal reads: `fillet failed; cannot join the roundings at
  a vertex where a convex edge and a concave edge meet at 11.3 degrees on
  the face between them (material standing on the face reaches its edge
  there): within that sharp corner the face is narrower than the
  roundings reach along it, and the one rounding would take away the
  material the other adds` (for a chamfer `chamfer failed; cannot join the
  bevels …`). It replaces only the kernel's corner failure at such a
  vertex; every other failure keeps its words. It stays the refusal after
  the ways past narrow faces fail (`worded_failure` in
  `geometry/src/dressup.cpp`), rather than a narrow face's words, which
  would point at a face the rounding could take away, not at the corner
  that stops it.
- Where the result would leave the body open and such a corner is there,
  the refusal is `the fillet would leave the body open: the roundings do
  not join at a vertex where a convex edge and a concave edge meet
  tangentially on the face between them (material standing on the face
  reaches its edge there): within that sharp corner the face is narrower
  than the roundings reach along it, and the one rounding would take away
  the material the other adds` (for a Chamfer, the bevels). The message
  keeps the open result's start, which the import reads. Of several such
  vertices, the one of the widest corner is named.
- Where the result would leave the body open and two concave edges meet at
  the end of a ridge that is not selected (a boss standing across a roof's
  ridge, its foot rounded), the refusal is `the fillet would leave the body
  open: the roundings do not join where two of the edges meet at the end of
  a ridge: the faces on the two sides of the ridge turn by 6.0 degrees
  there, and the roundings have to run on over it` (for a Chamfer, the
  bevels), the two edges, the ridge and the vertex painted. Such corners
  build as a rule; the words are for one that does not.
- Where only one of those two edges is selected, its rounding (or bevel)
  ends over the ridge, closed there by a face that stands on the ridge along
  the wall (flat at a straight ridge, bent along a curved one, such as the
  rim between a flat top and a cone falling away from it): the body gains
  what the one edge's rounding holds, and the edge past the ridge stays
  sharp. Where that cannot be built, the refusal
  is `MitCad did not manage to end the rounding at the ridge: its edge ends at
  a vertex at the end of a ridge, where the faces on the two sides of the
  ridge turn by 6.0 degrees; select the edge that goes on past the ridge as
  well` (for a Chamfer, the bevel), the edge, the ridge and the vertex
  painted. So is a result that gained more material
  than fits under the rounding, at a ridge that turns by at most 33.7 degrees,
  and one whose rounding (or bevel) runs out before the ridge: such bodies
  never pass. The latter is looked for where the ridge turns by at most 30
  degrees and crosses the edge at 3 degrees or more, for a constant radius
  or for distances; an imported file's Fillet is not refused for it.
- The same turned inside out: where a hole goes down through a valley, its
  mouth is two convex edges that meet in the valley. One of them rounded or
  chamfered alone ends at the valley, closed there by a face that stands in
  the valley along the hole's wall; the edge past the valley stays sharp.
  Where that cannot be built, or takes away more than lies over the rounding,
  or runs out before the valley, the refusal is `MitCad did not manage to end
  the rounding at the valley: its edge ends at a vertex at the end of a
  valley, where the faces on the two sides of the valley turn by 6.0 degrees;
  select the edge that goes on past the valley as well`. Only at a valley that
  turns by at most 33.7 degrees, along a wall that is not flat: in a steeper
  one, such as the inner corner of a step, and at an inward corner of a
  plate's outline the face beyond cuts the end. Both edges rounded or
  chamfered at once meet in the valley, also in one of a few degrees, and
  take away what each takes alone; so do the two arcs of a slot's round end
  that lies across it. None of it depends on where the hole's round wall has
  its seam, which cuts one of the two edges in two wherever it does not lie in
  the valley. A rim along a flat face that kinks inwards by a few
  degrees stays one chain, rounded on over its kinks. Where both edges are
  selected and the result would be open, the roundings `do not join where two
  of the edges meet at the end of a valley`, said as at a ridge.
- Edges that meet at a tangent, where the face ends in a cusp between
  them (a web's outer edge running tangentially into the foot of a boss
  standing on the web's top), are said to `meet tangentially on the face
  between them`, not `at 0.0 degrees`.
- The two edges, the face and the vertex are painted; the error's
  `detail` names them and keeps the kernel's own words.
- A Fillet or Chamfer refused because `the fillet would leave the body
  open: the geometry kernel's result is not a closed solid` (or `the
  chamfer …`), where no other way builds it, no narrow face explains it
  and no such corner is there, carries places: the picked edges and faces,
  named in its detail (`the fillet of faces … would leave the body open:
  …`). The message keeps its words, and so its start.

The cases: a plate with a boss overhanging the top's rim by 0.000001 mm
at the outline's closing point (a stress corpus item), its rim and the
boss's foot chamfered (0.4 and 0.2) or rounded (0.2): the corner is 11
degrees at one end of the rim and tangent at the other. With the boss
moved in from the rim, the chamfer is refused as running into material
standing on the face beside its edge and the rounding builds. A reported
design: three hollow bosses joined by a 12 mm web, with two 9 mm pockets
in the web whose walls are 3 mm wide (concentric arcs 3 mm in from the
web's R80 sides). Each web top strip ends at a boss in such a cusp, and
one strip narrows to about 2 mm where the large boss cuts into it.
Rounded with 1.5 mm, a strip picked as a face takes in both its long
edges (together they take its 3 mm top away exactly) and the concave foot
edges at its ends. Where the boss's cylinder has its seam on the foot
about 2 mm from the cusp, so that the foot is two edges there, the
kernel's rounding of that foot beside the cusp is an open shell; the strip
is built at the asked size with the seam moved away ("A seam beside a corner
of the edges", below): it takes what the upper strip takes, whose ends are
alike and whose feet are one edge each, less what the half round takes along
the length that the upper strip has more. On the reporter's own body the
strip builds too, and preview and commit agree, but it takes 1.48 mm³ less
than that: not solved.

A pocket's rim on that strip can be rounded alone although the boss stands
nearer to it than the rounding reaches: the rounding's contact with the web's
top passes the boss's foot without meeting it. The rounding runs on beside
the boss to the place where the foot is nearest to that contact and ends
there in a small flat face across the strip. The next pocket's rim beyond the
boss, rounded alone, ends at the same place from the other side; both rims in
one Fillet are one rounding past the boss, without that face. So is one rim that
runs round from one side of a round boss or notch to the other, as a disc's,
rounded or chamfered wider than the boss reaches into its face.

Rounded with the same radius in a Fillet of its own after the first, in either
order, the second rim ends on the first one's end: the flat face goes, the two
roundings share an edge there, and the body has the volume of both in one
Fillet. With another radius the two end at the same place, and a narrow flat
face stays between their ends: each takes what it takes alone.

A Chamfer of one such rim alone ends in the same way, at the same place, also
where the next rim's side lies in one plane with its own; the second rim
chamfered with the same distance after the first ends on the first one's end
too.

A hole that breaks an edge and reaches less far into the face than the
rounding is a small notch in that edge where its mouth is narrower than twice
the radius: a Fillet of one side alone carries on over it and rounds the other
side too (above). A broader hole ends the Fillet: the rounding runs on beside
the hole to its narrowest place and ends there in a small flat face between the
hole and the rounding's edge (`geometry.port.3972`). A Chamfer of one side alone
is refused in words at either (`geometry.chamfer_end_past_cut_wall`).

Code: `geometry/src/dressup.cpp` (`opposed_sharp_corner`,
`sharp_corner_between`, used by `fillet_failure` and `chamfer_failure`;
`open_at_opposed_corner` and `open_at_opposed_corner_words`, around the
outermost `fillet` and `chamfer`). Tests: `geometry.overhanging_boss_words`
(the plate with the boss rebuilt: the top's loop chamfered and rounded,
built or refused in these words), `geometry.fillet_web_pocket_cusps` (the
design's Body1 rebuilt from its sketches' values: the pockets' rims, each
rim alone, their floors and both together build as one valid closed solid, and
so do two of the strips, each outer edge alone and the rims with the outer
edges; the right strip, its foot cut in two by the seam beside the cusp, is
measured by the upper one; the corner
words of the narrow-face refusal on a tray whose 1 mm wall top is
narrower than the dressup: roundings in Fillet, bevels in Chamfer) and
`core.fillet_web_reported.{right_strip,strips,floors}` on the reporter's
design under `MITCAD_MITCAD_REPORTED`, as it is or in the report's
archive (`core/tests/fillet-web-reported-test.cmake`; skipped without
it): preview and commit agree, one valid closed solid or the same placed
refusal; the right strip built or refused naming the narrow strip, never
left open.

### Across a jog where a chain breaks

- **Jog.** An outline closed a hundredth of a micrometre short of its
  start (an SVG path's last Bézier piece ending 1e-5 to 2.3e-5 mm from its
  start, closed by `z`) gives a pocket extruded from it a wall band that
  thin across the rim, with an edge that short on the top and the floor.
  The tangent chain stops at that edge on both sides, and the geometry
  kernel cannot end the rounding against so thin a face (`fillet failed;
  … cannot end the rounding at a vertex …`). `fillet` and `chamfer` build
  on the body without such a band (a face no wider than 1 µm with an edge
  no longer than 1 µm whose ends meet two sharp edges continuing each
  other's direction, one of them in a chain): the band is taken out and
  its two sides sewn into one edge, as `clean_sliver_faces` does; the
  faces keep their names, so the edges between them and the selection do
  too, and the chain runs round the whole rim. Elsewhere the body is not
  changed; the errors are those of the dressup on that body.
- **Too tight.** A fillet that fails where, on a flat face beside a convex
  edge of its chain (Tangent Chain on: the chain; off: the selection), the
  ball's contact (r tan(a/2) in from the edge, a the angle between the
  faces' normals) lies farther in than the radius the edge bends towards
  that face with, fails with `fillet failed; the rounding is larger than
  the edge's tightest bend: at most N mm fits` (N rounded down to a
  thousandth), the edge and the flat face as its places; the detail names
  the edge, the reach and the bend. Constant sets only; refusals in words
  and fillets that build are not changed by it. Where the bend lies inside
  one free-form wall, that refusal comes right after the geometry kernel's
  own tries: none of the ways round a failure (narrow faces
  continued, groups of edges apart, rings, a 0.1 % smaller size, cut-outs
  cleared) is tried, as each rolls the same ball along the same edge
  between the same two faces. Only where the wall and the flat face go on
  past the rounding there (no other edge of the wall, and no unrounded edge
  of the flat face, within its reach of the bent edge), the bend is tighter
  than the 0.1 % smaller size by itself, and every set is a rolling ball of
  constant radius; a corner that is a cylinder, a cone or another face of
  revolution of its own is left to the kernel's corners and the other ways.
  The kernel's own tries always come first: a ball can walk past such a
  fold and build.
- **Insert SVG.** A closed path whose last line or Bézier curve ends within
  1e-4 mm of its start (`LOOSE_ENDS`, as a DXF drawing's loose ends) ends
  there (a cubic's last control point moved with its end), with no line
  that short back; an arc keeps its closing line.
- **Trace.** With `MITCAD_DRESSUP_TRACE`, `dressup-trace: chain jogs: …`
  lines say for each edge no longer than the jog's size whether it is a
  jog and, where it is not, why (on more than two faces, its faces wider,
  not one sharp edge at each end, those edges in no chain or in other
  sets' chains, or turning by more than the chain's angle), and why the
  dressup does not build over the jogs it found (taking them out failed,
  or a selected edge is not one edge of the body without them).
- **Corners of many curves.** A corner where several roundings meet at a
  vertex, with edges between them that cross the faces there, no longer
  writes past the geometry kernel's arrays (port patch 5169): before it, a
  rounding of the reported letters' rims ended the whole program
  (`free(): invalid next size`).
- **Short edges elsewhere.** Taking a band out sews the faces around it,
  and the sewing drops every edge no longer than the tolerance from the
  faces it sews. A face beyond them that shares such an edge with one of
  them (a short edge elsewhere on the large top face round the pockets) is
  sewn too, and so on, so the edge goes from both its faces and the body
  closes again; before, the band's removal failed with `the body does not
  close again without its faces narrower than the tolerance`, and the
  rounding of the reported letter pocket's rim failed at its jog. The
  sewing keeps each edge it drops as a degenerated edge of its face; where
  the body had no degenerated edge of its own, that edge is taken out of
  its wire, so no edge of no length is left on the body, also not on the
  other narrow strips sewn with the band (a cone's apex or a sphere's pole
  keeps its own), also in a wire its face holds reversed (as STEP faces
  may). `cli.fillet_letter_pockets_reported` counts the
  degenerated edges over the whole plate: no more after a dressup than
  before. The same holds for
  `clean_sliver_faces` and the import's narrow faces.

Code: `geometry/src/chain_jogs.cpp` (`chain_jog_faces`),
`geometry/src/narrow_faces.hpp` (`band_width`, `without_narrow_faces`, in
`sliver_faces.cpp`), `geometry/src/dressup.cpp` (`over_chain_jogs`,
`rounding_past_bend`), `core/sketch/src/svg.rs` (`close`). Tests:
`geometry.fillet_pocket_rim_jog` (a U-shaped pocket of Bézier pieces with
a 2e-5 mm jog: Fillet 0.4 and 1 and Chamfer 0.4 round the whole rim,
Fillet 4 names the radius that fits round the tongue's end;
`geometry.fillet_fold_refused_at_once`: such a pocket's Fillet 4 refused
without the ways round a failure, a low-walled pocket's and one with
cylindrical ends left to them; Fillet 0.4
beside a second pocket whose jog is in no chain rounds the whole rim and
keeps that pocket's band, also with every face's wires held reversed), the sketch
crate's `svg_closing_gap_5169_tests`, `cli.fillet_letter_pockets_reported`
(the reported STEP model, and the reported SVG drawing inserted into a
sketch with its frame and letters extruded as a plate with letter pockets
15 mm deep, both in `cloud-1994/` under `MITCAD_MITCAD_REPORTED`: each of
the four letters' whole rims rounded and chamfered with 0.4 mm; 1, 2 and
4 mm on the first and the fourth letter (in the SVG plate 1 mm on both and
2 mm on the fourth) built or refused as larger than
the tightest bend (in the STEP model refused, at most 0.816 and 1.012 mm
fitting); the U-shaped letter rounded with 1 and 4 mm in the STEP model,
with 1 and 2 mm in the SVG plate, where 4 mm is built or refused as larger
than the tightest bend; the third
letter, whose outline bends only away from the material, rounded with 1 and 2 mm
in the STEP model and with 1, 2 and 4 mm in the SVG plate, where its neighbours
about 5.4 mm away and the frame about 4.6 mm away bound the radius before
the pocket's depth does).

### Edges with a corner inside them

An edge can turn at a point inside it, its face beside it creased along a
line through that point: a B-spline curve with a knot repeated as often
as its degree where its direction turns. Sketch Offset makes such curves
from a spline whose offset folds over in places: the stretch that folds is
cut away and the parts meet at a corner, one curve with a triple knot
there. Extruded, that curve is one side face creased at its corners, and
its rim one edge that turns there. The geometry kernel's walk along an
edge stops where a face's normal jumps ("the distance may be too large for
the edges", "the walk between the two faces fails").

When a selected edge has such a corner (its direction turning by more
than 1e-3 rad, more than 1e-3 mm from its ends), the body's faces that are
only C0 continuous are split at their creases into C1 pieces that keep the
face's names, on a copy (the kernel's shape healing, as Shell splits
creased faces before its offset). The corner becomes a vertex with an edge
along the crease, every piece of the selected edge is in its edge's set,
and the chamfer or fillet is built on that body as on any edges meeting at
a vertex. Knots that are repeated but smooth within 1e-7 mm are smoothed,
not split. The result keeps the split: the side face is its pieces, each
named as the face was, with the edges along the creases between them. The
bevel or rounding of each piece is `<feature>:chamfer(<edge>)#k` or
`<feature>:fillet(<edge>)#k`, k the piece's place along the edge (from 0,
along its curve), so the edge's name finds all of them. Where the split
body fails, the input as it is is tried; else the split body's error
stands, naming the input's edges. Fillets whose size varies along a chain
(`variable`, `spline`) are not split: their positions are along the whole
edge.

Code: `geometry/src/edge_corner_split.cpp` (`edge_corner_parameters`,
`split_at_edge_corners`), `geometry/src/dressup.cpp`
(`over_edge_corners`, called first by `fillet` and `chamfer`). Tests:
`core.offset_rim_dressup.*` (`core/tests/test_offset_rim_dressup.cpp`: a
closed spline offset 2 mm and the ring extruded 20 mm; Equal Distance
chamfers of 0.5 and 0.1 mm and 0.5 mm with Tangent Chain off, and a
0.5 mm fillet, on the offset's rim, and the 0.5 mm chamfer of the rim
along the spline itself: each one valid solid, every face along the rim's
side ending at 20 mm less the size all round, the made faces between that
height and the top and named after the edge picked).

### Strips beside a torus through its axis

A fillet or chamfer built 0.1 % smaller than asked removes the strips it
leaves with the geometry kernel's defeaturing, which grows the faces beside
each group of strips to meet. A group with a face beside it on a torus
whose major radius is no larger than its minor one and narrower than a
strip (below 2e-3 of the dressup's contact: the corner of a rounding as
round as the corner it runs round, built 0.1 % smaller, nearly a sphere
doubled over itself) is not handed to it: grown into the whole torus,
that face passes through itself at its axis, its two sheets a strip's
width apart, and the defeaturing's intersections with it do not end (one
edge-face intersection asked no cancel for up to 14 s, one face-face
intersection for over 500 s). The strips stay, as those of a group with
more than 16 faces beside it do: the dressup keeps its 0.1 % smaller
result with the warning "the fillet is built 0.1 % smaller than asked and
leaves a sliver of a face it should take away: at its exact size the
geometry kernel cannot build it", its places the strips. Strips beside a
torus with a wider hole (a corner rounded with less than its own radius)
are removed. Code: `strips_to_remove` and `passes_through_its_axis` in
`geometry/src/dressup.cpp`.

A flat strip also stays, with the same warning, where the faces beside it
are roundings (cylinders and tori) that touch its plane from both sides:
the roundings of convex edges lie under it and those of concave ones over
it, as where a strip picked as a face ends in a cusp at a boss's foot.
Grown, they have only points in common, so no body closes without the
strip, and the kernel is not asked to remove it. This is for a strip that
does not build at its exact size: a web's 3 mm strip between two bosses'
feet rounded with 1.5 does, without a warning. Code: `cannot_be_closed`; test: ctest
`geometry.fillet_web_pocket_cusps`.

Tests: `geometry/tests/test_fillet_wedge_cancel.cpp` (ctest
`geometry.fillet_wedge_cancel`), its strip-removal case: the wedge rounded
at its top with 10 and at its bottom with 9.99 leaves six strips 0.01 high
(given to the strip removal with the rounding's contact, 10, as the 0.1 %
smaller retry gives it), beside the 9.99 rounding's three spindle-torus
corners; they stay, and their removal returns at once with nothing
removed, within the general 5 s reach.

### Vertex tolerances of a tiny dressup

A rounding's or chamfer's result whose vertex tolerance is more than ten
times what the vertex's edges need and at least as wide as a face at the
vertex (twice its area over its perimeter, a strip's width) has it cut
down to what the edges need, where the result is valid so; otherwise the
result stays as the geometry kernel made it. This adds to the repair of
tolerances above 1 mm and reaches only roundings and bevels about as
small as the geometry's tolerances: the kernel gives the vertices where a
contour stops the tolerance of its usual sizes, 0.0001 mm.

The case: the CAD acid tests' acid-5 (a block 30 x 20 x 10 with rounded
vertical and top edges, a bevel of 0.00002 on one bottom edge and a
rounding of 0.000025 on the next, both without Tangent Chain, shelled 0.4
inside with the bottom removed). The bevel stops at its edge's ends (OCCT
port patch 3780), and its end vertices on the corner roundings get a
tolerance of 0.0001, five times its width. The shell's geometry-kernel
wall fails on the tiny bevel, and its cavity takes the tiny rounding
away: with such vertices its edges' tolerances grow to twice the bevel's
width and the cavity's offset fails ("the offset faces do not close up").
With the vertices at what their edges need the cavity builds and the
shell is one solid of about 592 mm³.

Code: `geometry/src/util.cpp` (`detail::vertices_wider_than_their_faces`),
`geometry/src/dressup.cpp` (`name_result`). Test:
`cli.shell_micro_chamfer_and_rounding_corner`
(`tools/cli/tests/shell_micro_chamfer_and_rounding_corner.json`).

### Ends on smoothly joined swept faces

A dressup whose end lies beyond two faces that meet smoothly at the vertex
where its edge ends, one of them a free-form surface (a sweep along a
spline) or its offset, grows those faces up to the dressup following
their curvature. The edges they share there then lie on both faces. The
growth of a face at the end of a blend's walk is the geometry kernel's
common blend builder (`ChFi3d_Builder::PerformIntersectionAtEnd`), which
both its rounding and its chamfer run, so it serves Fillet (constant and
variable radius, also where Tangent Chain is off and the kernel's chain
runs on), Chamfer (equal distance, two distances, distance and angle), the
roundings a Draft makes where its tangent chain runs into roundings, the
rounded ends of grooves and the roundings of tube nodes.

The case: an arc surface is extruded 11 mm, a piece of the same arc is
swept along a spline that continues the extrusion's line, and the two are
stitched at 0.01 mm and thickened 4 mm. The edge where the two walls meet
is rounded with 6 mm. Every edge lies within 0.01 mm of its faces (0.003
to 0.006 mm), on either side and at either end of the edge (a face grown
only along its boundary tangents leaves the extruded face's arc up to
0.46 mm off the grown face; on the far side, an offset of the swept
surface, a face not grown at all leaves a patch up to 2.6 mm off its
edges). The rounding's end follows the swept skin that the kernel grows
sideways over it; past the stitched seam that skin lies farther out than
the flat wall beside the edge reaches, and the check of a dressup of
concave edges leaves those points alone ([Checks of the
result](#checks-of-the-result)): no warning.

Code: OCCT port patch 3711 (`ChFi3d_ExtendSurface` and
`ChFi3d_TangentAtVertexToFaceOf`). Tests: `geometry.port.3711`,
`geometry.fillet_thickened_sweep_wall`.

### A curved edge ending on a lower rim

One extrusion can stand on another one and overhang its rim, such as two
round extrusions offset from each other. A Fillet or Chamfer can then be
applied to the concave edge where the upper extrusion's side meets the
lower extrusion's top. This edge can be an arc or a B-spline. It ends
where it reaches the lower rim. At each end, four faces meet: the two
faces beside the edge, the lower extrusion's side and the overhang's
underside. The geometry kernel's own dressup finds no single face to end
on there, and its result is open at every size.

Such an end is built in the same way as a chain that ends against a plane
(`ended_on_end_planes`; [Narrow faces taken
away](#narrow-faces-taken-away)). The end must meet these conditions:

- The two faces beside the edge go on into the two faces at the end across
  sharp creases.
- Those two faces meet along an edge of their own.
- The edge leaves exactly one of them, and that face is a plane or a
  cylinder. This face is the wall.

Which curves the outlines were drawn with makes no difference. Two
extrusions from one sketch whose outlines cross (two circles, the same
outlines drawn as arcs, or a free-form outline across a circle) have sides
swept from pieces that meet at the crossing points, which are the ends of
the edge:

- The pieces of a cylinder are merged into one face, whose seam can then lie
  on the line between two of them and end at an end of the edge. Fillet and
  Chamfer then work on the body with that seam moved away from the edge: the
  same points on every face, under the same names. If the dressup does not
  build there, it goes on with the body as it is, and its message is that
  body's (`over_seams_at_wall_ends` in `geometry/src/dressup.cpp`,
  `seams_moved_off_edges_beside` in `geometry/src/moved_seams.cpp`).
- A free-form side stays in two faces that run on into each other smoothly
  there. Such faces count as one of the four faces at the end, and so does a
  face whose seam could not be moved. A wall in pieces must lie on one plane
  or one cylinder (`wall_corner` and `ended_on_pieced_walls` in
  `geometry/src/dressup.cpp`).

The preview and OK build the same way.

The material past the wall's surface near the end is taken off, the edges
are dressed, and the material is put back. The dressup ends flush with the
lower extrusion's side, which is extended upward past the rim to meet it,
and nothing hangs past the rim. Where the dressup runs on a little past
the edge's end into the region taken off, that part lies in the material
put back and is counted once. Any other material of the dressup in that
region would hang past the wall, and the build is refused. This is tried
only after the exact size fails. The result must be one valid closed
solid that holds all of the dressed body and adds exactly the material
put back, within 1e-6 of the input's volume, so the closed-solid guard
holds. Only the parts where the result and the dressed body differ are
measured: over the faces of a B-spline outline, the volumes of whole
bodies are integrated less exactly than that check allows. A size that
cannot fit fails with its message in words.

At a cylindrical wall the material past it is the region outside a
cylinder that goes round the axis exactly as the wall's surface does, from
the same seam, so that the pieces the cut leaves of the wall join into one
face again (a cylinder going round the other way, as on a round extrusion
whose side's axis points downwards, would leave the wall in two faces at
one end of the arc where the lower top ends at an obtuse angle, and the
dressup fails there: "two faces met round the vertex share no edge").
`geometry/src/dressup.cpp#wall_end` finds such an end. The end-face form
that checks a dressup the kernel ran past an end face
(`ended_where_run_past`) leaves it out. With `MITCAD_TRACE_END_PLANES`
set, the build of a chain ended on end planes or walls writes to the
standard error the step at which it gives up.

At wall ends the dressup runs on the one piece of the cleared body that
holds every picked edge; the other pieces (where the two ends' regions
meet across the overhang and cut its far part off) are put back after the
material taken off and count as part of that material: the dressup must
not reach into them, and the result must add exactly what was put back.
The booleans these checks measure with leave their shapes as they are
(the dressed body shares faces and edges with the input, which the
geometry kernel's default booleans could change in place). Code:
`ended_on_end_planes_within` in `geometry/src/dressup.cpp`.

Two stacked offset cylinders: two round extrusions of 50 mm diameter, each
20 mm high, the upper one standing on the lower one's top with its centre
on the lower one's rim, the concave arc where the upper side meets the
lower top rounded or bevelled. At the arc's ends the lower top narrows to a
point, and the dressup runs past that point onto the lower extrusion's
side. Every size builds through the wall ends: roundings of 0.5 to 20 mm
and bevels of 2 to 20 mm, each one valid closed solid that adds exactly
the section swept round the upper axis within the lower cylinder. A
rounding larger than the upper side is high, such as 21 mm against 20 mm,
builds too: its ball does not touch the upper side and rolls on the rim of
the upper top face, as it does round a whole boss. The upper side between
the edge and that rim is covered, and the rounding ends at the rim, exactly
a ball of that radius. A second body with blunter points (circles 40 mm in
diameter and 24 mm apart, each 10 mm high) builds at 8 mm too, for both
the rounding and the bevel.

Tests: `geometry.fillet_offset_cylinders` rebuilds a reported picture: a
round extrusion of radius 20, 10 high, with a second extrusion 10 high on
it. It covers the arc layouts with the lower top ending at 74 degrees and
at 105 degrees and a closed B-spline outline; a probe of each step on the
cleared body is printed for the log. A 2 mm Fillet and a 1.5 mm Chamfer
(Equal Distance, Tangent Chain on) must each build one valid closed solid
that keeps the whole input. The material added must lie inside the lower
cylinder, and both ends of the dressup must lie on a face of that
cylinder. The volume added must be close to the section swept along the
edge. A 12 mm size, more than the upper extrusion's height, either builds
or fails in words, never with the message that the result is not a closed
solid. `geometry.fillet_stacked_cylinders`
(`geometry/tests/test_fillet_stacked_cylinders.cpp`) covers the stacked
cylinders at every size above, the second body at roundings of 0.5 to
8 mm and bevels of 1 to 8 mm, and sizes larger than the upper side is
high (21 mm, on the second body 12 mm): the roundings, rolled on the upper
top's rim, at their exact volume, and the bevels, which are refused in
words with no names or ids. It checks that each result keeps all of the input in two ways: it
cuts the input out of the result and checks that what is left is exactly
the volume added, all inside the lower cylinder, and it classifies a grid
of points inside the input against the result. It does not cut the result
out of the input: when every face of the result lies on or beyond the
input's faces and the two share none, that cut is a weak case for the
geometry kernel (for the second body's 8 mm results it leaves more than
the whole input, though those results are valid and exact).
`geometry.fillet_crossing_outlines` covers two extrusions from one sketch
of crossing outlines, 30 mm in diameter and 15 mm apart, 10 mm high each,
drawn as circles (roundings of 0.5 to 12 mm, bevels of 2 to 10 mm), and a
circle with a closed B-spline outline in two pieces.

### A seam beside a corner of the edges

A face that goes round an axis has a seam, the line where its surface closes
on itself, and a rim of it is cut in two there. Where a fillet or chamfer goes
along that rim up to a corner, such as a notch's, and the seam lies nearer to
the corner than the fillet or chamfer reaches, the geometry kernel looks for
the corner on the short piece alone. It then builds nothing, or a solid turned
inside out, which healing can make valid with a wrong volume. So where a seam
ends on the edges' chain:

- a result that is not valid is not healed at first;
- where the build fails, it is made again, at the same size, on the body with
  the seams moved away that lie within twice its reach of another edge of
  their face: the same points on every face, and the new faces named after the
  body's own edges;
- where that fails too, everything goes on as without this.

Not for fillets whose size varies along the chain, nor asymmetric, curvature
continuous or weighted ones. An edge that Tangent Chain is off for and
that runs on, where the seam was, into one that is not selected keeps its seam.
Where the wall was left in two faces that meet along the old seam (MitCad's own
cuts join them, a body from a file may have them), those are joined for the
build, as any faces on one surface at the edges' ends.

Code: `over_near_seams` in `geometry/src/dressup.cpp`,
`seams_moved_from_near_edges` in `geometry/src/moved_seams.cpp`. Test:
`geometry.dressup_seam_beside_notch`.

### A side cut along its seam

A cylinder, or a cylinder whose side is drafted into a cone, cut flat
along the line of its side's seam (the sketch's x axis of a Cylinder) from
the top down to a step: Fillet of the edge between the top and the cut
face builds at any radius the two faces have room for, 0.001 mm as well,
and the edge chamfers. Every Cut, Join and Intersect gives an edge that a
face uses once the one curve of its use (a cut that keeps a piece of the
seam line with both of the seam's curves on the side would make the
rounding take the piece for a seam, its end on the side a whole turn away
from the side's outline). An edge that two faces on the same surface use
keeps both curves, one for each face. A dressup whose result is not a
valid solid says what the checker found in words ([Checks of the
result](#checks-of-the-result)).

Shell on such a body: the side keeps its seam below the step and the
cut's edge on the same line above it, the three meeting at one vertex with
the step's and the cut face's edges. The offsets of the step and the cut
face would move their corner off that line, so Shell first turns the seam
of such a face away from the cut (the same points, the faces' names kept;
`seams_moved_from_lone_edges` in `geometry/src/moved_seams.cpp`, called by
`shell` in `geometry/src/faceops.cpp`): Shell with the top removed or with
the cut face removed builds a wall of the given thickness, with the draft
and without it.

Code: `single_curve_seams` in `geometry/src/boolean.cpp`. Tests:
`geometry.cut_along_side_seam` (the cut through the seam and 0.5 mm beside
it, and the geometry kernel's rounding of each),
`geometry.invalid_boolean_words` (the words),
`cli.shell_drafted_cylinder_cut_along_seam` (the shape rebuilt: Shell
Inside 2 with either face removed, Chamfer 1, each of the exact volume;
then Shell 1 Rounded with the top removed, without the draft and with it,
of the geometry kernel's volume).

### Sheet corners away from bends

An ordinary `fillet` of constant radii, or `chamfer` of equal distances,
on a valid sheet whose edges are all thickness edges at panel corners
(`sheet_reference` names each as a `corner`, with `straight: true`) rounds
or bevels them in the developed outline as
[sheet_corner_round](#sheet_corner_round) and `sheet_corner_chamfer` do:
beside a bend with a warning (`Fillet1 rounds a corner beside a bend:
rounded through the thickness in the sheet's flat outline, as Corner
Round does`, `bevels … as Corner Chamfer does`; the sheet-metal
reference's sheet rules), and away from every bend, when each corner lies between two straight
boundaries of its panel that no seam or bend tangent line joins, without
one: for example the inside corners at the back of a flange's rectangular
relief. The body stays a sheet: `sheet_state` is `valid`, `sheet_unfold`,
`sheet_refold`, `sheet_bend`, `sheet_fold`, `sheet_perforate`,
`flat_pattern`, `export_flat_pattern_dxf`, the `bend_table`, a drawing's
Flat Pattern view and a nested cut sheet have the rounded or bevelled
corners. The result is the ordinary feature's own shape, so the feature
does not warn. A round or bevel larger than the corner's sides fails with
the limit in words (`Fillet1 cannot round a corner of the sheet through
its thickness: the round is larger than the sides of the corner allow;
make it smaller.`, `… cannot bevel … the chamfer is longer than …`).
Corners on a seam or a bend's tangent line (other than the corner beside a
bend), or on an arc, and selections with an edge of a face's surface take
the ordinary feature, re-derived by the sheet-domain adapter or kept as an
overlay.

When such a Fillet or Chamfer, every edge of it between two walls of one
panel, is kept as an overlay, the developed-form refusal (Unfold, Refold,
Bend, Fold, Perforate, the Flat Pattern and its exports) reads `… needs
the sheet's developed form, but Fillet1 rounds corners through the
thickness that the sheet's flat outline could not take, so they cannot be
flattened; Corner Round on the same corners says why` (`bevels …; Corner
Chamfer on the same corners says why`); a selection with a surface edge
keeps `rounds edges of the sheet's faces`.

Code: `dressup_corners` and `corner_limit`
(`core/model/src/sheet/folded/corners.rs`), `EdgeChange::of` and
`thickness_corners` (`core/model/src/sheet.rs`). Tests:
`cli.sheet_relief_corner_fillet` (two rounds of a relief: Flat Pattern, DXF,
bend table, drawing view, cut
sheet, Unfold and Refold, after reopening), `cli.sheet_relief_corner_cases`
(one or two corners, Fillet and Chamfer, oversized, a mixed selection,
then Fold, Perforate and Bend), and
`corners_through_the_thickness_kept_as_an_overlay_are_refused_as_corners`
(`core/model/src/sheet/folded/develop_tests.rs`).

### A sheet rim ending at a bend line

A Fillet or Chamfer whose chain of edges ends where both faces of its last
edge go on across a straight crease each into a face beyond, at least one
of them tangentially, and the edge carries on between those two faces,
ends on the plane through the two creases. This is a sheet's rim at a bend
line: the cap runs on into the bend's cap and the side into the bend's
side, and the rim's tangent chain stops there because the side turns
slightly at the bend line, or because Tangent Chain is off. Where the
geometry kernel cannot end the dressup there itself, it is built as at a
chain ending against a plane (`ended_on_end_planes`; [Narrow faces taken
away](#narrow-faces-taken-away)): the material past the plane near the end
is taken off, the edges are dressed, and the material is put back. The
dressup stops at the bend line with a small step, at its full size, and
the bend's rim is left as it is. `geometry/src/dressup.cpp#crease_end`
finds such an end; the end-face form that checks a dressup the kernel ran
past an end face (`ended_where_run_past`) leaves it out.

With Tangent Chain off, a picked edge whose rim runs on smoothly across
such a bend line into an edge that is not picked ends on the same plane.
The partial chain's other endings (the kernel's own ends, the face end,
run-out and flat end over the whole chain) are tried first. Only where
they all fail does `over_partial_chains` dress the picks on the body with
the material past the crease planes taken off near the vertices
(`ended_on_end_planes` with the sets as asked), then put the material
back. The result is taken only when it dresses every picked edge and none
of the chain's other edges. The material put back at such an end is
checked where the result and the dressed body differ (nothing of the
dressed body lost, the material put back added), as at a wall end, not by
the whole bodies' volumes: where the region past the plane cuts the next
bend's free-form side, integrating the whole bodies' volumes is off by
more than the check allows.

Test: `cli.sheet_rim_dressup_reported.<part>` (`github-1300/` under
`MITCAD_MITCAD_REPORTED`, never committed; skipped without it) picks the
outer rim of the sloping wall and its upper bend by geometry. Chamfer and
Fillet of 0.5 mm with Tangent Chain on dress the whole chain, and with it
off only the two picks. Both are checked in preview, on OK and after save
and reopen. A 10 mm Fillet of the 2 mm sheet is refused in words, with its
places.

## Fillet radius seen from the side

A fillet round a turned part (a torus face, say between a boss and a
flange) seen from the side, its axis in the view's plane, has no model
edge along most of its outline. Its outline either side of the axis is
an arc of its tube: the circle of its minor radius in the plane of the
axis and the view's across, between the tube's angles at the face's two
ends (the circles round the axis that bound it; the shorter way round),
where the face reaches round its axis. Each side is a pick of its own,
`{"body", "face", "side": [x, y, z]}`: `side` a direction from the axis
that way in the body's coordinates, so it keeps its side when the model
or the view changes (the outline on the side nearest it). It is seen as
an arc (`"seen": "circle"`), so the Radius type, Auto and Diameter take
it: Auto makes a radius of the fillet's. A torus face picked without
`side` is refused (`a rounded face is picked on one side of its axis`);
one whose ends are not two circles round its axis offers no outline.

**Auto on a small arc.** With no `type` (`want` `dimension` or `any`), a
point within 2 mm of paper comes first, except an edge's end (not a
centre) when an arc or a circle is nearer the click than it by more than
0.25 mm: the arc is then picked. A small fillet's arc lies within 2 mm of
its edges' ends almost everywhere; a click on it picks the arc, a click
at an end the end.

**The arrow on its leader.** A radius seen end on has one arrow, its tip
on the arc at the end of the line that reaches it, pointing along that
line's last segment, on the sheet and in every export alike:
- its text inside the circle: a line from the centre out to the rim
  towards the text (an arc's nearer end when its sweep misses that way),
  the arrow on it pointing out;
- its text outside, the arc there: a leader from the text straight to
  the rim, the arrow on it pointing in (no line from the centre);
- its text outside on the arc's hollow side (the sweep misses the text's
  way but takes the opposite one, as a fillet in an inside corner with
  its text beyond the fillet's centre): a leader from the text through
  the centre to the rim opposite, the arrow on it pointing out;
- otherwise: a leader from the text to a bend 5 mm of paper
  (`RADIAL_LEADER`) out from the arc's nearer end, in radially from
  there to that end, the arrow on it pointing in.

A diameter keeps its line across with an arrow at each end pointing
out, run on from the rim to its text; beyond an arc's sweep from the
arc's nearer end, out radially 5 mm before it bends to the text.

Code: `core/model-drawing/src/annotate.rs` (`TorusFace`,
`BodyGeometry::tori`, `round`), `core/model/src/drawing/annotate_def.rs`
(`ViewPick::side`), `core/model-api/src/drawing_annotations.rs`
(`seen_torus`, `torus_span`, `torus_reaches`, `pick_at`). Tests:
`core/model-drawing/src/annotate.rs`
(`a_radius_arrow_sits_on_its_leader_wherever_its_text_is`: each quarter
arc, half an arc and a whole circle of 1.5, the text in each quadrant
near and far, and the text inside a circle of 20: one arrow, its tip on
the arc within 0.01 mm, along the leader's last segment within half a
degree, the leader reaching the text),
`core/model-tests/drawing-views/src/fillet_radius_tests.rs` (a fillet of
1.5 between a boss and a flange seen from the front: Auto on its arc on
the right, 1.15 mm from a seam's end, and on the left each a radius of
1.5; the seam's end itself a point; a side-less pick refused).
`tools/look-drawing-radius-leader.sh` draws the cases as pictures.

## Draft refusals at features on the edge

Where the kernel's draft fails without a cause (`draft failed; the
neighboring faces cannot follow the drafted faces`) and the draft's way
past features standing at the drafted faces' edge ("Features standing on
or cut into the body near the drafted faces", in the face features'
reference) fails too, the refusal adds why that way fails: `…, and a
feature standing at their edge cannot be taken away to draft the body
without it: the faces around it cannot be grown to close the body where
it stood`, `… cannot be taken away without taking the drafted faces with
it`, `… cannot be taken away without changing the body beyond it`, `…
cannot be told apart from the body to be put back after the draft`, `… is
not what stops it: with the feature taken away, the drafted faces cannot
be tilted either`, `… cannot be cut out of the drafted faces again after
the draft`, `… cannot be joined to the drafted faces again after the
draft`. A failure in words of its own (a rounding in the tangent chain, a
side that narrows to a point) stays as it is.

Code: `geometry/src/draft_cutouts.cpp` (`draft_past_features`'s `why`),
`geometry/src/faceops.cpp` (`draft`). Test:
`geometry.overhanging_boss_words` (a plate with a boss overhanging the
top's rim by 0.000001 mm at the outline's closing point, drafted: built,
or refused in these words, never the bare text without a cause).

## Square notches rounded with a variable radius

<!-- mcp: internal -->

A square notch centred on a cylinder's top rim, the top's outer loop
rounded with a variable radius whose side walls' roundings run past the
rim, is rounded: the rim's rounding cuts the walls' roundings off, mitred
(an OCCT port patch,
`third_party/vcpkg-ports/docs/square-notch-variable-cylinders-hollowed-3500.md`).
A square notch cut through a hollowed body's wall into its hollow, the
top's loop rounded with a radius larger than the top is thick, is rounded
too: the back edge's rounding takes the back face (as high as the top is
thick) away and meets the hollow's ceiling, as any fillet wider than the
face beside its edge meets the face beyond. Tests:
`cli.fillet_square_notch_variable_hollowed`, `geometry.port.3500`.

## A concave rounding run on past its end

A `fillet` on concave edges, each a line between two planes, can run
its fill on past an end along the edge's line, as a convex rounding
runs on ([A rounding carried on along its
face](#a-rounding-carried-on-along-its-face)).
For example, a channel's floor and outer
wall rounded with 9. The channel ends at a wall 1 thick with a slot
through it that reaches the floor in front of the rounding, then a gap
1 wide and a block. The geometry kernel ends the rounding against the end
wall. The design's stored body has the rounding run on straight through
the slot, over the end wall's top and across the gap up to the block. The
end wall's faces beside the slot are cut down to the rounding.

`geometry/src/dressup.cpp#filled_on_past_ends` builds it with the
kernel's own rounding. Past each such end it clears the corner between
the two planes, continued along the edge's line, of material. That corner
reaches as far as it holds air joined on from the end, and a little
further into the material that stops it. The edge, carried on through the
cleared space, is rounded, and the material taken out is put back. The
result must add more than the kernel's rounding, be the same outside the
spaces, and be one valid closed solid. Its faces are named as the
kernel's rounding names them.

The kernel may also fail the rounding at its size, because the end face
does not reach across the rounding's section where the slot opens it.
Then the rounding is first ended on the end face's plane
(`ended_on_end_planes`) or built over narrow faces continued, and its
fill is run on from that result in the same way
(`filled_on_where_built`). In the cleared body, an end the kernel still
cannot close (the channel's start wall) is ended on its plane.

An end counts only where all of these hold:

- no other selected edge meets the edge at the end;
- air in the rounding's corner past the plane through the end, square to
  the edge, touches that plane and has a face on one of the edge's two
  planes there: the floor goes on past the end;
- the run ends in the body's material;
- the body's material lies behind both of the edge's planes along the
  whole run: both walls go on;
- no edge of the body lies on the edge's line past the end within the
  run.

Points just past each end, behind both planes, are classified before any
boolean on the body. An end where a face's wall stops (a rib's side, a
ledge's top) is refused at once. Otherwise, a fillet of many such ends on
a large body (a box floor's ribs rounded against its walls, 900 faces)
spends seconds per end on booleans that cannot lead to a result.

Where the slot stops short of the floor, the rounding ends against the
end wall, as the kernel builds it. Where the wall beside the rounding
ends at the end wall's back (a rib 1 thick with a gap behind it), the
kernel's end stays too. The stored body there turns the rounding's
section round the rib's end and cuts the rib's far face; such an end is
not built, and the kernel's end stays. `MITCAD_TRACE_END_PLANES` traces
the steps ("filled on: …"). The fillet's fields are the same.

Where no face of the body reaches into the corner just past an end and a
point there lies in the material (a pocket's upright corner ending on a
flat floor at right angles to it), no air touches the end's plane, and
the corner's boolean through the body is not run. Where the corner is not
told so, that boolean runs on the body's part near the ends, a stretch past
the end first (six times the cleared corner's width); over the whole run
only where the air and the walls behind both planes go on to the stretch's
end. The trace says why it runs: the first face that reaches into it, its kind
and how far past the end's plane, a flat face's angle to the edge's line
and distance from the end, or that the corner is air ("filled on: the
corner past the end not told material only, the boolean runs: …").

Test: `geometry.fillet_filled_past_end`
(`geometry/tests/test_fillet_filled_past_end.cpp`). It builds such a
channel with a rib, a slot reaching the floor at the far end and one
stopping 0.8 above it at the start. The outer rounding's volume must be
exact within 1e-5 against the body joined with the rounding's fill made
apart, from the start wall into the block. The rib-side rounding, alone
and with the outer one, must leave the far slot and the gap behind the
rib as they were.

## Narrow faces by the rounding's reach

A fillet wider than a face beside its edge takes that face away
(the ways past narrow faces). A face counts as narrow only where its far
edge lies within the rounding's reach at its nearest place of the edge:
r tan(a / 2) there, a the angle between the faces' normals at that
place, at least the radius. That reach is capped by the selection's
largest reach (the largest over every edge, measured at the ends and the
middle of each), which also bounds the search for the space past the far
edges. A chain where a slanted cylinder runs nearly tangent into a loft
at one spot reaches 6.9 mm along its faces with a rounding of 1 mm at
that spot only: a face along the rest of the chain, wider than the
rounding reaches beside it, is not named. Where the reach changes along
the edge, the refusal's places hold the place of the edge where the
rounding reaches past the far edge (a point), its detail that point. A
chamfer's reach is its leg on each face.

Where the geometry kernel fails with no narrow face, a fillet's error
never shows the kernel's raw text (`fillet: TopoDS_Builder::Add`). Its
message says that the geometry kernel cannot build the rounding of the
selected edges, with those edges as places. Where their faces meet at
under 30 degrees somewhere, it names the angle and how far the rounding
reaches there, that place painted. The opening clause (`fillet failed; `,
`fillet: `) stays and the kernel's text goes to the detail. An exception
of the kernel's own inside the fillet runs the ways round a failure and
the search for a cause as any other failure.

Code: `place_reach`, `narrow_face_where`, `past_narrow_faces`,
`kernel_failure_as_error` and `kernel_text_worded` (`geometry/src/dressup.cpp`),
`overflow_failure` with its `OverflowReachAt` and `reached_across`
(`geometry/src/cutouts.cpp`). Tests: `geometry.narrow_reach_by_place`
(`geometry/tests/test_narrow_reach_by_place.cpp`): on a wall 3 thick, a
face is named only where the reach at its place passes its far edge, that
place painted, never beyond the contact given.
`cli.fillet_sharp_spot_chain_reported.cleaned` runs on the cleaned reported
design, skipped without it (`tools/cli/fillet-sharp-spot-chain-reported-test.py`):
the chain between the loft and the cylinder at 1 and 3 mm builds.

## A small rounding over a larger one

Where a smaller rounding ends at a vertex beside a larger one that ends
short of it, the smaller one's ball rides over the larger one's blend
towards the vertex. It goes on to the furthest section it reaches. Where
its contact there comes down to the larger rounding's contact with the
face at the end like a square root (a fold), the ride ends on that exact
section. The kernel finds the furthest section by walking alone and
approximates only the ride that ends on the fold (port patch 5461).
Before, it approximated the surface of each of the search's some 30
tries, and those near the fold ran to thousands of pieces and failed, a
second or two each. Two such corners of a reported design's rounding (48
and 56 edges, radii 0.5 to 5) now build in under a second instead of
12-18 s, with the same faces and volume. A ride whose end is not a fold
is searched as before.

## A rounding larger than its face

A fillet's rolling ball touches each face beside its edge r tan(a/2)
from the edge (a the angle between the faces' normals; r at a right
angle), measured straight across the edge along the face. Where the face
ends nearer than that at a sharp edge, no ball of the radius touches both
faces within them: a pocket's wall shallower than the radius ends at its
floor, the top beside a pocket ends at a neighbouring pocket's rim or at
the body's side. A fillet that fails so says it in words:
`fillet failed; the rounding is larger than the face beside its edge: the
face ends D mm from the edge, where it meets another face in an inside
corner (as a pocket's floor); at most N mm fits`, or `… at an outside
edge (as a neighboring pocket's rim or the body's side) …`, or, where
the face's far edge is rounded with it, `the face is only D mm wide
between the edge and another edge rounded with it` (both radii scaled
alike for the N that fits). N is rounded down to a thousandth. Its places
are the chain's edge, the face, the edge the face ends at and the point
where it ends; the detail names them, the reach, and the geometry
kernel's own words (an import reads whether they name a vertex).

The face is looked at from the middle of each edge of the chain
(Tangent Chain on: the chain; off: the selection; at most 48 edges),
straight across the edge along the face, where that line stays on the
face's surface (planes, and the walls of extrusions across their rims). A
face that runs on tangentially into the next (a top into a rounded outer
edge) does not end there: the ball rolls on. Constant sets only. Only
failures that name no cause of their own are said so: the corner's
failure (`cannot end the rounding at a vertex`), the kernel's failures
along the edges without a cause, a result that ran past the face beside
its edge, and the kernel's raw text; the tightest bend's refusal (see
"Across a jog where a chain breaks") is looked at first, and refusals that
already say what fits and fillets that build are not changed.

The same two measurements come before the retry with a size 0.1 % smaller,
which a failure at the exact size is followed by
([Narrow faces taken away](#narrow-faces-taken-away)). That retry is for a
size that takes a face away exactly. Where the size asked for is larger
than fits by more than 0.000001 mm, on the face with the least room or at
the tightest bend, and the smaller one would fit there, the smaller one is
not built: a fillet fails in the words above or the tightest bend's, a
chamfer with `chamfer failed; the chamfer is wider than the face beside its
edge: …; at most N mm fits` (`another edge beveled with it`; two distances:
`at most N mm and M mm fit`; a distance and an angle: `fits as Distance at
this angle`; a chord length: `fits as Chord Length`). A block of 20 mm
rounded on all its edges by 10.01, or a cylinder of radius 10 whose rim is,
is refused with `at most 10 mm fits`; at 10 both are built. Where the
smaller size does not fit either, the dressup goes on past a narrow face at
both sizes, and the retry stays. All edges of the chain are looked at here,
and all sets: a radius that varies along the chain counts with the smallest
it has on the whole chain (its refusal names no size), and one with radii
between its ends is not looked at. A rolling ball's contact is known only
where the edge's other face runs straight away from the edge (a plane, a
cylinder's side along its axis); other faces are not looked at, and the
retry follows there. Code: `rounding_larger_than_fits`,
`bevel_larger_than_fits`, `with_shrink_retry` in
`geometry/src/dressup.cpp`. Test: `geometry.fillet_larger_than_fits`.

Code: `geometry/src/dressup_wall.cpp` (`wall_room`),
`geometry/src/dressup.cpp` (`rounding_past_wall`, `wall_may_explain`).
Tests: `geometry.fillet_pocket_wall_room`
(`geometry/tests/test_fillet_pocket_wall_room.cpp`): the geometry kernel
builds Fillet 2 on a pocket's rim 1.5 mm deep and beside a second pocket
1.2 mm away, one sharp-cornered pocket's rim edge or its whole rim and a
rounded-end pocket's whole rim (one valid solid each: the rounding runs
on over the floor or into the neighbour's wall), so these are not
refused. Where the kernel fails such a fillet at a corner, its refusal
names the floor 1.5 mm from the rim and 1.5 mm fitting, or the
neighbour's rim and 1.2 mm fitting; Fillet 1.4 is not refused
(`detail::fillet_wall_refusal`, the words `fillet()` gives after a
failure).
`cli.fillet_letter_pockets_reported` rounds the reported STEP model's
third letter with 4 mm: built, or refused in these words or the tightest
bend's with a radius that fits.

## Roundings wider than a narrow face

Two convex roundings of a strip between parallel faces
(both rims of a plate's side face: a plane face of four edges, the faces
beyond its two edges parallel, the two edges at one angle with it, the
edges joining them at its ends not rounded in the same fillet) that
together reach across it meet on the strip's middle line at every radius
above half its width: each ball touches its own face beyond its edge and
passes through the line halfway between the two edges, and the strip
vanishes. The section is symmetric about the strip's middle plane, the
same in either order of the edges, and changes continuously with the
radius: a plate 40 x 20 x 2, both rims of a 20 mm side, 1593.047 mm3 with
0.9 (two roundings beside each other), 1591.416 with 1, 1588.355 with
1.2, 1584.682 with 1.5, 1579.939 with 1.99, 1579.853 with 2 (20.147 taken,
each rounding touching the top or the bottom sqrt(3) from the edge) and
1572.507 with 3. Concave strips (a slot's floor) and chamfers keep the
older rides.

The fillet's field `narrow_face_ride` says how such roundings meet:

```json
{"type": "fillet", "body": "F1.b0", "edges": ["E{F1:side1|F1:top}", "E{F1:bottom|F1:side1}"],
 "radius": 1.5, "narrow_face_ride": "contact_line"}
```

- `middle_line`: the middle line, as above. A fillet added or edited by a
  command without the field gets it.
- `contact_line`: between half and the full width of the strip the later
  rounding rolls on the earlier one's contact line on it (port patch
  0016), lopsided and in the order of the edges (1586.906 on the plate
  with 1.5); from the full width on, the middle line (5276). The `.f3d`
  import writes it on every fillet it reads, whose stored bodies are
  built so. A fillet that has it keeps it through an edit that leaves the
  field out (the Fillet panel has no input for it and sends it back as it
  was loaded).
- Left out (a fillet saved before the field existed): `contact_line`,
  until the fillet is edited, so that saved designs keep their bodies.

The middle line is for two roundings that reach in across the strip by
the same amount. Where two selected edges on opposite sides of a plane
face of four edges reach in by different amounts (different radii, or
faces at other angles), the roundings would not meet on its middle line:
that fillet takes the contact line whatever the field says (a wall's top
2 wide rounded with 1.5 on one side and 0.8 on the other is built as
before the middle line became the default).

Where such a strip's rounding meets another selected edge at a corner
whose third edge stays sharp (the strip's two rims and an upright edge at
its end; the rims of two sides meeting at an upright edge left sharp; the
eight rims of a plate's top and bottom), each rounding is built against
the original faces and the results are intersected: the two rims of each
such strip are rounded together on the body, the other selected edges
together, and the material every group takes away is taken away together
(their results' common, the faces' names carried through from each). At
the corner the strip's pointed section and the other rounding cut each
other; the result is the same in either order of the edges and lies
within the body. On the plate with 2: the rims of side1 and the upright
edge side0/side1 1579.065, with both upright edges of side1 1578.278, the
rims of side0 and side1 1540.381, the eight rims 1482.408. Only for
constant radii with rolling ball corners and no setbacks asked for.
Where every edge at such a corner is rounded (the rims of two sides and
the upright edge between them, all twelve edges of a plate), the pointed
section is swept round the rounded corner: see "A pointed section swept
round a corner" below. Other corners where every
edge is rounded are not built here: what the geometry kernel builds
there follows, and the checks below refuse it where it does not close
cleanly or leaves a rim sharp. Where a rim's tangent chain runs on into
a rounding made before (the rims of side1 rounded with Tangent Chain on
after the rims of side0 were rounded with 2), the two roundings meet on
side1's middle line along the whole chain: see "Strip rims running into
earlier roundings" below. With Tangent Chain off the
rims of side1 alone are rounded, each ending against the earlier
rounding, and the result lies within the plate.

The outermost fillet checks its result last (after the check of edges
left sharp): it fails, never returns a body as done, where the body was
closed solids and the result is not. Where two of its roundings reach
across a face too narrow for them, where the kernel's sections leave gaps
that it covers with tolerances, it also fails where a vertex's or an
edge's tolerance grew over the body's largest by more than a fifth of the
fillet's size (its smallest radius, or the narrowest face beside a
selected edge where narrower; at least 0.001 mm), or where an edge's
curve ends off its vertex by more than the vertex's tolerance or by more
than that share (on the plate with 2 the kernel's corners had tolerances
of 0.9 to 2 mm, edges running 1.22 mm past their vertices). Elsewhere a
grown tolerance is not refused: results the kernel builds well grow by as
much (0.6 mm on a nut's rounding, 0.86 mm on an imported rounding of 2).
Nor under the contact-line ride (`narrow_face_ride: contact_line`, a
fillet saved without the field, or unequal roundings across a face): the
bodies stored in `.f3d` designs have such tolerances across narrow faces
too (0.15 to 0.46 mm on faces 0.14 to 0.76 mm wide).

What every fillet of MitCad's own refuses, whatever its ride and its
faces, is a malformed result: an edge whose curve ends away
from its vertex by more than a fifth of the fillet's smallest radius (at
least 0.001 mm) beyond the farthest such end of the body it rounds. The
reported plates' fillets saved before the middle line (Fillet2 to
Fillet7 at 2, on the contact line with the kernel's corners) had curves
running 0.612 to 1.224 mm past their vertices, the body reaching
1.224 mm out of its plate: they now fail in words, and editing one gives
it the middle line. A saved fillet whose section is clean keeps it. A
result whose curves end at their vertices and whose tolerances only grew
stays ok: a tolerance alone is the kernel's own. The detail for agents
gives how far the farthest curve ends off its vertex and how far that
curve lies from its curves on its faces.

An importer's fillet (in an importer's document, its join tolerance set,
on the contact line: `Kernel::fillet_as_imported`) keeps such a result,
as the bodies stored in the file have it: it says so among the
feature's infos ("the rounding is kept as the bodies stored in the
imported file have it, although its edges end up to 1.2 mm away from
where they meet"), and the import's trace records it with the item. A
result left open fails there too.

Where a face is too narrow, the message is the narrow face's with the
largest radius that fits and `the rounded body would not close cleanly
where they meet` (also under the contact-line ride, where the curves'
ends are the cause); else `the rounding of the selected edges cannot be
built cleanly: its faces would not meet where they end; a smaller radius
may help`. No edge is named in the words: the
selected edges near what is wrong are the error's places, painted while
the pointer is over the message; the detail for agents names them and
what was found (a tolerance, a gap).

Code: `ChFi3d_Builder::RideOnContactLines`, `convexRoundingsOn` and the
ride in `ChFi3d_Builder::Compute`
(`third_party/vcpkg-ports/opencascade/5622-chfi3d-roundings-of-a-narrow-face-meet-on-its-middle-line-also-where-a-ride-has-width.patch`);
`ContactLineRidesScope` (`geometry/include/mitcad/geometry/dressup.hpp`)
and `ride_as_asked` on every fillet maker of the geometry library;
`overlapping_strips`, `strips_rounded_apart` and `refuse_unclean_result`
(`geometry/src/dressup.cpp`); `NarrowFaceRide`, `FilletDef::settle_ride`
(`core/model/src/features/fillet.rs`, `Document::resolve`);
`Kernel::fillet_on_contact_lines`; `ImporterFilletScope` and
`Kernel::fillet_as_imported`. Tests: `geometry.port.5622`,
`geometry.port.0016` and `geometry.port.5276` (with the contact line),
`geometry.fillet_narrow_strip_corners` (the reported plates at 2 and 0.9,
the drag, the check of an unclean result, the plates as saved on the
contact line and as an importer's, unequal roundings across side1, a
curve ending off its vertex), `geometry.fillet_plate_rims`,
`cli.fillet_narrow_strip_middle_line` (the drag, the field through edits,
two sides in Fillets of their own, with Tangent Chain off and on),
`core.model.files` (`import_notes_tests.rs`: an importer's fillets on the
contact line).

## A pointed section swept round a corner

Where the rims of strips rounded wider than themselves (the previous
section's strips) meet at corners where every edge is rounded, the two
strips joined there by an upright edge rounded in the same fillet, the
strips and those uprights are one chain, and the pointed section goes on
round the rounded corner: the continuous counterpart of an ordinary
rounding's ball corner. The ball of the rims' radius r stays tangent to
its own face beyond the rim and passes through the strip's middle line,
d = sqrt(r^2 - (r - t / 2)^2) in from the strip (t its width); round the
corner that ball rolls about the upright's axis, a torus of major radius
R - d (R the upright's radius) and minor radius r. On a plate 40 x 20 x 2
with every edge rounded with 2: torus patches of major radius
2 - sqrt(3) = 0.268 meeting in a circle on the middle plane, a 0.268 mm
quarter circle left at each corner of the top. Volumes on that plate with
2 (the plate's horizontal sections integrated): the rims of two sides and
the upright edge between them 1539.353 mm3; those with the two other
upright edges of the two sides (their corners by the corner rule above)
1537.777; all twelve edges 1478.294. All twelve edges with 1.2 give
1529.835, with 1.5 1507.774, with 2.5 1453.526, with 3 1431.323: the
volume continues the ordinary rounding's (1548.118 with 1) without a
jump.

Built only where the chain's strips are planes at right angles to two
parallel planes, the same two for the whole chain (the plate's top and
bottom), the rims along each plane rounded with one radius above half
the width, each upright straight along the planes' normal and rounded
with a radius larger than d of both sides; for constant radii with
rolling ball corners and no setbacks asked for. It is built of the
geometry kernel's own roundings, exactly: the uprights are rounded
first, so that the strips and those roundings are one chain of faces
between the planes; for each plane, the chain's faces of that body are
pushed out by r - d and the other plane by r (the faces beside them
extended, as an offset of some faces), and the rims along the plane are
rounded with r, an ordinary rounding of a tangent chain whose ball is the
pointed section's; the two are intersected (their common, the faces'
names carried through from each). Their roundings cross on the middle
line, the chain's faces vanish, the material pushed out lies outside the
other half. The result is the same in either order of the edges. A chain
joined at a corner to other selected edges whose third edge stays sharp
is intersected with them as by the corner rule. Where a chain is not of
that kind or a step is not built cleanly, the fillet goes on as before:
the geometry kernel's result and the checks of the previous section. Only
on the middle line, as the corner rule: under the contact-line ride (a
fillet saved without `narrow_face_ride`, the `.f3d` import) the geometry
kernel's corners stay as they were built; such a fillet edited by a
command without the field takes the swept corner.

Code: `upright_between_strips`, `strip_chain_rounded`,
`faces_pushed_out` and `strips_rounded_apart` (`geometry/src/dressup.cpp`).
Tests: `geometry.fillet_narrow_strip_corners` (the reported plates at 2,
all twelve edges dragged from 0.9 to 3, each against its volume worked
out from the sections).

## Where a walk along the edges stopped

A fillet or chamfer whose rounding or bevel stops part of the way along its
edges (the geometry kernel could not keep it between the two faces of an
edge, `Failure_Walk`) is refused in words that say which faces are
meant and where it stopped. They say that the computation failed, not that
the rounding is impossible. The person reads "fillet failed;
the rounding along the painted edge (and 13 more edges of its chain) stops
part of the way at the marked point: the geometry kernel could not keep the
rounding between the two faces that meet at the edge there" ("bevel" for
a chamfer). The error's places are the edge where the walk stopped (the
chain's edge nearest the point where it got to), then the chain's other
edges, the two faces that meet at that edge and the point: the panel and
the view paint them and mark the point. The detail names them for agents:
"the rounding along edge E{…} (and 13 more edges of its chain) stops part
of the way on edge E{…} at (x, y, z): the geometry kernel could not keep the
rounding between face F… and face F…, which meet there". Where the kernel
tells no point, the words end "between the two faces that meet at that
edge" and the first edge of the chain stands for it. The text names no
vertex: an import retries it with more of the chain's edges, as before.

Where the rounding stops while its ball rolls on an edge of a face beside
the two (`Failure_WalkOnEdge`), the person reads "the rounding along the
painted edge stops part of the way at the marked point, where it rolls on an
edge of a neighboring face" ("the bevel …, where it reaches an edge of a
neighboring face" for a chamfer). Its places are the chain's edges, the one
nearest the point first, and the point; the detail gives the edge and the
coordinates: "… stops part of the way on edge E{…} at (x, y, z), where it
rolls on an edge of a neighboring face". Where the kernel tells no point, the
words are "stops part of the way where it rolls on an edge of a neighboring
face", with the chain's edges only.

The point is the middle of the rounding's or bevel's contacts at the last
section the walk reached (port patch 5890, `ChFi3d_Builder::WalkStop`,
given by `BRepFilletAPI_MakeFillet::WalkStop` and
`BRepFilletAPI_MakeChamfer::WalkStop`). Where the next piece of the rounding
finds no way on at all, it is the end of the piece before it; where no piece
was walked, it is the place the walk started from, the ball that fits there
(port patch 7055). A rounding for which no start is found has no such point,
and other failures keep their words.

Code: `geometry/src/dressup.cpp` (`walk_failure`, used by `fillet_failure`
and `chamfer_failure`).
Tests: `geometry.suite.fillet_kernel`
(`test_where_a_fillet_stops`: no stop for a fillet that builds or one
without a start; `test_a_rounding_that_stops_on_an_edge_marks_the_point`: a
bar narrowing from 24 to 6, its slanted end's rim rounded with 16.5, the
point among the error's places), `tools/ui-fillet-walk-stop-places-test.sh` (a round bar
of radius 10 whose end is cut off by a plane tilted by 60 degrees: the 17 mm
fillet of that end's rim stops, as a ball of 17 mm rolls round the rim's blunt
tip and not on round the rest, in the Floating and the Docked layout; the
failed fillet edited, the pointer over its panel's error paints the rim's edge,
the two faces and the point). A rim the ball rolls all along rounds, whether
its side is one face or more, meeting tangentially, and whether it is closed or
open: `geometry.port.6599`, `geometry.port.6748`, `geometry.port.6845`. A 2 mm
fillet and a 2 mm chamfer of a 14-edge
tangent chain round a reported drafted plate's bottom, lug and boss build
one solid each:
`cli.fillet_drafted_plate_lug_chain_reported`.
Where the next piece finds no way on: `geometry.port.7055` (narrowing round
bars whose slanted end is rounded wider than a ball rolls all round it: the
stop at the end of the piece walked, or at the start).

## Strip rims running into earlier roundings

Where the two rims of a strip are rounded wider than it (the strips of
"Roundings wider than a narrow face" above) with Tangent Chain on, and
each rim's tangent chain runs on along the strip into arcs it shares with
roundings made before (the rims of a plate's side1 rounded after the rims
of side0 were rounded wider than the plate: side1 then ends in a point
where side0's roundings meet, its edges five), the two roundings meet on
the strip's middle line along the whole chain. Along the straight rims
the ball of the radius r stays tangent to its own face beyond the rim and
passes through the middle line, d = sqrt(r^2 - (r - t / 2)^2) in from the
strip (t its width); along an arc it stays tangent to the earlier
rounding's cylinder (radius R, at least r) and d in from the strip: the
pointed section swept round the cylinder's axis, a torus of major radius
R - r, or where R = r a ball that stays put on that axis. On a plate
40 x 20 x 2 whose side0 and then side1 are rounded with 2: two pieces of
the sphere of 2 about a point of the axis of side0's rounding, sqrt(3) in
from side1, meeting on the middle plane in a quarter circle of radius
sqrt(3) that touches side1's place at one point; the volume 1539.666 mm3
(the full plate, the two pointed sections of 4 pi / 3 - sqrt(3) mm2 along
both sides, and the corner of 5 pi / 6 mm3): the previous section's
corner in the limit where the upright's radius falls to d and the torus's
major radius to 0. With Tangent Chain off the arcs
are not rounded: each rim's rounding ends against the earlier one, their
crossing cylinders leaving a crease at the corner as the corner rule
does (1540.381 on that plate).

Built only for exactly two selected straight rims of one plane face at
right angles to the two parallel planes beyond them, rounded with one
constant radius above half the planes' distance, every edge their chains
take in past them an arc on that face whose other face is a cylinder
about an axis along the face's normal, of at least that radius; for
rolling ball corners and no setbacks asked for, only on the middle line
(not under the contact-line ride).

Where R = r at every such end, the ball stays put along the arcs, and
the geometry kernel's rolling ball has no path there. The corner is known
exactly without one: past the ball's centre both along the rims and
towards the strip, the body is what lies in both rims' balls, two quarter
caps of their spheres, one on the other on the middle plane. The straight
rims are rounded with r as with Tangent Chain off, the corner past the
balls' centres is cut off by its two planes, which cut the roundings in
the great circles the caps end in, and the caps are joined on there, each
sphere going on smoothly from the roundings. The caps' faces are named as
the roundings of the arcs (`F3:fillet(E{F1:side1|F2:fillet(...)})`). The
result is checked by its volume: 2 (1 - pi / 4) times the integral of
r^2 - z^2 from r - t / 2 to r less at each corner than with Tangent Chain
off (0.715 mm3 on the plate above), so that anything else standing in the
corner is not cut away unseen.

Where R > r, it is built of the geometry kernel's own roundings, as the
halves of the previous section: for each rim, the strip is pushed out by
r - d and the faces beyond the other rim's chain (the other plane and its
arcs' cylinders) by max(r - t, 0) + t / 4, so that the ball's contact
with the strip stays a quarter of its width inside it (the faces beside
them extended, as an offset of some faces; not further, so that the edge
where the earlier rounding along this plane meets the pushed one stays
within the part of its cylinder the offset extends that face to), and the
rim is rounded with r, its tangent chain running on into the arcs: an
ordinary rounding whose ball is the pointed section's, at its exact size
only (none of the ways round a failure: a rim rounded 0.1 % smaller would
leave its roundings meeting past the strip's plane). The two are
intersected (their common, the faces' names carried through from each).

Where a step is not built cleanly, the fillet goes on as before: the
geometry kernel's result and the checks of "Roundings wider than a narrow
face", which refuse it in words with the largest radius that fits.

Code: `strip_running_on`, `strip_running_on_rounded`,
`standing_ball_corners`, `strip_round_standing_balls`, `faces_pushed_out`
and `strips_rounded_apart` (`geometry/src/dressup.cpp`). Tests:
`geometry.fillet_narrow_strip_corners` (side0's rims, then side1's with
Tangent Chain on, with 2 in either order and with 1.5: the volume worked
out from the sections, the corner's spheres and their names),
`cli.fillet_narrow_strip_middle_line` (its last case).

## A rounding ending in an earlier rounding

A sharp edge can end in a point where an earlier rounding takes its place:
a slot's ceiling bends down into the slot's end through a rounding, and the
corner between that end and an outer wall is rounded too. The corner face
the two leave narrows to a point on the ceiling's edge with the wall; from
there on it is tangent to the wall and to the bend, its radius growing from
nothing to the earlier rounding's. No sharp edge goes on past that point,
so the edge's tangent chain ends there, with Tangent Chain on or off.

A fillet of the edge rolls on past the point, at its full size: the ball
rests on the wall and on the bend, as it rested on the ceiling, until the
corner face is as wide as the ball, and the earlier rounding's faces cut it
off there. The faces it makes past the point are pieces of the picked
edge's rounding (`F4:fillet(E{…})#0`, `#1`); the earlier rounding keeps its
faces and names, its corner face trimmed.

It is built where the geometry kernel does not build the rounding (it has
no corner for such an end): on the body with the earlier rounding filled
back to its sharp edge, the faces beside it continued along their own
surfaces, where the picked edge goes on tangentially; the space filled is
cut out again afterwards. The earlier rounding is followed from the point
face by face, each with one edge across it, to an edge across which the
next face is not tangent (up to 11 degrees between two faces count as
tangent: a corner face the kernel makes meets its neighbours at a few
degrees). The result must be one closed valid solid no larger than the body
before; otherwise the fillet goes on to its other ways
and refuses in words as before. For convex edges with constant radii (a
radius that changes along the edge is laid out over the chain's length,
which the part past the point would change), any number of such ends in one
fillet.

Code: `fill_ending_roundings` (`geometry/src/ending_roundings.cpp`),
`over_ending_roundings` (`geometry/src/dressup.cpp`). Tests:
`geometry.fillet_ending_in_rounding` (every point of the rounding against
the ball that touches it, on one side and on both),
`cli.fillet_undefined_normal_chain_reported` (a reported design).

## Dressups over holes by a concave edge

A fillet or chamfer of concave edges may be wider than the
distance to holes that open on the flat face beside the edge: a rounding of
8 mm at the foot of a wall with a row of countersinks 3.25 mm from it. The
dressup is built as if the face had no holes, and each hole's walls,
continued out of the face, then cut what the dressup added, and only that:
nothing the body had is taken away. An edge the dressup leaves, or that goes
on where it takes a corner of the body away (a wall's flat top along the
body's end), is one edge, not pieces between points that nothing else meets,
so that the next dressup finds it as one. A bore cuts it straight, a countersink
as its cone, which goes on widening; a wide one cuts the dressup right
through, which then has a piece in each gap between the holes, all named
after the edge (`F7:fillet(…)`, `#2`, …), with the wall bare again inside
each cone.

Holes are inner outlines of the face with only convex edges, their walls at
the face square to it (a bore, a slot of any outline), a cone about its
normal or planes leaning out of it. Others are left to the other ways and
their refusals; for a pin, stud or boss standing on the face see [Material
standing free beside a concave edge](#material-standing-free-beside-a-concave-edge).
The result is taken
where it is one closed solid that nothing of the dressup stands out of;
it is tried only where the geometry kernel's own dressup fails and the ways
past a narrow face ("Roundings wider than a narrow face") and past a
chain's end build none either, so what they build keeps its shape and its
names (a chamfer on an end face narrower than it, round a bore, is built
past that face). Where a rounding's edges are built group by group and one
group leaves a small piece of a face that another left it, the groups are
built again with this way first, and that result is taken where it leaves no
such piece. In place of a rounding that was built, or of a chamfer
the kernel built, it is taken only where that check finds a fault on it: a
rounding narrow enough for the geometry kernel's ball to roll on the
holes' rims keeps that shape, the wall covered in front of each hole (one
of 7 mm at the wall above, 470.179 mm3 added; cut by the cones it would be
454.980).

Selected edges with no hole beside them, which meet none of those that have
one, are built after them on their result: the holes cut nothing of what
those edges add.

A wall with holes beside its foot that goes on tangentially into a round
face along part of its top only (a tube shorter than the wall under it):
built this way, the rounding's ball rests on the round face's surface along
the whole edge, and past the round face's end the wall's flat top cuts the
rounding.
Without such holes, a rounding built with the ball on the wall's plane
continued, cut at the height of the wall's top, stays as it is where the
check finds nothing on it.

Code: `over_openings` and `rounded_beside_no_holes`
(`geometry/src/dressup.cpp`), `fill_openings`, `joined_at_points_left` and
`partly_tangent_far_edges`
(`geometry/src/cutouts.cpp`). Tests: `geometry.fillet_over_countersinks`,
`cli.f3d_reported_symmetric_extent`.

## A rounding taking an earlier one away

A fillet of a straight edge between a flat face and an earlier rounding
along it takes that rounding away where it is narrower there than the new
one reaches, and goes on to the flat face beyond it. The case: a plate's
upper layer, 1 mm high, stands back 1 mm at each side from the lower one;
the upright edges were rounded with 2 through both layers first, which
leaves 1 mm of that rounding at each corner of the upper layer; the upper
layer's upright edges beside those rests are then rounded with 2. No ball
of 2 touches both the side and the rest (only the earlier rounding's own
ball touches the rest all across, and it does not reach the side), so it
touches the side and the plate's front instead: the rounding is the
cylinder 2 from both, tangent to both, as if the upper layer's corner had
been sharp.

At each end of the edge the flat face square to it ends the rounding. The
top is cut along the rounding's circle. The floor of the step between the
layers grows up to that circle: it then ends on both arcs, the earlier
rounding's (kept below the floor) and the new one's, with a short straight
edge on the front between them. The rounding's face is named after the
edge; the faces left keep their names.

The same holds in a pocket, where the body lies on the other side of these
faces and grows by the rounding: a slot with a lip of 1 mm at each side,
its corners rounded with 2 up to the lip first, then the lip's edges beside
those roundings with 2. The lip's underside grows up to both arcs, and the
top the slot opens in up to the new one. A pocket's floor is cut along the
arc, and the face a column stands on grows up to it.

Any constant radius whose contacts lie past both edges of the earlier
rounding's rest is built so, larger or smaller than the earlier one, on
one edge or several. The edge is straight, its ends lie on flat faces
square to it, and the face beyond the earlier rounding is flat; elsewhere
the ways of [Narrow faces taken away](#narrow-faces-taken-away) follow. A
rounding the geometry kernel already builds stays as it is.

The geometry kernel does it (port patch 6217,
`ChFi3d_Builder::PerformOverTakenRounding`). Tests: `geometry.port.6217`
(one side, both, other radii, the earlier rounding between two caps, a
corner of 70 degrees, a slot under a lip; the volumes exact), and the
reported design's rounding and its pattern
(`cli.ipt_edges_pocket_reported`).

## Fillet edges only where the body has them

A set of a [`fillet`](#fillet) takes `optional_edges`, a list of edge
names beside its `edges` and `faces`:

```json
{"type": "fillet", "body": "F2.b0", "sets": [
  {"edges": ["E{F5:side(c1)|F5:start(r{c1})}"],
   "optional_edges": ["E{F2:side(c7)|F5:start(r{c1})}"],
   "size": {"type": "constant", "radius": 2}}]}
```

- An edge listed there is rounded with the set's size where the body has
  it by exactly that name, and left out where it does not: no error, no
  warning, and no search for an edge a sketch change renamed (an edge in
  `edges` the body lacks fails the fillet as before).
- A pattern or mirror that repeats the fillet looks for the copies of
  these edges the same way at each element, by their names only: a copy
  that has the edge rounds it, one that lacks it does not and is not
  listed among the elements where the fillet "is not repeated". A pattern
  of such a fillet is built copy by copy, never as one body copied, as its
  copies may differ from the original.
- An edge is listed once in a fillet, in `edges` or in `optional_edges`; a
  set of `all_edges` lists none.
- An edit (`edit_feature`) that leaves `optional_edges` out keeps those of
  the old sets that share an edge with the new one, but for edges the
  fillet now names itself; the Fillet panel, which has no input for them,
  edits so. An empty list takes them away.

The `.f3d` import writes them: a rounding there may name an edge between
two faces that do not meet in the file's state before it (a fin on a nut
whose top lies above the end of the nut's cylinder), while they do at the
copies a later pattern makes, where the file rounds the edge too. The
import finds the two faces on its own body by the faces of the rounding's
other edges, else by the curve the input stores for the edge, which lies
on both faces, and by the operations the faces' names give; an edge whose
faces these do not tell is left out, as before. A copy where the file kept
the edge leaves it as it is
([Edges circular copies leave alone](solid-features.md#edges-circular-copies-leave-alone)).

Code: `FilletSetDef::optional_edges`, `FilletSetDef::take_optional` and
`FilletDef::settle_optional_edges` (`core/model/src/features/fillet.rs`),
`present` and `CopyNames::definition`
(`core/model/src/features/dressup_copies.rs`), `keep_lost_edges`
(`core/import-replay/src/lost_edges.rs`). Tests:
`optional_edges_3375_tests` (`core/model-tests/features-patterns`),
`lost_edges::tests`.

## A rounding past a round face into a plane

A selected edge with Tangent Chain off can end where the material rises
before its rounding: a leg stands out under a tube and is joined to the
tube's flat end by a rounding of 10, and the leg's inner edge, to be rounded
with 1, ends where that rounding begins. The ball cannot stop there. It
turns up along the edge that goes on, between the rounding of 10 and the
tube's bore, though that edge is not selected.

That edge ends in turn where the rounding of 10 runs tangentially into the
plane of the tube's end. The ball rolls on past that point between the bore
and the cylinder of the rounding of 10, which is continued past its face,
outside the body, and the plane cuts the rounding off: it thins out along
the bore's circle and ends where the ball's contact on the bore comes down
to the plane. The circle itself is not rounded.

A `fillet` tries this after the kernel's own ends at the selected edges and
before the endings over the whole chain (the run-out would taper over the
curve, which is not the ball's rounding), where every such end lies past a
selected edge's own end and the edge's other face there is a cylinder. Along
a flat face (a slot's top edge into its rounded end) the run-out stays the
ending, and this way is only the last one, where no other builds. The faces
past the selected edge's end are pieces of its rounding
(`F4:fillet(E{…})#0`, `#1`). It holds for convex edges with constant radii
and Tangent Chain off, for any number of such ends in one fillet, where

- the edges run on into at most four others, each rising before the last,
  up to a vertex where three edges meet;
- the round face there is a concave cylinder, the face beyond it a plane,
  and the edge's other face a plane or cylinder square to that plane;
- nothing else of the body stands in the space beside the edge between the
  plane and the cylinder continued.

Otherwise the fillet ends, or is refused in words, as before. The result must be one
closed valid solid no larger than the body before.

Code: `fill_tangent_ends` (`geometry/src/tangent_ends.cpp`),
`over_tangent_ends` (`geometry/src/dressup.cpp`); `MITCAD_DRESSUP_TRACE`
says why such an end was not built. Tests: `geometry.fillet_past_tangent_end`
(every point of the rounding against the ball that touches it, where it ends
and the volume taken away; along a bore, along a cylinder with the material
inside it, and along a plane, where the ending is built by its own steps, as
a fillet of the leg's edge alone ends in the run-out),
`cli.f3d_reported_symmetric_extent` (a reported design).

## A rounding stopping at nearly tangent faces

An edge can end at a vertex where its two faces run on past it within a tenth
of a radian (5.7 degrees) of tangent, no other face meeting there. With Tangent
Chain on (`tangent_chain`, the default) a fillet of constant radius takes the
edge beyond with it as long as its faces still meet at more than 0.01 rad (0.6
degrees), and the rounding runs on over the vertex. With Tangent Chain off the
rounding ends in a point at the vertex, however narrow the vertex's tolerance,
with a constant or a variable radius. Before, the kernel's walk ran on over
the same two faces to their far edges, and that fillet was refused or crashed.

Example: a ball and a cylinder that cross in two curves close to each other
at one side, one curve split there on each side of the narrow place. The long
way round, rounded with Tangent Chain off, ends in a point at both vertices;
with it on, the rounding goes all the way round.

Code: the OCCT port's patches 5595 and 6382. Tests: `geometry.port.6382`,
`geometry.fillet_faces_run_on_tangent`.

## A rounding going on over a step

A `fillet` larger than the side beside its edge is wide rolls its ball on
that side's far edge, and the side is taken away. Where such an edge ends
at a ledge below a step up, and the ledge is narrower than the rounding
too, the rounding does not stop at the ledge: the same cylinder goes on
over it and cuts the corner off the raised part, up to where its contact
leaves the edge's other face. A plate 5 mm thick, its long edge rounded
with 6 mm up to a step 2.27 mm high 5 mm from the edge: the raised part
loses 0.049 mm³ at its corner, a strip 0.07 mm wide at the step's wall.

It is built so where the ledge is a plane that the edge's other face meets
along a line, three edges meet at each corner passed, the rounding is a
cylinder, and its contact leaves the other face within twice the radius
past the ledge. Elsewhere the ways past narrow faces are tried as before
([A rounding larger than its
face](#a-rounding-larger-than-its-face)). Where only one of
the edge's two faces is narrower than the rounding at the ledge, the
rounding ends on the ledge's plane as before.

The geometry kernel builds it (port patch 6216, `ChFi3d_RideEndOverStep`
in `ChFi3d_Builder_C1.cxx`), and `rolls_on_past_ledge`
(`geometry/src/dressup.cpp`) keeps such an end from being cut back to the
ledge's plane. No field of its own.

Tests: `geometry.port.6216`, `geometry.fillet_end_past_narrow_step` (its
last case).

## A chamfer stopping at nearly tangent faces

An edge can end at a vertex where its two faces run on past it within a tenth
of a radian (5.7 degrees) of tangent, no other face meeting there ("A rounding
stopping at nearly tangent faces"). With Tangent Chain off a chamfer of such an
edge ends at the vertex. The bevel is as wide there as its distances, so it
does not run out into a point as a rounding does: a small flat face across the
edge closes it, a triangle from the bevel's last section to the vertex, named
`<feature>:corner(<vertex>)`. The edge goes on from the vertex as it was. This
holds for equal distances, two distances, and a distance and an angle, on a
convex and a concave edge.

A bevel that reaches past the far edge of one of the faces there goes on past
it at its full size, cut by the face beyond ([Edge overflow](#edge-overflow)),
and still ends at the vertex, on a convex and a concave edge, where MitCad can
continue the faces so. (On a convex edge the space past the far edge is bounded
by the face beyond it: no face at the vertex parts it from the space over the
edge's other face.)
Otherwise the chamfer is refused in words where the flat face does not fit:
where it reaches past the two faces, where it crosses another bevel or the
bevel's own other end, where the two faces bulge out over it (all three ask
for a narrower bevel), or where it would be too flat to close. Where the bevel
is also wider than a face beside its edge, the message says that first and the
error's `detail` has this cause.
Before, the kernel's walk ran on over the same two faces, and the chamfer was
refused or gave a body that was not valid.

Code: the OCCT port's patch 6388, `corner_failure` (`geometry/src/dressup.cpp`).
Tests: `geometry.port.6388`, `geometry.chamfer_faces_run_on_tangent`.

## Material standing free beside a concave edge

A fillet or chamfer of a concave edge may be wide enough to cover the foot
of something that stands free on the face beside the edge: a pin 0.4 from a
post whose foot is chamfered by 1.5. The dressup is built as if that
material were not there, and the material goes on through it: a pin higher
than the dressup stands out of it with its whole outline, one lower than the
dressup lies wholly inside. The volume is that of the foot dressed first and
the pin joined after it, and the pin's faces keep their names.

Such material is an inner outline of the face beside the edge, nearer the
edge than the dressup reaches along that face, not convex all round (that is
a hole, "Dressups over holes by a concave edge"). It is taken off the body
where its faces end on that face alone, and joined again after the dressup.
Where they do not (a stud with a bore that goes on into the plate), the
result as built is taken only if all of the material past the face is still
in it; otherwise the dressup is refused, in the words for a boss or pin
standing in the band of a bevel.

Before (W-549), the geometry kernel dropped the outline together with the
part of the face the dressup covers, and the pin with it: a valid solid
without the pin, and no error.

Code: `standing_material` (`geometry/src/standing_material.cpp`) and
`over_standing` (`geometry/src/dressup.cpp`). Test:
`geometry.dressup_over_standing_material`.

## Material that parts a concave edge

A pin or a rib's stump may also stand in the corner itself, on both faces of
the edge: a pin at a post's foot that runs into the post's wall and parts the
foot in two. A fillet or chamfer of the whole foot goes on over a pin lower than
the dressup and through one that is higher. The volume is that of the foot
dressed without the pin and the pin joined to it.

The geometry kernel is asked first. Where it builds nothing or no valid solid,
the pin's faces are taken off, the two faces of the edge grown together under
them, the foot is dressed whole at the same size, and what was taken off is
joined again. This is done only where

- every selected edge is concave;
- the material stands between exactly two ends of selected edges of the same two
  faces, and all of those faces' common edges are in one selection set;
- the body without it and the material make up the body exactly;
- the result is one valid solid.

Otherwise the dressup is refused as before. It is not done for fillets whose size
varies along the chain, nor for asymmetric, curvature continuous or weighted
ones.

Code: `without_parting` (`geometry/src/standing_material.cpp`),
`built_without_parting` and `over_near_seams` (`geometry/src/dressup.cpp`). Test:
`geometry.dressup_over_standing_material`.
