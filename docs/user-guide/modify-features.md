This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Modify features

The Modify group of the Solid tab changes bodies that exist. The
sections that follow give the options of the commands that have them.

### Press Pull

**Press Pull** (Q) acts on the selection:

- It offsets a face
- It rounds an edge
- It extrudes a profile

The **Distance** starts at 0, or at the
[Default distance](browser-timeline-and-parameters.md#default-distance)
when you have set one. At 0 nothing changes yet and OK is off. Type a
distance or drag the arrow, and the preview shows the result. For an edge,
the Distance is the fillet's radius: type it. Offset Face starts in the
same way.

A profile joins the bodies that it touches and cuts into a body that you push
it into. Where it touches no body, it makes a new one.

If you select a face of a fillet, Press Pull opens that fillet.

On a flat face, **Continue** sets how the face goes on:

- **Offset** (the default) moves the face along its normal. The faces
  around it extend or shorten along their own surfaces to meet it.
- **Straight** carries the face along its normal without turning it. The
  new walls run straight from its outline, as if the face were extruded
  as a profile.
- **Along the Walls (Face Turns)** follows the course of the walls. On a
  bent tube's end, or any end of a Revolve or a bent sweep, the face
  turns with the bend, so that it stays square to the tube. The distance
  is measured along the arc that the face's middle follows, and the
  handle runs along that arc. You can go round the whole bend, up to a
  closed ring. Where the walls run straight, the face is carried along
  them. Where the walls neither turn about one axis nor run one way,
  MitCad says so; use Offset or Straight there.

A negative distance cuts into the body instead of adding to it.

Offset also works on a curved face, such as the sloping side of a tapered
Extrude or of a Loft through two or more circles. Each point of the face moves
the Distance along the face's normal there, so a small negative Distance
gives an even clearance for a part that fits over it. The arrow starts on
the face and points out of the material, and dragging it gives the same
result as typing the Distance. Straight and Along the Walls need a flat
face.

With Offset, **Tangent Chain** (on by default) also moves the faces that
are joined to the selected face through smooth edges, as in Offset Face
([Tangent Chain](#tangent-chain)). The hover shows them before the
click. Straight and Along the Walls carry only the selected faces.

With Straight and Along the Walls, **Taper Type** widens or narrows the
new piece over the run:

- **Draft** leans each new wall by the **Taper Angle**, as Extrude's taper
  does. A positive angle leans the walls outward. A slot in the face
  narrows or widens, because its walls lean too.
- **Scale** grows or shrinks the whole outline about the face's middle,
  to the **End Scale** at the end (1.1 is 110 %). A slot keeps its
  proportions. Beside End Scale the panel shows the angle this makes at
  the outline's farthest point.

On a round tube both make the same cone.

If the face is the end of an Extrude, a Revolve or a Sweep, Continue
also offers to edit that feature instead, for example **Edit Revolve1
Instead**. It opens the feature at the value that moves the end, so no
new feature is made.

On the free end of a profile or a timber member that the Build tab
placed, Continue offers to edit its length instead, for example **Edit
Profile 30x30 B8 L=1000 Instead**. It opens **Derived Component** at its
Length. OK changes the part's length, so its cut length, the cut list and
its name follow, and Undo takes it back in one step. The end it is placed
from, and an end whose length is bound to a face or an edge, offer no
such edit.

A double-click on a Press Pull's timeline item opens the same panel.

### Ways to copy a body

There are three ways to copy a body in a design:

| | Where the copy goes | Does it follow the original? | Use it for |
|---|---|---|---|
| **Copy** and **Paste** (right-click a body, or Ctrl+C and Ctrl+V) | Into the active component of this or another open design, as one Base step in the timeline | No. It has no link to the original and no history | A body in another component or another design that you then change on its own ([Copy bodies into another design](components-and-assemblies.md#components)) |
| **Create Copy** in Move/Copy | Into the component of the original, at the place that you move it to | Yes, up to the move in the timeline | More bodies of the same component at other places ([Move/Copy](#movecopy-and-align)) |
| **Clone Body** | Into a new component of its own, at the place of the original | Yes, up to the clone in the timeline | A second part that you put in the assembly, for example with a joint ([Clone Body](#clone-body)) |

To put a copy that Create Copy made into a component of its own, right-click
it and choose **Create Components from Bodies**. To copy a sketch, see [Copy
and Paste a sketch](sketches.md#copy-and-paste-a-sketch). To copy a component
into another design with its features, use **Paste New**
([Components](components-and-assemblies.md#components)).

### Move/Copy and Align

**Move/Copy** (M) moves or copies bodies, or moves components. Its Move
Type is Free Move, Translate, Rotate, Point to Point, Point to Position
or Coordinate System to Coordinate System. With Move Object **Bodies**,
Objects also takes the curve of a Helix Curve, an Intersection Curve or
another curve feature (pick it in the view, the Browser or the
timeline). Move/Copy works in a design that has only sketches and curve
features and no body, so a Helix Curve can be moved off the origin, and
right-clicking a curve feature in the view or on its Browser row offers
Move/Copy at the top of the menu, as for a body.

Free Move keeps what you write in its X, Y and Z Distance and X, Y and Z
Angle: a parameter chosen from the **fx** menu or typed, or an
expression such as `width / 2 + 5 mm`. When you change the parameter in
**Edit Parameters**, the move follows it, and editing the move from the
timeline shows the parameter's name or the expression again. Move Face's
Free Move does the same. A move made by an earlier version or by an
import keeps its exact motion until you change one of its values.

Free Move's **Pivot**, below Move Type, says what its angles turn about
and its distances move from, and where its handles are drawn:
**Middle** (the default) is the middle of what moves, or for components
with no geometry yet the origin of the first one you picked; **Component
Origin** is the origin of the picked component where it is placed (with
several picked, the first one's), or for bodies the origin of the
component they are in, so a placed component or sub-assembly can be
turned about its own origin and moved into place in one Move; **Point**
turns about a point you pick in **Pivot Point**: a vertex, a
construction or sketch point, the origin, or a circle's center. The
move keeps the Pivot, and with Point the picked point, so editing it
shows them again, and a move about a point follows the point when the
point moves. Pose Component has the same Pivot; Move Face's Free Move
turns about the middle.

Free Move's red, green and blue rings turn what moves about the X, Y
or Z axis they are drawn around, through its Pivot, also
after an earlier turn: drag the red ring after a turn about Z and the
part turns about the X axis you see. The X, Y and Z Angle fields then
show the new position (turned about X, then Y, then Z), so a drag of
one ring can change more than one angle, or only another one: with a Z
Angle of -90° the green ring changes the X Angle. The angles change
steadily while you drag, and the one that goes round with the ring reads
on past 180°. A typed angle turns as before.
This is the same in Move/Copy, Pose Component and Move Face.

To move a placed component, set **Move Object** to **Components** and
pick its Browser row or body. The move goes into the timeline of the
component the picked one is placed in, its parent, and the active
component stays active: you can move the component you have activated in
its parent, a part deep inside it, or a part in another branch of the
assembly without activating that part's component first. When the
timeline shows only the active component, a move stored in another
component is not listed there; show that component or All Components to
see and edit it. Its distances
run along the parent's axes, as the arrows show. When the parent is used
more than once, the part moves in every place that parent is used.
Components placed in different parents cannot be moved together: move
them one parent at a time.

**Point to Point** moves the selection between the Origin Point and the
Target Point. Pick a vertex, a sketch point, a construction point, a
circular edge to use its center, a straight edge to use its midpoint, or
a planar face to use its center. Before you click, a small marker shows
where the point lands, captioned Point, Circle center, Edge midpoint or
Face center. Point to Position's Point and Free Move's Pivot Point take
the same points.

**Origin**, above Origin Point, is **Point** (the default: from the
Origin Point) or **Middle**: the move starts from the middle of what
moves, and Origin Point is hidden. For components, the middle takes in
everything placed in them and, for a component in a Rigid Group, every
member of the group. So a column made of four panels in a Rigid Group
moves as a whole with its middle onto, say, the center of a base's top
face: pick one panel, Origin Middle, Target Point the base's top face.
With Along X or Y the column centers over the face in that axis only.

Under Target Point, **Along** has four buttons:

- **All** (the default) moves the whole way from the Origin Point to the
  Target Point.
- **X**, **Y** or **Z** moves only along that axis, by the distance
  between the two points along it. The other two coordinates stay as
  they are. The axes are those of the component the move is in.

So you can bring a body level with another body's face, edge or point
along one axis without moving it sideways, and without changing its size
or making a joint. For example, to lower a cylinder onto the top of a
block: Objects the cylinder, Origin Point its round bottom edge, Target
Point a corner of the block's top, Along Z. The cylinder goes down onto
the top's level and stays where it was in X and Y. Several bodies picked
together go up or down by the same distance. Create Copy follows the same
rule. The preview shows the result, and a double-click on the move's
timeline item edits it, Along too.

While you pick the Origin Point or the Target Point, a small dashed ring
with a dot marks the exact point that a click takes. The ring is open in
the middle, so the points next to it stay visible. Where many points lie
close together, for example on a mesh changed into a solid by Convert
Mesh, press and hold the mouse button on the area. The list of the points
under the pointer opens, and beside it a close-up shows that area twice as
large, with a small ring at each point in the list. Move the pointer over a
row or over a ring in the close-up: the same point is marked in the list,
in the close-up and in the 3D view. Click a ring or a row to pick that
point. Press Esc or click elsewhere to close both. In a small 3D view
there may be no room for the close-up: then the list opens alone.

**Coordinate System to Coordinate System** takes the selection from a
start frame onto a target frame: the start frame's origin goes onto the
target's origin and its X, Y and Z axes along the target's. Each frame
is one of:

- **A coordinate system picked whole:** a Coordinate System, a joint
  origin, a construction plane or an origin plane, with its own axes.
- **A frame made in the panel**, as Coordinate System makes one: pick a
  point for its origin (a vertex, a construction or sketch point, or a
  circular edge for its center), then optionally a Z Axis and an X Axis
  (an edge, an axis, a sketch line or circle, a plane or flat face for
  its normal, a cylinder for its axis, a curve feature's straight curve,
  or a point for the direction from the origin to it). A straight edge
  points away from the origin; X is turned square to Z. An axis left
  empty is the component's own.

**Flip Start Z**, **Flip Start X**, **Flip Target Z** and **Flip Target
X** turn an axis of a frame round; Y follows, so a frame stays
right-handed. Then **Start Offset** and **Target Offset** move a frame
along its Z axis, and **Start Angle** and **Target Angle** turn its X and
Y axes about Z, as a Coordinate System's Offset and Angle do. The move
stays in the timeline and follows its frames: when a frame sits on
another body and that body changes size, the moved bodies follow it.
A frame's point, axes or coordinate system may also be picked on a body
or in a component placed in the assembly: the move takes them where that
component's occurrence places them, and follows when that body changes
or the occurrence moves. Create Copy keeps the originals. A frame that
cannot be built says why (no point picked, an X axis along the Z axis, a
picked item that has no axes of its own).

A moved curve becomes the move's own curve: later features (a Pipe, a
projection) take it by picking the moved curve. Without Create Copy the
curve is no longer shown where it was; a feature that names the
original curve still takes it where it was.

**Align** puts geometry of the moved bodies onto other geometry: a point
onto a point, a line or a face, an axis onto an axis, a face onto a face.
A point onto a flat face moves along the face's normal only, so the
bodies do not move sideways: with a vertex of a body as From and a block's
top as To, the body moves up or down until the vertex lies on the top's
plane. To reach a point or an edge along one axis only, use Move/Copy's
Point to Point with Along.

### Clone Body

**Clone Body** (Solid › Modify, after Move/Copy) makes a second body
from a body at the current position of the timeline marker. The clone
goes into a new component of its own inside the body's component, at
the same position as the body. So you can use the clone in an assembly,
for example with a joint. The new component is named after the new body.

The clone stays linked to the history of the body up to that point:

- When you change a feature before the clone, both bodies change.
- A feature that you add after the clone changes only the body that it
  is used on.

To clone the body as it was at an earlier step, first move the timeline
marker to that step (Roll Timeline Marker Here). The clone is then
added at that step, and the later features of the source stay with the
source only.

Clone Body takes one body of the active component. To clone a body of
another component, activate that component first. When the root
component has modeled bodies, MitCad asks first, as for a new component
([Moving features and bodies](components-and-assemblies.md#moving-features-and-bodies)): Continue as Is leaves the
features of the root where they are.

In the timeline, a clone is two steps: a Move/Copy that copies without
moving and the step that makes the new component. Clone Body is one undo
step. To see the history of each body separately, use **Show in
Timeline Only** on the body's Browser row ([Timeline filter and
search](browser-timeline-and-parameters.md#timeline-filter-and-search)).

### Move Face

**Move Face** moves faces of one body together by a rigid motion. You
select the motion as in Move/Copy:

- Free Move with its handles
- Translate
- Translate Along an axis or an edge
- Rotate about an axis or an edge
- Point to Point, with Along ([Move/Copy and Align](#movecopy-and-align))
- Point to Position
- To Object: flat faces move along their normal up to an object you pick,
  without a distance. The object is a flat face or a plane parallel to
  the faces, a vertex or a point, a straight line, or a body. A body
  stops the faces at its nearest flat face parallel to them in front of
  them. If the object moves later, for example because you edit the
  feature that made it, the faces follow it. If the object gives no
  stop, for example a plane across the faces, the panel says why.

Each face keeps its surface, moved. The faces around it extend or
shorten along their own surfaces up to it. Thus an end face pushed out
makes the block longer. A top face turned about one of its edges tilts
the top. To move a boss on the plate it stands on, select all of its
faces: its wall, its top and any fillet or chamfer at the top. The
whole boss then moves and turns on the plate as far as the plate
reaches, in one step, and its foot follows on the plate. A curved face
moves as far as a flat one. For example, an arc that ends a block at an
angle to its sides moves out as far as a tangent one.

A boss slid partly over the edge of its plate overhangs the plate's side.
The boss moves whole, and its underside past the edge becomes a face of
its own. A pocket moved over the side of its plate becomes a notch in
that side. A boss or pocket moved wholly off its plate would no longer
be joined to the body, so MitCad refuses that motion.

A boss can also move off a curved face onto a face beside it. For
example, a boss stands on the inside of a curved wall, and you move it
over the flat part next to the wall, which lies lower. Its foot no
longer touches the body there. The wall of the boss then runs on down
along its own surface until it meets the flat part, as an extrusion up
to the next face ends, and the flat part is trimmed around the new
foot. A pocket moved where the surface lies higher works the same way:
its wall runs on up to the surface, so the pocket stays open and does
not close up inside the body. If the wall of the boss would meet no face
of the body, MitCad refuses the motion.

A boss whose foot floats free over the edge of the body works the same
way. For example, you lift a boss a little and move it so that half of
it hangs past the plate's side. Its wall runs on down to the plate's top
where the plate is below it, and the half past the side ends level with
the plate's top, with a flat underside. A floating boss with rounded
edges works too. If its foot is rounded, its wall runs on down to the
body and the foot is rounded again there with the same radius. Rounded
top edges stay as they are. MitCad refuses a pocket moved so deep into
the material that its wall cannot reach the surface again, with a
message that says why: it would leave a sealed hollow inside the body.

A single face of a boss can also move past the edge of its plate. For
example, select only the curved end of a boss and move it out over the
plate's side. The boss stretches: its sides and top follow the end, and
the part that overhangs the side gets an underside face of its own. If
the motion carries the whole boss off the plate, MitCad refuses it.

Sometimes the faces around cannot follow the motion without a face
vanishing, becoming whole or shrinking. Then the hole, pocket or boss
that the moved faces close together with the faces around them moves
with them. For example, move the wall and chamfer of a hole away from a
flat that cuts into the hole: the wall becomes a whole round, and the
flat becomes a small face below it. Offset Face does the same. A chamfer
offset past the wall it meets disappears, and the hole is filled where
the chamfer was. Where the faces close no such region, MitCad refuses
the motion and the panel says why. That also happens where a part of a
moved face would stay where it was.

Flat faces moved straight along their normal can also cross a step. For
example, the end of a raised block moves flush with the side of the base
under it, or past it so that the block overhangs. The faces around are
then trimmed where they meet. Flush, the end and the base's side become
one face. A distance that ends less than a millionth of a millimeter
from such a face ends exactly on it. Offset Face and Press Pull cross a
step in the same way.

Offset Face never gives a body whose moved flat face is not at the
distance you typed. Where the body built for the move would have it
elsewhere (for example a flat with a boss that reaches over its edge, or
a notch cut into its edge), the move is built the other way it can be,
and where that does not work either, the feature fails and says so.
A flat face moved out past the top of a ball beside it fails with a
message saying so: the ball's face cannot be extended that far to meet it
(a ball 50 mm across cut flat 15 mm above its center: its flat can move
out up to 10 mm).

A block standing on a curved face may have its end moved or offset past
the edge where that curved face runs smoothly into a flat face. Move Face
and Offset Face then trim the block by the body: its sides run down until
they meet the curved face and, past that edge, the flat face, so the
block stands on the flat face there instead of following the curved
surface on. Where nothing of the body lies below the moved end (moved off
the body's edge), Move Face and Offset Face fail with a message saying so.
Moves that keep the end over the curved face work as before.

Moving such a face into the material shortens the feature it ends. When
it passes into the faces the feature stands on, the feature ends there.
For example, the free end of a rib moved back into the curved wall the
rib joins cuts the rib back to the new end. Where the end passes into the
wall, the rib ends at the wall. The wall and the base stay whole. If the
whole end passes into the wall, the rib goes up to the wall.

A move on a complex body can take long to preview. Cancel or Esc ends
Move Face at once also then, and in Edit in Place too. The design stays as
it was before the command, with your earlier edits.

Rotate's ring turns about the axis that the faces turn about, as in
Move/Copy. So dragging the ring turns the faces the way the ring shows,
even about a circular edge.

The panel's note and the selection card of its timeline item say what
it moves, for example "MoveFace1: 2 faces of Body1, translate (-1.856,
0, -0.361) mm". A double-click on the item edits it. This also applies
to an item that the `.f3d` import made for a file's moved faces.

### Fillet

**Fillet** (F) rounds edges in sets. If you select a face, Fillet rounds
all the edges of that face, and **Topology** chooses among them:

- Rounded and Fillet: all of them
- Rounded: the outside edges only, such as the rim of a plate's top
- Fillet: the inside edges only, such as the foot of a boss that stands on
  the face

The edges are found again each time the design is computed, so an edge
that a later change adds to the face is rounded too. Topology is shown when
a set has a face. Edges you pick yourself are rounded with every choice.

Each set has its own Radius Type:

- Constant
- Chord Length: the width of the rounding across the edge
- Variable: a start radius and an end radius, and Mid Radii at
  positions from 0 at the start to 1 at the end. Add Mid Radius adds a
  row with Set, Position and Radius. In a narrow panel each of them is on
  a line of its own under the row's name. Tab moves from one field to the
  next. Round a closed chain (the rim of a hole, a loop rounded all
  round) the start and the end are the same point, so the start radius
  and the end radius must be equal; the radius then runs smoothly all
  round through the Mid Radii and back to the start. Along an open chain
  the radius runs smoothly through the Mid Radii and is level at both
  ends; a variable fillet imported from an `.f3d` design keeps that
  design's law instead, without a bend at the ends, also when you edit it.
  The start radius or the end radius can be 0 (type it, or step Radius
  and End Radius down to 0 with Up and Down, which stop above 0 under
  the other Radius Types): the rounding then narrows
  to a point on the edge there, for example Radius 0, End Radius 0 and a
  Mid Radius of 1 mm at Position 0.5 for a rounding that grows from
  nothing and back. With Tangent Chain off it stops at the end of the
  selected edges where its radius is 0, also where the next edge runs on
  smoothly; with only one radius 0 and no Start Vertex, that end is the
  one where the rounding starts by itself (Radius) or ends (End Radius),
  as the preview shows: to have the 0 at the other end, swap Radius and
  End Radius or pick a Start Vertex. Where the selected edges run on
  smoothly into an edge you did not select, a Variable rounding with both
  radii above 0 ends in a small flat face across the edge, with the radius
  it has there. Where that cannot be built, Fillet asks for a radius of 0
  at that end. Round a
  closed chain the 0 is the one point where the start
  and the end meet. Mid Radii stay above 0, and at least one radius must
  be above 0. To taper the rounding along a whole face, see below
- Asymmetric: a distance on each face. The first distance is on the
  Reference Face
- Spline: control radii along the chain. The Knots run from 0 to 1, and
  each end is repeated degree + 1 times. The number of knots is the
  number of control radii plus the degree plus one. If Knots is empty,
  the knots are evenly spaced, with a degree of 3 at most.
- Full Round: rounds a face away completely between its two side faces.
  You do not type a radius

The Radius field holds the first of these values.

**Continuity** is Tangent (G1), a circular rounding, or Curvature (G2):
the rounding also bends as little as the faces do where it touches them,
so that light runs over the edge without a visible line. **Tangency
Weight** (0.1 to 2) shapes a G2 rounding: larger keeps it closer to the
corner of the edge. A G2 rounding imported from an `.f3d` design keeps
that design's cross-section, a little fuller than MitCad's own, also when
you edit it. A Tangent set of a Constant radius or a Chord Length takes a
Tangency Weight too: at 1 it is the circular rounding; otherwise the
rounding touches the faces at the same lines but bulges towards the
corner of the edge (above 1) or away from it (below 1), as the weighted
roundings of `.f3d` designs do. Such a set cannot meet other rounded
edges at a corner where every edge is rounded. Weighted roundings that
run into one another (three that meet past a tip they consume) are cut
by one another where their shaped surfaces cross, as circular ones are;
weighted roundings of the valleys where tubes meet at a small facet run
on through it and meet one another there, as circular ones do. **Corner Type** says how roundings that meet at a
corner are joined: Rolling Ball, as a ball rolling over the edges would
round the corner, or Setback, where the roundings stop short of the
corner and a smooth patch closes it.

Where G2 roundings meet at a corner, for example the three edges of a
box's corner, and every edge there is rounded, the roundings stop
short of the corner and a free-form patch closes it, curvature continuous
to them, to the faces and in itself. A G2 corner is never a ball: with
Rolling Ball the roundings stop as close to the corner as the patch
needs (1.5 times as far as the roundings reach on a face there, less on a
short edge), with Setback 1.5 times the largest radius from it. The
patch is one face for each face at the corner. Where a G1 rounding meets
a G2 corner, the patch is only tangent continuous to it; the feature's
details say so. A G2 corner needs flat faces and straight edges at the
corner, all of them outside edges or all inside edges; otherwise the
fillet fails with a message that says why, and the corner is highlighted
when you point at the message. Where an edge at the corner is not rounded,
for example only the two top edges of a box's corner, each G2 rounding
runs on to the face beyond and the two meet in a sharp crease that
carries on the edge you left sharp, as G1 roundings do there. Asymmetric
roundings cannot meet other roundings at a corner where all its edges
are rounded.

**Setback Corners** sets how far from a corner the roundings stop, one
corner at a time. The list is shown when Corner Type is Setback or a set
is Curvature (G2). Click **Add Corner** and pick a vertex where three
or more of the rounded edges meet. The Distance starts at the distance
MitCad works out for that corner, for example 4.5 mm for 3 mm roundings,
so adding the row changes nothing. Type another distance, a parameter or
an expression: the roundings at that corner then stop that far from the
vertex along each edge, and the other corners keep their own distances.
Remove the row to go back to the worked-out distance. OK is refused, and
the design stays as it was, when the distance is too small for the
roundings to meet before it, longer than an edge or a rounding at the
corner, when the setbacks at the two ends of an edge leave none of it
between them, or when the corner's patch cannot be built. The message
says what is wrong, and the corner and the edge are highlighted. With
edges picked on several bodies, a row on any of them starts at its
corner's worked-out distance.

**A radius that tapers along a face**, large at one end of a wing or a
flap and small at the other: pick the face in Edges, set Radius Type to
Variable, and pick a corner of the face as Start Vertex, at the end where
the rounding is to be large. Radius is the size at that end and End Radius
the size at the other end. The longest side from the corner you picked
gives the direction. Both long sides narrow the same way, and the short
sides keep the radius of their end, so the roundings that meet at a corner
have the same radius there. Where the long sides run into each other round
the thin end, as on a wing with a blunt trailing edge, both are to be small
there. Without a Start Vertex MitCad chooses the end where each side starts,
so the sides may taper opposite ways.
Mid Radii are at their positions along the face. Fillet refuses a corner that is not at an end of the face, a face
whose two sides at the corner are equally long, and a face with a round
hole among the edges to round: pick the edges themselves then. A face with
one smooth rim all round has no ends, so there the two radii must be equal.

The face may narrow to a point, and the radius may be larger than the face is
wide, also with a Constant radius: the roundings of its sides then cut each
other, and the face vanishes between them. Where the two long sides run into
each other round a thin end, as at a wing's blunt trailing edge, a Constant
radius may also be much larger than that end's bend: the two roundings meet in
a ridge along the middle and run out at the thin end. MitCad needs several
seconds for it. All edges of the face must be outside edges, rounded with one
radius, and the face may have only one such end. At any other bend, and with a
Variable set, the radius must not be larger than the bend: the message
tells the largest one that fits. A Variable set can be small at that end and
larger elsewhere, also at a blunt thin end.

**Full Round** works out the radius for you. Pick the two edges of the
face that you want to round away, one on each side of it. MitCad finds
the circle that touches both side faces and the face between them, and
rounds both edges with that radius. The two roundings meet on the face,
so the face is gone. With an angled side, such as a chamfer or a slanted
cut, the radius is not half the face's width. When you change the
chamfer or the cut later, the radius changes with it. The panel hides
Radius for a Full Round set. A face picked into Edges is not taken: the
status bar asks you to pick the face's two edges instead. The fillet
fails with a message if the edges do not lie on two opposite sides of
one face, or if the face narrows or its side faces taper along the
edges, so that the radius would change along them.

You can also round a plate all round its rim yourself where its outline is
a smooth chain of lines and arcs: pick its top face and its bottom face
with a radius of half the plate's thickness, in one
Fillet or in two Fillets one after the other. The two roundings take the
side faces away and meet halfway up, at the radius you typed, also where
the outline's corners are themselves rounded with that radius (each
corner then becomes a piece of a ball).

An edge can be an outside edge in some places and an inside edge in
others, its two faces tangent where it changes: the rim where a loft
from a circle to a long slot meets a cylinder pulled from its circle
end, for example. The side of the loft flares out beyond the cylinder
toward the ends of the slot and draws in toward its flat sides. Fillet
rounds such an edge on both sides. The rounding gets narrower toward
each point where the faces are tangent and ends there in a point. The
rounded faces of the edge are named after the edge, one piece each.

*All Edges* rounds every edge of a body. Turn it on, then select the
body in the Body field that replaces Edges. The fillet also rounds the
edges that you add later, for example when you change a sketch. A fillet
with All Edges has only one set. Chamfer has the same option.

A rounding or bevel as large as the face beside it takes that face away:
a chamfer of 2 mm on the inner top edges of a wall that is 2 mm thick
and 2 mm high meets the outer wall and the floor at one edge each. A
fillet as large as the side face below its edge is high, so that it ends
on that face's lower edge, is made the same way as one wider than the
face (below). A fillet or chamfer that ends against a wall standing
out beside its edge (a band in a bore, flush with the top, the rim's
chamfer ending at the band's end) ends on that wall's plane, the wall
growing out to meet it. A fillet of an edge that ends where a second block
begins, set back from the edge (or lower) by less than the radius, ends
on the plane where the second block begins too: the second block stays
whole, and a small wedge of its end stays bare beside the rounding's end.
Where the edge instead crosses the second part at a slant, so that the
rounding carried on along the edge's line would cut less and less of it
and die out (a tooth's tip cut by a slanted facet whose edge with the
stem's sloping top is rounded, the top going on over the stem past the
tooth's sides), the fillet runs on past the edge's end between the two
faces as they go on, as far as it takes material: it takes a thin sliver
off the stem's top edge and stops where its contact leaves the stem.
An inside fillet does the same where the floor it runs along goes on
through the wall at the edge's end: a channel's floor and wall rounded up
to an end wall with a slot that reaches the floor, a narrow gap and a
block beyond. The rounding runs on straight through the slot, over the
end wall's top and across the gap up to the block, and is joined with
them. Where the slot stops short of the floor, or where the wall beside
the rounding ends at the end wall (a thin rib with a gap behind it), the
rounding ends against the end wall.
A fillet that ends against a dome ends on the dome's sphere the same way:
on a body of three overlapping rods with rounded ends, the valley between
two rods (its straight edge and the arc between their domes) rounded up
to the point where the three domes meet ends against the third dome,
which cuts it off and stays whole, also with Tangent Chain off.
A fillet of a straight inside edge that ends where two flat faces meet,
both standing across the edge (a boss's flat end and the slanted end of
the bar it stands on, meeting along the boss's foot), ends on the face
that the edge meets more squarely, and the other face's plane bounds it
too. Where the bar's end lies inside the boss's end, the rounding is cut
back to the bar's end over the bar. Where the bar's end reaches past the
boss's end, the rounding is carried on down to the bar's end over the
bar and cut back to that end's plane over the boss.
Only if the geometry kernel cannot make such a fillet or
chamfer at its size that way either,
MitCad makes it 0.1 % smaller and removes the narrow strip that this
leaves; a strip along a long chain of edges (more than 16 faces beside
it) stays, a thousandth of the size wide. This is done only for a size that
fits: a radius or distance a little larger than the faces have room for
fails, and the message gives the largest size that fits, for example "at
most 10 mm fits". Point at the message to highlight the face. The panel and the feature's
details then show this as information, not as a warning. A strip beside
the corner of a rounding as round as the corner it runs round (the
corner's radius the same as the rounding's) also stays; the feature then
has a warning that it leaves a sliver, and the sliver is marked in the
view.

A rounding or bevel wider than the face beside its edge takes that face
away too. It is built at the size you typed, measured from the edge you
picked, as if the narrow face went on past its far edge; the face beyond
the narrow face then grows out (or is cut back) along its own surface
until it meets the rounding or bevel. An earlier rounding beyond the
narrow face that stands clear of the new rounding stays whole and cuts
it off at the far edge, and the rounding still ends on its edge's end
faces where the faces beyond them slant. This holds for fillets and
chamfers, on outside and inside edges, and for flat and curved narrow
faces. (Where the geometry kernel itself rounds such an edge, the
rounding rolls along the narrow face's far edge or runs onto the face
beyond, and that shape stays.) A fillet of an outside edge beside a
narrow ledge whose face beyond rises from it, such as a ledge before a
spike's foot, is tangent to the face beyond instead: the face beyond is
carried on down to the edge's other face and the rounding touches both.
If the face beyond cannot meet it, or the rounding or bevel would
reach past that face as well, the fillet or chamfer fails and the
message says that it is wider than the face beside its edge, which it
would take away; the edge and the faces are highlighted when you point
at the message.

The same holds where the edge crosses a narrow part at a slant and both
faces beside it end in a point on that part's sides, for example a
tooth's tip cut by a slanted facet whose edge with the tooth's top is
rounded wider than the facet and the top are there. The rounding then
runs on along the edge past its ends, between the two faces as they go
on, and the tooth's sides cut it. Most of the facet goes under the
rounding, and only a sliver of it is left at the tip.

An edge can also end in a point where an earlier fillet takes its place,
for example the edge of a slot's ceiling beside a wall whose corner at the
slot's end is rounded already. The rounding then rolls on past that point,
at the size you typed, until the earlier fillet is as wide as it is, and
the earlier fillet cuts it off there.

The face beyond the narrow face can itself be too curved for the
rounding to touch, for example an earlier rounding of the same radius on
the narrow face's other edge (a tip narrower than the two roundings
together). The rounding then rolls on over it onto the next face and
takes both the narrow face and the earlier rounding away, which lie
under it, even where the earlier rounding reaches farther from the edge
than the rounding's size. A fillet or chamfer that would take away a
face it does not cover, such as a wall it cuts through, still fails with
the message above.

A narrow face that ends in a point at both ends, a sliver between two
curves such as the top of a low boss or the ceiling of a shallow pocket
cut across a round wall, is carried on past its far edge as above where
the rounding can be built so (the end cap of a shallow groove rounded
wider than it is high, for example). Where it cannot, a fillet wider
than such a face rolls its ball along the face across the edge and
rests it on the narrow face's far edge, so the rounding runs from its
contact on that face straight to the far edge. Towards the narrow face's
ends the ball rises until it lies level with the narrow face, and the
rounding ends there; the wall the boss stands on (or the pocket is cut
into) cuts off what the rounding adds or removes past the narrow face's
ends. This holds for inside and outside edges whose face across is flat
or cylindrical.

A face beside the edge that is no wider than 0.01 mm anywhere is not a
real part of the design. Such a sliver can remain when one body is joined
to another whose outline almost matches it, for example a few
micrometres of a tube's flat end left between the end's rim and a
joined cylinder or sphere. If the rounding or bevel cannot be built with
the sliver there, Fillet and Chamfer close the sliver up first: its sides
become one edge, within the same 0.01 mm the import allows. The edge you
picked beside it then runs between the faces on either side of the
sliver, and the rounding or bevel is built along that edge.

Where the two faces on either side of such a closed-up sliver run almost
tangent (a few degrees apart), they do not really meet along the new
edge. They only touch within that 0.01 mm. A rounding there would have
to touch one face outside its boundary, so the rounding fades out along
that edge: the edge stays sharp, and the rounding ends in a point at
each end of it. The rest of the chain is rounded as usual. Leaving that
edge sharp changes the shape by far less than 0.01 mm, because the faces
are nearly tangent there.

When one fillet rounds both edges of a face, one an inside edge and the
other an outside edge, and each rounding alone is exactly as wide as the
face (for example a boss 3 mm high whose foot and top edge are both
rounded with 3 mm), the inside rounding is made first and takes the face
away. The outside rounding then rolls along the boss's top and the inside
rounding, so the section is an S. Its lower curve is the full inside
rounding, and its upper curve is shorter than a full rounding of the top
edge would be.

A square notch cut into the edge of a face (a block's top, or the top of
an extruded outline), its side walls shorter than the radius, is rounded
with the rest when you fillet the face's outer loop with the notch's
edges: each edge gets its rounding, and the
roundings meet at the notch's corners as at any corner of two rounded
edges, the rounding along a side wall running back past the wall's end.
This also holds with a variable radius, and on a cylinder's top, where
the side walls' roundings would run past the rim and the rim's own
rounding cuts them off. Where the notch is cut through a hollowed body's
wall into the hollow, its back face is only as high as the top is thick;
a rounding larger than that takes the back face away and meets the
hollow's ceiling, as described above for a face narrower than the
rounding.

A round notch cut into the rim of a cone's or cylinder's top is chamfered
with the rim when you chamfer the rim and the notch's edge together, also
when the chamfer is wider across the top than the notch's radius: the two
bevels meet in a miter at the notch's corners, also on a cone where the
notch lies right beside the line where the side's surface closes on
itself, or over that line's end. With the notch a little further from
that line, about half the bevel's width, the chamfer can still fail. The
cone's rim chamfered without the notch's edge, wider across the top than
the notch's radius, runs on across the notch as one bevel that the notch's
wall cuts; a chamfer exactly as wide as the notch's radius, and the rim
alone with the notch beside that line, still fail.

A body rounded all round often keeps only a small flat face at the end of
a straight edge, which then curves away into a rounding. A fillet or
chamfer of that edge so wide that it touches neither face beside its edge
fails, and the message says that it is wider than the body there and
gives the largest radius or distance that fits. At exactly that largest
size the fillet or chamfer takes both faces beside its edge away and is
built at its size.

The end of a shallow round groove (a circle swept along a line or an
arc, ending in a flat end cap) rounded with a ball-mill radius is such a
case: the edge between the end cap and the groove's floor, rounded wider
than the end cap is high, takes the end cap away, and the groove ends in
a ball shape cut by the top face. Below the radius of the groove's
circle the rounding is a ring round the groove's axis; at exactly that
radius (within a millionth of a millimeter) it is a piece of a sphere of
that radius, its center on the groove's axis (or its path, along an
arc) that radius from the end cap. A larger radius fails: no ball of
that radius fits in the groove, and the message says so, the edge
highlighted.

Where the roundings of two edges of a narrow face together are wider
than the face, they would meet beyond each other and the face would
vanish under them. Where the narrow face lies between two parallel
faces, for example both rims of a plate's side, the face's two edges
meet it at the same angle and the edges at its two ends are not rounded
in the same fillet, the two roundings meet on the face's middle line at
every radius above half the face's width: each stays tangent to its own
face beyond its edge and passes through that line, so that the plate
ends in a point in its middle, the same whichever edge you select first.
The shape changes smoothly as you change the radius. On a plate 2 mm
thick rounded with 1.5 mm, each rounding starts 1.41 mm in from the side;
with 3 mm, 2.24 mm.

Where such a pointed side meets another rounded edge at a corner and the
third edge there stays sharp, for example both rims of a plate's side and
the upright edge at its end, or the rims of two sides that meet at an
upright edge you leave sharp, each rounding is built against the
original faces and the results are cut by each other at the corner. The
result is the same whichever edge you select first and stays within the
plate. Where every edge at such a corner is rounded, for example the rims
of two sides and the upright edge between them, or all twelve edges of a
plate, the pointed side goes on round the rounded corner: the same
pointed section, swept round the corner's rounding, as an ordinary
rounding's section is swept round into a ball-shaped corner. On a plate
2 mm thick with every edge rounded with 2 mm, the top and the bottom
roundings meet in the plate's middle all round its outline, and the top
face keeps corners rounded with 0.27 mm. This needs the sides at right
angles to the plate's top and bottom, the rims along the top rounded
with one radius and those along the bottom with one, and the upright
edges rounded with a radius larger than how far the top and bottom
roundings reach in from the side (1.73 mm on the plate
above); where that is not so, the fillet fails, saying how wide the face
is and the largest radius that fits (1 mm on a plate 2 mm thick), the
edges highlighted while the pointer is over the message.

When the sides are rounded one after the other, round the top and bottom
edges of one side of a 2 mm plate with 2 mm, then those of the next side
with 2 mm and Tangent Chain off: only the straight edges are rounded,
and each rounding ends against the first one, leaving a crease at the
corner. With Tangent Chain on, each edge's chain runs on into the curved
edge it shares with the first rounding, and the two new roundings meet
in the plate's middle along the whole chain, at the corner as two pieces
of a ball of 2 mm meeting in a quarter circle in the plate's middle, with
no crease between the sides.

A fillet never returns a body that is left open, nor one whose roundings
meeting on a narrow face's middle line would not meet cleanly: the fillet then fails in
words, with the largest radius that fits where a narrow face is the
cause, and the edges concerned are highlighted while the pointer is over
the message. Two roundings that reach in across the face by different
amounts (different radii) do not meet on its middle line: the rounding of
the edge selected first is whole, and the other one rolls on the line
where the first touches the face. Fillets saved with an earlier version, and fillets of imported
designs, keep the shape they had where the two roundings of a plate's
side are between half and the full thickness: the rounding of the edge
selected first is whole, and the other one rolls on the line where the
first touches the face. Editing such a fillet of your own gives it the
middle line; the fillets of imported designs keep the shape of the bodies
stored in the file. A fillet whose edges would end away from the points
where they meet fails in words, whichever shape it keeps, also where no
face is narrow: a saved fillet that built so in an earlier version now
fails, and editing it gives it the middle line. A fillet of an imported
design keeps such a result as the file's bodies have it, and its
information says so. In other cases the geometry kernel can build such
roundings only sometimes. When it cannot, the error says, with the face
and the two edges highlighted, how far each rounding reaches into the
face and how wide the face is,
and the largest radius that fits both, for example "the roundings of the
edges reach 1.73 and 0.577 mm into a face between them, which is only
1.51 mm wide there; the largest radius that fits both is 0.652 mm". An
eave 1.5 mm wide with an acute edge at its tip is such a face for a
radius of 1 mm: the rounding of the acute edge would run over the whole
eave, and the other edge, which meets the eave at a wider angle, cannot
be rounded up to the eave's middle line, so the fillet fails. Use a
smaller radius, or leave one of the two edges out of the fillet: the
acute edge alone can be rounded over the whole eave. Where two roundings
reach across such a narrow face between two parallel faces, for example
a plate's side, or where the rounding of one edge runs up to the other,
as on the eave, a fillet never leaves one of their edges sharp without
saying so: where the rounding of a selected edge cannot be built at all,
the fillet fails, the edge highlighted. Edges with nothing to round are
not counted, for example a seam or an edge between two faces that meet
smoothly.

An edge can bend more tightly than the rounding is wide, for example the
top edge of a wall shaped like a wave, rounded with a radius larger than
the radius of the wave's crests. Where the rounding touches the top
face, its line would then fold back over itself at each crest. MitCad
builds the rounding in pieces there: the rounding along the edge up to
the place where those lines cross, and a separate face across the crest
that fills the gap between the pieces. You see seam lines on the
rounding where the pieces meet.

At a difficult corner, the geometry kernel can build a fillet or chamfer
whose corner folds back on itself or ends in a spike. A rounding of
convex edges only takes material away, so MitCad looks at the faces that
the fillet or chamfer made. If one of them reaches out of the body (or,
for concave edges, into it) farther than 3 % of the radius, the feature
keeps its result and shows a warning that says what is wrong and how far
it reaches, for example "The corner of the fillet reaches 0.035 mm out
of the body … Check the result." Smaller deviations, which cannot be
seen, give no warning. Hold the pointer over the warning (in the
command's panel, on the Timeline, in the Browser or in the message
band): the view paints the faces and the point it is about, until the
pointer moves away. Check the result there; a smaller radius often gives
a clean corner. If the result is not a valid solid at all, the error says
which corner or face is at fault, and the pointer over it paints that
place too. A chamfer whose bevel would cross itself round a rounded
corner smaller than the bevel is refused before it is built (see
[Chamfer](#chamfer)).

A fillet or chamfer of a hole's rim that runs over a neighboring face is
built as a ring about the hole's axis. That is no warning by itself: only
a rounding that leaves an edge or a sliver on the face it runs onto
warns.

In Fillet and Chamfer, click a selected face or edge again to remove it,
including while the preview is visible. The Edges input's ✕ clears that
input; a list item's ✕ removes only that item. Near a selected face's
boundary, the hover and click still target its edge. Click the face's
middle to remove the face.

Fillet and Chamfer also take edges and faces of several bodies of one
component at once, in one set or in sets of their own, also when you
select them before you start the command. The preview shows every body
rounded or beveled, and the panel says that OK adds a fillet (or a
chamfer) to each of the bodies. OK adds one Fillet or Chamfer to the
Timeline for each body, each with the sets that reach that body and their
values, so that you can edit each of them on its own later. One Undo
takes all of them back. When the fillet of one body cannot be made, the
message starts with the name of that body, OK stays off and your
selection stays for you to correct. A set with a Reference Face or a
Start Vertex takes the edges of one body only: give each body a set of
its own. When you edit one of these features, it takes the edges of its
own body only.

Each set has arrows in the view, on its first edge. The arrows drag the
set's own values, as the fields do. The arrow of a constant Radius
points into the rounding.

A chain of edges may run round and end at the point it started from,
where its faces come tangent: the junction of a cylinder lying across a
wall whose top the cylinder's top just touches, round under the cylinder
from that point back to it. Fillet rounds such a chain; the rounding
narrows to nothing at that point from both ends.

A new fillet starts with the Radius of your last fillet, in any design:
the value that the first set had when you clicked OK. The first fillet
starts at 2 mm. If the remembered Radius is an expression that names a
parameter the design does not have, the fillet starts at 2 mm instead.
In a design with another unit the remembered Radius starts at the same
length in the unit of that design: a 2 mm radius is 0.0787401575 in in a
design in inches. A Radius that you typed with another unit than the
unit of its design, such as 5 mm in a design in inches, stays as you
typed it. When you edit a fillet, its own values show, and neither the edit nor
Cancel changes the remembered Radius. MitCad keeps the value on this
computer, not in the design.

### Chamfer

**Chamfer** bevels edges in sets, in the same way as Fillet. Its Corner
Type sets what occurs where three beveled edges meet:

- Chamfer: a small face of its own
- Miter: the bevels continue until they meet
- Blend: a smooth patch

With Blend, **Setback Corners** sets how far from a corner the bevels
stop, as in Fillet. The worked-out distance is twice the bevel's distance.
A longer one moves the patch away from the corner.

The panel's **Type** is Edge for all of the above. With Type **Vertex**, Chamfer cuts
corners off instead and leaves the rest of each edge sharp, a corner break
on a machined, cast or printed part. Pick one or more vertices of one
body, a row each (Add Vertex). Each vertex must be an outside corner where
three straight edges and three flat faces meet. A row's **Distances** is
Equal Distance, one Distance along each of the three edges, or Three
Distances, D1, D2 and D3: the view labels the vertex's edges D1, D2 and D3,
and each distance has an arrow along its edge. The corner is cut by the
triangle through the three points at those distances from the vertex; the
triangle becomes a new face. To give several vertices the same size, type
one parameter name or expression in each row. The cut must stay at its
corner: it may not reach the edge's other end, another face or edge of
the body (a hole beside the corner), or the cut of another vertex, and
two vertices at the ends of one edge must leave some of the edge between
them. Otherwise the chamfer fails, the message says why, the vertex and
the edge, face or other vertex it is about are highlighted when you point
at the message, and the body stays as it was. Inside and mixed corners
(such as the inside corner of an L shape or the bottom of a pocket),
curved edges or faces, and vertices where more or fewer than three edges
meet (a pyramid's tip) are refused. An edit keeps the chamfer's Type.
A pattern or mirror with a Type Vertex chamfer among its features cuts
the same corners off its copies, with the same distances: the copies'
corners where the copied features are, or, when the chamfer is patterned
alone, the body's corners where the moved corners land. A copy that has
no corner there is left out, and the pattern's warning says so.

Each set has arrows in the view, on its first edge. The arrows drag the
set's own values, as the fields do. The arrow of an Equal Distance
points into the middle of the bevel. With Two Distances or Distance and
Angle, the arrow of Distance runs along the face that Distance is
measured on. That face is the Reference Face, or else the edge's first
face. Flip takes the other face. The arrow of Distance 2 runs along the
other face. You type the angle.

With Tangent Chain off, the bevel ends at the ends of the edges you
select, also where the next edge continues them smoothly. For example,
take a top whose rim is rounded, with a notch cut into the rim. Select
the top's outer edges with Tangent Chain off. The bevels of the notch's
sides then end where the sides meet the rounding. There they meet the
bevel of the rim. The edges of the notch's walls below the top stay
sharp. Where a notch side on the top is about as short as the bevel is
wide, or shorter, the chamfer fails and the message names the corner.

With Tangent Chain on, the bevel follows the chain round rounded corners,
such as the rounded edges of a slot cut into a cylinder's rim. On a flat
face beside the chain, the bevel's line runs round such a corner nearer
to the corner's center than the edge does. Where the bevel reaches
farther along that face than the corner's radius, the line would cross
itself, and the bevel would fold over into spikes and thin faces. Such a
chamfer fails. The message says that the chamfer is wider than the
rounded corner its edges run round, and gives the largest distance that
fits in the design's length unit, for example "at most 2 mm fits". With
Two Distances or Distance and Angle, it also says which value that is
("as Distance", "as Distance 2"). Point at the message to highlight the
edge and the rounded corner. A distance equal to the corner's radius, or
smaller, builds. A fillet of such a chain is built: its rounding goes
round the tighter corner. A chamfer of inside edges round such a corner,
such as the foot of a pocket's walls with rounded corners, is mitered
there.

A chamfer may be wider than a face beside its edge, such as a narrow
ring between a hole's rim and the cone of a thread's end chamfer. It is
built at its full size: the bevel goes on past the narrow face and is cut
by the faces beyond it, and the narrow face vanishes where the bevel is
wider than it. Where it stays narrower, the face stays. Where a wall rises
past the narrow face (also past a curved one, such as a flange below a
cylinder's band), the bevel ends at the narrow face's edge and the wall's
faces continue down to it along their own surfaces, a thread's flanks
too. Where such a chamfer meets other chamfers at a corner, the corner is
built as without the overflow. A chamfer of an inside corner, such as the
foot of an octagon standing on a disc, adds material: where it runs past
the narrow face beside it and the face beyond falls away, the face beyond
cuts it, so it never hangs out past the body's edge. That holds also
where the octagon's corners lie on the disc's rim, so that each narrow
face between a side and the rim ends in a point at the corners: a chamfer
as wide as such a face at its middle, or wider, takes the face away, and
the disc's side grows up to meet the chamfer. A strip of the face
narrower than 0.1 % of the chamfer, left where the chamfer is that little
narrower than the face, is taken away with it. Where the chamfer is
exactly as wide as the narrow face at one place, so that the face would
end in a point there, the chamfer fails and the error says where; a
slightly smaller distance builds. A chamfer is never made smaller than you
asked: where it cannot be built, the error says that the chamfer is wider
than the face beside its edge and would take that face away, but cannot
meet the face beyond it; the edge, the narrow face and the face beyond it
are highlighted, and at a corner the error names the corner types that
would build it. A fillet wider than the face beside its edge is built
the same way. The message starts with these words; what the geometry
kernel reported is kept for the details only.

Where a body touches itself along a line (two triangular blocks joined on
top of a block, their shared corner on the block's end face, so that
their inner walls meet in a corner standing on that face), the end face
is one face with the corner's line drawn on it, and the corner edge and
the floor edges beside it can be rounded or chamfered like any other
edges. Rounding or chamfering edges elsewhere on such a body leaves the
faces at the line as they are: a slot whose end touches a rounded
corner from inside keeps the corner's face split where the slot touches
it.

A chamfer whose band on a face beside its edge reaches a boss or a
pin standing on that face fails at once: the bevel would cut away the
material under the boss's foot, and the boss with it. This holds on flat
and curved faces (a boss on a cylinder's side within the bevel of its
rim) and for a boss whose foot is rounded. The message says
that the bevel runs into material standing on the face beside its edge
and would cut it away, how far that material stands from the edge and how
far the bevel reaches along the face; the edge and the boss's face are
highlighted when you point at the message. A smaller distance on that
face, or the chamfer made before the boss is added, builds.

A fillet whose rounding reaches such a boss is built as if the boss were
not there, and the boss is kept whole, its sides grown down to meet the
rounding. Where that cannot be built, the fillet fails at once with the
same kind of message (the rounding runs into material standing on the
face beside its edge); a smaller radius, or the fillet made before the
boss is added, builds. Where the boss's foot is rounded and that
rounding touches the edge (at one point, say), the fillet's rounding
first rolls on from the face onto the foot's rounding, as onto a face
that goes on from it; only where that cannot be built does the fillet go
on as above. Material that runs on past the rounding's reach into more
of the body, such as ribs on a post under a cap whose rim is rounded,
counts with only the parts that stand within that reach: each rib is
kept whole, its side grown to meet the rounding, and the post behind the
ribs stays as it is.

A chamfer can also bevel the smooth edge between a fillet and the face it
runs into, such as the edge between a cylinder's top and the rounding of
its rim. The bevel joins the points at its distances on the two faces: on
the rounding, or past it on the face beyond when Distance 2 reaches
farther than the rounding is wide (a domed cap's rounded rim chamfered
onto the dome). Such edges may meet at corners: the whole loop of a
block's top whose edges were filleted can be chamfered in one Chamfer,
the bevels meeting in a miter at each corner of the top.

A new chamfer starts with the Distance of your last chamfer, in any
design, as a new fillet starts with the last Radius. Distance 2 and
Angle start with the values of the last chamfer that had them. The first
chamfer starts at 1 mm and 45 degrees.

### Router Edge

**Router Edge** (Modify group, beside Fillet and Chamfer) cuts a router
bit's shape into a body, exactly as the bit cuts it: a molding along an
edge of a board, or a groove anywhere on a face.

1. Select the **Face** the router sits on, for example the top of a
   board. The bit stands square to it.
2. Choose **Along**:
   - **Edges**: select edges of that face. The bit's bearing runs along
     the side below each edge, as with a hand-held router.
   - **A Path**: select lines and arcs of a sketch drawn on the face (or
     on a plane parallel to it). The middle of the bit follows them.

   Until you have selected them, the panel says in gray what to select
   next ("Select edges of the face."); that is not an error. Edges of
   another body than the face's are refused with a message in red.
3. Choose the **Profile** of the bit and type its sizes:
   - **Roundover**, **Cove**, **Ogee** and **Bead** by their **Radius**
     (a bead also has a **Quirk**, the small step beside the round). An
     ogee is a roundover and a cove one above the other.
   - **Chamfer** by its **Diameter** and **Angle** (45° to start with).
   - **Straight** and **Dovetail** by their **Diameter** and **Cutting
     Length**; a dovetail bit is widest at its tip, its sides at the
     **Angle** (14° to start with).
   - **Custom**: draw the bit's half profile as straight lines in a
     sketch, its axis on the sketch's vertical axis, and select them as
     **Profile Curves**. Lines can be drawn in any order; the lowest end
     is the tip of the bit. Change the sketch and the cut follows it.

   Instead of typing the sizes, choose a router bit of the design's
   machines or of your tool libraries as **Tool**: it fills in the
   profile, its sizes and the bearing (refer to
   [Where CNC items live](appearances-and-rendering.md#where-cnc-items-live)).
4. Along edges, type the **Bearing Diameter** (0 for a bit without one).
   A roundover, cove, ogee or bead goes as deep as its profile is high; a
   chamfer, straight or dovetail bit, and every bit along a path, goes
   the **Depth** you type below the face.
5. Along a path, choose the **Ends**: **Through** runs the cut out of the
   board, **Stopped** ends it with the round shape of the bit, at both
   ends or only at the start or the end.
6. Click **OK**.

Along the edges all round a face, the profiles meet in a miter at the
outside corners, as a bit running round the corner leaves them. At an
inside corner the bearing stops where it touches the next side, straight
or round, and the bit leaves its own round there. The groove of a Wood
Joint's Sliding Dovetail is routed the same way: where it ends inside the
board, it ends round as the dovetail bit leaves it. A cut that the bit cannot make is refused
in words: a cut deeper than the bit's cutting length, a round edge
tighter than the profile, a path not parallel to the face. The bits of
the tool library (Machines and Tools…) can be router bits with the same
profiles.

**Example: a sliding dovetail groove in a board.** Make a board 400 × 250
× 22 mm. Sketch on its top a line across it, from the front edge to 20 mm
before the back edge. Choose Router Edge, select the top as the Face,
set Along to A Path and select the line. Choose the Dovetail profile with
a Diameter of 14 mm, an Angle of 14° and a Cutting Length of 12 mm, type
a Depth of 8 mm, and set Ends to Stopped at End. Click OK: the groove
runs out through the front edge and ends 20 mm before the back with the
round shape of the bit. For the matching board, use Wood Joint (Build
tab, Connect group) with the Sliding Dovetail type.

**Example: a rounded table top.** Select the top of the table top as the
Face, set Along to Edges and select its four top edges. Choose Roundover
with a Radius of 6 mm and a Bearing Diameter of 12.7 mm. Click OK: the
four edges are rounded, and the rounds meet at the corners.

**Milling it on a CNC router.** **Router Edge Milling** (CNC tab, 2D
Milling group) cuts a Router Edge on the machine with the same bit, so
you choose nothing twice. Add the bit to the machine's tools first
(**Machines and Tools…**, a router bit with the same profile, sizes and
bearing) and make a setup ([CNC machining](make.md#cnc-machining)) whose top
faces the router. Choose Router Edge Milling, pick the **Router Edge** in
the panel (the last one made is chosen to start with) and leave **Tool**
at *The Router Edge's bit*: MitCad takes the matching bit from the
machine. Along edges the middle of the bit runs the bearing's radius out
from the edges, rolls round the outside corners and stops where the
bearing touches the next side at an inside corner; along a path it
follows the path. The bit goes down at the start, cuts along and comes up
at the end, run on past a free end until it is clear of the board.
**Step Down** cuts the depth in passes; empty, it cuts at once. A dovetail
bit always cuts in one pass: its sides undercut, so a pass above the
depth would cut the groove too wide. When the bit is not the Router
Edge's, Generate says so; editing the Router Edge marks the toolpath out
of date.

### Shell

**Shell** hollows a body. In *Faces/Body*, pick the faces to remove:
they become the openings. Pick the body instead (its row in the Browser;
a click in the view picks a face) for a closed void inside
it. *Direction* puts the wall inside the body (*Inside Thickness*),
outside it (*Outside Thickness*) or both. *Shell Type* Rounded rounds the
outer corners of an outside wall; Sharp keeps them sharp. The faces of
the body keep their names, so later features on them still find them.

With *Tangent Chain* on (the default), the faces joined to a removed face
through smooth edges are removed with it. A rounding along even one edge
of that face joins it smoothly to the side beyond, and the side's own
roundings may join it to the rest of the body. For example, a block with
rounded vertical edges and a small rounding along one bottom edge loses
its sides and top together with its bottom. The shell then removes far
more than you picked, or is refused when that would be every face. Turn
*Tangent Chain* off to remove only the faces you pick. The message says
when the chain is the cause: it reached every face, or it took most of
the body's faces and the wall could not be built on the few left (moving
the pointer over the message paints those faces). On a body with all its
edges rounded the chain usually reaches everything: turn it off there.

Faces can have a wall of their own thickness: under *Own Thickness*,
click *Add Faces*, pick the faces in the new row's *Faces* and give their
*Inside Thickness* (and *Outside Thickness*, as *Direction* has them).
Each row is a group of faces with one thickness; the other faces keep the
shell's. For example, a box shelled 2 mm with its top open and its
bottom in a row at 5 mm gets a 5 mm bottom and 2 mm sides. The
thicknesses are parameters like the shell's own, so editing them (or the
shell's thickness) rebuilds the shell. Faces that meet smoothly get one
wall: with *Tangent Chain* on, the faces tangent to a face in a row take
its thickness; with it off, or where two such faces are in rows of
different thicknesses, the shell is refused. To give a pot with a rounded
bottom edge a floor of its own thickness, put the Shell before the Fillet
in the timeline, while the bottom still meets the side at a sharp edge.
A Rounded wall rounds from
one thickness to the other where walls of different thicknesses meet: a
box shelled Outside 2 mm with its bottom at 5 mm gets roundings along the
bottom's edges that run 5 mm down and 2 mm out, tangent to the bottom and
the sides, and rounded corners to match. Such a rounding is built along
straight edges between flat faces (or along a cylinder's length), along a
round rim on a flat end, and at corners where three walls meet square to
each other; elsewhere (for example a corner where a leaning side meets the
bottom) the shell is refused and asks for one thickness or Sharp. When
the walls around a face cannot reach its own thickness (a bottom thicker
than the box is high), the feature fails and paints that face when you
move the pointer over the message. A thickness exactly as large as the
body is deep there works: a flange 8 mm high with its bottom open and its
top in a row at 8 mm becomes solid down to the opening, with the shell's
2 mm walls elsewhere. The flange's side then has no wall of its own
behind it: the top's wall fills the flange, which is just the wall you
asked for, so there is no warning. A thickness larger than
that (8.01 mm on the flange 8 mm high) would put the inside of the wall
past the open bottom: the shell fails, the message says how much deeper
than the body the wall reaches through the opening, and moving the
pointer over it paints the face and the opening. The thickness you typed
stays in the feature, so you can edit it down.

A part of the body that is no thicker than the wall stays solid, and the
cavity is only where the wall fits. For example, a cap with a flange
2 mm thick, shelled 3 mm from its open bottom: the cap becomes a cup with
3 mm walls, the cavity goes through the flange, and the flange stays
whole. A plate, a fin, a sleeve or a skirt thinner than twice the wall
stays solid in the same way, flat, curved or tapered, also where its
ends continue the body's sides (a keel as long as the body), where it
stands in a corner on two faces, or where it stands on a curved face. A
body of flat faces where four faces meet at a corner keeps its sharp
corners too: a plate as thick as the wall with a tapered block on it,
the plate's sides running on up into the block's sides beside a step
round each corner, shelled with the block's top and the plate's bottom
open, gets walls of the full thickness along the block, and the plate
under the steps stays solid down to the opening. Roundings and
chamfers smaller than the wall do not stop the shell: the inside of the
wall runs past them, keeping at least the wall's thickness from them.
An opening whose edges are all rounded, with a wall no thicker than the
rounding (a box with its top edges rounded 2 mm, shelled 1 mm with the top
open), opens too, Sharp or Rounded: the wall ends at the rounding's edge
in a narrow band straight down to the inside of the wall.
Holes nearer to each other than twice the wall share one wall where they
are that close: a drum with a ring of radial bores that come within 2 mm
of each other at their inner ends, shelled 2 mm with no face removed, is
hollow inside, with the walls round neighboring bores merged near their
ends; so it is with its bottom face removed. With *Shell Type* Rounded this
holds for blind holes narrower than the wall too: half a torus with six
holes 1.6 mm across round a point of its flat face, 0.8 mm apart, shelled
0.96 mm, is hollow inside with one wall round the six holes, rounded over
their floors. A boss under a face narrower than twice the wall stays
solid: half a torus with a boss 1.9 mm across under its flat face near
the rim, shelled 0.96 mm, is hollow inside the torus, the boss solid, even
where a hole in the flat face runs over the boss. When the wall cannot be built
because its inside would cross itself, or would leave a gap between faces
closer together than twice the wall thickness, the error says which kind
of failure occurred. Hover over the error to see the affected faces.
The same holds where the faces of the finished wall would cross each
other: the shell stops and paints the faces whose walls they are, instead
of leaving a body with a damaged inside. Where the wall is a valid solid
but the inside of some faces came out so that it cannot be drawn, the
shell is kept with a warning that paints those faces: try another
thickness.
On a very detailed body this look at the finished wall can run out of its
time. The shell is then kept with a warning that says so: look for crossing
faces with Check Geometry.
A hole that comes nearer than the wall to a face it does not meet
gets its full wall all the same: a block with small pads on its top, a
hole biting into the side of a pad and a notch 0.00001 mm from a corner,
shelled 1.2 mm with no face removed, keeps 1.2 mm of wall round each hole
and the notch, and the bitten pad stays solid (the wall round the hole
fills it). Holes, bores and notches along a cylinder, with a flat floor or
running out of the body, are hollowed round this way. A modeled thread's
teeth are thinner than twice the wall and stay solid: the wall runs round
the thread's roots, at least the wall's thickness from them. With sharp
corners, a small part whose inside wall would not meet the inside wall of
the face it stands on stays solid too: a ball 4 mm across joined onto the
top of a cone frustum and shelled 1.2 mm inside keeps its dome solid, and
the frustum below it is hollowed with the wall under the dome thicker than
given (with rounded corners the wall rounds round the dome's foot
instead). The same holds for a small part at a corner whose inside walls
would have no corner to meet in: a boss whose foot runs past the side of
the face it stands on stays solid, and the body below it is hollowed as if
the boss were not there. Both work in
one body: the same block with a modeled thread in a hole in its middle as
well gets its walls round the holes, the notch and the thread's roots.
Holes cut into a face you remove become walled holes in the shell: a block
with a row of blind holes in its top, shelled with the top open, gets its
walls and a wall round each hole and under its floor, merged with the
block's side wall and with each other where they come closer than twice
the wall, also where the removed face has a notch cut across its edge
(the wall follows the notch). Where such a hole's wall meets no other wall (a hole in the
middle of the opening, hanging in the void) the body would come apart into
separate pieces, and the shell is refused and says so. A boss standing on
a face you remove (a pin on the open top) is hollowed the same way: its
wall runs round its sides and under its top and ends where the removed face
was, merged with the side wall it reaches; a boss in the middle of the
opening, its wall meeting no other, is refused as separate pieces. A pad
or boss that reaches past the edge of the face you remove (a turned pad on
a cylinder's top with its corner just past the rim, a boss on a cone's top
overhanging its edge) is hollowed the same way: its wall ends where the
removed face was and joins the side wall under the overhang, which it
covers where the overhang is narrower than the wall, also where a corner
reaches only 0.00001 mm past a round edge. This
works with sharp corners; with rounded corners a boss on a removed face is
not hollowed yet. A face you remove may have a step: on a block whose one
half is raised, removing the lower top leaves the riser's wall standing
down to where the lower top was, open below; a pad standing in a corner
of the removed top is hollowed with it.
A shell that would leave the body solid where the cavity belongs
(further than twice the wall from every face) is refused instead of built.
This way of hollowing is also tried where the geometry kernel's own
offset breaks down on the body instead of refusing it, as it can where a
part is thinner than twice the wall (a bore that comes within a hundredth
of a millimeter of a curved side).

The feature then shows a warning with the faces where this happened:
"the wall does not fit under face …; it is left solid there", or "the
inside of the wall runs past face …". A convex rounding whose radius is no
larger than the wall closes up as a whole: the warning then says "a
rounding closes up at this wall thickness, which is not less than its
radius; the inside of the wall meets in an edge there" (a cup's 2 mm
bottom rounding under a 2 mm wall). Make the wall thinner than the
rounding to keep a rounded inside. If the wall still comes out
thinner than given somewhere, the warning says where and how thin. "The
wall could not be measured beside a face; it may not be as thick as given
there" means that the wall is built, but its thickness beside the marked
face could not be worked out: check it there with Measure. Where
the body is exactly one wall thick down to an open face (a plate 3 mm
thick with its bottom open, shelled 3 mm inside), that part is the wall
itself: it stays solid without a warning. If
the wall fits under no face at all, the feature fails with that message.
Make the wall thinner to hollow more of the body. That message comes only
where no point of the body is further than the wall from every face kept:
a plate 1 mm thick with a row of holes 0.4 mm across and 0.6 mm apart,
shelled 0.24 mm with no face removed, gets its 0.52 mm void, the walls
round neighboring holes merged between them.

A face can also narrow until the wall no longer fits beside it only
towards one end. A wing section lofted along two rails, for example, may
have a blunt trailing edge at its first section and a sharp one at its
second: with the first section's face open and a Sharp wall, the inside of
the wall follows the blunt edge as far as it goes, and from there on the
insides of the upper and the lower side meet in one sharp edge. The body
keeps its outside, and the wall its full thickness, solid where the
trailing edge is too thin for a cavity.

A body whose faces meet at a crease that fades out to a smooth join, such
as the crotch of a Y-shaped tube where its arms leave the common straight
part, shells too, with the crease sharp or rounded. So does a body with a
face that runs to a point where it is smooth all round within about a
degree (the pole of a turned dome, or the three-sided patch an imported
rounding ends in), with *Shell Type* Rounded too. Where the geometry
kernel still cannot hollow a body, the message says why in words, for
example where two faces meet at such a fading crease, and the edges it is
about are painted when you move the pointer over it.

A sharp inside wall needs, at each corner of the body, a corner where the
insides of the faces meeting there meet. Where three domes meet in a
point (three overlapping rods with rounded ends, shelled 2 mm from their
flat end), the domes' insides, 2 mm smaller, have no point in common, so
Sharp fails there and the message says so, painting the faces at that
corner; with *Shell Type* Rounded the wall rounds that corner and is
built. Rounding the valleys between the domes first (5 mm in that
example) lets both types build. Where such a corner belongs to a small
part standing on the body (a boss whose foot runs past the side of the
face it stands on), Sharp leaves that part solid instead, as described
above. The same holds along an edge: a small
dome joined onto a face, higher than the wall but lower than twice the
wall (a ball 4 mm across on a top, shelled 1.2 mm with no face removed),
has an inside that never reaches the top's inside, so Sharp leaves the
dome solid; Rounded rounds the wall round its foot. A gap of up to a micrometre that the
geometry kernel leaves between two corners of a face of the wall that
should be one is closed.

With *Shell Type* Rounded the wall rounds every inside edge of the body
with a rounding as wide as the wall. Where a face narrower than the wall
runs beside such an edge (the step a thin plate leaves round the foot of a
loft standing on it, 1.5 mm wide under a 2 mm wall), that rounding reaches
past the face, so the face has no inside of its own: the part there (the
step with the plate's sides beside it) stays solid and the rest is
hollowed. Where the wall still cannot be built, the message says that the
wall's rounding reaches past such faces and paints them; a wall thinner
than they are wide builds them. Such narrow strips are often left where
bodies joined with Combine do not quite line up (a ball a fraction of a
millimeter off the end of the cylinder it sits on leaves crescents of that
end beside it): lining the bodies up removes them. Where no such strip
meets an inside edge, the message paints the faces narrower than the wall
or rounded more tightly than it, whose inside vanishes in the wall: a
thinner wall, or those faces made wider or less tightly rounded, builds
it. Where no face is so either, the message paints the place where the
inside of the wall comes out broken and the faces whose walls meet there.
Where the geometry
kernel builds the wall broken, the message paints the faces whose walls
meet at the broken place. A Sharp wall leaves such a part solid the
same way where its inside walls cannot be built through it. A step nearer
an open face than the wall is thick lies under that opening: the wall
there runs past the opening, so that part stays solid too, and where the
wall still cannot be built, the message says that the wall comes out
closed over the opening and paints that opening.

A face that meets the rest of the body only through roundings gets its
Sharp wall like any other: a box whose bottom edges are rounded (its
upright edges sharp), shelled with the top open, and a plate whose corner
cuts are rounded with half its thickness, so that its top runs out to a
point at each end face between two roundings, shelled 2 mm with the four
end faces open, are hollowed with the wall all round and the ends open.
With some of those end faces kept, the shell is not built yet, with either
*Shell Type*: a kept end meets the top only at that point, and the insides
of their walls would have to meet along a short edge the body does not
have there. The message says so, paints the two faces and the point, and
suggests removing such faces too, which builds the wall.

A dome made by revolving an arc up to the axis, then cut by planes beside
the axis, keeps the top of its sphere and a piece of the line where the
revolve closed inside the face. For example, a cylinder with a
hemisphere on top, cut to a slab 20 mm thick, cut off on one side and
split across. When the geometry kernel cannot build the wall of such a
body, the shell builds it again with the dome measured from another
axis of its sphere. That puts the sphere's top and that line outside the
face. The dome is the same face with the same name, so the slab
shelled 3 mm with its cut side and its split face open gets 3 mm walls
and both openings clear. **Offset Face** and **Press Pull** set to
Offset move such a dome the same way. With Tangent Chain off the dome
moves alone: the cylinder stays, the edge where they met becomes a
step, and the slab's planes are extended or trimmed to the moved dome.

When the last features before the shell that changed the body are
modeled **Thread** features (straight threads, with an undercut or
without), the shell hollows the body as it was before them and then cuts the threads
into the hollowed body again, on the same faces. A long thread has
thousands of faces, which would make the shell take far too long; the
body before the thread has a few. This applies when the wall runs only
inside and the shell removes none of the threaded faces. The wall is then
measured from the threaded face as it was before the thread, so it must
be thicker than the thread is deep (the thread cuts into it): a rod 1 mm
across with an M1x0.25 thread, shelled 0.2 mm with no face removed, keeps
about 0.05 mm of material between the thread's roots and the void.

A wall no thicker than the thread is deep follows the thread instead: the
inside of the wall runs the wall's thickness from every face of the
thread, so the void has a thread of its own, its teeth narrower and
lower, and where a tooth is thinner than twice the wall its tip stays
solid. A rod 1 mm across with an M1x0.25 thread shelled 0.1 mm gets a
void whose ridges lie 0.1 mm under the thread's flanks and roots, along
all of its turns, also on a thread 1000 mm long. This is done for one
external straight thread on one face, without end chamfers or fades,
with a closed void (no face removed) and sharp corners; otherwise (a
tapped hole, a rounded shell, an opening in the shell, several threaded
faces) a wall no thicker than the thread is deep is refused, and the
message gives the wall and the thread's depth. A thread's undercut counts
as part of its depth: an M1x0.25 thread's undercut reaches 0.2 mm into the
rod, so a wall of 0.25 mm is hollowed and one of 0.15 mm is refused.
The thread's face may have a notch on its rim or a hole closed over near
it, as long as the wall fits round them. The thread may cover only a part
of its face (its `length` and `offset`): the void follows the thread there
and is the plain shell's void along the rest of the face, however long.

A body with a long modeled thread that the shell cannot hollow this way
(a tapped hole, another feature after the thread, a wall with an outside
part, a tapered thread) is refused at once instead of the shell running
for minutes: "the shell cannot hollow a body with a modeled thread this
long in a useful time". Put the shell right after the threads with its
wall only inside, shell the body before the threads are cut, or make the
threads cosmetic. Shorter threads (up to about 330 turns) are hollowed as
any other body.

### Knurl

**Knurl** (Solid › Modify, after Shell) cuts a knurled grip into the
round side of a shaft: real geometry, not a texture. In *Faces*, pick one
or more cylindrical faces on the outside of their bodies (a hole's wall is
refused). *Form* is one of the forms of DIN 82 and ISO 13444:

- *Straight (RAA)*: grooves along the axis.
- *Diagonal Left (RBL)* and *Diagonal Right (RBR)*: grooves winding round
  the shaft as a left-hand or a right-hand thread's, at 30° to the axis.
- *Crossed, Raised Points (RGE)*: both diagonal sets, leaving raised
  diamond points (the common diamond knurl).
- *Crossed, Sunken Points (RGV)*: both diagonal sets, the diamonds sunk
  between raised ridges.

*Pitch* is the standard's series (0.5, 0.6, 0.8, 1, 1.2 or 1.6 mm) or
*Custom*, any value or expression, measured across the grooves on the
face. The teeth must close round the shaft, so their number is rounded
to the nearest whole one: as soon as the preview shows, the panel says how
many there are and the pitch that gives (a shaft 20 mm across takes 63 straight teeth of pitch 1, 0.997
mm apart). The tooth angle is 90°: each groove is a V with a sharp root,
0.45 × the pitch deep, and each tooth keeps a narrow flat on the shaft's
own surface, a tenth of the pitch wide.

With *Full Length* on, the knurl covers the face; turn it off for a band:
*Length* along the axis from *Offset*, measured from the face's end that
*Measured From* names. The grooves end in flat walls across the axis at
the band's ends. The preview shows the knurled band. A band that runs
past the face's end, a pitch too coarse for the shaft (fewer than 6
teeth) or too fine, and material under the face that is not whole all
round (a flat, a cross hole or a wall thinner than the knurl is deep) are
refused with a message saying so. Edit the knurl from its timeline cell.

The knurl is built at once on each face, not as a pattern of separate
groove cuts, so even a crossed knurl of a thousand diamonds builds in one
step.

### Wrap Body

**Wrap Body** (Solid › Modify, after Scale) bends finished bodies round
an axis, as a flat tile is bent to fit round a ring. Any body can be
bent: one built from lofts, mirrors and combines as well as a plain
plate. It is not sheet metal: the body need not have one thickness.

- *Bodies*: the solids and surface bodies to bend.
- *Neutral Face*: a planar face or a plane. Its lengths stay as they
  are: a face 20 mm wide on it is still 20 mm wide, measured round the
  bend. Material on the far side of it from the axis stretches, material
  between it and the axis is squeezed.
- *Axis*: a construction axis, a straight edge, a sketch line or the
  axis of a round face, parallel to the neutral face and off it. It sets
  which way the bend runs and to which side; with *Bend By* at *Axis
  Distance*, its distance from the neutral face is also the radius the
  neutral face bends to. A point of the body that lies across the axis by a distance s
  (measured in the neutral face from the line under the axis) ends up
  turned by s / R about the axis.
- *Bend By*: *Axis Distance* (the axis' distance from the neutral face is
  the radius, as described above) or *Angle*.
- *Angle* (when *Bend By* is *Angle*): how far the bodies wrap round the axis,
  up to 360°. MitCad works out the radius from the bodies' width across
  the axis: a row 200 mm wide bent through 360° gets a radius of
  200 / 2π = 31.831 mm. The axis then only says which way the bend runs
  and to which side; the line under it on the neutral face stays where it
  is.
- *Flip*: bend the other way, round the axis mirrored in the neutral
  face.

As soon as the preview shows, the panel says through what angle the
bodies wrap and how many copies close a full turn. When that is not a
whole number, it says at what distance from the neutral face to put the
axis so that the nearest whole number of copies does. When the bend is
by an angle, it says the radius it used instead. To build a ring from one tile, wrap
it, then use **Circular Pattern** about the same axis with that many
copies over 360°: the copies meet at their ends.

To bend a whole row into a ring in one go (a row of tiles made with
**Rectangular Pattern**, say), set *Bend By* to *Angle* and the angle
to 360°: the row
closes into one ring, its two ends joined into one solid without a gap
or a slit. Several bodies side by side share the turn: the first one's
start meets the last one's end. 180° makes half a ring.

A body that would reach the axis, a body wider than one full turn round
it, an angle that is not above 0° or is over 360° and an axis that is
not parallel to the neutral face, or lies on it, are refused with a
message saying which input to change.

Faces parallel to the neutral face become exact cylinders about the
axis, faces across the axis stay planes, and edges along the axis stay
straight. Other faces become smooth B-spline surfaces, within 0.00001 mm
or a millionth of the body's size, whichever is larger. The bent faces
keep their names, so later features (a Fillet, a Circular Pattern) still
find them when the design is recomputed. Edit the wrap from its timeline
cell.

When a body cannot be bent, the message says which step failed: a face
or an edge whose bent shape could not be fitted closely enough, an edge
that could not be laid onto its bent face, faces that could not be
rebuilt on their bent surfaces, or bent faces that do not make a valid
body. The face or edge it is about is highlighted while the pointer is
over the message. A body made by an earlier wrap, such as a ring of
wrapped tiles joined with **Combine**, can be wrapped again round another
axis.

### Kerf Cuts

**Kerf Cuts** cuts a row of parallel kerfs into a flat board, so that the
board bends to a curve: the kerfs are on the side that ends up inside the
bend, and they close as the board bends. MitCad works out how many kerfs,
how far apart and how deep, the way the kerf spacing calculator at
blocklayer.com does, and cuts them into the board. The board stays flat:
cut the kerfs with a CNC router (they go to CAM like any other cut) or by
hand from the centers the panel lists. This is not the Sheet Parts tab's
Kerf Bend, which slits a living hinge into a folded plate.

- *Face*: the flat face to cut into, the inside of the bend.
- *From*: the board's end the bend is measured from, an end face or an
  edge of the face. The kerfs run parallel to it, right across the board.
- *Extent*: In Longer Board puts the bend along a stretch of the board,
  *Distance* from the end to the curve's start or, with *Measure To*
  Curve Middle, to its middle. End to End makes the whole board the curve.
- *Specify By*: the bend's *Radius* and *Angle*, or the *Width* (the span)
  and *Height* (the rise) of its arc. End to End, where the board's
  length is the arc, takes one of Radius, Angle, Width and Height. Width +
  Height there must match the board: the message gives the length the
  board needs. *Measured On* says whether Radius, Width and Height are of
  the outside or the inside of the curve. The bend may go up to 360°.
- *Tool*: Sizes Typed Here, or a tool of the design's machines or of your
  tool libraries, which fills in the fields below (refer to
  [Where CNC items live](appearances-and-rendering.md#where-cnc-items-live)).
- *Tool Type*: Saw / Straight Bit (*Kerf Width*, and *Flute Length*, how deep
  the bit cuts; empty for a saw), V-Bit / Tapered, Flat Tip (*Tip Width*,
  0 for a sharp V) or Tapered, Ball Tip (*Ball Radius*). A tapered bit
  takes its *Diameter* and either its *Included Angle* or its *Flute
  Length*, as vendors list it: a "R0.5-15-D3.175" taper ball nose is a Ball
  Radius of 0.5 mm, a Flute Length of 15 mm and a Diameter of 3.175 mm.
- *Min Thickness*: the wood left under the kerfs. More than half the
  board's thickness warns: the board may crack before it bends. The right
  thickness depends on the wood; test on scrap first.
- *Kerfs Close*: Touching spaces the kerfs so that they close exactly at
  the bend (good for 3D prints and wood glue). Glue Gap leaves them open
  by the gap you give; left empty it spaces them as blocklayer does,
  slightly open at the bend.

Under the fields the panel shows the result: how many cuts, their
spacing, the wood between them, how open they stay at the bend, the radii
and the centers of the kerfs from the board's end, in the design's unit.
A bend that runs past the board's end, kerfs that would leave less wood
between them than a kerf is wide, or a cut deeper than the bit reaches
makes the feature fail with the reason. The board keeps its name, and you
can edit the values later.

**Slanted kerfs and helices.** *Kerf Angle* leans the kerfs from square to
the board's edges, so that the bent board winds as a helix instead of
closing into a ring; *Hand* (Right by default, or Left) says which way it
winds. Specify By also offers three helix descriptions, each with the
*Radius*, and the *Turns* when Extent is In Longer Board (End to End winds
the whole board): *Helix: Radius + Rise* (how far the helix rises
in one turn), *Helix: Radius + Gap* (the gap between one turn and the
next) and *Helix: Radius + Height* (the height of the whole helix). They
work out the Kerf Angle for you, and the result lists the rise, the gap,
the height and how much of the board the helix uses. Turns must not
overlap, and the feature fails with the rise or Kerf Angle that avoids it.
The centers are measured along the board's center line; because slanted
kerfs reach the board's edges at a different place than on the center
line, the panel adds the offset at the edges, for marking out by hand. A
corner of the first or last kerf may run out through the end of the board:
Kerf Cuts then warns that you should trim the end or move the bend in, and
leaves the trimming to you.

### Living Hinge

**Living Hinge** (Solid › Modify) cuts rows of short slits through a flat
plate, each row shifted half a step from the next, so that the plate bends
there: a lid that folds round a corner, a box wrapped from one sheet, a
printed cover that opens. The plate stays flat in the model and has the
slits in it, ready for a 3D print or a laser.

![A flat plate from above with rows of staggered slits across its middle, and the sizes Slit Length, Slit Gap, Row Pitch and Slit Width](../images/living-hinge/slits.svg)

Draw the area that should bend as a closed shape in a sketch on the plate,
usually a rectangle right across it from edge to edge, and choose Living
Hinge.

- *Profiles*: the area. A closed shape inside it, such as a circle round a
  screw hole, is kept clear of slits.
- *Slit Length*, *Slit Gap* (the uncut material between two slits of a
  row), *Row Pitch* (from one row to the next) and *Slit Width*.
- *Extent*: Through All, or Distance for slits only as deep as *Depth*, to
  one side or both (*Direction*, *Flip*).
- *Angle*: the direction of the slits. The plate bends about a line along
  the slits. MitCad sets it along the longer side of the area until you
  change it.
- *Anchor*: a point where the middle of a slit sits. Without one, the slits
  are centered on the area.
- *Edge Slits*: what happens at the plate's own edge. *Run Out* cuts every
  other row out through it, which is what lets the plate bend. *Shortened*
  and *Whole* leave a solid border there, which looks neater but holds the
  plate straight; the panel warns about it.
- *Margin*: how much material to keep between the slits and the edges of the
  area.
- *Bodies*: which bodies to cut; empty cuts every body the slits reach.

The panel counts the slits and says where they close: the inside radius and
the angle at which the sides of the slits meet, so that the plate can go no
further. This is worked out from the slits alone. Whether the material bends
that far without breaking depends on the material, so try a small piece
first. For a tighter bend, use wider slits or a smaller Row Pitch; for a
larger angle, make the area wider. One hinge can have 1000 slits.

**First values to try.** A laser cuts a slit as wide as its beam: start with
the panel's own values (20, 3, 1.5 and 0.2 mm) for plywood, MDF or acrylic
of about 3 mm. A 3D printer cannot leave a gap that narrow open. For a
printed plate of 2 to 3 mm with a 0.4 mm nozzle, start with:

| Value | First try | Why |
|---|---|---|
| Slit Width | 0.8 mm | Narrower slits can fuse shut |
| Row Pitch | 2 mm | Leaves strips of 1.2 mm, three printed lines wide |
| Slit Length | 20 mm | Longer slits bend more easily |
| Slit Gap | 3 mm | Shorter gaps break more easily |

Print the plate lying flat, in a tough material such as PETG or nylon.

**On a cut sheet**, set *Kerf* to the width of your laser's beam. A slit no
wider than that is written as a single line, so that the laser cuts it once;
a wider slit is cut along its two sides.

**Which command to use.**

| You want | Use |
|---|---|
| A plate with the slits in it, flat in the model, to print or to cut | **Living Hinge** |
| Laser sheet shown bent in the model, with the slits in its flat pattern | **Kerf Bend** in the Sheet Parts tab ([Make](make.md)) |
| A thick board bent to a given radius by grooves on one side, cut with a saw or a router | [**Kerf Cuts**](#kerf-cuts) |

In a sheet metal part, the slits of a Living Hinge are in its flat pattern
too.

### Bend Board

**Bend Board** bends a board that Kerf Cuts has cut, in the model itself:
each kerf becomes a hinge in the wood left under it, and the board folds
about it until the kerfs close. The result is real geometry (later
features and other components can use it, and the faces keep their names),
and the Kerf Cuts stay as they are. [Flatten
Board](#flatten-board-and-bend-again) lays the board flat again, for CAM
or for more cuts. Bend Board is in the Solid tab's Modify group, after Kerf
Cuts.

- *Board*: the body to bend.
- *Bends*: a row for each Kerf Cuts of the board that no other Bend Board
  bends yet. Check the ones to bend, and give each its *Amount*, from 0 %
  (flat) to 100 % (the Kerf Cuts' own angle). One Bend Board can bend
  several Kerf Cuts, each by its own Amount, when their kerfs are
  parallel, none lies between the kerfs of another, no kerf overlaps one
  of another, and all are on one straight stretch of the board (one face
  or the face opposite, not on two legs of an earlier bend). Kerf Cuts you
  leave unchecked can be bent by a later Bend Board.
- *Fixed*: which end of the bends stays where it is, From End (the end
  the first Kerf Cuts measured from) or Other End.

The panel lists one line for each bend: how many degrees it bent (or, for
a helix, how many turns), the kerfs' opening left and, at 100 % with two
kerfs or more, the radius. At less than 100 % it also says how much each
hinge turns. A Kerf Cuts on the
face opposite to the first bend's turns the board the other way, closing
its own kerfs, and its line says "the other way": one Bend Board makes a Z,
up and down. Slanted kerfs on opposite faces need opposite hands to be
parallel. A helix bends like any other Kerf Cuts, and its line shows the
turns.

Type an Amount, or give it a parameter or a Configurations row, and the
board moves between flat and bent when you change it. Amount is not driven
by Drive Joint, Animate Joint, Motion Study or Contact Sets, and a bend
stops at 100 %.

You can move or align the board between its Kerf Cuts and Bend Board: it
bends where it is. A board with a window in it, or with an end cut like a
fork, bends too. The flaps of a tray bend in any order, one Bend Board after
another, whether you cut its corners out before the Kerf Cuts, after them or
between two bends.

Bend Board fails, with the reason, for a Kerf Cuts that failed or is
suppressed, kerfs that are not parallel, kerfs of two Kerf Cuts that
overlap, Kerf Cuts on either side of a bend an earlier Bend Board made (bend
them with a Bend Board each), a board you flattened (use Bend Again first),
or a board changed after its Kerf Cuts so that a kerf is no longer there or
no longer divides it.

### Flatten Board and Bend Again

A board that Bend Board bent has two shapes, flat and bent, and you can
switch between them at any time. **Flatten Board** lays it flat, all its
bends at once, and **Bend Again** bends it back to the same angles, wherever
you have moved it since. It stays one board: what you cut or join in one shape
is there in the other too.

The board's row in the Browser shows the shape it has now, **Bent** or
**Flat**, after its name. There are three ways to switch it:

- Click **Bent** or **Flat** in the row. (Where the Browser is too narrow for
  the board's name and the word, the word is left out: make the Browser wider
  or use the menu.)
- Right-click the row, or the board in the 3D view (there the command is
  under **Solid**), and choose **Flatten Board** or **Bend Again**.
- Choose Flatten Board or Bend Again in the Solid tab's Modify group, after
  Bend Board. Select the board first, one at a time; with nothing selected
  they take the only board there is to switch.

A switch is a step in the timeline, FlattenBoard1 or BendAgain1. When you
switch back and nothing happened to the board in between (no cut, no move, no
toolpath computed on it), MitCad takes that step away again instead of adding
another one. Either way, one Undo takes the switch back. The steps have no
settings: a double-click on one only says that it has no edit panel.

**A hole through a bend.** The wood under a kerf stretches when the board
bends, so a hole there has another shape on the flat board. Take a 10 mm hole
drilled through the corner of a board folded by 90° with 2 mm of wood left:
on the flat board it is about 14 mm wide in the middle of the bend and about
10 mm at the outside face, with walls that lean by 45°. The model has these
walls exactly, but a router that moves in three axes cuts them straight down.
Where a hole at a bend must fit, drill it after bending the real board. Real
wood also squeezes a little on the inside of a bend, which the model leaves
out, so test on scrap first. Holes away from the bends are the same in both
shapes.

**CAM** needs the board flat: flatten it before you make the setup and its
toolpaths. While the board is bent, these toolpaths are out of date. Flatten
it again and, if nothing else changed the board, they are up to date without
computing them again. Only a toolpath from before the first Bend Board has to
be computed once more on the flattened board.

A switch is refused, with the reason, and nothing changes, when:

- wood is joined across a bend, such as a block glued into the corner that
  touches both sides (join it to one side only);
- the board would fall apart in the other shape, because a cut goes through
  it under a kerf or a piece touches the rest of the board only in the shape
  it has now;
- the board was scaled, mirrored or otherwise changed as a whole (a copy made
  with Move/Copy does switch, on its own);
- you moved the board into another component with **Move only the bodies**: that
  ends the switching. Use Move to Component without that check, which takes
  the board's features along;
- the body is a piece that was split off the board. Split off while the board
  is bent, it can never be flattened; split off while it is flat, it can
  never be bent again. To get two pieces that switch, copy the board with
  Move/Copy and cut one part away from each copy;
- the changes to the board cannot be carried over exactly.

A cut that lies only in the stretched wood of a bend has no width on the flat
board: it is missing there, with a warning, and comes back when the board is
bent again. Wood that you joined while the board had one shape and that runs
into another part of the board in the other shape becomes one with it, also
with a warning. Split Face changes no wood, so its split shows only in the
shape in which you made it.

### Dogbone

**Dogbone** cuts reliefs at the inside corners of a body, for parts cut
with a router (CNC). A round router bit cannot cut a sharp inside
corner: it leaves material of its own radius there, and a square part
then does not fit into the pocket. A dogbone removes that material with a
cylinder of the bit's diameter at each corner, so the bit reaches the
sharp corner.

Pick in *Corners*:

- inside corner edges (straight edges where the material turns inwards);
- faces: the inside corners along the tool axis on each face. A face
  across the tool axis, such as the floor of a pocket, takes the inside
  corners that end on it;
- a body (in the browser): all of its inside corners along the tool axis.

*Tool Diameter* is the bit's diameter (6.35 mm, a quarter inch, by
default). *Tool* fills it in from an end mill or a straight router bit of
the design's machines or of your tool libraries (refer to
[Where CNC items live](appearances-and-rendering.md#where-cnc-items-live)).
*Extra* moves each relief that much beyond the sharp corner
(0.1 mm by default). *Type* sets where the relief goes:

- Diagonal: along the corner's bisector, into the corner;
- Along a Side (a T-bone): along one face of the corner, so that the
  relief notches the other face only. This is the longer face, or the
  face that you picked.

*Tool Axis* (Z, Y or X of the component) shows when you pick faces or a
body. Edges that you pick are taken in every direction. An edge that is
not straight or not an inside corner makes the feature fail, and the
message gives the reason. The body keeps its name, and you can edit the
values later.

### Fill Cavity

**Fill Cavity** fills a closed pocket or slit of a body with material up
to a plane, the cap. Use it where the walls of the pocket continue past
the level you want (Replace Face then cannot move the face there), for
example a narrow slit between a collar and a higher wall, to be filled up
to the collar's top.

- *Body*: the body to fill (pick it in the view or in the browser).
- *Cap*: a plane or a planar face. The pocket is filled up to it, on the
  side the plane's normal points away from: below a planar top face of
  the body, below an XY plane. *Flip* fills on the other side.
- *Seed Face* (optional): a face inside the pocket. Only the pockets it
  bounds are filled. Without a seed, every pocket that the cap closes is
  filled.
- *Offset*: moves the cap along its normal.

The filled pocket shows in the preview. A pocket that opens out of the
body below the cap, through a side or the bottom, cannot be filled: the
feature fails with "the cavity opens out of the body below the cap", and
the opening is painted when you move the pointer over the message. The
feature also fails, in words, when it finds no closed pocket below the
cap, or when the seed face is not inside one. The body keeps its name,
and the fill follows when you change the body or move the cap.

### Delete Face

**Delete Face** removes the picked faces of one body (*Faces*) and heals
the body: the faces around extend along their own surfaces until they
close the gap, so a rounding gives back its sharp edge and a pocket's
wall and floor give back the solid material. The body stays a closed
solid. When the faces around cannot close the gap (two opposite sides of
a box), the panel says so in red, OK stays off, and the body keeps its
faces.

A face that is one wall of a thin closed channel through the body (a
tunnel whose walls meet each other all round it, such as the sliver a
pipe's cut leaves beside a corner) cannot be closed by the other walls,
which already meet each other across the channel. Deleting it fills the
channel: the channel's other walls go with it, and the faces at its ends
close it (mitcad#4226).

A region of a face that Split Face cut out along a sketch lies on the
same surface as the face around it. Deleting it, the face around closes
over it: the body keeps its shape, and only the edges around the region
go (mitcad#3795). The panel says so while it is open ("The faces around
lie on the same surfaces as the deleted faces and close over them, so
the body's shape is unchanged …"), since nothing seems to change. A
sketch that is shown still draws its curves there; hide it with its
light bulb in the browser to see the face without them. To make a hole
or a recess of the region instead, extrude the sketch's profile as a
cut, or use Press Pull on the region before deleting anything.

### Synchronous Modeling

**Solid › Modify › Synchronous Modeling** has the commands that change a
body by its faces, without the sketch or the feature they came from. They
work on bodies that you made in MitCad and on imported solids. Three of them
set a size:

- **Linear Dimension** sets the distance of a flat face from another place on
  the same body. Select the **Fixed Reference**, which stays where it is: a
  parallel flat face, a straight edge or a vertex. With an edge, MitCad
  measures from its midpoint, and a dot marks the point. Then select the
  **Face to Move**. **Distance** starts at the distance that they have now.
  Type the distance that you want, or drag the arrow. The face moves along
  its normal and stays on its side of the Fixed Reference. To move the other
  one of two faces, select the two in the other order.

  You can also click an edge of the face that you want to move. If the Fixed
  Reference is a flat face, MitCad takes the face of the edge that is
  parallel to it. Otherwise it takes the flat face that you see more
  directly. The view highlights the face.

  When both picks are straight edges of the same flat face, the second one is
  the **Edge to Move**. The face beside it moves with the edge, and
  **Distance** is measured square to that edge.
- **Radial Dimension** sets the radius of a bore or a boss. Select its round
  wall. **Radius** starts at the radius that it has now. The axis stays
  where it is. A wall that is split into pieces changes whole. A bore that
  you make larger than the body around it opens through the body's sides.
- **Fillet Radius** sets the radius of a rounding that the body already has,
  also on an imported solid. Select the **Rounding**; you can select more than
  one on the same body. Roundings of the same radius that continue it change
  with it, and the view highlights them. **Radius** starts at the radius that
  it has now. The faces beside the rounding stay where they are. Other
  roundings that meet it keep their own radius.

The panel says the size before the change, and the view shows the result
before **OK**. The faces around follow along their own surfaces, and
roundings beside the face keep their radius. The timeline item keeps the
size that you gave, not the change: when an earlier feature changes the
body, the size stays. Double-click the item to give another size. If one of
its faces is gone, the item fails and says so, and the body stays as it was
before it.

The three commands say why they cannot do a size, and do not change the body
then. Two faces must be parallel and not in one plane. An
edge or a vertex that is the Fixed Reference must not lie in the plane of the
face that moves. Such an edge must be straight and must not end at the face
that moves, because its midpoint would then move with it. The face beside an
Edge to Move must be flat too.
Radial Dimension does not take a rounding or the round end of a slot, whose
wall runs smoothly into the faces beside it: use Fillet Radius for a
rounding, or change the radius of the Fillet itself, and change the sketch of
a slot. Fillet Radius does not take a radius that the faces beside the
rounding have no room for. To change a size that a sketch or a parameter
gives, it is better to change it there.

The other commands of the menu are the ones that you also find elsewhere:

- [Move Face](#move-face), **Offset Face**, **Replace Face** and
  [Delete Face](#delete-face), also in the Modify menu itself.
- **Offset Surface**, also in the Surface tab. To copy faces, give it a
  **Distance** of 0: the copy is a new surface body in the same place
  ([Surface modeling](more-features.md#surface-modeling)).

To check the draft of a changed part, use **Solid › Inspect › Draft
Analysis**: select the **Pull Direction**, the way the mold opens, and give
the least **Angle** that a face needs. It colors the faces and does not
change the body. [Draft Analysis](#draft-analysis) explains the colors, and
that it does not look for undercuts.

### Panelize

**Panelize** (MODIFY, after Split Body) turns a box into panels, as for a
cabinet. It splits the planar faces you pick off a body as panels of one
thickness: each panel is the face pushed into the body by the thickness.
The next Panelize works on what is left of the body. So you make a
cabinet step by step, and the order of the steps decides the joints: a
panel made first runs through the corners.

- *Faces*: planar faces of one body, one panel each.
- *Thickness*: the panels' thickness (18 mm by default). It can be a
  parameter, so that one change resizes every panel.
- *Result*: *Bodies*, or *Components*: each panel in a component of its
  own.
- *Remove Remainder*: removes what is left of the body after this step,
  such as the block inside a cabinet on the last step.
- *Split Remainder* (on for a new Panelize): when what is left falls into
  loose pieces, each becomes a body of its own (see below).
- *Sheet Parts* (on for a new Panelize): each panel becomes a sheet part,
  so that it is listed with its size in the Bill of Materials' *Sheet
  Parts* tab and can go onto a cut sheet and be nested (see below).

A cabinet from a box: first the two sides, then the back, then the top
and bottom with Remove Remainder. The sides then run the full height and
depth, the back fits between the sides, and the top and bottom fit
between the sides and in front of the back.

You can also start from a cabinet drawn as one body that holds all its
boards. Panelize takes its top off, then its bottom. With *Split
Remainder* on, the uprights, which no longer touch each other, are then
separate bodies. One keeps the name of the body, the others get new names,
and all keep its material. They stay the same bodies when you edit the
Panelize or an earlier feature. A Panelize made before this option existed
keeps what is left as one body until you turn the option on.

Faces that meet at an edge cannot be panelized in the same step, because
their panels would overlap at the corner. The feature then fails with "the
panels of two faces overlap", and the two faces are painted when you move
the pointer over the message. Pick one of them in a later step.

The panels are named after the side they face: Left, Right, Front, Back,
Bottom and Top, along the component's axes, otherwise Panel 1, Panel 2 and
so on. With Result Components the components take the same names. The
panels take the body's material, and they follow when you change the
body, the faces or the thickness.

With *Sheet Parts* on, each step adds sheet rules to the timeline just
before the Panelize. Their thickness is the panel thickness, so changing
one changes the other, and the material decides how the sheet is made: a
wood or a plastic is a laser-cut sheet (*Sheet Rules* opened on them shows
Process *From Material*). Deleting the Panelize deletes its sheet rules
too, unless something else uses them; one Undo brings both back. The Bill of Materials' *Sheet
Parts* tab then lists each panel with its thickness, material, flat
length × width along the panel's own edges, area and 0 bends; *Add All to
Cut Sheet* there and *Nest Flat Patterns…* take the panels like any other
sheet part. A panel that is not a flat plate of the panel thickness (for
example one with a slanted wall) stays a plain body, and the Panelize
shows a warning saying so. When a later feature, such as a dado that does
not go through the panel, makes a panel no longer a sheet part, that
feature shows a warning that the panel has left the sheet list; a hole
through the panel keeps it in the list. A Panelize made before this option
existed keeps making plain bodies until you turn it on.

### Draft: Parting Line

Draft has a **Type**. **Fixed Plane**, the default, tilts the faces you
select about where they meet a plane (or about their fixed edges), with
the inputs Plane, Faces, Pull Direction, Fixed Edges, Draft Sides, Move
Parting Line, Angle, Flip Pull Direction and Tangent Chain.

**Parting Line** drafts faces from edges of the body: the parting line of
a molded part, which may be curved and need not lie in one plane. To make
such a line on a curved side, split the side with Split Face, for example
with a sketch spline projected across it. Then choose Draft, set Type to
Parting Line and pick:

- **Pull Direction**: a plane or a flat face (its normal; from a face into
  the material), an axis, a straight edge, a sketch line or a round face
  (its axis). Here it is needed.
- **Parting Line**: the edges. With Tangent Chain on, a click takes the
  edges that continue the clicked one smoothly.
- **Faces** (optional, with One Side): the faces to draft, one beside
  each edge of the parting line. Leave it empty and Draft takes the face
  on the side the pull direction gives. Pick the face yourself where
  both faces beside an edge fall away from it on the same side, such as
  a curved end wall under a sloping top, or where neither lies on the
  side the pull direction gives, such as a pocket's wall under a top that
  leaves its rim almost level: Draft cannot tell which face you mean and
  asks you to pick it in Faces. Faces that meet at corners, such as a
  pocket's walls, are drafted together, each ending where it meets the
  next. While Faces holds a
  face, Other Side is off, because the faces you picked decide what is
  drafted; Flip Pull Direction still decides which way the face leans.
  Clear Faces and Other Side counts again. A face of another body, both
  faces beside one edge, or an edge with neither of its faces picked is
  shown under Faces; nothing you picked is left out without a word.
- **Angle**: the draft. A positive angle leans the faces in as they go
  along the pull direction, so material is removed above the parting
  line.
- **Flip Pull Direction** reverses the pull direction.
- **Other Side** drafts the faces on the other side of the parting line
  instead. They lean out as they go against the pull direction, so the
  part widens below the line; flip the pull direction to make them narrow
  away from it instead.
- **Draft Sides**: One Side drafts the faces on one side of the line.
  Two Sides drafts the faces on both sides: those along the pull
  direction by Angle, those on the other side by **Angle 2**, both
  narrowing away from the line, as the two halves of a mold need.
  Symmetric drafts both sides by Angle. Other Side is for One Side only.
- **Tangent Chain**: the parting line runs on along the edges that
  continue it smoothly, such as round a rounded corner, and the faces
  there are drafted with the others. This also holds for a draft
  imported with its faces named.

Draft replaces each face beside the parting line with a surface that
starts at the line and leans at the angle, and trims the faces around it.
The parting line itself and the faces on its other side stay as they
are. The drafted faces keep their names, so a sketch on one follows it
when you change the angle or the pull direction. Where the faces are flat
and the parting line is straight, the result is the same as a draft about
those edges. Where the parting line turns a corner along one face, is too
steep for the angle, or has no face on the side you draft, Draft says so
and marks the place: split the face at the corner, use a smaller angle,
or turn on Other Side. Where both faces beside the line lie on the same
side of it, Draft says so too and asks you to pick the face in Faces.

A parting-line draft from an imported design opens in the Parting Line
type and can be edited there; a draft imported with its own fixed edges
opens in Fixed Plane, which shows them.

### Draft: Move Parting Line

A draft about a plane normally keeps the faces' size where they meet the
plane and narrows them away from it, so a molded part's outside gets
smaller at its ends. Turn on **Move Parting Line** (Fixed Plane, after
Draft Sides; off by default) to keep the outside size instead: the faces
keep their size at their far ends and lean out towards the plane, so the
part gets thicker towards the plane.

- **One Side**: the faces turn about their far end along the pull
  direction.
- **Two Sides** and **Symmetric**: each side turns about its own far end,
  by Angle and Angle 2. Where the two sides grow by different amounts
  (the plane is not in the middle, or the angles differ), they meet at the
  plane with a small step face lying in the plane.

The far end is measured over all the faces you draft on that side
together, so the faces of one side stay flush where they meet. For
example, the sides of an 88 x 88 mm plate drafted 3 degrees about the
plane through its middle, Symmetric, stay 88 mm apart at the ends and are
about 92.6 mm apart at the plane.

The check box is hidden while Fixed Edges holds edges (each face then
turns about its own edge) and in the Parting Line type. It is saved with
the draft and shown again when you edit it; patterns and mirrors of the
draft keep it.

### Tangent Chain

*Tangent Chain* is an option of Fillet, Chamfer, Shell, Draft, Replace
Face and Offset Face, and of Press Pull on faces with Continue set to
Offset. It is on by default. With the option on, Fillet and Chamfer also
take the edges that continue a selected edge smoothly. Shell, Draft,
Replace Face, Offset Face and Press Pull also take the faces that are
joined to a selected face through smooth edges. The hover then shows the
whole chain before the click. With the option off, the hover shows only
the edge or the face under the pointer. A Fillet can still run on past the
end of a selected edge along a round wall, such as a tube's bore, where
an earlier rounding rises before it, because it cannot stop there.

Some drawing programs close an outline a hundredth of a micrometre short
of its start. A pocket extruded from such an outline then has a wall
strip that thin across its rim, and the chain used to stop there. Fillet
and Chamfer now remove such a strip (anything narrower than a micrometre
where the chain breaks) before they work, so the chain runs round the
whole rim. Insert SVG closes such an outline exactly. A Fillet whose
radius is larger than the tightest bend of its edges allows, such as a
pocket's rim round the end of a narrow tongue of material, says so and
gives the largest radius that fits there, for example "at most 2.75 mm
fits".

So one click on a face of a rounded block offsets that face, its
roundings and the faces beyond them together, for example to grow a
whole curved region by a gap. With Tangent Chain off, Offset Face and
Press Pull move only the faces you select. Where such a face continues
smoothly into a face that stays, a step forms along the seam. An Offset
Face made before the option existed opens with it off and keeps its
faces.

With the option on, Draft tilts a rounded corner that runs along the pull
direction with the faces beside it. A rounding along the top edge of a
drafted side cannot be tilted: Draft makes it again at the same radius
between the drafted side and the top, which stays as it is. This also
works where a notch or a boss at the rim has cut the rounding or the top
into pieces, and with Two Sides and Symmetric, for example where the top
around a boss with a rounded foot becomes a ridge.

Draft also works about a sloped plane, such as the sloped face that
Split Body leaves on an extruded outline. The pull direction then runs
at an angle to the extrusion, and the straight sides and the rounded end
of the outline are all sides of one wall: Draft tilts them together, each
from where it meets the sloped face, so both sides of a symmetric outline
lean alike. This works while the pull direction runs less than 45 degrees
off the direction the sides were extruded in. Where Draft cannot tilt a
face, it says why and marks the face when you point at the message. For
example, a cylinder whose axis runs across the pull direction, or a cone
whose axis is not the pull direction, can be tilted only about a fixed
plane square to its axis.

A flat side can lean out past the edge of a curved face beside it that
Sweep or Loft made, for example the flat end of a swept body under the
sweep's curved top. Draft then continues the curved face past its edge,
straight on in the direction it runs there, until it meets the leaning
side. Leaning in, the side meets the curved face inside it, and the
curved face stays as it is. Where even the continued face does not meet
the side, Draft says so and marks the curved face: draft by a smaller
angle or the other way. This holds for One Side, Two Sides and Symmetric
alike.

Draft leaves the features near a drafted side as they are. A boss or pad
at the rim of the top keeps its shape and hangs over the side where the
draft leans the side in under it; a hole or notch at the rim breaks out
through the leaning side. Where the draft would push the side out over
the mouth of a notch and close it, or pull the side away from under a
feature standing on it, Draft refuses and says so.

Where the drafted sides meet exactly at the opposite face, that face goes
away and the sides end in a point or a ridge: a square block becomes a
pyramid, a longer one a roof. This works for flat sides, also when only some
of them are drafted (a gable roof), when the block stands on a larger body,
and in both types of Draft. To hit the angle exactly, enter it as a formula:
the four sides of a block 30 mm wide and 20 mm high meet at `atan(15 / 20)`.
What was built on the face that went away, such as a sketch, reports that
its face is missing. At a steeper angle the sides would meet before they
reach the face; Draft then refuses, marks the face and gives the largest
angle that fits.

A body hollowed with Shell without removing a face has a closed hollow
inside. Draft tilts only its outer faces; where an inward draft would lean
a side further in than the wall is thick, the side would cut through the
wall into the hollow, and Draft refuses and says so. Draft at a smaller
angle, or make the wall thicker.

Draft pulls along the normal of its **Plane** unless you pick a **Pull
Direction**: a plane or flat face (its normal), a construction axis, a
straight edge or sketch line (its direction), or a cylinder, cone or
round edge (its axis). The faces still turn where they meet the Plane;
the Pull Direction only says which way the mold comes off. You need no
construction plane square to the direction you want: pick the edge or
the cylinder that runs that way. **Flip Pull Direction** turns either
one round. A flat face picked as the Pull Direction points from the face
into the material, as it does when you pick it as the Plane; Draft
Analysis takes the face's outward normal instead, so use Flip Pull
Direction where you want that way.

With **Fixed Edges**, each face turns about a straight edge of its own
instead of about the Plane: pick one straight edge on each face, for
example the top edge of a flat end face whose other edge is an arc. The
Plane is then needed only for the pull direction, so you can leave it
empty when you pick a Pull Direction. A draft about fixed edges drafts
one side (Draft Sides: One Side), and an edge that runs along the pull
direction cannot be a fixed edge. A draft about fixed edges made by
opening an `.ipt` file shows its edges in Fixed Edges when you edit it.
Its Plane may show empty: the file's plane, which only gives the pull
direction, is kept until you pick a Plane or a Pull Direction.

With the option off, Fillet and Chamfer round or bevel only the selected
edges, also where an edge continues smoothly into one you did not
select, such as a straight edge that runs into a rounded corner. There
the rounding or bevel ends against the corner: it goes on straight past
the end of the selected edge until it leaves the body through the
corner's rounded face, and meets that face in a sharp edge. The corner
and the edges after it stay as they are. This also works where the bevel
or rounding is wider than the rounded corners can take: a chamfer 16 mm
along the top of a straight edge between two corners rounded with 3 mm
goes on as one flat cut past both corners and through the straight
sides beyond them, and a 6 mm rounding there goes on as one round. Where
the face beyond turns
the other way, towards the rounding (the rounded end of a slot), the
rounding or bevel runs out over the next edge instead: it gets shallower
along that edge and ends just before the edge's far end. Where the next
edge is too short for that, it ends flat at the corner. A fillet between
two round faces does neither: where an earlier rounding rises before it
along a tube's bore, it follows that rounding up at its full size, and the
flat face the rounding runs into cuts it off. A chamfer also
ends flat where the face beside the selected edge narrows to nothing at
the edge's end while the next edge carries on smoothly: a sloped face
running up into a top face, its side edge curving round a rounded wall
until it meets the top tangentially. The bevel then ends in a small flat
face across the edge, and the edge between the top and the wall beyond
stays sharp. Either of those two side edges can also be chamfered alone:
the straight one ends in a small flat face where the curved one begins,
and the curved one ends in one at each of its ends. The other edge stays
sharp. A fillet first
tries to end against the corner directly, which also works for very
small roundings and for Variable and Spline sizes. Where that does not
work,
a Variable fillet ends flat at the corner with the radius it has there, or
with a radius of 0 in a point ([Fillet](#fillet)). Fillets with an
asymmetric, spline or curvature continuous size cannot end these ways: for
them, turn Tangent Chain on or select the whole chain.

### Cutting across components

For a new **Extrude** with **Operation: Cut**, **Affected components**
lists the components that the current tool intersects. The names
include their assembly paths. Bodies that the root owns show under the
root. Uncheck a component to keep all its bodies unchanged. Or expand
its row to exclude single bodies. Hover over a row, or give it the
focus, to identify its geometry. The list scrolls independently of the
other command fields. While the preview is computed, the line over the
list says **Updating affected components…**. When the cut cannot be
computed at all, the line says why, as the message under the fields
does.

A new **Extrude** or **Revolve** cut from a sketch of a part in an
assembly starts with only that part checked. Other parts that the tool
intersects, for example parts you modeled at the origin before you
assembled them, are listed unchecked: check one to cut it as well.
**Select All** lets MitCad pick the targets automatically instead, as
below. A cut from a sketch of an assembly, and a cut in a design of one
part, start with the automatic targets. A cut of its own part alone does
not depend on where the other parts are: dragging the mechanism does not
compute it again, just as for a **Local Bodies** cut.

A cut can also use a sketch of another component, for example a sketch
of a linked master sketch design: the cut belongs to the component you
work in, and **Affected components** lists that component's bodies.
Extrudes and revolves saved with such a sketch in earlier versions cut
as well when you edit them and change them to **Cut**.

The preview obeys the checked targets. The material that the cut
removes shows in see-through red, and only in the bodies that it cuts. A
dashed outline shows how far the whole tool reaches, also through
components and bodies that you left out. The same holds for **Hole**, for
**Combine** with **Operation: Cut** and for the other commands that cut.

Exclusions stay when you change
the distance, the start, the direction or the profile. They also stay
for targets that are temporarily outside the cut. While MitCad picks the
targets automatically, it checks new eligible targets that the tool
intersects, except what the view hides. A component starts unchecked if
its light bulb is off, if a light bulb above it is off, or if Isolate
leaves it out. A hidden body of a shown component also starts unchecked,
also of the part a new cut starts with.

The rows of hidden targets say **(hidden)**. You can still check them.
When you edit a cut, it keeps its choices, whatever is hidden later.
**Select none** means no targets, and it disables OK. **Select all**
explicitly clears the exclusions. The saved feature keeps its choices
when you edit it, reopen it, undo it or redo it.

A linked component, and a component that is placed more than once, start
unchecked, with a reason under the name. Check one to machine that
occurrence in this assembly only: its design file and its other
occurrences stay as they are (see **Assembly cuts** under Components and
assemblies). The
active component is different: a cut made inside it changes its own
definition, like its other features. So it can cut its own bodies even
when the component has several occurrences, and every occurrence shows
the result. Its row says so. A component that moves against the active
component through joints starts unchecked, so that a hole for a shaft
does not cut the part that turns on it. Its row says why, under its
name. Check it to cut it as well: MitCad then cuts exactly the checked
components, and new components that the cut reaches are no longer
checked automatically. While you edit a linked design in place, the
assembly around it is listed unchecked, with the reason under its name:
the cut changes only the design. Older
cuts keep their **Local Bodies** scope when you edit them. When you open
an existing cut, MitCad does not add other component targets.

A cut never takes away a whole body of another component by itself.
While MitCad picks the targets automatically, it finds them again
whenever the design changes, so a part that comes to lie inside the
tool would otherwise vanish without anyone choosing it: for example a
part that goes back to its own placement when you delete the joint that
placed it. Such a body stays as it is, its row says **Lies wholly inside
the cut, so it is left as it is.**, and the cut shows a warning in the
Browser and the timeline. A cut that would only take away such whole
bodies fails and says so. To remove the part with the cut anyway, check
its component, so that MitCad cuts exactly the checked components.

**Mirror** and the patterns repeat such a cut only in its own component.
Other components do not stop them while neither the cut nor a copy
reaches them. When the cut also cuts another component, the mirror or
pattern fails and names that component: uncheck it in the cut's
**Affected components** to repeat the cut. When a copy would reach
another component's body, it fails too, instead of leaving that body
uncut.

### Inspect: Measure, Annotations and Section Analysis

The Inspect group is on the Solid tab, with all of these commands, and on
the Assembly tab, with those that check an assembly: Measure, Interference,
Motion Study, Minimum Distance, Tolerance Stack, Manufacturing Check,
Section Analysis, Physical Properties, Center of Mass and Add To-do. The
Make tabs have it too, and the Sketch tab has Measure. They are the same
commands on every tab. Where this chapter says after which command one is,
it means the Solid tab's group.

**Measure** (I) measures a distance, an angle, a length, an area or a
position. It also measures whole bodies. Use Measure for distances and
angles between items. Measure gives positions and distances in the
coordinates of the design, also for the parts of components. When you
pick two parallel planar faces or planes, the main *Distance* is the
perpendicular gap between their planes, including faces on different
bodies or component occurrences and a face against a construction plane. When
their finite boundaries do not overlap in projection, *Minimum distance*
below it gives the longer distance between their closest points. This
secondary row is omitted when the two values agree within 0.000001 mm.
The view draws the main dimension along the normal, starting at a face's
center when there is no common projection. Two fixed points (vertices,
sketch points or construction points, in any mix) show the straight
distance between them as *Distance*. Other pairs, where one pick is an
edge, a curve, a face, an axis, a plane or a body, show the distance
between their closest points as the main result, *Minimum distance*.

The Measure panel reads from top to bottom in the order you work: what
you pick, the result, what to do with it, and the history. The result
comes right under the picks. Between two picks their values come first,
the *Minimum distance* (or the *Distance* of two planes or two points)
in a larger type,
right under it its *Δx*, *Δy* and *Δz*, two planes' distinct *Minimum
distance*, then the *Angle*, the *Axis distance* and the *Center
distance*; hover over a distance to see the points it is measured
between, and its line lights up in the view. The view draws the main
distance as a solid line with a dot at each end, and the axes and the
axis distance as dashed lines, so you can tell them apart where they lie
on one line, for example between the edge of one hole and the wall of a
parallel hole. Two faces also show their *Total area*, two edges or
curves their *Total length*. Under them each pick
has a group titled by what it is, for example *Selection 1: cylindrical
face*, with its *Diameter*, *Radius*, *Area*, *Total boundary length*,
*Length*, *Volume*, *X*, *Y*, *Z*, *Axis through* and *Axis direction* as
they apply. A full circle's length is its *Circumference*; an arc's is its
*Arc length*, with the *Chord length* straight between its ends. The rim
of a hole through a ball or a slanted face is not a circle; it shows the
hole's *Cylinder diameter* and *Cylinder radius* with its own *Length*.
Where two holes cross, the rim between them shows its *Length* only. A body
shows its *Volume* and *Surface area*. A face's *Total boundary length*
adds its outer boundary and the boundaries of all its holes; a face with
holes, planar or curved, also shows them apart right under it: *Outer*,
the length of its outer boundary alone, and *Inner*, the boundaries of all
its holes added together. On a curved face (a cylindrical, conical,
spherical or toroidal face, or a free-form one) a rim that runs all the
way round, such as each end of a tube's wall, counts as *Outer*, the
outline of a trimmed wall too, and the rim of each cutout as *Inner*, also
where a hole crosses the line where the surface closes on itself. A closed
surface with only holes in it, such as a drilled ball, shows *Outer* 0. A
face without holes shows neither. A threaded face, such as a tapped hole's wall, also
shows its *Thread*: its size and pitch and whether it is cosmetic or
modeled, for example *M12x1.75, cosmetic*. Click a
group's title to fold it.

While Measure is open, the view shows the result beside the geometry.
Between two picks, the distance's two points are marked *1* and *2*, and
its *Δx*, *Δy* and *Δz* are drawn from point 1 to point 2 as one path
along X, then Y, then Z, in the view cube's red, green and blue. Each
line and the distance have a label with the panel's name and value; a
*Δ* value is point 2 minus point 1. A part shorter than 0.000001 mm is
not drawn. When the points lie along one axis, the distance's label also
shows that axis' value. Each item you picked has a label too, at the
place you clicked it: for example a face's *Area* and *Total boundary
length*, a round face's *Diameter* and *Area*, or a point's *X*, *Y* and
*Z*. After the second pick, the first pick's label stays beside the
second's, each in its selection's color. When the picks have axes, the
*Axis distance* has a label too (see below). Labels keep their size when you
zoom and follow the geometry when you turn the view; drag one to move
it. Point at a label or a line and its row in the panel lights up, and
the other way round. Right-click a value in a label and choose *Copy*.
Turn off *Show Δx Δy Δz in the View*, under the result, to hide the
X, Y and Z lines and their labels; MitCad remembers the choice.

To see each value also in the other measurement system, turn on *Also
show in inches* under it (in a design in inches, feet, yards or mils,
*Also show in millimeters*). Every length, Δx, Δy and Δz, radius and
diameter then shows the other unit after the design's: in a design in
millimeters a distance of 25.4 mm reads `25.4 mm (1.000 in)`, in a design
in inches `1.000 in (25.4 mm)`. Inches have at least three decimals, the
added millimeters as many as a design in millimeters shows. Areas and volumes are shown in the other
unit's square and cube, for example `645.16 mm² (1 in²)`. Positions stay
in the design's unit. The labels in the view and the history show the
same text as the panel. *Copy* copies the value in the design's unit
only. MitCad remembers the choice until you turn it off; the unit of the
design does not change.
Screenshots and *Capture and Annotate…* include the labels.

A *toroidal face* (a ring, or a rounding along a circular edge) shows
*Inner diameter*, *Outer diameter* and *Tube radius* in the design's
length unit. For a ring with a 25 mm radius to the middle of its tube
and a 5 mm tube radius, these are 40 mm, 60 mm and 5 mm. The values
describe the whole ring the face lies on. A rounding is only part of a
ring, so its diameters are those of the whole ring; its *Tube radius* is
the rounding's radius. A ring with no hole in the middle has no *Inner
diameter*. The card shown when you select the face without a command
shows the same values. Right-click a value and choose *Copy* to copy
its number and unit. At the bottom is the history. *Close* (or Enter or
Esc) closes the panel, as soon as MitCad has finished computing. With
several designs open, the panel stays with its design while you look at
another tab. Measure only measures: to keep a measurement in
the design, use *Dimension* on a Make tab ([Annotate](make.md#annotate)).

**Make Parameter…** keeps a measured value as a parameter that later
features use by name. Right-click a value in the panel (a *Length* or
*Total length*, an *Area* or *Total area*, a *Volume*, a *Diameter* or
*Radius*, a *Distance*, *Minimum distance*, *Axis distance*, *Maximum
distance* or *Angle*, a face's *Total boundary length*, *Outer* or
*Inner*, a vertex's or construction point's *X*, *Y* or *Z*, or the *Δx*,
*Δy* or *Δz* of a distance), or the same value
in the labels in the view, and choose *Make Parameter…* beside *Copy*.
*X*, *Y* and *Z* keep the point's position in the design's coordinates;
*Δx*, *Δy* and *Δz* keep the second point minus the first, sign
included, along the distance Main Distance shows.
MitCad asks for the name and proposes one from the value, for example
`total_length1` or `distance1`; if you type `name = value` as in a value
field, the name before `=` is taken. If the name cannot be used (it has a
space, it is a unit such as `mm`, or it is already in use), the dialog
says why under the field and *OK* stays disabled until you change it. It
adds a *Measured Parameter* to
the timeline at the marker, in one Undo step, and Measure stays open. Its
parameter is read-only (of the kind reference), as a driven dimension's:
the features after it use the name in their expressions, for example an
Extrude's *Distance* `total_length1`, and its value follows when the
measured geometry changes. A feature before it in the timeline cannot
use it. If a pick is gone (its body is removed or suppressed), the
Measured Parameter fails with a message and the parameter keeps its last
value. *Edit Feature* on its timeline row shows its picks and its value
and lets you change them; rename the parameter in *Edit Parameters*.
Sketch curves and points have no *Make Parameter…*. When Measure is
opened from the panel of another command, it offers *Copy* only and adds
nothing to the design. While a sub-component is active, the Measured
Parameter goes into that component's timeline and measures what the
component holds: its own bodies and those of the components inside it.
A value that uses a body outside it (of the root, a parent or another
component beside it) is not made; a message says why. Activate a
component that holds every pick, or the root, and choose *Make
Parameter…* again. A position (*X*, *Y*, *Z*, *Δx*, *Δy* or *Δz*) is not
made either while the active component's placement moves or turns it
from the design's coordinates, or while an exploded view shows the picks
moved apart: the parameter would differ from the row.

Measure also opens while the panel of Extrude or another modeling
command is open: press I, or choose Inspect › Measure on the Solid or the
Assembly tab. The
command waits with its inputs, selections and preview, and Measure
takes picks of its own. Measure measures the design as it is, not the
command's preview; the top of its panel says so. While you edit a
feature, it measures the design as rolled back for the edit. *Close*
(or Esc) brings back the command's panel as you left it. Measure adds no
Undo step. Meanwhile you can pan, orbit and zoom, and use the eyes,
Isolate and Unisolate in the Browser. They are kept as they are when the
command ends. Other commands, Undo and changes in the Browser wait until
the command ends.

The *Selection Filter* of the Measure panel says what a click picks.
With *Faces, Edges and Vertices* (the default), the bodies come first:
where a shown sketch's point or line lies on a body's corner, edge or
face, for example a sketch in the middle plane of a body extruded to
both sides, a click picks the body's vertex, edge or face, and the
highlight under the pointer shows it before you click. A sketch's curves
and points are picked where no body is under the pointer; while you edit
a sketch, its own curves and points are picked as before. *Sketch Curves and
Points* picks only sketch geometry, also where it lies on a body.
*Bodies* picks whole bodies.

*Points on Faces* measures between any two spots on the bodies, with no
sketch points made first: for example the clearance between two spots
on curved faces. Each click takes the point where the pointer hits the
face, without snapping to the face's corners, edges or the sketches on
it. While you move the pointer over a face, a mark follows it and shows
the point a click takes; the face itself is not highlighted. The first
click is *Point 1*, the second *Point 2*. The panel then shows the
straight *Distance* between them, with *Δx*, *Δy* and *Δz* from point 1
to point 2, and each point's *X*, *Y* and *Z*. The view marks the points
*1* and *2* and draws the line between them. They stay until the next
measurement starts or Measure closes: the third click starts a new pair
as its Point 1. The points are measured where the view shows them, also
on the parts of components and in an explode view. The History lists
each pair; two pairs on the same faces are two rows.

You can also select the first item before Measure: select a face, press
I, and click a second face. The selected face is *Selection 1*, and the
click is *Selection 2*. A body selected before Measure is *Body 1*
under *Bodies*. Other commands do the same where it fits: for example,
with an end face selected, *T-Nut Slot* takes the next click as its
*Mating Plate*.

Measure also works with axes. When you pick a round face, a circle, an
arc or a construction axis, the panel shows its axis: the center and the
direction. The view draws the axis as a dashed line while Measure is
open.
Measure gives the angle between any two picks with an axis, an edge
direction or a plane. When one of the picks has an axis, Measure also
shows the *Axis distance*: between two parallel axes their distance,
between skew axes the length of the shortest line between them, from an
axis to a vertex or a parallel plane the distance square to the axis.
The view draws it as a dashed line with a label of its own, *Axis
distance*, beside the distance's label, so that you can read, for
example, how far apart two holes are on their axes without looking at
the panel. Point at the label and its row in the panel lights up, and the
other way round; drag it aside like the other labels. *Show Δx Δy Δz in
the View* does not hide it. Between two circles or arcs, Measure also
shows the distance of their centers, in the panel.

**Main Distance.** While the two picks have an *Axis distance*, the
panel shows *Main Distance*, three buttons that choose which distance
comes first, with its Δx, Δy and Δz, the dimension line and the main
label in the view: *Minimum* (the closest points, as before), *Axis*
(center to center: the *Axis distance*) or *Maximum* (the farthest
points across the axes: the *Axis distance* and both radii, for two
round faces or round edges whose axes are parallel and whose far sides
are really there). The *Minimum distance* then follows as a row of its
own. Minimum is the default; right-click the buttons and choose *Make
Default* to start with Axis or Maximum. *Make Parameter…* on the *Axis
distance* or *Maximum distance* row keeps that distance as a parameter
that follows when the holes move, as the *Minimum distance*'s does.

**Along a direction.** To read how far apart two picks are along a
direction of your own, for example on an angled bracket, a chamfered part
or a turned sub-assembly, click *Direction* in the Measure panel and pick a
straight edge, a sketch line or an axis; or pick a plane or a planar face to
measure along its normal. The row *Along direction* under *Δx*, *Δy* and
*Δz* then shows the part of the distance that runs along it, always
positive, and the view draws it as a dashed line with a label. It is
measured between the same two points as Δx, Δy and Δz, also when *Main
Distance* chooses other ones. Between two parallel faces a direction that is
tilted to them gives less than their gap, not the longer way through at that
angle. You can pick Direction before or after the two items; the next click
then goes back to the selections. Direction stays while you measure pair
after pair, also when a click on empty space clears the picks; its **x**
clears it. The History keeps the value, and a click on its row brings the
Direction back too. It works with every *Selection Filter*, but not while
Selection 1 holds several items.

**Sketch curves.** A sketch curve's group shows more about it, in 2D
and 3D sketches alike. *Start* and *End* follow the curve's own
direction, from where it was drawn from to where it was drawn to.

- A line: *Length*, *Start*, *End* and *Direction*, the unit vector from
  Start to End. In a 2D sketch also its *Angle*, counterclockwise from
  the sketch's X axis as you look at the sketch from its Z side, from 0°
  up to 360°.
- An arc: its *Sweep angle*, the angle it turns through, also over 180°,
  with its *Start*, *End* and *Center* besides its diameter and lengths.
- An ellipse: its *Major radius*, *Minor radius* and *Center*; an
  elliptical arc also its *Start* and *End*.
- A spline: an open one's *Start*, *End*, *Distance between ends*,
  *Start direction* and *End direction* (the direction it runs at each
  end, also the one it arrives at its end in), and every spline's
  *Smallest radius of curvature*: where it bends most, the same as
  *Curvature Comb* finds. It is found by a search along the spline, so it
  reads *≈*; point at the row to see where it is. A straight spline reads
  *∞*, and a spline that stands still at a point, where its bend cannot be
  told, reads *unavailable*.
- A curve laid on a curved face, or a helix, keeps its length; an open
  one also shows its *Start* and *End*.

Two sketch circles or arcs, or one of them and a body's circular edge,
show their *Center distance*. One sketch curve that is joined end to end
with others adds a group *Chain (3 curves)*, or *Loop (4 curves)* when
they close: the curves a double-click on it would select, with their
*Total length* and, for a chain, its *Start*, *End* and *Distance between
ends*. Point at the group's title to see all its curves.

**Several edges or curves.** To add up the lengths of several edges, for
example a cutting path, a weld seam or a gasket along part of a contour,
hold Ctrl (Cmd on macOS) and click each edge: every Ctrl + click adds the
edge to *Selection 1*, and a Ctrl + click on an edge already in it takes
it out again. Straight edges, arcs, circles, splines and any other edge
count by their own length. The group *Selection 1: 3 edges* then shows
their *Total length*, each edge counted once, also in the other unit with
*Also show in inches* (or millimeters); the label of the last edge you
clicked shows it in the view, and pointing at the row or the group's
title lights up all the edges. With *Sketch Curves and Points*, or on a
sketch's curves with *Faces, Edges and Vertices*, Ctrl + click adds
sketch curves the same way: *Selection 1: 3 curves*. Only edges, only
faces (below), or only sketch curves, are added together: a Ctrl + click
on a vertex or a point, or on a sketch curve while Selection 1 holds
edges, is an ordinary click. While Selection 1 holds several edges, *Selection
2* is hidden and empty; a click without Ctrl starts a new measurement
with that item as Selection 1. The history keeps the count and the
Total length (*3 edges of Body1*, *Total length 120 mm*). For a whole
closed outline you need no Ctrl: one click on a planar face gives its
*Total boundary length*, and one click on a sketch curve of a closed
profile gives the loop's *Total length*. Ctrl + click adds to Selection 1
only while *Selection 2* is empty; once Selection 2 holds a pick, Ctrl +
click chains measurements instead (below).

**Several faces and their boundary.** Ctrl + click (Cmd on macOS) adds
faces to *Selection 1* the same way. Tick **Tangent Chain** (under
Selection 2; off by default, so that Measure measures the face you click)
and one click on a face takes all the faces that continue it smoothly:
on a sheet-metal part, a flange, the bend across its radius and the next
flange, up to sharp edges such as the sheet's thickness edges. The
highlight under the pointer shows the chain before you click. The group
*Selection 1: 3 faces* shows their *Total area* and the *Boundary length*
of the set: the edges two picked faces share, such as a bend's tangent
lines, are left out. Where the set has holes, *Outer* and *Inner* split
it as for one face. Point at Boundary length to light up its edges. Then
Ctrl + click an edge of that boundary: Selection 1 becomes the edges of
the loop the edge lies on (the outer loop or a hole's), with their *Total
length*; a Ctrl + click on one of them takes it out, for a part of the
contour. On a folded sheet these lengths run on the folded faces: an edge
across a bend is an arc of the bend's inside or outside, not the bend's
length in the blank. For the blank's own cut lengths use the Flat
Pattern (next).

**A sheet's Flat Pattern.** With *Bodies*, pick a sheet-metal body: a
group *Body 1: Flat Pattern* follows its own, with the developed blank's
*Outer* (its outer cutting perimeter, for a laser or plasma quote),
*Inner* (its holes and cut-outs added together) and *Total boundary
length*: the lengths of the cut contours its Flat Pattern DXF holds.
Bend lines and form marks are no boundary. A sheet without a Flat Pattern
yet is developed with the settings a new one gets; when it cannot be
developed, the group says why. The History keeps *Flat Pattern outer* and
*Flat Pattern inner* with the body's values. While **Show Flat Pattern**
shows a sheet flat, Measure does not measure its faces, edges and
vertices (they would be the folded sheet's): it says so, and Bodies
gives the blank's lengths.

**Chaining measurements.** With *Selection 1* and *Selection 2* picked,
hold Ctrl (Cmd on macOS) and click the next item: what was Selection 2
becomes Selection 1, and the item you clicked becomes Selection 2, so the
new measurement runs from your last pick to the new one (its Δx, Δy and
Δz too). Each Ctrl + click goes one step further along, for example from
hole to hole, and each measurement gets its own row in the History. The
same works for *Body 1* and *Body 2* with *Bodies*, for the sketch
curves and points with *Sketch Curves and Points*, and for *Point 1* and
*Point 2* with *Points on Faces*. A click without Ctrl replaces Selection
2 as before (with Points on Faces, the click after a pair still starts a
new pair).

**Starting over.** Click on empty space in the view (a click, not a drag,
without Ctrl or Shift) to clear every pick of the Selection Filter:
*Selection 1* takes the next click, and the panel shows no result until
you pick again. A *Direction* you picked stays. The History keeps the
measurement you cleared; click its row to show it again. The **x** beside
each selection still clears just that one, and a drag from empty space is no click: it does what it did
before (a window selection, or the view's navigation). Measure
opened over another command does the same, and Close brings that command
back.

When every pick is in one sketch, *Coordinates* under the picks offers
*Design* (the default) or *Sketch*. With *Sketch*, positions, directions
and *Δx*, *Δy* and *Δz* are along the sketch's own axes, in the panel
and in the view: two points of a tilted 2D sketch then show *Δz* 0.
Lengths, radii, angles and distances stay the same. A line's *Angle* is
always the sketch's own. The history keeps *Sweep angle*, *Smallest
radius of curvature* and *Center distance*, and showing a row again
shows it in the coordinates it was taken in.

The Measure panel keeps a *History* of the measurements you take, newest
first. It is folded at the bottom of the panel: click *History* to open
it. Each row is one line: its number, its main value and what you picked
(`3.  6.843 mm   Face ↔ Face`); hover over a row to see all of it. Click
a row to show that measurement again. Right-click a row for *Show*
and *Copy*, which copies the row as tab-separated
text, for example into a spreadsheet. The *⋯* button at the end of the
history's title has *Copy All*, which copies all rows, and *Clear*,
which empties the history. The history stays while the design is open,
also when you close and open Measure again. It is not saved with the
design. A row whose geometry is gone is gray.

**Annotations.** To keep a measurement in the design, use *Dimension*
in the Annotate group of a Make tab ([Annotate](make.md#annotate)): pick one
or two faces, edges, vertices or construction geometry and click *Add*.
The measurement becomes an *annotation*: a dimension drawn in the view
as on a drawing
(ISO 129 style, millimeters). MitCad names it after
what it shows (`Distance1`, `Angle1`, `Offset1`, `Diameter1`, …).
Sketch curves and points cannot be kept: pick the body's corners or
edges instead. The other commands of the Annotate group add other
annotations on one face, edge or vertex: *Note* adds a *leader note*, an
arrow to the pick and a text of one or more lines; *Datum Label*,
*Feature Control Frame* and *Hole Callout* are below. *Annotations…*
opens the Annotations window.

**Hole callouts.** Choose *Hole Callout* in the Annotate group of a
Make tab and pick a hole — its wall, its counterbore's or countersink's
face, or its rim — then click *Add*. MitCad writes the hole as a drawing does, from the hole
feature, in the symbols of ISO 129-1: how many holes the feature has on
that body, with the copies patterns and mirrors made of them (`4x`), the drill's diameter (`Ø6.6`) or a tapped hole's thread (`M8x1.25
- 6H`, a custom thread's designation or size, class and number of starts), `THRU` or the depth
(`↧ 15`), and on a second line the counterbore (`⌴ Ø11 ↧ 6.8`) or the
countersink (`⌵ Ø12 × 90°`). The arrow points at the hole's edge where
you clicked it. The callout follows the hole: change its size, depth or
thread and the text changes too. On a pattern's copy of another size
(*Size per Step*, a stepped parameter, a table's row) it writes the copy's own sizes. A round face that is not from a hole
feature gets its diameter. To add a position frame under it, as on a
drawing, select it in the Annotations window and click *Add Frame…*.

**Datum labels and feature control frames.** For geometric tolerances
(ISO 1101), choose *Datum Label* or *Feature Control Frame* in the
Annotate group of a Make tab and pick one face, edge, construction
plane or construction axis (not a vertex or a point: they mark a
feature). *Datum Label* adds a *datum label*: a
letter in a square on a leader that ends in a filled triangle on the
pick (ISO 5459). MitCad
offers the first free letter, A, B, C …; it skips I, O and Q, and each
letter is used once; type another letter in *Letter* to choose it.
*Feature Control Frame* adds a *feature control frame* on a leader
with an arrow to the pick: a row of boxes with the characteristic's symbol
(straightness ⏤, flatness ⏥, circularity ○, cylindricity ⌭, profile of a
line ⌒ or of a surface ⌓, parallelism ∥, perpendicularity ⟂, angularity
∠, position ⌖, concentricity ◎, symmetry ⌯, circular ↗ or total runout
⌰), the tolerance zone's width, and the datum letters it refers to in
order. Tick *Cylindrical zone (Ø)* for the zone of an axis, and choose a
*Material condition* (Ⓜ maximum, Ⓛ least material) where the
characteristic takes them. A form tolerance (straightness, flatness,
circularity, cylindricity) refers to no datum; parallelism,
perpendicularity, angularity, concentricity, symmetry and runout refer to
at least one. To put a frame under a dimension instead, select the
dimension in the Annotations window and click *Add Frame…*: the frame
stands just below the dimension line and moves with the dimension. A
frame that refers to a letter no datum label has, of the design or of a
drawing, shows a warning in the window. When you change a datum label's
letter, the frames that refer to it follow, in the design and in the
drawings. A frame refers to single datum labels: common datums (A-B)
are not supported yet.

The annotations go to other programs, and come in from them, in STEP AP242
files ([Annotations in STEP
files](import-and-export.md#annotations-in-step-files)).

**How annotations look.** Annotations are drawn as a technical
drawing's dimensions are (ISO 129-1, ISO 3098, ISO 128, ISO 1101), on a
light and on a dark background alike: technical lettering in the style of
ISO 3098 type B (a bundled font) with no box behind it, crisp thin
lines, small closed filled arrowheads that lie in the annotation's plane
like its text, extension lines that start a little off the edge, corner
or face you picked and run a little past the dimension line. Feature
control frames and datum labels are outlined in the same thin lines, two
text heights high; the datum label stands on a short stem square to its
face, ending in a filled triangle on the face (on a flat face, on its
outline as you see it, the triangle's base along it), a note's or a frame's
leader on a face ends in a dot, one on an edge in an arrow. A selected
annotation is drawn in the selection's blue, one under the mouse in the
hover color, with the same thin lines and text; the faces and edges it
measures are not filled in.

- *Color.* A new annotation is drawn in *Auto*: near-black on a light
  background or over a light body, a light gray over a dark background:
  a line takes the one that shows over what it crosses, a text the one
  for what lies behind most of it. In its editor or with *Color…*
  in the Annotations window choose *Auto*, *Black*, *Dark Gray* or
  *Custom…* for any other. Designs saved by older versions, whose
  annotations took orange, blue, green, magenta, violet and amber in
  turn, open with those in *Auto*; a color an annotation has of its own
  stays and is offered in the list. Snapshots and Render Image draw *Auto*
  for the background of the picture itself. A color chosen in the editor
  opened from the view (a double-click on the annotation, or *Edit…* in
  its context menu) shows at once: the annotation is no longer drawn in
  the selection's blue. A click on empty space in the view clears an
  annotation's selection. In the view, *Black*, *Dark Gray* and other dark
  colors get a thin light gray outline where they lie over a dark
  background or a dark body, so that they stay readable; the color itself,
  snapshots, prints and exported files are unchanged.
- *Text height.* All texts of a design's annotations are one height in
  millimeters, lying in the annotation's plane, so they grow and shrink
  with the design as you zoom, like the lines. *Auto* takes 2.5, 3.5, 5, 7
  or 10 mm by the size of the design. Choose another with *Text Height…*
  in the Annotations window. A text is drawn to the design's scale: a
  50 mm text is as tall as a 50 mm cube beside it at any zoom, and grows
  as you zoom in. Zoomed far out it stays at least about 9 pixels high,
  so that the values of a whole assembly stay readable; a leader's
  landing then grows with its text. Snapshots and Render Image draw the
  texts the same way; a drawing writes them in its own text height on
  the sheet.
- *Leaders.* A note's or a hole callout's text moved nearer its arrow
  than its landing is long takes a shorter landing, so that the leader
  never bends back past the arrow's point.
- *Reading direction.* A text reads from the bottom or from the right of
  the screen from any side you look at it: never upside down or
  mirrored; a vertical or nearly vertical dimension reads from bottom to
  top.

A dimension lies in a plane, not facing the screen: a length in a plane
of the part that holds it — a flat face at a picked point, or else a
coordinate plane through the points — the one most facing you when you
kept it; a radius in its circle's plane, an angle in the plane of its
sides; a diameter added in the view faces you as a note does, otherwise
in its circle's plane. A length's dimension line is placed outside the
body, on the side towards you when you kept it, six text heights clear
of its outline, so that its extension lines leave the body at its edge;
a length between two flat faces moves along them to their edge on that
side and to their far edge, so that it stands outside the part as on a
drawing. A second dimension parallel to it on the same side goes two
and a half text heights further out. A diameter is a leader from outside
the circle with its arrow on the rim, its text level on a short landing.
Notes, feature control frames and hole callouts put their text out of
the part the shortest way on an oblique leader (up and out to a side, or
down and out), with a short landing level with the first line, without
crossing those placed before it and off the dimension lines; their lines
are set flush left. A datum label stands on its stem off the face. A
frame added to a hole callout hangs under its lines, flush with them. *Automatic* in the editor places it so again. An annotation whose
plane you see edge on fades away.

Drag an annotation to move it:

- *The text of a length.* Drag it away from or towards the measured
  points and its dimension line, arrows and extension lines go with it;
  drag it along the line and it slides there, the line running on under
  it past an end. Release to keep the place, one undo step.
- *The dimension line of a length, or an angle's arc.* Drag it farther
  from or nearer the measured points; the text goes along. You can take
  the line of a length between two flat faces to the other side of the
  part; between the faces' two edges it stays at the nearer one.
- *The text of any other annotation* (a radius, a diameter, an angle, a
  note, a callout): only the text moves, and its leader follows.

A place you dragged it to is kept. The places are kept relative to the
picks, so the annotation follows the design when it changes: a note or a
hole callout on a round edge or a hole's wall keeps its arrow on that
edge or wall, on the side you picked, also when the part's height or the
hole's size changes. On a mesh body the arrow goes to the nearest point of
the changed mesh.

Click an annotation to select it, in the view or in the Annotations
window. MitCad draws it in the selection's blue and outlines the faces
and edges it is attached to, with a mark at a point. On a mesh body the
outline follows the mesh's border and its sharp edges. Click an empty place
in the view or press Esc to deselect it. Press Delete to delete the
selected annotation; the part's geometry stays, also when you had
selected a body before it. Undo brings the annotation back.

Double-click an annotation in the view to edit it: its name, kind,
prefix (Ø, R), decimals, your own text before or after the value or in
its place (`4 x`, `THRU`), its tolerance, color, group and whether it
is shown. A tolerance is symmetric (`±0.1`), deviations (`+0.2` over
`-0.1`), limits (the largest and the smallest size, `10.1` over `9.9`;
type them as the sizes in the editor), or an ISO 286 fit code (`H7` for
a hole, `g6` for a shaft) whose deviations MitCad can show in brackets.
You type a length's tolerance in the design's length unit, here and with
*Tolerance…* in the Annotations window: in an inch design, type `0.005` for
±0.005 in. An angle's tolerance is in degrees.
Fit codes cover sizes up to 500 mm, the grades IT5 to IT11 and the
common holes and shafts (C to S, c to s); a radius takes the fit of its
diameter. A tolerance shows the decimals it needs, whatever the value
shows. A right click on an annotation offers *Edit…*, *Hide*, *Delete*
and *Annotations…*. While a command or a sketch is open, a click on an
annotation goes to the design as any other click.

The editor also shows what the annotation points at and its plane. Click
*Pick Again…* beside a pick to choose another face, edge, vertex or
datum in the view, or *Pick…* beside the plane to lay the annotation in
a planar face's or a construction plane's plane; *Automatic* gives the plane
back to MitCad. The editor closes for the pick, a banner says what to
pick, and the editor opens again after it. Press Esc to cancel the pick.
A radius, a diameter and an angle have no plane to pick: they lie in
their circle's plane or in the plane of their sides. A frame under a
dimension stands in the dimension's place; to put it on a leader, set
*Placed* to *On its leader* and click *Pick Again…* or OK. When it
stood on a vertex, a point or a whole body, MitCad asks you to pick the
face, edge or axis its leader points at first.

The **Annotations** window (*View › Annotations…*, the *Annotations*
button in the Annotate group of a Make tab, or the browser's *Annotations*
folder; the folder's eye hides or shows them all in the view, see
[Browser](browser-timeline-and-parameters.md#browser)) lists every
annotation: name, kind, value, tolerance, own text, color, group and
whether it is shown. Search it, filter it by kind or group, and sort it
by any column. Select several rows to change their color, group,
decimals or tolerance together, to show or hide them, or to delete them;
each change is one undo step. **Space** also shows or hides the selected
rows: it hides them all when the first one is shown, and shows them all
when it is hidden. *Text Height…* sets the height of all the
design's annotation texts (*Auto*, 2.5 to 10 mm, or a height you type). Choose a group in the filter and click
*Hide Group* or *Show Group* to hide or show all of its annotations. A
row you select is highlighted in the view, and so are the faces, edges
or datums it points at, in its color; double-click it to edit it.
When a pick of an annotation is gone, its row shows a warning and says
why; the annotation comes back when the pick does.

The browser lists the annotations one by one under *Annotations*, each with
an eye. Right-click one and choose *Show* › *In Full*, *By Name*, *By
Number* or *Hidden*. A busy model is easier to read when only the name or
the number stands there. The number is the annotation's own: MitCad gives it
once, also when you delete the annotation. Drawings and STEP files get the
full annotation, however the view shows it. You can link to an annotation
from a page of the [Notebook](notebook.md#links-and-values), also to a hidden
one.

A note can show a property or a parameter: write `{Mass}`, `{Part Number}`
or `{param:Length}` in its text, as in a drawing's text. It shows the value of
the component that the note points at, and follows it. A name that MitCad does
not know stays as you wrote it.

The design file saves the annotations and their text height. Designs
saved with measurement objects open with them as annotations, with the
same values. A design
with dimensions kept from the view needs this version of MitCad: Keep
stores the plane and the places you saw them in, which older versions do
not read.

*Export Snapshot* (File › Export…, its type Snapshot of the view) saves a picture of the view, 2 or 4 times as
large as the view or a width in pixels, optionally with a transparent
background, with the shown annotations drawn over it: all of them, none,
or the shown annotations of one group. *Render Image* also draws the
shown annotations over the image it saves.

*View › Quick Snapshot* (**Ctrl+Alt+E**, on a Mac **Cmd+Option+E**)
saves the view as it is at once, without a dialog, from every workspace:
the Design workspace, Make, the Render workspace (with the rendered view)
and an open drawing, whose sheet it saves as shown. The picture is as large
as the view, opaque, with the annotations the view shows. It goes into the
folder of the design, named after the design with the next free number:
`Bracket_001.png`, `Bracket_002.png`, and so on; no file is replaced. A
design that is not saved yet uses the folder of your last export; when
there is none, the Export Snapshot dialog asks once. **Preferences ›
Files and Saving › Quick Snapshot format** chooses PNG (the default) or JPEG. The
status line says where the picture was saved.

Outside a command, the selection card shows measurements of the
selection. When you select an edge, the card shows its length. For a
circular edge the card also shows the radius and the diameter. For a
selected face the card shows its area. For a body the card shows its
area and its volume. The values are in the unit of the design, as
**Measure** shows them: in a design in inches, the rim of a cylinder of
radius 1 in has a length of 6.28319 in, a radius of 1 in and a diameter
of 2 in; areas are in in² and volumes in in³. The values update after
edits, after undo and when you change the unit of the design. Measure's
*Also show in inches* does not change the card: it shows the unit of the
design only.

When you select exactly two items, the card also shows what lies between
them, so you do not need to start **Measure** for a quick look. Click the
first item and Ctrl+click the second (Cmd+click on a Mac). It works for
faces, edges, corners, sketch curves and points, and construction planes,
axes and points. The card shows the **Distance** or the **Minimum
distance**, the **Angle** when both items have a direction, and for two
holes, circles or arcs the **Axis distance** and the **Center distance**.
For example, two opposite edges of a plate show *Between edges*, *Minimum
distance: 30 mm*, *Angle: 0°*. Start Measure when you also need the
distance along X, Y and Z.

While you edit a sketch, select two of its points in the same way with no
tool running: the Sketch Palette, or the 3D Sketch Palette, shows their
**Distance**. Refer to [Sketch mode](sketches.md#sketch-mode).

The card lists up to eight items. Hover over the text to show their
full geometry references.

When you select two or more items that can be added up, the card also
shows their totals under the items: **Total length** of edges (two edges
of 2743 mm and 2993 mm give *Total length: 5736 mm*), **Total area** of
faces, and **Total area**, **Total volume** and **Total mass** of bodies
and components. The totals count every selected item, also the ones
after the first eight. Different things are never added together: edges
and sketch curves, faces, profiles and bodies each have their own total,
named so when the selection has more than one of them (*Total area of
faces*, *Total area of bodies*). A body that you select with its
component counts once, and a component placed twice counts twice. When a
value of one item is missing (a body without a material has no mass, a
surface body has no volume), the total says *unavailable* instead of a
total of the rest.

The card can also show the **Mass** and the **Material** of a selected
body or component, as **Physical Properties** gives them: the material
at the place you selected, with a material set for that component or
placement, and *Mixed* for a component of several materials. A body
without a material has no mass: the card says *Mass: unavailable (no
material)*.

Choose what the card shows on the **Selection card** page of
**Preferences**, on its **Selection card** row: its **Lines** menu turns **Component**, **Body**, **Area**,
**Volume**, **Mass**, **Material** and **Totals** on and off. By default
the card shows Component, Body, Area, Volume and the totals; Mass and
Material are off. Every open window follows the choice at once, in both
layouts, and MitCad keeps it for the next start. The settings button (a
gear) at the right end of the card's first row, after the Select Parent
arrow, opens that page; the card and your selection stay as they are.

The card never holds up the window. It shows at once when you select,
with the names of what you selected; values that take long to measure,
such as the area and volume of a large body, appear when they are ready.
Until then their lines keep their place, and after a moment the card says
*Measuring…* with a small busy mark at its top right corner. You can turn
the view, open a menu, select something else or start a command
meanwhile; a new selection stops the old measuring. The card measures
only what its lines show: with **Area** and **Volume** off (and no **Mass**, **Material** or
totals shown), selecting a body measures nothing.

**Section Analysis** cuts the bodies at a plane and shows the area and
the outline length of the cut. Pick a planar face or a plane under
*Faces/Plane*. *Distance* moves the cut along the normal of the plane,
and *Flip* cuts away the other side. To cut at a slant, pick an *Axis*
(a straight edge, a sketch line, a construction axis or an origin axis)
and type an *Angle*, or drag the ring around the axis. The plane turns
about the axis by that angle, and Distance then moves the turned plane
along its own normal. You do not need a construction plane for a
slanted cut. An Angle needs an Axis, and the axis must not be along the
normal of the plane. OK keeps the section in the Analysis folder of the
browser; Edit Section Analysis opens it again with its axis and angle.
A design with a turned section needs this version of MitCad.

To look into a hole, a boss or an assembly, you can also pick one face or
edge under *Faces/Plane* instead of a plane:

- a cylindrical face, such as the inside of a hole or the outside of a
  boss (also a conical face or a round fillet): the cut goes through its
  axis;
- a circular edge or arc: the cut goes through the axis of the circle;
- a straight edge: the cut goes through the middle of the edge, square to
  it.

For a face or a circle, the cut first lies in the direction of an origin
plane: XZ for an axis along Z, XY for an axis along X or Y (for an axis
at a slant, the first of XY, XZ and YZ that is at least 45 degrees from
it). The direction of the view does not change it. Type an *Angle* to
turn the cut about the axis of the face or circle; you do not need an
*Axis* for this. The cut follows the face or edge when the model
changes. If the face or edge is gone, the section is red in the Analysis
folder.

To start quickly, select one such face or edge (or a planar face or a
plane) first and then start Section Analysis: it uses the selection as
the plane and shows the section at once. With any other selection, or
with more than one item selected, the panel opens with nothing picked.

If you picked the wrong face, plane or edge, click the **✕** beside
*Faces/Plane*. The cut goes away and the bodies are whole again, without
caps or totals, and *Faces/Plane* is ready for the next pick. In Edit
Section Analysis this hides the cut only while the panel is open:
**Cancel**, or **OK** with *Faces/Plane* still empty, leaves the saved
section as it was and shows it again.

When the Distance puts the Section Analysis plane past every body, the
panel shows a warning instead of the zero area: "it cuts them all away"
when the view no longer shows the bodies, "it cuts nothing" when it shows
them whole. Change Distance, or turn on Flip to keep the other side. A
section you keep in the Analysis folder tells it in the tooltip of its
row: "The plane does not cut any shown body." A plane that cuts only a
thin sliver off a body is a cut, and nothing is said.

Sometimes MitCad cannot cut a body at the plane. It then tries again
with a small tolerance, and then with the plane moved by 0.000001 mm,
which you cannot see. A plane through the axis of a revolved body, in
the plane of its profile, needs this. When no try works, MitCad shows the
body whole and tells you so once: the message band shows "Section1 could
not cut Body1; it is shown whole." (with several bodies, how many and the
first names), and the message history keeps the reason for each body.
The row of the section in the Analysis folder turns to the warning color,
and its tooltip names the bodies and the reasons. The warning goes away
when you hide the section or when it cuts the bodies again. The Section
Analysis panel and a cleared *Above Sketch* in the Sketch Palette tell it
the same way.

**Section Analysis** draws a cap over every cut face. A cleared **Above
Sketch** in the Sketch Palette draws the same caps. Thin parallel lines at 45 degrees cover a
cap. A cap has the color of the component that owns its body. This is
the color of the band of that component in the Timeline. Thus you can
tell the components of an assembly apart on the plane.

The caps of the root component are orange. The lines are a darker shade
of the color of the cap. From one component to the next, the lines
alternate between 45 degrees and 135 degrees. The lines stay in every
visual style. They also stay when MitCad draws the bodies in Component
Colors, by appearance or rendered. The lines are the same distance apart
on every cap of the section, on a small component and on a large one.
This distance follows the size of all the bodies you show (about a 150th
of their diagonal), so it does not change when you move the plane.

A face or a body you select is filled in the selection's color only where
the section keeps it. The part that is cut away stays empty. The same is
true of an edge or a vertex you select and of a feature you point at in the
timeline. When the section cuts an edge into pieces, such as a circle into
two arcs, click any of them to select the whole edge.

The rings that show a cosmetic thread are cut at the plane together with
their body, also those of linked designs and library components. A cleared
*Above Sketch* cuts them in the same way. The rings on a sheet that you show
as its Flat Pattern stay whole, because a section does not cut that sheet.
The rings of a component that an explode view moves stay whole too.

MitCad cuts the bodies for Section Analysis in the background, and the
window stays responsive. While you drag the Distance arrow or the Angle
ring, the view shows each cut as soon as it is ready and then cuts where
the arrow or the ring is now. In a large assembly a cut can take longer.
The view then shows the bodies open at the new plane, without caps and
lines, and follows the arrow, the ring or the value you type. The caps and
lines come as soon as the cut is ready: when you stop moving, let go or
have typed the value. A body that you show or change meanwhile is drawn
whole until its cut is ready. The area and the outline length come after
the view shows the new cut.

#### Draft Analysis

**Draft Analysis** (Inspect group, after Print Analysis) checks a part
before it is molded or cast. It colors each face by its draft: the angle
between the face and the direction the mold opens, the pull direction.
It changes no body and no feature.

The panel starts with the selected bodies, or with every visible solid
body and mesh body. While **Isolate** is on, it starts with the bodies
that the view shows. These are the options:

- **Pull Direction:** optional. Select a construction plane or a planar
  face (the pull is its normal), or a construction axis, a straight
  edge or a sketch line (the pull is along it). Without one, the pull is
  the +Z direction of the design.
- **Flip:** the pull goes the other way.
- **Angle** (1 degree, from 0 to less than 90): the least draft a face
  needs to come out of the mold.
- **Refinement** (**Low**, **Medium**, **High** or **Custom**; Medium at
  first): how finely curved faces are divided into flat triangles, each of
  which has one color. A finer division follows the border between two
  colors on a curved face more closely and gives a more exact area. It
  also takes longer. A coarse division can color triangles beside a hole
  or a slot in a curved face wrongly; choose a finer one if you see that.
  **Custom** shows two fields: **Surface Deviation**
  (from 0.0001 mm to 100 mm) is the largest distance between the triangles
  and the face, and **Normal Deviation** (from 0.5 to 90 degrees) is the
  largest angle between neighboring triangles. The refinement changes only
  this analysis, not the body, the view or an export.

In the view and in the panel's legend, each face has one of three
colors, the same on a light and on a dark view background:

- **light orange:** the face has less draft than the angle, either way. It
  needs more draft.
- **blue:** the face has the angle or more towards the pull. It comes
  out when the mold half moves along the pull.
- **violet:** the face has the angle or more against the pull. It comes
  out only when the other mold half moves the opposite way.

The colors are lightly shaded, so that you see the shape of a curved face.
The edges of the bodies are drawn over the colors as the visual style
draws them: with **View › Visual Style › Shaded with Visible Edges Only**
you see the edges in front, with **Shaded** none. The edges have the color
and the width from Preferences. The borders of the triangles are not
drawn.

A curved face is colored where it is steep, not as a whole. The panel
shows, for each body and in total, the area of each color and its share
of the area. Draft Analysis does not look for undercuts: a face that
another part of the body hides along the pull gets the color of its own
draft.

**OK** keeps the analysis in the **Analysis** folder of the browser as
`Draft1`. Use the light bulb to show or hide it; one analysis is shown
at a time. Double-click it to edit it. You can rename and delete it like
a section analysis. The analysis keeps its refinement; one from an older
design has Medium. The pull direction follows the face or edge when
the model changes. If a body or the pull direction is gone, the analysis
is red and its tooltip tells why.

To get the parting line of the part as a curve, check **Open Silhouette Curve
after OK** above the results. **OK** then keeps the analysis and opens
[Silhouette Curve](create-features.md#silhouette-curve) with the same solid
bodies and the same pull. The curve starts at a draft angle of 0 degrees, the
parting line itself. Enter the analysis' **Angle** to get the curve where the
faces reach that draft, and use **Flip** for the opposite side. **Cancel** in
Silhouette Curve makes no curve and keeps the analysis.

- Do not use the border between two colors as the parting line. The light
  orange band covers all the draft below the angle, and its border moves with
  the **Refinement**. The curve does not.
- Mesh bodies are left out, because they have no surfaces to find a curve on.
  The panel names them.
- The option needs solid bodies of one component. The curve goes into that
  component, which becomes the active one.
- In a component that is turned in the design, the pull can run along none
  of the component's own axes. The option is then off. For **Pull Direction**
  pick an axis, edge or planar face of the component itself.

#### Symmetry Check

**Symmetry Check** (Inspect group, after Draft Analysis) tells whether
a solid body is symmetric about a plane, and which faces are not. Use
it on an imported body before you model half of it and mirror it, or
after an edit to find the faces that lost their symmetry. It changes no
body and no feature.

The panel starts with the selected solid bodies, or with every visible
solid body. While **Isolate** is on, it starts with the solid bodies that
the view shows. Each body is checked against itself only: another body
never counts as its mirror image. These are the options:

- **Plane:** how you give the plane of symmetry. The panel waits until
  you pick it.
  - **Single Reference:** pick an origin plane, a construction plane or
    a planar face (its plane, extended without end).
  - **Two Faces:** pick two parallel planar faces. The plane lies
    midway between them; two faces in one plane give that plane. Faces
    that are not parallel are refused.
  - **Two Points:** pick two points: vertices, construction points or
    sketch points. The plane goes through their middle, across the line
    that joins them. Two points at the same place are refused.

  The order of the picks and the faces' sides do not change the plane.
  The faces and points may belong to other bodies.
- **Tolerance** (0.01 mm, shown in the design's length unit): how far a
  mirrored point may lie from the body and still count as matching. It
  must be more than 0.

MitCad mirrors every point of each face in the plane and measures how
far the mirrored point lies from the faces of the same body. In the view
and in the panel's legend, each face has one of three colors, lighter
on a dark view background; the pointer over a face names its class:

- **teal, Symmetric:** every point of the face matches. A face that lies
  across the plane can be symmetric with itself.
- **violet, Asymmetric:** some points of the face match and some do not.
- **raspberry, Unique:** no point of the face matches: its mirror image
  is away from the body.

The classes look at the faces' shape, not at how the faces are split:
a face can match a part of another face, or several faces. The panel
shows, for each body and in total, the area of each class and its share
of the area; an asymmetric face counts with its whole area. Under each
body it says **Symmetric within 0.01 mm** when all its faces are
symmetric, or **Not symmetric within 0.01 mm**. With several bodies, the
total says the same of all of them together.

**OK** keeps the analysis in the **Analysis** folder of the browser as
`Symmetry1`. Use the light bulb to show or hide it; one analysis is shown
at a time. Double-click it to edit it, and rename and delete it like a
section analysis. It keeps the bodies you checked: bodies made later, or
hidden, do not change it. It is computed again when a body, a plane
reference or the tolerance changes. If a body or a plane reference is
gone, or the two faces are no longer parallel, the analysis is red, its
tooltip tells why and its colors are gone; edit it to pick again.

#### Point clouds and Point Cloud Deviation

A **point cloud** is the points of a scan: from a laser scanner, a
structured-light scanner or photogrammetry. MitCad keeps a cloud in the
design as a reference. You can model from it, and you can compare a made
part with its design. A point cloud is not a body and it is not
exported; **Reconstruct Mesh** builds a mesh body of it.

**Insert › Point Cloud** (Insert group) reads a file:

- **File:** type its path or click **Choose File…**. MitCad reads PLY
  files (text and binary, with or without colors), XYZ and PTS text files
  (a point per line, optionally with a color) and CSV files (with a header
  that names the x, y and z columns, or without one).
- **Unit:** the unit of the numbers in the file. Point cloud files do not
  say it; scanners often write millimeters or meters.
- **Most Points** (2000000): a file with more points is thinned evenly to
  this many, and MitCad tells you so.
- **All Points:** keeps every point of the file and its color, for a
  survey scan of many gigabytes whose contours and volumes need all of
  them. **Most Points** is then not used.

MitCad reads the file in parts, never all at once, so even a scan larger
than the computer's memory comes in; the progress shows while it reads
(the megabytes read of the file's size) and **Cancel** stops it, leaving
the design as it was. A damaged file is refused and nothing of it is kept.

The points are saved in the design, so the design opens without the
file. With **All Points** they are kept on disk instead: while the design
is new in MitCad's cache folder, and once it is saved in a folder named
after the design with `.points` beside the design file (`Survey.mitcad`
keeps them in `Survey.points`). Keep that folder with the design when you
move or send it; a design opened without it keeps the cloud and tells you
its points are missing. A scan you insert with **All Points** and close
without saving leaves nothing in the cache folder: MitCad removes its
points when the design closes, and at its next start it removes what an
earlier run left there, except the points of unsaved work it can still
recover after a crash. In a project, the `.points` folders stay out of
the project's versions and are not synced: a new project's `.gitignore`
lists them (`*.points/`), and the project's lists leave them out in an
older project too. Copy a design's `.points` folder yourself when another
computer needs its points. The view draws an even sample of up to 2000000 of
them; **Extract Contours**, **Terrain Volume** and a crop by **Filter
Point Cloud** use every point. A scan far from the origin keeps its fine detail. The cloud goes
into the active component and is drawn as points, in the file's colors
or in gray, hidden behind the bodies where they are in front of it.

The browser lists the clouds in the **Point Clouds** folder. Use the
light bulb to show or hide a cloud. Right-click a cloud for **Move Point
Cloud** (a turn about Z, then distances along X, Y and Z, to bring the
scan onto the part), **New Point Cloud Deviation**, **Align Point
Cloud**, **Filter Point Cloud**, **Reconstruct Mesh** ([Aligning,
filtering and meshing a point
cloud](#aligning-filtering-and-meshing-a-point-cloud)), **Extract
Contours**, **Terrain Volume** ([Contours and volumes of a survey](#contours-and-volumes-of-a-survey)),
**Point Cloud Display** ([Showing a point cloud for
tracing](#showing-a-point-cloud-for-tracing)), **Rename** and **Delete**. Double-click a cloud to move it. When you move its component
to another parent, the cloud goes with it and stays where it is. The `.serp` and `.solidcraft`
imports bring the point clouds of their files in the same way.

**Point Cloud Deviation** (Inspect group, after Symmetry Check) measures
how far each point of a cloud is from the faces of a body, on the exact
faces. It changes nothing in the design. These are the options:

- **Point Cloud** and **Body:** what to compare. The panel starts with the
  first cloud and the selected body, or the first visible body (while
  **Isolate** is on, the first body that the view shows).
- **Faces:** pick faces of the body to measure from those faces only, for
  example the machined faces of a cast part. With no face picked, every
  face of the body counts. Faces that you selected before you started the
  command are picked already. Inside and outside still follow the whole
  body.
- **Tolerance** (0.1 mm): a point at most this far from the faces is
  within tolerance.
- **Signed** (on): points inside the material are told from points
  outside it. This needs a closed solid; for an open surface or a mesh,
  turn it off.
- **Color Limit** (0 mm): the distance where the colors reach their full
  strength. With 0, the farthest point sets it.
- **Points** (100000): at most this many points are measured; of a larger
  cloud, one point in every few.

In the view, each measured point has its color: gray within the
tolerance, shading to blue inside the material and to magenta outside
it. A legend in the lower left corner tells the colors, and the farthest
point is marked. When only some of the points are measured, the other
points of the cloud stay visible in a dimmed gray, and the legend tells
how many points were measured. Hold the pointer over a measured point to
see its distance. The
panel shows the statistics: the mean and the mean distance, the RMS, the
largest distance, how many points are within the tolerance, and how many
are outside, inside and on the faces, with the farthest points.

**OK** keeps the analysis in the **Analysis** folder as `Deviation1`. It
is computed again when the cloud, the body or the design change. Use the
light bulb to show or hide it, and double-click it to edit it. If the
cloud or the body is gone, the analysis is red and its tooltip tells why.

#### Aligning, filtering and meshing a point cloud

Right-click a cloud in the **Point Clouds** folder for three more tools.
You can also find them with the command search.

**Align Point Cloud** moves the cloud onto a body or onto another cloud
by the best fit of its points: MitCad matches each point with the
nearest point of the target and moves the cloud until the distances stop
getting smaller. To bring a cloud that lies far away or turned close
first, start it from point pairs that you click.

- **Point Cloud:** the cloud to move.
- **Align To:** **Body** (the faces of a body, or the triangles of a mesh
  body) or **Point Cloud** (another cloud, chosen in **Target Cloud**).
- **Body** and **Faces:** the panel starts with the selected body, or
  the first visible body. Pick faces to match the points to those faces
  only, for example the machined faces of a cast part.
- **Start:** **Where It Is** starts from where the cloud lies; move it
  near the part first with **Move Point Cloud**. **By Shape** first turns
  the middle and the main directions of the cloud onto those of the
  target, which finds a cloud that lies far away or turned around.
  **Point Pairs** starts from points that you click in the view: see
  below.
- **Best Fit** (on): refines the start.
- **Largest Distance** (0 mm): points farther than this from the target
  are left out of the fit, for example the fixture that was scanned with
  the part. With 0, MitCad leaves out the points far beyond most others.

With **Start** set to **Point Pairs**, click a point of the cloud, then
the point where it belongs on the target body (or on the target cloud).
Do this three times or more, at places far apart, for example three
corners of a part. A point of a cloud is taken as the view shows it: the
point of the cloud nearest the pointer, or the front one where several
lie under it. Each pair is drawn as a line from the cloud's point to the
target's. Backspace takes the last click back. The pairs give the first
move; **Best Fit** then refines it. Turn **Best Fit** off to move the
cloud by the pairs alone.

The panel shows the remaining deviation while you change the options: how
many points were matched, the RMS, the mean and the largest distance,
and with point pairs how far apart the pairs lie after the move.
**OK** moves the cloud, in one undo step.

**Filter Point Cloud** makes a new cloud, *Scan Filtered*, of the points
that you keep. The cloud that it was made of stays in the design,
hidden (turn on **Keep Original Shown** to keep it visible).

- **Outliers:** **Statistical** takes out points whose nearest
  **Neighbors** lie much farther away than they do on average in the
  cloud (by more than **Spread** standard deviations). **By Radius** takes
  out points with fewer than **Neighbors** other points within
  **Radius**. **None** keeps them.
- **Smooth Noise:** moves each point onto the plane of its neighbors.
- **Crop:** click round points in the view to draw a lasso; **Keep Inside
  Lasso** keeps only those points, **Remove Inside Lasso** takes them
  out. Backspace takes the last click back. **Keep Inside Box** and
  **Remove Inside Box** crop by a box along the design's axes instead. The
  box starts a little larger than the cloud: drag the arrows on its sides
  in the view, or type where it starts and ends along each axis (**X
  From**, **X To**, **Y From**, **Y To**, **Z From**, **Z To**).

**Reconstruct Mesh** builds a closed mesh body of a cloud, *Scan Mesh*,
in the cloud's component. The mesh tools then work on it: repair,
segment and fit surfaces.

- **Detail** (64): how fine the mesh is, as cubes along the longest side
  of the cloud (8 to 256). A finer mesh takes longer.
- **Normal Neighbors** (12): how many nearest points tell the direction
  of the surface at each point.

The mesh closes over small gaps of the scan. A scan of only one side of a
part, or a flat scan, encloses no volume: MitCad says so and makes no
mesh. Take out outliers and noise first for a smoother mesh.

#### Showing a point cloud for tracing

**Point Cloud Display** (right-click a cloud in the **Point Clouds**
folder, also while you edit a 2D sketch) sets how the view draws that
cloud while the design is open. It changes nothing in the design: the
cloud keeps all its points, its place and its file data, Undo is not
involved, and no other cloud is made. **OK** keeps the settings until
you close the design, **Cancel** puts back what was there. A design opens
with its clouds drawn as before.

- **Point Size** (2): in the screen's own pixels, 1 to 20. **1** draws
  each point as a single pixel, on a high-DPI screen too. A smaller size
  draws the same as 1; to thin out dense points, lower **Opacity %**.
- **Colors:** **File Colors** (the scan's own colors, gray for a scan
  without them), **Theme Color** (the view's gray for every point) or
  **Custom Color** (**Color**, typed as *#RRGGBB* or a color name, or
  chosen with **Choose Color…**). Switching back to **File Colors** shows the scan's own colors
  again: they are never changed.
- **Opacity %** (100): less lets what is behind the points show through.
- **Clip Points:** shows only some of the points. **Clip To** chooses one
  clip at a time:
  - **Box:** the points inside a box along the design's axes. It starts a
    little larger than the cloud: drag the arrows on its sides, or type
    **X From** to **Z To**.
  - **Plane:** the points near an origin plane, a construction plane or a
    planar face (**Faces/Plane**): within half of **Thickness** on each
    side of the plane moved by **Distance** along its normal (drag its
    arrow).
  - **Sketch Plane:** the points within **Sketch Distance** on each
    side of the plane of the 2D sketch you edit, where the view shows it
    (also a sketch of a component placed in an assembly). The points stay
    in sight while you draw with the sketch tools. While no 2D sketch is
    open, every point shows.

Once a clip is set, the cloud's right-click menu offers **Show All
Points** to turn it off and **Clip Points** to turn it on again, also while
you edit a sketch. A shown **Point Cloud Deviation** keeps its colors; its
measured points are clipped with the cloud.

#### Contours and volumes of a survey

Right-click a cloud in the **Point Clouds** folder, or use the command
search, for two tools that read a scanned site's ground. Both take the
design's Z axis as up and work from every point the cloud keeps (with
**All Points**, every point of the scan, also those the view does not
draw). They collect the points into a grid of square cells and give each
cell the mean height of its points; a cell without points among cells
with points takes their mean. **Analysis Cell** (500 mm) is the grid's
size: a smaller cell follows more detail of the ground and takes longer.
It does not depend on how many points the view shows.

**Extract Contours** makes a sketch for each elevation of the interval
between the ground's lowest and highest heights, on a horizontal plane at
that elevation, named after it (*Contour 1500 mm*). The contours are the
sketch's own lines, which you can edit, extrude or project as any
sketch's; they do not change when the cloud changes. One undo step takes
them all back.

- **Point Cloud:** the ground to draw.
- **Interval** (1000 mm): the height between neighboring contours.
- **Base Elevation** (0 mm): an elevation the contours pass through.
- **Analysis Cell:** see above. A contour follows the cell's middles, so
  it is as fine as the cell.
- **Boundary:** the area the contours are drawn in, as Terrain Volume's
  below.

**Terrain Volume** measures the ground against a datum elevation and
changes nothing:

- **Point Cloud**, **Analysis Cell:** as above.
- **Datum Elevation** (0 mm): the volumes are measured from it.
- **Boundary:** **Whole Cloud**; **Rectangle** with **X From**, **X
  To**, **Y From** and **Y To** in the design's XY plane, which start at
  the cloud's box; or **Sketch Profiles**, closed profiles of sketches you
  pick in the view (**Profiles**), seen from above: a site's outline drawn
  in a sketch, its holes left out, several profiles together. A profile
  drawn on a plane that stands upright encloses nothing seen from above
  and is refused, as is a profile with a closed spline; draw the outline
  with lines, arcs or open splines on a plane that faces up.

The panel shows the volume above the datum (cut), below it (fill), the
net volume and the area measured. A cell is inside the boundary when its
middle is. A cell inside the boundary without points near it is left out
and counted. The volume of each cell is its
mean height above or below the datum times its area, so a ground that is
flat within each cell is measured exactly; on rough ground a smaller cell
comes closer.

#### Minimum Radius

**Minimum Radius** (Inspect group, after Point Cloud Deviation) finds the
smallest radius of curvature on faces: the place where they bend most.
Use it to check fillets and rounded corners before machining: a milling
tool cannot cut an inside corner tighter than its own radius. It changes
no body and no feature.

The radius is measured on the exact faces, not on the mesh. Where a face
bends differently in two directions (a torus, a free-form face), the
tighter bend counts. Convex and concave faces count alike. A flat face
has no radius.

These are the options:

- **Bodies:** every face of these bodies is checked. The panel starts
  with the selected bodies, or with every visible body. While **Isolate**
  is on, it starts with the bodies that the view shows.
- **Faces:** faces checked besides the bodies' faces. Faces that you
  selected before you started the command are picked already, and then
  Bodies starts empty: only those faces are checked.
- **Radius Limit** (0 mm): every face whose smallest radius is under this
  is marked, for example the radius of your smallest milling tool. With
  0, no face is marked.

The view marks the place of the smallest radius with its value. With a
limit, the faces under it are drawn over the body in magenta, and the
legend in the lower left corner tells the limit. The panel shows the
smallest radius and its body; click the value to see where it is. With a
limit, it shows how many faces are under it and their area.

**OK** keeps the analysis in the **Analysis** folder as `MinRadius1`. It
is computed again when the bodies or the design change. Use the light
bulb to show or hide it, and double-click it to edit it. If a body or a
face is gone, the analysis is red and its tooltip tells why.

#### Minimum Distance

**Minimum Distance** (Inspect group, after Continuity Analysis) finds
the smallest distance between two selections and keeps it up to date:
when you change the model, the distance is measured again. Use it to
watch the clearance between parts of an assembly while you design them.
It changes no body and no feature.

- **Selection Filter:** **Bodies and Components** (the default) or
  **Faces, Edges and Vertices**, as in Measure.
- **Selection 1** and **Selection 2:** what the distance is measured
  from and to. Each can hold several items: click a body in the view or
  in the browser to add or remove it, or click a component in the
  browser to measure all of its bodies. If you select items before you
  start the command, the first one goes to Selection 1 and the others to
  Selection 2.
- **Check Clearance** and **Clearance** (1 mm): when the selections come
  closer than the clearance, they are marked as too close.

The view draws a line between the two closest points with a dot at each
end and the distance at its middle. The line is teal, or red when the
selections are closer than the clearance; the legend in the lower left
corner tells which. The panel shows the distance, the body and point at
each end of the line, whether the selections touch, and the clearance's
result. When the selections touch or overlap, the distance is 0. The
distance, the points, the clearance and the label in the view are in
the design's length unit (**Manage › Design › Units…**), for example in
inches in an inch design.

**OK** keeps the analysis in the **Analysis** folder of the browser as
`MinDistance1`. Use the light bulb to show or hide it; one analysis is
shown at a time. Double-click it to edit it, and rename or delete it from
its context menu. Faces and edges follow the model when it changes. If a
body or a component is gone, the analysis is red and its tooltip tells
why.

#### Accessibility Analysis

**Accessibility Analysis** (Inspect group, after Minimum Distance) shows
which faces a tool can reach: a laser, a spray gun, a probe, a cleaning
nozzle or a cutter. A face is reached when a straight line from it to the
tool meets nothing else of the design, so a pocket that is closed on the
side the tool comes from is not reached. It changes no body and no
feature.

The panel starts with the selected bodies, or with every visible solid
body and mesh body. These are the options:

- **Method:** **Direction** (the default): the tool comes from far away
  along a direction. **Plane:** the tool comes from a plane, straight
  towards it from both sides, and what lies beyond the plane is not in
  its way.
- **Direction** and **Flip** (with Direction): select a construction
  plane or a planar face (the direction is its normal), or a construction
  axis, a straight edge or a sketch line. Without one, the tool comes
  from +Z. Flip turns it the other way.
- **Plane** (with Plane): a construction plane or a planar face.
- **Tool Radius** (0 mm): with a radius, a ball of that size must reach
  the face, so a slot or a hole narrower than the tool, and the corners
  of a pocket, are not reached. A face along the direction, such as a
  pocket's wall, is reached by a ball that slides along it, never by a
  line.
- **Obstacles:** **All Visible** (the default): every visible body is in
  the way. **Selected:** only the bodies and components you select in
  **Obstacle Bodies**. The checked bodies are always in their own way.

In the view and in the panel, each face has one of three colors, lighter
on a dark view background:

- **blue:** accessible, the tool reaches all of the face.
- **violet:** partly accessible.
- **raspberry:** not accessible.

The panel shows the area of each color and its share of the area, and
lists the faces that are not reached all over, with how much of each is
reached. Point at a row to see its faces in the view, and click it to
zoom to them.

**OK** keeps the analysis in the **Analysis** folder of the browser as
`Accessibility1`. Use the light bulb to show or hide it; one analysis is
shown at a time. When you change the model, the analysis is computed
again. Double-click it to edit it, and rename or delete it from its
context menu. If a body, the direction, the plane or an obstacle is gone,
the analysis is red and its tooltip tells why.

#### Interference

**Interference** (Inspect group, after Measure) finds where bodies
overlap and by how much. It changes no body and no feature.

- **Bodies:** the bodies to check against each other. Leave it empty to
  check every body of the design.
- **Recognize Threads:** leaves out the overlap a screw and its tapped
  hole have by design, also when one of the two threads is modeled. Turn
  it off to see every overlap.
- **Show Threaded Joints:** also lists the pairs that only overlap where
  their threads fit each other.

Bodies are checked where the design places them, as the view shows them:
components placed side by side do not overlap, and a component placed
twice is checked against itself in its other place. A body you pick in a
component is checked where that occurrence places it. With **Bodies**
empty, the bodies of a hidden component are left out.

The panel lists each pair of bodies that overlap with the volume they
share, the largest first, and the view draws the shared volumes in
strong red in front of the bodies, so that an overlap deep inside a body
is seen from every side. A body in a component is named after the
component's occurrence, such as `Bracket:1/Body2`. When no bodies
overlap, it says so.

Sometimes the overlap of two bodies cannot be computed. The panel then
still lists the other pairs, and a warning names the two bodies. Such a
pair may overlap: point at the warning to see its bodies in the view, and
look at where they meet with **Section Analysis**.

- Point at a pair in the list to draw its shared volume stronger and the
  others fainter.
- Click a pair to keep it so and to highlight its two bodies as the
  selection is shown; click it again to let it go. The **Bodies** list
  stays as it is.
- Click **Volume** above the list to show the smallest overlaps first;
  click it again for the largest first.
- **Isolate** under the list shows only the bodies of the pairs listed.
  **Unisolate** in the Browser's context menu brings the rest
  back. Each can be undone on its own, also after the check is
  canceled; the check itself adds no undo step.

Some bodies overlap because they are meant to: a pin pressed into its
hole, a seal squeezed in its groove. Accept such an overlap, and the check
no longer lists it among the faults, but tells you when it gets worse:

1. Click the pair in the list. Ctrl+click (Cmd+click on macOS) more pairs
   to accept them together.
2. Click **Accept Overlap…** under the list, or choose it from the pair's
   context menu.
3. Type why the overlap is meant in **Note**, for example
   `H7/p6 press fit`. The note is optional.
4. Click **Accept**.

The pair moves to the group **Accepted** under the list, which shows how
many there are. Click the group to open it: each pair has its volume, its
note and how much it may grow. When nothing else overlaps, the panel says
for example *No interference. 3 overlaps accepted.*

You accept the overlap as it is now. The pair comes back to the list as
**Grown**, with the accepted and the new volume, when its volume is more
than 10 % larger, when one body goes more than 0.01 mm deeper into the
other, or when the bodies overlap at another place. A smaller overlap
stays accepted. Set other limits in **Volume may grow by** and **Depth may
grow by** when you accept the overlap, or later with **Edit…** in the
group. To accept a grown pair as it is now, use **Accept Overlap…** again.

- **Applies to** is there when a body is in a component. **This Placement**
  accepts the overlap only where the two bodies are placed now. **Every
  Placement of Both** accepts it wherever the two components are placed,
  also in placements you add later, each with the same limits.
- **Stop Accepting** in the group brings the pair back to the list.
- An accepted pair whose bodies have moved apart says **No longer
  overlaps**. If one of its bodies is deleted, the pair says that it is
  broken: remove it with **Stop Accepting**, or undo the deletion.
- What matching threads share is left out first, as described below; only
  the rest is accepted. An overlap that cannot be computed is never
  accepted.
- A linked design brings its own accepted overlaps with it. They are shown
  as accepted in that design; change them there.
- **Copy All** in the context menu of a pair copies the whole answer with
  the accepted pairs and their notes, to paste into a table.

You can do all of this from the keyboard:

- Press Tab in the 3D view until a frame shows around a pair in the list.
  Tab can stop at the house by the orientation cube and at the cube's
  handle first, and stops at **Volume** above the list.
- Space on **Volume** shows the smallest overlaps first, and Space again
  the largest first. The frame stays on **Volume**.
- The Up and Down arrows move the frame from pair to pair and to the names
  of the groups, such as **Accepted**. Home and End go to the first and the
  last.
- On a pair, Space chooses it, and Shift+Space adds another to it. On the
  name of a group, Space opens or closes the group.
- The Menu key or Shift+F10 opens the context menu of the pair. You can
  also press Tab to go on to the buttons and Space to press one.
- Enter is still **OK**, and Esc still cancels the check.

Accepted overlaps belong to the design, not to one check: every check
knows them, also one over a motion, and they are saved with the design.
Accepting, editing and **Stop Accepting** can each be undone, also after the
check is canceled.

A thread that is not modeled is drawn on a rod of its full diameter and
in a hole of its core diameter, so the two overlap although the screw
fits. With **Recognize Threads** on:

- a pair that only overlaps in such threads is a threaded joint, not an
  interference. The panel says how many there are; **Show Threaded
  Joints** lists them with both threads, such as
  `M10x1.5 6H / M10x1.5 6g`;
- a pair that overlaps elsewhere too stays in the list with the volume
  that is left;
- **Thread Mismatches** lists the threads that sit in each other but do not
  fit, and what differs, such as `M10x1 in M10x1.5: pitch`. Their whole
  overlap stays in the list.

The same goes for a modeled thread and one that is not modeled. Two
modeled threads are checked by their shape alone. This holds for library
components too, with **Modeled threads** on for a screw, its nut or both.

A countersink or chamfer at the end of a thread belongs to it: all of a
chamfer made with **Thread**, and of any other the part within one pitch
of the thread. A modeled thread counts there only as far as it is cut into
the cone.

The threads must lie on one line. The panel compares their profile,
diameter, pitch, number of starts and hand; it shows the tolerance classes
but does not judge the fit, the engagement or the strength. A tapered or a
parallel outside pipe thread (R or G) fits a parallel inside one (Rp) of
its size, and a tapered one (R) also fits an inside G thread. Modeled threads whose own diameters leave more material than
their size has are not compared. When a thread cannot be compared, the
pair stays in the list and a warning tells why.

In the Floating layout you can drag the panel's card wider by its left
edge to read long names; it keeps that width the next time.

Bodies are checked where the design places them. When you move a
component, its bodies move in the check too. A component that is placed
twice is checked twice, and its two copies are also checked against each
other. A body you pick in one copy is checked only there. When two rows
have bodies of the same name, the panel adds the component that places
each one, for example *Body1 (A:1)*.

**OK** keeps the check in the **Analysis** folder of the browser as
`Interference1`, so you can run the same check again while you change the
design; press Esc to close the panel without keeping it. Double-click the
check, or choose **Run Interference** from its context menu, to run it
again on the same bodies: the panel shows the pairs that overlap now and
their volumes (in the design's length unit, for example in³ in an inch
design), or that there is no interference. A check without bodies
checks every body there is when it runs, also bodies added after you kept
it. A check is not drawn in the view, so it has no light bulb. Rename or
delete it from its context menu. The checks are saved with the design.

If a body of a check is deleted, or the copy of a component you picked it
in, the check is red and its tooltip tells why. When you open it, the gone body is marked as missing in **Bodies**:
remove it with ✕ in the list, or pick other bodies, and click **OK** to
keep the check with its new bodies.

##### Check a motion

With **Check** set to **Motion**, Interference checks the bodies at every
position of a joint's motion or of a motion study, not only where they are
now. Use it to find out whether a door hits a pipe on its way, and how close
a mechanism's parts come to each other. The design does not move.

1. Set **Check** to **Motion**.
2. Click **Joint** and pick a joint in the browser or in the timeline. For a
   joint with more than one free motion, choose which one in **Motion**. In
   a design with motion studies, you can set **Motion Of** to **Motion
   Study** and choose a study: it is checked over all its steps.
3. Leave **From** and **To** empty to check the joint between its limits, or
   type a range. A turn without limits is checked over a whole turn. A slide
   without limits needs both.
4. To also list the pairs that come close without a collision, type how
   close is too close in **Least Clearance**.

Motion links, constraints and flexible components move along as they do
when a motion study plays. The motion goes on through the contacts of
contact sets, so later collisions are found too. Bodies that move together
are not checked against each other.

The panel lists one row for each pair, the worst first: where the two
collide or come too close, and the largest overlap or the least clearance
with its position. When nothing collides, it says so and shows the least
clearance of all.

- Click a row to see the pair at its worst position, with the overlap or
  the shortest distance drawn. Click it again to go back. Closing the panel
  puts the view back too.
- Drag the **Position** slider to see any other position. The ranges with a
  collision or too little clearance are marked on it.
- **Keep Position** moves the design to the shown position, as one undo
  step. As in Drive Joint, a contact of a contact set stops it on the way.
- **Overlapping From the Start** lists bodies that already overlap where the
  motion starts and do not overlap more on the way. Bodies that touch there
  are only counted.
- Overlaps you have accepted are in the group **Accepted**, and are no
  collisions as long as they stay within their limits over the whole motion.
  One that grows on the way is listed as **Grown**, with the position. To
  accept an overlap or change one, set **Check** to **Shown Position**. For
  a part that slides or turns in the other, such as a seal in its bore,
  choose **Every Placement of Both**.
- **Not Checked** lists the parts of the motion where MitCad cannot tell
  whether two bodies collide, or where the motion cannot be made. The
  result is then not called clear.

A large assembly can take a minute. **Cancel** stops the check and keeps
what was found so far.

**OK** keeps the check in the **Analysis** folder with its motion.
Double-click it there to run it again. When the design has changed since,
the check's tooltip in the browser and the panel say so.

#### Tolerance Stack

**Tolerance Stack** (Inspect group, after Motion Study) tells whether
parts still go together when every dimension is off within its tolerance.
In the model a gap may be just right, and in the workshop nothing fits:
each part is within its drawing, but the small errors add up. A tolerance
stack adds them up before you make the parts. It changes no body and no
feature.

A stack is a chain of dimensions in one direction, from one side of a gap
round to the other. Each one *opens* the gap (the gap grows when the
dimension is larger, as with a housing's depth) or *closes* it (the gap
shrinks, as with a part in the housing). Turning parts and slanted chains
are not calculated.

**An example.** A shaft with two bearings, a spacer between them and a
retaining ring stands in a housing, and a cover closes the housing. The
housing is 52.3 mm deep. The bearings are 15 mm each, the spacer 20 mm and
the ring 2 mm: 52 mm together. A gap of 0.3 mm is left under the cover. It
should be at least 0.05 mm, so that the cover does not press the ring, and
at most 0.6 mm, so that the shaft does not rattle. To try it, start in an
empty design; you need no model.

1. Choose **Inspect › Tolerance Stack**.
2. The panel starts with *Dimension 1*, the housing. Set **From** to
   *Typed Value*, type `Housing` as **Name** and set **Effect** to *Opens
   the Gap*. Type `52.3 mm` as **Value**. Set **Tolerance** to *Plus and
   Minus* and type `0.15 mm` in **±**.
3. Click **Add Dimension** for each part in the housing. Set **From** to
   *Typed Value* and **Tolerance** to *Plus and Minus* again, and leave
   **Effect** at *Closes the Gap*:

    | Name | Value | ± |
    |---|---|---|
    | Bearing 1 | 15 mm | 0.05 mm |
    | Spacer | 20 mm | 0.1 mm |
    | Bearing 2 | 15 mm | 0.05 mm |
    | Ring | 2 mm | 0.05 mm |

4. Type `0.05 mm` as **Least Gap** and `0.6 mm` as **Largest Gap**.

The panel now says:

- **Nominal gap** 0.3 mm.
- **Worst case:** -0.1 mm to 0.7 mm. *Does not pass*: **Too small** up to
  0.15 mm and **Too large** up to 0.1 mm. With every dimension at the bad
  end of its tolerance the ring stands 0.1 mm above the housing.
- **Statistical:** 0.1 mm to 0.5 mm. *Passes*, with 0.0092 % of the
  assemblies outside the target: about one in ten thousand.
- **Simulated:** nearly the same, from 100000 random assemblies.
- **Matters most in the worst case:** the housing first, 37.5 %, then the
  spacer, 25 %, and 12.5 % for each of the others. In parentheses is the
  share of the variance, which is what counts in the statistics.

So for a few assemblies the parts are good as they are. If every single one
must go together, tighten what matters most: type `0.05 mm` in **±** of
the housing and of the spacer. The worst case is then 0.05 mm to 0.55 mm
and passes too.

**With a model** the dimensions follow it, and MitCad checks the chain
against the gap you see:

- **Gap:** pick the two faces of the gap, here the ring's top and the
  housing's rim. **Gap in the model** shows their distance. When the
  dimensions do not add up to it, a warning tells by how much: one is
  missing, counted twice or on the wrong side. Such a stack is never shown
  as passed. Leave **Gap** empty when there is no model to compare with.
- **Direction:** the direction the dimensions add up in: an axis, a
  straight edge or a face, whose normal counts. Without one it goes between
  the picks of **Gap**, else between the first and the last pick of the
  dimensions. A dimension that does not run along it is refused.

**From** says where a dimension's size is from:

- **Two Picks:** two faces, edges, corners, planes or axes. Their distance
  along the direction is measured, and measured again when the model
  changes.
- **Annotation:** a length you keep in the design, with the tolerance it
  has there.
- **Dimension:** a sketch's dimension or a feature's value, by its name:
  type it or choose it with **fx**.
- **Typed Value:** a number or an expression, for example a bought part's
  height from its data sheet.
- **Coating:** a thickness, *On One Side* or *On Both Sides*. On both sides
  it counts twice.

**Tolerance** is one of these:

- **Plus and Minus**, the same both ways.
- **Upper and Lower Deviation**, each with its sign, for example `0 mm` and
  `-0.12 mm` for a bearing's width.
- **ISO 286 Fit:** a code such as `H7` or `g6`; MitCad looks up its
  deviations at the dimension's size.
- **General Tolerance** (for an annotation **The Annotation's**): the
  dimension has none of its own and takes the one chosen in **General
  Tolerance** below the list, by ISO 2768-1 (fine, medium, coarse or very
  coarse, by the dimension's size) or a value you type. The result marks
  these dimensions with *(general)*. With no general tolerance chosen the
  stack is not calculated, and the panel tells which dimensions lack one.

The three methods answer different questions:

- **Worst case:** every dimension at the end of its tolerance that is
  worst. If it passes, every assembly goes together, as long as each part
  is within its drawing.
- **Statistical:** it is rare that every part is at its worst at once. The
  range holds 99.73 % of the assemblies. This holds only when the
  dimensions vary independently and each process is centered, and the panel
  says so: a batch of parts that are all at one end of the tolerance is
  neither.
- **Simulated:** random assemblies, counted. The same stack always gives
  the same numbers.

Under **Statistics**, **Cpk** is how capable the processes are: at 1 a
tolerance is three standard deviations either way, at 1.33 four.
**Assemblies** is how many the simulation makes. With **Distribution by
Dimension** each dimension can be *Normal*, most parts near the middle, or
*Even*, every size within the tolerance alike; it changes the simulation
only.

The view shows the chain as arrows side by side along the direction, and
the gap. Point at a row under **Dimensions** in the result to see its arrow
stronger.

Under **Table**, **Copy as CSV**, **Save as CSV…** and **Print…** give the
whole stack as a table, in the design's length unit: the dimensions with
their tolerances and shares, the gap by each method and what it was
calculated from.

**OK** keeps the stack in the **Analysis** folder of the browser as
`ToleranceStack1`. It is saved with the design and not drawn in the view,
so it has no light bulb. Double-click it to calculate it again or to change
it. Its context menu has **Duplicate**, to compare other tolerances side by
side, **Rename** and **Delete**. If something a dimension was picked from
is deleted, the stack is red and its tooltip tells why; open it and pick
that dimension again. In a design with options the stack is calculated for
the options shown now, and **Calculated for** names them.

#### Manufacturing Check

**Manufacturing Check** (Inspect group, after Tolerance Stack) tells whether
each component can be made by its method, and what to change where it
cannot. It changes no body and no feature.

- **Bodies:** the bodies whose components to check. Leave it empty to check
  every visible solid body. A component placed many times is checked once.
- **Pull Direction** and **Flip**, with an injection molded component: how
  the mold opens, as in Draft Analysis. Leave it empty to take the axis
  with the fewest undercuts; the list says which one it took.
- **Limits**, a section for each method checked: what the check goes by. An
  empty field shows the value it uses and, under it, where that comes from:
  the Sheet Rules, the Plastic Rule, the printer, the tool libraries, the
  setup's machine, or a default. Type a value to use another one for this
  check; ↺ in the field brings the default back.

The list under them has each component with its method, its result and what
was found, those with findings first:

- Choose the **method** in the component's list. *Milling (automatic)* is
  worked out from the design; when it says **Choose a method**, nothing in
  the design tells how the component is made. The choice is the component's
  **Manufacturing Method**, the same as in its **Properties…** and in the
  [Bill of Materials](build-tab.md), and stays when you close the panel.
- A finding says what is wrong, how much, what is needed and what to do: "A
  hole is 3 mm from a bend; this sheet needs 6 mm. Move the hole or add a
  relief." A red mark is a problem: the part cannot be made so. A yellow one
  is a warning: it can, at a cost or a risk.
- Findings of one kind are one row with their number. Click it to see them
  one by one.
- Point at a finding to see its place in the view, also behind other faces,
  and click it to zoom to it.

What each method checks:

- **Sheet Metal:** in the flat pattern, holes too near a bend, the edge or
  another hole, holes and slots too small to cut, and a blank larger than
  the machine takes; in the folded part, flanges too short to bend, bends
  tighter than the Sheet Rules' radius or longer than the press, a bend that
  ends inside the sheet without a relief, and a part that meets itself while
  it is bent. A board or a laser cut sheet has only the checks of the blank.
- **Milling:** faces no straight tool reaches, and how many setups the rest
  needs; inside corners that are sharp or too tight for your smallest end
  mill at their depth; deep holes, narrow holes with a flat bottom and thin
  walls. A part in a CNC setup is checked with that setup's directions and
  machine.
- **3D Printing:** overhangs, thin walls, narrow gaps and the build volume,
  as Print Analysis finds them, holes and slots too small for the nozzle,
  and a high body on a small contact with the bed.
- **Injection Molding:** undercuts, faces with too little draft, walls
  thinner or thicker than the plastic allows, and thick places that leave a
  sink mark.

*Turning*, *Cut to Length* and *Other* have no check yet, and the list says
so. Purchased and reference components are left out.

A large design takes a while: each component shows its result as it is
ready, and **Cancel** in the progress stops the check. Change the design
while the panel is open, a parameter for example, and only the components
that changed are checked again.

**OK** keeps the check in the **Analysis** folder of the browser as
`Manufacturing1`, with its bodies and limits. Double-click it to see the
results of the design as it is now.

#### Thickness Analysis

**Thickness Analysis** (Inspect group, after Minimum Distance) colors
every face of bodies by the thickness of the wall behind it. Use it for
molded, cast and printed parts: walls that are too thin do not fill or
break, and walls that are too thick cool slowly and sink. It changes no
body and no feature.

These are the options:

- **Bodies:** every face of these bodies is colored. The panel starts
  with the selected bodies, or with every visible body. While **Isolate**
  is on, it starts with the bodies that the view shows.
- **Limits from Plastic Rules** (on): the limits come from the design's
  Plastic Rules (**Manage › Rules › Plastic Rules**): their smallest and
  largest thickness. Without Plastic Rules the minimum is 0.8 mm, the
  thinnest wall a printer makes, and there is no maximum. When the rules
  change, the analysis follows them.
- **Minimum** (0.8 mm) and **Maximum** (0 mm, none): your own limits,
  shown when Limits from Plastic Rules is off.
- **Color Scale:** **Thinnest to Thickest** (the default) runs the colors
  from the thinnest wall found to the thickest; **Minimum to Maximum**
  runs them between your limits, so that a small difference near them
  shows.

The colors run from light teal (thin) through blue to dark indigo
(thick). Walls under the minimum are magenta, as Print Analysis shows
thin walls, and walls over the maximum are orange. The view marks the
thinnest and the thickest wall with their values, and the legend in the
lower left corner gives the walls of the colors in mm. Hold the pointer
over a colored face to see the thickness of its wall. The panel shows
the thinnest and the thickest wall and their bodies (click a value to
see where it is), and the area and the number of regions under the
minimum and over the maximum.

How the wall is measured: from points on each face, MitCad follows the
face's inward normal through the material to where it leaves it, with
the rays Print Analysis uses for thin walls. On flat and gently curved
walls that is the wall's thickness. The thinnest and the thickest wall are
measured on the exact faces, also when they are round: a tube with radii
of 20 mm and 17 mm has a wall of 3 mm, and a minimum of 3 mm does not mark
it. Print Analysis and the Manufacturing Check give the same number. The
colors in between, and the value under the pointer, can differ from the
exact wall by a few hundredths of a millimeter on curved faces. It is not the largest ball that fits
in the wall: at sharp inside and outside corners and on cones the value
differs, and from a narrow face, such as the rim of a wall or the side of
a plate, the ray runs along the wall and reads its length (a 40 mm plate's
side reads 40 mm). Use Minimum to Maximum, or a maximum, to see the walls
you care about.

**OK** keeps the analysis in the **Analysis** folder as `Thickness1`. It
is computed again when the bodies, the design or the Plastic Rules
change. Use the light bulb to show or hide it, and double-click it to
edit it. If a body is gone, the analysis is red and its tooltip tells
why.

#### Continuity Analysis

**Continuity Analysis** (Inspect group, after Minimum Radius)
shows how smoothly faces meet across edges, for example where a rounding
meets the faces beside it. It changes nothing in the design and keeps
nothing.

- **Edges:** pick edges. A picked face stands for all its edges, and a
  body (picked in the view or in the browser) for all of its edges. Edges,
  faces and bodies that you selected before you started the command are
  picked already.
- **Gap** (0.01 mm): faces at most this far apart along the edge touch.
- **Angle** (0.1 degree): faces whose normals are at most this far apart
  are tangent.
- **Curvature (%)** (2): tangent faces whose curvatures across the edge
  differ by at most this share are curvature continuous.
- **Samples** (16): how many times each edge is measured along its
  length; its start is measured too.

At each sample, MitCad measures on the exact faces: the gap between the
two faces, the angle between their normals and how much their curvature
across the edge differs. It keeps the worst value of each along the
edge. An edge gets the best class whose tolerance it keeps, together
with the classes before it:

- **G0** (violet): the faces touch.
- **G1** (blue): they touch and are tangent.
- **G2** (teal): they are tangent and their curvature is the same across
  the edge.
- **Not touching** (magenta): there is a gap.

In the view, each edge has the color of its class, lighter on a dark
view background. The panel shows the tolerances, how many edges are in
each class and the worst values, and lists the worst edges. A box's
edges are G0, at 90 degrees. A rounding's edges along the faces beside
it are G1 when the rounding is tangent (its curvature jumps by 1 / the
radius there) and G2 when it is curvature continuous. A free edge of a
surface (with a face on one side only) is not measured. The curvature
difference is a share of the larger curvature, or of the curvature of a
circle as large as the body when both faces are flatter than that.

#### Zebra, Curvature Map, Isocurve Analysis and Environment Map

These four analyses (Inspect group, after Minimum Distance) show the
quality of curved faces: how smoothly faces join, and how their surfaces
bend. They change nothing in the design. Each one works on **Bodies**
(all their faces) or on **Faces** that you pick of other bodies. Faces
that you selected before you started the command are picked already;
else the panel starts with the selected bodies, or with every visible
body (while **Isolate** is on, the bodies that the view shows).

- **Zebra** draws dark and light stripes over the faces, as if a set of
  light stripes shone on them from a direction. Look where two faces
  meet: when the stripes jump, the faces meet at an edge; when the
  stripes meet but turn sharply, the faces are only tangent; when the
  stripes run on smoothly, the faces are curvature continuous.
  - **Direction:** a plane or planar face (its normal), an axis, a
    straight edge or a sketch line. With none, the stripes come from +Z.
  - **Stripes** (12): how many stripes over the half turn from the
    direction to the opposite one. More stripes are narrower.
  - **Stripe Width %** (50): the dark part of each stripe.
- **Curvature Map** colors the faces by their curvature: gray where a face
  is flat, shading to magenta where it bulges outwards and to blue where
  it is hollow. Small bumps, dents and flat spots on a curved face show
  as patches of another color.
  - **Curvature:** **Gaussian** (the two principal curvatures multiplied,
    in 1/mm²: positive on a dome or bowl, zero on a plane or a cylinder,
    negative on a saddle), **Mean**, **Largest Principal** or **Smallest
    Principal** (in 1/mm; a curvature of 0.1/mm is a radius of 10 mm).
  - **Color Limit** (0): the curvature where the colors reach their full
    strength. With 0, the largest curvature found sets it.
  The panel shows the smallest and largest curvature of each body with
  its radius; click a point to see where it is.
- **Isocurve Analysis** draws the u and v lines of each face's surface,
  the lines that its surface is built along. Their flow shows how the
  surface is made; lines that crowd together or twist show a surface
  that is uneven.
  - **Curves per Face** (10): how many lines each way.
  - **Color by Curvature:** each line colored by how its surface bends
    along it, as in the Curvature Map, with its **Color Limit**.
- **Environment Map** reflects a picture of surroundings in the faces, as
  a polished part reflects a room. Turn the view: the reflection moves
  over the faces. Where it bends sharply or breaks, the faces do not join
  smoothly.
  - **Picture:** the path of a picture file to reflect. With none, a
    studio picture is used: a pale sky with light bands over a dark floor.

A legend in the lower left corner of the view tells the colors. **OK**
keeps the analysis in the **Analysis** folder as `Zebra1`, `Curvature1`,
`Isocurves1` or `Environment1`. It is computed again when the bodies or
the design change. As with the other analyses, only one is shown at a
time: use the light bulb to show or hide it, and double-click it to edit
it. If a body or a face is gone, the analysis is red and its tooltip
tells why.

#### Surface Type Analysis

**Surface Type Analysis** (Inspect group, after Environment Map) colors
each face by the type of its surface, so that you can see at a glance
which faces are planes, cylinders, cones, spheres or tori and which are
free-form: **Planar**, **Cylindrical**, **Conical**, **Spherical**,
**Toroidal**, **Spline** (B-spline and Bézier surfaces) and **Other**
(surfaces of revolution and of extrusion, offset surfaces and any other
surface). A face stored as a spline that lies on a plane, cylinder, cone,
sphere or torus (within 0.0000001 mm) is colored as that surface, and the
panel says how many such faces each type has. It changes nothing in the
design. As the analyses above, it works on **Bodies** (all their faces)
or on **Faces** that you pick of other bodies, and starts with the faces
or bodies you selected, else with every visible body.

The panel lists, for each body and in total for several, each type after
a swatch of its color with its number of faces, its area and its share of
the area. A legend in the lower left corner of the view tells the colors.
**OK** keeps the analysis in the **Analysis** folder as `SurfaceType1`;
it is computed again when the bodies change, and you show, hide, edit,
rename and delete it as the other analyses.

To read the type of one face or edge, use **Measure**: its result names
each pick by its geometry, for example *cylindrical face*, *spline face*,
*cylindrical face (spline)*, *revolved face*, *spline edge* or *parabolic
edge*.

#### Curvature Comb

**Curvature Comb** (Inspect group, after Surface Type Analysis) shows how
sharply curves bend, so that you can check that a spline or an edge is
smooth. Along each curve it draws a comb: short lines at right angles to
the curve, each as long as the curve's curvature there, on the outer side
of the bend. A line joins the tips of the teeth. Where the comb grows
quickly, the bend tightens quickly; a dent in the line through the tips is
a dent in the curve's smoothness. Where the curve's bend turns from one
side to the other, the comb changes sides: that is an **inflection
point**, and it is marked. A circle's comb has teeth of one length; a
straight line has no comb. Curvature Comb changes nothing in the design.

- **Curves:** pick sketch curves, of 2D and 3D sketches, and edges. A
  click adds or removes one. What you selected before you started the
  command is picked already. A helix that a 3D sketch includes bends by
  its own radius and pitch.
- **Density** (50): the number of teeth along each curve, from 2 to 1000.
- **Scale** (1): the size of the comb. With 1, the longest tooth is a
  quarter of the size of the picked curves; 2 makes every tooth twice as
  long.
- **Radius Limit** (empty): a length. The parts of the curves whose radius
  is smaller than it are drawn in the color of Minimum Radius' faces under
  its limit, with their teeth, also a part too short to have a tooth. Which
  way the curve bends does not matter; a radius equal to the limit is not
  marked. Leave it empty to mark nothing.
- **Read Radius** (off): while it is on, a click on a combed curve shows
  the radius at that place, with its osculating circle (the circle that
  bends as the curve does there), instead of picking the curve. Another
  click moves it. Where the curve is straight it says **Infinite radius**,
  and where no radius can be told (the curve stops for a moment, as at a
  spline's doubled control point) **Undefined**, both without a circle.
  Turning it off removes the reading; it is not kept with the analysis.

The panel shows how many curves are combed, how many inflection points
they have and the smallest radius of curvature, the tightest bend. Each
bent curve has a marker with its smallest radius at the place where it
bends most; rest the pointer on **Smallest radius** to see the markers
that have it (several when curves tie). These are found on the curves
themselves, so neither Density nor Scale changes them, nor the parts under
the Radius Limit. **OK** keeps the comb in the browser's **Analysis**
folder as CurvatureComb1 (the next free number), with its own curves,
Density, Scale and Radius Limit; Cancel or Esc keeps nothing. Use its light
bulb to show or hide it (one analysis shows at a time), and double-click it
to edit it. The folder's **New Curvature Comb…** opens the command too. A
kept comb follows its curves when you change them; if a curve is deleted,
the analysis is red and its tooltip tells why.

**In a sketch**, 2D or 3D, start **Curvature Comb** as anywhere else (the
Inspect group or the command search): its panel opens over the sketch,
which stays open, and you pick the sketch's curves. While you edit the
sketch, a shown Curvature Comb analysis on its curves is drawn by the
sketch itself, so it follows the curves as you change them: drag a
spline's point and the comb changes with the drag. During a drag the
scale stays as it was, so the teeth grow where the bend tightens. The
comb keeps its own Density, Scale and Radius Limit; its light bulb in
the Analysis folder hides and shows it. **OK** adds it as a step of the
sketch's edit, so **Cancel Sketch** takes it back with the rest of the
edit.

#### Check Geometry

**Check Geometry** (Inspect group, after Curvature Comb) looks for defects
in solid and surface bodies before you stitch, shell or combine them: in
imported bodies, and in surfaces you model yourself, where a small face
may be missing. It changes nothing in the design.

- **Bodies:** pick the solid and surface bodies to check, in the view or
  in the Browser. A click adds or removes one. A body you selected before
  you started the command, or one whose face or edge you selected, is
  picked already. Mesh bodies are not checked.
- **Gap Search** (1 mm): free edges that come at most this close to each
  other without being joined are listed as a gap. With several bodies
  picked, the gaps between the edges of different bodies are listed too,
  as **Gap between bodies**: the gaps that Stitch has to close.
- **Small Geometry** (0.01 mm): edges shorter than this and faces
  narrower than this are listed as small.
- **Crossing Faces** (on): also looks for faces that cross each other.
  This is the slowest part of the check; turn it off for a quick check
  of a large body.

The limits are shown in the design's unit. The check can take a while on
large bodies: MitCad shows its progress with **Cancel**. Cancel stops the
check at once and lists no findings; change an input to check again.

The panel lists each body with a summary, then the findings in three
groups:

- **Invalid geometry:** what is wrong with the body itself: a hole in a
  solid (free edges where a solid must be closed), an edge of three or
  more faces, faces that meet at a single point, a collapsed edge or face
  (no longer or wider than its tolerance), a face whose boundary crosses
  itself or whose surface folds back over itself, faces that cross each
  other, a face turned against its
  neighbors (its normal the wrong way), a solid inside out, and other
  defects that the geometry kernel's checker finds, such as an edge that
  does not lie on its faces.
- **Openings:** the open boundaries of a surface body. A surface body is
  expected to have them, so they are not errors; each one shows its
  length and whether it closes up.
- **Warnings:** what the limits find: gaps between free edges (from the
  smallest to the largest distance along them), small edges and sliver
  faces.

A valid sharp edge is not a finding. Point at a finding to show what it
is about in the view, even where other faces hide it; click it to zoom to
it. The tooltip of an invalid finding gives the checker's own words.

To repair a small missing face of a surface model: check the surface
body, click its opening in the list, and close the panel with **Close**
or Esc. The view stays at the opening. Start **Surface › Patch** and pick
one of the opening's edges: Patch takes the whole opening and fills it.
For a gap, select the bodies and use **Stitch** with a tolerance a little
larger than the gap.

### Physical Properties and Center of Mass

**Physical Properties** (Inspect group) opens the Properties window.

What the window covers:

- Select bodies first (or a face, an edge or a vertex of a body) to see
  only those bodies.
- Select a component in the view or in the browser to see its own
  bodies, the bodies of its sub-components included. The title of the
  window names the component, for example *Properties: Arm*. The window
  counts the bodies only where the occurrence that you selected places
  them.
- Select nothing to see every body of the design.

A body in a component counts where its occurrence places it, with the
material it has there; a component placed twice counts twice. The
window calls a body by the name of its component, for example *Planed
timber 28x45 L=1800*. When the component has more than one body, the
name of the body follows in brackets, for example *Bracket (Body2)*. A
body of the design itself has its own name. A material that you made or
duplicated has the name that you gave it in Materials, also in what Copy
puts on the clipboard.

**One body** shows its values in three groups:

- **Physical**: the Material, the Density, the other values of the
  material, the Mass, the Volume and the Area.
- **Place and size**: the Center of Mass, in the coordinates of the
  design, and the Bounding Box: the overall size of the body along the X,
  Y and Z axes of the design, for example 40 × 25 × 20 mm.
- **More**: the Principal Moments and **Faces / Edges / Vertices**, how
  many faces, edges and vertices the body has (6 / 12 / 8 for a block; an
  edge that two faces share counts once; a mesh body has triangles, not
  faces, so the row is left out). Click **More** to open the group; it
  stays open, or closed, until you quit MitCad.

**Several bodies** show a summary first: how many bodies, their total
Mass, Volume and Center of Mass, and the Bounding Box around all of
them. Under it, a table has one row for each part: its quantity, name,
material, and the mass, volume and size of one of them. The mass is what
the totals count for the part: a mass that you entered for it (see
**Override Mass Properties…** below) has *(manual)* after it, also when the
part has no material. A body of a component with several bodies whose
mass you entered as a whole says *Counted in* and the component's name
instead, because no one body has that mass. Equal bodies
share one row: two equal members cut to the same length are one row
with the quantity 2. Bodies are equal when they have the same material,
manual mass and volume and either the same size along the axes of the design, or
the same part with the same values (also when one of them is turned).
Rest the pointer on a row to see its bodies highlighted in the view.
Click a row to see the values of its body in the three groups below the
table.

**Copy** puts the summary and the table (or the values of one body) on
the clipboard as text with tabs between the columns, ready to paste
into a spreadsheet.

**Units** at the top of the window chooses the units of the values. It
starts at the units of the design each time the window opens: **Design
(Imperial)** in a design in inches, feet, yards, miles or mils, **Design
(Metric)** in any other. Choose **Metric** or **Imperial** to see the
values in those units whatever the design uses. The choice changes only
what the window shows, and what Copy puts on the clipboard; the unit of
the design, the materials and the values of the model stay as they are.

- **Metric**: the mass in kilograms with three decimals, the volume in
  cm³ (dm³ from 1 dm³, m³ from 1 m³), the area in cm² (m² from 1 m²),
  the density in g/cm³, the principal moments in kg mm² and the
  material's values in metric units, for example MPa.
- **Imperial**: the mass in pounds (lb) with three decimals, the volume
  in in³ (ft³ from 1 ft³), the area in in² (ft² from 1 ft²), the density
  in lb/in³, the principal moments in lb in² and the material's values in
  imperial units, for example psi. A 1 in cube shows 1 in³ and 6 in².

**Mass** and **Density** below Units choose the unit of the masses and of
the densities on their own: g, kg, oz or lb, and g/cm³, kg/m³, lb/in³ or
lb/ft³. To read a small part in grams, choose **g** in Mass. Each changes
only its own values (in the summary, the table, a body's values and what
Copy puts on the clipboard) and leaves the other choice and all other
units as they are. They start at the units of the design each time the
window opens, and a choice in Units sets both to its own pair again: kg
and g/cm³, or lb and lb/in³. Masses follow Decimals in every unit; on
Automatic they have three decimals.

Density is mass per volume. A weight per area, such as kg/m², belongs to a
sheet of one thickness, and a solid in general has no single thickness, so
the window does not show it. For a uniform sheet, multiply the density in
g/cm³ by the thickness in mm to get kg/m²: steel of 7.85 g/cm³, 2 mm
thick, weighs 7.85 × 2 = 15.7 kg/m².

The lengths (the center of mass and the sizes) are in the unit of the
design, or in mm (Metric) or inches (Imperial) when you choose the other
system. Temperatures keep the unit that you prefer in the settings.

**Decimals** beside Units sets how many decimals the masses, volumes and
areas have: **Automatic** (the texts above) or 0 to 6. With 2, a mass of
1.23648 kg reads 1.24 kg and one of 1.2 kg reads 1.20 kg, in the
summary, the table, a body's values and what Copy puts on the clipboard
alike; the value is rounded in the unit it is shown in. Unlike Units,
Mass and Density, Decimals belongs to the design: it is saved with it (one
step to undo), and the mass in a drawing's title block, a property of the component
with a mass, area or volume that a title block field shows, a design
parameter with an area or a volume that a title block field, a Text or a
Note shows (in the parameter's unit; other parameters, such as lengths,
keep their text), and the masses, areas and volumes in the columns of a drawing's
Bill of Materials take the same decimals, on the sheet and in exported
drawings. A mass typed as text in the component's `Mass` property (for
example a weighed mass with a note) is shown as typed, in the title
block and in the Bill of Materials alike. The values themselves do not
change, nor do the drawing's own Decimals of its dimensions and
annotations. Property Sets shows the same Decimals and changes them too
(see [Properties](components-and-assemblies.md#properties)), and its masses, areas and volumes take
them, as the Bill of Materials of the Build tab does.

**Thousands separator** beside Decimals groups the digits of property
values of 1000 and more by three: with 3 decimals, a mass of 1234.5 kg
reads 1,234.500 kg, and 1.234,500 kg in a drawing with a decimal comma.
It belongs to the design too, is off until you turn it on and is the
same setting as the one in Property Sets. It changes property values in
Property Sets, title blocks and Bills of Materials, and the parameters
that `{param:Name}` shows there and in drawings' Texts and Notes; the
values in this window, whole numbers and the drawing's dimensions stay
as they are.

A body that has no material, neither its own nor one that a component
gives it, says **No material**. It has no mass, and the summary leaves
it out of the total mass and the center of mass and says how many such
bodies there are. Give it a material (Solid › Modify ›
Material, [Materials](appearances-and-rendering.md#materials)) to count its mass.

MitCad computes the Volume, the Area, the Mass and the Center of Mass
from the exact surfaces of the body, not from the mesh that the view
draws. It integrates each face piece by piece, so the values come within
about a millionth of the exact ones, also for lofts and the shells of
lofts. Every place that shows them gives the same values: this window,
Measure, the Bill of Materials window, the print Estimate and the
properties of the body.

**Override Mass Properties…** in the Properties window enters measured
values for what the window shows: one body, or one component. Use it
when a simplified model weighs something else than the real part, such
as a battery, a motor or a servo drawn as a plain block.

- **Applies to**: for a body, the body wherever it is placed. For a
  component that you selected through one of its occurrences, choose
  **Every occurrence of** the component (its definition, with all it
  holds) or **Only** that occurrence. An occurrence's own values come
  before those of its component.
- **Mass** in kg or g, greater than zero. It counts whatever the
  geometry, the density and the material are, also without a material.
  When you choose the other unit, MitCad converts the number: 0.2 kg
  becomes 200 g.
- **Center of mass** (optional): X, Y and Z in mm, in the component's
  own coordinates. Without it, the center calculated from the bodies
  counts.
- **Moments of inertia** (optional): Ixx, Iyy, Izz and the products Ixy,
  Ixz, Iyz in kg mm², about the center of mass along the component's own
  axes, as the inertia tensor has them. Without them, the calculated
  moments count, scaled to the mass. MitCad refuses moments that no
  object can have, for example one principal moment larger than the
  other two together.

MitCad checks these values while you type them. It says what is wrong
under the value and underlines the fields it is about. **OK** stays
disabled until every value is right.

A component's values stand for all its bodies and sub-components once
in every total above it: the summary of the window, the Center of Mass
marker, the selection card, the component's Mass in Property Sets, the
Bill of Materials, the mass in a drawing's title block and the links of
a URDF export. Its bodies keep their own values when you inspect them
on their own. The window marks entered values with *(manual)*, shows the
calculated mass beside a manual one, and says *Counted in* for a body
whose component's values count instead. Without a material and without
a center, a body without volume has no center to estimate, so the
window says the center is unavailable instead of inventing one.

Values that you enter in a part's own design come along when you insert
the part in another design as a link, at any depth: each placement of a
part that weighs 2 kg counts 2 kg in the assembly, in an assembly of that
assembly, and so on. When you change or remove the values in the part's
design and save it, Update Link brings the change. Values that you enter
in the assembly for a linked part, or for one of its occurrences, count
before those of its design and stay when the link is updated. **Restore
Automatic** then shows what the part's design gives now; values that come
from that design are changed or removed there. If you link only some of a
design's components or bodies, the values of a component count where the
whole component comes along. In a design last
saved by an older version of MitCad, the first update takes these values
once, also when the linked files did not change.

**Restore Automatic** removes the values entered for what the window
shows and uses the calculated ones again, from the current geometry and
material, or those of the linked design; an occurrence's own values go first, then its component's.
Changing the geometry or the material does not change entered values.
Both are one step to undo, and the design saves the entered values.

**Center of Mass** in the Inspect group marks the center of mass of the
whole design in the view. The marker is a crossed circle that keeps its
size on screen and shows through the bodies. Every body counts where it
is placed and with the material it has there: a component placed twice
counts twice. The marker follows every change, such as a recompute, a
component that you move or a material that you change. Rest the pointer
on the marker, or on its row in the browser, to see its coordinates in
millimeters, the total mass, and how many bodies count as steel because
they have no material.

While the design has the marker, the browser shows the row **Center of
Mass** right under Origin. Its light bulb shows and hides the marker.
**Delete** in the row's context menu removes the marker; **Center of
Mass** adds it again. The design saves the marker and its light bulb.
