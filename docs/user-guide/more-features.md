This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## More features

### Surface modeling

The Surface tab makes surface bodies. A surface body
has faces but no volume. Later features fill, sew, trim and thicken
surface bodies. [Patch, Stitch and Thicken](#patch-stitch-and-thicken)
describes Patch, Stitch, Thicken and Flatten. This section describes the
other features of the group. To make a solid of surfaces that overlap
without trimming them first, use [Boundary Fill](#boundary-fill).

**Surface Extrude**, **Surface Revolve**, **Surface Sweep** and
**Surface Loft** are Extrude, Revolve, Sweep and Loft that make
surfaces. They make the walls without caps. Select profiles and sketch
curves. The boundaries of the profiles become walls. The sketch curves
can be open or closed. Chain Selection adds the curves that are joined
to the curve you select. In Surface Extrude, Surface Revolve and Surface
Sweep, sketch curves alone may come from several sketches: MitCad joins
them end to end, and where a curve ends on another curve, it keeps that
curve up to the join. In Surface Extrude, drag the arrows on the preview
to set the distances, which start at 0, as in Extrude: in Symmetric, either of the two
arrows sets Distance, and in Two Sides each side has its arrow. In Two
Sides a negative distance ends that side on the other side's side, as in
Extrude: Distance 10 and Distance 2 -4 make walls from 4 to 10 above the
sketch, and the two distances must add up to more than zero.

**Taper Angle** leans the walls of a Surface Extrude, for profiles and for
sketch curves, open ones too: a drafted wall from one open spline in one
step. In Two Sides, **Taper Angle 2** leans side two by its own angle; in
Symmetric, Taper Angle leans both sides. A positive angle widens profiles
and closed curves, as in Extrude. It leans the wall of an open curve to the
curve's left, seen from above the sketch in the direction the curve was
drawn; an arc runs counter-clockwise, so its wall leans towards its center. A
negative angle leans the wall the other way. If a curve bends too tightly
for the angle, the wall would fold and MitCad says so: make the angle or the
distance smaller, or lean the wall the other way.

Each of the four features makes new surface bodies: one body of the
profiles' walls and one body of the curves' walls. The walls get their
names from the sketch curves they come from. Thus features on the walls
follow when the sketch changes. The extents of the four features are:

| Feature | Extent |
| --- | --- |
| Surface Extrude | A distance one way, both ways, or two distances, each side with a taper angle |
| Surface Revolve | A full turn or an angle about a sketch line, an axis or a straight edge, a straight open edge of a surface too |
| Surface Sweep | Along a path of sketch curves or edges, the open edges of a surface too. **Type** adds a guide rail or a guide surface, as a [Sweep](create-features.md#sweep) has |
| Surface Loft | Through sections in order. Each section is a sketch curve with the curves joined to it, a profile, or a face of a body or a surface (its edges); a point can be the first or the last section. A 3D sketch's curves can be sections in any plane. Rails guide a loft of profiles or faces, and a loft of sketch curves or edges, closed sections such as two circles or open ones such as two edges; a rail can be curves of a 3D sketch. Each end has a Start Condition or an End Condition, as a [Loft](create-features.md#loft) has, Perpendicular to Face too. **Guide Type** None, Rails or Centerline, Matching Points, Tangent Sections and Section Sketches as a [Loft](create-features.md#loft) has |
| Surface Helix | Revolutions and a pitch, revolutions and a height, or a height and a pitch about a sketch line, an axis or a straight edge (a straight open edge of a surface too), rising along it, with a growth ([Helix](create-features.md#helix)) |

**Surface Sweep** shapes the surface along the path as Sweep shapes a
solid, for profiles and for sketch curves, open or closed. With **Type**
set to Single Path, **Taper Angle** widens the surface along the path, or
narrows it with a negative angle, and **Twist Angle** turns it about the
path. Round a whole closed path, a Twist Angle of a multiple of 360 degrees
makes a twisted strip that closes on itself. Path + Guide Rail adds a
**Guide Rail**: sketch curves or edges beside the path. The surface turns
toward the rail, and **Profile Scaling** says if its size follows the rail. An optional **Second Rail**
guides its other side. Path + Guide Surface turns the surface with the
faces that the path lies on. With a Taper Angle, open curves lean away
from their hollow side, so that a channel opens. A straight line leans
away from the path; a line that runs through the path has no such side,
so move it beside the path. Along a path with sharp corners, the taper
carries on round each corner. On the inside of a corner, the walls before
and after it meet with a small step. When the curves reach past the center
of a bend of the path, the surface passes through itself there. The surface
stays and the feature warns, with how far the curves reach and the radius of
the bend; if it cannot be built, the message says the same. Give the path a
larger radius there, or bring the curves closer to it.

A sketch curve picked as a section brings the curves joined to it end to
end, so the section is their whole chain. To take only the curves you
pick, turn off **Chain Selection**. It shows as soon as a sketch curve
is a section, is on by default, and applies to the sections and the
rails alike. With it off, a section is the curves of one sketch that
you pick one after the other: a curve that touches the curves you
picked just before it, in the same sketch, joins their section; a curve
that does not touch them starts the next section. When you edit the
loft, Chain Selection is as you left it.

A section of a Surface Loft can also be a chain of edges. Select the
edges of a body, or the open edges of a surface, one after the other.
An edge that touches the edges you selected just before it, on the same
body, joins their section. An edge that does not touch them starts the
next section. With Whole Opening on, a click on an open edge of a
surface selects all the open edges around that opening. With it off, it
selects only that edge. At a chain of edges, Start Condition and End
Condition offer Free, Tangent to Face and Perpendicular to Face.
Tangent to Face continues the face beside the edges: the surface leaves
the edges in that face's tangent plane, pointing away from the face.
Perpendicular to Face leaves the face at right angles. Both take a
**Face**; without one they use the face that the edges bound. An edge of
a solid lies between two faces, so pick the face there. If you change
the sections so that the chosen condition no longer fits, the condition
goes back to Free. A chain of edges can be a section together with
sketch curves, but not with profiles or faces.

Sections of sketch curves or chains of edges that do not close are
paired at their nearer ends. When the surface comes out twisted, turned
the other way round than you meant, turn on **Reverse Edge Pairing**,
right below Sections: the first two sections then meet at their other
ends. It shows while the sections are sketch curves or edges, without
rails and without Closed. Rails pair the sections by themselves.

The first or the last section can be a point beside sections of sketch
curves or chains of edges: a vertex of a body, a sketch point, a
construction point or the origin. For example, select an open arc of a
sketch and then a corner of another body: the surface runs from the arc
to the corner, like a cone. A closed chain, such as a circle, and a 3D
sketch's curve go to a point too. At the point, Start Condition or End
Condition offers Point Sharp, which ends the surface in a sharp tip, and
Point Tangent, which rounds it off. With Ruled, the surface is made of
straight lines from the section to the point. A point cannot be a
section in the middle, and a loft to a point cannot be Closed.

Between two sections that lie at an angle to each other, such as two
circles on perpendicular planes, a Surface Loft without rails runs
straight from one section to the other; each point of the first section
goes to the point of the second that the turn from the one plane to the
other brings it to, so the side never twists, with Tangent Edges set to
Merge or Keep. To bend the side around a
corner instead, add rails, for example two arcs that run from one
section to the other around the corner and meet each section at points
across from each other.

Open sections take rails too. For example, to bridge two lugs, select
an edge of each lug as the two sections. Then add a rail for each pair
of ends, such as two blend curves that each run from an end of the
first edge to an end of the second. Each rail must meet every section
at the same end or corner. The surface then runs along both rails and
does not twist, whichever way round you picked the edges. If a rail
misses a section, the message names the rail and the section, for
example "rail 2 misses the second section by 0.5 mm".

**Offset Surface** copies the faces you select out along their normals
by a distance. The faces can be faces of a solid or of a surface. The
result is a new surface. With a distance of 0, the result is a copy in
place. Tangent Chain adds the faces that are joined smoothly to the
selected faces. Every selected face must keep a part of itself at the
distance. An offset into a narrow face fails when the distance closes
that face, for example a 2 mm bottom between two walls offset 1 mm or
more toward the inside. The message gives the width of the face, and
the face is shown in the view. An offset also fails when a face is curved
more tightly than the distance on that side.

**Ruled Surface** hangs a strip off a chain of edges. The strip has
one of three directions. It goes along the normal of the face beside
the edges. Or it continues that face. Or it goes at an angle from the
normal of that face. At corners, the strips meet mitered or rounded.

**Extend** makes a surface body longer past its open edges by a
distance along the surface. The Distance starts at 0: type one to see the
preview. With Natural, the surface continues. The
other options keep the edge tangent to the surface, or also keep its
curvature. Extend works on a face that is bounded by the natural
sides of its surface, that is, four sides and no holes. A flat face of
any outline, for example a wall cut at a slant, extends past its
straight open edges. The new end edge lies the distance from the edge
and parallel to it. The plane continues along the face's neighboring
edges, so an end cut at a slant keeps its slant. Where two picked
edges meet, their extensions meet in a mitered corner. Where a
neighboring edge cannot be continued, the plane continues square to
the edge: the neighbor turns back into the face, or it meets the new
end edge at less than 15 degrees.

With Natural, Extend also works past a curved, trimmed boundary, for
example the rounded corners of the outer rim of an offset surface. The
surface continues the way it runs, and the new end edge lies the
distance from the edge, measured along the surface. The face keeps its
other edges. The sides of the extension continue the neighboring
edges, so the extension of a corner meets the extensions of the
straight sides next to it. A flat face extends past a curved edge in
the same way, with every option.

A negative **Distance** makes the surface shorter instead: Extend cuts
a strip of that width off along the picked edges, measured along the
surface, flat or curved. The rest of the surface stays as it is, so the
Extension option does not matter. Where two picked edges meet, the new
edges meet in a mitered corner. Where a neighboring edge runs into the
strip, the new edge ends on it; where the neighbor turns away, the
strip ends square to the picked edge. Extend tells you when the strip
would take the whole face, cut it in two, or fold over itself (wider
than a curved edge allows).

**Extent: To Object** extends the surface up to a picked object instead
of a distance: sketch curves, an edge, a face, a body or a plane. The
surface continues past the edges, with the Extension option you choose,
and stops where it meets the object, on the side of the surface. A
curve or an edge off the surface stops it where the curve falls onto
the surface along the surface's normals. When you move the object, the
extension follows. Extend tells you when the object does not meet the
continuation, meets only part of it, or crosses the surface itself.

The open edges of a surface body are edges of one face only. You select
them as other edges: click an open edge with no command, or in Patch,
Ruled Surface, Extend, Blend Surface, Boundary Surface, Match Surface and
Measure.
The pointer over an open edge highlights the edge, not the face beside
it. A command that you start with open edges selected takes them.

**Measure** takes one open edge per click, in **Selection 1** and in
**Selection 2**, and shows its length, and the radius and diameter of a
round one. Ctrl+click (Cmd+click on macOS) adds open edges to the
total length of several edges. With no command, the selection card shows
the length of the open edge that you select. You cannot make a parameter
from an open edge or keep it as a dimension.

Surface Sweep's **Path** and a Surface Loft's **Rail** take open edges
too, one edge per click, with the other edges of the same body: the
open edges left when you trim a surface or take a face off a body.
They have no Whole Opening; click each open edge of the path.
**Plane Along Path**, **Plane Normal to Path at Point** and **Point
Along Path** take open edges as their path the same way.

The **Axis** of Surface Revolve and Surface Helix takes a straight open
edge: click it as you click any straight edge. A curved open edge is not
taken.

These commands have **Whole Opening**, on at first, except in Blend
Surface, where it starts off. With Whole Opening
on, a click on an open edge takes the whole opening that the edge is on:
all open edges of that loop, also across sharp corners. The pointer over
an open edge then shows the whole loop. With Whole Opening off, a click
takes only the edge that you click. Turn Whole Opening off after you
picked an opening, and the command takes the edge you picked it by
again.

Ruled Surface and Extend also take open edges through **Open Edges
Of**: the faces whose open edges you mean. All open edges of each
selected face are used.

**Trim** cuts a surface body with a plane, a face, a body or sketch
curves, like Split Body. **Keep** says which pieces stay. With
**Selected**, the setting of a new trim, Trim keeps only the pieces you
click under **Pieces to Keep**: click the surface on each piece that you
want to keep. When you edit a trim, the row shows how many picks were
saved with it. They count until you click pieces again. With **All
Pieces**, Trim cuts the surface and keeps every piece, with no click on
the surface. The pieces are separate surfaces in the same body. Faces that
meet in an edge stay together, unless the tool cuts along that edge. The
tool must cut at least one surface of the body apart, or Trim fails. Trim
does not divide a solid. Use Split Body for a solid, or when each piece of
a surface must be a body of its own. As in Split Body,
**Extend Trimming Tool** extends a face along its surface and carries
sketch lines and arcs on that do not reach across the surface, and the
view then shows the extended tool as an orange, see-through surface.

Trim and Split Face also cut along a curve that lies on the surface: a
Curve on Face, an Offset Curve, an Intersection Curve, an Isoparametric
Curve or another curve feature drawn on it. Click the curve in the view,
or its row under Construction in the Browser, as the **Trimming Tool** or
the **Splitting Tool**. The surface is cut exactly where the curve lies,
not by a surface swept through it. A curve that ends inside the surface
is carried on along the surface, in the direction of its end, to the edge
of that face while **Extend Trimming Tool** (**Extend Splitting Tool**) is
on. The curve must lie on the surface (within 0.01 mm); a curve elsewhere
is refused with a message. When you change the curve, the trim or the
split follows it. Split Body does not take a curve.

Where Split Face divides a cylinder or a cone, each part is one face, also
when the seam of the round face (the line where its surface closes) runs
through it. An edge stays along the seam only where the curve itself runs
there, or where a single line along the round face needs it to divide the
face at all.

**Untrim** gives a face its surface back. Untrim closes the holes of the
face. With Outer Boundary, Untrim also puts the outline of the face back
at the surface's own edges. A plane or a cylinder has no edges of its
own, so the outline goes out to the size of the face. Untrim makes a new
surface. With In Place, Untrim changes the face of the surface body
itself.

**Unstitch** takes the faces you select out of a body as surfaces of
their own. Select a body to take it apart completely (its row in the
Browser; a click in the view takes a face). A solid becomes
surfaces.

**Reverse Normal** turns the selected faces of a surface over. Select
the body to turn a whole body over. The normal decides the side to which
Thicken and Offset Surface go.

**Blend Surface** bridges two chains of edges with a new surface. The
chains can be on one body or on two bodies. Each end of the blend has a
continuity:

- G0: the blend leaves its edges straight across
- G1: the blend is tangent to the face beside the edges
- G2: the blend also has the curvature of the face beside the edges.

A bulge makes the blend fuller or flatter. With Stitch, MitCad sews the
blend onto both bodies.

Each side of the blend takes the edges of one body. Put the first
body's edges in First Edges and the second body's in Second Edges. To
bridge two simple surfaces, for example two surfaces extruded from
single sketch lines, click the open edge of the first that faces the
second in First Edges and the facing open edge of the second in Second
Edges. Whole Opening is off at first in Blend Surface, so a click takes
the edge you click; turn it on to take the whole border of a surface. If
you select edges of two bodies before you start Blend Surface, the
first body's edges go to First Edges and the other body's to Second
Edges, in the order you selected them. If one field holds edges of two
bodies, the message names that field, so you know where to change the
selection.

Between two open chains, MitCad joins the ends that lie nearer each
other. When the two ends are turned against each other, for example a
flat lug and a lug standing a quarter turn to it, those nearer ends can
make the blend twist over. Turn on **Reverse Edge Pairing**, right below
First Edges, to join each chain's ends the other way round: the blend
then starts from the same edges and faces with the same continuity, but
its corners meet the other way. Turn it off again for the automatic
pairing. It works for chains of several edges and for open edges picked
through Open Edges Of; two closed chains keep their own matching.

**Boundary Surface** fills a loop of sketch curves and open edges. The
curves can come from several sketches, 3D sketches too, in any order:
MitCad joins them end to end round the loop and tells you if the loop
does not close. A curve can also end on another curve, for example an
arc from the end of a line to a point along it: the surface then fills
to that point, and the rest of the longer curve stays outside the loop.
The sketch keeps the whole curve. Where the loop could close more than
one way (a line across a circle closes with either arc), MitCad asks you
to choose: in Portions to Keep, click each cut curve on the part to keep.
If you ask, the surface is tangent to the plane of each
planar sketch (Tangent to Sketch Plane, shown when you picked curves of
a planar sketch) or to the faces beside the edges (Edge Continuity,
shown when you picked edges). The edges can come from several bodies,
surfaces and solids, so you need not stitch the surfaces round a hole
before you fill it: pick their edges, or the faces whose open edges you
mean, into Boundary Edges and Open Edges Of. The edges of each body make
one chain of the loop. Where two bodies' chains end apart by more than
0.01 mm, MitCad says the loop does not close and shows the gap. Where a
surface's edge runs on past the hole along a neighboring surface, pick
the whole edge: where the other edges of the loop end on it, MitCad uses
only its part between them. Each
chain meets the surface with Edge Continuity unless you give it its own:
click Add Chain under Own Continuity, pick an edge or a face of that
body, and choose G0, G1 or G2 for it. To see which chain a row is for,
rest the pointer on its Chain field: the view draws that whole chain in
the row's color until the pointer leaves. For example, a fill between two
swept surfaces and two flat ones can be tangent to the swept ones (G1)
and only touch the flat ones (G0). A fill made by a script with a
continuity for each chain opens in the panel with a row for each chain
whose continuity differs. To shape the inside of the loop, pick
sketch curves inside it into Guide Curves: the surface runs through
them, but they do not cut it, and the loop stays its only boundary. A
spoon's bowl, for example, is its rim filled through the curves that set
its depth. If the rim's sketch has other curves joined to the rim, turn
Chain Selection off and pick the rim's curves one by one. Boundary
Curves and Guide Curves also take the curves of curve features such as
Blend Curve, Composite Curve or Intersection Curve: click the curve in
the view, or the feature in the timeline or the Browser. The surface runs
through each such curve as a whole, in its own 3D shape, and follows it
when you change the feature. To bridge two separate surfaces, for
example, make two Blend Curves between their corners, pick the blends
into Boundary Curves and, with Whole Opening off, the two surfaces' edges
between them into Boundary Edges, and set Edge Continuity to G1: the
bridge is one face,
tangent to both surfaces, with no helper surface between them. A curve
feature is either a boundary curve or a guide, not both. Use a smooth
guide, such as arcs that meet tangent: the face cannot follow a sharp
corner inside a guide closely enough. Boundary
Surface can also run through a network. The network has curves one way, lofted through in order, and
curves that cross them. Each curve one way must cross each crossing
curve, but the curves may run on past the outer curves of the other
way: the surface ends at the outer crossings. Arcs and straight lines
can be mixed in both directions, for example arcs on the sides of a
block and lines across its top. If a curve one way misses
a crossing curve, MitCad says so and shows both curves. The curves of a
network can be sketch curves, edges of a solid or a surface, open
edges of a surface, and the curves of curve features such as Blend
Curve, Intersection Curve or Curve on Face, mixed as you like. Each
click adds one curve, in the order you click: to run a surface between
the rim of a surface, for example, click two opposite edges into Curves
One Way and the other two into Crossing Curves. To bridge two bodies,
click the edge of each body where the blends end into Curves One Way and
the two Blend Curves between them into Crossing Curves; the surface
follows the blends when you change them. The outer curves of a network
(the first and the last of Curves One Way, and of Crossing Curves) can
meet a face smoothly instead of only touching it: click Add Curve under
Own Continuity, pick the curve into the row's Curve field, and choose G1
(tangent) or G2 (tangent and curved as the face). For an edge the face is
the one beside it; for an edge of a solid, which lies between two faces,
pick the face the surface continues into Face. For a sketch curve or a
curve feature such as a Blend Curve, pick into Face the face it meets: a
face of a solid or of a surface, for example a helper surface you made
along the curve. For example, to make a strip between two lugs leave
each lug's top face tangent, give each lug's edge a row with G1 and the
top face. The surface still runs through every curve. A curve between
the outer ones always just runs through, as the surface lies on both
sides of it. Where a curve crossing a G1 curve does not leave the face
tangent, or for G2 not curved as the face, the surface cannot meet the
face there, and MitCad says so and shows the place: make the Blend
Curves Tangent for G1, or Curvature for G2, at the edges they leave.
Continuity Analysis shows the result once the surfaces are stitched into
one body. G3 is not offered: continuity in MitCad goes up to G2.

To model one half of a symmetric part and mirror it, let the half leave
the mirror plane at right angles, or a crease shows down the middle. In a
network, the curve in the mirror plane must be the first or the last of
its list, and a sketch curve or a curve feature. Give it a row in Own
Continuity, set **Meets** to Normal to Plane, pick the plane (an origin
plane, a construction plane or a planar face) into Plane and choose G1 or
G2. You need no helper surface. The curve must lie in the plane, and
curves crossing it must leave the plane at right angles too: MitCad says so
and shows the place where one does not. In a loop, click Add Curve under
**Normal to Plane**, pick one of the Boundary Curves that lies in the
mirror plane, and pick the plane: the row is for all curves of that
curve's sketch in the loop. Then mirror the surface in the same plane and
stitch the two halves.

**Match Surface** rebuilds a face of a surface. The side of the face
nearest to a chain of edges of another body then lies on that chain.
That side also meets the face beside the chain smoothly. The opposite
side of the face stays where it was. The face must have four sides and
no holes.

**Fair Surface** smooths B-spline faces in a tolerance. B-spline faces
come from imports, fills and networks. The edges of the faces stay. With
Keep Tangents at Edges, the tangents at the edges also stay.

**Rebuild Surface** makes B-spline faces again with fewer control points.
Blends, fills and imports can have many more control points than their
shape needs. Select faces of one surface body, or the body for all of its
faces. No place on a new face is farther from the old face than the
Tolerance. The Mode Automatic finds the fewest control points. With the
Mode Degree and Spans you set the degree and the number of spans yourself.
Edge Continuity says what the edges keep, so that the face meets the faces
beside it as before: G0 keeps the edges, G1 also the tangents, G2 also the
curvature. The edges stay within 0.0005 mm, so a larger Tolerance does not
always give fewer control points. Before you click OK, the panel shows the
number of control points before and after, and the largest deviation. If
fewer control points are not possible in the tolerance, the panel says so.
A trimmed face cannot be rebuilt: the face must fill its whole surface,
with four sides and no holes.

An import or a script can make a surface with options that the surface
panels do not show. Examples are tapers, an extent up to an object, and
a guide rail. Such a surface opens in no panel. It stays as it is. But the
timeline still suppresses it, rolls it back and deletes it.

The details are in
[reference/sweeps-surfaces.md](../../core/model-api/src/reference/sweeps-surfaces.md#surface-modelling).

### Patch, Stitch and Thicken

A surface body is a body of faces without a volume. Examples are a
surface loft, imported surfaces, and a face that you deleted without a
healed gap. Three features of the Surface tab fill
surface bodies, sew them together and make them solid: **Patch**,
**Stitch** and **Thicken**. A fourth one, **Flatten**, lays their faces
flat for a paper template. The model's commands and the `.solidcraft`
import also make these features. [Surface modeling](#surface-modeling)
describes the other features of the group.

**Patch** fills closed regions of a sketch with flat surface bodies, one
body for each region. Patch can also fill a closed loop of a body's
edges with a new surface body. When the loop lies in a plane, the new
body is a flat face. Otherwise the new body is a surface fitted to the
edges. The loop can be edges you select, or an opening of a surface
body. An opening is the free edges of the body, which MitCad finds by
the faces around the opening. With Whole Opening off, the loop can also
be single open edges together with other edges of the body, so that a
patch closes part of an opening. Sketch curves can be part of the loop
too: select them in the view beside the edges, or in the Browser. While
an input that takes sketch curves is active, each sketch in the Browser
lists its curves under it, named by their kind and number (Line 1,
Arc 2). Open the sketch's row and click a curve's row to select it; the
pointer over the row shows the curve in the view. For
example, two open edges that meet at a corner and a sketch line between
their other ends close a triangle of the opening. The ends of each curve
must meet the ends of the edges or of another curve. The patch only
passes through the curves; the continuity is for the edges. With
Stitch, the patch of open edges is sewn onto their body. Sketch curves
alone do not make a patch: for a flat patch, select the enclosed profile
instead, and for a loop of curves alone, use Boundary Surface with Type
Fill a Loop.

The patch can meet the faces beside the loop in three ways:

- Only at the edges
- Tangent to the faces (G1)
- Also with the curvature of the faces (G2).

The patch can also pass through points that you give. The body that the
loop is on stays as it is.

**Stitch** sews the faces of bodies together where their edges meet in
a tolerance. The result keeps the name of the first body. Stitch uses
up the other bodies. If the faces close up all round, the result is a
solid. Otherwise the result stays a surface. For example, an open box
stitched with a patch of its opening becomes a solid box. Stitch sews
only open edges, the edges of a surface body that have a face on one
side. A solid has no open edges, so Stitch does not join solids that
touch or overlap. To join solids into one, use **Combine** with the
operation Join. If a solid is among the selected bodies and Stitch can
sew none of them to another, it fails with a message that names Combine,
and the bodies stay as they were. This is also the case for a solid and a
surface body that it cannot sew together. Surface bodies whose edges
do not meet, such as surfaces farther apart than the tolerance, are
not an error. Stitch gathers them into one surface body, which a later
Stitch can sew to other faces.

**Thicken** makes faces of surface bodies solid with a wall along their
normals. With a negative thickness, the wall goes the other way.
Thicken can also put half of the wall on each side. **Surfaces** takes
two kinds of picks, and its button counts them apart, for example
“2 faces, 1 body”:

- **Faces**: click a face in the view, or select it before you start
  Thicken. Only the faces you pick get a wall, not the faces beside them.
  Picked faces of one body that share an edge get one wall, closed at the
  corner. The picked faces of one body make one new body.
- **A whole surface body**: click its row in the Browser, or hold Alt
  (Option on macOS) and click it in the view. All of its faces get a wall.

You can pick faces and bodies of several surface bodies. A whole body and
a face of the same body do not go together: remove one of them. When a
picked face no longer exists after a change to the design, the Thicken
fails and says so. It does not take the whole body instead.

A thickness that
closes a narrow face fails, for example a 2 mm bottom between two walls
thickened 1 mm or more toward the inside. The message gives the width
of the face, and the face is shown in the view. A thickness also fails
when a face is curved more tightly than the wall is thick on that side,
for example a half cylinder of radius 40 mm with 50 mm of wall toward
its axis.

A surface's open edges can cross a sharp edge between two of its faces at
an angle, for example a curve projected across the edges of a box. The wall
then ends flush there: its side faces stop at the open edges, and a small
flat face closes the outer corner at each sharp edge. If all faces are flat,
the open edges can also run through a corner where several sharp edges end.

Like an extrusion, the result is a new body, or MitCad joins it to, cuts
it from or intersects it with other bodies. The surfaces stay in the design.
MitCad hides a surface body when you add a Thicken of all of its faces, so
the view shows the solid. While some of its faces are not thickened, the
body stays as it was, so that you can use the other faces. Undo shows a hidden surface again. To show a surface again, click its eye in the
Browser's Bodies folder. It then stays shown when you edit the Thicken,
save the design and open it again. Another Thicken of the same surface
hides it again. A surface whose visibility follows a condition keeps the
condition. The bodies that Thicken joins to, cuts from or intersects
with keep their visibility.

The faces that these features make have names that later features
follow. A patch's face gets its name from the patch. The front, back and
side faces of a thickened wall get their names from the surface they
come from. The details are in
[reference/sweeps-surfaces.md](../../core/model-api/src/reference/sweeps-surfaces.md#patch).

The panels of Patch, Stitch and Thicken accept what the panel shows: a
patch of profiles, or a patch of edges, open edges, sketch curves or an
opening you select, with one continuity for the loop. A script or an import can make
other patches: a patch with points, or a patch with edges that each
have their own continuity. Such a patch keeps its definition. But you cannot edit it in the
panel. To fill a loop of the edges of several surfaces without
stitching them first, or with a continuity for each surface's edges that
you can edit, use Boundary Surface with Type Fill a Loop.

**Flatten** lays faces of a body flat in one plane, for a paper template
or a paper model. It is on the Surface tab, in the Modify group, after
Unstitch. The result is a new surface body with one flat face for each
face you select. Every face keeps its own size: nothing is stretched, and
nothing is added for a material's thickness. The body you select stays as
it is, and the flat body follows it when you change the design.

- **Faces/Body**: the flat, cylindrical and conical faces to lay flat, or
  a body for all of its faces. The other faces are laid beside the first
  one.
- **Cut Edges**: the faces stay joined along the edges they share, and
  the paper folds there. Select an edge here to cut the flat body open at
  it. A closed shape needs cuts: a box without a lid lies flat as a cross
  when its four upright edges are cut.
- **Seam Point**: where a face that goes all the way round is cut open.
  Select a vertex or another point on the face, or an edge such as a
  cone's base edge. On an edge, **Seam Position** says how far along it
  the seam is, from 0 at its start to 1 at its end. Without a Seam Point
  the face opens at its own seam. A whole cone opens to one sector, whose
  arc is as long as the base circle.
- **Placement**: **Keep in Place** puts the flat body in the plane of the
  first face. For a curved first face, it is the plane that touches the face
  along the seam. **On XY Plane** puts the flat body on the XY plane, with
  its lower left corner at the origin.

A face that is curved two ways, such as a sphere's, cannot be laid flat,
and Flatten refuses it. It also refuses faces that would lie over each
other. The message says what is wrong, and the view shows the place. Add
an edge there to Cut Edges, or make two Flatten features of fewer faces
each.

To cut or print the template, select a face of the flat body and choose
**Export Face as DXF…** with Outline at *Body along the face*
([Laser cutting](make.md#laser-cutting)). The file has the outline and the
fold lines: on the layer `BEND_UP` the folds that go up towards you, on
`BEND_DOWN` those that go down, seen from the outside of the faces.

### Midsurface

**Midsurface** makes the mid-surface of a thin-walled solid as a new
surface body: the surface halfway through each wall. Use it for
analysis meshes of thin parts and for sheet parts. It is in the Surface
tab's Create group and in Solid › Create.

Select the solid in the view or in the Browser. MitCad finds the walls
itself: a wall is two opposite faces of the solid, such as the inside
and the outside of a shelled box. The two faces can be parallel planes,
planes at a small angle (a tapered wall, up to 20 degrees), coaxial
cylinders or cones, concentric spheres, or any face and its offset. A
wall must be thinner than the region where its two faces face each
other is wide. So the top and bottom of a plate make a wall, but a
block as thick as it is wide has none.

Each wall gives a patch halfway between its faces. Where walls meet,
for example where a rib stands on a plate or at the corner of a box,
the patches continue through the material until they meet, and they
are trimmed there. The patches share their edges, so the mid-surface is
one connected surface body. Walls on the same plane, such as a plate
whose top a rib splits in two, give one patch.

To choose the walls yourself, select **Face Pairs**: a face, then the
face opposite it across the wall, then the next pair. Only those walls
are used.

The thickness of each wall is kept with the result, for analysis: its
mean, its least and its greatest value (they differ only for a tapered
wall). The model's `midsurface_patches` query gives them. Faces for
which MitCad finds no opposite face are a warning on the feature. The
pointer over the warning shows those faces in the view. The narrow
faces along a wall's edge, such as a rim, and the faces where walls
meet are not in the warning. The mid-surface follows the solid when it
changes, for example when a parameter makes the walls thicker. The
solid stays as it is. The details are in
[reference/sweeps-surfaces.md](../../core/model-api/src/reference/sweeps-surfaces.md#midsurface).

### Reference Geometry and Reference Edges

**Reference Geometry** and **Reference Edges** (Surface tab, Create
group) reuse geometry of bodies in the active component. The bodies can
be in the active component or in other components of the design. The
reference follows its sources: when a source body changes or its
component moves, the reference changes with it. The source bodies stay
as they are.

- **Reference Geometry:** select whole bodies, faces and edges of one
  or more bodies, in one or more components, in any mix. They become one
  new body in the active component, each piece in the same place. A
  whole body keeps its solids or surfaces. A face becomes a face of the
  new body, and an edge becomes a curve of it. The pieces stay separate:
  faces of different bodies that touch are not sewn into a solid, and
  each edge stays a curve of its own. You can also select only edges:
  the body then holds only curves. Rename the body in the Browser, for
  example to the name a simulation program expects for a boundary
  condition, a load or a fluid interface. An export to STEP writes it as
  one body with that name, with every solid, face and curve in it. IGES
  and BRep files hold curves too. STL, OBJ, 3MF and USDZ files cannot
  hold curves: a body of curves only is left out of them. (This command
  was called Reference Faces before.)
- **Reference Edges:** select edges that meet end to end. They become
  one curve in the active component, like an Intersection Curve. A
  sweep, a pipe or a loft can use the curve as a path or a rail, and
  Project and Intersect take it in a sketch.

Later features use the reference's solids and faces like those of any
other body, and the curve of Reference Edges like any other curve. The
curves of a Reference Geometry body are shown and exported with it, and
later features can select them: a sweep or a pipe takes one as its path,
and Project or Intersect takes one in a sketch. They keep it when the
source changes and when the design is saved and opened again. They also
keep it after **Detach from Source**: the detached body keeps its
curves with their names. (A design saved detached by an earlier version
kept the curves without their names: link the reference again, or
select the curve again in the features that use it.)

In a STEP export of the whole design, a named Reference Geometry body
that is the only body of a component is written under its own name in
that component, so a simulation program finds it by that name.
Edit Feature opens the panel with the picks, where you can select other
bodies, faces or edges.

**Detach from Source**, in the reference's menu on the timeline, keeps
the shape the reference has now and stops following its sources. The
features that use the reference stay as they are. You can then change
or delete the source bodies. **Link to Source** follows the sources
again. If a source can no longer be found, Link to Source tells you
what is missing and the reference stays detached. Edit the reference
and select the faces or edges again: OK links it to them. A linked
reference whose source face or edge is gone shows an error that says
what to select again. Each Detach and Link is one step of Undo. The
reference and its link state are saved with the design. The details
are in [reference/sketch-projections.md](../../core/model-api/src/reference/sketch-projections.md#reference_faces-reference_edges).

### Plastic part features

**Plastic Feature** (Solid tab, Create group) adds the features of
moulded plastic parts. Its **Type** selects the feature:

- **Boss:** a round post where you click a face. You set its height. It
  can have a hole down from its top, ribs around it and a rounded root.
- **Lip** and **Groove:** a band along the rim of an opening. The
  opening is the open end of a shelled body. A lip is raised and a
  groove is cut in. The band goes along the opening or along the outer
  edge. A groove is wider and deeper by its gap. The gap is the
  clearance for the lip that goes into the groove.
- **Snap Fit:** a cantilever arm on a face with a catch at its tip. The
  catch points along an axis or square to a wall. The snap fit can also
  cut the window for its catch in a mating body.
- **Rest:** a pad on a face. The pad is round or a rectangle, and solid
  or a wall.
- **Plastic Rule:** the design values of a moulded part. The values are
  the nominal wall, the nominal radius, the clearance, the draft, the
  smallest draft, and the smallest and largest wall. Under More, the
  values are the knife edge, the reveal height and the thickness
  variation.

**Manage › Rules › Plastic Rules** opens Plastic Feature with its type
set to Plastic Rule.

A boss, a rest, a lip, a groove and a snap fit name a plastic rule. The
rule is the newest one before the feature, or None. Where the feature's
own draft, gap or clearance is 0, the feature takes the draft or the
clearance of the rule. The timeline shows a warning when a draft is below
the smallest draft of the rule. The timeline also shows a warning when a
wall, or the arm of a snap fit, is outside the walls of the rule.

A lip or a groove has two sides: the side along the edge of the rim and
the side further into the rim face.

- **Follow Tangency:** the side along the edge continues the face beside
  the edge. For example, the inside wall of a shelled body that curves
  or leans at the rim goes on into the lip in the same direction, with
  no crease. A groove along a wall that leans out below the rim then
  cuts through that wall.
- **Side Draft:** the other side leans by **Side Draft Angle**. A lip
  becomes narrower as it rises. A groove becomes narrower as it goes
  down. Give the lip and the groove of two mating parts the same draft,
  so that the lip goes into the groove. At 0, the angle is the draft of
  the plastic rule.

A boss has more settings for its ribs and its hole:

- **Rib Angle:** the angle of the first rib around the boss. The other
  ribs follow at equal angles.
- **Rib Draft** and **Rib Draft Angle:** the ribs lean and become
  thinner towards their tops. The rib thickness is measured at the face.
- **Rib Ends:** each row is one rib, the first rib first. **Up to the
  Wall** takes the rib to the wall or face that it meets, also a slanted
  or curved one. **Short of the Wall** stops it that distance before the
  wall. **At Its Length** keeps the Rib Length. A rib without a row ends
  at its length.
- **Hole Draft** and **Hole Draft Angle:** the hole becomes narrower
  towards its bottom. The hole diameter is measured at the top.

For a snap fit, the picture at the top of the panel shows which size each
field sets. These settings place it:

- **Faces:** click where the snap fit stands. Each click adds one more
  snap fit on the same body. OK adds them all with the same sizes, and one
  Undo takes them all away. Click a point again to take it out. When you
  edit a snap fit, a click moves it.
- To move the last point, drag its handle in the view, type **Point X**,
  **Point Y** and **Point Z**, or click a vertex or a construction point.
  The point always goes onto the face.
- **Catch Toward:** the direction in which the catch points. Select an
  axis direction, or select **Square to a Face** and then click the face
  for **Square To**. The catch then points square out of that face. Beside
  a wall that does not run along an axis, a new snap fit is square to that
  wall without a click. **Flip** turns the catch the other way.
- **Other Side:** the arm stands on the other side of the wall and grows
  away from it.
- **Mating Body** and **Mating Face:** the body that the catch holds, and
  its flat face across from the catch. The body gets a window for each
  catch. It must be in the same component as the snap fit. The catch must
  reach into the face: MitCad refuses a snap fit whose catch ends before
  the face, only touches it or passes beside it. Move the snap fit closer
  or make **Catch Depth** larger. The clearance does not count.
- **Window:** **As Deep as the Catch** cuts the depth of the catch and the
  clearance. **Through the Wall** cuts through the wall.
- **Clearance:** the gap around the catch on every side of the window. At
  0, it is the clearance of the plastic rule.

On a curved wall the arm stays straight and its foot reaches the wall
everywhere. A snap fit from an older design keeps its shape until you
edit it and click OK. A snap fit with a mating body cannot be patterned
or mirrored as a feature. Add a snap fit at each place instead.

When MitCad cannot make a lip, a groove or a boss with these values, it
says why, and the view shows the face it is about. For example, a draft
that closes a lip before its top is refused.

A boss, a snap fit and a rest grow out of the face from the point you
click. You can type the coordinates of the point. MitCad measures the
sizes at the face. A draft makes the walls narrower from the face. A lip
or a groove must have a flat face around one opening. MitCad refuses a
face whose inner edges are the feet of features that stand on it. The
model's definitions are in
[reference/holes-machine-elements.md](../../core/model-api/src/reference/holes-machine-elements.md#plastic-part-features).

### Placing a feature

Box, Cylinder, Tube, Cone, Sphere, Torus, Coil, Wing, Hole, Gear, Pulley and Bearing are
placed by what you select in the view, in **Place On**. You never type
coordinates. Until you select something, the feature is not placed and
there is nothing to see.

**Cone** (Create, after Cylinder) makes a cone or a frustum. **Radius**
is the radius of its base, where you place it; **Top Radius** is the
radius at its height. Leave Top Radius at 0 for a cone that ends in a
point, or give it a value for a frustum (a cone with its tip cut off).
A negative **Height** turns the cone the other way, with its base where
it was. A cone with the same radius at both ends is a cylinder: MitCad
asks you to use Cylinder for that. A fillet on the base edge stays when
you change the radii.

**Tube** (Create, after Cylinder) makes a cylinder with a round bore
along its axis, in one step and without a sketch. **Outer Diameter** is
the diameter of its outside, **Inner Diameter** the diameter of the bore,
and **Height** its length along the axis; **Direction** and the operation
are Cylinder's. The Inner Diameter must be above 0 and below the Outer
Diameter: MitCad says so in the panel otherwise. A parameter you use in a
diameter changes the tube when you change it, and a fillet on an edge of
the bore stays.

- **A shaft or a hole:** the end edge (a round edge) or the side face.
  The feature goes on the shaft, or into the hole, along its axis. When you
  select the side face, the end nearer to your click is the end the
  **Offset** is measured from. The shaft can be a body of another
  component, for example a shaft from Build or a component from the library:
  select it where you see it.
- **An axis:** an origin axis, a construction axis, or a sketch line,
  circle or arc (its center, square to the sketch).
- **A point:** a sketch point, a vertex or a construction point. For a
  vertex or a construction point, the **Plane** row shows the plane the
  feature lies on: the origin plane that faces you most. Select another
  plane or a flat face there to use it.
- **A face or a plane:** click where the feature goes. The click snaps to
  the corners of the face, the centers of its circles and the middles of
  its edges. Two dimensions in the view measure the point from the two
  nearest straight edges of the face (**Distance 1** and **Distance 2**
  from **Reference 1** and **Reference 2**). On an origin plane they
  measure from the origin axes. To measure from another edge, click that
  edge; it replaces the reference that runs in the same direction. Drag
  a dimension, or click its value in the view and type a new one. Tab
  goes on to the next field in the panel's order: the next dimension's
  box when that field is a dimension, else the field in the panel. In
  the panel, each reference and its
  distance are on one line.

**Offset**, **Flip**, **Angle** and **Align to** are under **More**,
so that the sizes of the feature stay in sight. They show without More when
you use them, and their handles are always in the view. **Offset** moves
the feature along the axis, and **Flip** turns it round. Where the turn of
the feature matters (a box, the teeth of a gear, a keyway), **Angle** turns
it about its axis: drag the ring, or click its value in the view. The
view draws the line the angle is measured from. On a face, this line is
Reference 1, so a box lines up with that edge and grows into the face.
**Align to** selects another edge, or a flat face, for the line; empty,
it says *Reference 1*, and clearing it returns to Reference 1. On an
origin plane the line is the plane's own X axis, Reference 2; when you
then pick another line for a reference, the X axis stays in Align to,
so the feature does not turn. On a shaft, an axis or a point, Angle is
there only once you select an edge or a flat face in **Align to**: the angle is measured from it, and a keyway or the first set
screw lies at that angle. A shaft with a flat is aligned to the flat at
once, so a set screw can be turned onto it straight away. A value of 0
shows in the view only when the mouse is on its handle. When a value box
has to move away from its dimension (off another box or a panel), a thin
line leads back to it.

When you first select where a feature goes, the view moves the feature out
from under the panel if it is hidden there.

A field that says *Auto* when it is empty is worked out by MitCad. The
gray text in the field shows the value it uses. Type a value to use
your own, or clear the field to go back to Auto.

The feature keeps what you selected, not coordinates. When the shaft gets
longer, the sketch moves or the face moves, the feature follows.

A feature made in an earlier version with a plane and a center opens on that
plane, with its distances from the origin axes. If you do not change the
placement, it is saved as it was. If you change it, it is saved with the
new placement. Moving it on the plane does not turn it: it keeps the
plane's own direction until you select a reference or **Align to**.

Some features lie on a **fixed plane**: a plane given by a point and a
direction rather than by a face or a construction plane, as an import or
an AI assistant may make them. **Place On** shows such a plane by where it
lies, for example *Plane at Z 36 mm (fixed)*, and the view draws it. You
edit the sizes and the other values as usual, and the dimensions in the
view move the feature on the plane. The plane stays as it is, and it does
not follow the model. To attach the feature to the model, select a face or
a plane in **Place On**: it replaces the fixed plane.

### Gears

**Gear** (Solid tab, Create › Machine Elements) makes a gear with
involute or cycloidal teeth from the values you give. Its **Type**
selects the gear:

- **Spur:** straight teeth.
- **Helical:** teeth along a helix of the **Helix Angle**. The helix is
  right-handed unless you set **Left-Handed**. The module of a helical
  gear is the normal module.
- **Herringbone:** two helical halves of opposite hands. An optional
  **Gap** lies between the halves. MitCad cuts the gap a quarter module
  below the roots.
- **Ring:** an internal gear. Its teeth are inside a rim of the **Rim
  Thickness**. The teeth are straight or helical.
- **Rack:** the teeth in a row. The rack is **Height** high from its
  back to its tips. Its **Length** is *Auto* when you leave it empty:
  the pitch line, the number of teeth times the pitch. A larger Length
  makes a longer bar. The
  teeth are straight or helical.
- **Bevel:** a straight bevel gear for a mate of **Mate Teeth** at the
  **Shaft Angle** (90 degrees). **Make the Pair** also makes the mate,
  put in position to mesh.
- **Spiral Bevel:** a bevel gear with curved teeth at the **Spiral
  Angle**. See [Bevel and spiral bevel gears](#bevel-and-spiral-bevel-gears)
  below.
- **Cycloid**, **Cycloid Ring** and **Cycloid Rack:** a gear, a ring
  and a rack with cycloidal teeth. The teeth are straight, or helical
  with **Helical Teeth**. See [Cycloidal teeth](#cycloidal-teeth) below.
- **Worm** and **Worm Wheel:** a worm and the wheel it turns, at right
  angles. See [Worms](#worms) below.
- **Crown:** a face gear with its teeth on its face, turned by a spur
  pinion at right angles. See [Crown gears](#crown-gears) below.
- **Lantern** and **Lantern Driver:** a gear of round pins between two
  discs, and the spur gear whose teeth are made for those pins. See
  [Lantern gears](#lantern-gears) below.
- **Hypocycloid Disc:** the disc of a cycloidal drive. Its lobes roll in
  a ring of pins. See [Hypocycloid discs](#hypocycloid-discs) below.

Every gear has these values:

| Value | Meaning |
| --- | --- |
| **Module** | The module of the gear |
| **Teeth** | The number of teeth |
| **Pressure Angle** | 20 degrees, 14.5 degrees or 25 degrees |
| **Face Width** | The width of the gear |
| **Backlash** (under **Profile**) | Each tooth is thinner by half of it. Thus two gears with the same value mesh with that backlash |
| **Profile Shift** (under **Profile**) | In modules, away from the axis |

The values of a gear are parameters. You can type expressions, and you
can change the values later in the parameters. A spur, helical,
herringbone, bevel, crown or lantern gear and a hypocycloid disc can have a **Bore** and a **Hub**. The bore is
plain, or it has an optional **Keyway** of DIN 6885 for its diameter, or
it has a thread size. For a thread size, the bore is the tap drill of
the thread, shown as a cosmetic thread. The hub is on the end face of
the gear. For a bevel or crown gear, the hub is on its back. Its **Hub
Diameter** is *Auto* when you leave it empty: the bore with a 2 mm wall
all round.

**Place On** puts the gear where it goes (see [Placing a
feature](#placing-a-feature)), and **Angle** turns its teeth. On a shaft, the plain bore of a spur, helical,
herringbone or bevel gear has the diameter of the shaft plus the **Bore
Clearance**, and it follows the shaft. A rack and a bevel pair go on a
face or a plane. A rack runs along Reference 1 of the face.

**Mesh With** a gear (one of its faces, or the feature in the timeline)
turns the new gear so that the teeth engage. The gear stays where you
placed it; the panel warns if its axis is not at the center distance of
the mesh. A gear that meshes with a rack lies along the rack at its
**Position** from the middle of the rack's teeth. To make two gears that
fit between two shafts, use [Gear Pair](#gear-pair-and-belt-drive),
next to Gear in the menu.

A gear made in an earlier version at a **Mesh Angle** opens placed where
it is, meshing with its gear. If you do not move it, it is saved as it
was. A gear made in an earlier version beside its gear in a direction
shows that direction in **Toward**.

Gears that mesh share the module and the pressure angle. External
helical gears that mesh have opposite hands. A ring and its pinion have
the same hand. A rack and its pinion have the same hand.

The panel shows the results of the values:

- The pitch diameter, the outside diameter and the root diameter
- The inside diameter of a ring
- The pitch line of a rack
- The cone distance and the pitch angle of a bevel gear
- The center distance of a mesh
- If few teeth are undercut.

Small tooth counts are undercut, below 17 teeth at 20 degrees. The
undercut is the same as when a rack cuts the teeth: the root fillet cuts
into the flank.

#### Cycloidal teeth

A cycloidal tooth is drawn by a point on a circle that rolls on the
pitch circle. Above the pitch circle, the circle rolls outside it. Below
the pitch circle, it rolls inside it. A cycloidal gear has no pressure
angle and no profile shift. Instead it has two rolling circles under
**Profile**:

| Value | Meaning |
| --- | --- |
| **Addendum Rolling Circle** | The diameter of the circle that draws the part of the flank towards the tip |
| **Dedendum Rolling Circle** | The diameter of the circle that draws the part of the flank towards the root |

Both are *Auto* when you leave them empty: 7.5 times the module. With a
dedendum circle as large as the pitch radius, the lower flanks are
straight lines towards the axis. A smaller circle makes teeth that are
wider at the root. A larger circle makes teeth that are narrower there.
If the circles do not suit the number of teeth, the panel says what to
change.

Two cycloidal gears mesh when the addendum circle of each one is the
dedendum circle of the other. With the Auto values they always are the
same. A cycloidal gear meshes only with a cycloidal gear, ring or rack.
Their center distance is the sum of the pitch radii. A ring must be
larger than its pinion: the difference of their pitch diameters must be
at least the two circles together. **Gear Pair** makes cycloidal pairs
too: set its **Type** to **Cycloid**.

#### Worms

A worm is a screw with one or more threads. It turns a worm wheel whose
axis is at right angles to its own. One turn of the worm moves the wheel
by as many teeth as the worm has threads.

| Value | Meaning |
| --- | --- |
| **Module** | The axial module of the worm: the distance between its threads along its axis is pi times it. The wheel has the same module |
| **Starts** | The number of threads of the worm, 1 to 8 |
| **Lead Angle** | How steeply the threads climb round the worm, at its pitch diameter. The default 5.71 degrees gives a worm of one start a pitch diameter of 10 modules. A larger angle or more starts make a thicker worm |
| **Length** | The length of the worm along its axis |
| **Left-Handed** | The hand of the threads. The worm and its wheel have the same hand |

A **Worm Wheel** has the same Module, Lead Angle and hand as its worm,
and its own **Teeth** and **Face Width**. Its teeth are those of a
helical gear whose helix angle is the lead angle. They touch the worm at
a point. A worm wheel with a throat around the worm is not made.

To make both together, select **Worm** and keep **Make the Pair** on:
the wheel of **Mate Teeth** lies beside the worm, in the direction of
the X axis of the plane. Its **Wheel Width** is *Auto* when you leave it
empty: half the outside diameter of the worm. To make one beside an
existing worm or wheel, turn **Make the Pair** off and use **Mesh With**:
the new part lies beside the other at its **Mesh Angle**, turned so that
the teeth engage. The panel shows the diameters, the center distance and
the ratio. **Gear Pair** does not make worms, because their axes are not
parallel.

Set **Throated** to make a wheel whose teeth wrap round the worm, as a
hob cuts them: the face of the wheel is hollow where the worm lies, so
more of each tooth touches the worm. A worm with **Make the Pair** makes
its wheel throated too. A throated wheel is made for a worm of a given
number of starts: set its **Starts** to those of its worm. Its face width
must be less than the root diameter of the worm. The panel shows the
throat diameter, the diameter of the tips in the middle of the wheel.

#### Crown gears

A crown gear has its teeth on its face, like a crown. A spur gear, the
pinion, turns it. The axis of the pinion lies along the face of the
crown gear, at right angles to the axis of the crown gear. The teeth of
the crown gear are exactly the shape that the pinion leaves as the two
turn together, so the two mesh without interference.

| Value | Meaning |
| --- | --- |
| **Teeth** | The number of teeth of the crown gear. It must have more teeth than its pinion |
| **Mate Teeth** | The number of teeth of the pinion |
| **Face Width** | The length of the teeth along the radius of the crown gear |
| **Rim Thickness** | The thickness of the disc below the teeth |

The teeth start near the pitch circle, where the tips of the crown gear
still meet the involute flanks of the pinion. Outwards the teeth get
narrower. If the face width is so long that the teeth come to a point,
the panel tells you the longest face width. The panel also shows it as
the longest face width in its results. The pinion is a straight spur
gear with the same module and pressure angle and no profile shift.

To make both together, select **Crown** and keep **Make the Pair** on:
the pinion lies over the crown gear, in the direction of the X axis of
the plane. Its **Pinion Width** is *Auto* when you leave it empty: the
face width plus two modules. To make one beside an existing crown gear
or pinion, turn **Make the Pair** off and use **Mesh With**: the new
gear lies beside the other at its **Mesh Angle**, turned so that the
teeth engage. The panel shows the diameters and the ratio. **Gear
Pair** makes a crown gear and its pinion between two axes that cross at
right angles: see [Gear Pair and Belt Drive](#gear-pair-and-belt-drive).

#### Lantern gears

A lantern gear has round pins between two discs instead of teeth. A
spur gear, the driver, turns it. The teeth of the driver are exactly the
shape that the pins leave as the two turn together, so the two mesh
without interference. Either gear can drive the other.

| Value | Meaning |
| --- | --- |
| **Pins** | The number of pins of the lantern gear, at least 5. For a **Lantern Driver**, the pins of the lantern gear that it drives |
| **Pin Diameter** | The diameter of the pins. It is *Auto* when you leave it empty: half the pitch |
| **Face Width** | For a lantern gear, the length of the pins between the discs. The driver must not be wider than this |
| **Disc Thickness** | The thickness of each disc of a lantern gear. It is *Auto* when you leave it empty: the diameter of a pin |

The pins lie on the pitch circle. Its diameter is the module times the
number of pins. One disc is below the plane of the gear and the other disc is after the
pins. The discs reach one module outside the pins. A lantern gear has no
pressure angle, no profile shift and no backlash. The **Backlash** of
the driver gives the play.

A **Lantern Driver** has the same module and pin diameter as its
lantern gear, and its own **Teeth**. Its teeth reach out to where they
are a quarter module wide. A pin stays in contact with a tooth from the
line between the axes until the tip of the tooth. This must last at
least one pitch, so the next pin is in contact before the last one
leaves. If it does not, the panel says what to change: give the driver
more teeth, give the lantern gear more pins, or make the pins thinner.
The panel shows this **contact ratio** in its results.

Place the second gear where it goes and use **Mesh With** on the first,
as for spur gears. The center distance is the sum of the pitch radii.
If the lantern gear has a bore, the tips of the driver must stay outside
it. **Gear Pair** makes lantern pairs too: set its **Type** to
**Lantern**. The gear with fewer teeth is the lantern gear.

#### Hypocycloid discs

A cycloidal drive has a disc with round lobes, and a ring of round pins
around the disc. The ring has one pin more than the disc has lobes. The
center of the disc is a small distance from the center of the ring: the
**Eccentricity**. An eccentric on the input shaft moves the center of
the disc in a circle around the ring's center. The lobes roll on the
pins, so the disc turns slowly the other way: one lobe for each turn of
the input. The disc's lobes are exactly the shape that the pins leave,
so every pin touches the disc at the same time, without interference.

| Value | Meaning |
| --- | --- |
| **Module** | The pitch of the pins: the diameter of the pin circle is the module times the number of pins |
| **Lobes** | The number of lobes of the disc, at least 5. The ring has one pin more |
| **Pin Diameter** | The diameter of the pins. It is *Auto* when you leave it empty: half the pitch |
| **Eccentricity** | The distance from the center of the disc to the center of the ring. It is less than half the module. It is *Auto* when you leave it empty: 0.35 times the module |
| **Face Width** | The width of the disc |
| **Output Holes** | The number of holes for the output pins, or 0 for no holes |
| **Hole Circle** | The diameter of the circle of the holes' centers. It is *Auto* when you leave it empty |
| **Output Pin Diameter** | The diameter of the output pins. Each hole is the pin and two times the eccentricity across, so the pin rolls around inside the hole. It is *Auto* when you leave it empty |

The **Backlash** makes the lobes smaller by half of it all around. A
hypocycloid disc has no pressure angle and no profile shift. Its bore
and hub stay inside the output holes. The panel shows the diameter of
the pin circle, the outside and root diameters of the disc, and the
**ratio**: the turns of the input for one turn of the disc. The ratio
is the number of lobes.

If the pins are too thick for the lobes, the outline of the disc would
cut into itself. The panel then says the largest pin diameter that
fits, or you can make the eccentricity smaller.

The ring of pins is one of these:

- **Make the Pair** makes a pin ring of its own with the disc. The pins
  stand half out of the inside of the ring, and **Rim Thickness** is the
  wall of the ring outside the pins. The ring is the eccentricity from
  the disc, as wide as the disc.
- A **Lantern** gear with the same module and pin diameter, and one pin
  more than the disc has lobes. Make the disc without **Make the Pair**,
  then make the lantern gear with **Mesh With** on the disc, or the other
  way round. The second one goes at the eccentricity from the first, in
  the direction of **Mesh Angle**, turned so that the lobes are between
  the pins. The disc must not be wider than the pins are long between
  the discs of the lantern gear.

MitCad does not link the joints of a disc and its pin ring with a
motion link, because the center of the disc moves in a circle. **Gear
Pair** does not make hypocycloid discs.

#### Bevel and spiral bevel gears

The teeth of a new **Bevel** gear have the spherical involute form: on
every sphere around the apex, the flank is the exact involute for a bevel
gear. Two bevel gears of the same module and pressure angle mesh exactly,
and the roots are cut as the basic rack would cut them, also below the
flank of a gear with few teeth. A bevel gear that you made before this
form came keeps its earlier form (an approximation from the back cone)
when you edit it.

A **Spiral Bevel** gear has curved teeth. They run at the **Spiral
Angle** (35 degrees) to the lines from the apex everywhere along the face,
so more teeth touch at a time and the pair runs more smoothly. The spiral
is right-handed unless you set **Left-Handed**: a left-hand spiral turns
counterclockwise from the inner end of the teeth to the outer end, seen
from the apex. **Make the Pair** makes the mate with the other hand, put
in position to mesh. A spiral bevel gear has no profile shift.

The panel shows the pitch diameter, the outside diameter, the cone
distance, the pitch angle and the **ratio** of the pair: the mate's teeth
for one of the gear's. A bevel gear meshes with its mate through **Make
the Pair** only; **Mesh With** and **Gear Pair** do not make bevel gears.

To let meshed gears turn together, do these steps:

1. Make each gear a component. Set **New Component** as the operation.
2. Give each gear a joint to its frame: a revolute joint on its bore, or
   a slider for a rack.
3. Press OK on a gear that meshes with another gear. If both gears have
   a joint, MitCad links their joints with a
   [motion link](components-and-assemblies.md#motion-links). The motion link is a gear link, an
   internal link or a rack and pinion link.
4. If the joints came after the gears, edit the gear that meshes and
   press OK. MitCad then links the gears.

A gear exports as any body (STL, 3MF, STEP). The design keeps the
definition of the gear. The model's definition is in
[reference/holes-machine-elements.md](../../core/model-api/src/reference/holes-machine-elements.md#gears).

### Pulleys

**Pulley** (Solid tab, Create › Machine Elements, after Gear) makes a
timing belt pulley from the values you give. Its **Type** selects the
pulley:

- **Toothed:** a pulley with teeth for a timing belt.
- **Idler:** a smooth wheel of a **Diameter**. The back of the belt runs
  on it.
- **Toothed Idler:** teeth on a bearing bore.

The **Belt Profile** is GT2 2 mm, GT2 3 mm, HTD 3M, HTD 5M, T5 or XL.
MitCad makes the grooves of the profile from its published dimensions.
The pitch diameter is the number of teeth times the pitch, divided by
pi. The belt's pitch line runs on this diameter. The outside diameter
is smaller by twice the pitch line offset of the profile. HTD 5M needs
at least 12 teeth. The other profiles need at least 10 teeth.

Every pulley has these values:

| Value | Meaning |
| --- | --- |
| **Teeth** | The number of teeth (not for an idler) |
| **Belt Width** | The width of the belt |
| **Belt Clearance** | Added to the belt width. The toothed part is this much wider than the belt (1 mm) |
| **Pitch Correction** | Added to the diameter of the teeth. A negative value gives a looser fit of the belt |
| **Flanges** | None, One or Both, with their **Flange Diameter** (*Auto*: the outside diameter plus the depth of the grooves and 1 mm all round) and **Flange Thickness**. One flange is on the side away from the hub. The flanges are larger than the outside diameter |

The values of a pulley are parameters. You can type expressions, and
you can change the values later in the parameters.

A pulley can have a **Bore** and a **Hub**. The bore is plain, or it has
an optional **Keyway** of DIN 6885 for its diameter, or it has a thread
size. For a thread size, the bore is the tap drill of the thread, shown
as a cosmetic thread. The bore goes through the whole pulley. The hub is
on the side away from the plane. Its **Hub Diameter** is *Auto* when
you leave it empty: the bore with a wall all round. **Set Screws** are
1 to 4 tap drills through the hub, 90 degrees apart. Their **Set Screw
Position** is the distance from the outer end of the hub; *Auto* puts
them in the middle of the hub.

**Place On** puts the pulley where it goes, its axis along the axis or
the normal of what you select (see [Placing a feature](#placing-a-feature)). With a keyway or set screws,
the pulley turns from an edge: on a face, Reference 1; on a shaft, an
axis or a point, the edge or flat you select in **Align to** (a
shaft's flat is taken at once). On an origin plane the edge is the
plane's X axis (Reference 2). **Angle** then
turns the keyway and the first set screw from that edge.

**Check Belt**, right under Place On, checks the belt round this pulley
and another one. Select the other pulley: one of its faces, or the
feature in the timeline. Under it, a word in bold says whether the
nearest belt **fits** as the pulleys are, **needs a tensioner** (it is
longer: the axes move apart, or a tensioner takes up the slack), or is
a **belt too short** (the axes must move closer). The lines under it
show the belt round both as the pulleys are placed, to 0.1 mm:

- **Belt length:** the length of the belt at its pitch line, its number
  of teeth, and the teeth in mesh on the smaller pulley.
- **Nearest belt:** the nearest belt you can get, for example *GT2 200
  mm, 6 mm wide*. **Belts** selects where it comes from: the **Library**
  (the closed belts of the component library; for profiles without them,
  every whole number of teeth) or **Whole Teeth** (every whole number
  of teeth).
- **Travel:** how far the axes must move to fit that belt: *apart* or
  *closer*. This is the tension travel your design must allow.

The view draws the belt's pitch line round both pulleys. If the pulleys
are not in one plane, a fourth line says so. The two pulleys must have
the same belt profile and parallel axes. Nothing is made: the pulleys
stay where you placed them. The pulley keeps the check: when you edit it
later, Check Belt still shows the belt. To make two pulleys of a ratio
between two shafts, use [Belt Drive](#gear-pair-and-belt-drive), next to
Pulley in the menu.

A pulley made in an earlier version with **Belt With** opens placed where
it is, with the other pulley as its Check Belt. If you do not move it or
change Check Belt, it is saved as it was.

#### A pulley on a shaft

**Place On** a shaft puts the pulley on it. Select the end edge of the
shaft (a round edge) or its side face. The shaft can be a body of
another component, for example a shaft from Build or a component from the
library: select it where you see it. Then:

- **Offset** is the distance along the shaft from its end to where the
  pulley starts (its first flange). The pulley runs along the shaft from
  there. When you select the side face, the offset is measured from the
  end of the shaft nearer to your click.
- **Flip** measures from the other end of the shaft, and turns the
  pulley to face back along the shaft.
- The plain bore has the diameter of the shaft plus the **Bore
  Clearance** (0.2 mm: the printed-fit parameter
  *shaft_bore_clearance*). The panel shows the bore, and the bore follows when the
  shaft becomes thicker or thinner. A **Keyway** goes into this bore. A
  thread size gives the tap drill of the thread as before.

The pulley follows the shaft when the shaft or its component moves. If
the shaft is too thick for the teeth (the bore must stay 0.5 mm inside
the grooves), the pulley fails with that message. Gears and bearings go
on shafts the same way.

The panel shows the results of the values:

- The pitch diameter and the outside diameter
- The bore from the shaft, on a shaft
- With Check Belt: the belt, in the three lines under Check Belt

The result of a pulley keeps a mount frame `bore` on its axis, as a
pulley from the library has. Joints can use this frame. MitCad makes no
belt body. A pulley exports as any body (STL, 3MF, STEP). The model's
definition is in
[reference/holes-machine-elements.md](../../core/model-api/src/reference/holes-machine-elements.md#pulleys).

### Gear Pair and Belt Drive

**Gear Pair** and **Belt Drive** (Solid tab, Create › Machine Elements)
make two bodies that work together between two shafts or axes:

1. Select the **First Axis** and the **Second Axis**: the end edges or
   the side faces of two shafts, holes, construction or origin axes, or
   sketch lines, circles or arcs. The axes must be parallel. Under
   **More**, each axis has an **Offset** along it, so that both bodies
   lie in one plane (its handle is in the view all the time). If they
   do not, the panel says so. Each body grows from its axis in the
   direction of that axis: an end edge points into its shaft, a side
   face from the end nearer your click. If the two axes point opposite
   ways, the bodies would grow apart, and the panel says so too: select
   one shaft nearer its other end.
   A shaft can be in another component, where the view shows it (for
   example a motor placed in the assembly): the bodies go where that
   shaft is. The second gear of a Gear Pair meshes with the first, so
   its shaft must be in the active component; select a shaft of
   another component as the First Axis.
2. Type the **Ratio**, for example *1 : 2*: the teeth of the first
   part to the teeth of the second.
3. For a belt drive, select the **Belt Profile**. For gears, **More**
   shows the **Type** (spur or helical, or both, or **Cycloid** for
   cycloidal teeth), the **Pressure Angle** and the **Modules**, if you
   want only some of them. A cycloidal pair fits exactly or by its helix
   angle, never by a profile shift.
4. The panel lists what fits, the best first. Gears: the module, the
   teeth, under **Ratio** the deviation from the ratio you typed (only
   when a pair has one), and under **Center distance** how the pair fits
   the distance between the axes (*exact*,
   *exact, corrected* when a gear is shifted only against undercut,
   *shifted*, or the helix angle). The view shows the chosen pair as a
   preview, both bodies in sight. A warning icon in the teeth marks a
   pair with an undercut gear; the heading of the last column gives
   the distance between the axes. Belt drives: the teeth, the deviation
   from the ratio (only when a row has one), the nearest belt and its
   tension travel; under the list, in Check Belt's words, whether that
   belt fits, the nearest belt and the travel, and the view draws the
   belt. Click a row to see it in the view, or use the arrow keys. The
   note at the bottom gives a gear pair's profile shifts and an undercut,
   or a belt drive's belt length and teeth in mesh; its center distance
   is in the heading of the Travel column.
5. Set the **Face Width** or the **Belt Width**, then press OK. MitCad
   makes both bodies on their axes. On a shaft, the bore has the
   diameter of the shaft plus the **Bore Clearance**.

The second gear meshes with the first. Made as components with joints
on their bores, the gears are linked as for [Gear](#gears).

For a crown gear and its pinion, set the **Type** under **More** to
**Crown**. The **First Axis** is the axis of the crown gear, and its back
lies where the first axis puts it. The **Second Axis** is the axis of the
pinion: it must cross the first axis at right angles, in front of the
back of the crown gear. Type the ratio as the crown gear's teeth to the
pinion's, for example *2 : 1*. The **Face Width** is the length of the
crown gear's teeth along its radius, and the list changes with it. The
heading of the last column gives the height of the pinion's axis above
the back of the crown gear: the rim of the crown gear below its teeth
takes up what the gears do not, at least one module. The list has the
best pair of each module. The pinion lies over the crown gear's teeth,
in the direction of the second axis, and is two modules wider than the
crown gear's teeth are long.

### Printable bearings

**Bearing** (Solid tab, Create group, Machine Elements, after Pulley)
makes a ball bearing that you print on a 3D printer. The printer makes
the bearing in one piece: the inner race, the outer race and the
rolling elements come off the printer together, and they turn at once.
Each of them is a body of its own, and there is a clearance between
them, so they do not touch. For a bearing that you buy, use a component from
a library instead.

The **Element** selects the rolling elements:

- **Dumbbell** (the default): a roller with a narrow waist. Each race
  has a ridge that goes into the waist. The roller touches each race
  on two sloped faces, so it centers itself and does not jam. This
  element prints well.
- **Roller:** a cylinder with chamfered ends. The races have lips over
  the chamfers.
- **Ball:** a printed ball. Its top and bottom are cones, so that it
  stands on the print bed and prints without supports. Small balls
  stick to the races or rattle: below 3 mm the panel shows an error.
- **Airsoft:** bought plastic airsoft balls of 6 mm (5.95 mm as the
  default diameter, which you can change). A printed cage holds the
  balls apart. You put the balls in by hand: push the inner race to one
  side against the outer race, put the balls into the wide gap, move
  them round evenly, and press the cage in from the top face. The cage
  is a body of its own; print it on its flat ring.

The **Size** is a standard size: the 60, 62, 63, 68, 69 and 160 series,
the miniature MR sizes, the inch R sizes, and the flanged F and MF
sizes. A size sets the **Bore**, the **Outside Diameter** and the
**Width**. With *Custom* you type these values. A **Flange** on the outer
race is optional; a flanged size has its own flange.

The print values have defaults for FDM printers:

| Value | Meaning |
| --- | --- |
| **Radial Clearance** | The gap across the round faces between the elements and the races (0.4 mm) |
| **Axial Clearance** | The gap along the axis at the sloped faces (0.4 mm) |
| **Element Gap** | The smallest gap between two elements. *Auto*: 0.6 mm (with airsoft balls, room for the cage) |
| **Elements** | The number of elements. *Auto*: the most that fit |
| **Element Diameter** | The elements' diameter. *Auto*: the largest that leaves the races their walls |
| **Chamfer** | The chamfers at the bore and the outside (0.4 mm) |
| **Smallest Wall** | The thinnest wall of a race, an element or the cage (1.2 mm) |
| **Flank Angle** | The slope of the sloped faces from the axis (45 degrees). It is also their overhang when you print with the axis vertical |

The panel shows the result of the values: the pitch diameter, the
elements, the walls and the smallest gap. If the values do not print,
the panel shows an error and MitCad changes nothing by itself. For
example: too many elements for the pitch circle, a wall thinner than
the smallest wall, a clearance below 0.2 mm, an overhang steeper than
45 degrees, a ball that is too small, or airsoft balls that do not fit
the section.

**Place On** puts the bearing where it goes, its axis along the axis or
the normal of what you select (see [Placing a feature](#placing-a-feature)).

**Place On** a shaft or a hole puts the bearing on the shaft or into the
hole. Select the end
edge or the round side face of a shaft, or the rim or the wall of a
hole. On a shaft, MitCad selects the standard size whose bore fits the
shaft; in a hole, the size whose outside diameter fits the hole. The
size fits when its diameter is within the **Fit Clearance** (0.5 mm) of
the shaft or the hole. You can select another size after that. On a
shaft, the **Offset** is the distance from the end of the shaft; in a
hole, it is the depth (with 0, the bearing is flush with the face).
**Flip** measures from the other end. On a side face or a wall, the
end nearer to your click counts. When the shaft or the hole changes,
the bearing follows it.

**Groove Into** cuts the
raceway into a round face of a body instead, for example the bore of a
pulley or a wheel, or the outside of a shaft. That body is then one race.
MitCad makes the other race as a new body, in the same component, and
fills the gap with the elements. **Offset** is the distance along the
face from its end; with 0, the bearing is in the middle of the face.

With **New Component** (the default) the bearing is a component of its
own, named after its size, for example `Bearing 608 (8x22x7)`. With **New
Body** the bodies go into the active component. The result has the
mount frames `bore` (the axis), `face_a` and `face_b` (the two faces)
for joints.

**Print a bearing with 3MF.** In **Send to Slicer**, select the bodies of the
bearing and set **Format** to *3MF*: the slicer
then gets one object in one piece. STL writes one file for each body,
and the slicer must put the parts back together. With airsoft balls,
leave the balls out: you buy them. The **Bill of Materials** shows the balls to
buy, `Airsoft ball 6 mm`, with the number for all the bearings.

The model's definition is in
[reference/printing.md](../../core/model-api/src/reference/printing.md#printable-bearings).

### Shaft splines

**Shaft Spline** (Solid tab, Create group, Machine Elements, after
Bearing) cuts spline teeth into a round face: on a shaft's side it makes
an external spline (the shaft's teeth), in a bore's wall an internal one
(the hub's spaces). A splined shaft and its hub carry torque like a key,
but over all their teeth, and the hub can slide along the shaft.

1. Click the shaft's side face (or the bore's wall). The spline starts at
   the end of the face nearer where you clicked; **Flip** starts it at
   the other end.
2. Select the **Standard**:
   - *ISO 4156 Involute*: set **Module** and **Teeth**, the **Pressure
     Angle** (30°, 37.5° or 45°) and, at 30°, the **Root** (*Flat Root* or
     *Fillet Root*).
   - *DIN 5480 Involute*: set the **Reference Diameter** (the size's first
     number, 25 in `W 25x1.25x18`), the **Module** and the **Teeth**. Only
     one or two tooth counts fit each reference diameter and module; the
     message names them when the count does not fit.
   - *ISO 14 Straight-Sided*: select the **Size** (the number of keys,
     the minor and the major diameter) from the standard's light and
     medium series.
   When you click the face, MitCad fills in **Teeth** (and DIN 5480's
   Reference Diameter) from its diameter, if you have not typed them
   yourself.
3. On a shaft, select the **Fit**: *h* makes the teeth to their basic
   size, *f*, *e* and *d* make them thinner (ISO 286's deviation), so that
   the shaft slides more easily in the hub.
4. Set the **Length** (0: the rest of the face), the **Offset** from the
   end, a **Run-Out** (where the spaces get shallower until they end, as a
   cutter leaves them) and the **Angle** of the first tooth, if you need
   them.

A shaft that is thicker than the spline's major diameter is turned down
to it along the spline; a thinner shaft is refused, because its teeth
would not be whole. A bore that is narrower than the spline's minor
diameter is cut out to it; a wider bore is refused.

**The hub's spline.** Click the bore's wall, then in **Mate With** click
a face of the shaft's spline. The hub's spline takes the shaft's
standard, size and angle, so its spaces fit the shaft's teeth when the
shaft and the bore are on one axis. The hub always has the basic size
(H); give the shaft the fit.

The shaft and the hub are usually two components. Activate the hub's
component and click the shaft's spline where the shaft is placed in the
assembly: the hub's spline then turns its spaces onto the shaft's teeth
where the two are assembled, and follows when you change the shaft's
spline or move either component. If the shaft's spline is suppressed or
fails, or its component is no longer placed where the hub's spline saw
it, the hub's spline shows an error on the timeline that says so.
Deleting the shaft's spline also deletes the hub's spline that mates it,
after asking.

**On a drawing,** a hole callout on a face of the spline writes its
designation, for example `EXT 24z x 2.5m x 30P x f ISO 4156` or `DIN 5480
W 25x1.25x18 h`, and follows it when you change the spline.

The model's definition is in
[reference/holes-machine-elements.md](../../core/model-api/src/reference/holes-machine-elements.md#shaft-splines).

### Shaft grooves

**Shaft Groove** (Solid tab, Create group, Machine Elements, after Shaft
Spline) cuts the groove of a retaining ring or the keyway of a key into a
shaft or a bore. You click the round face, and MitCad takes the sizes
from the standard for its diameter. When you change the shaft, the groove
changes with it.

1. Click the shaft's side face (or the bore's wall), near the end that
   you want to measure from. **Flip** measures from the other end.
2. Select the **Type**:
   - *Retaining Ring*: a ring that keeps a bearing or a wheel in place.
   - *Keyway*: the slot of a parallel key.
   - *Custom Ring Groove*: a ring groove with your own **Width** and
     **Bottom Diameter**, for example for an O-ring.
3. Select the **Standard**. MitCad offers those for the face that you
   clicked:
   - *DIN 471*: retaining rings on shafts.
   - *DIN 472*: retaining rings in bores.
   - *DIN 6799*: E-clips on shafts.
   - *DIN 6885-1*: parallel keys.
   - *ASME B17.1*: square inch keys.
4. Leave the **Size** on *By Diameter*: it shows the size that MitCad
   found, and follows the shaft. A size that you select stays when the
   shaft changes, and MitCad warns you if it is for another diameter.
5. Set the **Offset** from the end of the face. Empty, it is the smallest
   distance that the standard allows for a ring, and 0 for a keyway.
   **Offset To** tells which wall of a ring's groove the offset goes to.
   For a ring that holds a bearing select *Far Side*, and give the
   bearing's width plus the ring's thickness.
6. Click **OK**.

The fields **Width**, **Bottom Diameter** and **Depth** show the
standard's value as *Auto*. Type a value to use your own instead, and
clear the field to go back to the standard's.

If the standard has no size for the diameter, the panel says so and names
the nearest sizes. Change the diameter, select a size, or use *Custom Ring
Groove*. If a later change of the shaft gives it a diameter without a
size, the groove shows the same message on the timeline.

**A keyway** has a **Length** too. On a shaft it is the longest standard
key that fits, one of the standard's lengths, or *Custom*. In a bore it is
the whole face. **Ends** makes the ends *Round* (for a key of form A) or
*Square* (form B), and **Angle** turns the keyway about the shaft. **Fit**
sets the tolerance of the width on a drawing; the model does not change.

**The hub's keyway.** Click the bore's wall, select *Keyway*, then in
**Mate With** click a face of the shaft's keyway. The hub's keyway takes
the shaft's standard, size and direction, so that the key fits both. The
shaft can be another component: activate the hub's component and click the
keyway where the shaft is placed in the assembly.

**The ring or the key.** A ring or a key from a library that is made for
these grooves goes into the groove with one click: insert it with **Insert
from Library** and click any face of the groove in **Place Component**. The
component takes its size, and a key its length, from the groove, and
follows it when you change the shaft. A component made for another standard
is refused.

**On a drawing,** a hole callout on a face of the groove writes its
standard and size, and below them its width and its bottom diameter or its
depth with their tolerances, for example `DIN 471 - 25` and `1.3 H13 ×
Ø23.9 h12`.

The model's definition is in
[reference/holes-machine-elements.md](../../core/model-api/src/reference/holes-machine-elements.md#shaft-grooves).

### Boundary Fill

**Boundary Fill** (*Solid › Create*, also *Surface › Modify* after
Thicken) makes solids of the spaces that solids, surfaces and planes
close off together. Use it to turn overlapping surfaces into a solid in
one step, without trimming and stitching them first.

- *Tools*: solids, surface bodies and planes (origin planes and
  construction planes), picked in the view or in the browser. Surfaces
  may overlap and run past each other; they need no trimming. A plane is
  unbounded: MitCad cuts it to the space the other tools take up.
- *Cells*: the closed regions to fill. As soon as the tools close off
  regions, a dot shows inside each region in the view. Click a dot to add
  its region, click it again to take it out. The field lists the regions
  by number, for example `1, 3`. When the tools close off exactly one
  region, MitCad takes it at once, so you need no click.
- *Operation* and *Objects*: as for an extrusion (see below).
- *Remove Tools*: takes the tool bodies out of the design.

The preview shows every closed region see-through and the result of the
operation. When you edit a Boundary Fill, its panel opens with its cells
picked.

With surfaces or planes among the tools, a cell is a closed region: a
part of space that the faces of the tools close off all round. Faces
that close nothing off, such as the parts of surfaces that run past the
region, are left out. If a cell is not closed off, the feature fails with
a message that says so. The message names no faces: move the pointer
over the message to see where the region is open (where the surfaces
end). Extend a surface there, or add a surface or a plane across the
gap.

With solids only, the tool bodies divide space into cells. Each cell
lies inside some of the tools and outside the others. Examples of a cell
are the space that two bodies share where they overlap, and the part of
one body that another body does not reach. When the tools cut the space
of a cell apart, the cell is several separate pieces. MitCad fills the
whole cell. A dot of the panel picks the cell that holds it.

The operations of Boundary Fill are:

- **New Body** makes a body of each cell, or puts the bodies in a new
  component.
- **Join**, **Cut** and **Intersect** use the cells together as one tool
  on the bodies you select. When you select no bodies, the operation
  applies to all bodies, but a new Join or Intersect leaves hidden bodies
  out. This is the same as an extrusion. For example,
  cut the space that two bodies share out of a third body, or add that
  space to one body.

**Remove tools** takes the tool bodies out of the design. Otherwise the
tool bodies stay as they were.

The faces of the cells keep the names of the tool faces they lie on.
Thus fillets, sketches and other features on the faces of a cell follow
when the tools change.

The definition keeps a point inside each cell. If a point lies outside
every tool, the feature fails with a message that says so. If a point
lies on the surface of a tool, the feature also fails with a message that
says so. Two points in one cell fill that cell once.

Scripts, `mitcad-cli run` and MCP make the feature through the model's
commands too
([reference/sweeps-surfaces.md](../../core/model-api/src/reference/sweeps-surfaces.md#boundary_fill)), and
the `.solidcraft` import makes it. You edit, suppress and undo it in the
timeline like any feature.

### Bounding Solid

A **Bounding Solid** is a new body: the box around bodies. The box
stands off the bodies by a margin on every side. Uses are stock sizes,
packaging, clearance envelopes, and a cut that must clear a whole body.

Name the bodies and the margin. If you name no bodies, the box holds
every body of the component at that point of the timeline. A margin of
zero gives the bodies' own box. A negative margin makes the box smaller.
The box is square to the axes of the component. The box holds the exact
shapes of the bodies, round faces included.

A Bounding Solid is a feature like any other. If you change a dimension
of a body in the box, or the margin, the box follows. The bodies
themselves stay as they are. The faces of the box have the names of a
box's faces: bottom, top and four sides. Thus later features keep their
references when the box grows or becomes smaller.

Note: Bounding Solid has no panel yet. You make it through the model's
commands: scripts, `mitcad-cli run` or MCP
([`bounding_solid`](../../core/model-api/src/reference/solid-features.md#bounding_solid)).
The `.solidcraft` import also makes it.

### Envelope

An **Envelope** is a new body: a light outer skin of bodies. Use it as a
placeholder in a layout: a machine of many parts becomes one body of
flat faces in the shape of its outside, not a box.

The **detail size** says what the skin keeps. Gaps, holes and features
smaller than it are closed over. Openings larger than it stay open, for
example a tunnel through a machine where the product goes, or the space
under a table. Spaces that are closed in on every side are filled. If
you give no detail size, MitCad uses 1 % of the diagonal of the bodies,
but at least 5 mm.

Name what the envelope wraps:

- nothing: every body of the component at that point of the timeline,
  with the bodies of the components that are placed in it;
- an occurrence: the bodies of its component (also of a linked design),
  with the components placed in it, where the occurrence puts them;
- bodies: only these bodies (of the component or of the occurrence's
  component).

The skin is made of flat faces that are square to the axes of the
component. It is outside the bodies, at most about half the detail size
from them. Slanted and round faces become steps. The new body has the
appearance of the first body of the source that has one, and its name is
the name of the feature (Envelope1). The bodies query marks it as an
envelope.

An Envelope is a feature like any other. If you change the bodies, the
occurrence or the detail size, the envelope follows. The bodies
themselves stay as they are.

To make an Envelope, choose **Envelope** in the SOLID tab's CREATE menu,
after Mirror. In **Source**, pick a component in the browser, or pick
bodies of one occurrence. If you pick nothing, the envelope wraps the
active component with the components placed in it. Leave **Automatic
Detail Size** on for the automatic size, or turn it off and type a
**Detail Size**. The view shows the envelope as you change the inputs.
Click **OK**. To change an envelope, double-click it in the timeline: the
same panel opens. Scripts, `mitcad-cli run` and MCP make it too
([`envelope`](../../core/model-api/src/reference/solid-features.md#envelope)). To show a
linked design by its envelope, use **Show as Envelope…** in the browser
([Components](components-and-assemblies.md#components)).

Set **Shape** to **Box** for a block around the source instead of a
skin, for example the stock of a mold insert. The box is the smallest
one that holds the bodies, touching their outermost points, with its
faces square to the component's axes. To turn it, pick a plane, a flat
face or a coordinate system in **Orientation**: the box is then square
to that plane and its axes. **Offset** makes the box larger on every
side (a negative offset makes it smaller); turn on **Offset per Side**
to give each of the six sides its own offset, along the box's own axes.
**Round To** rounds each size of the box up to a multiple of it, for
example 10 mm, growing it equally on both sides; 0 mm leaves the sizes
as they are. The box's sizes are shown in the feature's information,
and the box follows the bodies when they change.

With **Box**, **Source** also takes faces, edges and vertices of bodies,
sketch curves, sketch points and construction points, alone or together
with bodies. All of them must be in one occurrence. The box then holds
exactly what you picked: for example only the faces of a pocket, to make
a block as large as the pocket. In the view a click picks the face, edge or
vertex under the pointer; to add a whole body, pick it in the browser. A
flat face, a straight edge or a single point has no size in one direction
or more. MitCad then asks you to give that side an offset: one point with
an **Offset** of 5 mm gives a cube of 10 mm. If you change **Shape** to
**Wrap**, remove the faces, edges and points first, because Wrap takes
only a component or bodies. Scripts make the box with
`"shape": "box"` ([Box shape](../../core/model-api/src/reference/solid-features.md#envelopes-box-shape)).

If you copy a component that has an Envelope of an occurrence in it, the
copy's Envelope wraps the copy's occurrence. If you move an occurrence to
another component (Move to…), an Envelope of it follows. MitCad does not
move an occurrence out of the component that has its Envelope.

### Form

A **Form** is a smooth, rounded body that you shape by moving the points
of a coarse box of faces round it, the **cage**. The surface follows the
cage smoothly, as if the cage were pulled tight round a soft shape. Use it
for organic shapes: handles, grips, shells and covers. The result is a
real solid (or a surface when the cage is open), so fillets, holes,
booleans, shells and export to STEP work on it as on any other body.

To make a Form, choose **Form** in the Solid tab's Create menu, after
Envelope. In **Start From**, choose what the cage starts as:

- **Box**: a box of Length, Width and Height;
- **Cylinder**: of Diameter and Height, **Around** faces round it;
- **Sphere**: of Diameter;
- **Plane**: a flat sheet of Length and Width, a surface body;
- **Face**: a planar face of a body: its outline is the cage. With a
  **Thickness** of 0 the Form is a surface on the face; with more it is a
  solid standing on the face.

**Divisions** is how many cage faces there are along each side (a
cylinder's rows): more faces give more places to shape, fewer give a
smoother shape. **Center X**, **Y** and **Z** place it. **Symmetry** X, Y
or Z makes the Form mirror itself about a plane through its center: what
you do on one side is done on the other. **Operation** is **New Body**,
**Join**, **Cut**, **Intersect** or **New Component**, as for other
bodies: for Join, Cut and Intersect, click **Objects** and pick the bodies
it works on (none picked: every body; a new Join or Intersect leaves
hidden bodies out). The preview of a Join, Cut or
Intersect shows those bodies changed. A Form whose cage is open (a Plane,
a Face of Thickness 0) is a surface and can only be a new body. Click
**OK**.

To change a Form, double-click it in the timeline or in the browser, or
right-click one of its faces and choose **Edit**: the **Edit Form**
panel opens and the cage is drawn over the view. Creased edges are drawn
thicker, the edges behind the shape dashed.

1. Choose the edit in **Edit**: Transform (the one the panel opens on),
   Move, Rotate, Scale, Extrude Faces, Slide Edge, Insert Edge Loop, Delete
   Edge Loop, Crease, Uncrease, Delete Faces, Symmetry, Fill Hole or Bridge. For
   Transform, Move, Rotate, Scale, Crease and Uncrease, **Select** says
   whether a click picks faces, edges or vertices.
2. Click the cage in the view to pick. Ctrl+click or Shift+click adds to
   the picks or takes one out. The panel says what is picked; **Clear**
   empties it. While **Select** is **Vertices**, you can also drag a
   vertex straight away: press on it and move the mouse; it moves in the
   plane through it that faces you, and where you let go it stays. Each
   drag is one step that Undo (and **Undo Last Edit**) takes back.
   To pick several at once:
   - drag a box, starting beside the faces, edges or vertices that **Select**
     names. From left to right it picks what lies in it whole, from right to
     left also what it touches. It replaces the picks. Hold Shift or Ctrl
     (Cmd on macOS) to add what it catches, or take out what was picked. Esc
     ends the drag;
   - double-click an edge to pick its edge loop. The loop runs on both ways
     until it closes, reaches the end of an open cage, or comes to a point
     where not exactly four edges meet. With Shift or Ctrl the loop is added,
     or taken out;
   - pick one face and double-click the face beside it with Shift: the strip
     of faces that runs through both is picked.

   Insert Edge Loop, Delete Edge Loop and Fill Hole take one edge, so there a
   double-click picks only that edge.
3. Give the values, or drag the handles in the view:
   - **Transform**: move, turn and scale the picks, with all the
     handles at once at the middle of the picks, as Move/Copy's Free Move
     shows them: an arrow along each axis (X, Y and Z Distance), a ring
     about each axis (X, Y and Z Angle), and a small square between each
     two arrows, in the color of the third axis, that moves the picks in
     its plane (both distances at once). A square is not shown while you
     look at its plane edge-on. A square knob at the end of a line, on the
     other side of the middle from each arrow, makes the picks larger or
     smaller along that axis (**X Scale**, **Y Scale** and **Z Scale**, 1
     for no change). It is not shown along an axis on which the picks are
     flat, such as Z on a level top face, because there is nothing to scale.
     **Letting go of a handle makes the edit**, as one step, without a click
     on Apply; the values then start again from 0 and 1. The preview shows
     the edit while you drag. To combine a scale, turns and a move in one
     step, type the values and click **Apply**. The picks are scaled about
     their middle first, then turn about it (about X, then Y, then Z) and
     then move;
   - **Move**: X, Y and Z Distance, an arrow for each axis;
   - **Rotate**: the **Axis** through the middle of the picks and the
     **Angle**, a ring;
   - **Scale**: the **Scale Factor**, 1 for no change;
   - **Extrude Faces**: the **Distance** the picked faces go out, with
     new faces round their sides; a negative distance goes inwards. It
     starts at 0, where Apply changes nothing;
   - **Slide Edge**: pick an edge, or a loop by a double-click, and drag the
     arrow or type **Slide**: 0.5 is half way to the next edges, a negative
     value goes to the other side. Each point follows its own edge of the
     cage, so a loop on a curved shape follows the shape, and the cage keeps
     its faces and creases. The slide stops at 0.99, short of the next edge.
     When the picked edges branch, do not meet or have no single edge to
     follow, or **Slide** is out of range, the panel shows an error that says
     why, and **Apply** is off until you change the picks or the value;
   - **Insert Edge Loop**: pick one edge; a new loop of edges runs across
     it at **Position** (0.5: the middle), round the shape until it
     closes;
   - **Delete Edge Loop**: pick one edge of the loop to take away;
   - **Crease**: the picked edges stay sharp, picked vertices stay
     pointed. **Type** **Sharp** keeps them sharp for good;
     **Semi-Sharp** rounds them a little, by **Sharpness** (2 by
     default: the higher, the sharper; a fraction such as 1.5 is fine).
     **Uncrease** makes them smooth again;
   - **Delete Faces**: the picked faces go; the cage opens there and the
     Form becomes a surface;
   - **Symmetry**: the **Plane** X, Y or Z through the middle of the cage,
     or **Picked Plane**: then pick an origin plane, a construction plane
     or a planar face (in the view or in the browser) as the **Mirror
     Plane**. The half on the plane's positive side (the side a face
     looks to) is kept and mirrored to the other side. The cage must have
     edges on the plane: insert an edge loop there first if it has not.
     **None** makes both halves free again.
4. The view shows the new cage and the outline of the new surface. Click
   **Apply** (or press Enter); after dragging a handle of Transform you do
   not need to, because the edit is made when you let go. Each Apply, and
   each such drag, is one step that Undo takes back. The panel stays open for
   the next edit.

When the smooth body and the lines over it make the picture busy, choose
**Box** in **Display**: the Form's body is not drawn while you edit, the
cage is drawn with shaded faces, and the preview shows the new cage
alone. Picking, the handles and dragging vertices work as before.
**Smooth** (the default) shows the body again. Press Tab to change between
the two while the 3D view has the keyboard (click in the view first if you
just typed in a field, where Tab goes to the next field). Display only
changes what you see: it is not saved in the design, is no step for Undo,
and changes no light bulb. When the panel closes the body is drawn smooth
again, and
the next Edit Form starts with the Display you chose last.

Click **Close** (or press Esc) when you are done: the edits stay. **Undo
Last Edit** and **Undo All Edits** in the panel take back the edits you
made in it. The features after the Form follow every edit.

A Form body imported from an `.f3d` file comes in as the faces the file
stores, with its control cage kept beside it. Right-click such a body (or
one of its faces, or its row in the browser) and choose **Open Cage as
Form**: MitCad adds a Form with that cage, where the body is, and opens
Edit Form on it. The imported body stays as it is; hide or delete it once
the Form is as you want it. A cage that a Form cannot take (a rational
surface, control points beside the vertices, uneven spacing) is refused
with the reason, and nothing changes.

Scripts, `mitcad-cli run` and MCP make and change Forms with the `form.*`
commands ([Form](../../core/model-api/src/reference/sweeps-surfaces.md#form)).

### Convert Mesh

**Convert Mesh** changes a mesh body from an STL or OBJ file into a solid
that every feature can use: you can fillet it, cut it, shell it or join
other bodies to it. Use it to change a printed part that you downloaded
as an STL file. It is in the Convert group of the Mesh tab, and in the
Mesh menu of the Solid tab's Modify group. A mesh body's context menu (in
the view and in the browser) also has Convert Mesh at its top.

Pick the mesh body in the view or in the browser, select the **Type**,
and click OK.

- **Faceted Solid** (the default) works with every closed mesh. Each
  triangle, or each group of neighboring triangles that lie in one
  plane, becomes a flat face of a new solid body. The mesh body stays in
  the design but is hidden. Show it again with its light bulb.
  - **Weld Tolerance** (0.01 mm by default): corners closer together
    than this become one corner. This closes the small gaps that some
    files have between their triangles. A mesh that is already closed
    stays closed: where joining close corners would open it or join
    parts of its surface, MitCad only removes edges shorter than the weld
    tolerance, and only where the mesh stays closed. No corner moves
    further than the weld tolerance.
  - **Merge Angle** (0.5° by default): two neighboring triangles become
    one flat face when the angle between them is less than this, and
    their corners lie within the weld tolerance of one plane.
  - The mesh must be closed: every edge must be on exactly two
    triangles. Otherwise MitCad refuses it. The panel says that the mesh
    is open (it has holes: edges of one triangle only) or not manifold
    (edges of more than two triangles), with how many such edges it has.
    For an open mesh it names the next step: **Repair Mesh** with **Fill
    Holes** closes holes up to its **Largest Hole** across, and the
    repair then says how wide the widest hole it left open is. Or try a
    larger weld tolerance.
    For a mesh that is not manifold, try a smaller weld tolerance: a
    large one can join parts of the surface that lie close together.
  - Some faults that STL files often have are repaired on the way:
    triangles that are in the file twice, a wall of no thickness between
    two parts that touch (the parts become one solid), and very thin
    triangles that are thinner than the weld tolerance.
  - A hollow part converts: a closed shell inside another becomes a
    cavity in the solid. Shells that pass through each other are refused.
  - If the new solid is not valid, the panel says what is wrong with it,
    for example that the boundary of a face crosses itself.
  - If the flat faces do not make a closed solid, the panel says how
    many parts were left out and why, for example that the solid is open
    or that an edge could not be built.
  - A mesh whose surface turns over onto its other side (a surface with
    one side only) is refused, and the panel says across how many edges.
    Use **Repair Mesh** with **Fill Holes** on it first.
  - The mesh can have at most 500 000 triangles; above that the panel
    says how many it has. A typical printed part has a few hundred
    thousand triangles or fewer.
  - Round surfaces stay facets: a cylinder of 64 facets becomes 64 flat
    faces.
- **Analytic** works only with a mesh of one profile extruded straight,
  such as a plate, a bracket, a bar or a profile with holes. It changes
  the mesh body itself into a solid with flat and round faces: a hole or
  a rod with 12 or more corners on one circle becomes one round face, and
  so does a rounded corner of the outline or the round end of a slot
  (three or more facets in a row on one circle). A rounded rectangle
  becomes 4 flat and 4 round side faces.
  - The **Tolerance** (0.000001 to 1 mm) is the largest distance that
    the new faces can lie from the triangles. A hole, a rod or a rounded
    corner becomes round when each of its facets lies within the
    tolerance of the circle; otherwise it stays flat facets. Straight runs
    of corners become one flat face.
  - The mesh must be closed, every triangle must face out, and it can
    have at most 50 000 triangles. MitCad refuses a mesh that is not one
    profile extruded straight (a tapered, twisted or stepped body, a
    sphere, a freeform scan) and converts nothing.
  - The body keeps its name and its color, and it stays where it was. If
    you suppress or delete the feature, the mesh body comes back.
  - The new faces have names like the faces of an extrusion: by the
    edges of the section in turn
    ([reference/import-export.md](../../core/model-api/src/reference/import-export.md#convert-mesh-mesh_convert)).

**Insert Mesh** can convert the mesh at once: select **Convert to
solid** in its dialog. It uses Faceted Solid with the weld tolerance and
the merge angle that you type there; MitCad remembers the choice. The
import and the conversion are one undo step. If MitCad refuses the
conversion, the mesh body stays as it came in, and the status line says
why.

Scripts, `mitcad-cli run` and MCP make the same feature
([`mesh_convert`](../../core/model-api/src/reference/import-export.md#convert-mesh-mesh_convert)), for
example `{"type": "mesh_convert", "body": "F3.b0", "mode": "faceted",
"tolerance": 0.01}`. The `.solidcraft` import makes analytic ones.

### Mesh tools for reverse engineering

A scanned part, or a mesh downloaded as an STL, OBJ or 3MF file, can be
the start of a new design: cut it into sketches to draw over, clean it,
split it into its flat and round regions and put surfaces on them. The
tools are on the **Mesh** tab, each a button: **Insert** has Insert Mesh;
**Repair** has Repair Mesh, Decimate Mesh, Smooth Mesh and Remove Region;
**Modify** has Combine Meshes, Offset Mesh, Align Mesh, Plane Cut and
Segment Mesh; **Convert** has Convert Mesh, Fit Surface and Mesh Section.
The Solid tab has them too, in the **Mesh** menu of its Modify group,
Convert Mesh first. Each starts with the mesh body, picked in the view or
in the browser.

Repair Mesh, Decimate Mesh, Remove Region, Segment Mesh and Fit Surface
are features in the timeline, as Convert Mesh is. Each makes new bodies
and leaves the mesh body as it was; the mesh body is hidden (show it
again with its light bulb), and if you delete the feature you are where
you were. What the feature did is shown with it in the timeline, for
example "Removed 48 triangles; filled 1 hole".

- **Mesh Section** cuts the mesh by planes into new sketches: pick a
  plane (an origin or construction plane, or a flat face). The section
  becomes lines, arcs and circles, each within the **Tolerance** (0.05
  mm) of the cut. **Extent** says where the sections go:
  - **Whole Mesh** (the default) spreads them from the mesh's bottom to
    its top along the plane's normal: the plane gives only the
    direction and need not cut the mesh, so you need not move the mesh
    onto it. **Sections** (10) sets how many; the mesh's height is split
    into that many equal steps and a section goes through the middle of
    each, so the lowest and highest lie half a step inside the mesh.
  - **From Plane** puts the first section on the plane itself, which
    must cut the mesh. With **Sections** above 1 you get that many
    sketches, **Spacing** apart, on parallel planes, placed by hand.

  Either way you get a stack of profiles to loft or to measure. The
  curves belong to the sketch: they do not change when the mesh does.
  Draw over them, constrain them, extrude them.
- **Repair Mesh** makes a clean copy: corners closer than the **Weld
  Tolerance** (0.01 mm) become one, triangles without area or lying on
  another go, edges of more than two triangles are made ordinary, every
  triangle is turned to face the same way as its neighbors (out of a
  closed mesh), and with **Fill Holes** each hole up to **Largest Hole**
  across (10 mm) is closed with new triangles; a triangle standing alone
  (none of its edges on another triangle) is then removed, as it encloses
  nothing, and so is a flat closed piece with nothing inside. A mesh that
  is closed stays closed, also where its walls are thinner than the **Weld
  Tolerance**. Where a surface turns over
  onto its other side (a surface with one side only, which no solid can
  have), the triangles along that line are removed, so that the rest can
  face one way; turn on **Fill Holes** to close the gap they leave. The
  timeline says in words what was fixed, or that the mesh needed no
  repair. A warning that remains shows in the feature's tooltip in the
  timeline and the browser. It also says what was left open: how many
  holes were larger than **Largest Hole** and how wide the widest of them
  is (a **Largest Hole** of at least that closes them), holes too small to
  fill at the **Weld Tolerance** (a smaller tolerance fills them), and how
  many edges are still on one triangle only. A repaired mesh stays free of
  edges shared by more than two triangles when **Convert Mesh** welds it
  again at the same tolerance. If the conversion still refuses it, its
  message says why: most often the holes left open.
- **Decimate Mesh** makes a lighter copy: **Keep (%)** of the triangles
  (50 % by default), or as few as stay within a **Tolerance** of the
  mesh. The outline, the rims of holes and every edge sharper than the
  **Sharp Edge Angle** (30°) stay where they are. The feature keeps the
  **Keep (%)** you entered: editing it from the Timeline shows that share
  again, and the triangle count follows the mesh as the feature finds it.
  A Decimate saved by an earlier version with only a triangle count shows
  the share that count is of the mesh, and keeps the count as it was
  saved until you change the share or the mesh body.
- **Remove Region** deletes triangles. With **Lasso**, click round them
  in the view: three clicks or more make the lasso, the preview shows the
  mesh without them, and Backspace takes the last click back. Only the
  triangles that face you go, unless you select **Through**. With
  **Brush**, click on the mesh: the triangles within the **Brush Radius**
  of each click go. With **Triangles**, click each triangle to remove:
  its edges are outlined and the preview shows the mesh without it.
  Backspace drops the last one; to drop another, hold Ctrl (Cmd on a
  Mac) to see the mesh as it is and click the triangle again. Press
  Delete (or OK) to remove the picked triangles in one step that Undo
  takes back. Select **Fill Hole** to close the hole with new
  triangles.
- **Segment Mesh** splits the mesh into regions by its curvature: where
  neighboring triangles turn by more than the **Angle** (20°) a new
  region starts. A region within the **Tolerance** (0.05 mm) of a plane
  is a plane, of a cylinder a cylinder, and the rest free-form regions.
  Each region is a mesh body of its own that you can select, hide or
  color.
- **Fit Surface** puts a surface on a region (pick a body that Segment
  Mesh made): a plane, a cylinder, a cone, a sphere or a B-spline surface.
  **Auto** takes the simplest one within the **Tolerance**. The result is
  a surface body to build on: extend it, trim it, thicken it or use its
  face as a sketch plane. The timeline says what was fitted and how close
  the mesh lies to it, for example "Fitted a cylinder of radius 10.002
  mm; the mesh lies within 0.012 mm of it".

Scripts, `mitcad-cli run` and MCP use the same features and the
`mesh_section` command
([reference/import-export.md](../../core/model-api/src/reference/import-export.md#mesh-tools-for-reverse-engineering)).

### Mesh tools: Smooth, Combine, Offset, Align and Plane Cut

Five more tools on the **Mesh** tab (Smooth Mesh in its Repair group, the
others in its Modify group) and in the Solid tab's **Mesh** menu change a
mesh's shape: they
smooth a scan, put meshes together, make walls of them, line one up with
another and cut them in two. Like the tools above, each is a feature in
the timeline that makes new mesh bodies and hides the mesh bodies it
started from; the timeline says what it did. When a mesh is one a tool
cannot work on (it has holes, or its triangles cross each other), the
tool says so, and moving the pointer over the message shows where: a box
round each hole, a point where triangles cross. **Repair Mesh** closes
holes.

- **Smooth Mesh** takes the noise out of a scan. Each of the **Passes**
  (5) moves every corner of the mesh part of the way (**Amount**, 0.5)
  towards its neighbors and a little back, so the shape does not shrink.
  With **Keep Sharp Edges**, edges sharper than the **Sharp Edge Angle**
  (30°) stay sharp: corners on them only slide along them, and the
  corners of a box stay where they are. With **Keep Volume**, a closed
  mesh keeps the volume it encloses. Set **Region** to **Brush** and
  click on the mesh to smooth only the triangles near your clicks.
- **Combine Meshes** joins, cuts or intersects closed meshes: pick the
  **Target Mesh**, then one or more **Tool Meshes**, and the
  **Operation**. The result is a new closed mesh; the timeline gives its
  volume. **Merge** puts the meshes into one body as they are, without
  cutting where they overlap, and also works on open meshes.
- **Offset Mesh** moves the surface of a mesh: with **Offset Surface**
  every face moves the **Distance** (1 mm) **Outward** or **Inward**
  (sharp corners stay sharp), or **Both Ways**, which gives a closed wall
  round the old surface. The timeline says how far the new surface lies
  from the mesh. With **Shell** the mesh becomes a closed wall of the
  **Thickness** (2 mm), inside, outside or on both sides of the surface;
  set **Openings** to **Brush** and click where the wall is to be open,
  for example the top of a box. Where the moved surface would turn over
  (inward, beside a sharp edge whose triangles are narrower than the
  distance, as on a scan), the offset or the shell's inner side of a
  closed mesh is trimmed there: it comes out as the surface at the
  distance from the mesh, its sharp edges sharp, and the timeline says
  it was trimmed. A distance the part cannot take is refused, with the
  places: where the part is thinner than twice the distance the surface
  moves inward (a Shell's whole thickness inside, half of it Both Ways),
  or a hole narrower than twice the distance it moves outward, so that
  the offset would split apart, close the hole or vanish. On an open mesh,
  a distance at which the moved triangles turn over is refused, with
  the places where they would.
- **Align Mesh** moves a mesh onto another body (a mesh, a solid or a
  surface body), for example a scan onto its design. Under **Point
  Pairs**, click a point on the mesh, then the point where it belongs on
  the **Target**, three times or more; Backspace takes the last click
  back. **Best Fit** then moves the mesh until it lies as close to the
  target as it can; with best fit alone, the mesh should already lie
  near the target. The timeline says how far the mesh moved and turned,
  and how far it still lies from the target at most and on average.
- **Plane Cut** cuts a mesh by a **Plane** (an origin or construction
  plane, or a flat face) into the piece above it and the piece below.
  **Keep** both or one of them. With **Cap the Cut** each piece is closed
  where it was cut, holes and all, so that a closed mesh gives two closed
  meshes; the timeline gives their volumes.

The same features are in scripts, `mitcad-cli run` and MCP
([reference/import-export.md](../../core/model-api/src/reference/import-export.md#mesh-tools-for-reverse-engineering)).

### Sheet metal

The Sheet Parts tab holds the commands for sheet metal bodies: Face, Flange,
Hem, Bend, Fold, corners, cuts, reliefs, Unfold, Refold and the Flat Pattern
([app/COMMANDS.md](../../app/COMMANDS-2.md#sheet-metal)). This section
describes the sheet rules, the Flat Pattern exports, and the options of
Face, Flange, Hem, Bend, Corner Relief, Sheet Cut, Perforate, Bead and Punch.

**Face** makes sheet metal from closed sketch profiles. **Operation** is
**New Body** (a sheet of its own, the default) or **Join**: the face is
added to the sheet you pick in **Target Sheet** (click the sheet or one of
its faces there; that click never adds the face's outline to the
profiles), with that sheet's rules. Profiles drawn in the plane of one of
the sheet's flat faces, for example two tabs beside its edge, become part
of that face in one feature, and its flat pattern includes them. With
**Bend Edges**, a face drawn on or near an edge of the target sheet at an
angle to it (an upright face on the sheet's edge) is joined to that edge
by a bend of the rules' radius: the sheet and the face are cut back to
where the bend starts and ends, and their planes stay where you drew
them. A face narrower than the sheet's edge (a tab) bends only along its
own width, and the sheet gets the rules' **Bend Relief** beside each end
of the bend that stops inside the edge; a face wider than the edge bends
along the whole edge and is cut back beside the bend by the relief's
depth. A face drawn in several separate parts (two tabs, or tabs on
different edges) makes one bend for each part in one feature; each part
must lie along exactly one edge of the sheet.
**Thickness Side** puts the material on the rules' side of the sketch
plane (Default), on the other side (Flipped) or half on each side
(Symmetric).

**Edit Sheet Rules** edits the thickness, the bend radius, the allowance
(a K-factor, a bend table or an equation: [Unfold
methods](make.md#unfold-methods-k-factor-bend-table-or-equation)) and the reliefs. Open it from the context menu of a sheet metal body, or
double-click the rules row under the sheet metal body in the browser. Every
sheet that uses those rules follows the change. **Bend Relief** supplies
the default at ends of flanges, bends and folds that stop inside the sheet.
**Corner Relief** and **Corner Relief Width** set the relief at a corner
where two bends meet. A Flange uses it at its own corners: where it meets
a flange on the next edge, and between the edges of a flange on several
edges. The Corner Relief command uses it too, unless you set another
relief in its panel. The walls of a flange on several edges still meet by
the flange's miters and corner gaps.

**Manufacturing limits**, at the end of the panel, tell [Manufacturing
Check](modify-features.md#manufacturing-check) what your shop can cut and
bend: **Hole to Bend** (2 times the thickness unless you change it),
**Hole to Edge** (1.5), **Smallest Hole** (1) and **Smallest Web** (1),
each a multiple of the thickness or a length of its own, and the machines'
**Largest Blank Width**, **Largest Blank Length** and **Longest Bend**,
which are not checked while they are empty. They change no shape.

**Sheet rules of your own.** **Tools › Libraries › Sheet Rules Library…**
keeps sheet rules for every design. The window lists them by place, and in
each place by **Category**: *This design*, *This project* (in the project's
folder), *My library* (on this computer) and *Built-in* (common thicknesses
of steel, stainless steel and aluminum). **New…** asks for the place and
opens a form with every value of sheet rules, the bend table included, and
an optional category and material. **Edit…**, **Rename…** and **Delete**
change the rules of My library and This project. Built-in rules are locked:
**Duplicate** makes a copy you can edit.

To use library rules, choose them in **Rules** of Face, Contour Flange,
Contour Roll, Lofted Flange, Bump Bending or Convert to Sheet Metal, where
they are listed under their place after the design's own. In **Sheet
Rules**, choose them in **Start From** and change what you need. Rules for
the sheet's material come first in their place; choosing rules never
changes the material.

To save a design's rules, right-click the rules row under the sheet metal
body in the browser and choose **Copy to › My library** or **This project**
(**Copy to My Library** when the design is in no project), or select the
rules under This design in the window and use **Copy to ▾**.
The library gets the values the rules have now; parameters stay in the
design.

A design keeps a full copy of the rules it uses, so it opens the same on a
computer without the library, and a change in the library never changes it
by itself. When the library's rules are newer, Edit Sheet Rules and the
window offer the change: **Use the Changes**, or **Keep This Design's
Settings**, after which that version is not offered again. The window also
lists every rule with a newer version, with **Update**, **Update All** and
**Keep These**. An update is one undo step and changes every sheet that uses
the rules. Changing a value in Edit Sheet Rules, or **Detach from Library**
in the rules row's menu or the window, ends the link; the values stay and no
change is offered.

**Export…** writes the selected rules, or all of a category or place, to a
file, and **Import…** reads one. When the place has some of them with other
values, MitCad asks once: **Keep Existing**, **Replace** or **Keep Both**.
The rules of a standard box belong to the box and are not kept in a library.

At a flange corner the two bends run up to each other's tangent line on the
face, where they start, and the relief is measured from the inner corner
where those two lines meet:

- **Tear** cuts nothing more. The two bends meet at that corner and part
  toward their walls.
- **Rectangular** ends each bend the width short of the other's tangent line,
  and cuts a square of the width from the corner of the face.
- **Round** cuts a circle of the width centered on that corner, from the
  face's corner and the end of each bend beside it.

So the three types give three different corners at any width. When you
change the rule, the corners follow. On a flange on several edges, a
very large corner gap ends a bend where its wall ends, short of the
corner.

Some corners keep their own shape:

- A flange with a relief of its own keeps its corners as they are.
- A Corner Relief on a corner replaces the rule's relief there. It
  centers its shape where the two bends' center lines cross, and the
  bends of a flange on several edges end short of each other there, as
  they did before.
- An inside corner of the face, where the bends run past each other, gets
  no corner relief.
- A design saved by an earlier MitCad, which did not cut this relief at
  flange corners, keeps its corners until you edit its sheet rules.
- Imported designs keep the corners of the file.

**Export Flat Pattern** writes the Flat Pattern of the selected sheet to
a DXF file. The file has the cut contours and the bend lines of the
sheet, in the design's length unit or in the unit you choose as the file
type ([The unit of a DXF file](import-and-export.md#the-unit-of-a-dxf-file)). In a saved
design it suggests the design's file name followed by the body's name,
such as ABC-0003 - Bracket.dxf. A body named as the design gives the
name once: Bracket.dxf for a body Bracket in Bracket.mitcad. A design
that is not saved yet suggests the body's name.

**Export Bend Table…** in Sheet Parts › Modify or Laser › Export writes the
selected sheet's bends to CSV or JSON. The rows use the Flat Pattern's
viewing side and coordinates. Each row gives the bend angle, direction,
inside radius, K-factor, allowance, and the start and end of its center line.
A cut-out that splits a bend gives a row for each segment. The file uses
millimeters and degrees. The rows come in the sheet's bend order, and the
last column, *order*, is the bend's number in it.

**Send to JLCCNC Sheet Metal…** in Sheet Parts › Modify packs the selected
sheets with their Flat Patterns for an online quote ([Sending parts to a
machining service](make.md#sending-parts-to-a-machining-service)).

**Bend Order** in Sheet Parts › Modify numbers the bends of a sheet in the
order a press brake makes them. Until you change it, the order is
automatic: the bend farthest out from the middle of the flat blank comes
first and the order runs inward; of two bends as far out, the one with the
shorter bend line comes first. To change it, pick faces of the bends in
the order you want: they take the numbers from *First Number* on (1
unless you change it), and the other bends keep their order around them.
To move one bend, pick it alone and type its new number in *First
Number*. The panel's *Order* line shows the numbers as they are now.
*Automatic Order* gives the sheet's bends their automatic order again.
With the Flat Pattern shown in the view (Show Flat Pattern), Bend Order
draws each bend line with a dot that carries its number: the number OK
gives it, so the numbers change as you pick. Click the dots in the order
you want; a picked bend's dot is filled, and a second click takes the
bend out again.
The order is kept with the sheet's Flat Pattern (a Flat Pattern is added
when the sheet has none) and saved with the design; Undo takes a change
back. When you delete a bend later, the other bends keep their order and
the numbers close up; a bend you add later gets the next number. Only the
bends with a bend line on the Flat Pattern are numbered. The order
changes neither the Flat Pattern nor its DXF file. Export Bend Table
lists the bends in this order, and a drawing's Flat Pattern view puts
each bend's number on its bend note and can show a **Bend Table** (see
[Tables and balloons](outputs.md#tables-and-balloons)).

**Folding** in Sheet Parts › Inspect shows a sheet part on its way from the
flat pattern to the finished part, for metal, board and plastic alike.
Select the sheet (a design's only sheet needs no selection) and click
Folding: a panel opens under the view, and the part is drawn at the stage
the panel says.

- The slider goes from 0 % (the flat pattern) to 100 % (the finished
  part). The first button goes to the flat pattern and the last to the
  finished part, the buttons beside Play go to the previous and the next
  fold, and Play folds the sheet and pauses. With the panel in use, Space
  plays and pauses, Left and Right step a fold, Home and End go to the
  ends and Escape closes the panel.
- The folds are made one after the other in the sheet's Bend Order, or in
  the automatic order when you have set none. The fold under way is colored
  in the view, and the panel tells its number and its angle now. *Fold all
  at once* turns every fold together.
- Each stage is exact: the flat length of a bend goes over into its arc by
  the bend's own K-factor, bend table, equation or crease.
- **Find Collision** looks for the first stage where the sheet runs into
  itself, goes there, colors the two walls that meet and names the fold and
  its angle. Change the Bend Order and look again to find an order that
  works. Only the sheet itself is looked at: the punches, dies and gauges
  of a press brake are not.
- What cannot be shown at a stage is said under the slider. Beads and
  punched forms keep their finished shape and move with their wall. A
  rolled profile and the formed regions of a lofted flange are drawn
  between their flat and their finished shape, not as the machine forms
  them. Bends that an Unfold leaves open stay flat, and folds on one line
  that hold the same walls turn together. A sheet that is laid flat
  approximately, by triangles, has no exact stages and cannot be shown,
  and neither can one folded along a curved line or with a Swept Flange.

Folding only looks: nothing in the design changes. Closing the panel, or
starting a command, shows the part as it is.

The Length of a **Flange** is *Measured* from one of two lines. The
first is the tangent line of the bend. The second is the virtual sharp
corner of the inner or the outer surfaces. *Outer Tangent Length* measures
from the plane that touches the outside of the bend. The Angle can be
more than 180 degrees. A Length of 0 makes the bend alone, without a wall:
a rolled hem.

A **Flange**'s sizes can also come from geometry you pick. The flange
follows the picks: move a pick, or change what it depends on, and the
wall moves with it on the next recompute.

- **Extent** *To* with **Length To**: the wall runs up to a vertex or
  point, an edge parallel to the flange's edge, or a plane or flat face.
  The end of the wall's outer surface lies on the pick, or the end of its
  inner surface when *Measured* is *Inner Length*. A wall that runs
  parallel to the plane, or a pick at or behind the bend, is refused with
  the reason.
- **Angle From**: a face or plane along the flange's edge that the Angle
  is measured from, in place of the sheet's face. At 0 the wall is
  parallel to it, and the Angle turns the wall toward the side the face
  points to. Leave it empty to measure from the sheet's face.
- **Width** *Between* with **From** and **To**: the wall runs between two
  vertices, edges across the flange's edge, or planes that cross it. It
  can run past the edge's ends, as a width from the middle can.

A flange with a hem, a corner joint or a profile sketch takes its sizes
from those, so these rows are hidden for it.

A **Flange** on the top edge of a wall makes a lip, for example the lip of
a tray or a C channel. By default it folds in over the tray; Flip folds it
out. Folded in, the lip stops the Corner Gap (the sheet's thickness) short
of the walls at the tray's ends. If the lip still runs into another wall,
for example a lip longer than the tray is wide, the message names the new
flange and that wall. Flip the lip, or make it shorter or narrower.

At an end inside an edge, a **Flange** uses the rules' bend relief or the
selected **Own Bend Relief**. Rectangular and Round remove material around
the end of the bend, and need a width and a depth above 0. **Tear**
removes no material: it slits through the bend zone at the end, so the
bend comes free of the material beside it, and its width and depth are
hidden. A sound part needs the slit to have some width, so it is
0.00001 mm wide; the Flat Pattern and its DXF show it as one cut line.
Bend, Fold, Contour Flange and the rules' **Bend Relief** offer Tear too.
Saved Tear bend reliefs from earlier versions keep their original
rectangular cut and appear as **Legacy Tear Slot** when edited.

A relief's **Width** runs along the edge, away from the bend's end. Its
**Depth** is measured from where the bend starts on the face (the bend's
start line, which the Position sets) to the relief's tip. A Round
relief's half circle is part of the depth, so the center of its round is
half the width short of the tip. For example, a flange at *Inside* on a
3 mm sheet with a 1 mm bend radius bends 4 mm in from the edge; a Round
relief 12 mm wide and 25 mm deep ends 29 mm from the edge, and the center
of its round is 23 mm from it. The rules' **Bend Relief Depth** is
measured the same way.

While the **Flange** panel is open, the flange's sizes show in the view
as dimensions with their values, each where it is measured, as Hole's
distances do: the **Angle** about the bend, the **Length** along the
wall from where *Measured* puts it, **Start Offset** and **End Offset**
along the edge from its ends, and the relief's **Width** and **Depth**
(with **Own Bend Relief**). They follow the panel's values as you type.
Click a value to type a new one there, or drag its handle. A flange on
several edges shows its **Angle** and **Length** at the first edge of its
**Edge** list, as they apply to every edge.

The same relief is cut beside the end of a flange on a whole edge when the
face's material goes on past that end, for example where a corner round
runs on from the edge: the relief lies just past the bend's end, so the
face does not hold on to the bend there.

**Hem** makes the flange a Teardrop, Rope or Double hem, or a Flat, Open
or Rolled one. Type the hem's **Gap**, and for a double hem its
**Setback**. The bends then follow from the gap, the Length and the bend
radius. A Rolled hem has no Length: its Angle is how far its bend turns.
Flip turns the hem to the other side of the face.

The **Hem** command folds an edge back on itself in one step. Pick a
straight edge of the sheet, or its side face, and choose the **Form**:

- *Flat* folds the edge flat back onto the face. It keeps the smallest gap
  the sheet can bend round, a tenth of the thickness; **Own Gap** types
  another one.
- *Open* folds it back with a **Gap** between the hem and the face.
- *Teardrop* bends past 180 degrees so that the hem's end comes back to
  the **Gap** above the face.
- *Rolled* rolls the edge round by its **Angle**, more than 180 degrees,
  without a straight part.
- *Rope* rolls the edge round and runs its end on parallel to the face at
  the **Gap**.
- *Double* folds the edge over twice, with the **Gap** and a **Setback**
  that keeps its end short of the first fold.

The **Length** runs from the outside of the bend to the end of the hem.
Drag the arrow on the edge, or type it. Teardrop, Rope, Double and Rolled
use the bend radius of the sheet rules unless you turn on **Own Bend
Radius**. **Flip** turns the hem to the other side of the face.
**Position** puts the outside of the bend on the side of the face
(*Tangent to Side*) or starts the bend at the edge (*At Edge*). **Width**
works as for a flange. A hem develops into the Flat Pattern and unfolds
like any flange; it is a flange in the timeline, and Flange can edit it
too. Double-click a hem to open it in Hem. The Hem command is for metal
sheet.

A Flat or an Open hem goes on several edges at once: pick them all. Where two
of the edges meet at an outside corner of the face, the two hems are mitered
on the line that halves the corner, and their bends run on to it. A hem beside
one that you made before is mitered with it in the same way. **Own Corner
Gap** with **Corner Gap** sets the gap between them; without it the gap is the
sheet's thickness. Make the other forms one edge at a time.

**Width** sets how much of the edge the flange covers. *Whole Edge* covers
all of it. *Offsets from the Ends* leaves the Start Offset and the End
Offset free. *From the Middle* covers **Before the Middle** and **After
the Middle** from the middle of the edge. This width can pass the ends of
the edge. **Own Overhang Root** sets how far the wall past the ends is cut
back; 0 starts it at the end of the bend.

When a Position other than *Edge* sets the bend back into the face and a
side of the face meets the edge at another angle than 90 degrees, an end
without an offset follows that side: the side runs on to the bend at its
own angle, and the bend and the wall reach from side to side there. A
flange so comes out wider than the edge where a side leans outwards and
narrower where it leans inwards.

**Corner** is for a flange that closes against another wall of the
sheet, such as the last side of a box section that is welded. Type the
inside dimension as the Length; the corner sets where the wall ends.
*Open* ends the wall on the inside of the other wall: the walls meet
only along the corner line. *Half Open* lets the wall reach half the
thickness over the end of the other wall. The other wall is then cut
back by a seam of 0.00001 mm under it, as walls that touch over a face
cannot make one solid. Use Corner on the flange that closes the section,
the last one.

The **Profile** row draws the wall with a sketch instead of a rectangle,
for a wall that is slanted, tapered, curved or wider than the edge.
Click **Edit Profile**: a sketch opens on the wall where the flange puts
it, with the rectangle of the Length and Width. A Width from the middle
that reaches past the ends of the edge opens as the wall is built: the
parts past the edge's ends start a little above the bend line (by the
depth of the bend relief) and reach up to the wall's length, so finishing
the sketch as it opens leaves the flange as it was. Add holes to it, such
as slots for tabs of another wall, as in any sketch. Its bottom line lies on
the bend line and is fixed there; that line is the bend. Change the other
lines as in any sketch: slant or taper them, round them, take them past
the ends of the edge, and constrain them to other geometry of the design.
**Finish Sketch** brings you back to the Flange panel, and OK adds the
flange. The sketch stays in the timeline before the flange: edit it later
and the flange and its flat pattern follow. The wall cannot cross the bend
line. With a profile the Length, Width, Hem and Corner rows are hidden.
The sketch's plane follows the wall: when you change the sheet so that
its edge moves (a dimension of the base sketch, say), or change the
flange's Angle, Radius or Position, the sketch lies on the wall again
when you open it, with its lines where they were on the wall. A design
made with an earlier version gets this plane when it is opened. If you
put the sketch on another plane yourself, the flange warns that the
sketch no longer lies on its wall; the wall still follows the sketch's
outline. **Remove Profile** makes the wall a rectangle again.

**Tabs through slots.** Walls of one sheet may not pass through each
other, so a flange is refused where its wall runs into another wall, even
when a later cut would open a slot there. For a tab that goes through a
slot, make the slot first: cut it in the other wall before the flange, or,
when the slot is in the new flange's own wall, draw it as a hole in the
flange's profile (**Edit Profile**). The tab then passes through the slot
and the flat pattern shows both. A flange that is refused for passing
through another feature's wall names that wall in its message.

A flange can go on **several edges** at once. Select more edges in the
**Edge** row: edges whose ends meet, at a corner of a face or across the
side of a bend between two faces, such as the sides of a vertical and an
inclined face, or across a rip or corner gap of the sheet, such as the
rim edges of a tray made with **Convert to Sheet Metal** or with a flange
on several edges. Edges that do not meet any of the others, such as the
two ends of a flap, each get a wall of their own, just as if you had
added one flange per edge; edges that meet are mitered as below. When the edges are selected, the keyboard is in
**Length**, ready for the wall's length. Each edge gets a wall of the same Length, Angle and
Position, and where two walls meet, their ends are mitered with a gap.
Edges of one face that run on from each other in a straight line (a
straight side split in two, for example by a **Face** joined in the
face's plane next to it) are no corner: their flange is one wall along
both, with no miter and no gap between them.
If an edge cannot take a flange, the panel says why for that edge (for
example a short edge through the sheet's thickness at a corner); if
more than two edges meet at one corner, or walls of edges that do not
meet would run into each other, the panel says so and shows the edges
and the corner when you point at the message.
**Miter** sets how: *Bisect* cuts both walls on the line that halves the
corner. *Earlier Edge Runs Past* lets the wall of the edge you selected
first run on over the end of the other, which ends short of it; *Later
Edge Runs Past* does the same the other way round. **Own Corner Gap**
with **Corner Gap** sets the gap; without it the gap is the sheet's
thickness. A gap of 0 is allowed where the walls meet at an angle; walls
that lie in one plane need a gap. The walls are cut square to their
faces, as a laser cuts them, so where two walls meet at an angle the
corner stays open by up to the thickness. The bends end where they clear
the corner, and the face is cut back beside them. Change the edges, the
Length or the Angle later and the miters follow; the flat pattern keeps
the gaps. With several edges the Hem, Corner, Width and Profile rows are
hidden. To give one corner a miter of its own, click **Add Corner** under
**Corners**, click the corner in the view (the short edge where the two
side faces meet, or a vertex there) and choose its **Miter**; editing the
flange shows its corners again. A flange's free end that meets an
existing flange of the sheet, also across a bend, ends the corner gap
short of that flange's wall; the existing flange is never cut. When a
corner cannot be made (the walls would still meet, or the gap leaves no
room), the message says so; point at the message and the walls that meet
there and the corner light up in the view.

**Corner Shape** sets how the corners of a flange on several edges are
shaped, besides the Miter:

- *Miter*: as the Miter and the sheet rules' corner relief say.
- *Trim to Bend*: each bend runs up to the other bend's tangent line and
  stops there, so the corner where the two bends would overlap stays
  open. In the flat pattern the corner is cut square along both bends.
  It takes a corner of two edges of one face whose bends leave the face on
  either side of the corner.
- *Weld Gap*: each wall ends the Corner Gap short of the other wall's
  inside face, and the outside of the corner stays open for a weld. It
  needs a Corner Gap above 0.
- *Diagonal*: each wall ends square, its inside corner the Corner Gap
  from the other wall's, and each bend ends on a slant: in the flat
  pattern a straight line runs from the inside corner of the face to the
  end of the wall, so the corner is a V-shaped notch. It needs a Corner
  Gap above 0. An `.ipt` import gives its flanges with corner settings
  of their own this shape. Lips on the top edges of such walls lie in
  one plane: they meet on a line along the corner's diagonal, the Corner
  Gap apart, and each lip's bend ends, all along its curve, half the gap
  from the diagonal, so the bends of two lips folded out do not run into
  each other.
- *Trim Walls to Bend*: the walls are not mitered. Each wall and its bend
  stop where they reach the other bend's tangent line on the face, so
  neither wall reaches into the corner and the corner stays open, a
  square notch in the flat pattern. The Miter and the Corner Gap are not
  used. It takes a corner of two edges of one face whose bends leave the
  face on either side of the corner, and one bend on each edge. An `.f3d`
  import gives its flanges on several edges without the miter option,
  whose sheet rules trim the corner to the bend, this shape.

**Bend** makes one bend between two edges. With the Bend Type *Double
Bend*, it makes two opposite bends of the angle with a straight between
them. A double bend joins parallel faces of two sheets. Its **Shape**
sets the bends:

- *Angle*: two bends of the Angle you type. The face that is not whole is
  cut back to where the second bend ends.
- *Fix Edges*: both edges stay where they are and neither face is cut.
  The angle of the two bends follows from how far apart the edges are,
  across and along the faces. When no double bend of at most 90 degrees
  reaches from one edge to the other, the message says so.
- *45 Degrees* and *90 Degrees*: two bends of that angle.
- *Full Radius*: two bends of 90 degrees with no straight between them.
  Their inside radius is half the distance between the faces, less half
  the thickness. The faces must lie more than the thickness apart.

When the two edges of a double bend have different lengths along the
bend, **Extend** makes the shorter face as long as the other edge, so
that the bends run along the whole of the longer edge:

- *None* (the default): the double bend needs edges of the same length,
  and the message says so.
- *Aligned*: the face that falls short is extended with its new sides
  parallel to the sides of the other face.
- *Perpendicular*: the face that falls short is extended with its new
  sides at right angles to its own edge.

The extension reaches back into the face as far as the face's own side
does, and it is part of the same sheet: it unfolds and appears in the Flat
Pattern with the rest. If each edge runs past the other at one end, each
face is extended at the end where it falls short. Change the width of
either face later and the extension follows. The edges must overlap along
the bend, and a face is extended only where its side is straight and free
of bends; otherwise the message says what stops it.

**Fold** bends a sheet along a sketch line on one of its faces. A fold
cannot bend part of an earlier bend. Suppose an earlier fold's line
crossed both arms of a U- or V-shaped face, and a new fold line runs
between the arms. The earlier bend then joins both sides of the new line,
and MitCad refuses the fold. The message names the earlier feature as the
browser shows it, for example: "This fold would also have to bend
SheetFold1, whose bend joins both sides of the fold line." Move the new
fold before SheetFold1 in the timeline, or make SheetFold1 with a separate
line on each arm. A Bend whose moving face an earlier bend also joins to
the stationary face is refused the same way.

**Position** says where the bend lies against the line. **Bend Line** puts
the middle of the bend on it. **At Edge** starts the bend at the line, and
**Bend End** ends it there, so that the part beyond the line stays flat at
its whole length. With **Inside** and **Outside** the line is where the outer
or the inner faces of the two sides would meet in a sharp corner.

To fold a flat blank from a DXF, **Insert Sheet Parts…** does it in one go
(see [Insert Sheet Parts](#insert-sheet-parts) below). By hand, insert the drawing's outline and holes
into one sketch and its bend lines into another (Insert DXF with only those
layers), make a Face of the outline, and Fold along each bend line. A bend
line usually ends on a relief notch, and the next wall of the blank may lie
close beyond it. The bend runs on past the end of its line only as far as
the edges at that end close across it; it does not cut into other walls.
Where the material beside the bend runs on past the end of the line and
joins the rest of the face, the bend is torn from it there by a slit too
narrow to see, as a Tear relief is. A Bend Line drawn along an edge of the
face (a Face made from regions that the bend lines divide has edges there)
has no material on one side, and Fold says so: make the Face from the
outline without its bend lines.

**Fold along a curved line.** Board also folds along arcs: a lamp shade, a
curved box flap, a display stand.

![A strip of board with its crease drawn as an arc, and the same strip folded by 90 degrees](../images/curved-fold/curved-fold.png)

1. In **Edit Sheet Rules**, set the **Process** to **Board**. (Metal and
   laser sheet fold along straight lines only.)
2. Draw the bend line on the flat face: arcs and straight lines that run
   smoothly into each other, from one edge of the sheet to another.
3. Start **Fold**, pick the face, and pick every curve of the line in **Bend
   Line**.
4. Choose the **Fixed Side** and type the **Angle**. **Flip** folds the other
   way.

The angle is the same all along the line. The crease is sharp, so there is no
Position, radius or relief to set, and the Flat Pattern is exactly the blank
you drew. The middle of the line stays where it is. The die line, cut sheets
and drawings show the crease as arcs and lines on the crease layer.

Draw holes in the blank, also across the line, or cut them between **Unfold**
and **Refold**: Unfold with no bends picked lays the whole sheet flat. Other
sheet metal commands are made before the fold or while the sheet is unfolded.

The message in the panel says what to change when a line cannot be folded. A
line with a corner, a spline or a closed line is refused, and so is a side too
wide for the inside of a tight arc. A strip that would close on itself is
refused too: folding draws the ends of an arc together, and at 90 degrees an
open strip of 254 degrees is almost a full ring. A sheet takes one curved
fold, on a face without other bends.

**Jog** (Sheet Parts › Create, after Fold) makes a step in a sheet: two bends
of the same angle in opposite directions with a flat wall between them, so
that the sheet goes on at another height. Use it where a sheet laps over
another one or has to clear something.

1. Draw one straight line across the flat face, where the step starts.
2. Start **Jog**, pick the face and the **Bend Line**, and choose the **Fixed
   Side**, the side that stays.
3. Type the **Offset**, or drag its arrow in the view. **Flip** turns the step
   the other way. The **Angle** of both bends is 90 degrees for a square step;
   smaller makes a gentler one.

**Measured** says which distance the Offset is. Outside is from the outer side
of the fixed part to the outer side of the moved one, Inside is the clear step
between them, and Overall is the whole height with both thicknesses.

![The offset measured Outside, Inside and Overall](../images/jog/offset-measured.svg)

With **Keep Length** on, the sheet stays as long as it was, measured along the
fixed part, and the material for the step is added to the blank. Off, the blank
stays as you drew it and the part gets shorter. The Flat Pattern shows the
blank either way.

Two bends need some height. When the Offset is too small for them, the panel
tells you the least one that fits and offers a button that sets it. A smaller
angle or bend radius needs less. Below the angle, **Bend Position** places the
first bend against the line as Fold does, and the bends can have a radius,
relief and allowance of their own.

A hole across the line, a slanted side and a line that ends inside the face
work as with Fold. Holes and flanges you add later on the moved part stay on it
when you change the step. **Unfold** takes the two bends together or one by one.
Laser-cut sheet does not fold, so Jog is for metal and board.

**Corner Round** and **Corner Chamfer** take edges through the thickness
at corners of a flat face. This includes a corner where a bend starts: a
side of a wall (or of the face) that meets the bend line at an angle other
than 90 degrees, such as the slanted side of a profiled flange. Select the
edge between that side and the side of the bend. The corner is rounded or
beveled as it lies in the flat pattern: the bend's side is trimmed with
the wall's, through the bend and on into the face beyond it where its side
runs on in line, and the Flat Pattern shows the rounded outline. A round
larger than the bend's straight side allows, or an inside corner there,
is refused with the reason. An ordinary **Fillet** or **Chamfer** on such
an edge does the same, with a warning, and the body stays a sheet metal
body.

Where a flange covers only part of an edge and the face's side runs on
along the bend line past the end of the bend (a Flange **At Edge** with
offsets, its **Tear** relief between them), select the edge where the
face's side meets the bend's side. **Corner Round** and **Corner Chamfer**
fill that inside corner as it lies in the flat pattern: the bend gains the
rounded or beveled material beyond its end and stays joined to the face
along it, as a **Sheet Cut** across the bend with a rounded corner leaves
it. A side that meets the bend line at 90 degrees runs on straight into
the bend's side, so the flat pattern has no corner there to round, and the
command says so.

An ordinary **Fillet** of one radius, or **Chamfer** of equal distances,
on edges through the thickness at other corners of a flat face, such as
the corners at the back of a flange's relief, rounds or bevels them in
the flat outline as **Corner Round** and **Corner Chamfer** do. The body
stays a sheet metal body, so **Unfold**, **Refold**, **Bend**, **Fold**,
**Perforate** and the Flat Pattern keep working, with the rounded or
beveled corners in the blank and in its DXF. A round or chamfer larger
than the sides of the corner allow is refused with that reason. A
**Fillet** or **Chamfer** that also picks an edge of a face's surface
keeps the sheet's developed form from being made, and **Unfold** and the
Flat Pattern say so, naming the feature.

**Corner Chamfer**'s **Chamfer Type** is *Two Distances* (**Distance 1**
along the edge coming into the corner, **Distance 2** along the edge
leaving it) or *Distance and Angle*: **Distance 1** and the bevel's
**Angle** from the edge coming into the corner. At a square corner,
45 degrees gives two equal distances. An angle that, with the corner's
own angle, reaches 180 degrees is refused.

**Corner Relief** takes faces of the two bends that meet. When the bends
leave several flat faces, it also takes the Face they leave. For bends
on different faces, it takes the face held, that is, a face next to
either bend.

**Corner Seam** closes the corner between two walls of a sheet that
meet, or nearly meet, for example two flanges on neighboring edges of a
face. Pick the **Wall Ends**: the ends of the two walls that face each
other at the corner (a side face of each wall, or an edge on it), the
first wall first. Choose the **Seam**:

- **Symmetric Gap**: neither wall runs over the other; each ends the gap
  short of the other wall's inside surface.
- **Overlap**: the first wall runs on over the end of the second, to its
  outside surface; the second ends the gap short of the first.
- **Reverse Overlap**: the second wall runs over the first.
- **45° Miter**: both walls end on the plane that halves the corner,
  half the gap on each side of it.

The **Gap** is the sheet's thickness unless you type another; an overlap
needs a gap above 0. With **Extend Corner** on (at the start) a wall that
ends short of the corner first runs on to the seam; with it off, a wall
that does not reach the seam stays as it is and the feature warns. The
walls are cut square to their surfaces, as a laser cuts them. Where the
seam reaches a wall's bend, the bend is cut back with the wall, and the
face the bend leaves keeps its material; where a cut-back bend meets the
other wall's bend, the sheet rules' corner relief is cut there as at a
flange's corner. The folded body and the Flat Pattern show the
gap or the overlap, and editing the seam or the gap updates both. A
later flange on several edges miters its walls across the seam.

**Rip** cuts a sheet open along a line, a slit the **Gap** wide (the
thickness unless you type another), so that it unfolds there. Pick the
flat **Face** and the **Type**:

- **Face Extents**: along a **Rip Line** drawn in a sketch on the face,
  across the whole face.
- **Point to Point**: between the two ends of the Rip Line. An end on the
  face's edge lets the rip run out through it; an end inside the face
  ends the rip there, so only that part opens.
- **Single Point**: from a point on a straight **Edge** of the face
  straight across the face. The **Point** is where on the edge the rip
  starts: a vertex, a sketch point or a construction point (taken
  straight across onto the edge), or a point you click on the edge
  itself, which keeps its place along the edge when the edge gets longer
  or shorter. Clicking a point on an edge also picks that edge. Without
  a Point the rip starts from the edge's middle. **Offset** moves it
  along the edge from there. The rip follows the point when the model
  changes.

To open a closed section, for example a box closed by a flange whose
Corner is Open, rip that flange's wall along a line beside the wall it
closes against. Faces in the same plane that the face touches are ripped
with it. A rip may not cut into a
bend and must leave the sheet in one piece; otherwise it is refused with
the reason. Corner Seam and Rip work on any sheet, also one made by
Convert to Sheet Metal, and both are features you can edit.

**Sheet Cut** cuts sketch profiles through the thickness. The profiles
can come from one or several sketches on a flat face. Sheet Cut also
cuts across bends. It opens the bends for the cut.

The sketch may also lie on any plane parallel to the **Face**: in front
of it, behind it or between two walls, such as a construction plane in
the middle of a U-channel. Its profiles are projected straight onto the
face and cut as if drawn on it, also across the bends under **Across
Bends**. Pick a second flat face parallel to the first, such as the
channel's other flange, and the same profiles cut it too, each face
across its own bends. So a cutout dimensioned once, with the finished
part's round dimensions, is cut into both flanges, and the Flat Pattern
takes up the bend allowance. A sketch that is not parallel to the face
is refused with the reason.

To trim flanges to a height, set Sheet Cut's **Type** to **To Plane**.
Pick the **Plane** (an origin or construction plane, or a flat face) and
the flat **Faces** to trim, for example the walls of four flanges. Sheet
Cut takes away what lies on the side the plane's normal points to; turn
on **Flip** to keep that side instead. Each face is cut square to its own
material, as a laser cuts sheet metal, not along the plane. On a wall
that leans, one edge of the cut lies on the plane and the other a little
short of it, so no material passes the plane. The Flat Pattern shows the
trimmed outline, and editing the plane's offset moves the cuts. Sheet
Cut trims only the free ends of flat faces: it refuses a plane that would
cut into a face's bend or take a face away whole. The preview shows the
trimmed sheet, so you see what remains. On a face with a bend only the
side with the bend can be kept: a plane or Flip that would keep the
other side shows its reason in the panel instead, and says when turning
Flip keeps the right side. A sketch's profile is not a plane: clicked
for the Plane, the status bar says so. To cut along a profile's outline,
use the Type Profiles or Straight, or an Extrude cut, whose walls are
square to the sheet (below).

To cut a bent sheet from a sketch that is parallel to none of its faces, set
Sheet Cut's **Type** to **Projected**. The **Profiles** of one sketch, on any
plane, are projected straight along the sketch's normal onto the sheet and
cut there square to the material, across every flat face and bend they meet.
The sheet still unfolds, and the Flat Pattern shows the cutout with the bend
allowance. **Projected Onto** sets which surface the projection meets:
**Front**, the **Middle** of the thickness or the **Back**. On a slanted
flange this moves the cutout along the flange. **Extent** and **Flip** set
how far and which way the projection goes: Symmetric cuts both flanges of a
channel from a sketch between them. When a profile's edge would run along
the chosen surface instead of crossing it, for example on the outer face of
a flange, Sheet Cut says so: move that edge a little, or pick another
surface.

Sheet Cut's **Type** **Straight** cuts the profiles straight along the
sketch's normal, as an extrusion's cut, instead of square to the
material: pick the **Profiles** of one sketch and the **Body** (the
design's only sheet is taken for you), and set the **Extent** to **All**
or a **Distance**, which starts at 0 until you type one; **Flip** cuts against the sketch's normal. The
**Extent** **Symmetric** cuts through all on both sides of the sketch,
so one sketch between the two walls of a channel, a bracket or a tube,
in the middle or not, makes aligned holes or slots in both walls; it has
no Flip, as both sides are cut. A straight
cut through a bend or a leaning wall keeps its walls along that
direction, so the sheet then has no Flat Pattern. Straight cuts that an
imported design brings open for an edit in this type.

An ordinary cut (Extrude, Hole) through a sheet also keeps it a sheet,
across bends too: the sheet still unfolds, refolds and has a Flat
Pattern with the cut in it. In a bend, MitCad makes the cut through the
thickness at right angles to the material, as Sheet Cut does. Where that
differs from the cut's own walls, the feature shows a warning. A feature
that adds material across a bend makes the body an ordinary solid; the
sheet tools after it and the Flat Pattern row in the Browser say which
feature did so and what you can do: after a cut, use Sheet Cut instead;
after added material, add it with Face, Flange or Extend instead.

The walls such a cut leaves in a flat face are edges of the sheet like any
other: Flange, Hem, Contour Flange and the other sheet metal commands take
them right after the cut, and what you add there stays on its edge when the
sheet changes later.

A cut that leaves the body in several pieces (Extrude, Revolve, Hole,
Combine or Split Body) keeps every piece a sheet, whichever pieces you
keep: you can add a Flange to any of them, and each unfolds. When a piece
cannot stay sheet metal, the feature warns before you click **OK** and
says why. The Browser marks such a body with a warning, and its tooltip
names the feature that took the sheet metal away. A sheet metal feature
that you then use on the body says the same.

An Extrude cut in a design with sheet metal has the row **Sheet Walls**.
**Square to Sheet**, the default for a new cut, makes the cut's walls
square to the sheet's faces everywhere: on leaning flanges, across bends
and for curved profiles, such as an arc that trims the tops of flanges.
What the cutter takes on either side of the sheet goes through the whole
thickness, so nothing of the sheet stays inside the cutter, and the
Flat Pattern holds the cut. A cut that does not go through the sheet
(a pocket) cannot be made square and says so. **Cutter's Walls** keeps
the walls as the extrusion makes them, at an angle where it meets a
leaning face; such a body is no longer sheet metal, and the feature and
the Flat Pattern row say why. A cut made before this choice opens with
**Square in Bends Only**, which keeps it as it was: square in the bends
it crosses, its own walls elsewhere. Where those walls are not square to
the sheet, the body is no longer sheet metal: the feature shows a
warning that says so and why, the Flat Pattern row gives the same
reason, and choosing **Square to Sheet** keeps the sheet. The row
**Sheet Walls** is right below **Operation**, above **Local Bodies** and
**Affected components**.

**Hole** and a **Revolve** cut have the same row **Sheet Walls** in a
design with sheet metal. It matters where a hole or a revolved cut
crosses a bend or meets a leaning face: **Square to Sheet**, the default
for a new one, makes its walls square to the sheet there and keeps the
Flat Pattern; **Cutter's Walls** keeps the round walls of the hole or
the revolution, and the body is then no longer sheet metal. In a bend,
Square to Sheet takes what the cutter reaches on either side of the
sheet: where the cutter takes more of the bend's inside than of its
outside, that part goes too, so nothing of the bend stays inside the
cutter. A hole made before this choice opens with **Square in Bends
Only**, as an older Extrude cut does.

**Perforate** in Sheet Parts › Modify cuts a field of round holes. Pick
the Body, enter Diameter and Pitch, and choose Staggered or Square. The
Margin keeps the holes clear of sheet edges, cutouts and bends. Leave
it blank to use Diameter. Pick a Fixed Panel to set the grid axes, or
use the default panel. An Outline limits the holes to closed profiles
of a sketch on a flat face of the sheet and keeps them away from inner
loops. The preview shows the holes and their count. The holes are cut
through the sheet and appear in the Flat Pattern and its DXF file.

**Bead** in Sheet Parts › Modify presses stiffening ribs into a flat face
of a sheet. Draw the beads' center lines first, as lines and arcs in a
sketch on the face. Then pick the Body (or the face)
and the Center Lines. Lines and arcs that meet end to end make one bead;
two lines or arcs meeting at a corner make an L-shaped bead, rounded on
the corner's outside. Choose the Profile across the bead:

- **Round**: a circular arc, at most half as deep as it is wide.
- **U**: straight flanks square to the face and a round bottom as wide
  as the bead.
- **V**: two flanks meeting at the bottom.
- **Trapezoid**: flanks at the Flank Angle (60 degrees at the start) and a
  flat crown.

Width is measured across the bead on the face, Depth from the face to the
crown. Direction Out of the Face makes the face stand out (a rib on that
side); Into the Face presses it in (a groove on that side, the rib on the
other). Ends are Round, or Run-Out: a straight ramp from the face up to
the crown, as long as the Run-Out (blank: the width) along the center
line; a run-out needs a straight line at that end. The bead's bends have
the rules' bend radius, or Own Bend Radius. The sheet keeps its thickness
everywhere across the bead.

A bead may run off the face's edge or across a hole or cutout: it is
pressed only where the face has material and ends square to the face
there. A cut or hole made later through a bead cuts through the form the
same way. A bead must keep clear of other beads by half its width, and
an edge must either cross the bead or keep clear of it (an edge running
along the bead's lip is refused); otherwise the bead is refused with the
reason.

A straight line of a bead may run across a bend of its face, at right
angles to the bend and right through it: the bead is pressed into the
flat face, carried through the bend (its section follows the bend's
inner and outer radii, the sheet a thickness thick throughout) and on
into the face beyond. Draw the line on the face, on past the bend: its
length beyond the face is measured along the sheet as it unfolds (or
draw it across the bend of an unfolded sheet). A bead pressed towards the
inside of a bend needs a bend radius larger than its depth; where the
radius cannot take the depth the bead is refused, with the radius and
the depth in mm. Arcs, corners and ends of a bead keep clear of bends by
half its width, and a bead across a bend keeps clear of the sheet's edges
and holes by half its width. It stays with its face: Unfold and
Refold move it, a Fold whose line leaves the bead on the folding side
carries it along (a Fold whose bend would run through the bead is
refused), and a change of the rules (a thicker sheet) rebuilds it. The
Flat Pattern keeps the blank flat and draws each bead as a form: its
outline on the face and its center lines, where the face has material,
on the DXF layer `BEAD`; a bead across a bend is drawn on through the
bend's flat strip at its developed length.

Not supported yet, and refused with the reason: a bead on a curved face
or on the faces of a Lofted Flange (its sketch must lie on a flat face).

**Extend** in Sheet Parts › Modify lengthens a flat face of a sheet: pick
a straight edge of the face (or the thin side face along it) and type the
Distance, which starts at 0; the edge moves outward by that distance, square to it, in the
face's plane. The strip it adds is part of the same sheet, so a Flange,
Hem or Fold can go on the new edge, and the Flat Pattern includes the
strip. Edit the feature to change the distance; flanges on the new edge
follow. A curved edge, an edge where a bend starts, and an edge that would
run into other material of the sheet (across a notch, or into a wall) are
refused with the reason.

**Adding material that stays sheet metal.** Material added to a sheet
stays sheet metal when it is part of a flat face: in the face's plane, as
thick as the sheet, and touching the face. Three ways keep it so:

- **Face** joined to the sheet's body, from a sketch on the sheet's face.
  The Face panel makes a new sheet; a Face joined to an existing one is
  made through the model's commands (scripts and MCP, `sheet_face` with
  `body`) for now.
- **Extend**, to lengthen a face at one of its edges.
- **Extrude** with Join, from a sketch on a flat face of the sheet, by
  the sheet's thickness into the sheet (Flip it when the sketch is on the
  top face). The profile must touch the face, for example share part of
  one of its edges. A Flange can then go on the new material's edges;
  where such an edge goes on from the sheet's own in one line, the Flange
  goes along both.

An Extrude that adds material any other way (away from the sheet, thinner
or thicker than the sheet, tapered) makes the body an ordinary solid, which
the sheet metal commands no longer take. Its preview says so before you
accept it, with what to change: for example "This body stops being sheet
metal: the added material lies outside the sheet's thickness. Extrude it
the other way, into the sheet, or add it with Face or Extend."

An Extrude with Join may also give up some of its material so that the
body stays sheet metal; the Extrude's remark says when it did:

- Where it fills a relief beside a bend (a bend relief, or the corner
  relief where two flanges meet), the relief is cut again. A Join that
  only fills a relief adds nothing.
- Where it runs into another wall with no bend between them, for example
  a flange's wall drawn on up to the wall beside it, it is ripped from
  that wall by a gap as wide as the sheet is thick. The gap is a corner
  gap of the sheet, which the Flat Pattern shows.

A Join drawn on a flange's wall up to a sloped wall, such as a contour
flange's, keeps the wall's full height up to the sloped wall. Corner
Seam with Extend Corner gives a different shape there: it runs the wall on
square to the line where the two walls' outside surfaces meet, so the
wall gains a slanted piece.

**Punch** in Sheet Parts › Modify places a form from MitCad's library at
points of a flat face of a sheet. Draw the points first, in a sketch on
the face: sketch points, or circles and arcs (their centers count). Vertices
on the face count too, without a sketch. Then pick the Body (or the face)
and the Points, and choose the Form:

- **Louver**: a hood rising across its Width from its closed side to the
  Height at its Open Side (Left or Right of its length, seen from the
  side it stands out of), where it is sheared open; its ends slope down
  to the face at 45 degrees. It is Length long. A louver is open only if
  its Height is more than the sheet is thick.
- **Dimple**: a round emboss, Diameter across on the face and Depth high,
  its wall slanted by the Draft (30 degrees at the start) to a flat top.
  Its bends have the rules' bend radius, or Own Bend Radius.
- **Knockout**: a disc of the Diameter held by Tabs (2 at the start) in a
  ring of slots. Tab Width and Slot are twice the thickness and the
  thickness when left blank.
- **Lance**: a bridge Length long and Width wide, raised by the Height and
  sheared along both long sides, its ends sloping at 45 degrees. A Height
  less than the thickness makes a half-shear: the bridge stays joined to
  the face through its walls.
- **Flanged Hole**: a hole of the Diameter at the top of a collar that
  stands the Height out of the face. A Collar Draft above 0 slants the
  collar outwards, for a countersunk form.
- **From Component**: a form of your own, made as a component, usually a
  library part with options. Choose the Component. Its first body is the
  form's outside, modeled standing on the component's XY plane (the
  face) and rising along its Z axis; Punch presses it into the sheet with
  the sheet's thickness. Its second body, if it has one, is cut through
  the sheet as it is, for a hole or an opening. The component's options
  are the form's sizes: the panel lists them, and Edit Options of the
  component changes them; the forms follow.

Direction Out of the Face makes the forms stand out of the sketch's face;
Into the Face presses them in, so they stand out of the other side. Sizes
are measured on the side the forms stand out of. Angle turns the forms'
length from the sketch's x axis (from the face's own x axis when the
points are all vertices). The sheet keeps its thickness through every
form.

Every form must lie on the face's material, away from its edges, holes
and cutouts, and at least the Clearance away from the face's bends.
Leave Clearance blank to use twice the thickness plus the bend radius.
Forms must not overlap each other or a bead. A form that breaks one of
these rules is refused with the reason, as are sizes that make no form,
for example a louver not longer than twice its height. Edit the feature,
or move a sketch point, and the forms follow. Unfold, Refold, a flange
or a later cut keep the forms; a later change that puts material in a
form's way is refused.

The Flat Pattern keeps the blank flat and draws each punch's forms as
its Flat Pattern option says: Formed (the outline on the face and its
inner lines, such as a louver's creases or a knockout's slots),
Footprint (only the outline the form covers) or Center Mark (a cross at
each point, along the form's length). Show Flat Pattern draws them on the
flat sheet in the view the same way, and the exported DXF file has them
on the layer `FORM`. A form of your own is drawn formed as its outline on
the face, as its footprint the box it covers.

Not supported yet: a form across a bend, on a curved face or on the
faces of a Lofted Flange.

**Contour Flange** (Sheet Parts › Create, after Flange) bends sheet along
a cross-section you sketch: an open chain of lines. The lines are one
surface of the sheet, and every corner becomes a bend of the radius of
the rules. For a new sheet you can also draw an arc between two lines,
tangent to both: it becomes the bend there, its radius the arc's on that
surface.

**Measured** says what the length of a line is. **Virtual Sharp** measures
from corner to corner, so the finished straight is shorter by what the bends
take of it. **Tangent Length** makes each line the finished straight itself,
between the bends at its ends or from a bend to a free end: a line of 40 mm
comes out 40 mm straight. The section starts where you drew it and every line
keeps its direction; the walls after a bend move out by the room the bend
needs. Change the thickness, the bend radius or an angle later and the
straights keep their lengths. While the panel is open, each line's straight
shows in the view as a dimension; to change one, edit the sketch. In
**Lines**, **Add Line** and pick a line of the section to give it a
**Measured** of its own. Beside an arc the lines are finished straights
already. You can change Measured at any time: edit the Contour Flange in the
Timeline.

On an edge of a sheet, the section adds its walls and bends to that
sheet. Sketch the section on a plane at right angles to a straight free
edge, for example the end face of the plate, starting at the edge's top
or bottom corner. Pick the lines as **Section** and the edge as **Edge**.
The first line's corner with the face is the first bend; the lines'
other corners are the next ones. The sheet's thickness, bend radius and
reliefs apply. **Position** says where the first bend lies on the edge:
**Section Start**, the first line's corner with the face, or as for Flange
**Bend Line**, **Inside**, **Outside**, **At Edge** or **Tangent to Side**.
The walls are the same at each. **Width** says how much of the edge the
section runs along: the whole **Edge**; a **Width** of a **Length** from a point
(**From**, a vertex or a plane across the edge; none: the section's
plane), towards the edge's farther end unless you check **Reverse**;
**Offsets from the Ends**, a **Start Offset** and an **End Offset**; or
**Between** two points or planes, **From** and **To**. Where the section
ends inside the edge, the rules' bend relief is cut beside it, or the one
**Own Bend Relief** gives: Rectangular, Round, or **Tear**, which removes
no material (as Flange's). While the panel is open on an edge, **Start
Offset**, **End Offset** and, with Own Bend Relief, the relief's
**Width** and **Depth** show in the view as dimensions with their
values, as Flange's do; the section's own angles and lengths are the
dimensions of its sketch. Pick
several edges that meet at their ends, a chain or all the way round a
face, to run the section along all of them (edges that meet none of the
others get the section of their own, as with Flange): every wall and
bend of it is mitered at each corner, as Flange's walls are (**Miter**, **Corner
Gap**). In **Corners**, **Add Corner** and pick a corner (an edge or a
vertex where two of the edges meet) to give it a **Miter** of its own.
Walls that lie in one plane at a corner, such as lips turned outwards,
always meet on the corner's bisecting plane, with the Corner Gap between
them. Edit the sketch or the feature later and the walls and
the Flat Pattern follow. A section that does not start on the edge, lines
that do not join into one chain, or offsets that leave no width are
refused with the reason, and the sheet stays as it was.

Without an edge, the section makes a new sheet, with the **Rules** you
choose or new ones. **Wall Location** says where the material lies about
the lines: **Side 1** on the right of the lines as they run (seen from the
front of the sketch), **Side 2** on the left, **Center** half the
thickness on each side, the lines being the middle of the sheet.
**Direction** says which way the sheet runs from the sketch plane: **One
Side**, **Distance** along the normal of the sketch (**Flip** turns it
the other way); **Two Sides**, **Distance** one way and **Distance 2**
the other; **Symmetric**, **Distance** split evenly about the plane. Drag
the arrow in the view or type the value: the arrows start at the middle
of the longest line, on the sheet's edge. Pick several chains of lines of
one sketch in one Contour Flange to make a sheet of each: a line that
does not touch the chain before it starts the next one; lines of
different sketches are refused, because the chains must lie in one
plane. **Operation** puts the sheets in the active component (**New
Body**) or in a new component of their own (**New Component**); the rules
stay where they are, and the sheet metal features work on such a sheet
in its component: a Flange or a Hem activates that component when you
pick the sheet's edge; for the others, activate it first.
**Own
Bend Radius** gives the bends of this Contour Flange a **Bend Radius** of
their own; the rules keep theirs. Each sheet unfolds to a Flat Pattern as
any other.

**Convert to Sheet Metal** (Sheet Parts › Create) makes a body a sheet.
Model the part as a solid, for example a tray: a base and four walls,
the base inclined for drainage if you want. In the panel, select the
**Face** that stays where it is (the outer face of the base), then the
**Bend Edges**: the edges where the faces bend (the edges around the
base). The flat faces reached across those edges become panels with the
thickness of the rules behind them, bent at those edges. Every other
edge between two of those faces becomes a rip: the faces are cut apart
there, the **Corner Gap** between them (the thickness of the rules
unless you set your own). **Miter** says how the faces meet at a rip:
on the plane between them, or one running past the other. You can also
pick **Rip Edges** yourself; each must lie between two converted faces.
**Rules** picks the sheet rules, or makes new ones; **Own Bend Radius**
replaces the radius of the rules. A wall whose ends are not square to
its bend converts too: a vertical side wall on an inclined base. Its
bend ends where its corner lets it. Without bend edges, a plate of the
thickness of the rules becomes a sheet of one panel. The preview shows
the sheet while you pick.

A body whose flanges are already joined by round bends, such as an
imported sheet-metal part, converts without bend edges: pick a flat
face of one flange as the **Face** and leave **Bend Edges** empty. Each
round bend (a cylindrical face between two flat faces, with a second
cylinder about the same axis on its other side) stays a bend with the
radius the body has, so the sheet keeps the part's shape, and its Flat
Pattern develops the bends with the K-factor of the rules, with the
holes and cut-outs of the flanges. A bend may be longer than the flanges
beside it: its ends stay as they are, and the Flat Pattern shows them. A
flange bent on from another flange
(a channel or a Z bracket) is reached across both bends, whichever side
of the first flange you pick. The sheet rules an import made from the
part's style (`Sheet rules` and the style's name) have its thickness,
bend radius and K-factor. The thickness of the rules must be
the part's wall: when it is not, MitCad says how thick the bend's wall
is, so you can choose rules of that thickness. Leave **Own Bend
Radius** off, or give it the radius the bends have. When the body is
neither such a part nor a plate, the message gives the body's volume
divided by the face's area: that is an average over the whole body, not
a measured wall thickness.

Such parts often arrive as STEP files with more on them than the sheet,
and they convert as they are:

- Closed corners: where two flanges meet at a corner with no relief, or
  a wall rests on a flange, the body has them as one solid, which no
  sheet can be. The conversion rips them apart there by itself, as it
  rips the corners of a tray converted with Bend Edges: by the **Corner
  Gap** (the thickness of the rules unless you set your own), on the
  plane between the two walls or with one running past the other as the
  **Miter** says. A wall that ends on the face of another running on past
  it on both sides ends the Corner Gap short of that face. The bends
  beside such a corner end where the rip lets them, and the flange
  before such a bend is cut back the Corner Gap beside its end (a
  relief). You may also pick **Rip Edges**: each must be an edge where
  two walls meet without a bend.
- Press-in hardware (nuts, studs, standoffs fused into the body) and
  formed features (embossed bosses, formed countersinks, dimples) are set
  aside: the sheet and its Flat Pattern keep the hole each leaves through
  the sheet (a nut's mounting hole, a boss's rim), and a warning says how
  many were set aside as forming operations. A press-in nut's shank is
  shorter than the sheet is thick, so the body keeps the wall of its
  mounting hole beside the shank, and the sheet keeps that hole. Where a
  nut's shank was joined flush with the sheet's face, the body has no
  trace of the mounting hole: the sheet keeps the nut's bore, and a
  warning says so. Cut the mounting hole there with a **Hole** of its
  diameter on the converted sheet; its Flat Pattern has it.
- A countersunk hole through the sheet becomes a round hole, as a
  sheet's holes are cut square to it: **Countersinks** chooses its
  diameter, **Smallest Diameter** (the drilled hole, the default) or
  **Largest Diameter** (where the cone opens on the face). A warning
  says how many were developed so.

Each warning points to the places on hover. Whatever else keeps the body
from being a sheet still refuses the conversion, saying so.

The Face may also be a cylindrical or conical face: a rolled tube or a
cone, closed or a part of one, with its holes. Pick it without bend
edges. The face is unrolled at the neutral surface of the rules'
K-factor, so its Flat Pattern is the cutting blank: a rectangle for a
cylinder, a ring sector for a cone, with the holes of the face. A closed
face is opened at its seam edge, the **Corner Gap** wide. Faces that lie
on one cylinder or cone, such as a round neck split into pieces by the
edges of a loft, convert together as one blank. A solid part must first
be a sheet: shell it, and split off the part that is a cylinder or a
cone. A face that
bends two ways, such as a sphere or the twisted sides of a loft from a
rectangle to a circle, cannot be laid flat without stretching the
material: MitCad marks the face and says so. Form such a part another
way, or model it of flat, cylindrical and conical faces.

To design on such a panel flat, for a pattern that repeats round a
cylinder, use **Unfold** with the curved face as its **Fixed Face** and
**Bends** left empty. The panel is laid flat where its Flat Pattern lies,
touching the face. Sketch on the flat face and cut through it (Extrude cut,
Hole, Sheet Cut, Perforate), then use **Refold**: the face is rolled back
where it was, and every opening sits at the same place round and along it
as on the flat, so openings that are evenly spaced on the flat are evenly
spaced round the cylinder, and the Flat Pattern shows them. Editing the
sketch or the cuts later changes the rolled face too. Refold refuses, and
says why, when a flange, bend or other face was added to the flat face,
when a bead or punch was pressed into it, or when material was added past
the face's edges; Unfold refuses a flat Fixed Face without bends, a face
laid flat already, a curved face with bends or other faces beside it, and
faces that only the Flat Pattern lays flat (an eccentric cone, a lofted
transition, a rolled profile, a sheet laid out by triangles).

Duct transitions (square-to-round, rectangle-to-round, offset
transitions) have such faces, and duct work lays them out approximately,
by triangulation. Set **Development** to **Approximate** to do the same:
pick one face of the transition as the Face and the others in **Further
Faces**, and set the number of **Triangles**. The faces are cut by
straight lines between their two edges (the transition's ends) into thin
triangles, laid flat one by one, each with its sides' true lengths. Faces
that run all round are opened at a seam at the start of the Face, the
**Corner Gap** wide. The body must be the sheet itself: a transition
shelled to the thickness of the rules, both ends open. The panel says how
close the pattern is: how much a length along its edges, and across it,
differs from the same length on the faces. More triangles bring it
closer. The Flat Pattern's row in the Browser says the
same in its tooltip, and **Export Flat Pattern** offers to write the
lines the triangles fold along on the bend layers too. A flat,
cylindrical or conical face needs no approximation: it is developed
exactly, and the panel says so. A sheet laid flat this way is not changed
by other sheet-metal features. Holes in the faces are laid out with the
triangles they lie on, and so is the outline of a face cut out of a
larger surface; their lengths count in how close the panel says the
pattern is. A face whose two edges meet at a point (a fan, as at a
transition's corner) is laid flat from that point. Where the edges meet
part way along the faces, the pattern is two fans side by side, touching
at that point. A transition built of flat triangles and cones (a
square-to-round whose sides are planes) is laid flat in one piece with
its cones: each flat face runs between the edges it shares with the
faces beside it.

Other duct work converts exactly, as cylinders and cones do. Each gore of
a mitered elbow, a tube cut at an angle at one or both ends, converts on
its own body: the cut is
laid out where it meets the neutral surface, so the gores' blanks fit
together when rolled. An elbow modeled as one body converts the same way
without splitting it first: pick the outer (or inner) face of any gore,
and the body is cut at its miter joints into its gores, each a sheet with
its own flat pattern. The gore you picked stays the body; the others
become new bodies. An eccentric (offset) reducer, a cone whose apex
does not lie above the center of its base, such as a ruled loft between
two circles of different sizes in parallel planes that are offset from
each other, converts too: it is laid out along its straight lines, each
kept at its length. When its side is made of several faces on the same
cone, picking one converts them all as one piece.

**Lofted Flange** (Sheet Parts › Create) makes a transition directly as
sheet between two profiles: a duct from a rectangle to a circle, a hood,
a hopper. Draw the two profiles in two sketches, for example a rectangle
on one plane and a circle on a plane above it, and pick them as **First
Profile** and **Second Profile**: a profile, or curves of a sketch that
join end to end. Both must be closed, or both open. The profiles lie on
the surface of the sheet; its thickness lies outside a closed transition
(**Flip** puts it inside). Choose the **Method**:

- **Press Brake** makes the rounded parts of flat facets that a press
  brake folds: set the **Facets** of each region around a corner or an
  arc, or a **Chord Tolerance**. Each facet is exact, so the Flat Pattern
  is exact, with a bend line and its angle between each two facets. The
  facets meet at sharp folds; turn on **Bends** to make each fold a bend
  of the rules' bend radius. The Flat Pattern then has each bend's
  allowance, its center line and its tangent lines. Where folds meet in a
  point, as at the corners of a rectangle joined to a circle and where its
  triangles touch the circle, bends would run into each other, so a
  corner relief opens there: the facets meeting the point are cut
  straight across, the **Corner Relief** size from it, and the bends stop
  at the cut, in the Flat Pattern as in the part. The size is the rules'
  corner relief unless you turn on **Own Corner Relief** and set your
  own. When it is too small for the bends there, MitCad says how large it
  must be; when it reaches past the facets around the point, MitCad says
  so too.
- **Die Formed** makes the smooth surface. Between profiles in parallel
  planes that bend one way (a rectangle and a circle, two rectangles, two
  circles even off center) the surface is made of flat triangles and
  cones, which lie flat without stretching: the Flat Pattern is exact,
  with the lines where flat parts meet rounded ones. Other profiles, for
  example on planes at an angle, have no such surface: MitCad says so.
  Choose Press Brake for them, or set **Development** to **Approximate**:
  the smooth surface between them is laid flat in **Triangles**, and
  MitCad says how far the lengths of the Flat Pattern are from the
  surface's.

A closed transition opens at a seam: by default along the shortest line
between the profiles, or where **Own Seam** puts it along the first
profile, with a **Gap** (the thickness of the sheet unless you set your
own). Holes cut through the sheet with **Hole** or a cutting **Extrude**
at right angles to it show in the Flat Pattern where they lie flat, and
so do cuts that reach the edge of the sheet (notches): they change the
outline of the blank. **Sheet Cut** works on a lofted flange too: draw the
cut on a sketch on a flat facet (its inner or outer surface), pick any face
of the lofted flange as the **Face** (the whole transition is one face of
the sheet), and the cut goes through the sheet at right angles to the
facet the sketch lies on; or cut straight along the sketch's normal.
To run a cut on across a fold of a press-brake lofted flange, pick the
fold's face (or its bent strip) in **Across Bends**: the profile is
carried across the fold as it lies in the blank, and the cut goes through
the sheet at right angles to it on each facet and on the bend; a cut that
crosses a fold you have not picked is refused in words. The **Flat
Pattern** takes a face of the lofted flange as its **Fixed Face**: the
blank lies in the plane of that face's facet (the facet you picked stays
where it is, seen from the side you picked), and the drawing's x and y
run along that facet. Picking the body instead keeps the blank in the
lofted flange's own frame. **Flange** and **Hem** go on a straight edge of a flat
facet, for example the edge of a rectangle; the Flat Pattern shows them
laid flat beside that facet. Where the facet narrows away from the edge
(a triangle's base), place the flange at the **Edge**, or give it offsets,
so it takes no material from the facets beside it. To round or bevel a
free corner of a flat facet, use **Corner Round** or **Corner Chamfer**
and pick the corner, or **Fillet** or **Chamfer** on the edge through the
thickness there: the corner is trimmed square through the sheet, and the
Flat Pattern shows the rounded or beveled corner. Other sheet features
(Bend, Fold, Unfold) on a lofted flange are not supported yet; the panel
says so when you pick such an edge.

**Contour Roll** (Sheet Parts › Create) makes a rolled sheet by turning
an open profile about an axis: a cylinder or cone segment, a ring with a
flared or flanged edge. Draw the profile and the axis in one sketch: the
**Profile** is lines and arcs joined end to end, and the **Axis** is a
line of that sketch beside the profile (the profile must not reach it).
The profile lies on the surface of the sheet, as for a contour flange:
the thickness lies on its right seen from the front of the sketch
(**Flip Side** puts it on the left). Where two lines meet at a corner,
MitCad bends them with the rules' bend radius (**Own Bend Radius** sets
another); an arc must run on smoothly from the curves beside it. Set the
**Rolled Angle**, up to a full turn of 360 degrees: the roll turns towards
the front of the sketch (**Reverse** turns it towards the back). A full
turn opens at a seam in the sketch's plane, by the thickness of the sheet
unless you set your own **Gap**.

The Flat Pattern of a contour roll is the rolled blank: as wide as the
profile laid out (its arcs at the rules' K-factor, each one a bend line
across the blank) and as long as the rolled angle at a neutral radius.
The **Unroll Method** says which radius:

- **K-Factor** (the default): the mean distance from the axis of the
  profile's neutral line, which lies the rules' K-factor through the sheet
  from its inside. For a single line along the axis, a cylinder, this is
  exactly the rolled length of the K-factor.
- **Developed Length**: you give the length of the blank along the roll.
- **Neutral Radius**: you give the radius.
- **Section K-Factor**: the neutral radius lies this far across the
  section, from the side nearest the axis (0) to the side farthest from it
  (1), the thickness included; 0.85 at the start. A U or L profile roll
  formed on a roll bender or a press usually has its neutral line between
  0.80 and 0.95. For a neutral radius outside the section, give the
  **Neutral Radius** or the **Developed Length**.

The information line after the command says the neutral radius and the
size of the blank. The Flat Pattern and Export Flat Pattern work on it as
on any other sheet; its **Fixed Face** may be a front or back face of the
roll, or its body. Edit the contour roll to change its angle, its
profile (or the sketch) or its unroll method.

**Sheet Cut** works on a contour roll of its own: the cut goes through
the sheet at right angles to it and the Flat Pattern shows it where it
lies in the blank. With **Type: Profiles**, draw the cut on a sketch on a
flat region of the roll, where a line of the profile lies at right angles
to the axis (the flat ring of a flanged edge, the sides of a U), and pick
a face of the roll as the **Face**; with **Type: Straight**, cut along the
sketch's normal through such a region. When you edit such a cut, its
**Face** shows a front face of the roll, highlighted in the view; any
front or back face of the roll stands for the same roll, so OK without a
change keeps the cut as it was. The edits of the other sheet metal
features do the same for a face of a lofted flange and for a face of a
sheet body that a mirror or a pattern copied. Holes cut with **Hole** or a cutting
**Extrude** at right angles to the sheet show in the Flat Pattern the same
way. On a curved region of the roll (the cylinder or cone a line of the
profile along the axis or slanted to it turns into), draw the cut on a
plane that touches that region's inner or outer surface along one of its
lines, or on that curved face itself: the cut is wrapped onto the
surface, its lengths there as drawn, and goes through the sheet along the
surface's normals; the Flat Pattern shows it as the roll's blank lays it
out. A cut that reaches past its region onto an arc of the profile needs
that arc in **Across Bends** (pick the arc's face): the profile is then
carried across the arc as the blank lays it out, and the cut goes through
the sheet at right angles to it everywhere; without it MitCad refuses the
cut in words. When you edit such a cut, **Across Bends** shows the arc's
face of the roll, highlighted in the view, and on a lofted flange a face
of the lofted flange on the fold; OK without a change keeps the cut as it
was. A **Straight** cut through a curved region is slanted to
the sheet, so MitCad refuses it too. To round or bevel a corner of the
roll, use **Corner Round** or **Corner Chamfer** and pick the corner, or
**Fillet** or **Chamfer** on the edge through the thickness there; the
sheet follows them. The **Flat Pattern** of a roll takes a face of the
roll as its **Fixed Face**: the blank lies in the plane that touches the
roll at the middle of that face (on a flat region, the region's own
plane), its x along the roll's profile and its y along the roll's width;
picking the body keeps the blank in the roll's own frame. The other
sheet features (Flange, Bend) are not supported on a roll yet.

A contour roll can also join an existing sheet. Draw the profile as one
line along a straight edge of a flat face of the sheet, on the edge's end
face and as long as the edge, for example in the plane of the face. When
you pick such a profile, the panel chooses **Join** and that sheet as the
**Target Sheet**; choose **New Body** to make a separate roll instead. A
joined roll takes the rules of the sheet. Where the roll leaves the edge
at an angle to the face, MitCad adds a bend of the rules' bend radius
(**Own Bend Radius** sets another) at the edge and starts the roll at the
end of the bend; where the roll carries straight on from the face, it
starts at the edge itself. The roll's material must continue the face's:
if MitCad says it lies on the other side, use **Flip Side** or
**Reverse**. The Flat Pattern of the joined sheet is one blank: the face,
the bend and the roll's blank laid out together. MitCad refuses a profile
that is not along a whole edge of the sheet and a sheet of another
thickness, and says why. The joined sheet takes **Sheet Cut** on the roll
and on the sheet's flat faces (one cut may hold profiles on both),
**Corner Round** and **Corner Chamfer** on their free corners, and holes
and cuts through the thickness made by **Hole** or a cutting **Extrude**:
the Flat Pattern shows each in the roll's blank or in the flat panel it
lies on. Such a cut stays within one region of the roll or on one flat
face: **Across Bends** is refused on a joined roll. The other sheet
features are refused on it in words.

A contour roll can also run along a path, for a bent section that is
rolled along a larger curve, such as a U or L channel bent round a corner.
Choose **Roll Along: Path** in place of **Axis**, and pick the **Path**:
lines and arcs joined end to end in a sketch of their own, square to the
profile's sketch, the path starting on the profile's plane and leaving it
square to it. Each line of the path carries the section straight on;
each arc rolls it about the arc's center. The arcs must run on smoothly
from the lines beside them: MitCad refuses a sharp corner in the path and
says between which of its curves it lies. The result is one sheet with
one blank: across it the profile laid out as before, along it the path's
lines at their length and each arc at its neutral radius. The **Unroll
Method** applies to every arc: **K-Factor** and **Section K-Factor** with
one value about each arc's own center, **Developed Length** for the whole
blank (the lines keep their lengths and the arcs share the rest, at one
section K-factor). **Neutral Radius** is for a roll about an axis only,
as each arc of a path has its own radius. Each arc is a bend line along
the blank's whole width at its start and its end in the Flat Pattern,
Export Flat Pattern and a drawing's flat pattern view; the information
line says the blank's size and each arc's neutral radius. A roll along a
path is a sheet of its own; it does not join another sheet's edge.

In the Flat Pattern of a contour roll (shown with **Show Flat**), each
straight region and each bent region of the blank is a face of its own,
divided at the tangent lines of its arcs, as on a sheet with flanges; you
can select each one. **Unfold** lays a contour roll of its own flat: pick
a front or back face of the roll as the **Fixed Face** and leave **Bends**
empty. The roll is laid out whole, as its Flat Pattern lays it (its arcs
opened at their developed lengths), where its blank starts. To open only
some of its arcs, pick them in **Bends** on the roll's faces: a face of a
bent corner or an arc of the profile opens that arc, and a face of a
straight part of the profile opens the roll's turn where you pick it on a
turn (a roll about an axis turns everywhere; along a path, pick it on an
arc of the path). The opened arcs lie straight at their developed lengths
and the rest of the roll stays rolled, moving with them; the roll's start
stays where it is. **Refold** rolls the arcs back: pick some of them in
its **Bends**, or leave it empty to roll back all that Unfold opened. Cuts
and holes in the roll go with it: where the roll keeps its shape they move
with it as they are, and where an arc lies open they go through the
straightened sheet as the Flat Pattern shows them. A cut you make while an
arc lies open rolls back with it. Where the arcs you open or roll back
bend a cut region another way (a bent corner of the profile along a bend
of the path, or a part of the profile that moves nearer to or farther from
that bend or the roll's axis), the cut keeps its place in the Flat Pattern
and goes through the sheet at right angles to it as it lies then. When
you edit an Unfold, its **Fixed Face** shows a front face of the roll,
highlighted in the view; any front or back face of the roll stands for
the same roll, so OK without a change keeps the Unfold as it was.
**Refold** of the Unfold that laid the whole roll flat gives the roll
back exactly as it was. Make cuts and other changes before that Unfold
or after its Refold: MitCad refuses a Refold of a roll that was cut,
extended, given a flange or moved while it lay flat, and says why. A
contour roll joined to a sheet does not unfold yet.

**Swept Flange** (Sheet Parts › Create) adds a flange along edges that
turn: a stepped edge, a rounded corner, a wavy side. Sketch the
flange's profile in a plane at right angles to the edge, through one end of
it: lines and arcs joined end to end, starting on the edge. Pick them as the
**Flange Profile**, and the connected edges of one flat face, or their side
faces, as the **Edge Path**. With **Tangent Chain** on, the path goes on by
itself along the edges that run on smoothly. The path needs two ends: a
rim that closes on itself, such as a round disc's, does not work. Where the
edges run all the way round, turn **Tangent Chain** off and leave one of them
out. The flange joins the sheet: the result is one part that you can edit.

The flange bends in two ways, and each has its own bend radius and
K-factor:

- **Longitudinal**: the bends along the flange, at the corners of the
  profile. A larger radius rounds them more; the K-factor sets how wide the
  flange is laid flat.
- **Transverse**: the turns across it, where the path changes direction. A
  sharp corner of the path is rounded, in the flange and in the face, so
  that the flange is nowhere tighter than the radius. This works between
  straight edges, arcs and curves. An arc or a curve you picked keeps its
  shape; a rounded corner only shortens it. The K-factor sets how much
  material the turn takes.

Where the path turns towards the flange, the flange needs room to be laid
flat. Steep corners work too, up to 90 degrees and more, when the edges on
both sides of the corner are long enough for the flange. Room runs out first
where a steep corner has short edges beside it, or an arc that itself turns
towards the flange. MitCad then says that the material would fold over
itself. Make the flange lower, the transverse radius larger or the edges
beside the corner longer.

All four come from the sheet metal rules. To use another value for one of
them, turn on **Own Longitudinal Radius**, **Own Longitudinal K-Factor**,
**Own Transverse Radius** or **Own Transverse K-Factor** and type it. The
preview shows the folded result, and the message line how wide the flange is
laid flat and how much its free edge is stretched and shrunk. When a radius
does not fit, or the flange would run over itself, MitCad says so before you
press OK.

Along straight edges the Flat Pattern is exact. Where the path turns, the
sheet must stretch or shrink to take the shape, so the Flat Pattern there is
an estimate: it keeps the area of the flange. The browser says so on the
Flat Pattern's row. Make a trial part before you cut a series; if the free
edge is stretched by more than about 40 %, most sheet metal tears.

**Sheet Cut** works on the flat parts of the flange and of the sheet, and
**Corner Round** and **Corner Chamfer** on their free corners; the cuts and
corners stay when you change the flange's values. **Unfold** lays the whole
flange flat: pick the face that stays as the **Fixed Face**, on the sheet or
on the flange, and leave **Bends** empty. **Refold** forms it again; make
cuts before the Unfold or after the Refold, not between them. A sheet takes
one swept flange. Add ordinary flanges and bends before it: the other sheet
features are refused in words while the flange is formed.

Contour Flange, Convert to Sheet Metal and Perforate keep the body a
sheet. The sheet unfolds, refolds and has a Flat Pattern like any other
sheet. The details are in `sheet-metal.md` in the docs folder, a
developer document.

**Mirror** and the patterns copy a sheet body as a sheet. A copy that is
a new body takes the sheet tools: Fold, Flange, Cut and the Flat Pattern
work on it as on the original. With **Join**, the copy and the original
become one sheet: where their flat panels meet in one plane, they are
one panel, and where a bend crosses the mirror plane, the bend and its
mirror image are one bend. The other bends stay bends. The Flat Pattern
unfolds the whole part. MitCad refuses the join when the two halves
overlap, do not touch, or meet only at a wall that crosses the mirror
plane at a slant. The message says which. **Combine** with Join does the
same when you join a sheet with its mirrored or patterned copy made as a
new body: the result is one sheet. Where the two sheets cannot be one
sheet, Combine still joins them, and the sheet state says why the result
is no longer a sheet.

This also holds for a sheet with an ordinary fillet or chamfer on it, for
a pattern of a pattern of the sheet body, and for **Join any**, where a
copy becomes one sheet with the one sheet it touches. Later features on a
joined copy keep finding the panels they were made on when you change
the sheet before the mirror or pattern. A scaled copy is not a sheet,
because scaling changes the thickness; MitCad warns about it, and also
when a join turns a sheet into an ordinary solid, for example a copy
that joins two sheets at once where one of them has a bend. Where such a
join leaves only flat material in one plane, the result is still a
sheet.

**Bump Bending** (Sheet Parts › Create, after Fold) makes a turn of large
radius on a press brake as a series of small parallel bends. You design
the smooth turn; MitCad works out how many bends it takes, the angle of
each, where the bend lines go and how far apart, and the Flat Pattern.
Pick a **Bend** of a sheet, for example a flange's bend of 100 mm inside
radius, to replace it: the walls beside it stay where they are. Or pick
no bend and a **Section**: lines of one sketch with an arc or another
curve between two of them, tangent to both; **Wall Location**,
**Distance**, **Flip** and **Rules** make the sheet as Contour Flange
does. **Tooling Radius** is the inside radius one bend of your tooling
makes (off: the rules' bend radius); **Tooling Limit** with **Minimum
Inside Radius** refuses a smaller tool. In **Automatic** mode MitCad takes
the fewest bends whose formed inside stays within **Maximum Deviation**
(0.5 mm) of the turn you drew, none turning more than **Maximum Angle per
Bend** when you limit it. In **Manual** mode you give the **Number of
Bends**; if they leave more than the Maximum Deviation, a warning says how
far. The feature's information says what was made, such as "8 bends of
11.25° each". **Compare Sections** shows the desired and the formed
inside sections as lines while the feature is selected on the timeline.
Every bend is a bend of the sheet: the Flat Pattern, Bend Order, the bend
table, a drawing's bend notes and the DXF list each one. A bend that ends
inside the sheet keeps its bend relief: the relief moves to the first of
the new bends, and nothing of the old one is left in the walls.

#### Insert Sheet Parts

**Insert Sheet Parts…** in the Create group of the Sheet Parts tab turns a
2D drawing of flat parts into sheet parts. Use it for a laser's or a
router's cut sheet, plywood panels or a steel blank with bend lines. It
reads DXF, DWG and SVG files. Choose the file, and MitCad reads it into a
source sketch. A panel then chooses which of its closed profiles become
sheet parts:

- **File** says how many curves and profiles were read. It also says how
  many duplicate curves were removed and how many small gaps were closed.
- **Plane** is the plane the drawing and its sheet parts lie on.
- **Unit** shows only when the file names no unit. It sets what the
  drawing's numbers mean.
- **Layers** chooses a layer of the drawing. **Thickness**, **Material**
  and **Layer of Bend Lines** below it set that layer. A number in the
  layer's name gives its thickness at first: "PLY10" starts at 10 mm.
  All sheet parts of a layer share one thickness parameter, so changing
  it later in Parameters changes them all.
- **Profiles** starts with the outermost outlines chosen, each with the
  holes inside it. Click a profile in the view to add it or take it away,
  as in Extrude. A click inside a hole picks the hole, not the profile
  around it. **Add the Layer's Profiles** adds every outline of the
  chosen layer with its holes, and **Clear Profiles** empties the list.
- **Bend Lines** lists the lines along which a sheet part folds, one row
  each. The lines of a layer of bend lines are listed already; **Add
  Bend Line** adds a row, and a click on a line fills it. In each row,
  **Fixed Side** says which side of that line stays, and **Angle** how
  far it folds (90° at first). The blank stays as drawn, so the
  folded size follows the Sheet Rules' bend allowance, not the drawing.
  Only sheet metal and boards fold. Sheet parts cut by a laser (the
  Laser Sheet process) are refused with bend lines; use **Kerf Bend** for
  them.
- **Gap Tolerance** closes gaps between curve ends up to this size, so
  that their outlines close.
- **Keep Layout** adds a cut sheet with the sheet parts where the drawing has
  them. It also adds a nest that places the flat ones the same way, ready
  for CAM, with one nest for each thickness. Folded sheet parts are on the
  cut sheet as their blanks and not in a nest. MitCad says so after OK.
- **Same Shapes as One Component** makes profiles of the same shape
  occurrences of one component, also when they are turned or mirrored.

An outline that does not close makes no sheet part. MitCad marks each of its
loose ends in red and says why beside the mark, for example how far the
nearest other end is. A larger Gap Tolerance may close it.

OK makes each chosen profile a component in the drawing's place. Each
component holds a sketch of the profile's outline and holes, the Sheet
Rules with the layer's thickness, the material and a Face. A sheet part with
bend lines is folded along each of them, and its Flat Pattern is the blank
as drawn. A component is named by the text inside its outline in the
drawing. Without a text, it is named by its layer and a number. The source
sketch is kept, hidden. One Undo takes everything away, and Cancel leaves
the design as it was.

When a sheet part cannot be made this way, the manual route above still works:
Insert DXF, Face and Fold.

### Mortise and Tenon

**Mortise and Tenon** (Solid tab, Modify group) joins two bodies, for
example two boards that cross. It adds a tenon to the end of one body
and cuts the mortise for it into the other body. One feature changes
both bodies. The bodies keep their names.

1. Click the **End Face**: the flat face that the tenon stands on, for
   example the end of a rail.
2. Select the **Mortise Body**: the body that the tenon goes into, for
   example a post.
3. Set the size of the tenon:
   - **Width** goes along the longest straight edge of the end face.
     **Turned** puts the width across that edge.
   - **Thickness** goes across the width.
   - **Length** is how far the tenon goes out of the end face. With
     **Through**, the tenon goes to the far face of the mortise body
     and the mortise goes through the body.
   - **Offset Along Width** and **Offset Along Thickness** move the
     tenon from the middle of the end face. At 0 the tenon is in the
     middle. The parts of the end face around the tenon are the
     shoulders.
   - **Count** makes several tenons along the longest edge of the end
     face, for example to join two panels. Each tenon gets its own
     mortise, and all of them are one feature and one undo step. With a
     Count above 1, **Start Offset** is the distance from one end of the
     end face to the first tenon and **End Offset** the distance from
     the last tenon to the other end. MitCad spaces the tenons evenly
     between them. The offset along the longest edge is hidden then.
     Every tenon has the same size, length, clearance and corners.
4. Set the fit:
   - **Clearance** (default 0.1 mm) makes the mortise larger than the
     tenon on each side and at the bottom.
   - **Corners**: **Square**, or **Rounded** for a mortise that a
     router cuts. With Rounded, the corners of the mortise have the
     radius of the **Tool Diameter**. The edges of the tenon are
     rounded to match, so the clearance is the same all around.
     **Tool** fills the diameter in from a tool of the design's machines
     or of your tool libraries (refer to
     [Where CNC items live](appearances-and-rendering.md#where-cnc-items-live)).
5. Click OK.

When you change a size later, MitCad builds both bodies again. MitCad
refuses a tenon that is larger than the end face, a tenon that an
offset moves past the edge of the end face, and a tenon that does not
reach the mortise body. With several tenons, MitCad also refuses a
Start Offset and End Offset that leave no room for a tenon, and tenons
or mortises that overlap or touch. The timeline shows the reason. The model's
definition is in
[reference/build.md](../../core/model-api/src/reference/build.md#mortise-and-tenon).
