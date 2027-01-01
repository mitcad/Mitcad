# Shell, draft and face features

The model API reference of shell, draft, offset face, move face, press pull, and replacing, deleting and splitting faces and bodies. [README.md](README.md) lists every topic file.

## Feature definitions

### Face features in common

The features of this file work on named faces of one body (`body`,
`faces`); Split Body works on bodies (`bodies`). A face name finds every
face it stands for (the pieces `#k` of a split face too).

The plane, face, body or sketch curves a feature works against (`plane`,
`target`, `tool`, `pull`) is a [reference](core.md#references-to-geometry):
a plane (`"yz"`, `"F5"`, a fixed plane), a face
`{"body": "F2.b0", "face": "F2:end(…)"}`, a body `{"body": "F4.b0"}` or
sketch curves `{"sketch": "F6", "curves": ["c1", "c3"]}`. Two fields go
with it:

- `offset` (optional, a value) moves a plane, not a face, along its
  normal: the fixed plane of `draft`, the target of `replace_face`, the
  tool of `split_body` and `split_face`;
- `direction` (`split_body` and `split_face`, optional) is the direction
  sketch curves are swept along, the sketch's normal by default.

A mesh body (triangles without surfaces) is refused by `shell`, `draft`,
`offset_face`, `delete_face`, `replace_face`, `split_face` and
`split_body` before the geometry kernel gets it, as are its faces as a
draft's fixed plane, a replace target or a splitting tool ([Mesh bodies in
surface operations](import-export.md#mesh-bodies-in-surface-operations)).

A face whose surface is only C0 continuous (a B-spline with a crease in its
parametrisation, as imported bodies have them) is split at its creases
before the geometry kernel's offset by Shell, the closed offset and Offset
Face: the split cuts the surface (and an edge only where a face's split
meets it), and the pieces carry the face's name with `#k`. A piece of a cut
edge that the geometry kernel's check refuses gets the tolerance the check
asks for, up to ten times the edge's own and 0.001 mm (the check looks at 23
points of an edge, and can miss the farthest one until the edge is cut
there); a piece it accepts keeps the edge's tolerance.

### shell

```json
{"type": "shell", "body": "F2.b0", "faces": ["F2:end(…)"], "inside": 2, "outside": 0,
 "tangent_chain": true, "rounded": false}
```

Hollows a body into a wall: the `faces` are removed and the body's other
faces get a wall of the given thickness.

| Field | Value |
|---|---|
| `body` | the body to hollow |
| `faces` | the faces to remove (openings); none: a closed void inside the body |
| `inside`, `outside` | the wall's thickness into the material and out of it (values, mm); at least one is given, neither is negative and not both are zero (Inside, Outside, Both) |
| `tangent_chain` | default true: the faces joined to a removed face through smooth edges are removed with it |
| `rounded` | default false (Sharp joins); true (Rounded): the wall is rounded along the edges where its offset pulls away from the body: convex edges for the outside of the wall, concave ones for the inside (a box's walls shelled Inside have no rounding, Outside they have) |
| `face_thicknesses` | optional: faces with a wall of their own thickness ([below](#shell-faces-with-their-own-thickness)) |

Refused in the definition: "the shell needs an inside or an outside
thickness", "shell thicknesses must not be negative, got … inside and …
outside", "the shell needs an inside or an outside thickness greater than
zero". With Tangent Chain on, a chain that reaches every face of the body
is refused ("the shell cannot remove every face of the body: with Tangent
Chain on, … turn Tangent Chain off to remove only the picked faces"); a
shell that fails after the chain took more than half of the body's faces
says so ("shell failed; with Tangent Chain on, the faces joined to a
removed face through smooth edges are removed with it, and here they take
most of the body's faces, so the wall would stand on the few faces left;
turn Tangent Chain off to remove only the picked faces"), the faces left
painted, the counts and the shell's own failure in the detail. Where every
face the chain leaves curves away more tightly than an inside wall is thick
(small roundings only), no wall has an inside, and the shell is refused so
at once, without trying to build it. Where such a chain leaves more than
eight groups of faces that share no edge, a group no larger than twice the
wall, or a face that meets one it took almost smoothly (the chain stops at an
edge a hair too sharp for it, and the wall inside the face left has no end
there), the geometry kernel's own wall is tried and nothing after it: the
refusal comes in the same words, the reason at the end of the detail.
On a body with more than 256 roundings tighter than an inside wall, too, the
geometry kernel's own wall is the only one tried, with or without the chain;
where it fails, the message gives their number, paints them and says to shell
the body before its edges are rounded or to make the wall thinner than the
roundings.

**Names.** The outside of the wall keeps the faces' names. The inside of a
face's wall is `<shell>:offset(<face>)` and the end of the wall where a
removed face was (or what is left of it) `<shell>:offset_cap(<face>)`.
A face split at its creases gives its wall in pieces (`#k`) under the
face's name. Faces of the closed offset that were merged because they lie
side by side on one plane give one inside face that carries the offset
name of each (`F5:offset(F4:split)` and `F5:offset(F3:bottom)`), so a
reference to either finds it. A wall that ends on a removed face every face
round it meets tangentially (the wall no thicker than their rounding) ends
in strips along the normal from the removed face's edges to their offsets,
named `<shell>:offset_cap(<face>)`.

A body placed by a location (the copies of a pattern of bodies that joins
nothing, a body moved by Move) shells as the body it was placed from, at
its new place.

#### Shell: faces with their own thickness

```json
{"type": "shell", "body": "F2.b0", "faces": ["F2:end(…)"], "inside": 2,
 "face_thicknesses": [{"faces": ["F2:start(…)"], "inside": 5}]}
```

`face_thicknesses` gives faces of the body a wall of their own thickness:
each entry's `faces` get its `inside` and `outside` in place of the
shell's; a side an entry leaves out keeps the shell's. The values are
slots `face_thicknesses[i].own_inside` and `.own_outside` (parameters named
"<shell> own_inside" and so on), greater than zero ("a face's own thickness
must be greater than zero, got …"). An entry gives at least one side, and
only the sides the shell's wall has (`inside` only for a shell with
`inside`, and so on). A face is listed once over all entries ("a face is
given its own thickness more than once"), and a removed face cannot have
its own thickness ("a face the shell removes cannot have its own
thickness"). The faces are references like `faces`: one a sketch change
renamed is found again with a warning (Auto Fix writes the new name), one
that is gone fails the shell with the usual explanation. Works with a
closed void, Inside, Outside and Both, Sharp and Rounded, with and without
`tangent_chain`. The names are the shell's.

- The geometry kernel offsets faces that meet smoothly as one. With
  `tangent_chain` the faces tangent to a face with its own thickness take
  that thickness; without it such a face of another thickness is refused
  ("shell failed; a face with its own thickness meets a face of another
  thickness smoothly, … turn on Tangent Chain"), and two tangent faces with
  different own thicknesses are refused either way.
- **Rounded between walls of different thicknesses.** The rounding runs from
  the one wall's outer face to the other's, tangent to both: a quarter
  ellipse for walls square to each other (a box shelled Outside 2 mm with
  its bottom at 5 mm: 2 mm across and 5 mm down along the bottom's edges),
  in general the conic tangent to both walls, a circle where the
  thicknesses are equal; a corner where three such walls meet is an eighth
  of an ellipsoid. The kernel builds such a rounding along a straight edge
  where neither wall turns (flat faces, or a cylinder along its length),
  along a circle about whose axis both walls turn (a cylinder's or a cone's
  rim on a flat end), and a corner only where three walls meet square to
  each other. Elsewhere it is refused, the two faces its places: "shell
  failed; a rounding of the wall would join a face with its own thickness
  to a face of another thickness, and the geometry kernel rounds between
  walls of different thicknesses only along a straight edge where neither
  wall turns or along a circle about whose axis both walls turn: …", or for
  a corner (a wedge's leaning side on its bottom) "… a rounded corner of the
  wall would join … only where three walls meet square to each other: give
  them one thickness or choose the Sharp shell type".
- Such a shell is not built by the [cavity](#shell-how-the-wall-is-built)
  (that has one thickness): where the kernel's offset fails, the shell
  fails. Where the shell builds at its own thickness without the faces' own,
  the faces are tried one by one, and the error paints those whose own
  thickness the walls around them cannot meet: "shell failed; the wall of a
  face cannot be built at its own thickness: the walls of the faces around
  it do not meet it" (the kernel's message in the detail).
- **A wall as deep as the body.** A face's own wall may reach exactly the
  plane of a removed face (a flange 8 high, its bottom removed, its top at
  8 inside, the shell 2): the inside of that wall lies in the removed
  face's plane, the faces between whose insides vanish (the flange's side
  with no height, a chamfer between the side and the top turned inside out)
  have none, and the flange is solid down to the opening, with
  `<shell>:offset(<flange top>)` in the bottom's plane beside
  `<shell>:offset_cap(<bottom>)` and the shell's walls elsewhere. Those
  faces lie within the flange top's wall and get no note. Not built: the
  same edge rounded instead of chamfered, which the kernel's offset does
  not build even at 7.99.
- **A wall through an opening.** A face's own inside wall thicker than the
  body is deep under it, where the body ends on a removed face (that flange
  with its top at 8.01), is refused when that face alone fails (tried one
  by one as above) and the body under it, measured along its normal into
  the material at a grid of points inside the face, ends on a removed face
  nearer than the face's own wall:

  > shell failed; the wall of a face cannot be built at its own thickness:
  > it reaches through the opening of a removed face, 0.01 mm deeper than
  > the body beside the opening; make it no thicker than the body is deep
  > there

  The amount is the own thickness less the least depth found, in mm to the
  micrometre. The places are the face with its own thickness and the
  removed face it reaches through; the detail names them, the own
  thickness, the depth, the point of the opening where it is least and the
  kernel's message. Where the body under the face ends on a kept face
  first (a closed shell, or a bottom thicker than a box with its top kept
  is high), the message is "the walls of the faces around it do not meet
  it". The definition keeps the thickness entered.
- The notes of faces without an inside of the wall measure each face
  against its own inside thickness (the shell's for a face without one).

#### Shell: how the wall is built

**The geometry kernel's wall.** The shell first asks the kernel for its
thick solid (with removed faces) or closed offset (a closed void). Before
that:

- faces only C0 continuous are split at their creases ([in
  common](#face-features-in-common)); with a Sharp wall inside, a removed
  face that is the far side of a thickened smooth surface stays whole: the
  kernel does not offset it, and the edges between its pieces kept the wall
  from closing;
- a face on a spindle torus (a circle revolved about an axis nearer its
  centre than its radius, as a profile swept along an arc tighter than it
  is deep leaves it, built as a surface of revolution) is put on that torus,
  the same surface, the faces keeping their order and names (a face closed
  on a seam stays as it is); the offset of a face lying all on one side of a
  spindle torus's axis is that torus with the minor radius offset;
- for the closed offset (the inside of a closed shell, the outside of a
  shell outward, the Offset body), neighbouring faces on one plane facing
  the same way are made one face (faces with own thicknesses only with
  faces of the same thickness); where that merge fails or gives an invalid
  shape the body is offset as it is;
- the seam of a face whose seam line is also a lone edge of a cut (a
  cylinder or a drafted cylinder cut flat along its seam line down to a
  step) is turned away from the cut (the same points, the faces' names
  kept);
- a body with more than 1000 faces of modelled threads left after the
  removed faces is refused at once ([threads](#shell-modelled-threads)).

The kernel's wall is not taken where it holds a point under a removed face
farther than the wall's thickness from every kept face (the removed face
rebuilt across the opening): "shell failed; the wall comes out closed over
the opening of a removed face instead of leaving it open", that removed
face its place. With Rounded joins, where kept faces are narrower than the
wall or vanish in it, the shell fails with those faces painted instead.
Points within the wall's reach of the kept faces (near the opening's rim)
are not checked. A wall the kernel builds with a face whose wire does not close
because two vertices for one corner lie at most 1 µm apart has those
vertices joined by shape healing, the names carried, where the healed wall
is one valid solid of the same volume (within 1e-6); a wider gap is never
healed. Nor is a wall taken whose inside runs through a kept face that has
no inside of its own and touches no removed face (the wall is broken there,
not only thin): the cavity is tried instead, and where it builds nothing
the shell fails with "shell failed; the inside of the wall would run
through a face (N faces) of the body instead of keeping the wall's
thickness from it (them)", those faces its places. A result with an edge whose range runs past the end of its curve
is refused: "the shell produced an invalid shape: where the geometry kernel
carried the offsets of the faces down to the removed face, it made an edge
of the wall reach past the end of the curve it lies on", the edge's end
painted. Another invalid inside wall (with no outward offset round it)
whose checker's finding is a face, wire, edge or vertex of the wall says
"the shell produced an invalid shape: the geometry kernel built the wall
broken where the walls of the painted faces meet" ("... the wall of the
painted face broken" for one), painting the kept faces no farther from
that place than the wall (and a hundredth of it) and the place itself;
other invalid results keep the checker's words.

**The cavity.** Where the kernel's wall fails (or is refused as above), the
wall is the body less a cavity: the body's inward offset by the wall with
the removed faces moved out past the body, so that it opens through them.
Its faces are named as the kernel's wall's. The cavity tries its steps one
after the other; a step whose hollowed body is not valid counts as failed
and the next is tried (where none builds a valid body, the first invalid
one is refused):

1. The body as it is, with the small parts the wall cannot follow left out
   ([parts left solid](#shell-parts-left-solid-and-the-warnings)), convex
   roundings tighter than the wall (and the curved faces round them, such
   as a chamfer's cone round a rounded corner) taken away so that the
   inside of the wall runs past them.
2. The body with its cuts along cylinders filled: each cut more than a
   quarter round whose filled body less the cut's cylinder gives the body
   back exactly (measured on those small differences, with a fuzzy value of
   a millionth of the body's size where the plain measure fails on a large
   body; a concave rounding is not filled) is filled, the filled body
   offset, and each cut taken away again grown by the wall, its ends moved
   out by the wall. The flat floors at a cut's ends and the walls of a cut
   with no thin face beside it go with their cut; a cut that meets a thin
   part only along a floor of its own cut is filled once the parts are
   taken away. Where step 1 took away roundings that are nowhere wider than
   the wall, and the body has no thin part, the cuts are filled first on the
   body without them (the inside of the wall is the same), and on the body
   with them where that builds nothing. A cut beside a thin part stays
   unfilled (the bore a modelled thread runs along, whose teeth are thin).
   With Rounded joins the rim of
   a floor of a hole narrower than the wall is rounded by the outer half of
   the torus (the points of its tube at least the hole's radius from the
   axis).
3. Where the cavity of the body as it is builds nothing: the same body with
   its neighbouring faces on one plane made one (both kept or both
   removed), each merged face named with the names of the faces it comes
   from.
4. The body kept inside balls: where some kept faces lie on spheres with
   the material inside and no vertex outside the sphere (a ball with a
   removed face is not used, nor one whose face goes on smoothly into a face
   that bends tighter, a rounding: extended, it runs inside the ball), those
   faces are taken away (the faces round
   them extended), and where that body kept inside the balls holds as much
   as the body, its cavity kept inside the balls shrunk by the wall is the
   cavity (the inside of a common part's wall is the common part of the
   insides of their walls). The shrunk balls' faces are named as the inside
   of the wall of the body's faces on them.
5. Sharp, a body all of whose faces are planar: the kernel's complete
   intersection, every face's offset intersected with every other, which
   finds the edges between offsets of faces that meet only at a vertex
   (four planar faces at a corner whose planes moved in have no common
   point).
6. Sharp: the parts standing at an edge or a corner whose inside walls do
   not meet are left solid (below); those at a corner only where every
   other step fails.
7. Sharp, where the other steps fail: a part standing at an edge that
   turns back (the corners at the
   two ends of an edge, moved with the wall, come the other way round from
   the edge, so the inside of the wall has no such edge): the part is taken
   away and the cavity of the rest built; the part's own solid is offset the
   wall into its material with its foot moved out by the wall and a quarter,
   so that its hollow reaches into the rest's; the two are joined where the
   part's hollow keeps the wall (to a thousandth) from every kept face. Its
   faces are named after the part's faces. Where the rest's offset or the
   part's own fails, the step is undone and the shell refused ("… would
   turn back on itself along an edge …", below).

**The thickness kept.** Where the cavity comes nearer than the wall to a
face it runs past or leaves out, the faces the nearest part of it is
offset from go deeper by the difference. Where that does not help, the
feature warns "the wall is thinner than <t> mm beside face(s) …: down to
<d> mm (<t - d> mm less)", when the wall is thinner by at least a
hundredth of it, with two decimals or as many more as the difference needs
to show. A cavity that would cut into a kept face is refused.

The cavity is built with one thickness, so a shell with `face_thicknesses`
does not use it.

#### Shell: parts left solid and the warnings

Parts no thicker than the wall stay solid. The cavity leaves out, solid
with their own faces:

- the part under a face no further from a removed face than the wall (a
  2 mm flange shelled 2 or 3 mm from its removed bottom, the exact
  coincident case included);
- a plate between two opposite planar faces no further apart than twice the
  wall (cut off the body before the offset). A pair of facing flat faces
  one of which belongs to a thin part, the other to it too or sharing an
  edge with it (no wider than twice the wall), goes with the part; where
  the part cannot be taken away the plate is cut off. Where the cavity fails
  after plates were cut off, the faces the plates cut and left wholly
  between a plate's two faces are taken away as thin parts are (they stay
  where the cavity still fails);
- a curved or tapered part (a conical skirt, a cylindrical sleeve, a
  wedge-shaped fin): a kept face no further than twice the wall from
  another kept face across the body under at least half of it, with the
  faces it turns away from convexly up to the concave edges where it stands
  on the rest, taken away before the offset with the faces round it
  extended over its root. Where no face round it can be extended over its
  root (a fin whose ends continue the body's sides) and the offset fails,
  the part is cut off at its root: the body is split by the surfaces the
  faces its thin faces stand on concavely lie on (several where it stands
  in a corner, a whole cylinder where its root is curved), and the pieces
  the thin faces bound are cut off, unless they hold more volume than the
  wall times their area, are the whole body or hold all of a removed face;
- Sharp: a small part standing along a concave edge where the surfaces on
  both sides, moved the wall into the material, do not meet (a ball 4 mm
  across on a cone frustum's top shelled 1.2 mm), and a part standing at a
  vertex where the faces' moved surfaces have no common point (a boss whose
  foot runs past the side of the face it stands on). The edges are those
  between two kept faces, not both planar, each on a plane, cylinder,
  cone, sphere or torus, whose moved surfaces stay further apart than a
  twentieth of the wall from the edge's middle (only concave ones); the
  vertices those of three or more kept faces, not all planar, whose moved
  surfaces stay so far apart near the vertex. The part grows from the
  smaller face (from a face at the vertex, the smallest first) across the
  edges where it turns away from its neighbours (convex edges, and smooth
  ones into convex roundings), not across the concave edges it stands on.
  A part that reaches a removed face, would take every kept face or meets
  the body along no concave edge is not taken. A separate void inside such
  a part is not built (it would leave a web thinner than the wall). The
  parts at a vertex are taken only where every other step fails, so a
  body those steps build keeps its walls. Rounded walls round round such
  parts' feet instead;
- with either join, where every step above fails: the part of a kept face
  narrower than the wall (every point within half the wall of its
  boundary) that meets another kept face along a concave edge (the step
  a plate 1.5 thick and 1.5 wider than a loft's slanted end leaves round
  the loft's foot, under a 2 mm wall; its offset vanishes in the Rounded
  wall's tube along that edge, and the offsets of the plate's sides lie
  past the loft's). The part grows from such faces as the thin parts do
  (the step and the plate's sides), is taken away with the faces round it
  extended over it (the loft's side down to the plate's bottom), and the
  cavity of the rest is built; where that fails too, the geometry kernel's
  wall of the rest is built and the part, solid, joined to it; where that
  fails as well, the part is put back;
- with Rounded joins, before all of these: the geometry kernel's wall of
  the whole body with every edge that turns from an inside to an outside
  corner along its length split where its faces meet smoothly (the kernel
  rounds or intersects an edge's walls for all of its length). The body is
  the same, and the pieces are joined again on the wall's outside.

How thin the body is under a face is measured along its normals from a
5 by 5 grid of points over the face's bounds; a face that grid misses (a
ring 1.5 wide on a plate 51 across) is measured on a 15 by 15 grid, then a
45 by 45 one, so that a narrow step nearer a removed face than the wall
counts as lying under it.

A part is taken away only where that changes the body by no more than the
wall times the part's area: a face of the body's own is never taken away
so. Where the two bodies' volumes differ by more than that, the change is
measured from the pieces where they differ (each less the other,
integrated adaptively), and counts only where what they add less what they
take equals the change of the volume within what that change is known to
(a ten-thousandth of the body where both integrations agree on both
bodies, else their disagreement); otherwise the removal is refused. The
same measure is used for the roundings taken away and the thin parts taken
away before cuts are filled. How two faces meet along an edge (convex,
concave, smooth) is the kernel's local test at the edge's middle.

**The warnings.** The feature warns, naming the faces without an inside of
the wall (the first four, then "and N more", painted), whichever way the
shell was built:

- "the wall does not fit under face(s) …; it is (the body is) left solid
  there", where some of the face is further than twice the wall from the
  inside of the wall;
- else "the inside of the wall runs past face(s) …, which is (are) too
  small or too tightly curved for it to follow";
- for faces that curve away from the outside with a radius no larger than
  the wall at every point of a 7 by 7 grid (within a hundredth of the wall),
  a rounding that closes up as a whole: "a rounding (over N faces) closes
  up at this wall thickness, which is not less than its radius; the inside
  of the wall meets in an edge there";
- "the wall could not be measured beside a face (N faces); it may not be as
  thick as given there", where the geometry kernel raises an error (or finds
  no distance) measuring one of these faces for the warnings above. The wall
  is built and checked before, so it stays as it is.

What decides about the wall is measured before the warnings: that it leaves
the removed faces open, that it is a valid solid with a volume, and for the
body less a cavity also that the kept faces are whole and the body is hollow
inside. Where the kernel raises an error in one of those checks, the wall is
not used, and where no other way builds one the shell is refused naming the
check: "shell failed; the wall was built, but the geometry kernel raised an
error while checking that it leaves the removed faces open" ("… that it is a
valid solid", "… that it keeps the other faces of the body whole", "… that
the body is hollow inside it"), the kernel's text in the detail. The checks
that the inside of the kernel's wall does not cross itself or the body's
faces find no fault where the kernel cannot measure.

A wall built any way (the kernel's, the cavity's, with faces of their own
thickness, inside or outside) is then looked at for what the kernel's
checker passes, as it checks each face alone
(`geometry/src/wall_crossing.cpp`): faces that cross each other away from
their edges, at least one of them made by the shell, and faces the shell
made of which no triangles can be made (the 3D view leaves such a face
out).

- Faces that cross are never kept: the cavity is tried in place of the
  kernel's wall, and where it builds no sound wall either, the shell is
  refused: "shell failed; the inside of the wall would cross itself where
  the walls of the painted faces meet", its places the body's faces whose walls they are and a point of the crossing, the detail
  naming the wall's faces and how far they pass through each other. Two
  faces cross where each goes on past the other by more than a hundredth of
  the wall on both sides of their section; faces that only touch, or that
  meet nearly smoothly a little off their common edge, do not. They are
  looked at where their triangles meet, so that faces that touch along a
  curve (the arms of a Y tube where they leave the trunk) take no longer than
  others.
- A wall with faces that cannot be drawn is a valid solid and is kept (the
  cavity is not tried in its place), with the warning "the geometry kernel
  built the wall of a face broken, so it cannot be drawn there; try another
  wall thickness" ("… the walls of some faces broken, so
  they …"), its places the body's faces whose walls they are.

The check gives up after 5 s. It then goes by what it has found, and a wall
that is kept has the warning "the check of the wall for faces that cross
each other did not finish; look for them with Check Geometry". It looks last
at what a face that cannot be drawn meets: where only that was left, there is
no such warning, as the face has its own. Tests:
`geometry.shell_wall_crossing`, `cli.shell_surface_body_reported_*`.

Not named: a face whose wall reaches exactly to a removed face (under
every point of a 15 by 15 grid over it, the body along its normal ends
first on a removed face as deep as the face's wall, within a micrometre),
and a face without an inside whose inside would lie within the wall of
such a face (the plate's short corner side under a step, a flange's side
and a chamfer between it and the flange's top). A part thinner than two
walls with both its faces kept (a fin, a pin, a thin flange), a rounding or
strip the inside runs past, and a face whose part is deeper than its wall
but has no inside are named, as is a wall thinner than given beside them.

#### Shell: modelled threads

`shell` looks back along the timeline from itself: while the features that
set its body are modelled straight `thread` features (not tapered; an
undercut counts), they are the body's last threads. When there are such
threads, the wall runs only inside (`outside` 0), every face the shell
names (removed or with its own thickness) is on the body before the
threads, and no removed face is threaded, the shell

1. hollows the body as it was before the first of those threads, with the
   same faces, thicknesses and options, and
2. cuts each thread again into the hollowed body, in timeline order, on its
   faces of this body, named after the thread feature, as the thread made
   them on the solid body (an undercut with it). The threads' own warnings
   stay with the thread features.

The inside of the wall then follows the face before the thread: the
material between the thread's roots and the void is the wall less the
thread's depth (from the face to the profile's root moved by the radial
clearance, or to the end chamfer's diameter or the undercut's bottom where
that is deeper: an M1x0.25 thread's table undercut is 0.2 mm).

**The wall follows the thread** where it is no thicker than that depth:
when the shell makes a closed void, is not `rounded`, its wall runs only
inside, and the body's last threads are one modelled straight `thread` on
one external face of this body without end chamfers, a fade or an
undercut. The inside of the wall is then the offset of the threaded body
by the wall, its corners sharp: the section of the void along the thread
(the offsets of each groove's root, flanks and crest; each flank's offset
screwed back into the axial plane, so the void is the exact offset of the
thread's faces) swept a turn at a time into faces built directly, closed a
few turns past the plain body's void. Where the flanks' offsets meet below
the crest's (a crest narrower than about twice the wall) they meet in a
ridge; below the root's, only the root's is left. Past the grooves' ends
the solid is joined with the space beyond them out past the plain void's
end; where the plain void has other faces (its ends, holes, notches) what
lies outside it is cut away locally. A thread over only a part of a face
(`length`, `offset`, `location`) gets the thread's void along it and the
plain body's void along the rest of the face, however long. On a body wider
than the thread past the grooves (a threaded boss on a cone, a shoulder
below a threaded shaft) the void holds the whole plain void there. A
hollowed body before the thread with a second void (a blind hole closed
over) keeps that void as the thread's business: the shell's void is the
one whose faces are the inside of its wall. The void's faces along the
thread are named `<shell>:offset(<thread feature>:thread(<face>))#k`, the
others as the plain body's void names them; the body keeps its faces and
names. Thousands of turns take seconds.

Refused, the threaded face painted:

- a wall no thicker than the thread's depth where the wall cannot follow
  the thread (a tapped hole, an opening, a rounded shell, several threads
  or threaded faces, an undercut, end chamfers): "the shell's wall of
  0.1 mm is not thicker than the modeled thread's depth of 0.15 mm under a
  threaded face: the thread would cut through the wall; make the wall
  thicker than the thread is deep";
- a wall too thick for the thread's core (no void left inside the roots'
  offset), in words; a void that cannot be built: "the shell's wall could
  not be made to follow the thread";
- on the other routes (an outside wall, another feature after the threads,
  a tapered thread, a removed threaded face: the kernel's offset of the
  whole threaded body), a body with more than 1000 faces of modelled
  threads (named `…:thread(…)`, `…:low_thread(…)`, `…:high_thread(…)`, and
  the inside of an earlier wall along them; three a turn, so about 330
  turns of a single-start thread) left after the removed faces, at once:
  "the shell cannot hollow a body with a modeled thread this long in a
  useful time: put the shell right after the threads with its wall only
  inside, shell the body before the threads are cut, or make the threads
  cosmetic". Shorter threads are offset whole.

#### Shell: refusals

Besides those above, the shell fails in these words, its places painted:

- "shell failed; the faces that meet at a corner (an edge) have inside
  walls that do not meet there at this thickness, so the wall cannot keep
  that corner (edge) sharp", adding "; with the Rounded shell type the wall
  rounds that corner (edge)" where the Rounded shell builds (the kernel's
  Rounded wall, else the cavity with Rounded joins): a sharp inside
  wall needs a point where the surfaces of the faces at each corner, moved
  the wall into the material, meet (three domes of overlapping domed rods
  meeting in a point). The places are the faces at the corner, the detail
  how far apart their moved surfaces stay. It names only a corner or edge
  none of whose faces belongs to a part the cavity left solid, and it is
  given for corners with a curved face only: planes moved into the material
  always meet, three in a point and four or more in points joined by new
  edges.
- Sharp, where the cavity left parts solid and every unmet corner or edge
  has a face of such a part, no later step built the wall and an inward
  offset failed after that: "shell failed; the small parts no thicker than
  the wall are left solid, but the geometry kernel's inward offset of the
  rest of the body <is not valid, fails, crashes, closes no solid, is
  empty, crosses itself everywhere>, so the inside of the wall cannot be
  built", adding "; the Rounded shell type builds the wall" where it does;
  the detail names the faces of those parts (painted) and keeps the
  kernel's failure.
- "shell failed; at this thickness the inside of the wall would turn back
  on itself along an edge whose length is less than the wall moves its two
  ends, so the wall cannot follow the body there; a thinner wall, or one
  thick enough to leave the part there solid, may build", its places the
  two faces along the edge that runs back furthest.
- Where the wall fits under no face: "shell failed; the wall does not fit
  under faces …: nothing can be hollowed", only where no point of the body
  is further than the wall (and a quarter of it) from every kept face; a
  body with such a point goes on to the cavity with its cuts along
  cylinders filled (a plate 1 mm thick with holes 0.4 across and 0.6 apart,
  shelled 0.24 with no face removed, gets its void 0.52 thick).
- Where the kernel's wall and the cavity both fail without a reason of
  their own: "shell failed; the geometry kernel cannot offset the faces
  along an edge (edges) where their angle fades out to a smooth join at an
  end of it", the edges its places, where the body has such creases between
  kept faces, else "shell failed; the geometry kernel cannot join the
  offsets of the faces into the inside of the wall" (the kernel's message
  in the detail).
- The kernel's own failures in words: "shell failed; the offset faces do
  not close up (a face narrower or more tightly curved than the wall
  vanishes in it, or the offsets of faces meeting along an edge do not
  meet)", "… a face's normals cannot be computed everywhere", "… a face's
  surface has a crease (it is only C0 continuous)", "… the body's faces are
  not connected", "… the offset faces' edges cannot be trimmed", "… the
  offset faces' vertices cannot be joined", "… the offset faces' edges
  cannot be extended", "… faces meet partly smoothly and partly at an angle
  along an edge", and else "shell failed; the thickness may be too large
  for the body". An inside wall with Sharp joins whose offset faces do not
  close up, where neither a corner nor an edge that turns back says why,
  says as the Rounded one below which faces vanish in the wall or where the
  cavity's offset came out broken; else, where edges between kept faces
  have an angle that fades to a fifth or less towards an end, "shell
  failed; the offset faces do not close up, most likely along the painted
  edges: the angle between the faces there fades out towards an end of the
  edge, which the geometry kernel's offset often cannot follow", those
  edges its places. An inside wall with Rounded joins whose offset does not
  close up where kept faces narrower than the wall meet another kept face
  along a concave edge says instead "shell failed; the offset faces do not
  close up: with Rounded joins the wall rounds the inside edge beside the
  painted faces, and as they are narrower than the wall, that rounding
  reaches past them and they vanish in it; a wall thinner than those faces
  are wide builds them", those faces its places (their names in the
  detail). Where an inside wall with Rounded joins fails otherwise with
  the kernel's words and no face or edge painted (the wall built invalid
  with no place, the kernel's offset raising a text of its own or not
  closing up, or the thickness too large) while such narrow faces meet an
  inside edge, it says "shell failed; with Rounded joins the geometry
  kernel cannot build the wall beside the painted faces: they are narrower
  than the wall where they meet an inside edge, so the wall's rounding
  there reaches past them and they vanish in it (such narrow strips are
  often left where joined bodies do not quite line up)", those faces its
  places, the kernel's words in the detail. Where no such face meets an
  inside edge but kept faces are narrower than the wall elsewhere, or curve
  away from the outside more tightly than the wall (a convex rounding of a
  smaller radius), it says "shell failed; the geometry kernel cannot close
  up the inside of the wall at the painted faces: each is narrower than the
  wall or curves more tightly than it, so its offset vanishes in the wall;
  a thinner wall, or those faces made wider or less tightly curved, builds
  it", those faces its places (none where every kept face is so), the
  kernel's words in the detail. Where no face is so either but the
  cavity's inward offset of the same thickness came out broken, it says
  "shell failed; the geometry kernel cannot close up the inside of the
  wall at the painted place: the offsets of the painted faces come out
  broken where they meet" (or "the offset of the painted face comes out
  broken there"), its places the kept faces whose offsets reach the place
  the checker finds broken and that place as a point. Where none of these is
  found and the offset faces do not close up, it says "… most likely along
  the painted edges", as with Sharp joins above.
- With Rounded joins, where the cavity cannot be built either: "shell
  failed; with Rounded joins the geometry kernel cannot build the wall
  where a face narrower than the wall meets an edge the wall rounds (the
  face's offset vanishes there)" (the face's offset vanishes in a way the
  kernel cannot drop: the sides of a neck thinner than twice the wall,
  slivers meeting at a corner, a face whose offset partly vanishes and
  partly turns inside out, a boss thinner than twice the wall whose walls
  would collapse), and "shell failed; with Rounded joins the geometry
  kernel cannot end the wall at a removed face that the body meets only
  smoothly when the inside of the wall crosses that face (a cut across its
  rounded edge comes within the wall's thickness of it)" (a removed face
  that is not flat).
- A wall exactly as thick as a circular rounding beside a removed face (its
  inside a rim of no width) the kernel's thick solid cannot build; its
  failure says so, with the rounding and the removed face as its places
  ("the wall is exactly as thick as a rounding beside the removed face …").
  The shell then builds the body less a cavity, the roundings left solid,
  with a note; where that cavity cannot be built either, the worded failure
  is the shell's error.
- A wall the kernel cannot close (an open face ending smoothly in a kept
  one, without the tangent chain) makes the shell fail.

#### Shell: shapes and limits

The kernel's wall, Sharp and Rounded, is built for these bodies among
others:

- a face that vanishes at the wall's thickness (a strip narrower, or a
  convex rounding tighter, than the wall): the insides of the faces beside
  it meet; a rounding narrower than the wall beside a removed face, also
  where other faces cut its boundary into many edges; a removed face that
  every face round it meets tangentially with the wall no thicker than
  their rounding;
- a crease split into several edges (by notches cut through a wall along
  it, or a face's seam), a flat face tangent to a cylinder along the line
  of its seam, edges that turn from concave to convex along their length,
  creases that fade to tangency at both ends, a rounding that vanishes to a
  point where a further face meets it only there, and the closed offset of
  a body whose wall's offset along an edge comes in several pieces (a loft
  cut to a slot with a round end);
- a loft from a polygon to a circle whose corners' creases flatten to
  tangency at the circle, walls leaning out or in (the slivers by which the
  exact extended walls cross beside a corner are left out), also with the
  circle's seam on a side of the polygon; a Y tube's crotch where a crease
  flattens to tangency, Sharp, and with the crease rounded; two pipes of
  equal size joined, the second ending on the first's path, their three
  ends open, the inside corner along the crease rounded to the wall with
  Rounded;
- a plate with a loft of one face (Tangent Edges merged) from its rounded
  rectangular top to a circle and a tube, a ball or slanted cylinders on
  that circle, the plate's bottom and the tube's end open, Rounded: along
  the plate's long edges and the circle the loft meets its neighbours at an
  inside corner on a part of the edge and at an outside one on the rest;
  also with flat ledges a hundredth of a millimetre wide left on the
  circle;
- a sweep past a tight arc's axis (its top a spindle torus), Sharp inside
  and outside and Rounded inside; a dome standing on the removed face and
  poking out through a slanted side, Sharp, Rounded inside and Rounded
  outside, also mirrored; an L-shaped block with its bottom open, Rounded
  outside (two faces along a concave edge that reaches the removed face);
- a prism whose side is a surface of extrusion (an extruded ellipse or
  closed spline) with a notch at the removed top, also through its whole
  height and with Rounded joins; an extruded flat closed outline with a
  notch on its top's edge as a closed void, also drawn symmetric about the
  notch; a cylinder whose top edge is rounded, notched across the rounding,
  Rounded inside and outside (the narrow face dropped and the rounded join
  ended at the offset of the face across it), and with the notch's back
  wall crossing the round top (the wall ends on the top's plane over the
  notch, its rounded inner corners carried up to it);
- a cylinder or drafted cylinder cut flat along its seam, with the top or
  the cut face removed; a body with neighbouring faces on one plane from a
  split along a notch's floor; half a torus with holes narrower than the
  wall whose walls cross, and with bosses narrower than the wall at the
  rim (left solid), Rounded; bodies with a blind hole that breaks through a
  spline side by a slit (also 2400 mm across, with a split on the hole's
  floor, holes of a pattern nearer than twice the wall to the side, a ring
  groove, holes cut into the wall after the shell); a body hollowed after
  an Offset Face moved a flat past a pad's corner (the pad left solid).

The kernel's Rounded (arc-join) offset fails on any boss whose radius is
smaller than the wall, wherever it stands (the boss's side moved in by the
wall has a negative radius, beside the rounding of its foot, a torus whose
tube crosses its axis); the cavity then leaves such a boss solid.

Not built: the swept body with its top a spindle torus, Rounded outside, on
its own ("no parameter on edge"), and the same edge as in [a wall as deep
as the body](#shell-faces-with-their-own-thickness) rounded instead of
chamfered.

#### Shell: code and tests

<!-- mcp: internal -->

- Definition and threads: `ShellDef`, `ShellDef::before_threads`,
  `last_threads`, `ShellDef::hollowed`, `ShellDef::following`, `ThinThread`
  (`core/model/src/features/shell.rs`); `ThreadDef::modelled_depth`,
  `ThreadDef::thread_on`, `ThreadDef::thread_on_by`, `threaded_by`
  (`core/model/src/features/thread.rs`); `Kernel::threaded_shell`
  (`core/model-base/src/kernel.rs`, the OCCT kernel's in
  `core/ffi-kernel/src/kernel/mod.rs`); `geometry::threaded_shell`, `wall_section`,
  `wall_inside`, `screw_offset`, `holding_radius`, `kNoWall`
  (`geometry/src/thread.cpp`, `geometry/include/mitcad/geometry/thread.hpp`;
  the solid along the thread's local booleans `detail::local_boolean_all`,
  its reach `inside_lo`/`inside_hi`).
- The kernel's wall: `thick_solid`, `thick_wall`, `offset_body`,
  `offset_failure`, `own_thickness_shell`, `refuse_long_threads`,
  `merged_on_planes`, `split_at_creases`, `check_result` with
  `shell_invalid_cause`, `unmet_sharp_corner`, `unmet_edges`,
  `unmet_sharp_edges`, `unmet_vertices`, `unmet_sharp_corners`,
  `left_solid_error`, `unmet_corner_error`, `moved_corner`,
  `turned_edges_of`, `detail::turned_edges`, `turned_edge_error`,
  `coplanar_faces_merged`, `cavity_shell`, `kChainTakesEvery`,
  `kChainTakesMost` (`geometry/src/faceops.cpp`); `spindle_tori`
  (`geometry/src/canonical.cpp`); `seams_moved_from_lone_edges`
  (`geometry/src/moved_seams.cpp`).
- The cavity: `geometry/src/shell_cavity.cpp`: `shell_by_cavity` (the steps,
  an invalid step's body counted as failed), `cavity_shell_of` (the parts
  at unmet edges and corners, `PartHollow` for a part hollowed alone),
  `standing_part`, `crease`, `without_thin_parts`, `plates_of_parts`,
  `shell_by_filled_cuts`, `cylinder_cuts`, `cut_cylinder`, `volume_less`,
  `volume_in`, `volume_change`, `shell_within_balls`, `body_balls`,
  `kept_within`, `offset_inside`, `all_planar`, `walls_to_openings`,
  `note_missing_walls` (its notes as whole message templates:
  `GEOMETRY_NOTES` in `core/model/src/features/shell.rs`),
  `wall_through_opening`, `cavity_stop` (what stopped
  the cavity's last inward offset, recorded with the faces of the parts
  left solid), `wall_through_faces_error` (the kernel's wall refused where
  its inside runs through a face).
- Traces: `MITCAD_SHELL_TRACE` (the cavity's steps, why no part was taken at
  an unmet corner, both volume differences with the pieces and the
  accuracy, "offset: N faces merged into a neighbor on the same plane", why
  a spindle-torus change was refused); `MITCAD_SHELL_DUMP` writes the
  cavity's offset input (`shell-<stamp>-<n>-cavity-offset-input.brep`),
  which `test_geometry_loft_shell probe_shell_cavity_offset <body.brep>
  <thickness>` takes apart (the cavity's offset of it, with its faces on one
  surface unified, and healed, with the faults and their input faces),
  built only with `-DMITCAD_SHELL_CAVITY_PROBE=ON`. Tests make the kernel's
  offset refuse with `MITCAD_TEST_OCCT_REFUSES=shell` and crash with
  `MITCAD_TEST_OCCT_CRASH="shell and cavity offsets"`; the tests install the
  kernel's crash handlers as the application does, so a null-pointer read
  inside the offset is that offset failing.
- Measuring a wall that is built (`geometry/src/shell_cavity.hpp`):
  `kernel_measured` runs what serves only the warnings
  (`note_missing_walls`, `walls_to_openings`), an error noted beside its
  face; `check_built_wall` runs what decides about the wall
  (`closed_opening_error`, `check_wall`, `check_shell`), an error thrown as
  `WallUnchecked`; the cavity's own checks are named by
  `CavityStop::checking` and `unchecked` (`refuse_unchecked_cavity`). The
  errors are raised on request with `MITCAD_TEST_OCCT_REFUSES="shell wall
  notes"`, `"shell wall check"` and `"shell offset and wall check"`. Test:
  `geometry.shell_measuring_raises`. The inside of the wall is loaded once
  for all the points and faces measured against it (`DistanceTo`,
  `geometry/src/measured_distance.hpp`), and a rounding that closes up in
  the wall is measured whole, face against face, only where the points on it
  do not settle it: a pot with every edge rounded has hundreds of them. The
  trace says how many were ("walls' notes: … of them measured face against
  face"). Tests: `geometry.measured_distance`,
  `geometry.shell_scalloped_pot_every_edge_rounded`,
  `cli.shell_honeycomb_planter_reported.rounded`, `.refused` and `.sharp`.
- The failure a shell stands at while it tries another way
  (`note_failure`, for the kernel's time limit): the offset's before the
  cavity, a corner's before Rounded is tried, the own thicknesses' before
  each face is tried alone, and the first try's before a seam is moved.
  `MITCAD_TEST_OCCT_REFUSES="shell offset, cavity hangs"` fails the offset
  and makes the cavity wait until it is stopped. Test:
  `geometry.shell_failure_noted`.
- Most of the shapes listed under "Shell: shapes and limits" are built by
  the OCCT port's patches of the kernel's offset
  (`third_party/vcpkg-ports/opencascade/*.patch`, described in
  `third_party/vcpkg-ports/docs/opencascade-patch-tests.md`,
  `offset-removed-face-met-tangentially-*.md` and
  `offset-kept-offset-on-the-cap-*.md`): faces vanishing at the wall,
  lofts from a polygon to a circle, creases fading to tangency, roundings
  beside a removed face, gaps of the rebuilt body made an error, spindle
  tori, a wall reaching the opening's plane, the poles of placed bodies,
  equal pipes joined, the dome through a slanted side (Sharp and Rounded,
  inside and outside, an edge's range past its curve; the same changes
  reach Offset Face's and Thicken's offsets), notched extrusions, a notched
  flat plate's closed void (an arc of a section whose middle lies more than
  twenty times as far from the edge as its ends is dropped), and Rounded
  joins (failures named, a narrow face dropped, a crossed removed face).
  The OCCT lab keeps the cases of the half torus's holes and bosses.
- Tests: the `geometry.port.*` test of each patch (OCCT alone);
  `geometry.shell_equal_pipes_joined`,
  `geometry.shell_own_thickness`, `geometry.shell_own_thickness_to_opening`,
  `geometry.shell_thin_parts`, `geometry.shell_twisted_sweep`,
  `geometry.threaded_shell`, `geometry.thread_runout_relief`
  (`test_shell_following_a_thread_at_a_relief`), `geometry.shell_spindle_sweep`,
  `geometry.shell_notched_extrusion`,
  `geometry.shell_closed_void_notched_plate`, `cli.shell_block_in_ball_stress_items`,
  `geometry.shell_block_in_ball_features`, `geometry.shell_notched_cross_bore`,
  `geometry.shell_dome_edge`, `geometry.shell_stress_constructions`,
  `geometry.shell_spline_plate_small_parts`,
  `geometry.shell_boss_by_neck`, `geometry.shell_rounded_half_torus_holes`,
  `geometry.shell_rounded_half_torus_bosses`, `geometry.shell_left_solid_refusal`
  (not on Windows), `geometry.shell_after_offset_face_sphere_cap`,
  `geometry.shell_after_offset_face_past_edge`,
  `geometry.shell_combined_sphere_loft_plate_rounded_2` and its
  `_sharp_1` part (a failing shell prints its
  trace and the body's faces); `cli.shell_equal_pipes_joined`,
  `cli.shell_reported` (`shell_reported1496.json`,
  `shell_reported1496_whole.json`), `cli.shell_sharp_reported`
  (`shell_sharp_reported974.json`, `shell_sharp_reported974_edit.json`,
  `shell_own_thickness_reported710.json`), `cli.shell_sharp_reported642b`,
  `cli.shell_threaded_rod`, `cli.shell_threaded_stress_shapes`,
  `cli.shell_threaded_undercut`, `cli.shell_threaded_long_refused`,
  `cli.shell_hole_under_boss_cylinder`, `cli.shell_split_on_hole_floor_spline_outline`,
  `cli.shell_closed_void_symmetric_notched_spline_plates`,
  `cli.shell_slit_hole_spline_outline_large_open`,
  `cli.shell_pattern_holes_near_spline_side` (the hollowed bodies turned
  about the origin or moved 10 m keep their volume),
  `cli.shell_drafted_cylinder_cut_along_seam`.

### draft

```json
{"type": "draft", "body": "F2.b0", "faces": ["F2:side(c1[c4,c2])"],
 "plane": {"body": "F2.b0", "face": "F2:start(…)"}, "angle": 0.0873,
 "symmetric": false, "angle2": null, "flip": false, "tangent_chain": true}
{"type": "draft", "body": "F2.b0", "faces": ["F2:side(…)", "F2:side(…)"],
 "plane": "xy", "angle": 0.0524,
 "fixed_edges": ["E{F2:side(…)|F2:end(…)}", "E{F5:end(…)|F2:side(…)}"]}
{"type": "draft", "body": "F1.b0", "pull": "z", "angle": 0.0524,
 "parting_edges": ["E{F1:side0#0|F1:side0#1}"], "other_side": true, "flip": false}
```

Tilts faces of a body by an angle from a pull direction, in one of three
ways: about a fixed plane, about each face's own fixed edge, or from a
parting line.

| Field | Value |
|---|---|
| `body` | the body |
| `faces` | the faces to draft; a draft from a parting line may leave them out |
| `plane` | the fixed plane: a plane or a planar face; its normal (from a face into its material) is the pull direction unless `pull` gives one. Left out only with `fixed_edges` and `pull`, or with `parting_edges` and `pull` |
| `offset` | moves the fixed plane (not a face) along its normal; not with fixed edges or a parting line |
| `angle` | radians, between -90 and 90 degrees and not zero ("the draft angle must be between -90 and 90 degrees and not zero, got … rad"); measured from the pull direction, not added to a cone's own taper. A positive angle removes material on the pull side, so a side face drafted about the bottom face leans in towards the top |
| `symmetric` | default false: both sides of the plane (of the parting line) drafted by `angle` |
| `angle2` | the other side's angle (two angles); not with `symmetric` ("a symmetric draft has one angle") |
| `flip` | default false: reverses the pull direction |
| `tangent_chain` | default true: the faces joined smoothly to the drafted ones are drafted with them |
| `fixed_edges` | one straight edge per drafted face, in the order of `faces` ([below](#draft-about-fixed-edges)) |
| `parting_edges` | the parting line ([below](#draft-from-a-parting-line)) |
| `other_side` | a one-sided draft from a parting line without `faces`: the faces on the line's other side |
| `pull` | the pull direction apart from the plane ([below](#draft-the-pull-direction)) |
| `move_parting_line` | default false: each side's faces turn about their far end instead of the plane ([Draft: Move Parting Line](#draft-move-parting-line)); not with `fixed_edges` or `parting_edges` |

**Names.** The drafted faces keep their names (pieces `#k`) wherever the
fixed plane lies, and every face of the result has a name: where the
geometry kernel copies faces after the draft (a drafted cylinder's cone,
whose seam crosses another of its wires), the copies take the names of
the drafted faces they lie in. So a sketch on a drafted face, and a pick of
it, find it after the plane, the angle or the pull direction changed: a
slot's planar floor drafted about a plane across it keeps its name when the
fixed plane moves to an offset plane and back, and the sketch on it, its
linked projections of the floor's outline and of the cone's section
(elliptical arcs) and Redefine Sketch Plane follow it.

**Copies.** A pattern's or a mirror's copies of a draft draft the copies of
its faces, fixed edges and parting edges, each turning about the fixed
plane moved as the original moved there and pulling along the image of the
pull direction, measured where the original is ([Fillets and chamfers
among the features](solid-features.md#fillets-and-chamfers-among-the-features)).

An analysis of `"type": "draft"` (`add_analysis`) is not this feature:
[Draft analysis](construction-measure.md#draft-analysis).

#### Draft about a fixed plane

The faces turn about their intersection with the fixed plane until they
make `angle` with the pull direction. `symmetric` drafts both sides of the
plane by `angle`, `angle2` the other side by its own angle: the body is
split at the fixed plane and each half drafted, so the faces are split at
the plane (pieces `#k`) and each side narrows away from it. Symmetric or
Two Sides with the pull direction in the plane is refused by the kernel:
"a draft on both sides of the fixed plane needs a pull direction that
crosses the plane, not one that lies in it".

What it tilts: planar, cylindrical and conical faces, and sides extruded
along a direction (an extruded spline's side, a surface of linear
extrusion, or a B-spline surface that is an extrusion: along one of its
parameters each row of poles lies on one line within the face's tolerance,
all the lines parallel, as STEP and `.f3d` files store an extruded
spline's side):

- a cylinder, or a side extruded along a direction, that runs within 45
  degrees of the pull direction: each ruling turns about its point on the
  fixed plane, in the plane of the pull direction and the face's normal
  there, until it makes the angle with the pull direction; on a fixed plane
  at an angle to an extrusion (its sides drafted about a sloped face) the
  sloped face stays as it is and the two sides of a symmetric outline are
  drafted alike;
- a cone only about its own axis;
- the drafted side of a closed outline that runs on smoothly over its
  closing point is periodic, as the extruded side is, so a rounding runs
  over its seam; its section by a plane square to the pull direction (its
  top, its foot, a notch's floor) is the side's own section, exact; a
  closed edge of a drafted free-form side keeps its whole turn, and a seam
  line within its edge's tolerance of the side's closing point stays the
  drafted side's seam;
- a flat face leaning out past the edge of a free-form face the draft
  keeps continues that face past its edge;
- a body whose every face and edge a file stores as B-splines (planar
  B-spline patches, an extruded side closed but not periodic) is drafted
  with its rounded rim in the tangent chain as a body of planes is.

A free-form face that is no such extrusion (a lofted side between
different sections) is refused. A face the draft cannot tilt is refused
before the kernel is asked, on the face that limits the draft (its
`places`), with what it needs: "draft failed on a face; the face is a
cylinder whose axis runs 90 degrees off the pull direction, and the draft
tilts a cylinder only when its axis runs within 45 degrees of the pull
direction; a fixed plane square to the cylinder's axis drafts it", the
same for a cone ("… the draft tilts a cone only about its own axis; a fixed
plane square to the cone's axis drafts it"), a side extruded more than 45
degrees off the pull direction ("the face is extruded along a direction …
off the pull direction, and the draft tilts an extruded face only when it
runs within 45 degrees of …"), and a planar face parallel to the fixed
plane ("… so the draft has no line on the fixed plane to tilt it about").
The kernel's own refusal of another face: "draft failed on a face; only
planar, cylindrical and conical faces and sides extruded within 45 degrees
of the pull direction can be drafted, and the fixed plane must cross
them".

A cylinder or cone drafted through its apex is refused: where the drafted
cone's apex lies within the face's extent along its axis (a rod 1 thick and
1000 long drafted 3 degrees inward), "at this angle the face narrows to a
point before it ends".

**The tangent chain.** With `tangent_chain`, a cylinder or a side extruded
within 45 degrees of the pull direction joined smoothly to the drafted faces
is a side of the drafted wall. A face joined smoothly to the chain that does
not run along the pull direction (the round between a drafted side and the
top, a rounding whose axis is 45 degrees or more off the pull direction) is
a rounding: when it is a rounding of one radius between two faces (a
cylinder's or torus's radius, or measured across a blend surface between
the two edges along which it meets its faces smoothly; its sides are the
faces it meets smoothly, the pieces of one face and its edges to them
counted once, another rounding it runs on into not counted, the radius
measured along the longest edge to each side), it is taken away (its
neighbours grown along their surfaces until they meet, as Delete Face
does), the faces are drafted, and the edges where it was are rounded again
at its radius, between the faces named as its sides or, where the draft
left only pieces of them, between the pieces; a rim's rounding the body
keeps in two faces of one radius is made again along all its edges at once.
The new faces keep the rounding's names. With `angle2` this is done where the
halves cannot be drafted with their roundings: these are taken away from the
whole body before it is split at the plane and made again once the drafted
halves are joined, over the ridge between them too; with `move_parting_line`
the far ends are those of the body with its roundings. The face on the
rounding's other side (the top) is not drafted. A smooth neighbour that is no such rounding
is refused ("… is no rounding of one radius between two faces, so it can
neither be tilted nor made again on the drafted faces"), as is a rounding
made again that would cross itself where a feature meets the drafted edge
("a rounding made again along the drafted faces' edge would cross itself
where a feature meets that edge"). Without `tangent_chain`, a face tangent
to a drafted one that is not selected is refused (the kernel always drafts
the whole chain).

#### Draft about fixed edges

```json
{"type": "draft", "body": "F2.b0", "faces": ["F3:end(…)"], "angle": 0.0873,
 "fixed_edges": ["E{F3:end(…)|F4:side(…)}"], "pull": "z"}
```

With `fixed_edges`, each face turns about its own fixed edge, not about the
plane, until it makes `angle` with the pull direction, so the edges may lie
at several heights along the pull direction or lean out of the plane square
to it; the plane (and `flip`) give only the pull direction, and `plane` may
be left out when `pull` is given (the kernel then gets the plane through
the origin square to it). Such a draft has one angle and takes no offset. Refused: "a draft about fixed edges needs
one fixed edge for each drafted face", "a draft about fixed edges has one
angle and takes no offset of its plane", "a fixed edge of the draft does
not lie on its drafted face", "… must be straight", "… runs along the pull
direction", "a draft about fixed edges needs a fixed plane or a pull
direction", and, with neither plane nor fixed edges, "a draft needs the
fixed plane its faces turn about"; "a draft without a fixed plane has no
plane to offset". The `.ipt` import writes a face draft whose fixed edges
lie at several heights so.

#### Draft from a parting line

```json
{"type": "draft", "body": "F1.b0", "plane": "xy", "angle": 0.0873,
 "parting_edges": ["E{F1:side0#0|F1:side0#1}"]}
{"type": "draft", "body": "F2.b0", "faces": ["F2:side(…)"], "plane": {"body": "F2.b0", "face": "F2:end(…)"},
 "angle": 0.0873, "parting_edges": ["E{F2:side(…)|F2:end(…)}"]}
{"type": "draft", "body": "F1.b0", "pull": "z", "angle": 0.0873, "angle2": 0.0524,
 "parting_edges": ["E{F1:side0#0|F1:side0#1}"]}
{"type": "draft", "body": "F1.b0", "pull": "z", "angle": 0.0873, "symmetric": true,
 "parting_edges": ["E{F1:side0#0|F1:side0#1}"], "faces": ["F1:side0#0", "F1:side0#1"]}
```

`parting_edges` drafts faces from a parting line: one or more edges of the
body, a chain, curved and in no one plane too (the edge Split Face makes
with a sketch spline projected along a direction across a curved side).
Each drafted face is replaced by the surface through its parting edges
whose normal makes `angle` with the plane square to the pull direction all
along the line, its rulings in the plane of the pull direction and the
face's normal (leaning by `angle` from the pull direction where the line
runs square to it, a little more where the line slopes; a ruling never runs
sideways along the face, so on a curved face the draft is `angle` all
round). That surface is trimmed by the faces around it as Replace Face
trims (the region between the face and the surface, closed by the
neighbours continued along their surfaces, is removed or added). A positive
angle leans the surface into the material along the pull direction:
material is removed on the pull side of the parting line and added on its
other side; the parting line and the faces beyond it stay where they are.

- **The pull direction** is `pull`'s, or without it the plane's: `plane`
  then gives only the pull direction, a plane (its normal), a planar face
  (from it into the material) or an axis, a straight edge or a sketch line
  (its direction). With `pull`, `plane` may be left out (the Draft command
  writes `pull` only); neither: "a draft from a parting line needs a pull
  direction". `flip` reverses it. Refused beside `parting_edges`: an
  `offset` ("a draft from a parting line takes no offset of its pull
  direction") and `fixed_edges` ("a draft turns its faces about fixed edges
  or drafts them from a parting line, not both").
- **One side.** `faces` left out: at each edge of the line the face on its
  pull side is drafted (the face that runs from the edge along the pull
  direction), with `other_side` the face on its other side. Given (the
  imports name them), each face must border the parting line and each edge
  must border one of them; the faces may lie on either side of their edges.
  `other_side` without `parting_edges` is refused ("only a draft from a
  parting line drafts the faces on the other side"). Where both faces at an
  edge run from it to the same side (a curved end wall and a sloping top
  that both fall away from the rim between them), the side
  cannot tell them apart: without `faces` the draft is refused, pointing
  to the faces ("both faces beside an edge of the parting line lie on the
  other side of it; pick the face to draft in Faces", or "… lie on the
  drafted side of it; …"), and the face given alone is drafted. So is an
  edge with no face on the drafted side (a pocket's wall under a top that
  leaves the rim almost level: "no face beside an edge of the parting line
  lies on the pull side of it; pick the face to draft in Faces", or "… on
  the other side of it; …"). Faces given that meet at
  corners, their parting edges in separate chains (a pocket's walls), are
  drafted in one trim: each drafted surface continued past its chain's
  ends, the region between them and the faces closed by the faces around,
  so that each ends where it crosses the next (where that fails, one
  chain after another as before). The Draft
  command's Faces in the Parting Line type writes `faces` (app/COMMANDS.md,
  "Draft: Faces of a Parting Line draft").
- **Both sides.** With `angle2`, or with `symmetric` (`angle` on both
  sides), the faces on both sides of the line are drafted: those on its pull
  side by `angle` along the pull direction, those on its other side by
  `angle2` against it, so that a positive `angle2` narrows them away from
  the line as a two-angle draft about a plane does. `faces` left out: both
  faces at each edge (refused in words where one side has none). Given:
  each face is drafted on the side of the line it lies on, and an edge may
  have a given face on each side; a given face square to the pull direction
  at the line ("a face to draft lies on neither side of the parting line
  along the pull direction"), two given faces on one side of an edge, or a
  face on both sides of the line are refused. `other_side` is refused there
  ("a draft from a parting line on both sides of it has no other side to
  choose"). The pull side is drafted first and the other side on its
  result, each side's surfaces (or, flat faces on a straight line, its
  planes) from the body before the draft. One feature with a second angle
  keeps the line, the pull direction and the faces picked once and edited
  as one item, as a two-angle draft about a plane is one.
- **The tangent chain** carries the parting line on along the edges that
  continue it smoothly end to end (one edge at each end), whether or not
  `faces` is given. At an edge the line is carried on to, a given face there
  is drafted; otherwise the face on the side where the faces at the edge it
  continues lie (refused in words where there is none): a front whose bottom
  edge runs on round a rounding into the next side drafts the front, the
  rounding and the next side.
- Edges of the line that continue each other smoothly are one chain and one
  surface: faces along one chain that meet smoothly become one face holding
  all their names. Where every drafted face is planar and its parting edges
  are straight and on one line, the draft is the draft about those edges,
  the body a draft with `fixed_edges` gives; a face that runs on smoothly
  across its parting line (the pieces of a split face) is drafted by the
  drafted surface also where it is flat and its line straight (the draft
  about the line would carry on into the piece beyond it, which stays).
- Refused in words: a face whose parting line turns a corner along it ("the
  parting line turns a corner along a drafted face …"), a parting line too
  steep for the angle (it runs within the angle of the pull direction), a
  face that runs square to the pull direction at the line, an edge with no
  face on the drafted side or with both faces drafted.
- From a line that is one whole circle square to the pull direction the
  surface is exactly a cone. From any other line it is a ruled B-spline on
  the parting line's own curve (the
  edges' curves joined, each pole moved both ways along the ruling at it),
  exact along the line, its rulings blended between the poles. It ends short
  of where the rulings of a tightly curved line meet (radius / sin(angle)
  from the line for a level one): a draft of faces that run on past that
  fails.
- Where the face runs along the pull direction at the line and curves away
  from it (a barrel drafted from its silhouette), the drafted
  surface starts inside the old face and crosses it further on: material is
  removed beside the line and added beyond it.
- The `.f3d` import translates a parting-line draft (its pull plane and
  parting tool) as such a draft, the line the edges where the drafted faces
  meet the faces of the parting tool on their body, any number of tool
  faces, the pull direction written as `pull`; a tool that meets the faces
  along no edge of the body is not translated and says so. A two-sided one
  (a second angle that is not zero) comes in with `angle2`, parametric, its
  input provenance inferred (which side the second angle drafts is
  MitCad's reading of the file); one-sided without the second angle and the
  other pull direction are guesses the history checks after it.

#### Draft: the pull direction

```json
{"type": "draft", "body": "F2.b0", "faces": ["F2:side(c1[c4,c2])"],
 "plane": {"body": "F2.b0", "face": "F2:start(…)"}, "angle": 0.0873,
 "pull": {"body": "F2.b0", "edge": "E{F2:side(c4[c3,c1])|F2:side(c1[c4,c2])}"}}
```

`pull` (optional) is the pull direction apart from the fixed plane: a plane
or a planar face gives its normal (a face's into its material, as a face
picked as the plane does), an origin or construction axis, a straight edge,
a sketch line or a fixed axis its direction, a cylinder's, cone's or torus'
face or a circular edge its axis. The faces still turn about the plane (or
their fixed edges); `flip` reverses the pull direction either way. Without
`pull` the pull direction is the plane's normal. Refused: "the pull
direction: … is not …" (a body, a point), "the pull direction: the face is
neither planar nor round …", "the pull direction has no length".

#### Draft: sides that meet in a point or a ridge

Where the drafted faces meet at a face the draft leaves (a 30 x 30 x 20 mm
block, its four sides drafted `atan(15 / 20)` about the bottom: a pyramid;
a 60 x 40 x 25 mm block at `atan(0.8)`: a ridge 20 mm long), that face is
taken away and its sides are carried on along their own planes to the point
or the ridge where these meet. The meeting may lie up to 0.000001 mm from
the face's plane, so an angle a formula gives with a rounding error in its
last digits counts; the sides keep the angle asked for. The other faces and
edges keep their names; a reference to the face that vanished, or to an edge
of it, is a lost reference.

The face that vanishes is flat, and so is each face across its edges,
drafted or not (two opposite sides alone make a gable), its outline has any
number of corners, also inward ones (an L with arms of one width ends in a
ridge with a corner), and one more edge runs off at each corner, all to the
same side: a block's top, also where the block stands on a larger body, or a
pocket's floor. About a fixed plane, One Side, Two Sides (`angle2`) and
`symmetric`, about fixed edges, and from a parting line whose edges are
straight beside flat faces.

At a steeper angle the sides meet before they reach the face, and the draft
is refused on that face (its `places`): "draft failed on a face; tilted by
this angle, the faces round it meet before they reach it; the largest angle
that fits is 36.8698 degrees" (rounded down to a ten-thousandth of a degree,
so that it builds; that angle holds for the meeting of the sides, not for
other features in the way). So it is where only one edge of the face would
shrink to nothing on the way (a block with a narrow chamfered corner): the
largest angle is then the one just before that.

#### Draft: features, roundings and hollows in the way

Where the kernel's draft gives an invalid shape, fails, or finds no place
for a vertex, the draft goes on in these ways, the walls and features
keeping their names; a refusal in words of the plain body's draft (a side
that narrows to a point) is given as it is:

- **Cut-outs the drafted faces run into** (a hole cut into the top inside
  the rim of a cone whose side is drafted steeper): the draft is made on the
  body with those cut-outs filled, and their regions are cut out of the
  result again, so each breaks out through the drafted face where it
  crosses it. A cut-out is a feature whose faces meet the rest of the body
  only along whole inner loops of the drafted faces' neighbours, on the
  material side.
- **Features standing on or cut into the body near the drafted faces** (a
  boss or pad at the rim of the top, a hole or notch at the rim or cutting
  the drafted side, also over the seam of a cylinder's or a cone's rim):
  the features are taken away and put back. A feature is
  a set of faces, joined along edges, that a feature other than the drafted
  faces' own made (by their names: `F2` in `F2:side0`), that meets the rest
  of the body and lies within the draft's reach of the drafted faces (the
  body's farthest point from the fixed plane times the angle's tangent).
  They are taken away as Delete Face does (within 20 s; a cancel request
  still cancels), the plain body is drafted, the regions they cut out are
  cut out of the drafted body again and the regions they added joined
  again: a boss hangs over a side the draft leans in under it, a notch
  breaks out through the leaning side. Where taking a feature away left an
  edge of the body in pieces (a vertex where only two edges meet between
  the same two faces), the pieces are joined first (splines that continue
  each other concatenated; every other vertex kept; where the joined body
  is not valid, the body stays as it was), and a vertex between two pieces
  by the side's seam stays on the rim.
- **Features at a rounded rim** (a pad or boss over the rounding of the
  top's edge, a notch through it, cylinders on the rounding): where the
  roundings cannot be taken away, are "no rounding of one radius" because a
  feature splits them, or cannot be made again with the features joined
  back, the features are taken away first from the rounded body, its
  roundings taken away, the plain body drafted, the roundings made again
  and the features put back: the order the body was made in. The faces the
  draft moves there are the chain and the roundings made again, not the
  top the roundings run into: a boss standing on the top over the rounding
  is not refused as standing on a drafted face. A plate whose rim is
  rounded and then notched by a notch narrower than the rounding is deep
  has the notch taken away from the plate without its rounding, the plain
  plate drafted, its rim rounded again whole and the notch cut again.
- **A drafted wall whose seam ends at a corner** (the closed inner wall
  round which a cutter's teeth stand, its seam running up to where a
  tooth's side and the floor beside it meet the wall): a drafted cylinder,
  cone or other face that goes once round an axis has a seam, the line where
  its surface closes on itself. A corner whose side plane does not go
  through the axis turns round it as the wall leans; the seam does not. The
  draft is made on the same body with the seam in the middle of the widest
  range between two corners of the wall's outline: the same points, the same
  faces and names. It is tried only where the kernel's draft fails; where
  the corner is another feature's, the ways past features above go first.
  With Two Sides, Symmetric, fixed edges and a straight parting line too.
- **A body with a closed hollow** (a shell with no face removed): only the
  outer faces are tilted. Where a hollow reaches out of the outer shell
  drafted (the body's own result, or the body without its hollows drafted
  alike), "draft failed; at this angle the drafted faces would cut through
  the body's wall into its closed hollow inside".

Refused in words where that would change a feature: "the draft adds
material in front of a cut-out that breaks out through a drafted face,
which would close it", "the draft takes material away under a feature
standing on a drafted face, which would come apart from the body" (also
pads over the drafted rim's rounding, which moves in from under them),
"the features the drafted faces run into would come apart from the body".
A protrusion standing where a side drafted inward would leave it
overhanging is no cut-out.

Where the draft gives an invalid shape and none of these ways helps, the
refusal is on the face that limits it: "draft failed on a face; tilted by
this angle, the face's edges would no longer meet the faces round it, and a
draft keeps the body's edges and corners; use a smaller angle, or another
plane or pull direction" ("… the face's outline would cross itself, …"; for
a face beside the drafted ones "with the faces beside it tilted by this
angle, the face's …"), the face in its `places`, the checker's finding in
the `detail`; where nothing is left of the body, "… the face leaves nothing
of the body; …". The kernel's failure without a cause ("draft failed; the
neighboring faces cannot follow the drafted faces", below) marks the faces
asked for.

Where the kernel's draft fails without a cause ("draft failed; the
neighboring faces cannot follow the drafted faces") and the way past
features standing at the drafted faces' edge fails too, the refusal adds
why: "…, and a feature standing at their edge cannot be taken away to draft
the body without it: the faces around it cannot be grown to close the body
where it stood" (with "in reasonable time" when the 20 s ran out), "…
cannot be taken away without taking the drafted faces with it", "… cannot
be taken away without changing the body beyond it", "… cannot be told
apart from the body to be put back after the draft", "… is not what stops
it: with the feature taken away, the drafted faces cannot be tilted
either", "… cannot be cut out of the drafted faces again after the draft",
"… cannot be joined to the drafted faces again after the draft".

Where the draft gives an invalid or empty body, or fails without a cause,
and its ways past cut-outs and features fail as well, an edge between a
drafted face (or a face its chain moves) and a face of another feature
that runs along the drafted face's seam (within 0.001 mm at its ends and
between) is named: "draft failed; a feature's edge runs along the line
where a drafted face closes on itself, so the draft would have to split the
corner there in two, and a draft keeps the body's edges and corners; move
the feature off that line, or start the face's outline elsewhere", the edge
painted, the `detail` naming the edge, its feature and the drafted face.

With Two Sides or Symmetric, where the kernel cannot draft a half and gives
no reason, or the halves join into an invalid body: if a drafted face of
that half leans out past the end of a free-form face (B-spline, Bezier,
revolution or extrusion surface) and even that face, continued, does not
meet it, "draft failed on a face; the drafted face beside it leans out past
the end of this curved face, and continued past its end the curved face
does not meet the drafted face; draft by a smaller angle or the other way",
the curved face marked by its name on the body drafted (a piece the split
cut, `X#k`, by its face `X`); otherwise the kernel's failure.

**Limits.** Rounding a drafted rim, or the rim before the draft, alone with
a radius larger than a notch's walls are long fails (the rounding's end cut
by a wall that does not cover it); rounding the rim and the notch's top
edges together builds.

#### Draft: code and tests

<!-- mcp: internal -->

- `DraftDef`, `DraftDef::check`, `DraftDef::pull_direction`,
  `DraftDef::pull_plane`, `DraftFrame` (`core/model/src/features/draft.rs`);
  the copies in `dressup_copies.rs`; the kernel's `DraftSpec` carries `pull`
  (a unit vector, before `flip`), as do `geometry::DraftSpec::pull` and the
  bridge's `DraftParams::has_pull` and `pull`; the command's Type in
  `app/commands/DraftType.cpp`.
- Geometry: `draft`, `draft_faces`, `unused_seam_curves_with_their_edges` (a
  half split along a cylinder's seam), `cannot_tilt`, `draft_reach`,
  `refuse_free_form_neighbour` (`geometry/src/faceops.cpp`);
  `geometry/src/draft_rounds.cpp` (`runs_along`, `kSideAlongPull`,
  `detail::bspline_extrusion_directions`); `geometry/src/draft_cutouts.cpp`
  (`draft_past_features` and its `why`, `draft_keeping_hollows`,
  `join_split_edges`); `draft_off_corners`, `check_draft` and
  `invalid_draft_words` (`geometry/src/faceops.cpp`) with
  `detail::seams_at_corners` and `detail::seams_moved_off_corners`
  (`geometry/src/moved_seams.cpp`); `detail::parting_faces`,
  `detail::straight_parting_planes`, `detail::parting_draft_by_surfaces`
  (its `onto`) in `geometry/src/parting_draft.cpp`; `build_within` with a
  `TimeLimit` (`geometry/src/util.hpp`); `Importer::parting_draft`
  (`core/import-replay/src/drafts.rs`), `core/ipt/src/draft.rs`.
- Sides that meet: `draft_or_meet` and `too_steep` (`geometry/src/faceops.cpp`),
  `detail::draft_to_meeting` and `detail::sides_meet_too_soon`
  (`geometry/src/draft_meeting.cpp`): the face is lowered halfway to what
  else its sides hold, the kernel drafts that body, and the face is taken
  away and its sides' edges carried on.
- The OCCT port's draft patches (`third_party/vcpkg-ports/opencascade/`,
  docs in `third_party/vcpkg-ports/docs/draft-*.md` and
  `seam-crossed-by-a-feature-taken-away-*.md`): free-form extruded faces,
  vertex placement on parallel and closed curves, a seam crossed by a
  feature taken away, a defeatured rim's vertex and the drafted rim's
  rounding (`DraftedExtrusion`, `DraftedExtrusionSection`, `Choose`), sides
  extruded off the pull direction, B-spline sides linear along a direction
  (`Draft_ExtrusionOfBSplineSurface`), a flat face leaning past a free-form
  neighbour, a closed edge's whole turn; and the rounding check of an edge
  under another rounding's ball (`JoinOverNarrowFaces`, `edgesUnderBlend`).
- `MITCAD_DRAFT_TRACE` writes where the ways past roundings and features
  stop and which seams are moved off corners (`draft features: …`, `taking the N faces of the features away ran
  out of time (20 s)`).
- Tests: `geometry.port.*` of those patches (OCCT alone);
  `geometry.draft_free_form`, `geometry.draft_through_apex`,
  `geometry.draft_to_a_point`, `cli.draft_to_a_point`,
  `geometry.draft_past_features`, `geometry.draft_hollows_and_seams`,
  `geometry.draft_defeatured_rims`, `geometry.draft_free_form_rims`
  (`test_notched_prism_rounded_across_the_drafted_seam`),
  `geometry.draft_about_sloped_top`, `geometry.draft_hole_on_seam`,
  `geometry.overhanging_boss_words`, `geometry.draft_swept_ends` (the two
  ends of a symmetric body change the volume alike, by MitCad's own
  integration `geometry/analysis/src/face_integral.cpp`),
  `geometry.draft_pull_direction`, `geometry.draft_parting_line`
  (`test_two_sided_curved_parting_line`,
  `test_tangent_chain_with_faces_given`), `geometry.suite.faceops`
  (`test_draft_fixed_edges`), `geometry/tests/test_cancel.cpp`
  (`test_build_within`); `cli.draft_neutral_plane_reported`,
  `cli.draft_parting_line`, `geometry.draft_seam_at_corner`; `app.unit`
  `draftTypeTests`; `drafts_from_a_parting_line_take_edges_and_a_pull_direction`,
  `drafts_from_a_parting_line_take_both_sides`,
  `drafts_pull_along_an_edge_an_axis_or_a_plane_apart_from_the_hinge`,
  `drafts_about_fixed_edges_take_one_edge_per_face`
  (`core/model/src/features/f2_tests.rs`);
  `a_mirrored_draft_pulls_along_the_image_of_its_own_pull_direction`
  (`core/model-tests/features-patterns`);
  `parting_line_drafts_come_in_with_the_edges_at_the_parting_tool`
  (`core/import/src/tests/dressup_tests.rs`),
  `drafts_about_fixed_edges_come_in_with_each_face_s_edge`.

### offset_face

```json
{"type": "offset_face", "body": "F2.b0", "faces": ["F2:end(…)"], "distance": 5}
{"type": "offset_face", "body": "F2.b0", "faces": ["F2:side(…)"], "distance": 2, "tangent_chain": true}
{"type": "offset_face", "body": "F2.b0", "faces": ["F2:side(…)"], "distance": -0.1, "carry_tangent": true}
```

Offset Face, and Press Pull on a face with Continue set to Offset: the
faces move along their normals by `distance`, the neighbouring faces extend
or shorten along their own surfaces, and the faces keep their names.

| Field | Value |
|---|---|
| `body`, `faces` | the faces of one body to move |
| `distance` | a value, mm, not zero ("the offset distance must not be zero"): positive out of the material |
| `tangent_chain` | default false (left out when false): also moves the faces joined to a listed one through smooth edges, grown as Replace Face grows its faces (the faces the `tangent_chains` query groups): the front of a block with a rounded corner takes the rounding and the side beyond it, and all three move by the distance. The Offset Face and Press Pull panels write it on |
| `carry_tangent` | default false (left out when false): the roundings along the faces are kept at their radius (below); the `.f3d` import writes it on for the file's offsets of faces |

**Carrying the tangent faces.** With `carry_tangent`, the faces joined
smoothly to the listed ones that run along the direction every listed face
runs along (a plane through it, a cylinder about an axis along it, a side
extruded along it) move with them, grown on through such faces, and the
roundings across that direction beside them keep their own radius. The rib
between two pockets, its walls and their corner roundings offset by -0.1:
the walls round each pocket move with them (the pockets grow by 0.1 all
round, their corner roundings by 0.1 in radius); the roundings along the
pockets' rims and at their feet are taken away, the walls offset, and the
edges rounded again at their radius between the moved walls and the top
and floors, which stay; they keep their names.

- A small facet where roundings end against each other goes with them: a
  face that meets them only along sharp edges, is bounded otherwise by the
  faces they join and the face they run into, and lies within their radius
  of them (a rim rounding that ends at a rib's bevel); the roundings ending
  on one facet are taken away together, and the rounding made again ends on
  its own facet.
- A small curved patch where the roundings run into a rounding that stays
  goes with them too: a face that meets two of them smoothly and fits within
  twice their radius (a pad whose top edges were rounded before its
  vertical corners has one at each top corner); the corner's rounding then
  grows up to the top, and the top's roundings made again round it.
- The faces beside the roundings are grown by three times their largest
  radius to close the gap (by the kernel's own reach, the size of the whole
  group, only where that does not close it). A removal that would delete a
  face beside the roundings is avoided: a small rounding beside them (a
  cylinder, or a torus round its tube, of less than a half turn) grown round
  its section to a whole turn becomes the whole surface, which the gap's
  trim drops, so the faces are then grown only to 0.9 of the length that
  would close the smallest such rounding.
- A curved piece that roundings taken away before left beside a group
  (where a foot rounding ran into a later chamfer's rounding) goes with that
  group; a rounding of the chain made by a feature that also made roundings
  beside it (a wall's corner rounded from the top down over a rim's rounding
  and its chamfer) goes with that feature's roundings and is made again with
  them at the feature's radius, unless it is a listed rounding of that
  feature or joined smoothly to one through that feature's roundings of the
  chain. A feature's corner where its roundings of several edges meet at a
  vertex (`F<k>:corner(…)`) is taken away and made again with them.
- A face of the chain reached from the listed faces only over such
  roundings taken away stays where it is (a pocket's far wall behind its
  corner roundings, the walls of a recess below them), and the rounding is
  made again between the moved face and it; such a rounding that meets no
  moved face (the recess's own corner between two walls that stay) is left
  in place.
- `carry_tangent` goes before `tangent_chain`, which would grow through the
  rim roundings into the top. Where the listed faces share no such direction
  (planes all parallel, a sphere) they move alone, as without it; a face
  beside the chain that runs across the direction and is no rounding of one
  radius between two faces is refused in words, as are roundings that
  cannot be taken away or made again.

**Faces that continue smoothly into a face that stays.** Without either
option, a face that continues smoothly into a face that stays (one piece of
a face split by `split_face`, a face tangent to a rounding that stays)
moves alone, flat or curved: the chosen faces that share edges are
thickened together by the distance along their normals, and that cell is
cut from the body (inward) or added to it (outward). So only the chosen
pieces move, never the rest of the faces they were cut from:

- the seam becomes a step along the moved face's normal, named
  `<feature>:step(<moved face>)` (`#k` for several; steps in one plane are
  one face), and the other piece stays where it is;
- where two moved pieces meet, their new positions are extended or trimmed
  to each other, so convex and concave corners at any angle close (two
  pieces at a corner by `d` in: the body loses `d·(A1 + A2)` less
  `d²·L·tan(θ/2)`, `L` the corner's length and `θ` the angle between the
  pieces' normals);
- a face that stays and meets a moved piece at a sharp edge, at any angle,
  flat or curved, extends or trims along its own surface to the piece's new
  position, as for whole faces: the cell's wall there is removed and the
  faces around it close the gap, so a pocket, hole or boss inside a moved
  piece keeps its walls on their surfaces and gets shallower or deeper by
  the distance (the walls are removed one group of walls that share edges
  at a time);
- where the two faces turn tangent somewhere along their edge (an end of a
  mitre between roundings), the face that stays can be trimmed but not
  extended. Where it curves towards the piece's new position (a convex
  rounding beside a rounding piece moved in, a concave one beside one moved
  out), it is trimmed back along its surface to that position, up to the
  tangent point, where the step along the piece's tangent edge closes
  against it, and no wall remains. Where it would have to extend (a convex
  rounding beside a piece moved out, a concave one beside one moved in),
  that side is a step along the piece's normal over the whole edge: a ruled
  face from the edge to the piece's new position, named as a step.

**Planar faces in one plane** along their normal:

- a distance that ends within 1e-6 mm of another planar face's level ends
  on it;
- lowered into the material between walls (every neighbour across an edge
  is a wall along their normal: a plane the normal lies in, a cylinder or an
  extruded surface whose axis or direction is the normal; none of those
  walls lies wholly within the distance; landing on no other face's level):
  the region the faces sweep (closed by the walls continued along their
  surfaces) is removed first, where it lies wholly inside the body (to a
  relative 1e-9 of its volume) and faces behind it do not divide it, without
  the kernel's offset of the whole body (which rebuilds every face, also
  those far from the moved ones): the walls get shorter and nothing else
  changes;
- across a step, as Move Face's ([move_face](#move_face)): where the
  kernel's offset of the body cannot keep the body's faces (a raised
  block's end offset flush with the side of the base it stands on, or past
  it), the region the faces sweep, closed by the neighbours continued along
  their surfaces, is added (or removed); flush, the moved face and the
  base's side are one face with both names, past it the overhang's
  underside is `<feature>:step(<moved face>)`. Where a face beside them
  narrows that way (a cone frustum's top moved up, a ball's or a ring's
  flat moved out) and a pad near the moved face's edge ends up with its
  corner past it, a part of the region that lies between the faces' old and
  new level, wholly on one side of the body's surface, counts too for a
  piece of the faces no part reaching the new place covers: the body is the
  frustum up to the new height with the pads joined, their sides running
  down onto the cone. Where the division of space loses pieces of the moved
  faces (or a column runs past the new place), space is divided a second
  time with the new place larger than the faces around, a plane past it,
  and each face around that closes round its axis given as two halves with
  no seam, parting away from where the other faces cross the moved faces'
  edges; a merge of coincident faces that breaks the body is undone and the
  faces on one plane, cylinder, cone, sphere or torus joined instead;
- moved into the material past the faces the feature they bound stands on
  (a rib's end into the curved wall it joins), the feature ends at those
  faces and they stay whole ([move_face](#move_face)).

Planar faces moved so are checked at their distance.

**Whole faces** (no face that stays continues smoothly from them) move by
the geometry kernel's offset of the body, which rebuilds every face of the
body, also those far from the moved ones. A face whose surface is only C0
continuous by its knots (a B-spline whose knots repeat as often as its
degree where its pieces meet with one tangent, as the inner sections of a
smooth loft through four or more sections) is offset on a working copy
that takes each such knot once less where that leaves the surface as it is
within 1e-9 mm (the input stays as it was); a face on the offset of a
surface continuous in its first derivative, which the kernel counts as C0
(the inside wall of a shelled loft from a slot to a circle), is split at
its creases into pieces continuous in their first derivative, each moving
by its face's offset or staying (`<face>#k`; a reference to the face finds
them all). A face with a true crease fails, unsplit. Where none of the ways
keeps the body's topology, the faces move [through the regions they
enclose](#move-face-through-the-regions-the-faces-enclose).

Where it cannot be built, the feature fails with the cause in words and
the faces as its places:

- "a curved face would shrink to nothing: the distance is as large as its
  radius or larger";
- "the faces cannot be moved by this distance: …" (a face narrower than the
  distance that would vanish, new positions that cannot be extended or
  trimmed to meet each other: "the moved faces' new positions cannot be
  extended or trimmed to meet each other", "the moved faces' new positions
  do not close up at this distance …");
- "the moved faces' new positions could not be cut into the body"
  (`joined to` outward);
- "the material between the moved faces and their new positions could not
  be removed from the body" (`added to` outward): the cut or join took less
  than half of the cells, so the faces would come out where they were;
- "the faces around the moved faces cannot be extended or trimmed along
  their surfaces to meet their new positions";
- "the faces cannot be moved: the body rebuilt around them does not close
  up (the geometry kernel's offset leaves gaps between the body's faces)",
  the body staying as it was (Replace Face says the same);
- "the neighboring faces cannot follow the moved faces: a face of the body
  has a crease inside it …", the creased faces as its places;
- "the moved faces would carry a face around them past the edge where it
  runs smoothly into the next face, instead of meeting that face", the face
  around and that smooth edge as its places ([past a smooth edge of a face
  around them](#moved-and-offset-faces-at-smooth-edges)).

Built among others: a drafted boss's wall moved out or in beside ribs whose
tops stand below the boss's top, also with a rib's side just beside the
cone's seam (the boss's foot split at the seam joined into one arc); a
shelled block's inner roundings and top plane moved; the side of a loft
through three or four circles by plus and minus 0.2 mm, its caps kept; the
outer wall of a hollow loft from a slot to a circle, its rims grown to the
moved wall and both ends open. Not built: a rib whose side crosses the
cone's seam below the rib's top before the move and only above it after.

#### Offset Face: code and tests

<!-- mcp: internal -->

- `OffsetFaceDef` (`core/model/src/features/offset_face.rs`, with
  `GEOMETRY_REFUSALS`: the geometry's refusals below as whole message
  templates, so that the interface shows each in one language);
  `offset_faces`, `offset_chosen`, `move_faces`, `thickening_failure`
  (`geometry/src/faceops.cpp`; with spheres turned off their poles and
  seams where the offset fails, `with_spheres_turned`);
  `offset_faces_carrying_tangent` (`geometry/src/offset_carried.cpp`);
  `move_planar_faces`, `replace_by_slab` (its whole region for faces
  lowered between walls, `between_walls_along`; the second division) in
  `geometry/src/replace.cpp`. OCCT port patches: gaps made the kernel's
  error, a moved cone's section with a rib kept on the near side, the
  foot's images joined at the seam.
- With `MITCAD_IMPORT_TRACE` the trace says for each thickened cell where it
  lies against the body (a point half the distance off each moved face in
  the cell and in the body, the cell's volume inside the body) and the
  largest tolerance of the moved faces' edges and vertices before and after
  the thickening. With `MITCAD_SHELL_TRACE` each way tried that failed, with
  its reason ("offset faces: … failed:"), and the region step's parts
  ("region: …": why a part stopping short of the new place was left out,
  each wall with its surface type, each piece of the moved faces, each part
  with how many faces lie on the new place and the walls, its pieces and
  box, which faces are split into halves, why a split at the new place
  fails, the checker's faults in a cell or the body, edges of more than two
  faces).
- Tests: `geometry.offset_face_carried_chain`,
  `geometry.offset_face_across_seams_rib` (a rib between two pockets moved
  by -0.1: the body loses the distance times the moved faces' area),
  `test_offset_split_mitre` (geometry tests), `test_end_offset_and_pulled_across_a_step`,
  `test_offset_loft_side` (`geometry.suite.press_pull`),
  `geometry.offset_face_loft_slot_circle`, `geometry.offset_face_pad_past_narrowing_edge`,
  `geometry.offset_face_wavy_band` (a band's wavy inner wall
  of twelve smoothly joined faces, rings and beads fused round its outside,
  moved -0.5, -0.1 and +0.5 from one pick with the chain on and as the
  twelve faces listed, measured at every face; a fold refused in words),
  `geometry.port.*` of the patches, `cli.offset_face_shell_roundings_reported`,
  `cli.offset_face_boss_ribs_reported`, `cli.offset_face_loft_slot_circle`.

### move_face

```json
{"type": "move_face", "body": "F2.b0", "faces": ["F2:side(c1)"],
 "transform": {"type": "translate_xyz", "x": -1.856, "y": 0, "z": -0.361}}
{"type": "move_face", "body": "F2.b0", "faces": ["F8:start(r{…})"],
 "to_object": {"type": "face", "body": "F2.b0", "face": "F2:side(c4[c3,c1])"}}
```

Moves faces of one body by a rigid motion (the `.f3d` import's moved faces
too).

| Field | Value |
|---|---|
| `body`, `faces` | the faces of one body to move |
| `transform` | a move's motion ([move, align, scale](solid-features.md#motions-of-a-move): `free`, `translate_xyz`, `translate_along`, `rotate`, `point_to_point`, `point_to_position`, also `free_values` and `frame_to_frame`); it must be a rotation and a translation ("the faces' motion must be a rotation and a translation") and must move something ("the faces' motion moves nothing") |
| `to_object` | instead of `transform`: up to an object ([below](#move-face-up-to-an-object)) |
| `context` | optional: the absolute path of the occurrence of the feature's component the move is seen at, as a [move](solid-features.md#move)'s |

Each face keeps its surface, moved; the neighbouring faces stay on their
surfaces and extend or shorten up to the moved ones. An edge between a
moved face and one that stays becomes their surfaces' intersection next to
the edge carried with its moved face, or next to the edge where it was
where that is nearer, running the nearer one's way, and the vertices
follow; a corner of a moved face on an edge that stays goes where the moved
surface crosses that edge's line next to the corner carried with the face,
or next to the corner where it was where that is nearer (a curved face
crosses the line twice; a tangent arc's circle touches it once). So a
filleted boss moves on its block further than its corners' radius, an arc
moves across its chord further than its radius, and an arc ending a block
at an angle to its sides moves out further than its centre lies behind its
ends. A rod's side moved square to its axis, its ends planes square to it,
moves the whole rod. All faces of a boss (its wall, its top and a rounding
or bevel at the top) moved along the plate it is joined to slide the boss,
its foot following on the plate, also further than the boss is wide.

Every face keeps its names, and the body keeps its faces, edges and
vertices: a motion that would make a face vanish or split, or leave an
edge's faces apart near it, fails ("the neighboring faces cannot follow
the moved faces"); one that takes the moved faces over the edge of a face
that stays (a boss moved off the side of its block) says "the moved faces
would reach past the edge of a face around them" where a face that stays
comes out invalid on its own, else "the moved faces would run past the
boundary of a neighboring face", unless the faces bound a feature that
moves whole or stretches (below). A motion that takes the moved faces past
the far end of an edge beside them says "the moved faces would pass the far
end of an edge beside them" after the same words, and one that leaves
nothing of the body (a block's top pushed past its bottom) "moving the faces
leaves no body".

**A feature moved whole.** Where the faces' rebuild fails and the moved
faces bound a feature, a boss, a pocket or a rib whose faces around close
over it when it is removed (as `delete_face` closes them) without taking
another face away with them, the feature moves whole: it is removed, the
region between its faces and the faces around extended over it (a boss
above the plate's top, a pocket's hollow under it) is moved by the motion
and added to the body again (or removed from it), and the faces around are
trimmed where they meet it. So a boss slid partly over the edge of its
plate overhangs the plate's side, and a pocket moved over the side opens it
as a notch. The moved faces and the faces around keep their names; a face
of the moved region that is no face of the body (the underside of the part
that overhangs) is `<feature>:step(<face>)` after the first moved face.
A moved region that no longer touches the body (a boss carried
off the concave face it stood on, over the flat beside it, which lies
lower) is continued along its own faces' surfaces up to the body, as an
extrusion up to the next face ends there: its named faces, each continued
past the old foot, divide the space around the body; the cells the region
fills, outside the body, from the region down to the first faces they meet,
are joined, and the faces where they meet are trimmed. The continued faces
keep the names of the faces they continue. A moved pocket that would close
inside the body (its opening below a surface that lies higher) is continued
up to the surface the same way, so that it stays open. A region that still
meets the body is joined as it is. A boss whose continued faces meet the
body over part of its foot only (moved partly over the body's edge, its foot
floating) is continued down to the faces they meet there; its part past the
edge ends on those faces continued past the edge, and that underside is a
`<feature>:step(<face>)` face. A floating boss with roundings is continued
from its faces without them: its walls run on down to the body, a rounded
foot is rounded again where they meet it (with the radius read from the
rounding's face; the new rounding keeps the rounding's names), and roundings
away from the foot (rounded top edges) stay as they are.
Refused: a feature moved where it no longer meets the rest of the body, its
continued faces meeting no face of it (a boss slid wholly off its
plate): "the moved faces would no longer meet the rest of the body: nothing
would hold them at their new place"; a floating boss whose roundings cannot
be taken off it and whose rounding's faces, continued, bound no column down
to the body: "the moved faces would no longer meet the rest of the body, and
their rounded faces cannot be continued down to it"; a rounded foot that
cannot be made again where the walls meet the body: "the moved faces'
rounded foot could not be made again where they meet the rest of the body";
a moved pocket that its continued faces cannot open to the surface (it
would lie wholly inside the material, a closed void): "the moved pocket
would close inside the body, leaving a sealed hollow there"; one whose
moved face would end up inside the body: "a moved face would end up inside
the body".

**A feature stretched.** Where the faces' rebuild fails and the moved faces
bound no feature but belong to one, as a single curved face ending a boss
(an arc end, a round boss's wall) moved past the edge of the plate's top it
stands on, the feature is stretched. The feature is the faces reached from
the moved ones across their edges without crossing a face around them (the
face it stands on), where those faces are not the rest of the body and
close over as above; the smallest such feature is taken. It is split off
the body (the plate with its top extended over the foot, the boss with a
foot face of its own), the moved faces are moved in the feature alone by
the same rebuild (the boss's sides, top and foot follow along their
surfaces), and the feature is joined to the body again (or cut from it):
the plate's top is trimmed where the foot meets it, and the part of the
foot past the plate's edge becomes the overhang's underside,
`<feature>:step(<face>)` after the first moved face. A boss whose arc end
moves out 21 mm past the plate's side grows by the distance times its
section. A feature stretched where it no longer meets the rest of the body
(a round boss carried wholly off its plate by its wall) fails as above;
where the feature's own rebuild fails too, or the moved faces belong to no
feature (an end face of a block moved alone past the edge of the plate
under it, where the block's faces reach the rest of the body, other than
the flat faces of a step below), the body's rebuild's reason stays.

**Across a step.** Planar faces in one plane moved along its normal (a
`translate_xyz`, a `translate_along`, a translating `free` matrix, or
`to_object`) may cross the body's other faces. A raised block's end moved
flush with the side of the base it stands on, or past it, cannot keep the
body's faces (the base's top would have to lose the boundary it has
there): the region the faces sweep, closed by the neighbouring faces
continued along their surfaces, is then added to the body (out of the
material) or removed from it (into it), and the faces around are trimmed
where they meet or cross. Flush, the moved face and the base's side become
one face holding both faces' names; past it, the overhang's underside is
`<feature>:step(<face>)`. A face that comes within 1e-6 mm of the level of
another planar face of the body ends on that level exactly (a typed
distance such as the nominal flush distance rounded in its last digits).
Other faces keep their names; a result that is not one valid solid fails.
Where a face beside them narrows that way, the region's parts between the
old and new level count as for [Offset Face](#offset_face).

Moved into the material past the faces the feature stands on (a rib joined
to a curved wall and the flat base the wall rises from, its free end moved
past where the wall's inner side lies near the base), the feature ends at
those faces and they stay whole: the rib is cut back to the new end where
it reaches past it and ends at the wall below that, and the wall and the
base stay whole within the rib's width. The faces that stop the region are
those that share edges with the moved faces' neighbours on two or more of
their surfaces (the wall's inner side, which the rib's sides and top run
into), each taken over its whole extent, the rib's foot on it filled; of
the removed region split by them only the parts that hold a piece of the
moved faces go. The wall's side keeps its name over the rib's old foot; the
moved face keeps its name where it is left, and goes where all of it passes
behind those faces (the rib then goes whole up to them). Offset Face does
the same.

#### Move Face: up to an object

`to_object` instead of `transform` (which is then left out; with both, "a
move up to an object takes no other motion") moves the faces, all flat, in
one plane and facing one way, along their normal to an [extent
object](solid-features.md#extrude)'s level: a `plane`, a flat `face` (its
plane; `chained` makes no difference), a `point` (a vertex, a sketch or
construction point) or a straight `line` lying in a plane parallel to the
faces (the plane through it), or a `body`: its nearest flat face parallel
to the faces in front of them, out of the material (not `through`). The
object may be on the faces' own body or another body of the component. It
is resolved on every recompute, so the stop follows an upstream edit of
the object. Refused in words: a face to move that is not flat, "the faces
to move up to an object must lie in one plane, facing the same way", "the
object is not parallel to the faces to move, so it gives them no place to
stop", "the face picked as the object is not flat, so it gives the moved
faces no place to stop", "the body picked as the object has no flat face
parallel to the faces …", "the faces already lie at the object, so they do
not move".

#### Move Face through the regions the faces enclose

`move_face` and `offset_face` keep the body's topology where the faces
around the moved ones can follow them along their surfaces, and cross a
step, move a feature whole or stretch it where those apply. Where none of
these works, the faces move through the regions they enclose with the faces
around them, so that the body's topology may change: a face may become
whole, shrink to a small piece, or vanish.

- A hole's round wall and its chamfer moved away from a flat that cut into
  the hole: the wall is a whole round afterwards, and the flat a small face
  below it where the chamfer still crosses it (the flat stays where it is).
- A chamfer offset out of the material past the round wall it meets: the
  chamfer is gone, the wall runs to the bottom, and the flat beside the
  chamfer is gone with it.
- A slanted wall offset into the material past a small notch beside its
  end: the notch's faces vanish, the wall moves by the distance along its
  whole width.

The regions are those closed by the moved faces and the faces around them
alone (each continued along its surface), with a moved face among their
sides: a hollow of the body (a hole, a pocket, wholly outside it) or a part
of it (a boss, wholly inside it). Each is described by the side of each of
these surfaces it lies on; at the faces' new place (moved by the motion, or
offset by the distance: a plane, cylinder, cone, sphere or torus offset is
one again) the region on the same sides of the moved surfaces and of the
surfaces around is the region's new place. The old regions are taken out (a
hollow filled, a part removed) and the new ones put in. The moved faces and
the faces around keep their names; a face of no face's surface is
`<feature>:step(<face>)` after the first moved face. Refused: a result in
which a piece of a moved face would stay where it was (the faces around
close only part of the region the faces move through), a result that splits
the body or leaves none, and one that is not a valid solid; the reason of
the faces' own rebuild is said then. The `.f3d` import replays such Move
Face and Offset Face items live.

**Its preview** reports what a `rotate`, `point_to_point` or
`point_to_position` motion was worked out from as `motion`, as a move's
does ([preview](core.md#preview)): a circular edge's axis in its canonical
direction, which the app's Rotate ring turns about.

#### Move Face: code and tests

<!-- mcp: internal -->

- `MoveFaceDef` (`core/model/src/features/move_face.rs`);
  `move_faces_rigidly` (`geometry/src/move_faces.cpp`: OCCT's
  `BRepTools_Modifier` with the moved surfaces, the new edges and the
  vertices where they meet; where the motion takes a face's surface onto
  itself, `onto_itself`, the edge goes with the moved face or stays as it
  is: a rounding only touches the side it runs into; the edges' curves
  are followed past the ends they are stored with, `global_curve`; an edge
  that would run backwards is refused before OCCT reads it,
  `has_turned_edge`, and a kernel failure without a message gets words,
  `with_reason`; `GEOMETRY_REFUSALS` in `move_face.rs` lists the two
  refusals as whole message templates);
  across a step `detail::move_planar_faces`, a feature moved whole
  `detail::move_feature_faces`, a feature stretched
  `stretched_feature` with `detail::feature_region` and
  `detail::feature_joined`, a rib's end `replace_by_slab`'s `trim_behind`,
  `faces_behind`, `trimmed_behind`, through regions `move_through_region`
  (`geometry/src/replace.cpp`).
- Tests: `move_face_moves_faces_by_a_rigid_motion`,
  `move_face_moves_flat_faces_up_to_an_object`
  (`core/model/src/features/f2_tests.rs`, mock kernel);
  `geometry/tests/test_move_faces.cpp` (`test_moves_that_change_the_faces`,
  a block's top pushed past its bottom and onto it;
  `test_end_moved_across_a_step`,
  `test_end_offset_and_pulled_across_a_step`, a round boss slid along its
  plate, sharp, chamfered and rounded, `test_boss_slid_off_its_plate`,
  `test_pocket_moved_over_the_side`, `test_arc_end_moved_out`, an arc end
  at an angle to its sides and a tangent one moved out 4.9 to 20,
  `test_single_wall_moved_off_its_plate`,
  `test_rib_end_moved_into_a_curved_wall`, `test_boss_moved_off_a_curved_face`,
  `test_pocket_moved_under_a_curved_face`, `test_pocket_sealed_inside_the_body`,
  `test_boss_moved_half_past_an_edge`, `test_rounded_foot_floating`,
  `test_rounded_top_floating`);
  `geometry.move_faces_through_region`;
  a call that does not return, given up on a cancel (`OcctKernel::move_faces`,
  `core/ffi-kernel/src/kernel/abandon.rs`): `core.bridge`
  (`test_kernel_calls_given_up_by_family`) and
  `tools/ui-move-face-cancel-in-place-test.sh` (Esc and Cancel in Edit in
  Place);
  `cli.move_face_boss_over_edge` (`tools/cli/ctests/move-face-boss-over-edge.cmake`:
  a boss lifted and moved half over its plate's edge);
  `cli.move_face_boss_curved_face`; `cli.f3d_reported_deleted_sketches`;
  `cli.move_face_reported`
  (`tools/cli/move-face-reported-test.cmake`: the reported designs are found
  under `MITCAD_MITCAD_REPORTED` in their `github-<n>/` folders by their
  content ids, unpacked into the build folder and opened by `mitcad-cli run
  --open` with `tools/cli/tests/move-face-reported/move_face_reported<issue>_*.json`,
  a design's scripts in one run, each alone too when that fails, the
  failures listed together, a missing design skipped;
  each case previewed and committed, one body with the expected volume and
  the moved faces in their places and by their names: a round boss's wall,
  chamfer and cap by Free Move (12.4, 0, 0) mm and an eight-arc boss's
  sides and cap by (0, 8, 0) mm; a rounded eight-arc boss's 17 faces moved
  and turned about the pivot the application gives a free move, the middle
  of their bounding box (`centerOf`, `app/commands/CommandSupport.cpp`,
  `R = Rz Ry Rx`, `p -> R (p - c) + c` in `freeMatrixOf`,
  `app/commands/MoveDragMotion.cpp`); a raised block's end moved short of,
  flush with and past the plate's side and as an overhang by Move Face,
  Offset Face and Press Pull Straight and Along the walls, and Move Face To
  Object up to the side as a face and up to the plate's body; a rib's end
  moved and offset into the wall it joins).

### press_pull and face_run

Press Pull on a face has three ways to continue: **Offset**
([`offset_face`](#offset_face): the face moves along its normal, its
neighbours follow on their own surfaces), **Straight** and **Along the
walls**, the last two the `press_pull` feature:

```json
{"type": "press_pull", "body": "F2.b0", "faces": ["F2:end(r{c1})"], "continue": "along",
 "distance": 25}
{"type": "press_pull", "body": "F3.b0", "faces": ["F3:top"], "continue": "straight",
 "distance": 10, "taper_type": "scale", "end_scale": 1.1}
{"type": "press_pull", "body": "F3.b0", "faces": ["F3:top"], "continue": "straight",
 "distance": -10, "taper_type": "draft", "taper_angle": "-3 deg"}
```

| Field | Value |
|---|---|
| `body`, `faces` | planar faces of one body (each name every face it finds); each continues on its own |
| `continue` | `straight` (default): the face carried along its own normal, unturned, the new walls running straight from its outline (the face extruded as a profile and joined); `along`: the end follows the walls' course and the face turns with them, so that it stays square to the run (below) |
| `distance` | a value, mm, not zero ("the press pull distance must not be zero"): the length of the path of the face's area centre, an arc's along a turn. Positive out of the material (the new piece joined), negative into it (cut) |
| `taper_type` | `none` (default), `draft` or `scale` |
| `taper_angle` | `draft`: a value, between -85 and 85 degrees ("the taper angle must be between -85 and 85 degrees"; "a draft taper needs its taper angle"); each wall of the new piece leans by it from its edge on the face, outward positive, as Extrude's Taper Angle leans it (the outline grows, holes shrink; corners as Extrude's taper makes them), by `t tan(angle)` at run length `t` |
| `end_scale` | `scale`: a value, more than 0 (1.1 is 110 %; "the end scale must be more than 0 %: the face would close to nothing"; "a scale taper needs its end scale"): the face's whole outline grows or shrinks about its area centre, every point in proportion, linearly with the run's length to this at the end |

**Along the walls.** The faces beside the face (its walls) decide the run:

- all of revolution about one axis (tori, cones, cylinders and surfaces of
  revolution about it, spheres centred on it, planes square to it), as a
  Revolve or a bent sweep leaves them: the face is revolved about that
  axis. There is no limit at the walls' inner radius: the run can go round
  the whole bend, up to a closed ring (the end meeting the body's other end,
  both gone). A turn that would run into the body fails, "the turn runs
  into the body itself; make it shorter", the body's faces it reaches
  painted; one of a whole turn or more, "the turn comes round to the face
  itself; make it shorter";
- all parallel to one direction not in the face's plane (planes containing
  it, cylinders and extrusions along it): the face is carried along that
  direction, unturned;
- otherwise: "the walls do not continue as a turn or a straight run; use
  Offset or Straight", the walls that stop it painted.

Along a turn a taper grows linearly with the arc length: the end's section
is the face scaled (Scale) or as Extrude's taper leaves it at the run's
length (Draft), the sections between changing linearly along the arc. On a
round tube the two tapers make the same cone; on a profile with corners and
slots they differ (Draft narrows a slot as its walls lean, Scale keeps its
proportions). A face that is not flat fails ("the face is not flat:
Straight and Along the walls take a flat face; use Offset"), as does a
draft that closes the face before the end of the run ("the taper closes the
face to nothing before the end of the run; make the angle or the distance
smaller"). Straight and Along the walls along the face's normal (no taper)
end on another planar face's level within 1e-6 mm as Offset Face does; their
prism is joined or cut.

**Names.** As an extrusion of a face (`extrude` with a face profile): the
new walls `<feature>:side(<edge>)` by the face's edge's name in the body,
the piece's cap on the face `<feature>:start(<face>)` (gone in the result)
and the moved end `<feature>:end(<face>)`, which also keeps the face's own
names, so that what referred to the face finds the moved end. New walls on
the surface of the walls they continue are joined with them into one face
holding both names. The feature changes `body` and keeps its uid; the body
is not modified otherwise.

#### The `face_run` query

The query tells Press Pull's panel how a face's walls
continue (its handle runs along the arc for a turn) and whether the face is
a feature's moving end, whose own edit Press Pull offers instead of a new
feature:

| Query | Fields | Result |
|---|---|---|
| `face_run` | `body`, `face` | `center` (its area centre) and `normal` (out of the material) of the face, `reach` (mm, how far its outline reaches from the centre at its farthest point: Scale's angle there is `atan(reach (end_scale - 1) / distance)`), `along`: `{"kind": "straight", "direction"}`, `{"kind": "turn", "origin", "axis", "radius"}` (the right hand turn about `axis` goes out of the material; `radius` the centre's distance from it) or `{"kind": "none", "refusal"}` (the error a person reads, with its places); `feature_end`: `{"uid", "name", "type", "input"}` where the face is the moving end of an `extrude` (Distance's end, both ends of Symmetric, Two Sides' start for `distance` and end for `distance2`, the end up to an object), a `revolve` (`angle`, `angle2` alike) or a `sweep` (`fraction`, `fraction2`), the input its panel moves it by (empty: none of its own); or the free end of a cut-to-length BUILD part (`derived_part`, input `length`, `name` the component's name; not the end it is placed from, none while its length is bound: [BUILD: a part's automatic name](build.md#a-parts-automatic-name)); else null |

A face that is not one face of the body, or not planar, is an error.

#### Press Pull: code and tests

<!-- mcp: internal -->

`PressPullDef` (`core/model/src/features/press_pull.rs`); the query in
`core/model-api/src/press_pull.rs` (`build_part_end`); `Kernel::press_pull`
and `Kernel::face_run` (`geometry/include/mitcad/geometry/press_pull.hpp`).
Tests: `geometry.suite.press_pull` (a bent tube's end along the bend past
the walls' inner radius, past the bend's arc and round to a closed ring,
square to the run, by Pappus' volumes; Draft and Scale on a T-slot bar's end
and a round rod's, straight and along a bend, outward and inward; the
refusals), `core.model.features-surface` (`press_pull_tests.rs`, mock
kernel: fields, edit, undo, names after a parameter change, the `face_run`
query and its feature end), the UI test
`tools/ui-scripts/press-pull-continued.mitcad-ui` on Linux
(`tools/ui-press-pull-continued-test.sh`).

### delete_face

```json
{"type": "delete_face", "body": "F2.b0", "faces": ["F3:fillet(E{…})"]}
```

Removes the faces of one body and heals it (the geometry kernel's
defeaturing): the neighbouring faces extend, and are trimmed by each other,
until they close the gap. The other faces keep their names.

- Where a neighbour has to grow until it meets a face that is not next to
  the deleted ones (the underside of an overhang deleted: the wall below it
  rises to the top above), the delete is tried once more with the
  neighbours' extensions trimmed also by the faces next to the neighbours,
  so the overhang goes and the faces around it lose their parts above the
  gap. A neighbour that grows all the way round its surface (a rounding
  beside the wall) keeps its seam out of its own region, and two faces of
  one surface that the body keeps apart (two pieces of a hole's wall meeting
  across its seam) are not joined into one face.
- **A wall of a closed channel.** Where the faces cannot be deleted on
  their own, the delete looks for a ring of faces round a thin channel
  through the body that a deleted face is a wall of (a tunnel whose walls
  meet each other at concave edges all round it, as a pipe's cut leaves
  beside a corner of the body): the face and two to five others, each
  meeting the next at an edge concave all along, those edges apart from
  each other (faces round one corner meet at its vertex: a channel's end).
  The ring's walls are deleted with the face, and so is an end face that
  only the walls bound (a blind channel's end). The faces at the channel's
  ends and beside it close it, each extended by half the walls' extent at
  most; the narrowest ring that gives a valid solid is taken (at most four
  are tried), and the result has none of the ring's faces.
- **Closed over.** Where the faces around lie on the same surfaces as the
  deleted faces (a region `split_face` cut out of a face), they close over
  them and the body keeps its shape: only the edges around the deleted faces
  go. The feature then has a remark (shown in the command panel while it is
  open, an `info` notice in the results of `add_feature` and
  `edit_feature`, nothing in the timeline's level): `The faces around lie on
  the same surfaces as the deleted faces and close over them, so the body's
  shape is unchanged: only the edges around the deleted faces are gone.`
  It is given where points inside each deleted face (every face the name
  stands for) all lie within 1e-5 mm of the healed body's faces; a kernel
  that cannot list or measure the points says nothing.
- A rounding between faces a file stores as B-splines (planar B-spline
  patches, an extruded side as a B-spline surface closed but not periodic
  round the outline) is taken away as on a body of planes.
- Several parts deleted together (faces that do not touch each other) are
  closed each as it is alone, so their order in `faces` does not change the
  body, also where they border one free-form face and one of them is many
  times longer than another.
- Refused, the body keeping its faces: "the faces cannot be deleted: the
  neighboring faces do not close the gap" (two opposite sides of a box),
  "a face could not be deleted".

The `.f3d` import reads the file's deletes so (an overhang's underside, a
channel's wall) as parametric items checked against the file's states.

#### Delete Face: code and tests

<!-- mcp: internal -->

`DeleteFaceDef`, `CLOSED_OVER` (`core/model/src/features/delete_face.rs`;
the points from `Kernel::face_points` and their distances from
`Kernel::boundary_distances`); `delete_faces`, `channel_filled`
(`geometry/src/faceops.cpp`); OCCT port patches for the gap closed by the
faces beyond the adjacent ones
(`third_party/vcpkg-ports/opencascade/*-bopalgo-removefeatures-gap-closed-by-the-faces-beyond-the-adjacent-ones.patch`,
`third_party/vcpkg-ports/docs/defeaturing-*.md`) and for a closed
intersection line ended across the closure of a closed surface
(`ClosingPoint`). Tests: `geometry.suite.faceops` (`test_delete_faces`: a
disc split out of a block's top by a circle and a piece of the top split by
a line deleted, a valid block of six faces), `geometry.delete_channel_wall`
(a blind tunnel in a block), `cli.delete_channel_wall_reported` (both
reported deletes on the design's own stored bodies, which the import writes
without a replay), `geometry.delete_faces_gap_case`
(the reported delete on the file's own state under `MITCAD_GEOMETRY_CASES`),
`geometry.port.*` of the patches, `cli.delete_face_closed_over`
(`tools/cli/tests/delete_face_closed_over.json`), `f3d.corpus_designs`
(the design's row: both deletes parametric), `delete_face_closed_over_tests`
(`core/model-tests/features-solid`, mock kernel).

### replace_face

```json
{"type": "replace_face", "body": "F2.b0", "faces": ["F2:end(…)"],
 "target": {"origin": [0, 0, 25], "normal": [0, 0, 1]}, "tangent_chain": true}
{"type": "replace_face", "body": "F2.b0", "faces": ["F2:end(…)"], "target": {"body": "F4.b0"}}
{"type": "replace_face", "body": "F2.b0", "faces": ["F2:end(…)"],
 "target": {"origin": [0, 0, 25], "normal": [0, 0, 1]}, "carry_tangent": true}
```

Replaces faces of any surface type with a target: a plane (`offset` moves
it along its normal), a face of a body (any surface type; a face of the
body itself too) or a body (all its faces, such as a surface body; not the
body itself: "the target: body … cannot replace its own faces"); sketch
curves are refused ("the target must be a plane, a face or a body").

- The neighbours extend or shorten along their own surfaces to it; the new
  face is `<feature>:replace(<face>)` (pieces `#k`) and the neighbours keep
  their names.
- Planar faces onto a plane or a planar face move there. One tilted to the
  target moves past it everywhere, its whole outline (a round top's circle,
  not only its vertices), and is cut back to it, so a cylinder's top onto a
  slanted plane becomes the ellipse where they meet. Otherwise the region
  between the faces and the target, closed by the neighbours continued
  along their surfaces and by the target (when it is one face) continued
  along its own, is added to or removed from the body; B-splines continue by
  extrapolation, so their results are close, not exact.
- The target need not cover the faces' neighbourhood (it is continued); a
  face with the target on both sides goes to the nearer side (the smaller
  region).
- **Through the body**: faces replaced into the material up to the body's
  far side or past it (a pocket's floor onto the outside face under it, or
  onto a plane beyond that face) remove the region between them and the
  target as far as the body goes: the wall between goes and the opening is
  open, with no face of no thickness across it. Planar faces onto a plane
  or a planar face take this region too where the region they sweep reaches
  the body's surface. Of a face with the target on both sides, a region
  through the body counts only when the other side has none. A region that
  would add material past the body's other faces does not count (`the
  target passes beyond the other faces of the body`).
- **Past a face beside them**: planar faces onto a plane or a planar face
  whose move passes over a face that stays beside them (one sharing an edge
  with a moved face and lying wholly between its place and its new one
  along its normal, so that it would shrink to nothing or turn inside out)
  take the region between them and the target too, and that face goes with
  it. So a pocket's floor onto the top fills the pocket, and a shell's
  inner ceiling onto the rim 3 mm below it (or the rim onto the ceiling)
  removes the wall between them and joins the two in one face.
- **Onto a face of the same body**: the target face is continued past its
  edges on a copy of its surface (a B-spline extended along its open
  directions); where the target is a face of the replaced faces' own body
  (rib ends that stick out of a rounding replaced by that rounding), the
  body's faces on the target's surface move onto the continued copy too, so
  that the new faces merge with them: the merged face holds the target's
  name and the new face's (`F8:replace(…)`). Planar targets merge by their
  geometry.
- `tangent_chain` (default true) also replaces the faces tangent to the
  replaced ones, such as the straight sides of a slot with its round end;
  replacing only the round end needs `"tangent_chain": false`.
- `keep_appearances` (default false, left out when false; the panel's
  Keep Appearances): the new face keeps the look of the
  target face or body it lies on ([Faces keeping tool
  appearances](solid-features.md#faces-keeping-tool-appearances)).
- **`carry_tangent`** (default false, left out when false; the application's
  Replace Face leaves it off): with it and `tangent_chain` on, the faces the
  chain adds are not replaced by the target: they move with the faces
  replaced, by the same translation, and the faces outside the chain extend
  or shorten to them as Move Face's neighbours do. A block whose two long
  top edges are rounded, its top replaced by a plane above it: the top lies
  on the plane, the rounds are raised with it (same radius), and the long
  sides tangent to the rounds reach up to them; the volume grows by the
  block's section times the distance. The faces replaced must be flat, in
  one plane parallel to the target, which is a plane, a flat face or a body
  whose faces all lie in one plane; otherwise refused in words ("… only
  where the replaced faces are flat", "… only onto a target parallel to
  them", "… only onto a plane or a flat face"). Where no face is tangent to
  the faces replaced, the result is the plain replace's. The `.f3d` import
  sets it where the file's replace face has its tangent chain on.
- Refused: `the target does not meet the body where the faces are`, `the
  target splits the body`, `face … could not be replaced` (the target does
  not reach all of it), for planar faces onto a plane `the target is
  perpendicular to face …`, and, as for Offset Face, "the faces cannot be
  moved: the body rebuilt around them does not close up …".

#### Replace Face: code and tests

<!-- mcp: internal -->

`ReplaceFaceDef` (`core/model/src/features/replace_face.rs`);
`replace_faces` (`geometry/src/faceops.cpp`), `replace_by_slab`,
`on_surfaces` (`geometry/src/replace.cpp`); `replace_faces_carrying_tangent`
(`geometry/src/replace_carried.cpp`, which moves the chain with
`move_faces_rigidly`'s rebuild), `Kernel::replace_faces_carrying_tangent`.
Tests: `test_replace_past_a_wall` (`geometry.suite.faceops`),
`test_replace_by_own_spline_face` (`test_faceops.cpp`),
`geometry.replace_face_carried_chain`, `cli.replace_face_shell_rim_reported`,
`cli.extrude_replace_reported`, `replace_faces_with_the_files_tangent_chain_carry_it`
(`mitcad-import`), `carry_tangent_is_off_unless_given` (`mitcad-model`).

### split_body

```json
{"type": "split_body", "bodies": ["F2.b0"], "tool": "yz", "offset": 20, "extend": true}
```

Cuts each body by a tool: a plane, a face (with `extend`, the default,
grown along its surface: planes, cylinders, cones and spheres), a body or
sketch curves. A body the tool does not divide fails it ("the splitting
tool does not divide the body"); a body listed twice ("body … is listed
more than once") and a body as its own tool ("body … cannot split itself")
are refused.

A solid is divided into solids, a surface body into surface bodies: one for
each group of faces that the tool leaves joined through shared edges, open
at the cut, where no face is added. Sheets that a surface body already held
apart are pieces of their own too, but the tool must divide at least one of
them. Solids and surface bodies may be split together.

| Field | Value |
|---|---|
| `bodies` | the bodies to split |
| `tool` | the splitting tool |
| `more_tools` | further tools like `tool`, the bodies divided by each one after another: each divides the pieces it reaches and leaves the others, and one that reaches none fails ("splitting tool <k>: it divides nothing"); the cells are those of all the tools at once; `offset` and `direction` belong to `tool` |
| `offset` | moves a plane tool along its normal |
| `direction` | the direction sketch curves are swept along, the sketch's normal by default |
| `extend` | default true: a face tool grown along its surface, open sketch curves lengthened ([below](#split-body-the-extended-tool)) |
| `tool_links` | where tool bodies of other components are seen ([below](#split-body-tools-of-other-components)) |
| `keep` | the pieces to keep ([below](#split-body-keeping-only-some-pieces)) |
| `keep_appearances` | default false (left out when false; the panel's Keep Appearances): the cut faces of a face or body tool keep the look of the tool face they are named after ([Faces keeping tool appearances](solid-features.md#faces-keeping-tool-appearances)) |

**Sketch curves** are swept along `direction`: curves that bound regions of
the sketch as the edges of those regions; when a chosen curve bounds no
region (an open line or chain), the chosen curves themselves, swept both
ways far enough to pass through the bodies, as a surface body of faces
`<split>:side(<curve>)`. Open curves that cross each cut: two crossing
lines make four pieces, as they do as `tool` and `more_tools`. Each chain
(curves joined end to end) is swept on its own, and the split takes every
part of a tool body (each shell, face or solid of it) as a tool of its own,
so that parts that cross are cut where they meet; Split Face and Trim cut
the same way. With no curves chosen: a sketch's regions, or every curve but
construction curves of a sketch without regions. A curve the sketch lacks
fails with `<sketch> has no curve <c>`, a sketch whose curves are all
construction curves with `<sketch> has none of the curves`.

**Pieces and names.** The pieces come in order along a planar tool's normal
(else in geometric order): the first keeps the body (uid and name), the
others are new bodies of the split (`<split>.b0`, …, named `Body<n>`);
later evaluations keep the pieces' ids by matching them with the pieces
remembered ([Body ids of a split's pieces](solid-features.md#body-ids-of-a-splits-pieces))
and, for a single plane, by their sides ([below](#split-body-piece-ids-by-the-sides-of-its-plane)).
The cut faces are `<split>:split` (`<split>:split(<tool face>)` for a face
or body tool, `<split>:split(<segment>)` for curves that bound regions and
`<split>:split(<split>:side(<curve>))` for open curves), and faces cut in
two get `#k`. "body … has no pieces" where the split leaves nothing.

#### Split Body: keeping only some pieces

```json
{"type": "split_body", "bodies": ["F1.b0"], "tool": "yz", "offset": "cut",
 "keep": [{"side": "front"}]}
{"type": "split_body", "bodies": ["F1.b0"], "tool": {"body": "F2.b0"},
 "keep": [{"point": [5, 10, 5]}, {"point": [25, 10, 5]}]}
```

`keep` lists the pieces to keep; the split removes the others itself, in
the same command (one undo step). Without it (or empty) every piece stays.
Each entry picks pieces again at every evaluation:

- `{"point": [x, y, z]}` (the split's component coordinates) keeps the
  piece that holds the point inside it; a point on a piece's faces holds
  nothing; a point that is not finite is refused.
  Of a surface body it keeps the piece the point lies on (within 1e-5 mm);
  a point on the cut of two pieces holds neither;
- `{"on": {"body": "F1.b0", "point": [x, y, z]}}` is the same for the pieces
  of that one of `bodies` alone, as sheets may lie on each other or cross
  where the point is; a body that is not split is refused ("a piece to keep
  is of body …, which is not split");
- `{"side": "front"}` or `{"side": "back"}` keeps the pieces on that side of
  the plane tool as the plane is now (`front`: where its normal points,
  `offset` included), so moving the plane keeps the same side. Only with a
  single tool that is a plane: "a side of the plane keeps pieces only of a
  single plane tool: keep pieces by their points with further tools", "a
  side of the plane keeps pieces only when the splitting tool is a plane:
  keep pieces by their points".

The kept pieces get their ids among themselves as above: the first kept
piece keeps the body's id and name, so keeping one piece trims the body. A
body none of whose pieces is kept is removed. An entry that picks no piece
warns `a piece to keep is gone (no piece holds point 2 (100, 10, 5)): the
others are kept` (`no piece lies in front of the plane`, `no piece lies
behind the plane` for a side); when no piece is kept at all the split
fails: `none of the pieces to keep is left (…): pick the pieces to keep
again`. Reorient Design turns the points with the design.

A preview of a split body lists every piece before keeping, also when the
split kept none, as `piece_choices`: `[{"body", "point", "keep", "kept"}]`,
one per piece in the order of the bodies and of their pieces along the
tool: `point` lies inside the piece (its centre of mass when that is
inside, else, of the inside points of a grid over its box, the one farthest
from its faces among the 16 nearest the centre), and on a surface body's
piece (of points inside its named faces, the one nearest its centre of
area); `keep` is the entry that
keeps it (its side when it is the only piece on that side of a single plane
tool and one body is split, else its point, a surface body's with `on`) and
`kept` says whether the
split keeps it. A piece the kernel finds no such point of is not listed.
The list is made for the preview alone: a split evaluated without it (an
import, a recompute) is evaluated again when its command is first opened.
The Split Body panel draws a dot at each `point` and writes the `keep` of
the dots clicked (app/COMMANDS.md, "Split Body's Keep").

#### Split Body: tools of other components

```json
{"type": "split_body", "bodies": ["F7.b0"], "tool": {"body": "F2.b0"},
 "tool_links": {"F2.b0": {"source": "O1", "target": "O2"}}}
```

A body tool, or the body of a face tool, may be a body of another component
when `tool_links` names where it is seen, as a combine's tools do
([combine](solid-features.md#combine)); it is read there, moved into the
split's coordinates and left as it is. A linked body that is no tool is
refused ("body … is linked but not a tool"). The Split Body panel writes
`tool_links` for a face or body picked in an occurrence of another
component (app/COMMANDS.md "Split Body's tools of other components"); the
`.f3d` import writes them too. Without its link such a tool fails the split
in words, without the body's id: `the splitting tool is in A, another
component, and the split does not say where that component is placed: pick
the tool again in the view, where that component is seen` (activating A
would not help: the split belongs to the component of the bodies it
splits). Tools and `tool_links` are references of the split: what they name
is a dependency.

#### Split Body: piece ids by the sides of its plane

A `split_body` whose tool is a single plane (no `more_tools`) gives its
pieces their ids by matching their volumes and centres ([Body ids of a
split's pieces](solid-features.md#body-ids-of-a-splits-pieces)) and also by
the side of the plane each piece lies on (front along the plane's normal,
judged by the piece's centre of mass), so that a piece keeps its id however
much its size changes: a 40 x 50 x 30 mm box split by the xy plane keeps
its lower piece as the box's body and its upper piece as `F3.b0` when its
length becomes 20 mm and 50 mm again, and a `shell` of the upper piece at
the cut face (`F3:split`) keeps building.

- The sides count when there is at most one piece on each side and the
  pieces the last evaluation made (the remembered pieces not `gone`) are
  one on each of the same sides, their remembered centres judged against
  the plane as it is now. Each piece then takes the id of the remembered
  piece made on its side, also when its volume and centre would match
  nothing or another remembered piece.
- A piece that matches by measures a remembered piece `gone` on its side
  whose id is older than that of the piece made there (the body split, then
  the split's own ids by number) takes that older id back, and the newer id
  is gone: a design saved with a piece under a newer id gets the older one
  again when a parameter is set back near the value at which the piece last
  had it, and keeps it from then on. Opening such a design changes nothing.
- Otherwise the matching by measures alone holds: more pieces on one side,
  a side without a remembered piece or a remembered piece without a piece
  (a piece truly removed, for example a `keep` side changed: its id is gone
  and a feature that names it fails, `body F3.b0 is a piece SplitBody1 no
  longer makes (its pieces changed)`), two remembered centres on one side
  (the plane moved past one of them) or a remembered centre on the plane.
  Splits by a face, a body, sketch curves or several tools keep that
  matching too.
- Nothing more is saved: `split_pieces` holds the remembered pieces, and
  the sides come from the remembered centres each time.

#### Split Body: the extended tool

With `extend` (the default) on `split_body`, `split_face` and
`trim_surface`, open sketch curves as the tool (curves that bound no
region, swept both ways along `direction`) are first lengthened chain by
chain (a chain: curves joined end to end), so that a short sketch line
beside a body splits it where the line carried on would cut it:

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

The lengthened curves keep their names: the cut faces are still
`<split>:split(<split>:side(<curve>))`, a spline's straight piece's `#k`
beside its own. With `extend` false the curves cut as drawn; planes, faces
and bodies are not lengthened. A line that, carried on, still passes beside
the body fails the split ("the splitting tool does not divide the body").

Curves that bound regions cut as the regions' edges and are not lengthened.
The exception is a `split_body` whose region edge ends inside a body
although the chosen curve goes on, with the edges leaving a body whole: it
sweeps the chosen curves themselves, as open curves
([Extend Splitting Tool lengthens open sketch curves](solid-features.md#extend-splitting-tool-lengthens-open-sketch-curves)).

A preview of `split_body`, `split_face` or `trim_surface` with `extend` and
a plane, face or sketch-curve tool shows the tool as the feature extends
it: the preview reports `"tool": true` and `preview_tool_shape()` returns
it (with `tool_instances`), so that a display can show where the cut runs.
It is the faces the operation itself cuts with (a plane as a face across
the box, a face grown along its surface, the swept curves with open ones
lengthened: the same construction, `Kernel::extended_tool`), clipped to
the box of the bodies split (of every body of a `split_body` together)
grown on every side by 5 % of its diagonal, at least 1 mm. A `split_body`
with `more_tools` shows every plane or face tool, in one compound. Without
`extend`, with a body as the tool, or where the kernel cannot make it (a
tool that does not reach the box), there is none; the split itself is not
affected. Only a preview makes it: it is made again for every preview of
the feature, also when the split's result comes from the cache, and is kept
in the preview's result, never in the feature's output, the cache or the
result store; recomputes, commits (which reuse the preview's result) and
imports do not make it. The app logs its box (`Preview extended tool:`).

#### Split Body: code and tests

<!-- mcp: internal -->

- `SplitBodyDef`, `KeepPiece`, `PieceChoice`
  (`core/model/src/features/split_body.rs`); the ids in
  `core/model/src/features/pieces.rs`; `extended_chains`
  (`core/model-leaves/src/features/tool_curves.rs`, the geometry of the ends),
  `extended_open_chains` and `curves_sheet`
  (`core/model/src/features/face_refs.rs`), `TrimSurfaceDef::curve_chains`
  (`trim_surface.rs`); the kernel's `bounding_box`, `free_curves`,
  `extrude_sheet`, `measure_between`, `Kernel::extended_tool` (the OCCT
  kernel's `geometry::extended_tool`); the preview's tool from
  `Evaluate::preview_tool` for the feature `Cache::preview` names while
  `Document::preview_state` computes, kept in `Recomputed::preview_tool`;
  `geometry/src/split.cpp`; surface bodies: `Kernel::split_sheet`,
  `geometry/src/split_sheet.cpp`.
- Surface bodies: `split_body_keep_tests.rs`
  (`pieces_of_surface_bodies_are_kept_on_their_own_body`,
  `a_piece_of_a_surface_body_keeps_its_id`), `test_split_sheet`
  (`test_split.cpp`), `cli.split_surface_bodies`
  (`tools/cli/split-surface-bodies-test.py`).
- Tests: `core.model` (`f2_tests.rs`, `surface_modelling_tests.rs`,
  `piece_ids_tests.rs`: `a_cut_matches_its_pieces_by_their_measures_only`),
  `core/model/src/features/pieces.rs` (the sides, the reporter's pieces, the
  saved design's repair, several pieces on a side, a side removed, a plane
  moved past a centre), the unit tests of `tool_curves.rs`,
  `a_split_previews_its_extended_tool_past_the_bodies`,
  `a_trim_previews_its_extended_tool_past_the_body`,
  `core/model-tests/features-surface/src/split_body_sides_3846_tests.rs`
  (a box resized 50 → 20 → 50 mm with its upper piece shelled, saved,
  reopened and resized again, undone; a kept side changed), `geometry`
  (`test_split.cpp`), `cli.split_body_sides_reported`
  (`tools/cli/split-body-sides-reported-test.py`), `cli.split_extended_curves_reported`,
  `cli.split_open_curves_reported`.

### split_face

```json
{"type": "split_face", "body": "F2.b0", "faces": ["F2:end(…)"], "tool": {"sketch": "F6"},
 "direction": [0, 0, 1], "extend": true}
```

Splits faces of one body along a tool: a plane (`offset` moves it), a face
(grown along its surface with `extend`), a body or sketch curves swept
along `direction`, as [`split_body`](#split_body) takes them (open sketch
curves lengthened with `extend` as there). The shape does not change: the
pieces keep the face's name with `#k`. Every face must be split ("the tool
does not split one of the faces", the face its place); a tool body that is
the faces' own body is refused ("a body cannot split its own faces"). A
region that crosses a cylinder's or a cone's seam is one face: the pieces
the split leaves on either side of the seam are joined, every other edge
kept. A region split out of a face can be moved alone by
[`offset_face`](#offset_face) or closed over by [`delete_face`](#delete_face).

```json
{"type": "split_face", "body": "F1.b0", "faces": ["F1:side0"], "tool": {"feature": "F3"}}
```

The tool may also be a [curve feature](sketch-3d.md#curve-features)'s
curve lying on the faces, `{"feature": "F3"}`, as
[`trim_surface`](sweeps-surfaces.md#trim_surface) takes it: the named faces
are split where it lies, with no sweep (`Kernel::split_faces_along_curves`,
`geometry/src/surface_edits.cpp`: the curve first cut where it crosses the
named faces' edges and only its parts on them imprinted, so other faces
stay whole), an open curve lengthened with `extend` along the surface to the
boundary of the face it ends on, a curve farther than 0.01 mm from the body
refused in words. A face the curve does not divide fails with `the curve
does not split one of the faces: it must run across the face from edge to
edge or close on itself` (the face painted), a curve on none of the named
faces with `the curve does not lie on the faces to split`. A region that
crosses a cylinder's or a cone's seam is one face here too, as with the other
tools, and a curve that runs along the seam stays an edge there (`named_split`,
`geometry/src/split_pieces.cpp`, which both ways of splitting share). One line
along a cylinder divides its side only together with the seam, which then
stays. `split_body`'s tool
stays a plane, a face, a body or sketch curves.

## Shell where an edge turns back

A closed shell (no face removed) with a sharp wall inside checks,
before the geometry kernel's offset, whether an edge of the body runs
backwards moved with the wall
([Shell where an edge turns back](#shell-how-the-wall-is-built))
where no way of the body's own inward offset can follow it:

- the edge runs nearly straight: it is no longer than 1.1 times the
  distance between its ends (the ends of a long arc, a flat's rim split
  by a pad, lie near each other and cross over moved in, while the arc
  keeps its way round);
- neither face along the edge vanishes: some point of each, moved the wall
  into the material along its normal, lies at least the wall from every
  other face (a chamfer strip or rounding narrower than the wall vanishes,
  and the kernel's offset drops it and builds the wall);
- no part stands along any edge of the body that runs backwards that the
  cavity could take away and hollow alone (the part grown from a face along
  the edge, as the cavity grows it, has less than half of the body's face
  area): such a body is built by the steps of [Shell where an edge turns
  back](#shell-how-the-wall-is-built), as is a pad on a ball's flat, also
  turned or far from the flat's rim.

Then the inside of the wall has faces meeting along edges the body has
not, the kernel's offset (which keeps every edge) fails on it, and so do
the cavity's steps that run that offset again. The shell skips them: only
the cavity's ways that rebuild the body's edges are tried (the cuts along
cylinders filled and grown by the wall, and the body kept inside balls),
and where they build nothing, the shell is refused within seconds with
the words of a wall that turns back ("at this thickness the inside of the wall would
turn back on itself along an edge whose length is less than the wall moves
its two ends, so the wall cannot follow the body there; a thinner wall, or
one thick enough to leave the part there solid, may build"), its places
the two faces along the edge. Bodies of more than 200 faces are not
checked so (the check grows with the square of the faces); the other
steps build them.

A cone 1000 to 400 over 2000 with a round notch of 48 on its top's rim,
the rim and the notch's edge chamfered 80 across the top and 40 down,
shelled 48 inside, is such a body: the bevel of the notch's edge meets the
cone's side along an edge 4.1 long whose ends, moved in by the wall, come
9.2 the other way round, and the notch's wall moved in meets the rim's
bevel moved in, a face it does not border. The edge turns back from a
wall between 10 and 20 thick.

Code: `geometry/src/faceops.cpp` (`lasting_turned_edge`,
`face_wall_vanishes`, `shell_built`), `geometry/src/shell_cavity.cpp`
(`detail::standing_part_of`, `detail::shell_by_cavity`'s `rebuilt_only`).
Test: `geometry.shell_chamfered_notch_on_cone_rim`
(`geometry/tests/test_shell_chamfered_notch_on_cone_rim.cpp`: the body made
by booleans with the notch 0.5 rad from the seam, shelled 48: a valid
hollow solid or the refusal in words, within a minute).

## Offset Face down between walls

Offset Face (and Press Pull with Continue set to Offset, the same
`offset_face`) of planar faces in one plane moved into the material,
landing on no other face's level, whose every neighbour across an edge is
a wall along their normal (a plane the normal lies in, a cylinder or an
extruded surface whose axis or direction is the normal) and none of those
walls lies wholly within the distance: the faces leave each wall on its
own surface, shorter, and change nothing else, so the result is the body
with the region the faces sweep removed. That region (closed by the walls
continued along their surfaces) is removed first, where it lies wholly
inside the body, measured to a relative 1e-9 of its volume, and faces
behind it do not divide it (`move_planar_faces` with its whole region,
`geometry/src/replace.cpp`); the geometry kernel's offset of the whole
body, which rebuilds every face of the body, also those far from the
moved ones, is not run: a shelled cylinder's rim lowered 2 mm above
hundreds of patterned faces on its side builds only the ring under the
rim. Elsewhere, and where that region is not whole, the order is the
offset of the body, then the region swept across the other faces, then
the regions the faces enclose, with the offset's reason. The moved faces
keep their names, the walls theirs, every other face stays as it was.
Tangent Chain, the geometry checks, cancelling and the time limit work as
for any Offset Face; Replace Face and Move Face do not take this way.

## Offset Face beside a narrowing face

Offset Face (and Move Face) of planar faces in one plane moved along
their normal, where a face beside them narrows that way: a cone
frustum's top moved up, a ball's or a ring's flat moved out. The moved
face's edge comes in, and a pad standing near that edge can end up with
its outer corner past it. The pad's sides then run on down past the
moved face's edge until they meet the cone (or ball, or ring).

When the geometry kernel's offset of the whole body cannot do this (it
gives an invalid shape for such a pad on a frustum's top), the region the
faces sweep is added or removed. That region is closed by the faces
around them, continued along their surfaces. A part of it counts when it
reaches the faces' new place, and also when it lies between the faces'
old and new level and wholly on one side of the body's surface: the small
piece of the old face between the pad's sides and its edge, where the
cone closes against the pad's sides before the new place. Such a part is
used only for a piece of the faces that no part reaching the new place
covers. The body is the frustum up to the new height with the pads
joined, and their sides run down onto the cone.

Code: `replace_by_slab` in `geometry/src/replace.cpp`. Test:
`geometry.offset_face_pad_past_narrowing_edge`
(`geometry/tests/test_offset_face_pad_past_narrowing_edge.cpp`). It
covers a frustum's top with two pads side by side whose corner ends up
past the moved top's edge, and a half ring's flat with a pad turned
45 degrees, its corner 0.00002 mm inside the edge.
For each it checks the top at its height, the pads, the corner outside
the cone, and the volume of the frustum to the new height with the pads
joined.

Still open: the frustum with two pads side by side is still refused.
The region the top sweeps takes the corner part, but two more pieces of
the top find no part that reaches the new place or lies between the
levels, so the offset is refused in words. The test checks that case in
full once it gives a body, and records the refusal until then.

With `MITCAD_SHELL_TRACE` set, Offset Face writes each way it tried
that failed, with its reason, to stderr ("offset faces: ... failed:"),
because only one reason reaches the user. The region step also writes
why it left out a part that stops short of the new place ("region: ...").
It also writes each wall with its surface type, each piece of the moved
faces, and every part the faces, the walls and the new place divide
space into: how many of its faces lie on the new place and on the
walls, which pieces it holds, and its bounding box.

The second round fixes the frustum with two pads side by side. The
region step divides space by the moved faces, the faces around them
(continued along their surfaces) and the new place. In that division the
geometry kernel lost the line where the first pad's side meets the new
place, between the pads' other sides and the cone. The columns beside
the pads then ran on past the new place up to where the cone closes
them. Two more columns lost their piece of the new place and stayed
open. Now, where the division lost pieces of the moved faces, or a
column of a piece runs on past the new place without meeting it, space
is divided a second time. This only applies to planar faces moved along
their normal, all on one side of the new place. In the second division
the new place is built larger than the faces around, so that no line
where it meets one of them ends where that face ends. A plane past the
new place, half the move beyond it, closes every column. A column that
still runs on past the new place is split there, and its part at the
moved faces is taken. A traced run showed the second division still
lost the new place in the two columns beyond the pads, and the split
failed there too. Both columns hold the continued cone's seam. With the
seam turned to the far side of the axis, the next traced run lost the
new place in the column the seam then ran through instead, beside the
top's opposite piece. So the seam is what the division loses, wherever
it is. The half ring (below) loses its part the same way, on the
torus's seam beside its pad's corner. Now, in the second division, a
face around that closes round its axis (a cylinder, cone, sphere or
torus continued once round) is given as two halves on its own surface,
with no seam. A torus is also split round its tube. The halves part a
quarter turn from the side of the axis towards the other faces around.
Each part lies on a copy of the surface of its own. Two halves meet a
whole turn apart in the parameters (one half's start is the other's
end), and an edge keeps one curve per surface. On one shared surface,
the common edge carried one half's parameters into the other, whose wire
then did not close: the next traced run showed a piece of the half
ring's torus running from u 7.85 to u 1.57 in one wire, and on the
frustum a column of space with no cell at all. With `MITCAD_SHELL_TRACE`,
the trace writes which faces are split so, why a split at the new place
fails, and what the checker finds wrong in a cell or in the body after
the cells are added or removed (the face with each edge's ends in its
parameters). Divisions that lose nothing stay as before. The test covers the frustum at the sizes of the stress items: as built, 40
times larger, and a small frustum 4 mm across with the second pad 0.00001
mm higher.

Shell with no face removed of such a body (the Shell stress items after
the Offset Face) now hollows. The cavity first cuts off the pad between
its facing sides, a plate no thicker than twice the wall. Where the pad's
sides run on down past the moved face's edge onto the ball (or the cone),
that leaves the pad's corner below the moved face as a wedge whose two
sides meet at a corner. No ray from its faces finds it thin, and the
geometry kernel's inward offset of the body with it was invalid (a wire
crossing itself). Now, where the cavity fails after plates were cut off,
the faces the plates cut and left lying wholly between a plate's two
faces are taken away, as thin parts are. The faces around are extended
over them, and the cavity is built again. The wedge stays solid in the
shell. When the cavity still fails with them taken away, they stay, and
the later steps go on from the body as it was. Code: `cavity_shell_of` in `geometry/src/shell_cavity.cpp`. Test:
`geometry.shell_after_offset_face_past_edge`
(`geometry/tests/test_shell_after_offset_face_past_edge.cpp`). It covers
a small ball with a turned pad, a large ball with a turned pad, the same
ball with two pads side by side, and a frustum with a turned pad. In
each, the pad is twice the wall across and stands the wall above the
moved face, so the pad stays solid. The cavity is that of the body
without the pad: the ball shrunk by the wall below the moved face's
inner level, or the frustum moved in by the wall. Each case checks the
wall's volume (the body less that cavity), the hollow, the wall under
the moved face and in the pad.

Still open: the half ring with a turned pad hanging below its flat, at
full size (a ring 3000 mm across its middle circle, the flat moved out 48
mm). The traced run showed the part of the flat that stays: 8798.68 mm²
between the pad's corner and the flat's edge, 1832 to 1900 mm from the
axis, across the torus's seam. The division lost it, so no part holds
it. The halves with no seam in the second division (above), each on its
own copy of the torus, may fix it. The
test still records the refusal and takes the result when there is one. With
`MITCAD_SHELL_TRACE`, the region step now also writes where the part of
a face that stays lies, and its area.

Round five: the half ring's second division lost the flat's middle, its
-X half and one of the strips beside the pad. They came out with one
cell on both sides, so they were dropped as inside a cell. The pad is
turned 45 degrees with its corner 0.00002 mm inside the flat's outer
edge. Its sides, continued, are chords of that edge that end within
0.00002 mm of the points a quarter turn from the pad. A quarter turn from
the pad is where the torus's halves parted. So each chord's plane, the
flat, and both halves of the torus met at almost one point, and the
division did not close the cells there. Now the halves part away from
the points where the other faces around cross the moved faces' edges on
that wall, and from those edges' ends. When a quarter turn lies within a
degree of one of them, the halves part at the turn (in steps of a 32nd
of a turn, nearest the quarter turn first) that lies farthest from them.
Here that is 45 degrees from the pad. The frustum cases part more than 30
degrees from any such point, so they stay as they were. The test now
requires the half ring's result: the ring down to the new level with the
pad joined, the pad's corner below the new level outside the ring, and
its volume. When the offset is still refused or invalid, the test prints
the whole shell trace.

The bundle check's trace showed the second division keeping the whole
flat: every cell to add was valid. But the body with the cells added was
not: edges of its shell belonged to more than two faces. With
`MITCAD_SHELL_TRACE`, an invalid body's trace now names each shell edge
that belongs to more than two faces, with its surfaces, tolerance and
place. Those were the ring's equators and its seam, all on the ring's
surface. The cells' faces on the ring lie on copies of the ring's
surface, one for each half of the ring. The merge of coincident faces
after the fuse joined the ring's half above the flat with the cells'
strips below it into faces that shared those edges three and four times.
Now, when the merge after adding or removing the cells breaks the body,
the fuse and cut are made again without it. The faces that lie on one
plane, cylinder, cone, sphere or torus are then joined (the same join
the boolean operations use when their merge breaks a result), and that
body is taken when it is valid. A body that was valid before stays as it
was.
## Replace Face onto its own body

Replace Face continues one target face past its edges on a copy of its
surface (a B-spline extended along its open directions). When the target
is a face of the replaced faces' own body (rib ends that stick out of a
rounding replaced by that rounding), the body's faces on the target's
surface move onto the continued copy too (where it gives them the same
points at the same parameters), so that the new faces merge with them into
one face, which holds the target's name and the new face's
(`F8:replace(…)`). Planar targets merge by their geometry. Code:
`geometry/src/replace.cpp` (`replace_by_slab`, `on_surfaces`); tests:
`test_faceops.cpp` `test_replace_by_own_spline_face` (a rib's end replaced
by the B-spline side of the pin it sticks out of is one face with that
side), `cli.extrude_replace_reported` (the replaced rib ends merged with
the rounding).

## Draft: Move Parting Line

`"move_parting_line": true` on a draft about a fixed plane keeps the drafted faces' size at their far end and leans them out towards
the plane, so the part keeps its outside size and grows towards the plane
instead of narrowing away from it:

```json
{"type": "draft", "body": "F1.b0", "faces": ["F1:side1", "F1:side3"],
 "plane": "xz", "angle": 0.0524, "symmetric": true, "move_parting_line": true}
```

Each side's faces turn about the plane parallel to the fixed plane through
their farthest point along that side's pull direction, measured over all
the side's drafted faces together (their tangent chain with them), so that
the faces of one side stay flush where they meet; the angle and its sign
mean what they mean about the plane.

- One-sided: about the faces' far end along the pull direction (after
  `flip`).
- `symmetric` and `angle2`: the body is split at the fixed plane as
  before and each side turns about its own far end, by `angle` and
  `angle2`. Where the sides grow by different amounts (unequal lengths
  either side of the plane, or two angles) they meet at the plane with a
  step face lying in it, named `<draft>:step` (pieces `#k`).

On an 88 x 88 x 12 mm block drafted 3 degrees about XZ on its sides at
x = +-44, symmetric: the sides stay at +-44 at y = +-44 and reach
+-(44 + 44 tan 3 deg) = +-46.306 at y = 0 (without the option they stay at
+-44 at y = 0 and narrow to +-41.694 at the ends).

Refused with `fixed_edges` ("a draft about fixed edges turns its faces
about those edges and cannot move the parting line") and with
`parting_edges` ("a draft from a parting line cannot move the parting
line; draft about a plane to move it"), by the model and the kernel.
Written only when true, so drafts without it read and write as before.
Copies in a pattern or mirror carry it: each copy's faces turn about their
own far end.

The Draft command's check box Move Parting Line, in Fixed Plane while
Fixed Edges is empty, writes it ([app/COMMANDS.md](../../../../app/COMMANDS.md)
"Draft: Move Parting Line"). Code: `core/model/src/features/draft.rs`,
`geometry/src/faceops.cpp` (`draft`, `far_end_plane`, `name_steps`);
tests: `geometry.draft_move_parting_line`,
`drafts_move_the_parting_line_about_a_plane_only` (`f2_tests.rs`),
`cli.draft_move_parting_line` and the app unit test `draft_type`.

## Shell refused at a corner

A shell that fails is built again on the same body with a seam moved:
first away from an edge running on along the seam's line, then a quarter
turn away from the face's own edges that come within the wall of the
seam. A Sharp shell refused at a corner where three faces or more meet,
whose surfaces moved into the material by the wall have no point in common
there ("the faces that meet at a corner have inside walls that do not
meet there at this thickness, so the wall cannot keep that corner sharp"),
is not built again so: moving a seam keeps every point and every surface
of the body, and so every such corner, and the shell fails at it the same.
The refusal stands at once. A refusal along an edge between two faces,
or one that names the parts left solid, still gets the tries with the seam
moved.

The large cone with the chamfered notch beside its seam line (see
[Shell where an edge turns back](#shell-where-an-edge-turns-back))
was refused so after about 15 s on the slower check host. Before, it
was then shelled again with the seam turned, where the geometry kernel's
offset and the cavity each ran about 25 s, and was refused the same
after 66 s.

Code: `geometry/src/faceops.cpp` (`shell`, `shell_built`'s
`unmet_corner`, `unmet_corner_error`'s `at_corner`).

## Moved and offset faces at smooth edges

A block standing on a curved face, its end moved or offset past the edge
where that curved face runs smoothly (tangentially) into a flat face beside
it, should end on the flat face there: its foot following the curved face
while over it and the flat face where over that. The faces' rebuild keeps
the body's faces and extends each face around the moved ones along its own
surface, so the block's foot followed the curved face's surface on past
that edge: lifted off the flat face (or sunk into it), the curved face
carried past its own edge. The ways that change the topology (a feature
moved whole or stretched, the region the faces sweep, the regions the
faces enclose; Offset Face's offset of the body and the same regions)
continue the faces around the same way. Such a body is no longer returned
by Move Face, Offset Face or anything that moves faces through them: each
way's body is checked, the next way is tried, and where none builds the
body and one was refused this way, the feature fails with "the moved faces
would carry a face around them past the edge where it runs smoothly into
the next face, instead of meeting that face", before the other ways' own
reasons (a way that cannot rebuild the faces at all says less). The
refusal's places are the face around that would be carried on and the
smooth edge it would run past, so the view shows which face runs past
which edge; its detail names them and the face beyond. Each way says it in
these same words, which are a template of the model's messages (listed in
Offset Face's `GEOMETRY_REFUSALS`), so it is shown in the interface's
language. Moves and offsets that keep the faces around within their
edges, or extend them along such an edge, are unchanged.

The check looks only where a face around the moved faces has a smooth edge
with another face that stays, the two on different surfaces. A point of a
new edge of the result is carried past that edge when it lies on the face
around's surface, off the body as it was, with its nearest point on the
face around on that edge, and over the face beyond (its foot on that face's
surface inside the face, 1e-4 mm or ten times the edge's tolerance off it
at least).

Where every way is refused so, the feature the moved faces
end is trimmed by the body instead, as an extrusion up to the next face
ends: the block meets the flat face past the edge and follows the curved
face before it. The feature (a boss standing on the body, as a stretched
feature finds it) is split off the body; its foot, its faces
on the body's faces, is replaced by a plane just past the foot's deepest
point (square to the foot's normals out of the feature, added up), the
faces around the foot continued along their surfaces down to it, so that
no face of the body is continued past its edge; the faces are moved (Move
Face's rebuild; planar faces translated as Offset Face's offset moves them,
each plane offset by the motion along its normal, which is the same plane;
or the regions the faces enclose moved with them, each tried in turn
through the whole trim) or offset (Offset Face's offset) in that column; of
the column, the part outside the rest of the body that holds the feature as it
was is joined to the body. It ends on the body's faces: on the curved face
and, past the tangent edge, on the flat face. Where that part reaches the
plane instead (no face of the body below it there), a plane halfway down
the body and one past the whole body are tried; where it still reaches the
plane (the feature moved off the body's edge, over nothing), the move is
refused as before. The feature's faces keep their names; its foot is the
body's faces, so there is no step face under the moved end. Moves that
an earlier way builds are unchanged: this is tried only after every other
way was refused as carried past the edge, or where the only way refused
so is the regions the faces enclose and the others cannot build the body.

Code: `geometry/src/carried_past.cpp` (`detail::require_not_carried_past`),
called in `detail::move_faces_rigidly` (`geometry/src/move_faces.cpp`) on
each way's body and in `offset_chosen` (`geometry/src/faceops.cpp`) on the
offset of the body, the region the faces sweep and the regions they
enclose; the trim: `detail::feature_trimmed_by_body`
(`geometry/src/replace.cpp`), after the other ways in both. The offset
that carries a tangent chain with its roundings
(`offset_faces_carrying_tangent`, the `.f3d` import's offset) is not
checked while it offsets the chain on the body without those roundings
(`detail::CarriedPastUnchecked`): the faces around the chain run past the
roundings' places there by design, and the roundings are made again on the
result. Tests: `geometry.move_faces_past_tangent_edge` (a block on the
inner arc of a quarter ring that runs into a flat base, its end square to
the move and slanted, moved and offset 0.3 mm, short of the tangent edge,
as before, and 1.4 mm, past it: the block meeting the base past the
tangent edge and the arc before it, its volume the region between the end
as it was and as it is; the refusal of a face carried past the edge with
the arc and its tangent edge as places, from the check itself on the block
carried on along the arc's surface); `cli.move_face_reported` with
`move_face_reported1832_move.json` and `move_face_reported1832_offset.json`
in `tools/cli/tests/move-face-reported/` (the reported design's MoveFace1
and the same end offset 3.95 mm: the volume and the section just above the
flat base grown by the block out to the moved end, no step face,
recomputed; kept apart from the scripts `script_export_tests.rs`
replays, as they run only on the opened design).

## Shell where a face narrows away

An open shell (a face removed) with a sharp wall inside builds a body on
which a kept face narrows towards one end until, moved in by the wall, it
ends before the wall does. From there on the insides of the faces on both
its sides meet each other, along an edge the body has not, and the geometry
kernel's offset, which intersects the offset of a face only with those of
the faces beside it, may not close. An example is a wing section lofted
along two rails from a section with a blunt trailing edge, 35.5 high and in
two halves, to one with a sharp trailing edge, its blunt end removed: with a
2 mm wall the two halves of the blunt edge end some 1.4 mm before the inside
of the far end. The kernel closes the offset of some such lofts and not of
others that differ from them by little.

Where the kernel's wall and the ways of the cavity before it fail, the
cavity is then what lies on the inside of every kept face's surface moved in
by the wall and of the removed faces' surfaces where they are: each surface,
extended past its face, is intersected with every other, and the volumes
they make on the inside of all the faces round them are the cavity. It is
tried for a body of at most 24 faces whose kept faces meet one another only
along sharp convex edges, and taken only where it comes no nearer to a kept
face than the wall. The surfaces are those of the wall asked for, not an
approximation. The faces keep the names of a shell
(`<feature>:offset(<face>)`), and nothing is left out, so the feature has no
warning for it.

Code: `geometry/src/shell_cavity.cpp` (`cavity_between_moved_faces`,
`moved_beyond`, `kept_edges_convex`). Tests:
`geometry.shell_loft_blunt_to_sharp_edge.wall_2`, `.wall_1` and `.wall_0_8`
(`geometry/tests/test_shell_loft_blunt_to_sharp_edge.cpp`; the kernel's own
wall builds them), `.wall_2_between_moved_faces` (the kernel's offsets
refused, so that this cavity builds the wall), `.wall_2_cancelled` (the 2 mm
wall stopped while it runs); `cli.shell_two_rail_wing_reported`, `_wall_1`
and `_wall_0_8` (the reported design at the three walls, the first saved and
opened again, the others undone).

## Linear and radial dimension of a body's faces

`linear_dimension` sets the distance between two parallel flat faces of
one body, from the midpoint of a straight edge or from a vertex to a flat
face, or from the midpoint of a straight edge to a second straight edge
of the same flat face; `radial_dimension` the radius of a bore or a boss:
a size of the finished body changed without the sketch it came from, also
on an imported solid.

```json
{"type": "linear_dimension", "body": "F2.b0", "fixed": "F2:start(r{c1})",
 "moved": "F2:end(r{c1})", "distance": 24}
{"type": "linear_dimension", "body": "F1.b0", "fixed_edge": "E{F1:side3|F1:top}",
 "moved": "F1:side1", "distance": 24}
{"type": "linear_dimension", "body": "F1.b0", "fixed_vertex": "V{F1:side0|F1:side3|F1:top}",
 "moved": "F1:side1", "distance": 24}
{"type": "linear_dimension", "body": "F1.b0", "fixed_edge": "E{F1:side0|F1:top}",
 "moved_edge": "E{F1:side2|F1:top}", "distance": 24}
{"type": "radial_dimension", "body": "F2.b0", "face": "F4:side(c1)", "radius": "6 mm"}
```

| Field | Value |
|---|---|
| `body` | the body whose faces they are |
| `fixed`, `moved` | two parallel flat faces of it, facing the same or opposite ways: `fixed` stays, `moved` moves along its normal, on the side of `fixed` it is on |
| `fixed_edge` or `fixed_vertex`, with `moved` | in place of `fixed`: a straight edge, measured from its midpoint, or a vertex of the body. The point stays; `moved`, a flat face at any angle to the edge, moves along its normal, on the side of the point it is on |
| `fixed_edge`, `moved_edge` | in place of the two faces: two straight edges of one flat face of it. The midpoint of `fixed_edge` stays; `moved_edge` moves, on the side of the midpoint it is on, with the flat face on its other side |
| `distance` | the distance between the two planes, from the midpoint or the vertex square to the plane of `moved`, or from the midpoint square to the line of `moved_edge` in the flat face both edges bound; more than 0 (a value) |
| `face` | a cylindrical face, the wall of a bore or a boss; a wall stored in halves moves whole |
| `radius` | its radius about the axis it has, more than 0 (a value) |

- The feature stores the size, not the change. Each recompute reads the size
  the body has before it and offsets the face by the difference, so the size
  holds when an earlier feature changes the body. A body that has the size
  already goes on as it is.
- The faces around follow along their surfaces, as with
  [`offset_face`](#offset_face), and the roundings beside the face stay at
  their radius. A flat face's tangent neighbors do not move with it: a
  second piece of the same plane stays where it is. Every face keeps its
  name.
- Between edges the face that moves is the one beside `moved_edge` that is
  not the flat face both edges bound. It may lean: the edge moves by the
  difference in the flat face, the face by as much of it as is along its
  normal. The edges need not be parallel, nor their midpoints opposite each
  other.
- The size is read back from the result (within 1e-5 mm, a radius also about
  the same axis, a distance from a midpoint or a vertex also from the same
  point); a result without it is refused.
- A bore may outgrow the body's sides: it then opens through them, and the
  body is what the larger bore leaves. A radius that leaves nothing of the
  bore's wall is refused.
- Refused, with the face as the place and the body left as it was: a face
  that is not flat (`a selected face is not flat: …`), faces that are not
  parallel or lie in one plane, one face picked twice, a face that is not
  cylindrical, a size of 0 or less, a size the faces around do not let the
  face reach, and a round face that runs smoothly into faces along its sides
  (a rounding, the end of a slot), whose radius cannot change about its axis
  without moving them: set a rounding's with
  [`rounding_radius`](#radius-of-a-bodys-rounding) or change it in its own
  feature, a slot in its sketch. A face that is gone is a lost reference, as
  for the other face features.
- Refused between edges, with the edge or the face as the place: one edge
  picked twice, an edge that is not straight, two edges that do not belong to
  one flat face, a midpoint in line with the second edge, a second edge
  beside a face that is not flat (a rounding), a first edge that ends at the
  face that moves, whose midpoint would go with it (`… so its midpoint does
  not stay: …`), and a distance the faces around do not let the edge reach.
  An edge that is gone is a lost reference.
- Refused from a midpoint or a vertex to a face: a point in the plane of the
  face (`the point to measure from lies in the plane of the face to move:
  …`), a face that is not flat, an edge that is not straight, an edge that
  ends at the face that moves or a vertex that goes with it, and a distance
  the faces around do not let the face reach.
- Every other set of references, such as `fixed` with `moved_edge`, or two
  fixed ones, is refused.
- The size a body has is `measure`'s `between.offset` of two faces and
  `a.circle.radius` of one ([Measure in the
  design](construction-measure.md#measure-in-the-design)). The draft of the
  edited faces along a pull direction is the `draft_analysis` query.

### Linear and radial dimension: code and tests

<!-- mcp: internal -->

- `LinearDimensionDef`, `RadialDimensionDef`
  (`core/model/src/features/face_dimension.rs`);
  `Kernel::offset_faces_keeping_rounds`, `offset_faces_keeping_rounds`
  (`geometry/src/offset_carried.cpp`: the roundings beside the face taken
  away, the face offset and the roundings made again, the way of
  `offset_faces_carrying_tangent` without its chain).
- Tests: `cli.face_dimensions` (a modelled block, bore and boss, there and
  back, an upstream change, undo and redo, the picks reversed, a lost
  reference, the refusals, roundings beside the faces; the same between two
  edges, with a leaning face beside the second; from a leaning edge's
  midpoint and from a vertex to a face),
  `cli.script_round_trip.face_dimensions`, `cli.face_dimensions_imported`
  (a solid read from a STEP file, saved and reopened),
  `tools/ui-face-dimensions-test.sh` (the panels).

## Radius of a body's rounding

`rounding_radius` sets the radius of roundings the finished body has,
whether a `fillet` made them or they came with an imported solid.
A rounding touches the faces along its sides, so its axis
moves with its radius; those faces stay where they are.

```json
{"type": "rounding_radius", "body": "F1.b0", "faces": ["F2:fillet(E{F1:side0|F1:side1})"],
 "radius": "9 mm"}
```

| Field | Value |
|---|---|
| `body` | the body whose roundings they are |
| `faces` | one or more faces of roundings of it; each stands for its tangent chain, the roundings of the same radius that carry on smoothly from its ends |
| `radius` | the radius they get, more than 0 (a value) |

- A rounding is what the body's geometry says it is: a cylinder, a torus or
  a blend surface of one radius that runs smoothly into one face along each
  of its two sides and turns through less than a half turn from one to the
  other. The wall of a bore or a boss and the round end of a slot are none:
  a bore's or a boss's radius is `radial_dimension`'s. Faces of one cylinder
  or torus side by side (stored so in a file, or cut by `split_face`) are one
  wall and are read whole: a piece of a bore's wall is no rounding however
  little it turns, and a strip of a rounding stands for all its strips, which
  become one face with all their names.
- The feature stores the radius, not the change. Each recompute reads the
  rounding on the body before it, takes it away (the faces beside it grow
  along their surfaces until they meet, as with [`delete_face`](#delete_face))
  and rounds the edge that leaves at the radius. So the radius holds when an
  earlier feature changes the body. A body that has the radius already goes
  on as it is.
- Roundings that roll along the one set (round a top's rim, over a rounded
  corner) and those that meet it in a corner's patch are taken away with it
  and made again at the radius they have. Every face keeps its name. An edge
  between the same two faces that was sharp stays sharp.
- The radius is read back from the result, within 1e-5 mm. A rounding that is
  a blend surface has no radius of its own: it is measured across the
  surface, within a thousandth of the radius.
- Refused, with the face as the place and the body left as it was: a face
  that is no such rounding (`the face is not a rounding of one radius between
  two faces it runs smoothly into: …`), one whose neighbors do not meet in an
  edge without it, a radius the neighbors leave no room for (`the neighboring
  faces leave no room for a rounding of this radius`; also one that would take
  a face away), other roundings met there that cannot be made again with it
  (`the rounding meets other roundings, …`), and a radius of 0 or less. A face
  that is gone is a lost reference, as for the other face features.
- The radius a rounding has is `measure`'s `a.circle.radius` where it is a
  cylinder ([Measure in the
  design](construction-measure.md#measure-in-the-design)).

### Radius of a rounding: code and tests

<!-- mcp: internal -->

- `RoundingRadiusDef` (`core/model/src/features/rounding_radius.rs`);
  `Kernel::rounding` and `Kernel::set_rounding_radius`; `rounding_of` and
  `set_rounding_radius` (`geometry/src/rounding_radius.cpp`). The roundings
  come away in layers, those that roll along another one first, and are made
  again in the other order with `fillet`, each under the names it had.
- Tests: `cli.fillet_radius` (a modelled block, changes before it, undo and
  redo, a lost reference, a radius with no room, a hole beside the rounding,
  a rim that rolls along it, a corner's patch, a split bore's wall, a
  rounding in two strips),
  `cli.script_round_trip.fillet_radius`, `cli.fillet_radius_imported` (a solid
  read from a STEP file, saved and reopened), `tools/ui-fillet-radius-test.sh`
  (the panel).
